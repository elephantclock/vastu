use std::{collections::BTreeMap, io::Cursor};

use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use vastu_mesh::{Material, Scene};
use vastu_viewer::{Error, decode_scene, encode_with_textures};

#[path = "../src/materials.rs"]
mod materials;

#[test]
fn vscn_maps_decode_to_the_original_pixels_for_upload() {
    let paths = ["base.png", "normal.png", "roughness.png"].map(String::from);
    let mut scene = Scene::default();
    scene.materials.insert(
        "custom".into(),
        Material {
            base_color_texture: Some(paths[0].clone()),
            normal_texture: Some(paths[1].clone()),
            roughness_texture: Some(paths[2].clone()),
            ..Material::default()
        },
    );
    let sources = paths
        .each_ref()
        .into_iter()
        .enumerate()
        .map(|(i, path)| {
            let pixel = Rgba([i as u8 * 80, 128, 217, 255]);
            let image = RgbaImage::from_pixel(3, 2, pixel);
            (path, image)
        })
        .collect::<BTreeMap<_, _>>();
    let textures = sources
        .iter()
        .map(|(&path, image)| {
            let mut bytes = Cursor::new(Vec::new());
            DynamicImage::ImageRgba8(image.clone())
                .write_to(&mut bytes, ImageFormat::Png)
                .unwrap();
            (path.clone(), bytes.into_inner())
        })
        .collect();
    let world = decode_scene(&encode_with_textures(&scene, &textures).unwrap()).unwrap();
    let material = &world.scene.materials["custom"];
    for path in [
        &material.base_color_texture,
        &material.normal_texture,
        &material.roughness_texture,
    ] {
        let path = path.as_ref().unwrap();
        assert_eq!(
            &materials::embedded_map(&world, path).unwrap(),
            &sources[path]
        );
    }
    assert!(matches!(
        materials::embedded_map(&world, "missing.png"),
        Err(Error::Texture(..))
    ));
}

#[test]
fn stock_fallback_preserves_embedded_maps_and_overrides() {
    let stock = &vastu_material::library()["path_tiles"];
    let mut material = stock.clone();
    material.base_color_texture = None;
    material.normal_texture = None;
    material.roughness_texture = None;
    let [base, normal, roughness] =
        materials::generated_maps("path_tiles", &mut material, Some(stock)).unwrap();
    let preview = vastu_material::generate_material("path_tiles", 256, 42).unwrap();
    assert_eq!(base.unwrap(), preview.basecolor);
    assert_eq!(normal.unwrap(), preview.normal);
    assert_eq!(roughness.unwrap(), preview.roughness);
    assert_eq!(material.base_color, [1.; 4]);
    assert_eq!(material.roughness, 1.);

    let mut material = stock.clone();
    material.base_color_texture = None;
    material.base_color[0] = 0.25;
    material.roughness_texture = None;
    material.roughness = 0.5;
    let unchanged = material.clone();
    let maps = materials::generated_maps("path_tiles", &mut material, Some(stock)).unwrap();
    assert!(maps.iter().all(Option::is_none));
    assert_eq!(material, unchanged);
    assert!(
        materials::generated_maps("custom", &mut material, None)
            .unwrap()
            .iter()
            .all(Option::is_none)
    );
}
