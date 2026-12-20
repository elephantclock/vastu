use super::*;
use crate::tests::{house, pack, system};
use crate::{check, design};
use vastu_bim::{Device, Equipment, ShaftPurpose, Window, WindowOperation};

/// The test house with a bedroom on the ground floor (south window), a unit, an outdoor
/// unit on the roof, terminals and the three HVAC systems.
fn villa_like(indoor_kw: f64) -> Building {
    let mut b = house(ShaftPurpose::Mixed);
    b.rooms[0].room_use = RoomUse::Bedroom;
    b.windows.push(Window {
        id: "win".into(),
        wall: "bath_w0".into(),
        offset: 2.0,
        width: 1.2,
        height: 1.2,
        sill: 0.9,
        operation: WindowOperation::Fixed,
        panes: 1,
        frame_material: "alu".into(),
        glazing: "glass".into(),
    });
    for (id, level, kind, at) in [
        (
            "ac_in",
            "g",
            EquipmentKind::AcIndoor {
                cooling_kw: indoor_kw,
            },
            [2.0, 1.5, 2.7],
        ),
        (
            "ac_out",
            "r",
            EquipmentKind::AcOutdoor { cooling_kw: 10.0 },
            [1.0, 2.0, 0.3],
        ),
    ] {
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
    for (id, supply, at) in [("sd", true, [1.0, 1.0]), ("rg", false, [3.0, 2.0])] {
        b.devices.push(Device {
            id: id.into(),
            room: Some("bath".into()),
            level: None,
            kind: DeviceKind::Diffuser {
                supply,
                litres_per_s: 200.0,
            },
            position: at,
            height: 2.5,
            load_w: 0.0,
        });
    }
    b.fixtures.push(vastu_bim::Fixture {
        id: "fd".into(),
        room: "bath".into(),
        kind: FixtureKind::FloorDrain,
        position: [3.5, 0.5],
        rotation_deg: 0.0,
        connections: vec![],
    });
    b.systems = vec![
        system("sup", SystemKind::HvacSupply, "ac_in", [2.0, 1.5, 6.0]),
        system("ret", SystemKind::HvacReturn, "ac_in", [2.0, 1.5, 6.0]),
        system("ref", SystemKind::Refrigerant, "ac_out", [1.0, 2.0, 6.8]),
        system("con", SystemKind::Condensate, "fd", [3.5, 0.5, 0.5]),
    ];
    b
}

#[test]
fn room_load_has_glazing_walls_and_roof_only_where_exposed() {
    let b = villa_like(8.0);
    let l = room_loads(&b, &pack());
    let g = &l[0];
    assert!(g.conditioned && g.glazing_w > 0.0 && g.walls_w > 0.0);
    // Another level covers the ground-floor room: no roof gain.
    assert_eq!(g.roof_w, 0.0);
    assert_eq!(g.unit.as_deref(), Some("ac_in"));
    let mut top = b.clone();
    top.rooms[1].room_use = RoomUse::Bedroom;
    let l = room_loads(&top, &pack());
    assert!(l[1].roof_w > 0.0);
    // The estimate is deterministic.
    assert_eq!(room_loads(&b, &pack()), room_loads(&b, &pack()));
}

#[test]
fn undersized_unit_and_missing_pieces_are_reported() {
    let codes = |b: &Building| {
        let mut c: Vec<_> = check(b, &pack()).iter().map(|f| f.code).collect();
        c.sort_unstable();
        c.dedup();
        c
    };
    let small = villa_like(0.3);
    assert!(codes(&villa_like(8.0)).contains(&"E-HVC-006"));
    assert!(codes(&small).contains(&"E-HVC-001"), "{:?}", codes(&small));
    let ok = villa_like(8.0);
    let c = codes(&ok);
    assert!(
        !c.contains(&"E-HVC-001") && !c.contains(&"E-HVC-002"),
        "{c:?}"
    );
    assert!(!c.contains(&"E-HVC-003"), "{c:?}");
    // No fan in the first-floor bathroom, no terminals once they are removed.
    let mut b = ok.clone();
    assert!(
        codes(&b).contains(&"E-HVC-006"),
        "bath_f is a bathroom without a fan"
    );
    b.devices.clear();
    assert!(codes(&b).contains(&"E-HVC-005"));
    // An outdoor unit too near the plot boundary and one smaller than its indoor unit.
    let mut b = ok.clone();
    let out = b.equipment.iter_mut().find(|e| e.id == "ac_out").unwrap();
    out.position = [8.6, 2.0, 0.3];
    out.kind = EquipmentKind::AcOutdoor { cooling_kw: 2.0 };
    let c = codes(&b);
    assert!(
        c.contains(&"E-HVC-002") && c.contains(&"E-HVC-003"),
        "{c:?}"
    );
}

#[test]
fn ducts_and_refrigerant_are_routed_per_unit_and_sized() {
    let b = villa_like(8.0);
    let out = design(&b, None, &pack());
    let sup = out.systems.iter().find(|s| s.id == "sup").unwrap();
    let sd = sup
        .nodes
        .iter()
        .find(|n| n.id == "sd")
        .expect("diffuser is a terminal");
    assert!(matches!(sd.kind, NodeKind::Terminal { .. }));
    assert!(!sup.segments.is_empty());
    for g in &sup.segments {
        let Some(SegmentSize::Duct {
            width_mm,
            height_mm,
        }) = &g.size
        else {
            panic!("segment {} has no duct size", g.id);
        };
        // 200 L/s at 4 m/s needs 0.05 m2.
        assert!(
            width_mm * height_mm >= 0.05e6 * 0.99,
            "{width_mm}x{height_mm}"
        );
    }
    let refr = out.systems.iter().find(|s| s.id == "ref").unwrap();
    assert!(
        refr.segments
            .iter()
            .all(|g| g.size == Some(SegmentSize::Pipe { nominal_mm: 15.88 }))
    );
    assert!(refr.nodes.iter().any(|n| n.id == "ac_in"));
    // Deterministic, and the routed building has no HVAC errors.
    assert_eq!(design(&b, None, &pack()).systems, out.systems);
    let mut routed = b.clone();
    routed.systems = out.systems;
    // The only error left is the first-floor bathroom, which has no fan in this test house.
    let hv: Vec<_> = check(&routed, &pack())
        .into_iter()
        .filter(|f| f.code.starts_with("E-HVC") && f.code != "E-HVC-006")
        .collect();
    assert!(hv.is_empty(), "{hv:?}");
    // A duct deeper than the void is reported, and a room without a unit on its level.
    let sup = routed.systems.iter_mut().find(|s| s.id == "sup").unwrap();
    sup.segments[0].size = Some(SegmentSize::Duct {
        width_mm: 2000.0,
        height_mm: 900.0,
    });
    routed.rooms[1].room_use = RoomUse::Bedroom;
    let codes: Vec<_> = check(&routed, &pack()).iter().map(|f| f.code).collect();
    assert!(codes.contains(&"E-HVC-004"), "{codes:?}");
    assert!(codes.contains(&"W-HVC-010"), "{codes:?}");
}

#[test]
fn duct_size_follows_velocity_and_void_depth() {
    // 300 L/s at 4 m/s is 0.075 m2: 250 x 300 in a deep void.
    assert_eq!(duct_size(300.0, 4.0, 450.0, 8.0), (250.0, 300.0, true));
    // A 150 mm void gives a flat duct.
    assert_eq!(duct_size(300.0, 4.0, 150.0, 8.0), (500.0, 150.0, true));
    // A 60 mm void cannot take it.
    assert!(!duct_size(300.0, 4.0, 60.0, 8.0).2);
}

#[test]
fn pipe_pairs_grow_with_capacity() {
    let mut last = 0.0;
    for kw in [2.0, 4.4, 7.0, 12.0, 18.0, 25.0] {
        let (suction, liquid) = pipe_pair(kw);
        assert!(suction >= last && liquid < suction);
        last = suction;
    }
}
