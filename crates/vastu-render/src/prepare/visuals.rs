//! Host-independent inputs to the preview's lighting and atmosphere.

use super::{Frame, shadow_radius};
use crate::{
    RenderError::{self, Invalid},
    reveal::{Presentation, Reveal},
};
use glam::{DVec3, Mat4};
use vastu_mesh::{Aabb, Camera, Material, Scene};

/// Side length of one tile in the preview's horizontal sun shadow atlas.
pub const SHADOW_SIZE: u32 = 2048;

/// The analytic ground and its blend region at the edge of the finite terrain.
#[derive(Clone, Copy, Default)]
pub struct Horizon {
    ground_z: f32,
    base_z: f32,
    terrain: [f32; 4],
}

impl Horizon {
    /// Fit to the compiler's single heightfield placement, excluding river end caps.
    /// Without a stock heightfield, the sky extends below the horizon.
    pub fn from_scene(scene: &Scene) -> Result<Self, RenderError> {
        let Some(node) = scene.nodes.iter().find(|node| node.id == "terrain") else {
            return Ok(Self::default());
        };
        let mesh = scene.meshes.get(&node.mesh).ok_or_else(|| {
            Invalid(format!(
                "terrain node refers to missing mesh '{}'",
                node.mesh
            ))
        })?;
        let [transform] = node.instances.as_slice() else {
            return Ok(Self::default());
        };
        if !mesh.material_slots.iter().any(|key| key == "terrain_grass") {
            return Ok(Self::default());
        }
        let mut extent = Aabb::EMPTY;
        for &point in &mesh.positions {
            extent.expand(transform.apply_point(point));
        }
        let [w, h, _] = extent.size();
        let center = (DVec3::from(extent.min) + DVec3::from(extent.max)) * 0.5;
        let terrain = [center.x, center.y, 2.0 / w, 2.0 / h].map(|v| v as f32);
        let ground_z = center.z as f32;
        if !terrain.iter().all(|v| v.is_finite()) || !ground_z.is_finite() || w <= 0.0 || h <= 0.0 {
            return Err(Invalid(
                "terrain needs a finite, nonempty XY footprint".into(),
            ));
        }
        let base_z = extent.min[2] as f32;
        if !base_z.is_finite() {
            return Err(Invalid("terrain base exceeds numeric range".into()));
        }
        Ok(Self {
            ground_z,
            base_z,
            terrain,
        })
    }
}

/// The camera-dependent crop of the sun's orthographic clip volume.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowFocus {
    /// Crop centre in coarse light clip coordinates.
    pub center: [f32; 2],
    /// XY magnification relative to the coarse shadow tile.
    pub scale: f32,
}

impl Frame {
    /// Enable the same horizon fallback and terrain fade as the preview.
    pub fn set_horizon(&mut self, horizon: Horizon) {
        self.ground_z = horizon.ground_z;
        self.terrain = horizon.terrain;
    }

    /// Detect a camera inside a closed room by casting rays through the scene, and record the
    /// room's floor and ceiling heights. Deterministic; open air leaves the frame unchanged.
    pub fn set_interior(&mut self, scene: &vastu_mesh::Scene, camera: &Camera) {
        self.interior = InteriorProbe::new(scene).probe(camera.position);
    }

    /// Apply an interior uniform from a cached [`InteriorProbe`].
    pub fn set_interior_value(&mut self, interior: [f32; 4]) {
        self.interior = interior;
    }

    /// Keep the analytic skirt attached to the rising heightfield and blend its dawn airlight.
    pub fn set_replay_horizon(&mut self, mut horizon: Horizon, presentation: &Presentation) {
        if let Some(Reveal::Vertical(scale)) = presentation.reveals.get("terrain") {
            horizon.ground_z = horizon.base_z + (horizon.ground_z - horizon.base_z) * *scale as f32;
        }
        self.set_horizon(horizon);
        self.horizon_airlight = presentation.horizon_airlight;
    }

    /// Fit a detail tile around the camera target when it improves sun shadow resolution.
    /// The crop retains the coarse tile's depth range for distant, off-camera casters.
    pub fn shadow_focus(&self, bounds: Aabb, camera: &Camera) -> Option<ShadowFocus> {
        let target = DVec3::from(camera.target);
        let distance = target.distance(DVec3::from(camera.position));
        let half_height = distance * (camera.vertical_fov_deg.to_radians() * 0.5).tan();
        let scale = (shadow_radius(bounds) / half_height).min(128.0);
        let center =
            Mat4::from_cols_array_2d(&self.light_projection).transform_point3(target.as_vec3());
        if scale < 1.5 || !center.is_finite() || center.truncate().abs().max_element() > 1.0 {
            return None;
        }
        Some(ShadowFocus {
            center: [center.x, center.y],
            scale: scale as f32,
        })
    }

    /// Set the focus corresponding to the detail tile currently in the shadow atlas.
    pub fn set_shadow_focus(&mut self, focus: Option<ShadowFocus>) {
        self.focus = focus.map_or([0.0; 4], |focus| {
            [focus.center[0], focus.center[1], focus.scale, 0.0]
        });
    }

    /// Build the caster uniforms for the detail tile, if the frame uses one.
    pub fn focused_caster(&self) -> Option<Self> {
        (self.focus[2] > 1.0).then(|| {
            let mut caster = *self;
            caster.focus[3] = 1.0;
            caster
        })
    }
}

/// Pack material factors and classify stock water and terrain for the shared shader.
pub fn material_uniform(key: &str, material: &Material) -> [[f32; 4]; 2] {
    let kind = match key {
        "__replay_highlight" => 8,
        "water" => 2,
        "terrain_grass" | "terrain_dry" | "terrain_sand" => 4,
        _ => 0,
    };
    [
        material.base_color,
        [
            material.metallic,
            material.roughness,
            material.alpha_cutoff.unwrap_or(0.0),
            f32::from(kind | u8::from(material.double_sided)),
        ],
    ]
}

const PROBE_RANGE: f64 = 14.0;

type Triangle = [DVec3; 3];

/// Every placed triangle in world space, built once so the probe can run per camera move
/// (the browser viewer) without re-transforming the scene.
#[derive(Clone, Default)]
pub struct InteriorProbe {
    triangles: Vec<Triangle>,
}

impl InteriorProbe {
    /// Place every instance of every node.
    pub fn new(scene: &Scene) -> Self {
        let mut triangles = Vec::new();
        for node in &scene.nodes {
            let Some(mesh) = scene.meshes.get(&node.mesh) else {
                continue;
            };
            for transform in &node.instances {
                let m = glam::DMat4::from_cols_array_2d(&transform.cols);
                let world: Vec<DVec3> = mesh
                    .positions
                    .iter()
                    .map(|p| m.transform_point3(DVec3::from(*p)))
                    .collect();
                for tri in mesh.indices.as_chunks::<3>().0.iter() {
                    if let [Some(&a), Some(&b), Some(&c)] =
                        [0, 1, 2].map(|k| world.get(tri[k] as usize))
                    {
                        triangles.push([a, b, c]);
                    }
                }
            }
        }
        Self { triangles }
    }

    /// The interior uniform (amount, ceiling z, floor z) for an eye position; zeros in open air.
    pub fn probe(&self, eye: [f64; 3]) -> [f32; 4] {
        let eye = DVec3::from(eye);
        // Only triangles whose bounds reach within the probe range can be hit.
        let reach = DVec3::splat(PROBE_RANGE.max(8.0));
        let near: Vec<&Triangle> = self
            .triangles
            .iter()
            .filter(|t| {
                let lo = t[0].min(t[1]).min(t[2]);
                let hi = t[0].max(t[1]).max(t[2]);
                lo.cmple(eye + reach).all() && hi.cmpge(eye - reach).all()
            })
            .collect();
        interior_probe(&near, eye)
    }
}

/// Nearest hit distance along a unit ray over triangles (Moller-Trumbore, two-sided).
fn nearest_hit(tris: &[&Triangle], origin: DVec3, dir: DVec3, limit: f64) -> Option<f64> {
    let mut best = limit;
    let mut found = false;
    for &&[a, b, c] in tris {
        let (e1, e2) = (b - a, c - a);
        let p = dir.cross(e2);
        let det = e1.dot(p);
        if det.abs() < 1e-12 {
            continue;
        }
        let t_vec = origin - a;
        let u = t_vec.dot(p) / det;
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let q = t_vec.cross(e1);
        let v = dir.dot(q) / det;
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        let t = e2.dot(q) / det;
        if t > 0.02 && t < best {
            best = t;
            found = true;
        }
    }
    found.then_some(best)
}

fn interior_probe(tris: &[&Triangle], eye: DVec3) -> [f32; 4] {
    let Some(up) = nearest_hit(tris, eye, DVec3::Z, 8.0) else {
        return [0.0; 4];
    };
    let down = nearest_hit(tris, eye, -DVec3::Z, 8.0).unwrap_or(1.6);
    let walls = (0..12)
        .filter(|k| {
            let angle = f64::from(*k) * std::f64::consts::TAU / 12.0;
            let dir = DVec3::new(angle.cos(), angle.sin(), 0.0);
            nearest_hit(tris, eye, dir, PROBE_RANGE).is_some()
        })
        .count() as f32
        / 12.0;
    let amount = visuals_smoothstep(0.45, 0.8, walls);
    if amount <= 0.0 {
        return [0.0; 4];
    }
    [amount, (eye.z + up) as f32, (eye.z - down) as f32, 0.0]
}

fn visuals_smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_distinguish_water_terrain_and_sidedness() {
        let material = Material {
            double_sided: true,
            ..Material::default()
        };
        for (key, flags) in [("water", 3.), ("terrain_sand", 5.), ("marble_dome", 1.)] {
            assert_eq!(material_uniform(key, &material)[1][3], flags);
        }
    }
}
