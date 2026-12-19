use super::*;
use geo::{Area, Contains, Triangle};
use proptest::{prelude::*, test_runner::RngSeed};

fn volume(m: &Mesh) -> f64 {
    assert!(is_watertight(m));
    assert!(mesh::faces(m).all(|v| v.length() > 0.));
    let v = signed_volume(m);
    assert!(v > 0.);
    v
}

#[test]
fn solids() -> Result<()> {
    let b = boxed([2., 3., 4.], [1., 5., 8.], 0.)?;
    assert_eq!((volume(&b), surface_area(&b)), (24., 52.));
    let poles = lathe(&[[0., 0.], [2., 1.], [0., 3.]], 128)?;
    assert_eq!(poles.bounds().size(), [4., 4., 3.]);
    assert!((volume(&frustum(2., 2., 3., 128)?) / (12. * PI) - 1.).abs() < 0.005);
    assert!((volume(&sphere(1., 64, 128)?) / (4. * PI / 3.) - 1.).abs() < 0.005);
    assert!((volume(&poles) / (4. * PI) - 1.).abs() < 0.005);
    use Profile::*;
    for kind in [Onion, Bulb, Bell, Cone, KioskDome] {
        let p = named_profile(kind, 24., 14.9);
        assert_eq!(lathe(&p, 32)?.bounds().size(), [29.8, 29.8, 24.]);
        assert_eq!(
            smooth_profile(&p, 4)?
                .iter()
                .step_by(4)
                .copied()
                .collect::<Vec<_>>(),
            p
        );
    }
    Ok(())
}

#[test]
fn concave_caps() -> Result<()> {
    let u = vec![
        [0., 0.],
        [1., 0.],
        [3., 0.],
        [3., 3.],
        [2., 3.],
        [2., 1.],
        [1., 1.],
        [1., 3.],
        [0., 3.],
    ];
    let arch = pointed_arch(4., 0., 2., 13)?;
    assert!((arch[15][1] - 2. - 2. * 3f64.sqrt()).abs() < 1e-12);
    let mut spandrel = arch[2..].to_vec();
    spandrel.extend([[-2., 6.], [2., 6.]]);
    for p in [u, spandrel] {
        let shape = simple(&p)?;
        let m = prism(&p, 0.42)?;
        assert!((volume(&m) / (0.42 * shape.unsigned_area()) - 1.).abs() < 1e-9);
        for tri in m.indices.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|i| m.positions[i as usize]);
            if a[2] == b[2] && b[2] == c[2] {
                let [a, b, c] = [a, b, c].map(|[x, y, _]| geo::Coord { x, y });
                assert!(shape.contains(&Triangle::new(a, b, c)));
            }
        }
    }
    Ok(())
}

#[test]
fn placement_and_sweep() -> Result<()> {
    let arch = round_arch(4., 0., 2., 8)?;
    let frame = Frame {
        origin: [5., 4., 3.],
        tangent: V::X.into(),
        up: V::Z.into(),
        inward: V::Y.into(),
    };
    let m = prism_on_plane(&arch, 1., frame)?;
    assert_eq!(m.bounds().max, [7., 5., 7.]);
    volume(&m);
    let path = [[0., 0., 0.], [4., 0., 0.], [4., 4., 1.], [0., 4., 2.]];
    for closed in [false, true] {
        volume(&sweep(&rect_opening(0.2, -0.1, 0.1)?, &path, closed)?);
    }
    Ok(())
}

#[test]
fn seams_mirror_and_cleanup() -> Result<()> {
    let mut m = boxed([2.; 3], [0.; 3], 0.)?;
    compute_normals_split(&mut m, 32.)?;
    assert_eq!(m.vertex_count(), 24);
    box_uv(&mut m, 2.)?;
    assert!(m.uvs.contains(&[0.5, 1.]));
    m.transform(&Transform::scale([-2., 1., 1.]));
    assert_eq!(volume(&m), 16.);
    for (n, tri) in mesh::faces(&m).zip(m.indices.as_chunks::<3>().0) {
        let normal = |i: u32| V::from(m.normals[i as usize].map(f64::from));
        assert!(tri.iter().all(|&i| n.dot(normal(i)) > 0.));
    }
    assert_eq!(weld(&mut m, 1e-6)?, 16);
    m.indices.extend([1, 2, 1]);
    m.triangle_slots = vec![0; m.triangle_count()];
    assert!(!is_watertight(&m));
    assert_eq!(remove_degenerate(&mut m), 1);
    assert_eq!(m.triangle_slots.len(), 12);
    assert!(is_watertight(&m));
    Ok(())
}

#[test]
fn errors() {
    let bow = [[0., 0.], [1., 1.], [1., 0.], [0., 1.]];
    assert_eq!(prism(&bow, 1.), Err(SelfIntersectingOutline));
    assert_eq!(prism(&[], 1.), Err(TooFewPoints));
    assert_eq!(lathe(&[[1., 0.], [1., 0.]], 8), Err(DegenerateProfile));
    assert_eq!(smooth_profile(&[[1., 0.]; 2], 4), Err(DegenerateProfile));
    assert!(matches!(
        sphere(f64::NAN, 4, 4),
        Err(InvalidParameter { .. })
    ));
    assert!(sphere(1., usize::MAX, 4).is_err());
    assert_eq!(
        sweep(&bow[..3], &[[0.; 3]; 2], false),
        Err(DegenerateProfile)
    );
}

proptest! {
    #![proptest_config(ProptestConfig { rng_seed: RngSeed::Fixed(27), ..ProptestConfig::default() })]
    #[test]
    fn random_solids(radii in prop::collection::vec(0.1..0.6f64, 4..16), n in 3usize..32) {
        let section: Vec<_> = radii.iter().enumerate().map(|(i, &r)| [r, i as f64]).collect();
        volume(&lathe(&section, n).unwrap());
        for concave in [false, true] {
            let mut p = vec![];
            for i in 0..2 * radii.len() {
                let r = if concave && i % 2 == 0 { radii[i / 2] } else { 1. };
                let (s, c) = (PI * i as f64 / radii.len() as f64).sin_cos();
                p.push([r * c, r * s * radii[0]]);
            }
            volume(&prism(&p, radii[1]).unwrap());
        }
    }
}

#[test]
fn prism_fan_keeps_every_stair_boundary_edge() -> Result<()> {
    let frame = Frame {
        origin: [2., -3., 1.],
        tangent: [0., 1., 0.],
        up: [0., 0., 1.],
        inward: [-1., 0., 0.],
    };
    for count in 2..=24 {
        let mut section = vec![[0., 0.], [count as f64 * 0.28, 0.]];
        for i in (1..=count).rev() {
            section.extend([
                [i as f64 * 0.28, i as f64 * 0.175],
                [(i - 1) as f64 * 0.28, i as f64 * 0.175],
            ]);
        }
        section.rotate_left(1);
        let m = prism_on_plane_fan(&section, 1.2, frame)?;
        let want = 1.2 * 0.28 * 0.175 * (count * (count + 1) / 2) as f64;
        assert!((volume(&m) - want).abs() < 1e-12);
        assert_eq!(m.triangle_count(), 4 * section.len() - 4);
        section.reverse();
        assert_eq!(
            prism_on_plane_fan(&section, 1.2, frame),
            Err(DegenerateProfile)
        );
    }
    Ok(())
}
