use crate::diagnostics as diag;
use std::{collections::BTreeMap, fs, path::Path};
use vastu_core::{Code, content_hash};
use vastu_material::{library, look_preset, sun_from_azimuth_elevation, sun_position};
use vastu_mesh::{Look, Material};
use vastu_schema::{self as schema, Color, SceneModel, Sun};

pub(crate) type Materials = BTreeMap<String, Material>;

#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub(crate) struct EnvironmentError {
    pub code: Code,
    pub node: String,
    message: String,
}

fn textures(m: &mut Material) -> [&mut Option<String>; 3] {
    [
        &mut m.base_color_texture,
        &mut m.normal_texture,
        &mut m.roughness_texture,
    ]
}

// Only inspect files under the asset root, matching the exporter's policy.
fn asset(root: &Path, file: &str) -> Option<std::path::PathBuf> {
    let root = root.canonicalize().ok()?;
    let path = root.join(file).canonicalize().ok()?;
    (path.starts_with(root) && path.is_file()).then_some(path)
}

pub(crate) fn texture_hashes(
    overrides: &[schema::Material],
    root: &Path,
) -> BTreeMap<String, Option<String>> {
    let mut paths = BTreeMap::new();
    let mut record = |file: &String| {
        paths.entry(file.clone()).or_insert_with(|| {
            let data = fs::read(asset(root, file)?).ok()?;
            Some(content_hash(&data))
        });
    };
    for m in library().values_mut() {
        for path in textures(m).into_iter().filter_map(|p| p.as_ref()) {
            record(path);
        }
    }
    for m in overrides {
        for path in [
            &m.base_color_texture,
            &m.normal_texture,
            &m.roughness_texture,
        ]
        .into_iter()
        .flatten()
        {
            record(path);
        }
    }
    paths
}

// IEC 61966-2-1 sRGB transfer function. Alpha is a linear coverage value.
fn color(value: &Color) -> Option<[f32; 4]> {
    let rgba = match value {
        Color::Linear([r, g, b]) => [*r, *g, *b, 1.],
        Color::Rgba(a) => *a,
        Color::Hex(s) => {
            let hex = s.strip_prefix('#')?;
            if !matches!(hex.len(), 6 | 8) || !hex.is_ascii() {
                return None;
            }
            let mut out = [1.; 4];
            for (i, item) in out.iter_mut().enumerate().take(hex.len() / 2) {
                let x = f64::from(u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?) / 255.;
                *item = if i == 3 {
                    x
                } else if x <= 0.04045 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                };
            }
            out
        }
    };
    rgba.iter()
        .all(|x| (0.0..=1.0).contains(x))
        .then(|| rgba.map(|x| x as f32))
}

pub(crate) fn materials(model: &SceneModel, root: &Path) -> Result<Materials, EnvironmentError> {
    let mut result = library();
    // The stock library is usable without the optional texture pack. Keep
    // explicit override paths even if absent so export reports missing assets.
    for m in result.values_mut() {
        for path in textures(m) {
            if path.as_ref().is_some_and(|p| asset(root, p).is_none()) {
                *path = None;
            }
        }
    }
    for input in &model.material {
        let invalid = |key| EnvironmentError {
            code: diag::FACTOR,
            node: input.id.clone(),
            message: format!("invalid {}.{key}", input.id),
        };
        let m = result.entry(input.id.clone()).or_default();
        if let Some(c) = &input.base_color {
            m.base_color = color(c).ok_or_else(|| invalid("base_color"))?;
        }
        if let Some(v) = input.roughness {
            m.roughness = v as f32;
        }
        if let Some(v) = input.metallic {
            m.metallic = v as f32;
        }
        if let Some(v) = input.tile_m {
            m.tile_m = v as f32;
            if !m.tile_m.is_finite() || m.tile_m <= 0. {
                return Err(invalid("tile_m"));
            }
        }
        if let Some(v) = input.alpha_cutoff {
            m.alpha_cutoff = Some(v as f32);
        }
        if let Some(v) = input.double_sided {
            m.double_sided = v;
        }
        let maps = [
            &input.base_color_texture,
            &input.normal_texture,
            &input.roughness_texture,
        ];
        for (slot, file) in textures(m).into_iter().zip(maps) {
            if file.is_some() {
                slot.clone_from(file);
            }
        }
    }
    Ok(result)
}

fn sunlight(model: &SceneModel, look: &schema::Look) -> Result<Option<(f64, f64)>, String> {
    if let Some(Sun::Angles(a)) = &look.sun {
        return Ok(Some((a.azimuth, a.elevation)));
    }
    let Some(date) = &look.date else {
        return Ok(look.sun_azimuth.zip(look.sun_elevation));
    };
    let origin = model
        .world
        .origin
        .as_ref()
        .ok_or("date and time require world.origin")?;
    let date_parts: Vec<_> = date.split('-').collect();
    let [year, month, day] = date_parts.as_slice() else {
        return Err("expected YYYY-MM-DD".into());
    };
    let date = (
        year.parse().map_err(|_| "invalid year")?,
        month.parse().map_err(|_| "invalid month")?,
        day.parse().map_err(|_| "invalid day")?,
    );
    let (h, m) = look
        .time
        .as_deref()
        .and_then(|v| v.split_once(':'))
        .ok_or("expected HH:MM")?;
    let hours: u32 = h.parse().map_err(|_| "invalid hour")?;
    let minutes: u32 = m.parse().map_err(|_| "invalid minute")?;
    if minutes >= 60 {
        return Err("minutes must be in 00..59".into());
    }
    sun_position(
        origin.lat,
        origin.lon,
        date,
        hours as f64 + minutes as f64 / 60.,
        look.utc_offset_hours.unwrap_or(0.),
    )
    .map(Some)
    .map_err(|e| e.to_string())
}

pub(crate) fn look(model: &SceneModel) -> Result<Look, String> {
    let preset = model
        .look
        .as_ref()
        .and_then(|l| match &l.sun {
            Some(Sun::Preset(p)) => Some(p),
            _ => l.preset.as_ref(),
        })
        .or(model.world.look.as_ref())
        .map_or("golden_hour", String::as_str);
    let mut result = look_preset(preset).map_err(|e| e.to_string())?;
    if let Some(l) = &model.look {
        if let Some((az, el)) = sunlight(model, l)? {
            result.sun_direction = sun_from_azimuth_elevation(az, el).map_err(|e| e.to_string())?;
        }
        if let Some(v) = l.exposure {
            result.exposure = v as f32;
            if !result.exposure.is_finite() || result.exposure <= 0. {
                return Err("use a positive finite exposure".into());
            }
        }
    }
    Ok(result)
}
