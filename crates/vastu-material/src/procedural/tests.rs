use super::*;
use crate::make_tileable_check;

#[test]
fn noise_repeats_across_both_axes() {
    let values = |p: Point| {
        let q = p.warp(0.12);
        let (f1, gap) = p.cellular(11);
        assert!(f1 >= 0. && gap >= 0.);
        [
            p.value(7, 5),
            p.gradient(9, 2),
            q.fbm(3, 7),
            q.ridged_fbm(5, 8),
            f1,
            gap,
        ]
    };
    for i in -20..20 {
        let p = Point {
            x: i as f32 / 17.,
            y: i as f32 / 9.,
            seed: 13,
        };
        for q in [Point { x: p.x + 1., ..p }, Point { y: p.y - 1., ..p }] {
            for (a, b) in values(p).into_iter().zip(values(q)) {
                assert!((a - b).abs() < 0.0001, "{a} vs {b}");
            }
        }
    }
}

#[test]
fn raised_corner_influences_opposite_edges_with_opengl_signs() {
    let mut grid: Vec<_> = (0..9).map(|_| sample(0., 0., 0., 0.)).collect();
    grid[0].mm = 2.;
    let n = normal_map(&grid, 3, 0.001);
    assert_eq!(n[(2, 0)].0, [37, 128, 218, 255]);
    assert_eq!(n[(0, 2)].0, [128, 218, 218, 255]);
}

#[test]
fn every_map_tiles_and_matches_its_factors() {
    for (name, m) in library() {
        for (size, seed) in [(95, 1), (128, 42)] {
            let maps = generate_material(&name, size, seed).unwrap();
            let ratios = [
                make_tileable_check(&maps.basecolor).unwrap(),
                make_tileable_check(&maps.normal).unwrap(),
                make_tileable_check(&maps.roughness).unwrap(),
            ];
            assert!(ratios.iter().all(|&r| r < 2.), "{name} {size}: {ratios:?}");
            let mut sums = [0_u64; 4];
            for (c, r) in maps.basecolor.pixels().zip(maps.roughness.pixels()) {
                assert_eq!(c[3], 255);
                assert_eq!(r.0, [r[0], r[0], 255, 255]);
                for k in 0..3 {
                    sums[k] += u64::from(c[k]);
                }
                sums[3] += u64::from(r[0]);
            }
            let mean = sums.map(|s| s as f32 / (size * size) as f32 / 255.);
            for (v, linear) in mean[..3].iter().zip(m.base_color) {
                let expected = 1.055 * linear.powf(1. / 2.4) - 0.055;
                assert!((v - expected).abs() <= 0.04, "{name} {mean:?}");
            }
            assert!((mean[3] - m.roughness).abs() <= 0.08, "{name}");
            for n in maps.normal.pixels() {
                let [x, y, z, a] = n.0.map(|c| c as f32 / 127.5 - 1.);
                assert_eq!(a, 1.);
                assert!(
                    z > 0. && (x * x + y * y + z * z - 1.).abs() < 0.015,
                    "{name}"
                );
            }
        }
    }
}

#[test]
fn library_writes_declared_paths_in_order_with_reproducible_bytes() {
    let dir = PathBuf::from(format!(".vastu/textures-{}", std::process::id()));
    let paths = generate_library(&dir, 33, 7).unwrap();
    let expected: Vec<_> = library()
        .into_values()
        .filter(|m| m.base_color_texture.is_some())
        .flat_map(|m| [m.base_color_texture, m.normal_texture, m.roughness_texture])
        .map(|path| dir.join(path.unwrap()))
        .collect();
    assert_eq!(paths, expected);
    let read = || {
        paths
            .iter()
            .map(|p| fs::read(p).unwrap())
            .collect::<Vec<_>>()
    };
    let first = read();
    for file in &paths {
        assert_eq!(image::image_dimensions(file).unwrap(), (33, 33));
    }
    generate_library(&dir, 33, 7).unwrap();
    assert_eq!(first, read());
    generate_library(&dir, 33, 7 + (1 << 63)).unwrap();
    for ((a, b), path) in first.iter().zip(read()).zip(&paths) {
        assert!(a != &b, "seed had no effect on {path:?}");
    }
    assert!(matches!(
        generate_library(&paths[0], 16, 0),
        Err(Error::Io(..))
    ));
    fs::remove_file(&paths[0]).unwrap();
    fs::create_dir(&paths[0]).unwrap();
    assert!(matches!(generate_library(&dir, 16, 0), Err(Error::Png(..))));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn bad_inputs_are_diagnosed() {
    assert!(matches!(
        generate_material("unknown", 64, 0),
        Err(Error::Material(_))
    ));
    assert!(matches!(
        generate_library("", 64, 0),
        Err(Error::OutputPath)
    ));
    for size in [0, 15, 4097, u32::MAX] {
        assert!(
            matches!(generate_material("gold", size, 0), Err(Error::TextureSize(n)) if n == size)
        );
    }
}
