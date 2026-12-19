//! Headless software rendering and cross-backend image comparison.

#![cfg(not(target_arch = "wasm32"))]

#[path = "../examples/common/mod.rs"]
mod common;

use glam::Vec3;
use image::RgbaImage;
use vastu_mesh::{Material, Scene, Transform};
use vastu_render::{RenderError, RenderOptions, cpu};

#[test]
fn cpu_pixels_are_deterministic_and_show_sky_ground_geometry_and_shadow() -> Result<(), RenderError>
{
    let mut scene = common::scene();
    scene.meshes.get_mut("ground").unwrap().material_slots = vec!["lawn".into()];
    scene.materials.insert(
        "lawn".into(),
        Material {
            base_color: [0.43, 0.58, 0.16, 1.0],
            ..Material::default()
        },
    );
    let render = || cpu::render(&scene, "main", 257, 255, &RenderOptions::default());
    let one = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let four = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    let (first, report) = one.install(render)?;
    let (second, _) = four.install(render)?;
    assert_eq!(first, second);
    assert_eq!(first.dimensions(), (257, 255));
    assert_eq!(report.triangles_drawn, 14);
    assert_eq!(report.draw_calls, 2);
    assert!(report.gpu_adapter.is_empty());
    assert!(report.warnings.is_empty());

    let luma = |pixel: &image::Rgba<u8>| {
        Vec3::new(pixel[0] as f32, pixel[1] as f32, pixel[2] as f32)
            .dot(Vec3::new(0.2126, 0.7152, 0.0722))
    };
    let n = (first.width() * first.height()) as f32;
    let mean = first.pixels().map(luma).sum::<f32>() / n;
    let variance = first
        .pixels()
        .map(|p| (luma(p) - mean).powi(2))
        .sum::<f32>()
        / n;
    assert!(variance > 400., "luma variance: {variance}");
    let sky = first[(128, 8)];
    let ground = first[(207, 166)];
    let shadow = first[(49, 166)];
    assert!(sky[2] > sky[1] && sky[1] > sky[0], "sky: {sky:?}");
    assert!(
        ground[1] > ground[0] && ground[0] > ground[2],
        "ground: {ground:?}"
    );
    assert!(
        ground[0].saturating_sub(shadow[0]) > 30,
        "ground: {ground:?}, shadow: {shadow:?}"
    );
    assert_ne!(first[(128, 128)], ground);
    Ok(())
}

#[test]
fn cpu_instancing_mirroring_and_cutouts() -> Result<(), RenderError> {
    let mut scene = common::scene();
    let render = |scene: &Scene| cpu::render(scene, "main", 160, 96, &RenderOptions::default());
    let (original, _) = render(&scene)?;
    let reflected = Transform::translation([2.5, 0., 0.]).mul(&Transform::scale([-1., 1., 1.]));
    scene.nodes[0].instances.push(reflected);
    let (instanced, report) = render(&scene)?;
    assert_ne!(original, instanced);
    assert_eq!(report.triangles_drawn, 26);
    assert_eq!(report.draw_calls, 2);

    let mut ground = scene.clone();
    ground.nodes.remove(0);
    let (empty, _) = render(&ground)?;
    let clay = scene.materials.get_mut("clay").unwrap();
    clay.base_color[3] = 0.1;
    clay.alpha_cutoff = Some(0.5);
    let (cutout, _) = render(&scene)?;
    assert_eq!(cutout, empty);
    Ok(())
}

#[test]
fn cpu_validates_the_same_inputs_as_gpu() {
    let mut scene = common::scene();
    let options = RenderOptions::default();
    let invalid = |result: Result<(RgbaImage, _), _>, location: &str| {
        let error = result.unwrap_err();
        assert!(matches!(error, RenderError::Invalid(_)));
        assert!(error.to_string().contains(location), "{error}");
    };
    invalid(cpu::render(&scene, "main", 0, 5, &options), "resolution");
    invalid(cpu::render(&scene, "missing", 5, 5, &options), "camera");
    scene.meshes.get_mut("box").unwrap().indices[0] = 99;
    invalid(cpu::render(&scene, "main", 5, 5, &options), "triangle");
}

#[test]
fn cpu_matches_gpu_when_an_adapter_is_present() -> Result<(), RenderError> {
    let scene = common::scene();
    let options = RenderOptions::default();
    let (gpu, _) = match vastu_render::render(&scene, "main", 384, 256, &options) {
        Err(error @ RenderError::NoAdapter) => {
            eprintln!("Skipping GPU SSIM comparison: {error}");
            return Ok(());
        }
        result => result?,
    };
    let (cpu, _) = cpu::render(&scene, "main", 384, 256, &options)?;
    let similarity = vastu_verify::image_diff(&cpu, &gpu).unwrap().ssim;
    assert!(similarity >= 0.85, "CPU / GPU SSIM: {similarity:.4}");
    Ok(())
}

fn glass_test(gpu: bool) -> Result<(), RenderError> {
    use vastu_mesh::{Mesh, Node};
    let mut scene = common::scene();
    scene.cameras[0].position = [0., -7., 1.];
    scene.cameras[0].target = [0., 0., 1.];
    let sample = |s: &Scene| -> Result<[u8; 4], RenderError> {
        let render = if gpu {
            vastu_render::render
        } else {
            cpu::render
        };
        Ok(render(s, "main", 65, 65, &RenderOptions::default())?.0[(32, 32)].0)
    };
    let bare = sample(&scene)?;
    for (name, y, color) in [
        ("blue", -3., [0.02, 0.1, 1., 0.25]),
        ("green", -2., [0.02, 1., 0.02, 0.35]),
    ] {
        scene.materials.insert(
            name.into(),
            Material {
                base_color: color,
                ..Default::default()
            },
        );
        scene.meshes.insert(
            name.into(),
            Mesh {
                positions: vec![[-2., 0., 0.], [2., 0., 0.], [2., 0., 3.], [-2., 0., 3.]],
                indices: vec![0, 1, 2, 0, 2, 3],
                material_slots: vec![name.into()],
                ..Default::default()
            },
        );
        scene.nodes.push(Node {
            id: name.into(),
            mesh: name.into(),
            instances: vec![Transform::translation([0., y, 0.])],
        });
    }
    let tinted = sample(&scene)?;
    assert!(
        tinted[0] < bare[0] && tinted[0] > bare[0] / 2 && tinted[2] > bare[2],
        "{bare:?} -> {tinted:?}"
    );
    scene.nodes.swap(2, 3);
    assert_eq!(tinted, sample(&scene)?);
    scene.nodes[2].instances[0] = Transform::translation([0., -4., 0.]);
    let swapped = sample(&scene)?;
    assert!(swapped[1] > tinted[1] && swapped[2] < tinted[2]);
    scene.materials.get_mut("clay").unwrap().base_color = [0.02, 0.02, 0.02, 1.];
    assert!(sample(&scene)?[0] + 20 < swapped[0]);
    Ok(())
}

#[test]
fn cpu_glass_blends_in_depth_order_over_opaque_objects() -> Result<(), RenderError> {
    glass_test(false)
}

#[test]
fn gpu_glass_blends_in_depth_order_when_available() -> Result<(), RenderError> {
    match glass_test(true) {
        Err(RenderError::NoAdapter) => {
            eprintln!("Skipping GPU glass readback: no adapter");
            Ok(())
        }
        result => result,
    }
}
