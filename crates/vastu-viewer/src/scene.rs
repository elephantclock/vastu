use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use vastu_mesh::{Camera, Material, Mesh, Node, Scene};
use vastu_render::prepare;

use crate::Error;

const VERSION: [u8; 2] = 1u16.to_le_bytes();
const MAX_PAYLOAD: usize = 256 * 1024 * 1024;
const SCENE_MAGIC: &[u8; 4] = b"VSCN";
const PATCH_MAGIC: &[u8; 4] = b"VSPT";

/// A decoded scene and its PNG assets, keyed by material texture path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ViewerScene {
    /// The original scene data, including full precision positions and transforms.
    pub scene: Scene,
    /// PNG bytes embedded with the scene.
    pub textures: BTreeMap<String, Vec<u8>>,
}

/// A batch of keyed insertions, replacements and removals. `None` deletes a key.
/// Node order is preserved for replacements. New nodes appear in key order.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct Patch {
    /// Mesh changes keyed by mesh name.
    pub meshes: BTreeMap<String, Option<Mesh>>,
    /// Material changes keyed by material name.
    pub materials: BTreeMap<String, Option<Material>>,
    /// Placement changes keyed by node id.
    pub nodes: BTreeMap<String, Option<Node>>,
    /// PNG asset changes keyed by material texture path.
    pub textures: BTreeMap<String, Option<Vec<u8>>>,
}

/// Stable ids changed by applying a patch, for invalidating cached resources.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Mesh ids affected by the patch.
    pub meshes: BTreeSet<String>,
    /// Material ids affected by the patch.
    pub materials: BTreeSet<String>,
    /// Placement ids affected by the patch.
    pub nodes: BTreeSet<String>,
    /// Texture paths affected by the patch.
    pub textures: BTreeSet<String>,
}

fn format_error(location: &'static str, problem: impl ToString) -> Error {
    Error::Format(location, problem.to_string())
}

fn pack<T: Serialize>(magic: &[u8; 4], body: &T) -> Result<Vec<u8>, Error> {
    let data = postcard::to_allocvec(body).map_err(|e| format_error("payload", e))?;
    if data.len() > MAX_PAYLOAD {
        return Err(format_error("payload", "exceeds the 256 MiB decoded limit"));
    }
    let compressed = miniz_oxide::deflate::compress_to_vec_zlib(&data, 6);
    let mut bytes = Vec::with_capacity(10 + compressed.len());
    bytes.extend_from_slice(magic);
    bytes.extend_from_slice(&VERSION);
    bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
    bytes.extend(compressed);
    Ok(bytes)
}

fn unpack<T: DeserializeOwned>(magic: &[u8; 4], bytes: &[u8]) -> Result<T, Error> {
    if bytes.get(..4) != Some(magic) || bytes.get(4..6) != Some(&VERSION) {
        return Err(format_error("header", "unexpected magic or version"));
    }
    let length = bytes
        .get(6..10)
        .ok_or_else(|| format_error("header", "missing payload length"))?;
    let length = u32::from_le_bytes(length.try_into().unwrap()) as usize;
    if length > MAX_PAYLOAD {
        return Err(format_error("header", "exceeds the 256 MiB decoded limit"));
    }
    let data = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&bytes[10..], length)
        .map_err(|e| {
            format_error(
                "compressed payload",
                format!("invalid zlib data ({:?})", e.status),
            )
        })?;
    if data.len() != length {
        return Err(format_error(
            "payload",
            "decoded length differs from header",
        ));
    }
    let (value, tail) = postcard::take_from_bytes(&data).map_err(|e| format_error("payload", e))?;
    if !tail.is_empty() {
        return Err(format_error("payload", "trailing data"));
    }
    Ok(value)
}

/// Encode a deterministic full scene, embedding textures read beneath `asset_root`.
///
/// In a browser, use [`encode_with_textures`] to supply textures in memory.
pub fn encode_scene(scene: &Scene, asset_root: impl AsRef<Path>) -> Result<Vec<u8>, Error> {
    let textures = load_textures(scene, asset_root)?;
    encode_with_textures(scene, &textures)
}

/// Load the scene's texture references from the asset root as PNG bytes.
pub fn load_textures(
    scene: &Scene,
    asset_root: impl AsRef<Path>,
) -> Result<BTreeMap<String, Vec<u8>>, Error> {
    read_textures(scene, asset_root.as_ref(), None)
}

/// Encode a deterministic full scene from its in-memory PNG assets.
pub fn encode_with_textures(
    scene: &Scene,
    textures: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<u8>, Error> {
    validate_scene(scene, textures)?;
    #[derive(Serialize)]
    struct Borrowed<'a> {
        scene: &'a Scene,
        textures: &'a BTreeMap<String, Vec<u8>>,
    }
    pack(SCENE_MAGIC, &Borrowed { scene, textures })
}

/// Decode and validate a full scene and its embedded PNGs.
pub fn decode_scene(bytes: &[u8]) -> Result<ViewerScene, Error> {
    let decoded: ViewerScene = unpack(SCENE_MAGIC, bytes)?;
    validate_scene(&decoded.scene, &decoded.textures)?;
    Ok(decoded)
}

/// Encode a deterministic live patch. References are validated against the receiving scene.
pub fn encode_patch(patch: &Patch) -> Result<Vec<u8>, Error> {
    pack(PATCH_MAGIC, patch)
}

impl ViewerScene {
    /// Decode and atomically apply a patch, returning the ids it changed.
    ///
    /// A failure leaves the scene untouched. The camera controller lives independently.
    pub fn apply_patch(&mut self, bytes: &[u8]) -> Result<Changes, Error> {
        let mut patch: Patch = unpack(PATCH_MAGIC, bytes)?;
        validate_patch(self, &patch)?;
        let changes = Changes {
            meshes: apply_map(&mut self.scene.meshes, patch.meshes),
            materials: apply_map(&mut self.scene.materials, patch.materials),
            nodes: patch.nodes.keys().cloned().collect(),
            textures: apply_map(&mut self.textures, patch.textures),
        };
        self.scene
            .nodes
            .retain_mut(|node| match patch.nodes.remove(&node.id) {
                Some(Some(replacement)) => {
                    *node = replacement;
                    true
                }
                Some(None) => false,
                None => true,
            });
        self.scene.nodes.extend(patch.nodes.into_values().flatten());
        Ok(changes)
    }
}

fn apply_map<T>(
    map: &mut BTreeMap<String, T>,
    edits: BTreeMap<String, Option<T>>,
) -> BTreeSet<String> {
    let mut changed = BTreeSet::new();
    for (id, value) in edits {
        if let Some(value) = value {
            map.insert(id.clone(), value);
        } else {
            map.remove(&id);
        }
        changed.insert(id);
    }
    changed
}

fn after<'a, T>(
    map: &'a BTreeMap<String, T>,
    edits: &'a BTreeMap<String, Option<T>>,
    id: &str,
) -> Option<&'a T> {
    edits.get(id).map_or_else(|| map.get(id), Option::as_ref)
}

fn merged<'a, T>(
    map: &'a BTreeMap<String, T>,
    edits: &'a BTreeMap<String, Option<T>>,
) -> impl Iterator<Item = (&'a String, &'a T)> {
    map.iter().filter(|(id, _)| !edits.contains_key(*id)).chain(
        edits
            .iter()
            .filter_map(|(id, edit)| edit.as_ref().map(|v| (id, v))),
    )
}

fn validate_patch(base: &ViewerScene, patch: &Patch) -> Result<(), Error> {
    let scene = &base.scene;
    for (id, node) in &patch.nodes {
        if let Some(node) = node {
            if id != &node.id {
                return Err(Error::Invalid(format!(
                    "node {id:?}: patch key differs from node id"
                )));
            }
            validate_node(node, |id| after(&scene.meshes, &patch.meshes, id).is_some())?;
        }
    }
    for node in &scene.nodes {
        if !patch.nodes.contains_key(&node.id)
            && after(&scene.meshes, &patch.meshes, &node.mesh).is_none()
        {
            return Err(Error::Invalid(format!(
                "node {:?}: missing mesh {:?}",
                node.id, node.mesh
            )));
        }
    }
    for (id, mesh) in &patch.meshes {
        if let Some(mesh) = mesh {
            validate_mesh(id, mesh)?;
        }
    }
    for (id, mesh) in merged(&scene.meshes, &patch.meshes) {
        validate_slots(id, mesh, |key| {
            after(&scene.materials, &patch.materials, key).is_some()
        })?;
    }
    for (id, bytes) in &patch.textures {
        if let Some(bytes) = bytes {
            decode_png(id, bytes)?;
        }
    }
    for (id, mat) in merged(&scene.materials, &patch.materials) {
        validate_material(id, mat, |key| {
            after(&base.textures, &patch.textures, key).is_some()
        })?;
    }
    Ok(())
}

fn validate_scene(scene: &Scene, textures: &BTreeMap<String, Vec<u8>>) -> Result<(), Error> {
    for (id, mesh) in &scene.meshes {
        validate_mesh(id, mesh)?;
        validate_slots(id, mesh, |key| scene.materials.contains_key(key))?;
    }
    for (id, mat) in &scene.materials {
        validate_material(id, mat, |key| textures.contains_key(key))?;
    }
    for (id, bytes) in textures {
        decode_png(id, bytes)?;
    }
    let mut seen = BTreeSet::new();
    for node in &scene.nodes {
        if !seen.insert(&node.id) {
            return Err(Error::Invalid(format!("duplicate node {:?}", node.id)));
        }
        validate_node(node, |key| scene.meshes.contains_key(key))?;
    }
    seen.clear();
    let bounds = render_bounds(scene);
    let fallback = Camera {
        id: "default".into(),
        position: [1., -2., 1.],
        target: [0.; 3],
        vertical_fov_deg: 45.,
    };
    for camera in &scene.cameras {
        if !seen.insert(&camera.id) {
            return Err(Error::Invalid(format!("duplicate camera {:?}", camera.id)));
        }
        prepare::frame(&scene.look, bounds, camera, 1.0)?;
    }
    if scene.cameras.is_empty() {
        prepare::frame(&scene.look, bounds, &fallback, 1.0)?;
    }
    Ok(())
}

pub(crate) fn render_bounds(scene: &Scene) -> vastu_mesh::Aabb {
    let bounds = scene.bounds();
    if bounds.is_empty() {
        vastu_mesh::Aabb {
            min: [-1.; 3],
            max: [1.; 3],
        }
    } else {
        bounds
    }
}

fn validate_mesh(id: &str, mesh: &Mesh) -> Result<(), Error> {
    let vertices = prepare::pack_vertices(id, mesh)?;
    prepare::group_triangles(id, mesh, &vertices)?;
    Ok(())
}

fn validate_slots(id: &str, mesh: &Mesh, exists: impl Fn(&str) -> bool) -> Result<(), Error> {
    for slot in &mesh.material_slots {
        if !slot.is_empty() && !exists(slot) {
            return Err(Error::Invalid(format!(
                "mesh {id:?}: missing material {slot:?}"
            )));
        }
    }
    Ok(())
}

fn validate_node(node: &Node, exists: impl Fn(&str) -> bool) -> Result<(), Error> {
    if node.instances.is_empty() || !exists(&node.mesh) {
        return Err(Error::Invalid(format!(
            "node {:?}: missing mesh or instances",
            node.id
        )));
    }
    for transform in &node.instances {
        prepare::instance_matrix(&node.id, transform)?;
    }
    Ok(())
}

fn texture_paths(material: &Material) -> impl Iterator<Item = &String> {
    [
        &material.base_color_texture,
        &material.normal_texture,
        &material.roughness_texture,
    ]
    .into_iter()
    .flatten()
}

fn validate_material(
    id: &str,
    material: &Material,
    exists: impl Fn(&str) -> bool,
) -> Result<(), Error> {
    prepare::validate_material(id, material)?;
    if !material.tile_m.is_finite() || material.tile_m <= 0.0 {
        return Err(Error::Invalid(format!(
            "material {id:?}: tile size needs to be finite and positive"
        )));
    }
    for file in texture_paths(material) {
        if !exists(file) {
            return Err(Error::Texture(
                file.clone(),
                format!("missing asset for material {id:?}"),
            ));
        }
    }
    Ok(())
}

fn reader_limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(MAX_PAYLOAD as u64);
    limits
}

fn decode_png(file: &str, bytes: &[u8]) -> Result<DynamicImage, Error> {
    let mut reader = ImageReader::with_format(std::io::Cursor::new(bytes), ImageFormat::Png);
    reader.limits(reader_limits());
    reader
        .decode()
        .map_err(|e| Error::Texture(file.into(), e.to_string()))
}

pub(crate) fn read_textures(
    scene: &Scene,
    root: &Path,
    max_edge: Option<u32>,
) -> Result<BTreeMap<String, Vec<u8>>, Error> {
    let mut textures = BTreeMap::new();
    for file in scene.materials.values().flat_map(texture_paths) {
        if textures.contains_key(file) {
            continue;
        }
        let fail = |error: &dyn std::fmt::Display| Error::Texture(file.clone(), error.to_string());
        let relative = Path::new(file);
        if relative.is_absolute() {
            return Err(fail(&"expected an asset-root-relative path"));
        }
        let root = root.join(".").canonicalize().map_err(|e| fail(&e))?;
        let path = root.join(relative).canonicalize().map_err(|e| fail(&e))?;
        if !path.starts_with(&root) || !path.is_file() {
            return Err(fail(&"path must be a regular file inside the asset root"));
        }
        let mut reader = ImageReader::open(&path)
            .and_then(ImageReader::with_guessed_format)
            .map_err(|e| fail(&e))?;
        reader.limits(reader_limits());
        let mut image = reader.decode().map_err(|e| fail(&e))?;
        if let Some(edge) = max_edge
            && image.width().max(image.height()) > edge
        {
            image = image.resize(edge, edge, image::imageops::FilterType::Triangle);
        }
        let mut png = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut png, ImageFormat::Png)
            .map_err(|e| fail(&e))?;
        textures.insert(file.clone(), png.into_inner());
    }
    Ok(textures)
}
