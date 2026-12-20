#![cfg_attr(test, allow(clippy::disallowed_methods))] // test-only expectations; build code uses vastu_math
//! Linear PBR materials, daylight and reproducible architectural ornament.
mod ornaments;
mod procedural;
mod sun;
#[cfg(test)]
mod tests;

pub use ornaments::{generate_ornaments, make_tileable_check};
pub use procedural::{TextureSet, generate_library, generate_material};
use std::{collections::BTreeMap, fs, path::Path};
pub use sun::{look_preset, sun_from_azimuth_elevation, sun_position};
use vastu_mesh::Material;

/// Diagnostic with the offending location and a recovery hint.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Unknown material key.
    #[error("E-MAT-001 material '{0}' unknown. Choose a key from library().")]
    Material(String),
    /// Unknown look key.
    #[error("E-MAT-002 look '{0}' unknown. Use golden_hour, midday, overcast or dusk.")]
    Look(String),
    /// Invalid solar coordinates, date or time.
    #[error("E-MAT-003 sun.{0}")]
    Sun(&'static str),
    /// File or directory access failed.
    #[error("E-MAT-004 {0}: {1}. Check path and permissions.")]
    Io(std::path::PathBuf, #[source] std::io::Error),
    /// The caller must specify one output directory.
    #[error("E-MAT-007 output path invalid. Pass one nonempty directory.")]
    OutputPath,
    /// Image encoding or output failed.
    #[error("E-MAT-005 {0}: {1}. Check write access and free space.")]
    Png(std::path::PathBuf, #[source] image::ImageError),
    /// Too few neighbours to measure.
    #[error("E-MAT-006 seam check needs an image at least 2×2. Supply a larger tile.")]
    SmallTile,
    /// Unsupported procedural texture dimensions.
    #[error("E-MAT-008 texture size {0} invalid. Choose a side length of 16 to 4096 pixels.")]
    TextureSize(u32),
}

/// Core factors in linear RGBA, with texture names relative to `assets/library`.
pub fn library() -> BTreeMap<String, Material> {
    let mut map = scenery_library();
    for (name, rgb, roughness, tile_m) in [
        ("render", [0.84, 0.745, 0.56], 0.81, 2.),
        ("concrete", [0.43, 0.40, 0.36], 0.88, 2.),
        ("block", [0.39, 0.34, 0.30], 0.85, 1.),
        ("insulation", [0.88, 0.62, 0.25], 0.91, 1.),
        ("tiles_floor", [0.62, 0.57, 0.49], 0.32, 1.2),
        ("porcelain_white", [0.91, 0.92, 0.93], 0.15, 1.),
        ("aluminium", [0.09, 0.105, 0.12], 0.27, 0.5),
        ("wood_door", [0.20, 0.074, 0.029], 0.42, 1.5),
        ("marble_floor", [0.79, 0.75, 0.66], 0.23, 3.),
    ] {
        map.insert(
            name.into(),
            Material {
                base_color: [rgb[0], rgb[1], rgb[2], 1.],
                roughness,
                tile_m,
                metallic: if name == "aluminium" { 0.92 } else { 0. },
                base_color_texture: Some(format!("{name}/basecolor.png")),
                normal_texture: Some(format!("{name}/normal.png")),
                roughness_texture: Some(format!("{name}/roughness.png")),
                ..Default::default()
            },
        );
    }
    // Building services (vastu-services runs): flat practice colours, no textures. Cold blue,
    // hot red, drainage brown, vent grey, rainwater dark grey, condensate light blue,
    // refrigerant copper, galvanised ducts, LV orange, data green, fire alarm red.
    for (name, rgb, roughness, metallic) in [
        ("svc_cold_water", [0.03, 0.18, 0.75], 0.45, 0.),
        ("svc_hot_water", [0.75, 0.04, 0.03], 0.45, 0.),
        ("svc_drainage", [0.30, 0.20, 0.12], 0.6, 0.),
        ("svc_vent", [0.40, 0.40, 0.40], 0.6, 0.),
        ("svc_rainwater", [0.12, 0.12, 0.13], 0.6, 0.),
        ("svc_condensate", [0.35, 0.65, 0.85], 0.45, 0.),
        ("svc_refrigerant", [0.70, 0.35, 0.16], 0.35, 0.9),
        ("svc_duct", [0.62, 0.64, 0.65], 0.4, 0.8),
        ("svc_power", [0.90, 0.40, 0.02], 0.6, 0.),
        ("svc_data", [0.05, 0.50, 0.15], 0.6, 0.),
        ("svc_fire_alarm", [0.85, 0.01, 0.01], 0.6, 0.),
        ("svc_circuit", [0.95, 0.75, 0.10], 0.6, 0.),
    ] {
        map.insert(
            name.into(),
            Material {
                base_color: [rgb[0], rgb[1], rgb[2], 1.],
                roughness,
                metallic,
                tile_m: 1.,
                ..Default::default()
            },
        );
    }
    let glass = map.get_mut("glass").expect("stock glazing");
    glass.base_color = [0.26, 0.55, 0.71, 0.25];
    // Panes are thin closed solids. Blend only the face towards the eye.
    glass.double_sided = false;
    map
}

/// Original material set for legacy scenery, whose hashes include every library entry.
pub fn scenery_library() -> BTreeMap<String, Material> {
    let mut map = BTreeMap::new();
    for (name, base_color, roughness, tile_m) in [
        // Broaden the GGX highlight on curved stone while keeping the dome
        // slightly more polished than the shafts and carved facade.
        ("white_marble", [0.82, 0.79, 0.73, 1.0], 0.38, 3.0),
        ("marble_dome", [0.86, 0.84, 0.79, 1.0], 0.35, 5.0),
        ("red_sandstone", [0.43, 0.117, 0.066, 1.0], 0.82, 3.0),
        ("paving_red", [0.32, 0.088, 0.048, 1.0], 0.75, 2.0),
        ("path_tiles", [0.51, 0.37, 0.26, 1.0], 0.68, 1.2),
        ("lawn", [0.071, 0.22, 0.031, 1.0], 0.89, 3.0),
        ("terrain_grass", [0.12, 0.24, 0.054, 1.0], 0.91, 5.0),
        ("terrain_dry", [0.29, 0.18, 0.079, 1.0], 0.94, 4.0),
        ("terrain_sand", [0.59, 0.43, 0.24, 1.0], 0.86, 4.0),
        ("bark", [0.113, 0.059, 0.029, 1.0], 0.93, 1.5),
        ("foliage_cypress", [0.023, 0.092, 0.04, 1.0], 0.78, 1.0),
        ("foliage_broadleaf", [0.06, 0.21, 0.04, 1.0], 0.65, 1.0),
        ("foliage_palm", [0.083, 0.26, 0.052, 1.0], 0.58, 2.0),
        ("foliage_shrub", [0.055, 0.16, 0.025, 1.0], 0.73, 0.8),
        ("foliage_impostor", [0.048, 0.15, 0.04, 1.0], 0.77, 5.0),
        ("water", [0.025, 0.15, 0.19, 0.55], 0.065, 6.0),
        ("gold", [1.0, 0.766, 0.336, 1.0], 0.19, 0.5),
        ("glass", [0.85, 0.94, 0.97, 0.18], 0.05, 1.0),
        ("plaster", [0.72, 0.65, 0.54, 1.0], 0.84, 2.0),
        ("wood", [0.24, 0.104, 0.043, 1.0], 0.51, 1.5),
    ] {
        let leaves = name.starts_with("foliage_");
        let material = Material {
            base_color,
            roughness,
            tile_m,
            metallic: if name == "gold" { 1.0 } else { 0.0 },
            base_color_texture: Some(format!("{name}/basecolor.png")),
            normal_texture: Some(format!("{name}/normal.png")),
            roughness_texture: Some(format!("{name}/roughness.png")),
            alpha_cutoff: leaves.then_some(0.5),
            double_sided: leaves || name == "glass",
        };
        map.insert(name.to_owned(), material);
    }
    map
}

/// Resolve against the library directory. Keep relative paths for present files
/// and return one warning per unavailable map in base, normal, roughness order.
pub fn resolve(name: &str, asset_root: impl AsRef<Path>) -> Result<(Material, Vec<String>), Error> {
    let mut m = library()
        .remove(name)
        .ok_or_else(|| Error::Material(name.into()))?;
    let mut warnings = Vec::new();
    for slot in [
        &mut m.base_color_texture,
        &mut m.normal_texture,
        &mut m.roughness_texture,
    ] {
        if let Some(path) = slot {
            let file = asset_root.as_ref().join(&*path);
            match fs::metadata(&file) {
                Ok(info) if info.is_file() => continue,
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(Error::Io(file, e)),
                _ => warnings.push(format!("W-MAT-001 {path} unavailable. Install the map under the library root to enable it.")),
            }
            *slot = None;
        }
    }
    Ok((m, warnings))
}
