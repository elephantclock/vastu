use super::*;

fn spec() -> TerrainSpec {
    TerrainSpec {
        origin: [-10.0; 2],
        size: [20.0; 2],
        resolution: 1.0,
        base_height: 0.0,
        noise: Noise {
            amplitude: 0.0,
            wavelength: 100.0,
            octaves: 5,
            seed: 42,
        },
        pads: vec![Pad {
            polygon: vec![[-2., -2.], [2., -2.], [2., 2.], [-2., 2.]],
            height: 4.,
            falloff: 4.,
        }],
        rivers: vec![River {
            path: vec![[-10., 0.], [0., 0.], [10., 1.]],
            width: 2.,
            depth: 3.,
            bank: 2.,
            water_level: -1.,
        }],
    }
}

#[test]
fn pads_banks_and_clearance() -> Result<()> {
    let s = spec();
    let h = build_heightfield(&s)?;
    for x in -2..=2 {
        assert_eq!(h.height_at(x as f64, 0.25)?, 4.);
    }
    assert_eq!(pad_check(&h, &s.pads[0].polygon, 4.25)?, 0.25);
    assert_eq!(h.height_at(-8., 0.)?, -4.);
    assert_eq!(h.height_at(-8., 2.)?, -2.);
    assert_eq!(h.height_at(0., 4.5)?, 1.3125);
    for y in 2..6 {
        assert!((h.height_at(0., y as f64)? - h.height_at(0., y as f64 + 1.)?).abs() <= 1.5);
    }
    Ok(())
}

#[test]
fn footprint_edge_minimum() -> Result<()> {
    let mut h = build_heightfield(&spec())?;
    h.origin = [0.; 2];
    h.size = [1.; 2];
    h.heights = vec![1., 0., 0., 1.];
    // On the slanted edge the clearance is 1/2 + t/4 - 3t²/4, peaking at t=1/6.
    let gap = pad_check(&h, &[[0., 0.], [1., 1.], [0.25, 0.5]], 1.)?;
    assert!((gap - 25. / 48.).abs() < 1e-12);
    Ok(())
}

#[test]
fn mesh_invariants() -> Result<()> {
    let s = spec();
    let h = build_heightfield(&s)?;
    let water = river_water_mesh(&s, &h)?;
    assert_eq!(water.triangle_count(), 4);
    assert_eq!(water.material_slots, ["water"]);
    assert!(water.positions.iter().all(|p| p[2] == -1.));
    let grid = heightfield_to_mesh(&h, 1)?;
    assert!((0..3).all(|i| grid.triangle_slots.contains(&i)));
    assert_eq!(grid.uvs[0], [-1.25; 2]);
    let lod = |step| heightfield_to_mesh(&h, step);
    for m in [water, grid, lod(3)?, lod(50)?] {
        assert_eq!(m.triangle_count(), m.triangle_slots.len());
        assert_eq!(m.normals.len(), m.vertex_count());
        for n in m.normals {
            assert!((n.iter().map(|v| v * v).sum::<f32>() - 1.).abs() < 1e-6);
        }
        for t in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| m.positions[i as usize]);
            assert!((b[0] - a[0]) * (c[1] - a[1]) > (c[0] - a[0]) * (b[1] - a[1]));
        }
    }
    Ok(())
}

#[test]
fn deterministic() {
    use std::hash::{DefaultHasher, Hasher};
    let hash = |mut s: TerrainSpec| {
        s.noise.amplitude = 1.;
        let mut hash = DefaultHasher::new();
        for z in build_heightfield(&s).unwrap().heights {
            hash.write_u64(z.to_bits());
        }
        hash.finish()
    };
    let mut s = spec();
    assert_eq!(hash(spec()), hash(s.clone()));
    s.noise.seed += 1;
    assert_ne!(hash(spec()), hash(s));
}

#[test]
fn invalid_inputs() -> Result<()> {
    let mut s = spec();
    let h = build_heightfield(&s)?;
    assert!(h.normal_at(11., 0.).is_err());
    assert!(heightfield_to_mesh(&h, 0).is_err());
    assert!(pad_check(&h, &[[1., 1.]; 3], 0.).is_err());
    s.rivers[0].path[2] = [-10., 0.];
    assert!(river_water_mesh(&s, &build_heightfield(&s)?).is_err());
    s.rivers[0].width = 0.;
    assert!(river_water_mesh(&s, &h).is_err());
    assert!(build_heightfield(&s).is_err());
    s.rivers.clear();
    s.resolution = 0.;
    assert!(build_heightfield(&s).is_err());
    Ok(())
}

#[test]
#[ignore = "release timing on reference machine"]
fn taj_benchmark() {
    let mut s = spec();
    s.origin = [-1500.; 2];
    s.size = [3000.; 2];
    s.resolution = 2.;
    s.noise.amplitude = 3.;
    s.pads[0].polygon = vec![[-152., -376.], [152., -376.], [152., 56.], [-152., 56.]];
    s.pads[0].falloff = 300.;
    s.rivers[0] = River {
        path: vec![[-1200., 260.], [-400., 320.], [400., 250.], [1200., 300.]],
        width: 300.,
        depth: 4.5,
        bank: 50.,
        water_level: -1.5,
    };
    let start = std::time::Instant::now();
    let h = build_heightfield(&s).unwrap();
    let elapsed = start.elapsed();
    eprintln!("1501² samples in {elapsed:?}");
    assert_eq!(h.heights.len(), 1501 * 1501);
    assert!(elapsed.as_secs_f64() < 2.);
}
