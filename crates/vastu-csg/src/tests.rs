use super::*;
use vastu_mesh::Transform;

fn tetrahedron(name: &str) -> Mesh {
    Mesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ],
        indices: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3],
        material_slots: vec![name.into()],
        ..Mesh::default()
    }
}

#[test]
fn union_and_intersection_remap_material_names() {
    let a = tetrahedron("stone");
    let mut b = tetrahedron("inlay");
    b.transform(&Transform::translation([0.25, 0.0, 0.0]));
    for result in [union(&a, &b), intersect(&a, &b)] {
        let output = result.unwrap();
        assert_eq!(output.stats.input_tris, 8);
        assert_eq!(output.mesh.material_slots, ["stone", "inlay"]);
        assert!(output.mesh.triangle_slots.contains(&0));
        assert!(output.mesh.triangle_slots.contains(&1));
    }
    b.material_slots.clone_from(&a.material_slots);
    let mesh = union(&a, &b).unwrap().mesh;
    assert_eq!(mesh.material_slots, ["stone"]);
    assert!(mesh.triangle_slots.iter().all(|&s| s == 0));
}

#[test]
fn subtraction_interpolates_uvs_and_orients_reveals() {
    let mut a = tetrahedron("stone");
    a.uvs = a
        .positions
        .iter()
        .map(|&[x, y, _]| [x as f32 + 1.0, y as f32 + 1.0])
        .collect();
    let mut b = tetrahedron("tool");
    b.transform(&Transform::translation([0.5, 0.0, 0.0]));
    let mesh = subtract(&a, &b).unwrap().mesh;
    assert_eq!(mesh.material_slots, ["stone"]);
    assert_eq!(mesh.normals.len(), mesh.vertex_count());
    let mut reveal = false;
    for (i, &[x, y, _]) in mesh.positions.iter().enumerate() {
        if mesh.normals[i] == [1.0, 0.0, 0.0] {
            assert_eq!(x, 0.5);
            assert_eq!(mesh.uvs[i], [0.0, 0.0]);
            reveal = true;
        } else {
            assert_eq!(mesh.uvs[i], [(x + 1.0) as f32, (y + 1.0) as f32]);
        }
    }
    assert!(reveal);
}

#[test]
fn open_cutter_names_the_mesh_and_adjacent_faces() {
    let wall = tetrahedron("stone");
    let mut cutter = Cutter {
        id: "broken".into(),
        mesh: tetrahedron("tool"),
    };
    cutter.mesh.indices.truncate(9);
    let error = subtract_many(&wall, &[cutter]).unwrap_err();
    let CsgError::NonWatertight(diagnostic) = error else {
        panic!("expected the missing face to be diagnosed, got {error}");
    };
    assert_eq!(diagnostic.code, "E-BOOL-002");
    assert_eq!(diagnostic.cutter.as_deref(), Some("broken"));
    assert_eq!(diagnostic.faces, [0, 1, 2]);
}

#[test]
fn empty_results_and_malformed_inputs_are_errors() {
    let a = tetrahedron("stone");
    let mut b = a.clone();
    b.transform(&Transform::translation([2.0, 0.0, 0.0]));
    assert!(matches!(intersect(&a, &b), Err(CsgError::Volume(_))));
    assert_eq!(subtract(&a, &b).unwrap().diagnostics[0].code, "W-BOOL-001");

    b.triangle_slots = vec![1; 4];
    assert!(matches!(union(&a, &b), Err(CsgError::Invalid(_))));
    b.triangle_slots.clear();
    b.positions[1][0] = f64::NAN;
    assert!(matches!(subtract(&a, &b), Err(CsgError::Invalid(_))));
}

#[test]
fn sub_threshold_cuts_are_warned_and_retained() {
    let a = tetrahedron("stone");
    for (size, scale) in [(1.0, 0.001), (10.0, 0.005)] {
        let mut target = a.clone();
        target.transform(&Transform::scale([size; 3]));
        let mut mesh = a.clone();
        mesh.transform(&Transform::scale([scale; 3]));
        mesh.transform(&Transform::translation([0.1; 3]));
        let cutter = Cutter {
            id: "pin".into(),
            mesh,
        };
        let out = subtract_many(&target, &[cutter]).unwrap();
        assert_eq!(out.diagnostics.len(), 1);
        assert_eq!(out.diagnostics[0].cutter.as_deref(), Some("pin"));
        let measured = validate(&out.mesh, "result", None).unwrap();
        let expected = (size.powi(3) - scale.powi(3)) / 6.0;
        assert!((measured - expected).abs() < 1e-12);
    }
}
