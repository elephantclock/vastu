//! Validate scene data before requesting a device and pack it for the WGSL storage layout.

use crate::RenderError::{self, Invalid};
use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3, Vec3, Vec4};
use std::collections::BTreeMap;
use vastu_mesh::{Aabb, Camera, Material, Mesh, Scene, Transform};

type Matrix = [[f32; 4]; 4];

/// Uniform layout shared by the camera, shadow and sky pipelines.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Frame {
    /// Reverse-Z camera clip transform for instance culling.
    pub view_projection: Matrix,
    inverse_view_projection: Matrix,
    light_projection: Matrix,
    eye: [f32; 3],
    fog_density: f32,
    sun: [f32; 3],
    exposure: f32,
    radiance: [f32; 4],
    sky_color: [f32; 3],
    ground_z: f32,
    // Centre in light clip space, magnification, and caster pass index.
    focus: [f32; 4],
    // Terrain centre and reciprocal half extents. Zero disables the horizon plane.
    terrain: [f32; 4],
}

/// Two vec4s per vertex, with one texture coordinate in each unused fourth lane.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    position: [f32; 3],
    u: f32,
    normal: [f32; 3],
    v: f32,
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct Batch<'a> {
    pub vertices: Vec<Vertex>,
    pub instances: Vec<Matrix>,
    pub indices: BTreeMap<&'a str, Vec<u32>>,
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) struct PreparedScene<'a> {
    pub frame: Frame,
    pub batches: Vec<Batch<'a>>,
    pub materials: BTreeMap<&'a str, Material>,
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn prepare<'a>(
    scene: &'a Scene,
    camera_id: &str,
    aspect: f64,
) -> Result<PreparedScene<'a>, RenderError> {
    let camera = scene
        .cameras
        .iter()
        .find(|camera| camera.id == camera_id)
        .ok_or_else(|| Invalid(format!("camera '{camera_id}' missing")))?;
    let mut placements = BTreeMap::<&str, Vec<Matrix>>::new();
    for node in &scene.nodes {
        if node.instances.is_empty() || !scene.meshes.contains_key(&node.mesh) {
            return Err(Invalid(format!(
                "node '{}' missing mesh or instances",
                node.id
            )));
        }
        let instances = placements.entry(&node.mesh).or_default();
        for transform in &node.instances {
            instances.push(instance_matrix(&node.id, transform)?);
        }
    }
    if placements.is_empty() {
        return Err(Invalid("scene has no geometry".into()));
    }

    let mut batches = Vec::with_capacity(placements.len());
    let mut materials = BTreeMap::new();
    for (name, instances) in placements {
        let mesh = &scene.meshes[name];
        let vertices = pack_vertices(name, mesh)?;
        let indices = group_triangles(name, mesh, &vertices)?;
        for &key in indices.keys() {
            if let std::collections::btree_map::Entry::Vacant(entry) = materials.entry(key) {
                entry.insert(resolve_material(scene, key)?);
            }
        }
        batches.push(Batch {
            vertices,
            instances,
            indices,
        });
    }
    let bounds = scene.bounds();
    let mut frame = frame(&scene.look, bounds, camera, aspect)?;
    frame.focus = shadow_focus(bounds, camera, &frame);
    // The compiler emits its heightfield as a single world-space mesh. Use
    // its footprint, since the river end caps can extend well beyond it.
    if let Some(node) = scene.nodes.iter().find(|node| node.id == "terrain")
        && let [transform] = node.instances.as_slice()
        && scene.meshes[&node.mesh]
            .material_slots
            .iter()
            .any(|key| key == "terrain_grass")
    {
        let mut extent = Aabb::EMPTY;
        for &point in &scene.meshes[&node.mesh].positions {
            extent.expand(transform.apply_point(point));
        }
        frame.set_terrain(extent)?;
    }
    Ok(PreparedScene {
        frame,
        batches,
        materials,
    })
}

/// Check and narrow an affine instance transform to GPU precision.
pub fn instance_matrix(node: &str, transform: &Transform) -> Result<Matrix, RenderError> {
    let matrix = DMat4::from_cols_array_2d(&transform.cols).as_mat4();
    let determinant = matrix.determinant();
    if !matrix.is_finite()
        || !determinant.is_finite()
        || determinant == 0.0
        || matrix.row(3) != Vec4::W
    {
        return Err(Invalid(format!(
            "node '{node}' needs a finite, invertible affine transform"
        )));
    }
    Ok(matrix.to_cols_array_2d())
}

/// Validate and interleave positions, normals and tile coordinates.
pub fn pack_vertices(name: &str, mesh: &Mesh) -> Result<Vec<Vertex>, RenderError> {
    for (attribute, count) in [("normals", mesh.normals.len()), ("UVs", mesh.uvs.len())] {
        if count != 0 && count != mesh.vertex_count() {
            return Err(Invalid(format!(
                "mesh '{name}' needs one set of {attribute} per vertex"
            )));
        }
    }
    let mut vertices = Vec::with_capacity(mesh.vertex_count());
    for (index, position) in mesh.positions.iter().enumerate() {
        // A zero normal asks the shader to reconstruct a face normal from derivatives.
        let normal = mesh.normals.get(index).copied().unwrap_or_default();
        let [u, v] = mesh.uvs.get(index).copied().unwrap_or_default();
        let position = position.map(|component| component as f32);
        if !Vec3::from(position).is_finite()
            || !Vec3::from(normal).is_finite()
            || !u.is_finite()
            || !v.is_finite()
        {
            return Err(Invalid(format!(
                "mesh '{name}' vertex {index} exceeds numeric range"
            )));
        }
        vertices.push(Vertex {
            position,
            u,
            normal,
            v,
        });
    }
    Ok(vertices)
}

/// Check indices and group valid triangle triples by material in stable order.
pub fn group_triangles<'a>(
    name: &str,
    mesh: &'a Mesh,
    vertices: &[Vertex],
) -> Result<BTreeMap<&'a str, Vec<u32>>, RenderError> {
    let (triangles, tail) = mesh.indices.as_chunks::<3>();
    if triangles.is_empty() || !tail.is_empty() {
        return Err(Invalid(format!(
            "mesh '{name}' needs a non-empty list of index triples"
        )));
    }
    if !mesh.triangle_slots.is_empty() && mesh.triangle_slots.len() != triangles.len() {
        return Err(Invalid(format!(
            "mesh '{name}' needs one material slot per triangle"
        )));
    }
    let mut groups = BTreeMap::<&str, Vec<u32>>::new();
    for (index, triangle) in triangles.iter().enumerate() {
        if triangle.iter().any(|&i| i as usize >= vertices.len()) {
            return Err(Invalid(format!(
                "mesh '{name}' triangle {index} refers to an absent vertex"
            )));
        }
        let [a, b, c] = triangle.map(|i| Vec3::from(vertices[i as usize].position));
        if (b - a).cross(c - a).try_normalize().is_none() {
            return Err(Invalid(format!(
                "mesh '{name}' triangle {index} is degenerate at render precision"
            )));
        }
        let slot = usize::from(mesh.slot_of(index));
        let material = match mesh.material_slots.get(slot) {
            Some(key) => key.as_str(),
            None if slot == 0 && mesh.material_slots.is_empty() => "",
            None => {
                return Err(Invalid(format!(
                    "mesh '{name}' triangle {index} has unknown material slot {slot}"
                )));
            }
        };
        groups
            .entry(material)
            .or_default()
            .extend_from_slice(triangle);
    }
    Ok(groups)
}

/// Validate material factors, using the default for an unassigned slot.
pub fn resolve_material(scene: &Scene, key: &str) -> Result<Material, RenderError> {
    let material = match scene.materials.get(key) {
        Some(material) => material.clone(),
        None if key.is_empty() => Material::default(),
        None => return Err(Invalid(format!("material '{key}' missing"))),
    };
    validate_material(key, &material)?;
    Ok(material)
}

/// Validate the PBR factors used by both render hosts.
pub fn validate_material(key: &str, material: &Material) -> Result<(), RenderError> {
    let factors = [
        material.metallic,
        material.roughness,
        material.alpha_cutoff.unwrap_or(0.0),
    ];
    if material
        .base_color
        .iter()
        .chain(&factors)
        .any(|value| !(0.0..=1.0).contains(value))
    {
        return Err(Invalid(format!(
            "material '{key}' has factors outside [0, 1]"
        )));
    }
    Ok(())
}

// North is the screen-up direction for a vertical camera, where +Z is parallel to the ray.
fn up(direction: DVec3) -> DVec3 {
    if direction.z.abs() > 0.999999 {
        DVec3::Y
    } else {
        DVec3::Z
    }
}

fn shadow_radius(bounds: Aabb) -> f64 {
    // Pad the enclosing sphere by 2% so all nine shadow taps stay within the texture.
    DVec3::from(bounds.size()).length() * 0.51
}

fn shadow_projection(bounds: Aabb, sun: DVec3) -> DMat4 {
    let center = (DVec3::from(bounds.max) + DVec3::from(bounds.min)) * 0.5;
    let radius = shadow_radius(bounds);
    let view = DMat4::look_to_rh(center, -sun, up(sun));
    DMat4::orthographic_rh(-radius, radius, -radius, radius, radius, -radius) * view
}

// Crop only the light's XY axes. Even a distant, off-camera caster must
// retain its original depth when its shadow falls across the subject.
#[cfg(not(target_arch = "wasm32"))]
fn shadow_focus(bounds: Aabb, camera: &Camera, frame: &Frame) -> [f32; 4] {
    let target = DVec3::from(camera.target);
    let distance = target.distance(DVec3::from(camera.position));
    let half_height = distance * (camera.vertical_fov_deg.to_radians() * 0.5).tan();
    let scale = (shadow_radius(bounds) / half_height).min(128.0);
    let center =
        glam::Mat4::from_cols_array_2d(&frame.light_projection).transform_point3(target.as_vec3());
    if scale < 1.5 || !center.is_finite() || center.truncate().abs().max_element() > 1.0 {
        return [0.0; 4];
    }
    [center.x, center.y, scale as f32, 0.0]
}

#[cfg(not(target_arch = "wasm32"))]
impl Frame {
    fn set_terrain(&mut self, extent: Aabb) -> Result<(), RenderError> {
        let [w, h, _] = extent.size();
        let center = (DVec3::from(extent.min) + DVec3::from(extent.max)) * 0.5;
        let terrain = [center.x, center.y, 2.0 / w, 2.0 / h].map(|v| v as f32);
        if !terrain.iter().all(|v| v.is_finite()) || w <= 0.0 || h <= 0.0 {
            return Err(Invalid(
                "terrain needs a finite, nonempty XY footprint".into(),
            ));
        }
        self.terrain = terrain;
        self.ground_z = center.z as f32;
        Ok(())
    }

    pub(super) fn focused_caster(&self) -> Option<Self> {
        (self.focus[2] > 1.0).then(|| {
            let mut caster = *self;
            caster.focus[3] = 1.0;
            caster
        })
    }
}

/// Compute the Z-up, infinite reverse-Z camera matrix used for rendering and picking.
pub fn view_projection(camera: &Camera, aspect: f64) -> Result<DMat4, RenderError> {
    let eye = DVec3::from(camera.position);
    let direction = (DVec3::from(camera.target) - eye)
        .try_normalize()
        .ok_or_else(|| {
            Invalid(format!(
                "camera '{}' needs distinct finite endpoints",
                camera.id
            ))
        })?;
    let fov = camera.vertical_fov_deg;
    if !(0.0 < fov && fov < 180.0) {
        return Err(Invalid(format!(
            "camera '{}' needs a field of view between 0 and 180 degrees",
            camera.id
        )));
    }
    if !aspect.is_finite() || aspect <= 0.0 {
        return Err(Invalid(
            "camera aspect ratio needs to be finite and positive".into(),
        ));
    }
    let view = DMat4::look_to_rh(eye, direction, up(direction));
    let projection = DMat4::perspective_infinite_reverse_rh(fov.to_radians(), aspect, 0.03);
    let matrix = projection * view;
    if !matrix.is_finite() || !matrix.inverse().is_finite() {
        return Err(Invalid(format!(
            "camera '{}' projection exceeds numeric range",
            camera.id
        )));
    }
    Ok(matrix)
}

/// Build the uniform block from cached world bounds and the current camera.
pub fn frame(
    look: &vastu_mesh::Look,
    bounds: Aabb,
    camera: &Camera,
    aspect: f64,
) -> Result<Frame, RenderError> {
    let eye = DVec3::from(camera.position);
    let view_projection = view_projection(camera, aspect)?;
    let sun = DVec3::from(look.sun_direction)
        .try_normalize()
        .ok_or_else(|| Invalid("look.sun_direction needs a nonzero finite vector".into()))?;
    let mut lighting = look.sun_color.into_iter().chain(look.sky_color).chain([
        look.sun_intensity,
        look.exposure,
        look.fog_density,
    ]);
    if lighting.any(|value| !value.is_finite() || value < 0.0) {
        return Err(Invalid(
            "look needs finite nonnegative lighting, exposure and fog".into(),
        ));
    }

    let light_projection = shadow_projection(bounds, sun);
    let radiance = Vec3::from(look.sun_color) * look.sun_intensity;
    let frame = Frame {
        view_projection: view_projection.as_mat4().to_cols_array_2d(),
        inverse_view_projection: view_projection.inverse().as_mat4().to_cols_array_2d(),
        light_projection: light_projection.as_mat4().to_cols_array_2d(),
        eye: eye.as_vec3().to_array(),
        fog_density: look.fog_density,
        sun: sun.as_vec3().to_array(),
        exposure: look.exposure,
        radiance: radiance.extend(0.0).to_array(),
        sky_color: look.sky_color,
        ground_z: 0.0,
        // Browser shadows are cached across camera moves. Only the headless
        // host supplies the camera-dependent second tile and terrain bounds.
        focus: [0.0; 4],
        terrain: [0.0; 4],
    };
    if bytemuck::cast_slice::<Frame, f32>(&[frame])
        .iter()
        .any(|value| !value.is_finite())
    {
        return Err(Invalid(
            "camera, lighting or bounds exceed numeric range".into(),
        ));
    }
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn front_camera_resolves_the_portal_without_losing_distant_casters() {
        let bounds = Aabb {
            min: [-1000., -800., -6.],
            max: [1000., 800., 73.],
        };
        let camera = Camera {
            id: "front".into(),
            position: [0., -199., 2.9],
            target: [0., 0., 35.],
            vertical_fov_deg: 50.,
        };
        let look = vastu_mesh::Look {
            sun_direction: [-0.683, -0.683, 0.259],
            ..Default::default()
        };
        let mut uniforms = frame(&look, bounds, &camera, 16. / 9.).unwrap();
        // The viewer updates camera uniforms without re-rendering shadows.
        assert!(uniforms.focused_caster().is_none());
        uniforms.focus = shadow_focus(bounds, &camera, &uniforms);
        let caster = uniforms.focused_caster().unwrap();
        assert_eq!(caster.light_projection, uniforms.light_projection);
        assert_eq!(caster.focus[3], 1.);
        let [x, y, scale, _] = uniforms.focus;
        let texel = 2. * shadow_radius(bounds) / (f64::from(scale) * 2048.);
        assert!(texel < 0.1, "{texel} metres per texel");
        let light = glam::Mat4::from_cols_array_2d(&uniforms.light_projection);
        for px in [-12., 12.] {
            for py in [-29.1, -23.5] {
                for pz in [7., 38.5] {
                    let p = Vec3::new(px, py, pz);
                    let clip = light.transform_point3(p);
                    let local = (clip.truncate() - glam::vec2(x, y)) * scale;
                    assert!(local.abs().max_element() < 0.85);
                    let blocker = light.transform_point3(p + Vec3::from(uniforms.sun) * 150.);
                    assert!((blocker.truncate() - clip.truncate()).length() < 1e-6);
                    assert!(blocker.z > clip.z && blocker.z < 1.);
                }
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn horizon_uses_the_transformed_land_without_river_caps() {
        let mut scene = Scene::default();
        scene.cameras.push(Camera {
            id: "aerial".into(),
            position: [235., -330., 165.],
            target: [0., -80., 0.],
            vertical_fov_deg: 45.,
        });
        for (name, key, span) in [
            ("terrain", "terrain_grass", 800.),
            ("river", "water", 1000.),
        ] {
            scene.materials.insert(key.into(), Material::default());
            scene.meshes.insert(
                name.into(),
                Mesh {
                    positions: vec![[-span, -200., -2.], [span, -200., 2.], [0., 200., 0.]],
                    material_slots: vec![key.into()],
                    indices: vec![0, 1, 2],
                    ..Default::default()
                },
            );
            scene.nodes.push(vastu_mesh::Node {
                id: name.into(),
                mesh: name.into(),
                instances: vec![Transform::translation([10., -50., 6.])],
            });
        }
        let uniforms = prepare(&scene, "aerial", 1.).unwrap().frame;
        assert_eq!(uniforms.terrain, [10., -50., 1. / 800., 1. / 200.]);
        assert_eq!(uniforms.ground_z, 6.);
        let land = scene.meshes.get_mut("terrain").unwrap();
        land.positions[2] = [0., -200., 10.];
        assert!(
            matches!(prepare(&scene, "aerial", 1.), Err(Invalid(msg)) if msg.contains("terrain needs"))
        );
    }

    #[test]
    fn shadow_frustum_contains_all_corners_with_room_for_pcf() {
        let directions = [
            DVec3::Z,
            -DVec3::Z,
            DVec3::X,
            DVec3::new(1.0, -0.7, 0.02).normalize(),
            DVec3::new(0.1, 0.2, 0.9).normalize(),
        ];
        for size in [0.05, 1.0, 100.0, 6000.0] {
            for thickness in [0.0, size, size * 0.01] {
                let min = DVec3::new(-500.0, 22.0, -9.0);
                let max = min + DVec3::new(size, 0.5 * size, thickness);
                let bounds = Aabb {
                    min: min.to_array(),
                    max: max.to_array(),
                };
                for sun in directions {
                    let projection = shadow_projection(bounds, sun);
                    for x in [min.x, max.x] {
                        for y in [min.y, max.y] {
                            for z in [min.z, max.z] {
                                let clip = projection.project_point3(DVec3::new(x, y, z));
                                assert!(clip.x.abs().max(clip.y.abs()) < 0.99);
                                assert!((0.0..1.0).contains(&clip.z));
                            }
                        }
                    }
                    // Nearer to the light means greater depth for reverse-Z.
                    let center = (min + max) * 0.5;
                    let near = projection.project_point3(center + sun * size * 0.1);
                    let far = projection.project_point3(center - sun * size * 0.1);
                    assert!(near.z > far.z);
                }
            }
        }
    }

    #[test]
    fn material_grouping_preserves_triangle_order_within_each_draw() {
        let mesh = Mesh {
            positions: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [0.0, 0.0, 1.0],
            ],
            indices: vec![0, 1, 2, 0, 3, 1, 1, 3, 2],
            triangle_slots: vec![0, 1, 0],
            material_slots: vec!["zinc".into(), "copper".into()],
            ..Mesh::default()
        };
        let vertices = pack_vertices("pyramid", &mesh).unwrap();
        let groups = group_triangles("pyramid", &mesh, &vertices).unwrap();
        assert_eq!(
            groups.keys().copied().collect::<Vec<_>>(),
            ["copper", "zinc"]
        );
        assert_eq!(groups["copper"], [0, 3, 1]);
        assert_eq!(groups["zinc"], [0, 1, 2, 1, 3, 2]);
    }
}
