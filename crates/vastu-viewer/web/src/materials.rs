use image::RgbaImage;
use vastu_material::generate_material;
use vastu_mesh::Material;
use vastu_viewer::{Error, ViewerScene};

const SIDE: u32 = 256;
// VSCN v1 does not carry the world seed. Use a fixed material-library sample
// that also matches the seed of the Taj acceptance world.
const MATERIAL_SEED: u64 = 42;

/// Fill missing stock maps under the same factor rules as `vastu preview`.
pub(crate) fn generated_maps(
    key: &str,
    material: &mut Material,
    stock: Option<&Material>,
) -> Result<[Option<RgbaImage>; 3], vastu_material::Error> {
    let Some(stock) = stock else {
        return Ok([None, None, None]);
    };
    let base =
        material.base_color_texture.is_none() && material.base_color[..3] == stock.base_color[..3];
    let normal = material.normal_texture.is_none();
    let roughness = material.roughness_texture.is_none() && material.roughness == stock.roughness;
    if !(base || normal || roughness) {
        return Ok([None, None, None]);
    }
    let maps = generate_material(key, SIDE, MATERIAL_SEED)?;
    if base {
        material.base_color[..3].fill(1.0);
    }
    if roughness {
        material.roughness = 1.0;
    }
    Ok([
        base.then_some(maps.basecolor),
        normal.then_some(maps.normal),
        roughness.then_some(maps.roughness),
    ])
}

/// Decode the VSCN bytes referenced by a material into pixels for GPU upload.
pub(crate) fn embedded_map(world: &ViewerScene, path: &str) -> Result<RgbaImage, Error> {
    let bytes = world.textures.get(path).ok_or_else(|| {
        Error::Texture(path.into(), "scene has no embedded map at this path".into())
    })?;
    image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map(image::DynamicImage::into_rgba8)
        .map_err(|error| Error::Texture(path.into(), error.to_string()))
}
