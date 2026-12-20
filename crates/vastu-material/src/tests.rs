use super::*;
use image::{GrayImage, Luma};
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};

#[test]
fn complete_linear_library() {
    let map = library();
    let names = "white_marble marble_dome red_sandstone paving_red path_tiles lawn terrain_grass
        terrain_dry terrain_sand bark foliage_cypress foliage_broadleaf foliage_palm foliage_shrub
        foliage_impostor water gold glass plaster wood render concrete block insulation tiles_floor
        porcelain_white aluminium wood_door marble_floor";
    // 29 surface materials plus 11 flat building-services colours (svc_*).
    assert_eq!(map.len(), 40);
    assert_eq!(map.keys().filter(|k| k.starts_with("svc_")).count(), 11);
    assert_eq!(scenery_library().len(), 20);
    assert_eq!(map["glass"].base_color[3], 0.25);
    for key in names.split_whitespace() {
        let m = &map[key];
        assert!(m.base_color.iter().all(|c| (0.0..=1.).contains(c)));
        assert!((0.04..=1.).contains(&m.roughness) && m.tile_m > 0.);
        assert_eq!(
            m.metallic,
            match key {
                "gold" => 1.,
                "aluminium" => 0.92,
                _ => 0.,
            }
        );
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

#[test]
fn preview_atmospheres_and_sun_elevations() {
    for (name, range) in [
        ("golden_hour", 12.0..=18.0),
        ("midday", 60.0..=85.0),
        ("overcast", 30.0..=55.0),
        ("dusk", -6.0..=0.0),
    ] {
        let look = look_preset(name).unwrap();
        let elevation = look.sun_direction[2].asin().to_degrees();
        assert!(range.contains(&elevation), "{name}: {elevation}");
        for value in look.sun_color.into_iter().chain(look.sky_color).chain([
            look.sun_intensity,
            look.exposure,
            look.fog_density,
        ]) {
            assert!(value.is_finite() && value > 0., "{name}: {value}");
        }
        // preview.wgsl mixes the atmosphere with the surface by transmittance.
        let fog = 1. - (-400. * look.fog_density).exp();
        assert!(fog <= 0.25, "{name}: {fog}");
    }
    let golden = look_preset("golden_hour").unwrap();
    let noon = look_preset("midday").unwrap();
    let grey = look_preset("overcast").unwrap();
    let dusk = look_preset("dusk").unwrap();
    assert!(golden.sun_color[0] > 2.5 * golden.sun_color[2]);
    assert!(golden.sky_color[0] > golden.sky_color[1] && golden.sky_color[1] > golden.sky_color[2]);
    assert_eq!(noon.sun_color, [1.; 3]);
    assert!(noon.sky_color[2] > 2. * noon.sky_color[0]);
    assert!(noon.fog_density < golden.fog_density && golden.fog_density < grey.fog_density);
    assert!((grey.sky_color[0] - grey.sky_color[2]).abs() < 0.1);
    assert!(grey.sun_intensity < 1. && dusk.sun_intensity < 1.);
    assert!(dusk.sky_color[0] > 2. * dusk.sky_color[1]);
}

/// Peak of the GGX lobe for a curved surface whose normal bisects the view
/// and sun. At this point N.H = 1 and N.L = N.V = V.H. See Karis (2013),
/// Real Shading in Unreal Engine 4, and Narkowicz (2016), ACES Filmic.
#[test]
fn golden_hour_marble_has_a_visible_unclipped_specular_peak() {
    let look = look_preset("golden_hour").unwrap();
    let materials = library();
    for key in ["white_marble", "marble_dome"] {
        let stone = &materials[key];
        for cosine in [0.75_f32, 0.9, 1.0] {
            let pi = std::f32::consts::PI;
            let distribution = 1. / (pi * stone.roughness.powi(4));
            let fresnel = 0.04 + 0.96 * (1. - cosine).powi(5);
            let k = (stone.roughness + 1.).powi(2) / 8.;
            let specular = fresnel * distribution / (4. * (cosine * (1. - k) + k).powi(2));
            // Use the brightest channel and the upper bound of the ambient term.
            let tone = |shine: f32| {
                let base = stone.base_color[0];
                let diffuse = (1. - fresnel) * base / pi;
                let direct = (diffuse + shine) * look.sun_intensity * cosine;
                let x = (direct + 0.42 * look.sky_color[0] * base) * look.exposure;
                x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14)
            };
            let peak = tone(specular);
            assert!(peak < 0.98 && peak - tone(0.) > 0.02, "{key}: {peak}");
        }
    }
}

/// Specialization of preview.wgsl for a front-on, unshadowed vertical wall
/// facing the sun's azimuth, with no texture or fog. Karis, Real Shading in
/// Unreal Engine 4 (2013), and Narkowicz, ACES Filmic Tone Mapping Curve (2016).
#[test]
fn sunlit_marble_is_bright_with_highlight_headroom() {
    let marble = &library()["white_marble"];
    let pi = std::f32::consts::PI;
    let alpha_squared = marble.roughness.powi(4);
    let k = (marble.roughness + 1.).powi(2) / 8.;
    for name in ["golden_hour", "midday", "overcast", "dusk"] {
        let look = look_preset(name).unwrap();
        let elevation = look.sun_direction[2].asin() as f32;
        let nl = elevation.cos();
        let nh = (elevation / 2.).cos();
        let distribution = alpha_squared / (pi * (nh * nh * (alpha_squared - 1.) + 1.).powi(2));
        let fresnel = 0.04 + 0.96 * (1. - nh).powi(5);
        let specular = fresnel * distribution / (4. * (nl * (1. - k) + k));
        let rgb = std::array::from_fn(|i| {
            let base = marble.base_color[i];
            let diffuse = (1. - fresnel) * base / pi;
            let direct = (specular + diffuse) * look.sun_color[i] * look.sun_intensity * nl;
            let ambient = ([0.12, 0.09, 0.07][i] + 0.42 * look.sky_color[i]) * 0.5;
            let x = (direct + ambient * base) * look.exposure;
            x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14)
        });
        let [r, g, b] = rgb;
        let luminance = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        assert!(luminance > 0.6, "{name}: {rgb:?}");
        assert!(rgb.iter().all(|&c| c < 0.98), "{name}: {rgb:?}");
    }
}
