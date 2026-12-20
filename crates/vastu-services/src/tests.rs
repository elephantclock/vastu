use super::*;
use vastu_bim::*;

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

fn level(id: &str, elevation: f64, height: f64) -> Level {
    Level {
        id: id.into(),
        name: id.into(),
        elevation,
        height,
    }
}

pub(crate) fn pack() -> RulePack {
    RulePack {
        id: "p".into(),
        name: "p".into(),
        jurisdiction: None,
        version: "1".into(),
        values: Default::default(),
        checks: vec![],
        texts: Default::default(),
    }
}

pub(crate) fn system(id: &str, kind: SystemKind, source: &str, at: P3) -> System {
    System {
        id: id.into(),
        kind,
        name: id.into(),
        nodes: vec![Node {
            id: source.into(),
            position: at,
            kind: NodeKind::Source {
                element: source.into(),
            },
        }],
        segments: vec![],
        auto: true,
        terminals: vec![],
    }
}

/// Two storeys over a site level, a plumbing shaft, a roof tank and a buried chamber.
pub(crate) fn house(purpose: ShaftPurpose) -> Building {
    let mut b = Building {
        levels: vec![
            level("site", 0.0, 2.0),
            level("g", 0.5, 3.0),
            level("f", 3.5, 3.0),
            level("r", 6.5, 1.0),
        ],
        wall_types: vec![WallType {
            id: "ext".into(),
            name: "ext".into(),
            external: true,
            layers: vec![Layer {
                material: "block".into(),
                thickness: 0.2,
                function: LayerFunction::Structure,
            }],
        }],
        shafts: vec![Shaft {
            id: "sh".into(),
            outline: rect(1.8, 2.3, 2.2, 2.7),
            from_level: "g".into(),
            to_level: "r".into(),
            purpose,
        }],
        site: Some(Site {
            plot: rect(-2.0, -2.0, 9.0, 6.0),
            ..Default::default()
        }),
        ..Default::default()
    };
    for (l, name) in [("g", "bath"), ("f", "bath_f")] {
        let corners = rect(0.0, 0.0, 4.0, 3.0);
        for i in 0..4 {
            b.walls.push(Wall {
                id: format!("{name}_w{i}"),
                level: l.into(),
                wall_type: "ext".into(),
                start: corners[i],
                end: corners[(i + 1) % 4],
                height: None,
                base_offset: 0.0,
            });
        }
        b.rooms.push(Room {
            id: name.into(),
            level: l.into(),
            name: name.into(),
            room_use: RoomUse::Bathroom,
            boundary: corners,
            ceiling_height: Some(2.5),
            floor_finish: None,
        });
    }
    b.roofs.push(Roof {
        id: "roof".into(),
        level: "r".into(),
        outline: rect(0.0, 0.0, 4.0, 3.0),
        thickness: 0.2,
        kind: RoofKind::Flat {
            fall: 0.02,
            parapet_height: 1.0,
        },
        material: "render".into(),
    });
    for (id, room, kind, at) in [
        ("basin_g", "bath", FixtureKind::Basin, [3.0, 1.0]),
        ("wc_f", "bath_f", FixtureKind::Wc, [3.0, 2.0]),
    ] {
        b.fixtures.push(Fixture {
            id: id.into(),
            room: room.into(),
            kind,
            position: at,
            rotation_deg: 0.0,
            connections: vec![],
        });
    }
    for (id, lvl, kind, at) in [
        (
            "tank",
            "r",
            EquipmentKind::WaterTank { litres: 500.0 },
            [1.0, 1.0, 0.3],
        ),
        (
            "ic",
            "site",
            EquipmentKind::InspectionChamber { depth_m: 1.0 },
            [6.0, 1.0, -0.3],
        ),
    ] {
        b.equipment.push(Equipment {
            id: id.into(),
            level: lvl.into(),
            room: None,
            kind,
            position: at,
            rotation_deg: 0.0,
            connections: vec![],
        });
    }
    b.systems = vec![
        system("cw", SystemKind::ColdWater, "tank", [1.0, 1.0, 6.8]),
        system("dr", SystemKind::Drainage, "ic", [6.0, 1.0, -0.3]),
    ];
    b
}

#[test]
fn routes_every_terminal_through_the_shaft_as_trees() {
    let b = house(ShaftPurpose::Plumbing);
    let out = design(&b, None, &pack());
    assert!(out.findings.is_empty(), "{:?}", out.findings);
    let mut routed = b.clone();
    routed.systems = out.systems.clone();
    // Network checks only: the low head on the first floor (no booster) is a plumbing finding.
    let findings: Vec<_> = check(&routed, &pack())
        .into_iter()
        .filter(|f| f.code.contains("-SVC-"))
        .collect();
    assert!(findings.is_empty(), "{findings:?}");
    let cw = &out.systems[0];
    // Both basins and the WC are fed; the run descends the shaft from the roof.
    let terminals: Vec<_> = cw
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, NodeKind::Terminal { .. }))
        .map(|n| n.id.as_str())
        .collect();
    assert_eq!(terminals, ["wc_f", "basin_g"]);
    assert!(cw.nodes.iter().any(|n| n.kind
        == NodeKind::Riser {
            shaft: Some("sh".into())
        }));
    assert!(cw.segments.iter().all(|s| s.material == "pp_r"));
    // Drainage: the WC falls through the ground-floor void and the shaft to the chamber;
    // the ground-floor basin goes below the slab (on grade) to the same chamber.
    let dr = &out.systems[1];
    assert_eq!(dr.segments.iter().filter(|s| s.to == "basin_g").count(), 1);
    assert!(dr.segments.iter().all(|s| s.material == "upvc"));
    // Deterministic.
    assert_eq!(design(&b, None, &pack()).systems, out.systems);
}

#[test]
fn a_shaft_closed_to_the_kind_leaves_terminals_unconnected() {
    let b = house(ShaftPurpose::Electrical);
    let out = design(&b, None, &pack());
    let unconnected: Vec<_> = out
        .findings
        .iter()
        .filter(|f| f.code == "W-SVC-001" && f.system == "cw")
        .map(|f| f.element.as_str())
        .collect();
    assert_eq!(unconnected, ["wc_f", "basin_g"]);
    let mut routed = b.clone();
    routed.systems = out.systems;
    assert!(
        check(&routed, &pack())
            .iter()
            .any(|f| f.code == "W-SVC-001" && f.element == "wc_f")
    );
}

#[test]
fn checks_find_loops_falls_structure_and_plot() {
    let mut b = house(ShaftPurpose::Plumbing);
    let node = |id: &str, at: P3, kind| Node {
        id: id.into(),
        position: at,
        kind,
    };
    let seg = |id: &str, from: &str, to: &str| Segment {
        id: id.into(),
        from: from.into(),
        to: to.into(),
        route: vec![],
        size: None,
        material: "upvc".into(),
    };
    b.systems = vec![System {
        id: "x".into(),
        kind: SystemKind::Drainage,
        name: "x".into(),
        nodes: vec![
            node(
                "ic",
                [6.0, 1.0, -1.0],
                NodeKind::Source {
                    element: "ic".into(),
                },
            ),
            node("a", [3.0, 1.0, -1.0], NodeKind::Junction),
            node("b", [12.0, 1.0, -0.5], NodeKind::Junction),
            node("c", [0.0, 0.0, 0.0], NodeKind::Cap),
        ],
        segments: vec![
            seg("s1", "ic", "a"),
            seg("s2", "a", "b"),
            seg("s3", "b", "ic"),
        ],
        auto: false,
        terminals: vec![],
    }];
    b.structure = Some(Structure {
        columns: vec![Column {
            id: "col".into(),
            line: "c".into(),
            level: "g".into(),
            at: [4.5, 1.0],
            grid: None,
            base: -2.0,
            top: 3.0,
            section: Section::Rect { b: 0.3, h: 0.3 },
            rotation_deg: 0.0,
        }],
        ..Default::default()
    });
    let codes: Vec<_> = check(&b, &pack()).iter().map(|f| f.code).collect();
    for code in [
        "E-SVC-002",
        "W-SVC-003",
        "W-SVC-004",
        "E-SVC-005",
        "E-SVC-006",
    ] {
        assert!(codes.contains(&code), "{code} missing from {codes:?}");
    }
}

#[test]
fn checks_find_joined_sources_and_shallow_voids() {
    let mut b = house(ShaftPurpose::Plumbing);
    // Two sources in one part of an explicit network (W-SVC-007).
    b.systems.push(System {
        id: "y".into(),
        kind: SystemKind::Drainage,
        name: "y".into(),
        nodes: vec![
            Node {
                id: "ic".into(),
                position: [6.0, 1.0, -1.0],
                kind: NodeKind::Source {
                    element: "ic".into(),
                },
            },
            Node {
                id: "tank".into(),
                position: [6.0, 3.0, -0.9],
                kind: NodeKind::Source {
                    element: "tank".into(),
                },
            },
        ],
        segments: vec![Segment {
            id: "s1".into(),
            from: "ic".into(),
            to: "tank".into(),
            route: vec![],
            size: None,
            material: "upvc".into(),
        }],
        auto: false,
        terminals: vec![],
    });
    // A downstand beam over the ground floor reaching the ceiling (W-SVC-008).
    b.structure = Some(Structure {
        beams: vec![Beam {
            id: "bm".into(),
            kind: BeamKind::Floor,
            level: "f".into(),
            start: [0.0, 1.5],
            end: [4.0, 1.5],
            top: 3.5,
            b: 0.25,
            h: 0.5,
            supports: vec![],
        }],
        ..Default::default()
    });
    let f = check(&b, &pack());
    assert!(
        f.iter().any(|x| x.code == "W-SVC-007" && x.system == "y"),
        "{f:?}"
    );
    assert!(
        f.iter().any(|x| x.code == "W-SVC-008" && x.element == "g"),
        "{f:?}"
    );
    assert!(
        design(&b, b.structure.as_ref(), &pack())
            .findings
            .iter()
            .any(|x| x.code == "W-SVC-008")
    );
}
