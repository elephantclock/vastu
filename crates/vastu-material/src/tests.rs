use super::*;
use image::{GrayImage, Luma};
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};

#[test]
fn complete_linear_library() {
    let map = library();
    let names = "white_marble marble_dome red_sandstone paving_red path_tiles lawn terrain_grass
        terrain_dry terrain_sand bark foliage_cypress foliage_broadleaf foliage_palm foliage_shrub
        foliage_impostor water gold glass plaster wood";
    assert_eq!(map.len(), 20);
    for key in names.split_whitespace() {
        let m = &map[key];
        assert!(m.base_color.iter().all(|c| (0.0..=1.).contains(c)));
        assert!((0.04..=1.).contains(&m.roughness) && m.tile_m > 0.);
        assert_eq!(m.metallic, if key == "gold" { 1. } else { 0. });
        assert_eq!(m.alpha_cutoff.is_some(), key.starts_with("foliage_"));
    }
}

#[test]
fn missing_maps_keep_factors_and_warn() {
    let root = format!(".vastu/resolution-{}", std::process::id());
    fs::create_dir_all(format!("{root}/gold")).unwrap();
    fs::write(format!("{root}/gold/normal.png"), []).unwrap();
    let (m, warnings) = resolve("gold", &root).unwrap();
    assert_eq!(m.normal_texture.as_deref(), Some("gold/normal.png"));
    assert!(m.base_color_texture.is_none() && m.roughness_texture.is_none());
    assert_eq!(m.base_color, library()["gold"].base_color);
    assert_eq!(warnings.len(), 2);
    assert!(warnings[0].contains("gold/basecolor.png"));
    assert!(warnings[1].contains("gold/roughness.png"));
    assert!(resolve("unknown", &root).is_err());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn directions_and_presets() {
    let sun = |az, el| sun_from_azimuth_elevation(az, el).unwrap();
    assert_eq!(sun(0., 0.), [0., 1., 0.]);
    assert!((sun(90., 0.)[0] - 1.).abs() < 1e-12);
    for az in (-360..720).step_by(17) {
        for el in -90..=90 {
            let [x, y, z] = sun(az as f64, el as f64);
            assert!((x * x + y * y + z * z - 1.).abs() < 1e-12);
        }
    }
    let elevation = |name| {
        look_preset(name).unwrap().sun_direction[2]
            .asin()
            .to_degrees()
    };
    assert!((5.0..20.).contains(&elevation("golden_hour")));
    assert!(elevation("midday") > 60.);
    assert!(elevation("dusk") < elevation("overcast"));
    assert!(look_preset("unknown").is_err());
    assert!(sun_from_azimuth_elevation(f64::NAN, 0.).is_err());
    assert!(sun_from_azimuth_elevation(0., 91.).is_err());
}

#[test]
fn solar_reference_cases() {
    // Reda & Andreas, NREL/TP-560-34302, Appendix A, 12:30:30 MST.
    let (az, el) =
        sun_position(39.742476, -105.1786, (2003, 10, 17), 12.5 + 1. / 120., -7.).unwrap();
    assert!((az - 194.34024).abs() < 0.5 && (el - 39.88838).abs() < 0.5);
    for (date, noon, expected) in [
        ((2024, 3, 20), 12.12, 50.),
        ((2024, 6, 20), 12.03, 73.44),
        ((2024, 12, 21), 11.97, 26.56),
    ] {
        let (az, el) = sun_position(40., 0., date, noon, 0.).unwrap();
        assert!((az - 180.).abs() < 0.5 && (el - expected).abs() < 0.5);
    }
    let local = sun_position(-30., 78., (2024, 3, 1), 1., 5.5).unwrap();
    let utc = sun_position(-30., 78., (2024, 2, 29), 19.5, 0.).unwrap();
    assert!((local.0 - utc.0).abs() < 1e-8 && (local.1 - utc.1).abs() < 1e-8);
    assert!(sun_position(0., 0., (1900, 2, 29), 12., 0.).is_err());
    assert!(sun_position(91., 0., (2024, 1, 1), 12., 0.).is_err());
    assert!(sun_position(0., 0., (2024, 1, 1), 24., 0.).is_err());
}

#[test]
fn seam_metric_detects_discontinuities() {
    assert!(make_tileable_check(&GrayImage::new(1, 9)).is_err());
    assert_eq!(make_tileable_check(&GrayImage::new(8, 8)).unwrap(), 0.);
    let ramp = GrayImage::from_fn(9, 7, |_, y| Luma([y as u8]));
    assert_eq!(make_tileable_check(&ramp).unwrap(), 6.);
}

#[test]
fn reproducible_tiles_and_relief() {
    let root = format!(".vastu/ornaments-{}", std::process::id());
    let generate = |dir| {
        let path = Path::new(&root).join(dir);
        generate_ornaments(&path).unwrap();
        path
    };
    let (a, b) = (generate("a"), generate("b"));
    let hasher = BuildHasherDefault::<DefaultHasher>::default();
    let hash = |file| hasher.hash_one(fs::read(file).unwrap());
    for name in [
        "jali_mask",
        "water_ripple_normal",
        "pietra_dura",
        "carved_relief_normal",
        "carved_relief_height",
    ] {
        let file = format!("{name}.png");
        assert_eq!(hash(a.join(&file)), hash(b.join(&file)));
        let img = image::open(a.join(file)).unwrap();
        let size = if name == "pietra_dura" { 2048 } else { 1024 };
        assert_eq!((img.width(), img.height()), (size, size));
        let rgb = img.to_rgb8();
        assert!(rgb.pixels().any(|p| p != rgb.get_pixel(0, 0)));
        if name.ends_with("_normal") {
            for [r, g, b] in rgb.pixels().step_by(71).map(|p| p.0) {
                let [x, y, z] = [r, g, b].map(|v| f64::from(v) / 127.5 - 1.);
                assert!(z > 0. && (x * x + y * y + z * z - 1.).abs() < 0.015);
            }
        }
        if matches!(name, "jali_mask" | "water_ripple_normal") {
            let seam = make_tileable_check(&rgb).unwrap();
            assert!((0.85..1.15).contains(&seam), "{name}: {seam}");
        }
    }
    let file = a.join("jali_mask.png");
    assert!(matches!(generate_ornaments(file), Err(Error::Io(..))));
    assert!(generate_ornaments("").is_err());
    fs::create_dir_all(b.join("blocked/jali_mask.png")).unwrap();
    assert!(matches!(
        generate_ornaments(b.join("blocked")),
        Err(Error::Png(..))
    ));
    fs::remove_dir_all(root).unwrap();
}
