use super::*;
use vastu_bim::*;

/// One storey, one bay: a 5 x 4 m room inside 300 mm walls, slab on grade and a roof slab.
fn bay(width: f64, depth: f64) -> Building {
    let wall = |id: &str, a: P2, b: P2| Wall {
        id: id.into(),
        level: "g".into(),
        wall_type: "ext".into(),
        start: a,
        end: b,
        height: None,
        base_offset: 0.0,
    };
    let corners = [[0.0, 0.0], [width, 0.0], [width, depth], [0.0, depth]];
    let outline = vec![
        [-0.25, -0.25],
        [width + 0.25, -0.25],
        [width + 0.25, depth + 0.25],
        [-0.25, depth + 0.25],
    ];
    let slab = |id: &str, top: f64, thickness: f64| Slab {
        id: id.into(),
        level: "g".into(),
        outline: outline.clone(),
        holes: vec![],
        thickness,
        top,
        material: "concrete".into(),
        on_grade: false,
    };
    Building {
        id: "bay".into(),
        name: "Bay".into(),
        levels: vec![Level {
            id: "g".into(),
            name: "Ground".into(),
            elevation: 0.0,
            height: 3.0,
        }],
        wall_types: vec![WallType {
            id: "ext".into(),
            name: "External".into(),
            external: true,
            layers: vec![Layer {
                material: "block".into(),
                thickness: 0.3,
                function: LayerFunction::Structure,
            }],
        }],
        walls: (0..4)
            .map(|i| wall(&format!("w{i}"), corners[i], corners[(i + 1) % 4]))
            .collect(),
        rooms: vec![Room {
            id: "store".into(),
            level: "g".into(),
            name: "Store".into(),
            room_use: RoomUse::Store,
            boundary: corners.to_vec(),
            ceiling_height: None,
            floor_finish: None,
        }],
        slabs: vec![slab("floor", 0.0, 0.15), slab("roof", 3.0, 0.2)],
        site: Some(Site {
            soil: Soil {
                allowable_bearing_kpa: 150.0,
                groundwater_depth: 3.0,
                unit_weight_kn_m3: 18.0,
                founding_depth: 1.5,
                source: "practice".into(),
                status: ValueStatus::Practice,
            },
            ..Default::default()
        }),
        structure: Some(Structure {
            auto: true,
            span_limit: 6.0,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn designed(b: &Building) -> Structure {
    design(b, b.structure.as_ref().unwrap()).unwrap().0
}

#[test]
fn one_bay_frame_layout_and_statuses() {
    let s = designed(&bay(5.0, 4.0));
    assert_eq!(s.status, PRELIMINARY);
    assert_eq!(s.note, NOT_FOR_CONSTRUCTION);
    assert!(s.assumptions[0].contains("Not for construction"));
    assert_eq!(s.columns.len(), 4);
    assert_eq!(s.footings.len(), 4);
    let roof: Vec<_> = s
        .beams
        .iter()
        .filter(|b| b.kind == BeamKind::Roof)
        .collect();
    let ground: Vec<_> = s
        .beams
        .iter()
        .filter(|b| b.kind == BeamKind::Ground)
        .collect();
    assert_eq!((roof.len(), ground.len()), (4, 4));
    // Members stop 10 mm under the roof slab top; ground beams sit below grade.
    assert!(s.columns.iter().all(|c| (c.top - 2.99).abs() < 1e-9));
    assert!(roof.iter().all(|b| (b.top - 2.99).abs() < 1e-9));
    assert!(
        ground
            .iter()
            .all(|b| b.top < 0.0 && b.b == GROUND_BEAM_WIDTH)
    );
    // Columns sit on the footing tops, footings at the founding depth.
    for f in &s.footings {
        assert!((f.bottom + 1.5).abs() < 1e-9);
        let c = s
            .columns
            .iter()
            .find(|c| f.supports.contains(&c.id))
            .unwrap();
        assert!((c.base - (f.bottom + f.thickness)).abs() < 1e-9);
    }
    // Grid: lettered x axes, numbered y axes; corner column at A/1.
    assert_eq!(s.grid.len(), 4);
    assert_eq!(s.columns[0].grid.as_deref(), Some("A/1"));
    // Every value used carries its provenance.
    assert!(s.materials.concrete.iter().all(|c| !c.source.is_empty()));
    assert_eq!(s.materials.steel_main_fy_mpa.value, 460.0);
    assert_eq!(
        s.loads.inaccessible_roof_live.status,
        ValueStatus::Unverified
    );
    assert!(s.checks.iter().all(|c| c.utilisation.is_finite()));
    assert!(!s.rebar.is_empty() && s.rebar.iter().all(|r| r.cut_length_mm % 25 == 0));
}

#[test]
fn footing_area_is_load_over_net_bearing() {
    let b = bay(5.0, 4.0);
    let s = designed(&b);
    let storeys = frame::storeys(&b, s.loads.masonry_density.value);
    let dem = loads::take_down(&b, &storeys, &s.loads, &s);
    // Hand total: roof slab 5.5 x 4.5 m at 0.2·25 + 3.0 SDL + 1.0 inaccessible roof live,
    // 18 m of 0.3 m block walls 3 m high at 20 kN/m3, column and ground beam self weight.
    let slab = 5.5 * 4.5 * (0.2 * 25.0 + 3.0 + 1.0);
    let walls = 18.0 * 0.3 * 3.0 * 20.0;
    let columns: f64 = s
        .columns
        .iter()
        .map(|c| match c.section {
            Section::Rect { b, h } => b * h * (c.top - c.base) * 25.0,
            Section::Circle { .. } => unreachable!(),
        })
        .sum();
    let ground: f64 = s
        .beams
        .iter()
        .filter(|m| m.kind == BeamKind::Ground)
        .map(|m| m.b * m.h * m.span() * 25.0)
        .sum();
    let mut total = 0.0;
    for f in &s.footings {
        let id = &f.supports[0];
        let mut n = dem.axial[id];
        n.add(dem.base[id]);
        total += n.service();
        // Area = N / (q − γc·t − γs·(Df − t)), side rounded up to 50 mm, at least 1 m.
        let qnet = 150.0 - 25.0 * f.thickness - 18.0 * (1.5 - f.thickness);
        let side = geom::ceil_to((n.service() / qnet).sqrt(), 0.05).max(1.0);
        assert_eq!(
            f.shape,
            FootingShape::Isolated {
                l: mm(side),
                w: mm(side)
            }
        );
        let bearing = s
            .checks
            .iter()
            .find(|c| c.element == f.id && c.check == "bearing_pressure")
            .unwrap();
        let p = n.service() / (side * side) + 25.0 * f.thickness + 18.0 * (1.5 - f.thickness);
        assert!((bearing.value - mm(p)).abs() < 1e-9 && bearing.pass);
    }
    assert!(
        (total - (slab + walls + columns + ground)).abs() < 1e-6,
        "{total}"
    );
}

#[test]
fn slab_thickness_rule() {
    // Two-way on beams: ln_long·(0.8 + fy/1400)/(36 + 9β), clear spans = centreline − 0.25 m.
    let (dir, h) = members::slab_thickness(6.0, 7.5, 0.25, 460.0);
    let expected = 7.25 * (0.8 + 460.0 / 1400.0) / (36.0 + 9.0 * (7.25 / 5.75));
    assert_eq!(dir, SpanDirection::TwoWay);
    assert!((h - expected).abs() < 1e-12 && (h - 0.1728).abs() < 1e-4);
    // One-way when the long clear span is more than twice the short one: ln/24, ≥ 125 mm.
    let (dir, h) = members::slab_thickness(4.0, 9.0, 0.25, 460.0);
    assert_eq!(dir, SpanDirection::OneWayX);
    assert!((h - 3.75 / 24.0).abs() < 1e-12);
    assert_eq!(members::slab_thickness(2.0, 5.0, 0.25, 460.0).1, 0.125);
    // The designed bay records the rule result against the architectural slab.
    let s = designed(&bay(5.0, 4.0));
    let panel = &s.slabs[0];
    assert_eq!((panel.short_span, panel.long_span), (4.0, 5.0));
    assert_eq!(panel.span_direction, SpanDirection::TwoWay);
    assert_eq!(panel.required_thickness, 0.125);
    assert_eq!(panel.thickness, 0.2);
    // Rankine–Grashof: a square panel shares the load equally.
    assert!((members::short_share(4.0, 4.0) - 0.5).abs() < 1e-12);
}

#[test]
fn long_bays_get_intermediate_columns_within_the_span_limit() {
    let s = designed(&bay(13.0, 4.0));
    assert_eq!(s.columns.len(), 8);
    assert!(s.beams.iter().all(|b| b.span() <= s.span_limit + 1e-9));
    assert!(
        s.checks
            .iter()
            .filter(|c| c.check == "span")
            .all(|c| c.pass)
    );
}

#[test]
fn design_is_deterministic() {
    let b = bay(9.0, 7.0);
    let (a, fa) = design(&b, b.structure.as_ref().unwrap()).unwrap();
    let (c, fc) = design(&b, b.structure.as_ref().unwrap()).unwrap();
    assert_eq!(a, c);
    assert_eq!(fa.len(), fc.len());
    assert_eq!(
        serde_json::to_string(&report(&a)).unwrap(),
        serde_json::to_string(&report(&c)).unwrap()
    );
}

#[test]
fn missing_inputs_are_design_errors() {
    let mut b = bay(5.0, 4.0);
    b.site = None;
    assert!(apply(&mut b).unwrap_err().message.contains("[site]"));
    let mut b = bay(5.0, 4.0);
    b.slabs.retain(|s| s.id == "floor");
    assert!(apply(&mut b).unwrap_err().message.contains("no storey"));
    let mut plain = Building::default();
    assert!(apply(&mut plain).unwrap().is_empty());
}

#[test]
fn explicit_members_are_checked_not_resized() {
    let mut b = bay(5.0, 4.0);
    let column = |id: &str, at: P2| Column {
        id: id.into(),
        line: id.into(),
        level: "g".into(),
        at,
        grid: None,
        base: 0.0,
        top: 2.99,
        section: Section::Rect { b: 0.3, h: 0.3 },
        rotation_deg: 0.0,
    };
    b.structure = Some(Structure {
        auto: false,
        columns: vec![column("c1", [0.0, 0.0]), column("c2", [5.0, 0.0])],
        beams: vec![
            Beam {
                id: "b1".into(),
                kind: BeamKind::Roof,
                level: "g".into(),
                start: [0.0, 0.0],
                end: [5.0, 0.0],
                top: 2.99,
                b: 0.25,
                h: 0.5,
                supports: vec![],
            },
            // Its far end sits on nothing.
            Beam {
                id: "b2".into(),
                kind: BeamKind::Roof,
                level: "g".into(),
                start: [5.0, 0.0],
                end: [5.0, 4.0],
                top: 2.99,
                b: 0.25,
                h: 0.5,
                supports: vec![],
            },
        ],
        footings: vec![Footing {
            id: "f1".into(),
            shape: FootingShape::Isolated { l: 0.6, w: 0.6 },
            at: [0.0, 0.0],
            thickness: 0.4,
            bottom: -1.5,
            supports: vec!["c1".into()],
        }],
        ..Default::default()
    });
    let findings = apply(&mut b).unwrap();
    let s = b.structure.as_ref().unwrap();
    assert_eq!(s.columns[0].section, Section::Rect { b: 0.3, h: 0.3 });
    assert_eq!(s.columns[0].base, -1.1);
    assert_eq!(s.beams[0].supports, ["c1", "c2"]);
    assert_eq!(s.beams[1].supports, ["c2"]);
    let failed = |element: &str, check: &str| {
        s.checks
            .iter()
            .any(|c| c.element == element && c.check == check && !c.pass)
    };
    assert!(failed("b2", "support"));
    assert!(failed("c2", "support")); // no footing under c2
    assert!(failed("f1", "bearing_pressure")); // 0.6 m pad is far too small
    assert!(
        findings
            .iter()
            .any(|f| f.node == "beam/b2" && f.code.code == "W-STRUCT-001")
    );
    assert!(findings.iter().any(|f| f.node == "footing/f1"));
}
