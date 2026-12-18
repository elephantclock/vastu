//! Exercise the public API, including full readback on hosts with an adapter.

#[path = "../examples/common/mod.rs"]
mod common;

use image::{Rgba, RgbaImage};
use std::fs;
use vastu_mesh::{Material, Scene, Transform};
use vastu_render::{RenderError, RenderOptions, render_to_png, render_to_rgba};

struct Assets(RenderOptions);

impl Assets {
    fn new(label: &str) -> Self {
        let asset_root = format!("preview-test-{label}-{}", std::process::id()).into();
        fs::create_dir(&asset_root).unwrap();
        Self(RenderOptions { asset_root })
    }

    fn texel(&self, name: &str, color: [u8; 4]) {
        RgbaImage::from_pixel(1, 1, Rgba(color))
            .save(self.0.asset_root.join(name))
            .unwrap();
    }
}

impl Drop for Assets {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0.asset_root).unwrap();
    }
}

#[test]
fn invalid_inputs_are_rejected_before_device_discovery() {
    let options = RenderOptions::default();
    let check = |mutate: fn(&mut Scene), location: &str| {
        let mut scene = common::scene();
        mutate(&mut scene);
        let error = render_to_rgba(&scene, "main", 256, 256, &options).unwrap_err();
        assert!(matches!(error, RenderError::Invalid(_)));
        assert!(error.to_string().contains(location), "{error}");
    };
    check(|s| s.cameras[0].target = s.cameras[0].position, "camera");
    check(|s| s.cameras[0].vertical_fov_deg = 180.0, "camera");
    check(|s| s.look.sun_direction = [0.0; 3], "sun_direction");
    check(|s| s.look.fog_density = f32::NAN, "look");
    check(|s| s.nodes.clear(), "no geometry");
    check(|s| s.nodes[0].instances.clear(), "box");
    check(
        |s| s.nodes[0].instances[0] = Transform::scale([0.0; 3]),
        "transform",
    );
    check(
        |s| s.meshes.get_mut("box").unwrap().indices[0] = 2,
        "degenerate",
    );
    check(
        |s| s.meshes.get_mut("box").unwrap().indices[0] = 99,
        "triangle 0",
    );
    check(
        |s| s.meshes.get_mut("box").unwrap().positions[2][0] = f64::NAN,
        "vertex 2",
    );
    check(
        |s| s.meshes.get_mut("box").unwrap().normals.push([0.0; 3]),
        "normals",
    );
    check(
        |s| s.meshes.get_mut("box").unwrap().triangle_slots = vec![1; 12],
        "slot 1",
    );
    check(|s| s.materials.clear(), "clay");
    check(
        |s| s.materials.get_mut("clay").unwrap().metallic = 1.1,
        "clay",
    );
}

#[test]
fn sky_shadow_determinism_and_masked_instances() -> Result<(), RenderError> {
    let mut scene = common::scene();
    let assets = Assets::new("shadow");
    let options = &assets.0;
    let image = match render_to_rgba(&scene, "main", 256, 256, options) {
        Err(error @ RenderError::NoAdapter) => {
            eprintln!("Skipping sky and shadow readback: {error}");
            return Ok(());
        }
        result => result?,
    };
    let [red, green, blue, _] = image[(128, 8)].0;
    assert!(blue > green && green > red);
    assert_ne!(image[(128, 128)], image[(128, 8)]);
    // Sun from the east. Sample the ground at x ≈ -2.3 m and +2.3 m.
    let shadow = image[(49, 166)][0];
    let sunlit = image[(207, 166)][0];
    assert!(sunlit.saturating_sub(shadow) > 30, "{sunlit} vs {shadow}");

    let repeat = render_to_rgba(&scene, "main", 256, 256, options)?;
    assert!(
        image
            .iter()
            .zip(repeat.iter())
            .all(|(a, b)| a.abs_diff(*b) <= 1)
    );

    // Repeating the render with an absent map must reproduce the factor-only image.
    scene.materials.get_mut("clay").unwrap().base_color_texture = Some("mask.png".into());
    let out = options.asset_root.join("regression.png");
    let report = render_to_png(&scene, "main", 256, 256, &out, options)?;
    assert_eq!((report.width, report.height), (256, 256));
    assert_eq!(report.triangles_drawn, 14);
    assert_eq!(report.draw_calls, 2);
    assert_eq!(report.warnings.len(), 1);
    assert!(report.warnings[0].contains("mask.png"));
    let png = image::open(&out).unwrap().into_rgba8();
    assert_eq!(png.dimensions(), image.dimensions());
    assert!(
        image
            .iter()
            .zip(png.iter())
            .all(|(a, b)| a.abs_diff(*b) <= 1)
    );

    // Cutouts should remove both instances and their shadows, even with padded rows.
    assets.texel("mask.png", [0; 4]);
    scene.materials.get_mut("clay").unwrap().alpha_cutoff = Some(0.5);
    scene.nodes[0]
        .instances
        .push(Transform::translation([2.5, 0.0, 0.0]));
    let report = render_to_png(&scene, "main", 257, 256, &out, options)?;
    assert_eq!(report.triangles_drawn, 26);
    assert_eq!(report.draw_calls, 2);
    assert!(report.warnings.is_empty());
    let clear = image::open(&out).unwrap().into_rgba8();
    assert_eq!(clear.dimensions(), (257, 256));
    for x in [49, 128, 215] {
        assert!(clear[(x, 166)][0] > 190);
    }
    Ok(())
}

fn textured_plane() -> Scene {
    let mut scene = common::scene();
    scene.nodes.remove(0);
    scene.nodes[0].instances = vec![Transform::scale([-1.0, 1.0, 1.0])];
    scene.look.sun_direction = [0.0, 0.0, 1.0];
    scene.look.fog_density = 0.0;
    scene.cameras[0].position = [0.0, 0.0, 5.0];
    scene.cameras[0].target = [0.0; 3];

    let mesh = scene.meshes.get_mut("ground").unwrap();
    mesh.uvs = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    mesh.normals = vec![[0.0, 0.0, 1.0]; 4];
    mesh.material_slots = vec!["mapped".into(), "blue".into()];
    mesh.triangle_slots = vec![0, 1];
    scene.materials.insert(
        "mapped".into(),
        Material {
            base_color_texture: Some("red.png".into()),
            normal_texture: Some("normal.png".into()),
            roughness_texture: Some("roughness.png".into()),
            roughness: 1.0,
            ..Material::default()
        },
    );
    scene.materials.insert(
        "blue".into(),
        Material {
            base_color: [0.0, 0.0, 1.0, 1.0],
            ..Material::default()
        },
    );
    scene
}

#[test]
fn texture_channels_mirrors_and_vertical_cameras() -> Result<(), RenderError> {
    let assets = Assets::new("maps");
    let mut scene = textured_plane();
    assets.texel("red.png", [220, 20, 15, 255]);
    assets.texel("normal.png", [128, 128, 255, 255]);
    assets.texel("roughness.png", [255; 4]);
    let render = |scene: &Scene| render_to_rgba(scene, "main", 65, 65, &assets.0);
    let initial = match render(&scene) {
        Err(error @ RenderError::NoAdapter) => {
            eprintln!("Skipping texture readback: {error}");
            return Ok(());
        }
        result => result?,
    };
    let red = initial[(12, 50)];
    let blue = initial[(50, 12)];
    assert!(red[0] > red[2]);
    assert!(blue[2] > blue[0]);

    assets.texel("roughness.png", [50; 4]);
    let smooth = render(&scene)?;
    assert_ne!(smooth, initial);
    assets.texel("normal.png", [255, 128, 128, 255]);
    let tilted = render(&scene)?;
    assert!(tilted[(12, 50)][0] < smooth[(12, 50)][0]);

    scene.cameras[0].position[2] = -5.0;
    let culled = render(&scene)?;
    scene.materials.get_mut("mapped").unwrap().double_sided = true;
    assert_ne!(culled, render(&scene)?);

    // Uniformly scaling the geometry and camera preserves a fog-free projected image.
    scene.cameras[0].position[2] = 6000.0;
    scene.nodes[0].instances[0] = Transform::scale([-1200.0, 1200.0, 1.0]);
    let distant = render(&scene)?;
    for channel in 0..4 {
        assert!(distant[(50, 12)][channel].abs_diff(blue[channel]) <= 1);
    }
    let invalid_path = &assets.0.asset_root;
    assert!(matches!(
        render_to_png(&scene, "main", 65, 65, invalid_path, &assets.0),
        Err(RenderError::Png(..))
    ));
    Ok(())
}

#[test]
fn sun_disc_fog_and_exposure_follow_the_look() -> Result<(), RenderError> {
    let mut scene = common::scene();
    scene.look.sun_direction = [0.0, 0.0, 1.0];
    scene.cameras[0].position = [0.0, 0.0, 5.0];
    scene.cameras[0].target = [0.0, 0.0, 6.0];
    let options = RenderOptions::default();
    let render = |scene: &Scene| render_to_rgba(scene, "main", 129, 129, &options);
    let sky = match render(&scene) {
        Err(error @ RenderError::NoAdapter) => {
            eprintln!("Skipping atmosphere readback: {error}");
            return Ok(());
        }
        result => result?,
    };
    // Looking up at noon, the sun should be brighter than the adjacent zenith.
    assert!(sky[(64, 64)][0].saturating_sub(sky[(70, 64)][0]) > 60);

    scene.cameras[0].target = [0.0; 3];
    scene.look.fog_density = 0.0;
    let clear = render(&scene)?;
    scene.look.fog_density = 4.0;
    let foggy = render(&scene)?;
    // Dense fog washes out the clay box and ground to the same horizon colour.
    assert!(foggy[(64, 64)][2] > clear[(64, 64)][2]);
    assert_eq!(foggy[(64, 64)], foggy[(5, 5)]);

    scene.look.exposure = 0.0;
    let black = render(&scene)?;
    assert!(black.pixels().all(|pixel| pixel.0 == [0, 0, 0, 255]));
    Ok(())
}

#[test]
fn kilometre_scale_ground_preserves_the_near_shadow() -> Result<(), RenderError> {
    let mut scene = common::scene();
    let render = |s: &Scene| render_to_rgba(s, "main", 256, 256, &RenderOptions::default());
    let small = match render(&scene) {
        Err(error @ RenderError::NoAdapter) => {
            eprintln!("Skipping focused shadow readback: {error}");
            return Ok(());
        }
        result => result?,
    };
    // The same two-metre box and camera on a 1.6 km plane. The full-scene
    // map alone has metre-sized texels and loses the shadow under slope bias.
    scene.nodes[1].instances[0] = Transform::scale([800. / 9., 800. / 9., 1.]);
    let large = render(&scene)?;
    for x in [49, 207] {
        assert!(small[(x, 166)][0].abs_diff(large[(x, 166)][0]) <= 2);
    }
    assert!(large[(207, 166)][0].saturating_sub(large[(49, 166)][0]) > 30);
    Ok(())
}

#[test]
fn golden_sky_and_ground_meet_across_the_terrain_edge() -> Result<(), RenderError> {
    let mut scene = common::scene();
    scene.nodes.remove(0);
    scene.nodes[0].id = "terrain".into();
    let plane = scene.meshes.get_mut("ground").unwrap();
    plane.transform(&Transform::scale([800. / 9., 800. / 9., 1.]));
    plane.material_slots = vec!["terrain_grass".into()];
    scene.materials.insert(
        "terrain_grass".into(),
        Material {
            base_color: [0.12, 0.24, 0.054, 1.],
            ..Material::default()
        },
    );
    scene.look = vastu_mesh::Look {
        sun_direction: [-0.683, -0.683, 0.259],
        sun_color: [1., 0.62, 0.32],
        sun_intensity: 3.9,
        sky_color: [0.91, 0.56, 0.31],
        fog_density: 0.00016,
        exposure: 1.22,
    };
    scene.cameras[0].position = [0., 0., 165.];
    scene.cameras[0].target = [0., 400., 165.];
    let image = match render_to_rgba(&scene, "main", 257, 257, &RenderOptions::default()) {
        Err(error @ RenderError::NoAdapter) => {
            eprintln!("Skipping terrain readback: {error}");
            return Ok(());
        }
        result => result?,
    };
    let top = image[(128, 4)];
    let horizon = image[(128, 128)];
    assert!(top[2].saturating_sub(top[0]) > 35, "{top:?}");
    assert!(horizon[0] > horizon[1] && horizon[1] > horizon[2]);
    // At 52 degrees vertical FOV the edge lies 54.3 pixels below centre.
    for y in 180..185 {
        for c in 0..3 {
            let jump = image[(128, y)][c].abs_diff(image[(128, y + 1)][c]);
            assert!(jump < 8, "terrain seam at row {y}, channel {c}: {jump}");
        }
    }
    Ok(())
}

#[test]
fn water_reflects_the_sky_with_fixed_ripples_even_without_maps() -> Result<(), RenderError> {
    let mut scene = common::scene();
    scene.nodes.remove(0);
    scene.cameras[0].position = [0., -7., 1.2];
    scene.cameras[0].target = [0., 0., 1.2];
    let water = Material {
        base_color: [0.025, 0.15, 0.19, 0.55],
        roughness: 0.065,
        ..Material::default()
    };
    scene.materials.insert("water".into(), water.clone());
    scene.materials.insert("paint".into(), water);
    scene.meshes.get_mut("ground").unwrap().material_slots = vec!["water".into()];
    let render = |s: &Scene| render_to_rgba(s, "main", 257, 257, &RenderOptions::default());
    let reflected = match render(&scene) {
        Err(error @ RenderError::NoAdapter) => {
            eprintln!("Skipping water readback: {error}");
            return Ok(());
        }
        result => result?,
    };
    let repeat = render(&scene)?;
    assert!(
        reflected
            .iter()
            .zip(repeat.iter())
            .all(|(a, b)| a.abs_diff(*b) <= 1)
    );
    scene.meshes.get_mut("ground").unwrap().material_slots = vec!["paint".into()];
    let painted = render(&scene)?;
    // At grazing incidence water is much brighter than an identical pigment.
    assert!(reflected[(128, 158)][0].saturating_sub(painted[(128, 158)][0]) > 50);
    let row = (86..170).map(|x| reflected[(x, 185)][0]);
    assert!(row.clone().max().unwrap() - row.min().unwrap() > 5);
    Ok(())
}
