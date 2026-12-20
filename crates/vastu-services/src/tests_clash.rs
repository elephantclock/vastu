//! Tests of the clash and sleeve module (w23-svc-clash).
use super::tests::pack;
use super::*;
use crate::clash::analyse;
use vastu_bim::*;

fn run(id: &str, kind: SystemKind, a: P3, b: P3, nominal: f64) -> System {
    let node = |n: &str, p: P3| Node {
        id: n.into(),
        position: p,
        kind: NodeKind::Junction,
    };
    System {
        id: id.into(),
        kind,
        name: id.into(),
        nodes: vec![node("a", a), node("b", b)],
        segments: vec![Segment {
            id: "s1".into(),
            from: "a".into(),
            to: "b".into(),
            route: vec![],
            size: Some(if kind == SystemKind::Power {
                SegmentSize::Cable {
                    cores: 3,
                    csa_mm2: 2.5,
                }
            } else {
                SegmentSize::Pipe {
                    nominal_mm: nominal,
                }
            }),
            material: "x".into(),
        }],
        auto: false,
        terminals: vec![],
    }
}

fn building(systems: Vec<System>) -> Building {
    Building {
        levels: vec![Level {
            id: "g".into(),
            name: "Ground".into(),
            elevation: 0.0,
            height: 3.0,
        }],
        systems,
        structure: Some(Structure::default()),
        ..Default::default()
    }
}

fn codes(b: &Building) -> Vec<&'static str> {
    analyse(b, &pack()).clashes.iter().map(|c| c.code).collect()
}

#[test]
fn column_hit_is_an_error_and_a_miss_is_not() {
    let mut b = building(vec![run(
        "p",
        SystemKind::ColdWater,
        [0.0, 0.0, 1.0],
        [4.0, 0.0, 1.0],
        25.0,
    )]);
    b.structure.as_mut().unwrap().columns.push(Column {
        id: "c1".into(),
        line: "c1".into(),
        level: "g".into(),
        at: [2.0, 0.0],
        grid: None,
        base: 0.0,
        top: 3.0,
        section: Section::Rect { b: 0.3, h: 0.3 },
        rotation_deg: 0.0,
    });
    assert_eq!(codes(&b), ["E-CLS-001"]);
    b.systems[0].nodes[0].position[1] = 0.5;
    b.systems[0].nodes[1].position[1] = 0.5;
    assert!(codes(&b).is_empty());
}

#[test]
fn beam_crossing_gets_a_sleeve_with_the_margin() {
    let mut b = building(vec![run(
        "p",
        SystemKind::Drainage,
        [0.0, 0.0, 2.75],
        [4.0, 0.0, 2.75],
        100.0,
    )]);
    b.structure.as_mut().unwrap().beams.push(Beam {
        id: "b1".into(),
        kind: BeamKind::Floor,
        level: "g".into(),
        start: [2.0, -1.0],
        end: [2.0, 1.0],
        top: 3.0,
        b: 0.2,
        h: 0.5,
        supports: vec![],
    });
    let r = analyse(&b, &pack());
    assert_eq!(codes(&b), ["W-CLS-002"]);
    assert_eq!(r.sleeves.len(), 1);
    let s = &r.sleeves[0];
    assert_eq!((s.host.as_str(), s.host_kind, s.axis), ("b1", "beam", "x"));
    // 100 mm bore x 1.1 + 50 mm margin = 160 mm
    assert_eq!(s.width_mm, 160.0);
    assert_eq!(s.id, "SL001");
}

#[test]
fn walls_record_a_sleeve_without_a_finding() {
    let mut b = building(vec![run(
        "p",
        SystemKind::ColdWater,
        [0.0, 0.0, 2.0],
        [4.0, 0.0, 2.0],
        25.0,
    )]);
    b.wall_types.push(WallType {
        id: "w".into(),
        name: "w".into(),
        external: false,
        layers: vec![Layer {
            material: "block".into(),
            thickness: 0.2,
            function: LayerFunction::Structure,
        }],
    });
    b.walls.push(Wall {
        id: "w1".into(),
        level: "g".into(),
        wall_type: "w".into(),
        start: [2.0, -2.0],
        end: [2.0, 2.0],
        height: None,
        base_offset: 0.0,
    });
    let r = analyse(&b, &pack());
    assert!(r.clashes.is_empty());
    assert_eq!(r.sleeves.len(), 1);
    assert_eq!(r.sleeves[0].host_kind, "wall");
}

#[test]
fn slab_penetration_needs_a_shaft_or_hole() {
    let outline = vec![[-5.0, -5.0], [5.0, -5.0], [5.0, 5.0], [-5.0, 5.0]];
    let mk = |x: f64| {
        let mut b = building(vec![run(
            "p",
            SystemKind::Drainage,
            [x, 0.0, -0.5],
            [x, 0.0, 0.5],
            100.0,
        )]);
        b.slabs.push(Slab {
            id: "sl".into(),
            level: "g".into(),
            outline: outline.clone(),
            holes: vec![],
            thickness: 0.2,
            top: 0.0,
            material: "c".into(),
            on_grade: false,
        });
        b.shafts.push(Shaft {
            id: "sh".into(),
            outline: vec![[1.0, -0.5], [2.0, -0.5], [2.0, 0.5], [1.0, 0.5]],
            from_level: "g".into(),
            to_level: "g".into(),
            purpose: ShaftPurpose::Plumbing,
        });
        b
    };
    let outside = mk(-2.0);
    assert_eq!(codes(&outside), ["W-CLS-005"]);
    let r = analyse(&outside, &pack());
    assert_eq!((r.sleeves.len(), r.sleeves[0].host_kind), (1, "slab"));
    let inside = mk(1.5);
    assert!(codes(&inside).is_empty());
    assert!(analyse(&inside, &pack()).sleeves.is_empty());
}

#[test]
fn services_clash_and_clearance() {
    // Two pipes crossing at one point.
    let b = building(vec![
        run(
            "a",
            SystemKind::ColdWater,
            [0.0, 0.0, 2.0],
            [4.0, 0.0, 2.0],
            25.0,
        ),
        run(
            "b",
            SystemKind::Drainage,
            [2.0, -2.0, 2.0],
            [2.0, 2.0, 2.0],
            25.0,
        ),
    ]);
    assert_eq!(codes(&b), ["E-CLS-003"]);
    // 40 mm apart, 27.5 mm pipes: 12.5 mm gap against 25 mm.
    let b = building(vec![
        run(
            "a",
            SystemKind::ColdWater,
            [0.0, 0.0, 2.0],
            [4.0, 0.0, 2.0],
            25.0,
        ),
        run(
            "b",
            SystemKind::Drainage,
            [0.0, 0.0, 2.04],
            [4.0, 0.0, 2.04],
            25.0,
        ),
    ]);
    assert_eq!(codes(&b), ["W-CLS-004"]);
    // Plenty of room.
    let b = building(vec![
        run(
            "a",
            SystemKind::ColdWater,
            [0.0, 0.0, 2.0],
            [4.0, 0.0, 2.0],
            25.0,
        ),
        run(
            "b",
            SystemKind::Drainage,
            [0.0, 0.0, 2.3],
            [4.0, 0.0, 2.3],
            25.0,
        ),
    ]);
    assert!(codes(&b).is_empty());
}

#[test]
fn electrical_to_water_needs_150_mm_in_parallel() {
    let mk = |dz: f64| {
        building(vec![
            run(
                "w",
                SystemKind::ColdWater,
                [0.0, 0.0, 2.0],
                [4.0, 0.0, 2.0],
                25.0,
            ),
            run(
                "e",
                SystemKind::Power,
                [0.0, 0.0, 2.0 + dz],
                [4.0, 0.0, 2.0 + dz],
                0.0,
            ),
        ])
    };
    // centre distance 0.1 m: gap ~ 72 mm, below 150 mm
    assert_eq!(codes(&mk(0.1)), ["W-CLS-004"]);
    assert!(codes(&mk(0.25)).is_empty());
    // Crossing at right angles only needs the ordinary 25 mm.
    let b = building(vec![
        run(
            "w",
            SystemKind::ColdWater,
            [0.0, 0.0, 2.0],
            [4.0, 0.0, 2.0],
            25.0,
        ),
        run(
            "e",
            SystemKind::Power,
            [2.0, -2.0, 2.1],
            [2.0, 2.0, 2.1],
            0.0,
        ),
    ]);
    assert!(codes(&b).is_empty());
}

#[test]
fn analysis_is_deterministic_and_findings_use_registry_codes() {
    let b = building(vec![
        run(
            "a",
            SystemKind::ColdWater,
            [0.0, 0.0, 2.0],
            [4.0, 0.0, 2.0],
            25.0,
        ),
        run(
            "b",
            SystemKind::Drainage,
            [2.0, -2.0, 2.0],
            [2.0, 2.0, 2.0],
            25.0,
        ),
    ]);
    let (x, y) = (analyse(&b, &pack()), analyse(&b, &pack()));
    assert_eq!(x, y);
    assert!(x.findings().iter().all(|f| f.code.contains("-CLS-")));
    assert!(x.note.contains("Not for construction"));
}
