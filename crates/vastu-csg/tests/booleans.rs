#[path = "../examples/support/mod.rs"]
mod support;
use proptest::prelude::*;
use support::*;
use vastu_csg::*;
use vastu_mesh::{Mesh, Transform};

fn cube(x: f64) -> Mesh {
    prism([x, x + 2.], [0., 2.], [0., 2.], 0.)
}

// Independently check oriented edge pairs and integrate x over the YZ
// projections. The library uses signed tetrahedra for its volume check.
fn volume(m: &Mesh) -> f64 {
    let mut edges = std::collections::BTreeSet::new();
    let mut six = 0.;
    for tri in m.indices.as_chunks::<3>().0 {
        let [a, b, c] = tri.map(|i| m.positions[i as usize]);
        for (u, v) in [(a, b), (b, c), (c, a)] {
            assert!(edges.insert((u.map(f64::to_bits), v.map(f64::to_bits))));
        }
        let area = (b[1] - a[1]) * (c[2] - a[2]) - (c[1] - a[1]) * (b[2] - a[2]);
        six += (a[0] + b[0] + c[0]) * area;
    }
    assert!(edges.iter().all(|&(a, b)| edges.contains(&(b, a))));
    six / 6.
}

fn check(out: &BoolOutput, expected: f64) {
    assert!(out.diagnostics.is_empty());
    assert_eq!(out.stats.output_tris, out.mesh.triangle_count());
    let v = volume(&out.mesh);
    assert!((v - expected).abs() < 1e-9 * expected, "{v} != {expected}");
}

#[test]
fn box_operations_and_reveal_materials() {
    let (mut a, b) = (cube(0.), cube(1.));
    a.material_slots = vec!["base".into(), "stone".into()];
    a.triangle_slots = vec![1; 12];
    a.triangle_slots[0] = 0;
    a.uvs = vec![[1.; 2]; 8];
    check(&union(&a, &b).unwrap(), 12.);
    check(&intersect(&a, &b).unwrap(), 4.);
    let small = |x| prism([x, x + 1.], [0.5, 1.5], [0.5, 1.5], 0.);
    let cut = subtract(&a, &small(1.5)).unwrap();
    check(&cut, 7.5);
    assert_eq!(cut.mesh.material_slots, a.material_slots);
    assert!(cut.mesh.uvs.contains(&[0.; 2]) && cut.mesh.uvs.contains(&[1.; 2]));
    for (i, tri) in cut.mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        if cut.mesh.uvs[tri[0] as usize] == [0.; 2] {
            assert_eq!(cut.mesh.slot_of(i), 1);
        }
    }
    check(&subtract(&a, &small(0.5)).unwrap(), 7.);
    let miss = Cutter {
        id: "outside".into(),
        mesh: cube(3.),
    };
    let out = subtract_many(&a, &[miss]).unwrap();
    assert_eq!(volume(&out.mesh), 8.);
    assert_eq!(out.diagnostics[0].code, "W-BOOL-001");
    assert_eq!(out.diagnostics[0].cutter.as_deref(), Some("outside"));
}

#[test]
fn coincident_overlapping_and_face_touching_cutters() {
    let wall = prism([0., 6.], [0., 1.], [0., 4.], 0.);
    for depth in [[-1., 2.], [0., 1.]] {
        for x in [1., 2., 3.] {
            let pair = [("first", 1.), ("second", x)].map(|(id, u)| Cutter {
                id: id.into(),
                mesh: prism([u, u + 2.], depth, [1., 3.], 0.),
            });
            let out = subtract_many(&wall, &pair).unwrap();
            check(&out, 24. - 2. * (x + 1.));
            assert_eq!(out, subtract_many(&wall, &pair).unwrap());
        }
    }
}

#[test]
fn independent_warnings_and_coplanar_floor() {
    let wall = prism([0., 6.], [0., 1.], [0., 4.], 0.);
    let door = prism([1., 3.], [-1., 2.], [0., 2.], 1.);
    let cutters = [
        Cutter {
            id: "door".into(),
            mesh: door.clone(),
        },
        Cutter {
            id: "touch".into(),
            mesh: prism([1., 3.], [1., 2.], [1., 3.], 0.),
        },
        Cutter {
            id: "duplicate".into(),
            mesh: door,
        },
        Cutter {
            id: "miss".into(),
            mesh: cube(8.),
        },
    ];
    let out = subtract_many(&wall, &cutters).unwrap();
    assert!((volume(&out.mesh) - 19.0).abs() < 1e-9);
    let ids: Vec<_> = out
        .diagnostics
        .iter()
        .map(|d| d.cutter.as_deref())
        .collect();
    assert_eq!(ids, [Some("touch"), Some("miss")]);
    assert!(out.diagnostics.iter().all(|d| d.code == "W-BOOL-001"));
}

#[test]
fn invalid_solids() {
    let mut a = cube(0.);
    let b = prism([2., 4.], [2., 4.], [0., 2.], 0.);
    let Err(CsgError::NonWatertight(d)) = union(&a, &b) else {
        panic!()
    };
    assert_eq!(d.code, "E-BOOL-002");
    assert_eq!(d.faces.len(), 4);
    assert!(matches!(subtract(&a, &a), Err(CsgError::Volume(_))));
    a.indices[0] = a.indices[1];
    assert!(matches!(union(&a, &b), Err(CsgError::Degenerate(_, 0))));
    a.indices[0] = 99;
    assert!(matches!(union(&a, &b), Err(CsgError::Invalid(_))));
}

#[test]
fn arches() {
    let (wall, arches) = arcade();
    check(&subtract(&wall, &arches[0].mesh).unwrap(), 297.);
    let start = std::time::Instant::now();
    let out = subtract_many(&wall, &arches).unwrap();
    let elapsed = start.elapsed();
    eprintln!("40 arches {elapsed:?}, {:?}", out.stats);
    assert!(cfg!(debug_assertions) || elapsed.as_secs_f64() < 2.);
    assert_eq!(out.stats.input_tris, 652);
    check(&out, 180.);
}

proptest! {
    #![proptest_config(ProptestConfig {
        rng_seed: prop::test_runner::RngSeed::Fixed(42),
        failure_persistence: None,
        ..Default::default()
    })]
    #[test]
    fn conservation(
        offset in prop::array::uniform3(-0.6..0.6f64),
        scale in prop::array::uniform3(0.6..1.5f64),
        angle in -180.0..180.0f64,
    ) {
        let a = prism([-1., 1.], [-1., 1.], [-1., 1.], 0.);
        for rot in [0., angle] {
            let mut b = a.clone();
            // Conjugate a Z rotation by exchanging X and Z for an independent tilt.
            let mut tilt = Transform::rotation_z_deg(rot * 0.7);
            tilt.cols.swap(0, 2);
            tilt.cols.iter_mut().for_each(|c| c.swap(0, 2));
            b.transform(&Transform::scale(scale));
            let rotation = Transform::rotation_z_deg(rot).mul(&tilt);
            b.transform(&Transform::translation(offset).mul(&rotation));
            let merged = union(&a, &b).unwrap();
            let common = intersect(&a, &b).unwrap();
            let total = volume(&merged.mesh) + volume(&common.mesh);
            let expected = volume(&a) + volume(&b);
            prop_assert!((total - expected).abs() < 1e-6 * expected);
        }
    }
}
