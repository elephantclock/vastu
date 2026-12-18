use crate::{Compiled, problem, usage};
use serde_json::json;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use vastu_core::{Report, content_hash};
use vastu_mesh::{Material, Scene};
use vastu_render::{RenderError, RenderOptions};

#[derive(clap::Args)]
pub(super) struct Options {
    #[arg(long, conflicts_with = "all")]
    camera: Option<String>,
    #[arg(long)]
    all: bool,
    #[arg(long, default_value = "1600x900")]
    size: String,
    #[arg(long, default_value = ".vastu/preview")]
    out: PathBuf,
}

const SIDE: u32 = 256;

fn missing_maps(m: &Material, stock: &Material) -> [bool; 3] {
    [
        m.base_color_texture.is_none() && m.base_color[..3] == stock.base_color[..3],
        m.normal_texture.is_none(),
        m.roughness_texture.is_none() && m.roughness == stock.roughness,
    ]
}

pub(super) fn generated_bytes(m: &Material, stock: &Material) -> usize {
    let maps = missing_maps(m, stock)
        .into_iter()
        .filter(|missing| *missing)
        .count();
    maps * 4 * SIDE as usize * SIDE as usize
}

// Use content-addressed subdirectories so generating preview maps neither
// invalidates geometry cache keys nor replaces artist-supplied stock maps.
pub(super) fn textures(scene: &mut Scene, root: &Path, seed: u64) -> Result<(), String> {
    let library = vastu_material::library();
    let used: BTreeSet<_> = scene
        .meshes
        .values()
        .flat_map(|m| &m.material_slots)
        .collect();
    for name in used {
        let (Some(stock), Some(m)) = (library.get(name), scene.materials.get_mut(name)) else {
            continue;
        };
        let [use_base, use_normal, use_rough] = missing_maps(m, stock);
        if !(use_base || use_normal || use_rough) {
            continue;
        }
        let key = content_hash(
            &serde_json::to_vec(&("preview/v1", name, seed, SIDE, &m))
                .map_err(|e| e.to_string())?,
        );
        let dir = format!("generated/{key}/{name}");
        let paths = ["basecolor", "normal", "roughness"].map(|map| format!("{dir}/{map}.png"));
        if paths.iter().any(|p| !root.join(p).is_file()) {
            let set =
                vastu_material::generate_material(name, SIDE, seed).map_err(|e| e.to_string())?;
            fs::create_dir_all(root.join(&dir)).map_err(|e| e.to_string())?;
            for (path, map) in paths.iter().zip([set.basecolor, set.normal, set.roughness]) {
                let path = root.join(path);
                let temp = path.with_extension(format!("{}.png", std::process::id()));
                map.save(&temp).map_err(|e| e.to_string())?;
                fs::rename(temp, path).map_err(|e| e.to_string())?;
            }
        }
        let [base, normal, rough] = paths;
        // The procedural maps already encode the stock colour and roughness.
        if use_base {
            m.base_color_texture = Some(base);
            m.base_color[..3].fill(1.);
        }
        if use_normal {
            m.normal_texture = Some(normal);
        }
        if use_rough {
            m.roughness_texture = Some(rough);
            m.roughness = 1.;
        }
    }
    Ok(())
}

fn save_preview(image: &image::RgbaImage, path: &Path) -> Result<(), RenderError> {
    if image.pixels().all(|pixel| pixel.0[..3] == [0; 3]) {
        return Err(RenderError::Gpu(
            "readback contains only black pixels".into(),
        ));
    }
    image
        .save_with_format(path, image::ImageFormat::Png)
        .map_err(|e| RenderError::Png(path.into(), e))
}

pub(super) fn render(mut input: Compiled<'_>, options: Options) -> Report {
    let Some((w, h)) = options
        .size
        .split_once('x')
        .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
        .filter(|&(w, h)| w > 0 && h > 0)
    else {
        return usage(
            "preview",
            "specify positive pixel dimensions, e.g. --size 1600x900".into(),
        );
    };
    let cameras: Vec<_> = if options.all {
        input.scene.cameras.iter().map(|c| c.id.clone()).collect()
    } else {
        options
            .camera
            .or_else(|| input.model.camera.first().map(|c| c.id.clone()))
            .into_iter()
            .collect()
    };
    if cameras.is_empty()
        || cameras
            .iter()
            .any(|id| !input.scene.cameras.iter().any(|c| c.id == *id))
    {
        return usage(
            "preview",
            format!("choose an existing camera, requested {cameras:?}"),
        );
    }
    let out = input.root.join(options.out);
    let opts = RenderOptions {
        asset_root: input.root.join(".vastu/library"),
    };
    let io = |path: &Path, e: String| {
        Report::new(
            "preview",
            json!({}),
            vec![problem(
                "E-ENV-002",
                &path.to_string_lossy(),
                None,
                e,
                "Check the output directory and available disk space.",
            )],
        )
    };
    if let Err(e) = fs::create_dir_all(&out) {
        return io(&out, e.to_string());
    }
    if let Err(e) = textures(&mut input.scene, &opts.asset_root, input.model.world.seed) {
        return io(&opts.asset_root, e);
    }
    let mut images = Vec::new();
    let mut ds = Vec::new();
    for id in cameras {
        let path = out.join(format!("{id}.png"));
        let result =
            vastu_render::render(&input.scene, &id, w, h, &opts).and_then(|(pixels, report)| {
                save_preview(&pixels, &path)?;
                Ok(report)
            });
        match result {
            Ok(r) => {
                for warning in r.warnings {
                    ds.push(problem(
                        "W-TEXTURE",
                        &opts.asset_root.to_string_lossy(),
                        Some(&id),
                        warning,
                        "Supply a readable PNG or JPEG.",
                    ));
                }
                images.push(json!({"camera":id,"path":path,"width":w,"height":h,"triangles":r.triangles_drawn,"draw_calls":r.draw_calls,"gpu_adapter":r.gpu_adapter,"millis":r.millis}));
            }
            Err(e) => {
                let (code, fix) = match e {
                    RenderError::NoAdapter => (
                        "E-GPU-001",
                        "Enable Metal, Vulkan or DX12 and run preview on a host with a GPU adapter.",
                    ),
                    RenderError::Gpu(_) => ("E-GPU-002", "Check the GPU driver and device limits."),
                    RenderError::Invalid(_) => (
                        "E-RENDER-001",
                        "Check camera, image dimensions and geometry at render precision.",
                    ),
                    RenderError::Png(..) => ("E-PNG", "Check the destination and available space."),
                };
                ds.push(problem(code, &path.to_string_lossy(), Some(&id), e, fix));
                break;
            }
        }
    }
    Report::new(
        "preview",
        json!({"world":input.scene.name,"images":images}),
        ds,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_black_readback_is_an_error_before_encoding() {
        let pixels = image::RgbaImage::from_pixel(8, 4, image::Rgba([0, 0, 0, 255]));
        let result = save_preview(&pixels, Path::new("unused.png"));
        assert!(matches!(result, Err(RenderError::Gpu(_))));
    }
}
