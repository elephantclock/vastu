//! Tests of plumbing sizing and the drainage checks (w22) on small explicit networks.

use crate::{drainage, plumbing};
use vastu_bim::*;

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

fn pack() -> RulePack {
    vastu_rules_pack()
}

fn vastu_rules_pack() -> RulePack {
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

fn node(id: &str, at: P3, kind: NodeKind) -> Node {
    Node {
        id: id.into(),
        position: at,
        kind,
    }
}

fn source(id: &str, at: P3) -> Node {
    node(id, at, NodeKind::Source { element: id.into() })
}

fn term(id: &str, at: P3) -> Node {
    node(id, at, NodeKind::Terminal { element: id.into() })
}

fn seg(id: &str, from: &str, to: &str, route: Vec<P3>) -> Segment {
    Segment {
        id: id.into(),
        from: from.into(),
        to: to.into(),
        route,
        size: None,
        material: "x".into(),
    }
}

fn system(id: &str, kind: SystemKind, nodes: Vec<Node>, segments: Vec<Segment>) -> System {
    System {
        id: id.into(),
        kind,
        name: id.into(),
        nodes,
        segments,
        auto: false,
        terminals: vec![],
    }
}

fn base() -> Building {
    let level = |id: &str, elevation, height| Level {
        id: id.into(),
        name: id.into(),
        elevation,
        height,
    };
    let mut b = Building {
        levels: vec![
            level("site", 0.0, 2.0),
            level("g", 0.5, 3.0),
            level("f", 3.5, 3.0),
            level("r", 6.5, 1.0),
        ],
        ..Default::default()
    };
    for (l, name) in [("g", "bath"), ("f", "bath_f")] {
        b.rooms.push(Room {
            id: name.into(),
            level: l.into(),
            name: name.into(),
            room_use: RoomUse::Bathroom,
            boundary: rect(0.0, 0.0, 4.0, 3.0),
            ceiling_height: Some(2.5),
            floor_finish: None,
        });
    }
    for (id, room, kind) in [
        ("wc_g", "bath", FixtureKind::Wc),
        ("basin_g", "bath", FixtureKind::Basin),
        ("sh_g", "bath", FixtureKind::Shower),
        ("wc_f", "bath_f", FixtureKind::Wc),
    ] {
        b.fixtures.push(Fixture {
            id: id.into(),
            room: room.into(),
            kind,
            position: [1.0, 1.0],
            rotation_deg: 0.0,
            connections: vec![],
        });
    }
    b
}

fn equipment(b: &mut Building, id: &str, level: &str, kind: EquipmentKind, at: P3) {
    b.equipment.push(Equipment {
        id: id.into(),
        level: level.into(),
        room: None,
        kind,
        position: at,
        rotation_deg: 0.0,
        connections: vec![],
    });
}

fn codes(f: &[crate::Finding]) -> Vec<&'static str> {
    f.iter().map(|f| f.code).collect()
}

#[test]
fn cold_water_sizes_follow_flow_and_never_shrink_towards_the_source() {
    let mut b = base();
    equipment(
        &mut b,
        "tank",
        "r",
        EquipmentKind::WaterTank { litres: 500.0 },
        [1.0, 1.0, 0.3],
    );
    b.systems = vec![system(
        "cw",
        SystemKind::ColdWater,
        vec![
            source("tank", [1.0, 1.0, 9.0]),
            node("j", [1.0, 1.0, 8.0], NodeKind::Junction),
            term("wc_g", [1.0, 1.0, 0.7]),
            term("basin_g", [1.0, 1.0, 1.05]),
            term("sh_g", [1.0, 1.0, 1.5]),
        ],
        vec![
            seg("s1", "tank", "j", vec![]),
            seg("s2", "j", "wc_g", vec![]),
            seg("s3", "j", "basin_g", vec![]),
            seg("s4", "j", "sh_g", vec![]),
        ],
    )];
    let a = plumbing::analyse(&b, &b.systems, &pack());
    let size = |s: &str| a.sizes[&("cw".to_string(), s.to_string())];
    assert!(size("s1") >= size("s2"));
    assert!(PPR.contains(&size("s2")));
    for n in a.sizes.values() {
        assert!(PPR.contains(n));
    }
    // Velocity of the root pipe stays within the branch limit at its design flow.
    let q = a.report[0]["design_flow_lps"].as_f64().unwrap();
    let d = plumbing::ppr_bore_m(size("s1"));
    let v = q / 1000.0 / (std::f64::consts::PI / 4.0 * d * d);
    assert!(v <= 1.5 + 1e-9, "{v}");
}

const PPR: [f64; 6] = plumbing::PPR_SIZES;

#[test]
fn low_head_dead_leg_and_pump_findings() {
    let mut b = base();
    equipment(
        &mut b,
        "tank",
        "r",
        EquipmentKind::WaterTank { litres: 500.0 },
        [1.0, 1.0, 0.3],
    );
    equipment(
        &mut b,
        "ug",
        "site",
        EquipmentKind::WaterTank { litres: 3000.0 },
        [5.0, 5.0, -1.5],
    );
    equipment(
        &mut b,
        "pump_transfer",
        "site",
        EquipmentKind::Pump { kw: 0.01 },
        [5.0, 6.0, 0.0],
    );
    equipment(
        &mut b,
        "wh",
        "g",
        EquipmentKind::WaterHeater {
            litres: 80.0,
            kw: 1.5,
        },
        [1.0, 1.0, 2.0],
    );
    b.systems = vec![
        // Tank outlet only 1 m above the basin: low head and no booster.
        system(
            "cw",
            SystemKind::ColdWater,
            vec![
                source("tank", [1.0, 1.0, 1.6]),
                term("basin_g", [1.0, 1.0, 1.05]),
            ],
            vec![seg("s1", "tank", "basin_g", vec![])],
        ),
        system(
            "tr",
            SystemKind::ColdWater,
            vec![
                source("ug", [5.0, 5.0, -1.5]),
                term("tank", [1.0, 1.0, 6.8]),
            ],
            vec![seg("s1", "ug", "tank", vec![])],
        ),
        // 12 m of hot pipe from the heater.
        system(
            "hw",
            SystemKind::HotWater,
            vec![
                source("wh", [1.0, 1.0, 2.0]),
                term("basin_g", [13.0, 1.0, 1.05]),
            ],
            vec![seg("s1", "wh", "basin_g", vec![])],
        ),
    ];
    let f = plumbing::analyse(&b, &b.systems, &pack()).findings;
    let c = codes(&f);
    for code in ["W-PLB-002", "W-PLB-003", "E-PLB-004"] {
        assert!(c.contains(&code), "{code} missing from {c:?}");
    }
}

fn drain_building() -> Building {
    let mut b = base();
    equipment(
        &mut b,
        "ic",
        "site",
        EquipmentKind::InspectionChamber { depth_m: 1.5 },
        [10.0, 1.0, -0.3],
    );
    b
}

#[test]
fn drainage_sizes_stack_tie_chambers_and_soil_fall() {
    let mut b = drain_building();
    // Ground WC hangs below the foot of the stack that serves the upper WC (RAK-193).
    // The outlet run turns at (10, 6) and runs 30 m without a chamber (RAK-194).
    b.systems = vec![system(
        "dr",
        SystemKind::Drainage,
        vec![
            source("ic", [10.0, 1.0, -1.5]),
            node("r1", [3.0, 1.0, -1.2], NodeKind::Riser { shaft: None }),
            node("r2", [3.0, 1.0, 3.0], NodeKind::Riser { shaft: None }),
            term("wc_g", [1.0, 1.0, 0.5]),
            term("wc_f", [1.0, 1.0, 3.5]),
        ],
        vec![
            seg(
                "s1",
                "ic",
                "r1",
                vec![[10.0, 6.0, -1.4], [-20.0, 6.0, -1.2]],
            ),
            seg("s2", "r1", "r2", vec![]),
            seg("s3", "r1", "wc_g", vec![]),
            seg("s4", "r2", "wc_f", vec![]),
        ],
    )];
    let a = drainage::analyse(&b, &b.systems, &pack());
    let c = codes(&a.findings);
    assert!(c.contains(&"E-DRN-001"), "{c:?}");
    assert!(c.contains(&"W-DRN-002"), "{c:?}");
    // The foot of the stack takes the WC loading: at least 100 mm everywhere.
    for n in a.sizes.values() {
        assert!(*n >= 100.0, "{n}");
    }
    let report = &a.report[0];
    assert!(!report["missing_chambers"].as_array().unwrap().is_empty());
    assert_eq!(report["chambers"][0]["invert_level_m"], -1.5);
    // A shallow, flat soil run and an undersized explicit pipe.
    let mut b = drain_building();
    let mut s = system(
        "dr",
        SystemKind::Drainage,
        vec![
            source("ic", [10.0, 1.0, -0.2]),
            term("wc_g", [1.0, 1.0, 0.5]),
        ],
        vec![seg("s1", "ic", "wc_g", vec![[1.0, 1.0, -0.18]])],
    );
    s.segments[0].size = Some(SegmentSize::Pipe { nominal_mm: 50.0 });
    b.systems = vec![s];
    let c = codes(&drainage::analyse(&b, &b.systems, &pack()).findings);
    for code in ["W-DRN-003", "E-DRN-004", "W-DRN-008"] {
        assert!(c.contains(&code), "{code} missing from {c:?}");
    }
}

#[test]
fn vent_rainwater_and_condensate_rules() {
    let mut b = drain_building();
    b.walls.push(Wall {
        id: "w".into(),
        level: "f".into(),
        wall_type: "ext".into(),
        start: [0.0, 0.0],
        end: [4.0, 0.0],
        height: None,
        base_offset: 0.0,
    });
    b.windows.push(Window {
        id: "win".into(),
        wall: "w".into(),
        offset: 1.0,
        width: 1.0,
        height: 1.2,
        sill: 0.9,
        operation: WindowOperation::Fixed,
        panes: 1,
        frame_material: "al".into(),
        glazing: "g".into(),
    });
    // Window head at 3.5 + 2.1 = 5.6 m; the cowl at 6.5 + 0.0 is under 1 m above it.
    equipment(
        &mut b,
        "cowl",
        "r",
        EquipmentKind::Other {
            name: "vent_cowl".into(),
        },
        [1.5, 0.5, 0.0],
    );
    equipment(
        &mut b,
        "fd",
        "g",
        EquipmentKind::AcIndoor { cooling_kw: 3.0 },
        [1.0, 1.0, 2.0],
    );
    b.systems = vec![
        system(
            "vent",
            SystemKind::Vent,
            vec![
                source("cowl", [1.5, 0.5, 6.5]),
                term("wc_g", [1.0, 1.0, 0.7]),
            ],
            vec![seg("s1", "cowl", "wc_g", vec![])],
        ),
        // Rainwater into the foul chamber (RAK-188).
        system(
            "rw",
            SystemKind::Rainwater,
            vec![source("ic", [10.0, 1.0, -1.5]), term("ro", [1.0, 1.0, 6.5])],
            vec![seg("s1", "ic", "ro", vec![])],
        ),
        system(
            "dr",
            SystemKind::Drainage,
            vec![
                source("ic", [10.0, 1.0, -1.5]),
                term("basin_g", [1.0, 1.0, 0.6]),
            ],
            vec![seg("s1", "ic", "basin_g", vec![])],
        ),
        // Condensate straight into a chamber: no trap.
        system(
            "cd",
            SystemKind::Condensate,
            vec![source("ic", [10.0, 1.0, -1.5]), term("fd", [1.0, 1.0, 2.5])],
            vec![seg("s1", "ic", "fd", vec![])],
        ),
    ];
    let c = codes(&drainage::analyse(&b, &b.systems, &pack()).findings);
    for code in ["E-DRN-005", "E-DRN-006", "E-DRN-007"] {
        assert!(c.contains(&code), "{code} missing from {c:?}");
    }
}

#[test]
fn drainage_sizes_by_content() {
    let mut b = base();
    b.systems = vec![system(
        "dr",
        SystemKind::Drainage,
        vec![
            source("ic", [10.0, 1.0, -1.5]),
            node("j", [2.0, 1.0, -1.0], NodeKind::Junction),
            term("wc_g", [1.0, 1.0, 0.5]),
            term("basin_g", [1.0, 2.0, 0.5]),
        ],
        vec![
            seg("s1", "ic", "j", vec![]),
            seg("s2", "j", "wc_g", vec![]),
            seg("s3", "j", "basin_g", vec![]),
        ],
    )];
    let a = drainage::analyse(&b, &b.systems, &pack());
    let size = |s: &str| a.sizes[&("dr".to_string(), s.to_string())];
    assert_eq!(size("s2"), 100.0, "WC branch");
    assert!(size("s3") <= 50.0, "waste branch");
    assert!(size("s1") >= size("s2"));
}
