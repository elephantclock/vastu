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

// ---------------------------------------------------------------------------------------
// Electrical and fire alarm (w22-electrical)
// ---------------------------------------------------------------------------------------

#[allow(clippy::field_reassign_with_default)]
mod electrical_fire {
    use super::*;
    use crate::electrical::analyze;
    use crate::electrical_route::{lengths, shared_lane};
    use crate::electrical_size::{Duty, choose, mv_per_a_m};

    fn dev(id: &str, room: &str, kind: DeviceKind, at: P2, load: f64) -> Device {
        Device {
            id: id.into(),
            room: Some(room.into()),
            level: None,
            kind,
            position: at,
            height: 1.0,
            load_w: load,
        }
    }

    fn socket(id: &str, room: &str, at: P2) -> Device {
        dev(
            id,
            room,
            DeviceKind::Socket { amps: 13, gangs: 2 },
            at,
            200.0,
        )
    }

    fn room(id: &str, level: &str, room_use: RoomUse, w: f64, h: f64) -> Room {
        Room {
            id: id.into(),
            level: level.into(),
            name: id.into(),
            room_use,
            boundary: rect(0.0, 0.0, w, h),
            ceiling_height: Some(2.5),
            floor_finish: None,
        }
    }

    fn board(id: &str, ways: u32, a: u32) -> Equipment {
        Equipment {
            id: id.into(),
            level: "g".into(),
            room: None,
            kind: EquipmentKind::DistributionBoard {
                ways,
                main_rating_a: a,
            },
            position: [0.0, 0.0, 1.5],
            rotation_deg: 0.0,
            connections: vec![],
        }
    }

    fn circuit(id: &str, bd: &str, way: u32, p: CircuitPurpose, a: u32, d: &[&str]) -> Circuit {
        Circuit {
            id: id.into(),
            board: bd.into(),
            way,
            purpose: p,
            protective_device_a: a,
            devices: d.iter().map(|s| (*s).into()).collect(),
            cable: None,
            route: vec![],
        }
    }

    #[test]
    fn voltage_drop_follows_resistivity_and_cables_follow_the_rating_rule() {
        let p = pack();
        // 2 * 0.0172 * (1 + 0.00393 * 50) / 1.5 mm2 = 27.4 mV/A/m, near the 29 of EL-106.
        let v = mv_per_a_m(1.5, false, &p);
        assert!((v - 27.4).abs() < 0.3, "{v}");
        assert!((mv_per_a_m(1.5, true, &p) / v - 3f64.sqrt() / 2.0).abs() < 1e-9);
        let duty = |device_a, len_m, group, budget_pct| Duty {
            min_csa: 4.0,
            device_a,
            design_a: 8.0,
            len_m,
            group,
            budget_pct,
            three_phase: false,
        };
        // 1.15 x 20 A = 23 A, derated 0.87: 4 mm2 (25 A) gives 21.75 A, so 6 mm2.
        assert_eq!(
            choose(&duty(20.0, 10.0, 1.0, 4.0), &p).map(|c| c.0),
            Some(6.0)
        );
        // Grouping 0.8 pushes it to 10 mm2.
        assert_eq!(
            choose(&duty(20.0, 10.0, 0.8, 4.0), &p).map(|c| c.0),
            Some(10.0)
        );
        // A tight voltage-drop budget over a long run needs more copper.
        let long = choose(&duty(20.0, 60.0, 1.0, 1.0), &p).expect("fits");
        assert!(long.0 > 6.0 && long.1 <= 1.0, "{long:?}");
        // Nothing fits an absurd run.
        assert!(choose(&duty(20.0, 5000.0, 1.0, 1.0), &p).is_none());
    }

    #[test]
    fn a_cable_walk_gives_tree_and_far_end_lengths() {
        let w = [
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 3.0, 0.0],
            [2.0, 0.0, 0.0],
            [4.0, 0.0, 0.0],
        ];
        let (total, far) = lengths(&w);
        assert!(
            (total - 7.0).abs() < 1e-9 && (far - 5.0).abs() < 1e-9,
            "{total} {far}"
        );
        let other = [[1.0, 0.0, 0.0], [5.0, 0.0, 0.0]];
        assert!((shared_lane(&w, &other) - 3.0).abs() < 1e-9);
    }

    #[test]
    fn device_rules_report_sockets_wet_rooms_and_sinks() {
        let mut b = Building::default();
        b.rooms = vec![
            room("bed", "g", RoomUse::Bedroom, 4.0, 3.0),
            room("kit", "g", RoomUse::Kitchen, 4.0, 3.0),
            room("bath", "g", RoomUse::Bathroom, 2.0, 2.0),
        ];
        b.fixtures.push(Fixture {
            id: "sink".into(),
            room: "kit".into(),
            kind: FixtureKind::KitchenSink,
            position: [1.0, 1.0],
            rotation_deg: 0.0,
            connections: vec![],
        });
        b.devices = vec![
            socket("s1", "bed", [0.5, 0.5]),
            socket("s2", "bed", [3.5, 0.5]),
            socket("k1", "kit", [1.5, 1.0]),
            socket("k2", "kit", [3.5, 1.0]),
            dev(
                "sw_k",
                "kit",
                DeviceKind::Switch {
                    gangs: 1,
                    two_way: false,
                },
                [1.0, 2.5],
                0.0,
            ),
            dev(
                "sw_b",
                "bath",
                DeviceKind::Switch {
                    gangs: 1,
                    two_way: false,
                },
                [1.0, 1.0],
                0.0,
            ),
        ];
        let f = crate::electrical_rules::check(&b, &pack());
        let has = |code: &str, el: &str| f.iter().any(|x| x.code == code && x.element == el);
        assert!(has("E-ELE-007", "bed"), "{f:?}");
        assert!(!has("E-ELE-007", "kit"), "{f:?}");
        assert!(has("E-ELE-008", "k1"), "socket 0.5 m from the sink");
        assert!(!has("E-ELE-008", "k2"));
        assert!(has("E-ELE-008", "sw_k"), "switch 1.5 m from the sink");
        assert!(has("E-ELE-008", "sw_b"), "switch in the bathroom");
    }

    #[test]
    fn boards_get_cables_rcd_zones_and_overload_checks() {
        let mut b = Building::default();
        b.rooms = vec![room("bed", "g", RoomUse::Bedroom, 4.0, 3.0)];
        b.equipment = vec![board("db", 6, 10)];
        b.devices = vec![
            socket("s1", "bed", [0.5, 0.5]),
            dev(
                "l1",
                "bed",
                DeviceKind::Light { watts: 18.0 },
                [2.0, 1.5],
                100.0,
            ),
            dev("em", "bed", DeviceKind::EmergencyLight, [2.0, 2.0], 10.0),
        ];
        let mut c1 = circuit("c_s", "db", 1, CircuitPurpose::Sockets, 20, &["s1"]);
        c1.route = vec![[0.0, 0.0, 2.5], [6.0, 0.0, 2.5], [6.0, 0.0, 0.5]];
        let mut c2 = circuit("c_l", "db", 2, CircuitPurpose::Lighting, 10, &["l1"]);
        c2.route = vec![[0.0, 0.0, 2.5], [8.0, 0.0, 2.5]];
        let c3 = circuit("c_e", "db", 3, CircuitPurpose::Lighting, 6, &["em"]);
        b.circuits = vec![c1, c2, c3];
        let r = analyze(&b, &pack());
        let db = &r.boards[0];
        let row = |id: &str| db.circuits.iter().find(|c| c.id == id).expect("row");
        // The two routes share the lane for 6 m, so both are grouped at 0.8.
        assert!((row("c_s").grouping - 0.8).abs() < 1e-9);
        assert!(row("c_s").cable_csa_mm2 >= 4.0 && row("c_l").cable_csa_mm2 >= 1.5);
        // Sockets and lighting land in different RCD zones; emergency stays outside (EL-045).
        assert!(db.rcd_zones.len() >= 2, "{:?}", db.rcd_zones);
        assert_eq!(db.rcd_exempt, ["c_e"]);
        assert!(row("c_e").rcd.starts_with("none"));
        // 3 circuits on 6 ways leave 50 % spare; the 10 A incomer is above the demand.
        assert!(
            r.findings.iter().all(|f| f.code != "E-ELE-005"),
            "{:?}",
            r.findings
        );
        // A 2 A device on the sockets circuit is below its design current once loaded.
        b.devices[0].load_w = 4600.0;
        b.circuits[0].protective_device_a = 16;
        let r = analyze(&b, &pack());
        assert!(
            r.findings
                .iter()
                .any(|f| f.code == "E-ELE-001" && f.element == "c_s")
        );
        // Deterministic.
        let again = analyze(&b, &pack());
        assert_eq!(format!("{r:?}"), format!("{again:?}"));
    }

    #[test]
    fn fire_checks_find_missing_detectors_gaps_call_points_and_sounders() {
        let mut b = Building::default();
        b.rooms = vec![
            room("hall", "g", RoomUse::Corridor, 20.0, 3.0),
            room("kit", "g", RoomUse::Kitchen, 4.0, 3.0),
            room("foyer", "g", RoomUse::Entrance, 3.0, 3.0),
        ];
        b.devices = vec![dev(
            "sd",
            "hall",
            DeviceKind::SmokeDetector,
            [2.0, 1.5],
            0.0,
        )];
        let f = crate::fire::report(&b, &pack()).findings;
        let has = |code: &str, el: &str| f.iter().any(|x| x.code == code && x.element == el);
        assert!(has("E-FIR-001", "kit"), "no heat detector: {f:?}");
        assert!(has("E-FIR-002", "hall"), "far end of a 20 m hall: {f:?}");
        assert!(has("E-FIR-003", "entrance"));
        assert!(has("E-FIR-003", "g"), "no sounder on the floor");
        b.devices.extend([
            dev("sd2", "hall", DeviceKind::SmokeDetector, [10.0, 1.5], 0.0),
            dev("sd3", "hall", DeviceKind::SmokeDetector, [18.0, 1.5], 0.0),
            dev("hd", "kit", DeviceKind::HeatDetector, [2.0, 1.5], 0.0),
            dev("mcp", "foyer", DeviceKind::ManualCallPoint, [1.0, 1.0], 0.0),
            dev("snd", "hall", DeviceKind::Sounder, [3.0, 1.5], 0.0),
        ]);
        let f = crate::fire::report(&b, &pack()).findings;
        assert!(f.is_empty(), "{f:?}");
    }

    #[test]
    fn the_fire_alarm_closes_into_a_loop_with_a_separate_return() {
        let mut b = house(ShaftPurpose::Electrical);
        b.equipment.push(Equipment {
            id: "panel".into(),
            level: "g".into(),
            room: Some("bath".into()),
            kind: EquipmentKind::FireAlarmPanel,
            position: [0.5, 0.5, 1.5],
            rotation_deg: 0.0,
            connections: vec![],
        });
        b.devices = vec![
            dev("sd_g", "bath", DeviceKind::SmokeDetector, [3.5, 2.5], 0.0),
            dev("sd_f", "bath_f", DeviceKind::SmokeDetector, [3.5, 0.5], 0.0),
        ];
        b.devices[0].height = 2.4;
        b.devices[1].height = 2.4;
        b.systems = vec![system(
            "fa",
            SystemKind::FireAlarm,
            "panel",
            [0.5, 0.5, 1.5],
        )];
        let out = design(&b, None, &pack());
        let fa = &out.systems[0];
        let ret = fa.segments.iter().find(|s| s.id == "loop_return");
        assert!(ret.is_some(), "{:?} {:?}", out.findings, fa.segments);
        let (outgoing, back, shared) = crate::fire::loop_lengths(fa);
        assert!(outgoing > 0.0 && back > 0.0);
        assert!(shared < 100.0, "{shared}");
        // Deterministic.
        assert_eq!(design(&b, None, &pack()).systems, out.systems);
    }
}
