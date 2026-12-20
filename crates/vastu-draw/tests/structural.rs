//! Structural sheets from the `S-` id convention.

use vastu_bim::{
    Beam, BeamKind, Building, Column, ConcreteSpec, ElementClass, Footing, FootingShape, GridAxis,
    GridDirection, Level, RebarSet, Section, Sheet as Definition, SheetView, StructuralMaterials,
    Structure, ValueStatus,
};
use vastu_draw::{DrawError, Shape, Sheet, pdf, svg};

fn building() -> Building {
    let col = |id: &str, line: &str, at: [f64; 2]| Column {
        id: id.into(),
        line: line.into(),
        level: "ground".into(),
        at,
        grid: None,
        base: -1.1,
        top: 3.0,
        section: Section::Rect { b: 0.4, h: 0.3 },
        rotation_deg: 0.0,
    };
    let footing = |id: &str, column: &str, at: [f64; 2]| Footing {
        id: id.into(),
        shape: FootingShape::Isolated { l: 1.2, w: 1.2 },
        at,
        thickness: 0.4,
        bottom: -1.5,
        supports: vec![column.into()],
    };
    let bar = |host: &str, mark: &str, d, shape: &str, n, len, layer: &str| RebarSet {
        mark: mark.into(),
        host: host.into(),
        diameter_mm: d,
        shape_code: shape.into(),
        count: n,
        spacing_mm: None,
        cut_length_mm: len,
        layer: layer.into(),
    };
    let spec = |element, grade: &str, cover| ConcreteSpec {
        element,
        grade: grade.into(),
        fck_mpa: 35.0,
        cover_mm: cover,
        exposure: "test".into(),
        source: "test".into(),
        status: ValueStatus::Practice,
    };
    let axis = |name: &str, direction, offset| GridAxis {
        name: name.into(),
        direction,
        offset,
    };
    Building {
        id: "t".into(),
        name: "Test house".into(),
        levels: vec![Level {
            id: "ground".into(),
            name: "Ground floor".into(),
            elevation: 0.0,
            height: 3.0,
        }],
        structure: Some(Structure {
            materials: StructuralMaterials {
                concrete: vec![
                    spec(ElementClass::Foundation, "C40", 75.0),
                    spec(ElementClass::GroundBeam, "C40", 75.0),
                    spec(ElementClass::Column, "C35", 30.0),
                    spec(ElementClass::Beam, "C35", 30.0),
                ],
                ..Default::default()
            },
            grid: vec![
                axis("A", GridDirection::X, 0.0),
                axis("B", GridDirection::X, 4.0),
                axis("1", GridDirection::Y, 0.0),
                axis("2", GridDirection::Y, 3.0),
            ],
            columns: vec![col("c1", "c1", [0.0, 0.0]), col("c2", "c2", [4.0, 0.0])],
            beams: vec![Beam {
                id: "gb1".into(),
                kind: BeamKind::Ground,
                level: "ground".into(),
                start: [0.0, 0.0],
                end: [4.0, 0.0],
                top: -0.05,
                b: 0.3,
                h: 0.5,
                supports: vec!["c1".into(), "c2".into()],
            }],
            footings: vec![
                footing("f1", "c1", [0.0, 0.0]),
                footing("f2", "c2", [4.0, 0.0]),
            ],
            rebar: vec![
                bar("f1", "f1-b1", 12, "00", 8, 1050, "bottom x"),
                bar("f2", "f2-b1", 12, "00", 8, 1050, "bottom x"),
                bar(
                    "c1",
                    "c1-v1",
                    16,
                    "11",
                    6,
                    4600,
                    "vertical (starter bent into footing)",
                ),
                bar("c1", "c1-l2", 8, "51", 14, 1300, "links"),
                bar("gb1", "gb1-b1", 16, "00", 3, 4300, "bottom"),
            ],
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn def(id: &str, scale: u32, view: SheetView) -> Definition {
    Definition {
        id: id.into(),
        title: format!("Sheet {id}"),
        paper: "A1".into(),
        scale,
        view,
    }
}

fn plan_view() -> SheetView {
    SheetView::Plan {
        level: "ground".into(),
        cut_height: 0.0,
    }
}

#[test]
fn structural_sheets_draw_and_carry_the_notes() {
    let b = building();
    let defs = [
        def("S-100", 50, plan_view()),
        def("S-101", 50, plan_view()),
        def(
            "S-201",
            50,
            SheetView::Schedule {
                of: vastu_bim::ScheduleOf::Rooms,
            },
        ),
        def("S-301", 20, plan_view()),
    ];
    let sheets: Vec<Sheet> = defs
        .iter()
        .map(|d| Sheet::from_building(&b, d, "2026-01-01", "A", &[]).unwrap())
        .collect();
    for s in &sheets {
        assert!(
            s.info
                .notes
                .iter()
                .any(|n| n.contains("requires structural engineer design and stamp"))
        );
        let svg = svg(s).unwrap();
        assert!(
            svg.contains("Not for construction: requires review and stamp by a licensed engineer")
        );
        assert!(svg.contains("Preliminary: requires structural engineer design and stamp"));
    }
    let bytes = pdf(&sheets).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    assert_eq!(text.matches("/Type /Page /Parent").count(), 4);
    assert_eq!(bytes, pdf(&sheets).unwrap());
    // The foundation plan draws both footings (closed outlines on S-FTNG).
    let view = &sheets[0].viewports[0].view;
    let footings = view
        .entities
        .iter()
        .filter(|e| e.layer == "S-FTNG" && matches!(e.shape, Shape::Polyline { .. }))
        .count();
    assert_eq!(footings, 2);
    // Schedules: one footing type, two column types (c2 has no bars), one beam type, no slab rows.
    let tables: Vec<_> = sheets[2].viewports[0]
        .view
        .entities
        .iter()
        .filter_map(|e| match &e.shape {
            Shape::Table { table, .. } => Some(table),
            _ => None,
        })
        .collect();
    assert_eq!(tables.len(), 4);
    assert_eq!(tables[0].rows.len(), 1);
    assert_eq!(tables[0].rows[0][0], "F1");
    assert_eq!(tables[0].rows[0].last().unwrap(), "f1 f2");
    assert_eq!(tables[1].rows.len(), 2);
    assert_eq!(tables[2].rows.len(), 1);
    assert!(tables[3].rows.is_empty());
}

#[test]
fn structural_sheet_without_structure_or_with_unknown_number_fails() {
    let mut b = building();
    let d = def("S-100", 50, plan_view());
    b.structure = None;
    assert!(matches!(
        Sheet::from_building(&b, &d, "2026-01-01", "A", &[]),
        Err(DrawError::Invalid { .. })
    ));
    let b = building();
    let d = def("S-900", 50, plan_view());
    assert!(matches!(
        Sheet::from_building(&b, &d, "2026-01-01", "A", &[]),
        Err(DrawError::Unsupported { .. })
    ));
}

/// Services views are drawn by a later task: they issue as labelled placeholders.
#[test]
fn services_sheets_issue_as_labelled_placeholders() {
    let b = building();
    for view in [
        SheetView::ServicesPlan {
            level: "ground".into(),
            systems: vec![vastu_bim::SystemKind::ColdWater],
        },
        SheetView::SingleLine { board: None },
        SheetView::Riser {
            system: "cold_water".into(),
        },
    ] {
        let s = Sheet::from_building(&b, &def("M-101", 100, view), "2026-01-01", "A", &[]).unwrap();
        let svg = svg(&s).unwrap();
        assert!(svg.contains("Not drawn yet"));
        assert!(svg.contains("Preliminary: requires MEP engineer design and stamp"));
        assert!(svg.contains("Not for construction"));
    }
}
