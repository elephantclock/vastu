//! Deterministic [glTF 2.0](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html)
//! binary export. Missing normals and UVs are omitted, never synthesized.
//! Roughness images are passed through unchanged. Supply roughness in green
//! and metallic in blue (white for an unmodified metallic factor).
//! Node bounds are world-space boxes in exported Y-up metres.

use glam::{DMat4, DVec3, DVec4, Vec3};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use vastu_mesh::{Aabb, Camera, Material, Mesh, Node, Scene, Transform};

#[cfg(test)]
mod tests;

/// Controls asset resolution and viewer compatibility.
#[derive(Debug, Default, Clone)]
pub struct ExportOptions {
    /// Directory containing texture files. Defaults to the current directory.
    pub asset_root: PathBuf,
    /// Emit a matrix node per placement instead of GPU instancing.
    pub expand_instances: bool,
}

/// Counts for one completed GLB.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ExportReport {
    /// Total GLB length including padding.
    pub bytes: usize,
    /// Number of unique scene meshes.
    pub meshes: usize,
    /// Total nonempty material groups across meshes.
    pub primitives: usize,
    /// Emitted nodes, including cameras.
    pub nodes: usize,
    /// Mesh placements before grouping.
    pub instances: usize,
    /// Number of embedded images.
    pub textures_embedded: usize,
    /// Nonfatal asset diagnostics in traversal order.
    pub warnings: Vec<String>,
}

/// Failures that prevent writing a usable GLB.
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    /// Invalid scene element and correction.
    #[error("E-EXPORT-001 at {0}: {1}")]
    Invalid(String, &'static str),
    /// The container has a 32-bit length field.
    #[error("E-EXPORT-002 at GLB: exceeds 4 GiB, split the scene")]
    TooLarge,
    /// File creation or write failed.
    #[error("E-EXPORT-003 at {0}: {1}. Check destination permissions and free space")]
    Write(PathBuf, #[source] std::io::Error),
}

type Slots<'a> = BTreeMap<&'a str, (usize, bool)>;
type Result<T> = std::result::Result<T, ExportError>;

fn invalid<T>(id: &str, hint: &'static str) -> Result<T> {
    Err(ExportError::Invalid(id.into(), hint))
}

/// Build the entire GLB before creating or overwriting the destination.
pub fn write_glb(scene: &Scene, out: &Path, opts: &ExportOptions) -> Result<ExportReport> {
    let (bytes, report) = to_glb_bytes(scene, opts)?;
    fs::write(out, bytes).map_err(|e| ExportError::Write(out.into(), e))?;
    Ok(report)
}

const EXT: &str = "EXT_mesh_gpu_instancing";

/// Encode a self-contained GLB and return its bytes and export diagnostics.
pub fn to_glb_bytes(scene: &Scene, opts: &ExportOptions) -> Result<(Vec<u8>, ExportReport)> {
    let mut w = Writer::default();
    let mut materials = vec![];
    let mut slots = BTreeMap::new();
    for (id, mat) in &scene.materials {
        let (value, textured) = w.material(id, mat, &opts.asset_root)?;
        slots.insert(id.as_str(), (materials.len(), textured));
        materials.push(value);
    }
    let mut meshes = vec![];
    let mut lookup = BTreeMap::new();
    for (id, mesh) in &scene.meshes {
        let (value, bounds) = w.mesh(id, mesh, &slots)?;
        lookup.insert(id, (meshes.len(), bounds));
        meshes.push(value);
    }
    for node in &scene.nodes {
        let Some(&(index, bounds)) = lookup.get(&node.mesh) else {
            return invalid(&node.id, "unknown mesh, reference a scene mesh");
        };
        w.place(node, index, bounds, opts.expand_instances)?;
    }
    let mut cameras = vec![];
    for cam in &scene.cameras {
        w.nodes.push(camera(cam, &mut cameras)?);
    }
    w.report.meshes = meshes.len();
    w.report.nodes = w.nodes.len();
    w.report.textures_embedded = w.images.len();
    let mut root = json!({
        "asset":{"version":"2.0","generator":"vastu-export","extras":{
            "units":"metres","conversion":"Z-up to Y-up: (x, y, z) -> (x, z, -y)"}},
        "scene":0,"scenes":[{"name":scene.name}],
    });
    if !w.nodes.is_empty() {
        root["scenes"][0]["nodes"] = json!((0..w.nodes.len()).collect::<Vec<_>>());
    }
    if w.instanced {
        root["extensionsUsed"] = json!([EXT]);
    }
    let textures = (0..w.images.len()).map(|i| json!({"source":i})).collect();
    for (key, values) in [
        ("meshes", meshes),
        ("nodes", w.nodes),
        ("materials", materials),
        ("cameras", cameras),
        ("textures", textures),
        ("images", w.images),
        ("bufferViews", w.views),
        ("accessors", w.accessors),
    ] {
        if !values.is_empty() {
            root[key] = Value::Array(values);
        }
    }
    let bytes = pack(root, w.bin)?;
    w.report.bytes = bytes.len();
    Ok((bytes, w.report))
}

fn glb_size(json: usize, bin: usize) -> Result<u32> {
    u32::try_from(28 + json as u64 + bin as u64).map_err(|_| ExportError::TooLarge)
}

/// GLB header and aligned chunks per glTF 2.0 §4.
fn pack(mut root: Value, mut bin: Vec<u8>) -> Result<Vec<u8>> {
    if !bin.is_empty() {
        root["buffers"] = json!([{"byteLength":bin.len()}]);
    }
    bin.resize(bin.len().next_multiple_of(4), 0);
    let mut data = root.to_string().into_bytes();
    data.resize(data.len().next_multiple_of(4), b' ');
    let size = glb_size(data.len(), bin.len())?;
    let mut out = Vec::with_capacity(size as usize);
    out.extend(b"glTF\x02\0\0\0");
    out.extend(size.to_le_bytes());
    for (tag, bytes) in [(b"JSON", data), (b"BIN\0", bin)] {
        out.extend((bytes.len() as u32).to_le_bytes());
        out.extend(tag);
        out.extend(bytes);
    }
    Ok(out)
}

#[derive(Default)]
struct Writer {
    bin: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    images: Vec<Value>,
    paths: BTreeMap<PathBuf, usize>,
    nodes: Vec<Value>,
    instanced: bool,
    report: ExportReport,
}

impl Writer {
    fn view(&mut self, bytes: impl IntoIterator<Item = u8>) -> usize {
        let start = self.bin.len().next_multiple_of(4);
        self.bin.resize(start, 0);
        self.bin.extend(bytes);
        self.views
            .push(json!({"buffer":0,"byteOffset":start,"byteLength":self.bin.len()-start}));
        self.views.len() - 1
    }

    fn vectors<const N: usize>(&mut self, values: &[[f32; N]]) -> usize {
        let view = self.view(values.iter().flatten().flat_map(|x| x.to_le_bytes()));
        self.views[view]["target"] = json!(34962);
        self.accessors
            .push(json!({"bufferView":view,"componentType":5126,
            "type":format!("VEC{N}"),"count":values.len()}));
        self.accessors.len() - 1
    }

    fn mesh(&mut self, id: &str, mesh: &Mesh, slots: &Slots) -> Result<(Value, Aabb)> {
        let n = mesh.vertex_count();
        if mesh.indices.is_empty()
            || !mesh.indices.len().is_multiple_of(3)
            || mesh.indices.iter().any(|&i| i as usize >= n)
            || ![0, mesh.triangle_count()].contains(&mesh.triangle_slots.len())
        {
            return invalid(id, "check triangle indices, triplets and slot count");
        }
        let mut bounds = Aabb::EMPTY;
        let mut positions = Vec::with_capacity(n);
        for &p in &mesh.positions {
            let v = convert(p).as_vec3();
            if !v.is_finite() {
                return invalid(id, "use positions within the finite f32 range");
            }
            bounds.expand(v.as_dvec3().into());
            positions.push(v.to_array());
        }
        if ![0, n].contains(&mesh.normals.len())
            || ![0, n].contains(&mesh.uvs.len())
            || mesh.uvs.iter().flatten().any(|v| !v.is_finite())
            || mesh.normals.iter().any(|&v| !Vec3::from(v).is_normalized())
        {
            return invalid(id, "use finite UVs and unit normals per vertex");
        }
        let pos = self.vectors(&positions);
        self.accessors[pos]["min"] = json!(bounds.min);
        self.accessors[pos]["max"] = json!(bounds.max);
        let mut attrs = json!({"POSITION":pos});
        if !mesh.normals.is_empty() {
            let normals: Vec<_> = mesh.normals.iter().map(|&[x, y, z]| [x, z, -y]).collect();
            attrs["NORMAL"] = json!(self.vectors(&normals));
        }
        if !mesh.uvs.is_empty() {
            attrs["TEXCOORD_0"] = json!(self.vectors(&mesh.uvs));
        }
        let mut groups = BTreeMap::<_, Vec<u32>>::new();
        for (t, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            let [a, b, c] = tri.map(|i| DVec3::from(positions[i as usize].map(f64::from)));
            if (b - a).cross(c - a) == DVec3::ZERO {
                return invalid(id, "remove collapsed triangles or recenter the mesh");
            }
            let slot = mesh.slot_of(t) as usize;
            groups.entry(slot).or_default().extend(tri);
        }
        let mut primitives = vec![];
        for (slot, indices) in groups {
            let count = indices.len();
            // glTF reserves the maximum representable index for primitive restart.
            let (view, kind) = if indices.iter().all(|&i| i < u16::MAX as u32) {
                let bytes = indices.into_iter().flat_map(|i| (i as u16).to_le_bytes());
                (self.view(bytes), 5123)
            } else {
                let bytes = indices.into_iter().flat_map(u32::to_le_bytes);
                (self.view(bytes), 5125)
            };
            self.views[view]["target"] = json!(34963);
            let mut prim = json!({"attributes":attrs,"indices":self.accessors.len()});
            self.accessors.push(
                json!({"bufferView":view,"componentType":kind,"type":"SCALAR","count":count}),
            );
            let name = match mesh.material_slots.get(slot) {
                None if slot == 0 && mesh.material_slots.is_empty() => "",
                Some(name) => name.as_str(),
                _ => return invalid(id, "use a valid material slot index"),
            };
            if !name.is_empty() {
                let Some(&(index, textured)) = slots.get(name) else {
                    return invalid(id, "reference a material defined in the scene");
                };
                if textured && mesh.uvs.is_empty() {
                    return invalid(id, "provide UVs for textured primitives");
                }
                prim["material"] = json!(index);
            }
            primitives.push(prim);
        }
        self.report.primitives += primitives.len();
        Ok((json!({"name":id,"primitives":primitives}), bounds))
    }

    fn material(&mut self, id: &str, m: &Material, root: &Path) -> Result<(Value, bool)> {
        let mut factors = [m.metallic, m.roughness].into_iter().chain(m.base_color);
        if factors.any(|x| !(0.0..=1.0).contains(&x))
            || m.alpha_cutoff.is_some_and(|x| !x.is_finite() || x < 0.)
        {
            return invalid(id, "use factors in [0,1] and finite cutoff >= 0");
        }
        let mut mat = json!({"name":id,"doubleSided":m.double_sided});
        let mut pbr = json!({"baseColorFactor":m.base_color,"metallicFactor":m.metallic,"roughnessFactor":m.roughness});
        if let Some(cutoff) = m.alpha_cutoff {
            mat["alphaMode"] = json!("MASK");
            mat["alphaCutoff"] = json!(cutoff);
        }
        let mut textured = false;
        for (key, file) in [
            ("baseColorTexture", &m.base_color_texture),
            ("metallicRoughnessTexture", &m.roughness_texture),
            ("normalTexture", &m.normal_texture),
        ] {
            let Some(file) = file else { continue };
            if let Some(index) = self.texture(root, file) {
                textured = true;
                let normal = key == "normalTexture";
                let target = if normal { &mut mat } else { &mut pbr };
                target[key] = json!({"index":index});
            } else {
                self.report.warnings.push(format!("W-EXPORT-001 at {id}.{key}: skipped {file:?}, provide a readable PNG or JPEG under the asset root"));
            }
        }
        mat["pbrMetallicRoughness"] = pbr;
        Ok((mat, textured))
    }

    fn texture(&mut self, root: &Path, file: &str) -> Option<usize> {
        let root = root.join(".").canonicalize().ok()?;
        let path = root.join(file).canonicalize().ok()?;
        if !path.starts_with(root) || !path.is_file() {
            return None;
        }
        if let Some(&i) = self.paths.get(&path) {
            return Some(i);
        }
        let bytes = fs::read(&path).ok()?;
        let mime = match bytes.as_slice() {
            [137, 80, 78, 71, 13, 10, 26, 10, ..] => "image/png",
            [255, 216, 255, ..] => "image/jpeg",
            _ => return None,
        };
        let view = self.view(bytes);
        let i = self.images.len();
        self.images.push(json!({"bufferView":view,"mimeType":mime}));
        self.paths.insert(path, i);
        Some(i)
    }

    /// [EXT_mesh_gpu_instancing](https://github.com/KhronosGroup/glTF/tree/main/extensions/2.0/Vendor/EXT_mesh_gpu_instancing)
    fn place(&mut self, node: &Node, mesh: usize, local: Aabb, expand: bool) -> Result<()> {
        let id = &node.id;
        if node.instances.is_empty() {
            return invalid(id, "provide at least one transform per node");
        }
        self.report.instances += node.instances.len();
        let half = DVec3::from(local.size()) * 0.5;
        let center = DVec3::from(local.min) + half;
        let mut bounds = Aabb::EMPTY;
        let (mut ts, mut rs, mut ss) = (vec![], vec![], vec![]);
        for transform in &node.instances {
            let m = matrix(id, transform)?;
            let mid = m.transform_point3(center);
            let radius = m.abs().transform_vector3(half);
            let b = Aabb {
                min: (mid - radius).into(),
                max: (mid + radius).into(),
            };
            if expand || node.instances.len() == 1 {
                self.nodes.push(
                    json!({"name":id,"mesh":mesh,"matrix":m.as_mat4().to_cols_array(),
                    "extras":{"vastu_id":id,"bounds_m":b}}),
                );
            } else {
                bounds = bounds.union(&b);
                let (s, r, t) = m.to_scale_rotation_translation();
                ts.push(t.as_vec3().to_array());
                rs.push(r.as_quat().to_array());
                ss.push(s.as_vec3().to_array());
            }
        }
        if !ts.is_empty() {
            self.instanced = true;
            let attrs = json!({"TRANSLATION":self.vectors(&ts),"ROTATION":self.vectors(&rs),
                "SCALE":self.vectors(&ss)});
            self.nodes.push(
                json!({"name":id,"mesh":mesh,"extras":{"vastu_id":id,"bounds_m":bounds},
                "extensions":{(EXT):{"attributes":attrs}}}),
            );
        }
        Ok(())
    }
}

fn convert([x, y, z]: [f64; 3]) -> DVec3 {
    DVec3::new(x, z, -y)
}

fn matrix(id: &str, transform: &Transform) -> Result<DMat4> {
    let basis = DMat4::from_cols(DVec4::X, -DVec4::Z, DVec4::Y, DVec4::W);
    let m = basis * DMat4::from_cols_array_2d(&transform.cols) * basis.transpose();
    let [x, y, z] = [m.x_axis, m.y_axis, m.z_axis].map(|v| v.truncate().normalize_or_zero());
    if !m.as_mat4().is_finite()
        || m.row(3) != DVec4::W
        || [m.x_axis, m.y_axis, m.z_axis]
            .iter()
            .any(|v| !(f32::MIN_POSITIVE..=f32::MAX).contains(&(v.length() as f32)))
        || x.dot(y).abs().max(x.dot(z).abs()).max(y.dot(z).abs()) > 1e-8
    {
        return invalid(id, "use finite TRS with nonzero scale and no shear");
    }
    Ok(m)
}

fn camera(cam: &Camera, cameras: &mut Vec<Value>) -> Result<Value> {
    let eye = convert(cam.position);
    let dir = (convert(cam.target) - eye).normalize_or_zero();
    let fov = cam.vertical_fov_deg.to_radians() as f32;
    if !eye.as_vec3().is_finite() || dir == DVec3::ZERO || !(0. < fov && fov < std::f32::consts::PI)
    {
        return invalid(&cam.id, "use distinct finite points and FOV in (0,180)");
    }
    let vertical = dir.y.abs() > 0.999999;
    let up = if vertical { -DVec3::Z } else { DVec3::Y };
    let pose = DMat4::look_to_rh(eye, dir, up).inverse();
    let index = cameras.len();
    let perspective = json!({"yfov":fov,"znear":0.01});
    cameras.push(json!({"name":cam.id,"type":"perspective","perspective":perspective}));
    let point = eye.to_array();
    Ok(
        json!({"name":cam.id,"camera":index,"matrix":pose.as_mat4().to_cols_array(),
        "extras":{"vastu_id":cam.id,"bounds_m":{"min":point,"max":point}}}),
    )
}
