use std::collections::BTreeMap;
use std::path::PathBuf;

use image::{Rgba, RgbaImage};
use serde_json::json;
use vastu_mesh::{Mesh, Node, Scene, Transform};

use super::*;

fn scene(m: Mesh) -> Scene {
    let node = Node {
        id: "box_a".into(),
        mesh: "box".into(),
        instances: vec![Transform::IDENTITY],
    };
    Scene {
        meshes: BTreeMap::from([("box".into(), m)]),
        nodes: vec![node],
        ..Default::default()
    }
}

#[test]
#[cfg_attr(debug_assertions, ignore)]
fn two_million_triangles() {
    let positions = (0..1001 * 1001)
        .map(|i| [(i % 1001) as f64, (i / 1001) as f64, 0.])
        .collect();
    let cells = (0..1_000_000).map(|i| i + i / 1000);
    let indices = cells
        .flat_map(|i| [i, i + 1, i + 1002, i, i + 1002, i + 1001])
        .collect();
    let s = scene(Mesh {
        positions,
        indices,
        ..Default::default()
    });
    let start = std::time::Instant::now();
    assert_eq!(measure_all(&s).unwrap()[0].triangles, 2_000_000);
    assert_eq!(watertight(&s.meshes["box"]).unwrap().boundary_edges, 4000);
    let elapsed = start.elapsed();
    eprintln!("measure_all + watertight: {elapsed:?}");
    assert!(elapsed.as_secs_f64() < 1.5);
}

fn cube() -> Mesh {
    Mesh {
        positions: (0..8)
            .map(|i| [i & 1, (i >> 1) & 1, i >> 2].map(f64::from))
            .collect(),
        indices: vec![
            0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4,
            6, 1, 3, 5, 3, 7, 5,
        ],
        ..Default::default()
    }
}

#[test]
fn mirrored_boxes_preserve_outward_winding() {
    let mut s = scene(cube());
    for i in 1..=8 {
        let x = i as f64;
        s.nodes[0].instances[0] = Transform::scale([-x, 2., 3.]);
        let m = measure(&s, "box_a").unwrap();
        assert_eq!((m.size, m.center), ([x, 2., 3.], [-x / 2., 1., 1.5]));
        assert_eq!((m.volume, m.surface_area), (6. * x, 10. * x + 12.));
    }
}

#[test]
fn instancing_globs_distances_and_stats() {
    let mut s = scene(cube());
    s.nodes[0].instances = vec![Transform::IDENTITY, Transform::translation([6., 8., 24.])];
    let placed = measure(&s, "box_a").unwrap();
    assert_eq!(placed.instances, 2);
    assert_eq!(placed.triangles, 24);
    assert_eq!(placed.bounds_min, [0.0; 3]);
    assert_eq!(placed.bounds_max, [7.0, 9.0, 25.0]);
    assert_eq!(placed.center, [3.5, 4.5, 12.5]);
    assert_eq!((placed.volume, placed.surface_area), (2.0, 12.0));
    assert!(placed.watertight);

    s.nodes.push(Node {
        id: "box_0".into(),
        mesh: "box".into(),
        instances: vec![Transform::IDENTITY],
    });
    let m = measure(&s, "box_*").unwrap();
    assert_eq!(
        (m.instances, m.size, m.top, m.bottom, m.triangles),
        (3, [7., 9., 25.], 25., 0., 36)
    );
    assert_eq!(measure_all(&s).unwrap()[0].id, "box_0");
    assert_eq!(distance(&s, "box_a", "b*x*0").unwrap(), (5., 13.));
    let stats = stats(&s).unwrap();
    assert_eq!(
        (
            stats.triangles,
            stats.unique_triangles,
            stats.per_node["box_a"],
            stats.gpu_bytes
        ),
        (36, 12, 24, 432)
    );
}

#[test]
fn topology() {
    let mut m = cube();
    m.positions.push([1e-7, 0., 0.]);
    m.indices[0] = 8;
    assert!(watertight(&m).unwrap().ok);
    m.indices.swap(0, 1);
    assert_eq!(watertight(&m).unwrap().inconsistent_edges, 3);
    m.indices.drain(..3);
    assert_eq!(watertight(&m).unwrap().boundary_edges, 3);
    m.indices.extend([1, 1, 2]);
    assert_eq!(watertight(&m).unwrap().degenerate_triangles, 1);
    m.positions[0][0] = f64::NAN;
    assert!(watertight(&m).is_err());
}

#[test]
fn nonmanifold_edges_have_stable_face_samples() {
    let mut mesh = cube();
    mesh.indices.extend_from_within(0..3);
    let report = watertight(&mesh).unwrap();
    assert!(!report.ok);
    assert_eq!(report.nonmanifold_edges, 3);
    assert_eq!(report.boundary_edges, 0);
    assert!(!report.sample_faces.is_empty());
    assert_eq!(report.sample_faces, watertight(&mesh).unwrap().sample_faces);
}

#[test]
fn signed_volume_and_bounds_use_indexed_faces() {
    let mut mesh = cube();
    for triangle in mesh.indices.as_chunks_mut::<3>().0 {
        triangle.swap(1, 2);
    }
    mesh.positions.push([1000.0; 3]);
    let mut scene = scene(mesh);
    scene.nodes[0].instances[0] = Transform::translation([1e8, 2e8, 3e8]);
    let measured = measure(&scene, "*").unwrap();
    assert_eq!(measured.size, [1.0; 3]);
    assert_eq!(measured.volume, -1.0);
    assert!(measured.watertight);
}

#[test]
fn invalid_mesh_and_scene_inputs_return_diagnostics() {
    for mut mesh in [Mesh::default(), cube()] {
        mesh.indices.push(0);
        assert_eq!(watertight(&mesh).unwrap_err().code(), "E-GEOM-011");
    }
    let mut mesh = cube();
    mesh.indices[0] = 99;
    assert!(
        watertight(&mesh)
            .unwrap_err()
            .to_string()
            .contains("index 99")
    );
    let mut mesh = cube();
    mesh.uvs = vec![[f32::NAN, 0.0]; 8];
    assert!(watertight(&mesh).is_err());

    let mut s = scene(cube());
    assert_eq!(measure(&s, "other*").unwrap_err().code(), "E-ASSERT-002");
    s.nodes[0].instances[0] = Transform::scale([1.0, 1.0, 0.0]);
    assert!(measure_all(&s).is_err());
    s.nodes[0].instances[0] = Transform::translation([f64::NAN; 3]);
    assert!(stats(&s).is_err());
    s.nodes[0].instances.clear();
    assert!(measure_all(&s).is_err());
    s.nodes[0].instances.push(Transform::IDENTITY);
    s.meshes.clear();
    assert!(stats(&s).unwrap_err().to_string().contains("missing mesh"));
}

#[test]
fn predicates_use_xy_distance_and_identify_failed_nodes() {
    let mut s = scene(cube());
    s.nodes.push(Node {
        id: "other".into(),
        mesh: "box".into(),
        instances: vec![Transform::translation([3.0, 4.0, 12.0])],
    });
    let spec = serde_json::from_value(json!({
        "assert": [
            "watertight(box_a)",
            "inside(box_a, box_a.footprint)",
            "distance(box_a, other) == 5 +- 0.1",
            "top(box_a) > 0",
            "size_x(box_a)<=1",
            "size_y(box_a)>=1",
            "size_z(box_a) < 2",
            "top(other)==12.5+-5e-1",
            "top(box_a)<1",
            "inside(box_a, other.footprint)",
            "distance(box_a,absent) >= 0"
        ]
    }))
    .unwrap();
    let report = run_checks(&s, &spec, &BudgetActuals::default());
    assert_eq!(report.summary.passed, 8);
    assert_eq!(report.summary.failed, 3);
    assert_eq!(report.checks[8].code, Some("E-ASSERT-001"));
    assert!(
        report.checks[9]
            .message
            .as_ref()
            .unwrap()
            .contains("by 3 m")
    );
    assert_eq!(report.checks[10].code, Some("E-ASSERT-002"));
    assert_eq!(report.checks[10].node.as_deref(), Some("absent"));
}

#[test]
fn open_mesh_fails_assertion() {
    let mut mesh = cube();
    mesh.indices.truncate(33);
    let spec = ChecksSpec {
        assert: vec!["watertight(box_a)".parse().unwrap()],
        ..Default::default()
    };
    let report = run_checks(&scene(mesh), &spec, &BudgetActuals::default());
    assert_eq!(report.checks[0].code, Some("E-GEOM-010"));
    assert!(
        report.checks[0]
            .message
            .as_ref()
            .unwrap()
            .contains("3 boundary edges")
    );
}

#[test]
fn syntax_errors_have_one_based_columns() {
    for (input, expected) in [
        ("top()", 5),
        ("top(a) = 3", 8),
        ("top(a) == 3 +- -1", 16),
        ("inside(a,b)", 11),
        ("top(a) == NaN", 11),
        ("top(a) < 5 +- 1", 12),
        ("  unknown(a)", 3),
        ("watertight(a) extra", 15),
        ("distance(a b)", 12),
        ("size_x(a) ==", 13),
    ] {
        let error = input.parse::<Assert>().unwrap_err();
        assert_eq!(error.code(), "E-ASSERT-003");
        assert!(
            matches!(error, Error::Parse {column, ..} if column == expected),
            "{input}: {error}"
        );
    }
}

#[test]
fn keyed_bounds_are_sorted_and_half_width_is_relative_to_center() {
    let mut scene = scene(cube());
    scene.nodes[0].instances[0] =
        Transform::translation([40.0, 50.0, 0.0]).mul(&Transform::scale([2.0, 6.0, 1.0]));
    let spec = serde_json::from_value(json!({
        "bounds": {
            "box_a": {"size": [2,6,1], "size_xy": [2,6], "half_width": 3},
            "absent": {"top": 0}
        }
    }))
    .unwrap();
    let report = run_checks(&scene, &spec, &BudgetActuals::default());
    assert_eq!(report.summary.passed, 6);
    assert_eq!(report.checks[0].id, "bounds.absent");
    assert_eq!(report.checks[0].code, Some("E-ASSERT-002"));
    assert_eq!(report.checks[1].actual, Some(3.0));
}

#[test]
fn all_budget_codes_and_integer_precision() {
    let spec = ChecksSpec {
        budget: BudgetCheck {
            triangles: Some(u64::MAX - 1),
            memory_mb: Some(1.0),
            textures_mb: Some(1.0),
            build_seconds: Some(1.0),
            share_mb: Some(1.0),
        },
        ..Default::default()
    };
    let actuals = BudgetActuals {
        triangles: u64::MAX,
        memory_mb: 2.0,
        textures_mb: 2.0,
        build_seconds: 2.0,
        share_mb: 2.0,
    };
    let report = run_checks(&Scene::default(), &spec, &actuals);
    assert_eq!(report.summary.failed, 5);
    for (index, row) in report.checks.iter().enumerate() {
        assert_eq!(row.code.unwrap(), format!("E-BUDGET-00{}", index + 1));
        assert!(row.message.as_ref().unwrap().contains("by 1"));
    }
    assert_eq!(
        report.checks[0].value.as_ref().unwrap().as_u64(),
        Some(u64::MAX)
    );
}

#[test]
fn golden_check_report() {
    let spec = serde_json::from_value(json!({
        "bounds": [{"id":"box_a", "top":1, "bottom":1, "tol":0.1}],
        "budget": {"triangles":12},
        "assert": ["watertight(box_a)"]
    }))
    .unwrap();
    let usage = BudgetActuals {
        triangles: 12,
        ..Default::default()
    };
    let report = run_checks(&scene(cube()), &spec, &usage);
    let expected = concat!(
        r#"{"summary":{"passed":3,"failed":1,"skipped":0},"checks":["#,
        r#"{"id":"bounds.box_a.top","kind":"bounds","target":1.0,"actual":1.0,"tol":0.1,"pass":true},"#,
        r#"{"id":"bounds.box_a.bottom","kind":"bounds","target":1.0,"actual":0.0,"tol":0.1,"pass":false,"#,
        r#""code":"E-BOUNDS-001","node":"box_a","message":"bottom is 0 m, expected 1 +- 0.1 m, "#,
        r#"difference 1 m. Adjust the placement or dimensions."},"#,
        r#"{"id":"budget.triangles","kind":"budget","value":12,"limit":12,"pass":true},"#,
        r#"{"id":"assert.0","kind":"assert","pass":true}]}"#
    );
    assert_eq!(serde_json::to_string(&report).unwrap(), expected);
}

#[test]
fn identical_and_shifted_images_include_partial_tiles() {
    let a = RgbaImage::from_fn(13, 9, |x, y| {
        Rgba([(x * 17) as u8, (y * 25) as u8, 90, 255])
    });
    let identical = image_diff(&a, &a).unwrap();
    assert_eq!(identical.ssim, 1.0);
    assert_eq!(identical.mean_abs, 0.0);
    assert_eq!(identical.diff_fraction, 0.0);

    let shifted = RgbaImage::from_fn(13, 9, |x, y| a[((x + 1) % 13, y)]);
    let diff = image_diff(&a, &shifted).unwrap();
    assert!(diff.ssim < 1.0 && diff.mean_abs > 0.0);
    assert_eq!(diff.diff_fraction, 1.0);
    assert_eq!(diff.heatmap[(12, 8)], Rgba([204, 0, 0, 255]));
    assert_eq!(diff.max_abs, 204.0 / 255.0);

    let error = image_diff(&a, &RgbaImage::new(1, 2)).unwrap_err();
    assert_eq!(error.code(), "E-IMAGE-002");
    assert!(image_diff(&RgbaImage::new(0, 0), &RgbaImage::new(0, 0)).is_err());
}

#[test]
fn rgba_threshold_is_strict_and_ssim_uses_luma() {
    let a = RgbaImage::new(2, 1);
    let mut b = a.clone();
    b[(0, 0)].0[3] = 8;
    b[(1, 0)].0[3] = 9;
    let diff = image_diff(&a, &b).unwrap();
    assert_eq!(diff.ssim, 1.0);
    assert_eq!(diff.diff_fraction, 0.5);
    assert_eq!(diff.mean_abs, 17.0 / (8.0 * 255.0));
}

#[test]
fn png_checks_distinguish_missing_failed_and_matching_previews() {
    let refs = PathBuf::from(format!(".verify-{}", std::process::id()));
    std::fs::create_dir(&refs).unwrap();
    let image = ImageCheck {
        cameras: ["front", "side", "missing", "absent", "small"]
            .map(String::from)
            .into(),
        refs: refs.clone(),
        max_diff: 0.0,
    };
    let reference = RgbaImage::new(13, 9);
    for camera in ["front", "side", "absent", "small"] {
        reference.save(refs.join(format!("{camera}.png"))).unwrap();
    }
    let mut rendered = reference.clone();
    rendered[(12, 8)] = Rgba([255; 4]);
    rendered.save(refs.join("render.png")).unwrap();
    RgbaImage::new(1, 1).save(refs.join("tiny.png")).unwrap();
    let rendered = BTreeMap::from([
        ("front".into(), refs.join("render.png")),
        ("side".into(), refs.join("side.png")),
        ("small".into(), refs.join("tiny.png")),
    ]);
    let score = image.diff_score("front", &rendered).unwrap();
    let invalid_camera = image.diff_score("../escape", &rendered).unwrap_err();
    let spec = ChecksSpec {
        image: Some(image),
        rendered,
        ..Default::default()
    };
    let report = run_checks(&Scene::default(), &spec, &BudgetActuals::default());
    std::fs::remove_dir_all(refs).unwrap();

    assert_eq!(invalid_camera.code(), "E-IMAGE-004");
    assert!(score > 0.0);
    assert_eq!(report.checks[0].code, Some("E-IMAGE-003"));
    assert_eq!(
        report.checks[0].value.as_ref().unwrap().as_f64(),
        Some(score)
    );
    assert!(report.checks[1].pass);
    assert_eq!(report.checks[2].code, Some("E-IMAGE-001"));
    assert!(
        report.checks[2]
            .message
            .as_ref()
            .unwrap()
            .contains("preview --propose-refs")
    );
    assert_eq!(report.checks[3].code, Some("E-IMAGE-004"));
    assert_eq!(report.checks[4].code, Some("E-IMAGE-002"));
}

#[test]
fn invalid_check_inputs_are_reported_without_short_circuiting() {
    let spec = ChecksSpec {
        bounds: vec![
            BoundsCheck {
                id: "box_a".into(),
                top: Some(1.0),
                tol: -1.0,
                ..Default::default()
            },
            BoundsCheck {
                id: "box_a".into(),
                ..Default::default()
            },
        ],
        budget: BudgetCheck {
            memory_mb: Some(4.0),
            ..Default::default()
        },
        image: Some(ImageCheck {
            cameras: vec![],
            refs: PathBuf::new(),
            max_diff: 0.0,
        }),
        ..Default::default()
    };
    let usage = BudgetActuals {
        memory_mb: f64::NAN,
        ..Default::default()
    };
    let report = run_checks(&scene(cube()), &spec, &usage);
    assert_eq!(report.summary.failed, 4);
    assert_eq!(report.checks[0].code, Some("E-BOUNDS-001"));
    assert_eq!(report.checks[1].code, Some("E-BOUNDS-001"));
    assert_eq!(report.checks[2].code, Some("E-BUDGET-002"));
    assert_eq!(report.checks[3].code, Some("E-IMAGE-004"));
    assert!(!serde_json::to_string(&report).unwrap().contains("null"));
}

#[test]
fn duplicate_ids_and_out_of_range_coordinates_are_rejected() {
    let mut scene = scene(cube());
    scene.nodes.push(scene.nodes[0].clone());
    assert!(stats(&scene).is_err());
    assert!(measure(&scene, "*").is_err());
    assert!(measure_all(&scene).is_err());

    let mut mesh = cube();
    mesh.positions[0] = [1e20; 3];
    assert_eq!(watertight(&mesh).unwrap_err().code(), "E-GEOM-011");
}

#[test]
fn literal_selectors_include_only_their_own_architectural_parts() {
    let mut scene = scene(cube());
    for (id, z) in [("box_a/portal/south", 4.), ("box_ab", 8.)] {
        scene.nodes.push(Node {
            id: id.into(),
            mesh: "box".into(),
            instances: vec![Transform::translation([0., 0., z])],
        });
    }
    let m = measure(&scene, "box_a").unwrap();
    assert_eq!(m.instances, 2);
    assert_eq!(m.size[2], 5.);
    assert!(m.watertight);
}

#[test]
fn named_opening_metrics_resolve_ids_and_name_the_host_in_failures() {
    let s = scene(cube());
    let mut scope = MeasurementScope::default();
    let primary = vastu_mesh::Aabb {
        min: [-1.5, -3.5, 0.],
        max: [1.5, 3.5, 5.],
    };
    scope.add_opening("gate/openings/passage/south", "gate", primary, 7., 5.);
    scope.add_opening(
        "gate/openings/passage/south/step1",
        "gate",
        vastu_mesh::Aabb {
            min: [-1.5, -4., 0.],
            max: [-1., 4., 5.],
        },
        8.,
        5.,
    );
    let opening = scope.measure(&s, "passage").unwrap();
    assert_eq!(opening.size, [3., 7., 5.]);
    assert_eq!(opening.hosts, ["gate"]);
    assert_eq!(opening.placements[0].bounds, primary);
    let checks = ChecksSpec {
        assert: [
            "size_y(passage) == 7",
            "clear_width(passage) == 7",
            "clear_height(gate/openings/passage/south) == 5",
            "clear_width(gate/openings/passage/south/step1) == 8",
            "clear_height(passage) == 12",
            "clear_width(box_a) == 1",
        ]
        .map(|s| s.parse().unwrap())
        .into(),
        ..Default::default()
    };
    let report = run_checks_with_scope(&s, &checks, &BudgetActuals::default(), &scope);
    assert_eq!((report.summary.passed, report.summary.failed), (4, 2));
    assert_eq!(report.checks[4].hosts, ["gate"]);
    assert!(report.checks[4].message.as_ref().unwrap().contains("gate"));
    assert_eq!(report.checks[5].code, Some("E-GEOM-011"));
    scope.add_opening("other/openings/passage/east", "other", primary, 7., 5.);
    let ambiguous = scope.measure(&s, "passage").unwrap_err().to_string();
    assert!(ambiguous.contains("gate") && ambiguous.contains("other"));
}

#[test]
fn assembly_measure_tracks_copies_and_solid_check_names_exclusions() {
    let mut s = scene(cube());
    for (id, translation) in [
        ("box_a_a1", [0., 5., 0.]),
        ("box_a_a1/roof", [0., 5., 1.]),
        ("box_a_my", [0., -5., 0.]),
        ("box_a/roof", [0., 0., 1.]),
    ] {
        s.nodes.push(Node {
            id: id.into(),
            mesh: "box".into(),
            instances: vec![Transform::translation(translation)],
        });
    }
    s.meshes.insert(
        "open".into(),
        Mesh {
            indices: vec![0, 1, 2],
            positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            ..Default::default()
        },
    );
    for id in ["terrain", "water", "avenue_trees"] {
        s.nodes.push(Node {
            id: id.into(),
            mesh: "open".into(),
            instances: vec![Transform::IDENTITY],
        });
    }
    let targets = BTreeMap::from([(
        "box_a".into(),
        vec!["box_a".into(), "box_a_a1".into(), "box_a_my".into()],
    )]);
    let scope = MeasurementScope::new(&targets);
    let m = scope.measure(&s, "box_a").unwrap();
    assert_eq!(m.instances, 3);
    assert_eq!(m.triangles, 60);
    assert_eq!(m.bounds_min, [0., -5., 0.]);
    assert_eq!(m.bounds_max, [1., 6., 2.]);
    assert_eq!(m.placements[1].parts, ["box_a_a1", "box_a_a1/roof"]);
    assert_eq!(m.placements[1].bounds.max, [1., 6., 2.]);
    assert_eq!(scope.measure(&s, "box_a_my").unwrap().size, [1.; 3]);

    let exclusions = BTreeMap::from([
        ("terrain".into(), "heightfield".into()),
        ("water".into(), "river surface".into()),
        ("avenue_trees".into(), "foliage".into()),
    ]);
    let row = check_watertight_parts(&s, &exclusions);
    assert!(row.pass);
    assert_eq!(row.id, "watertight.parts");
    let saved = serde_json::to_value(row).unwrap();
    assert_eq!(saved["coverage"]["excluded"]["avenue_trees"], "foliage");
    assert_eq!(saved["coverage"]["covered"].as_array().unwrap().len(), 5);
    assert!(!check_watertight_parts(&s, &BTreeMap::new()).pass);
}
