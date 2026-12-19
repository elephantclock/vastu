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

/// Rebar sets of a host whose layer starts with `layer`.
fn sets<'a>(s: &'a Structure, host: &str, layer: &str) -> Vec<&'a RebarSet> {
    s.rebar
        .iter()
        .filter(|r| r.host == host && r.layer.starts_with(layer))
        .collect()
}

#[test]
fn hand_checked_roof_slab_steel() {
    // 5 x 4 m bay, 0.2 m inaccessible roof slab on perimeter beams (all edges
    // discontinuous). w = 1.2·(0.2·25 + 3.0) + 1.6·1.0 = 11.2 kN/m².
    let s = designed(&bay(5.0, 4.0));
    let panel = s.slabs.iter().find(|d| d.slab == "roof").unwrap();
    let id = panel.id.as_str();
    let w = 1.2 * (0.2 * 25.0 + 3.0) + 1.6 * 1.0;
    // Short span (4 m, along y) share and sagging moment wL²/8 (both y edges discontinuous).
    let alpha = 5f64.powi(4) / (4f64.powi(4) + 5f64.powi(4));
    let m = alpha * w * 16.0 / 8.0;
    let d = 0.2 - 0.025 - 0.006;
    let k = m / 1000.0 / (d * d * 35.0);
    let z = (d * (0.5 + (0.25 - k / 1.134).sqrt())).min(0.95 * d);
    let as_flex = m / 1000.0 / (0.87 * 460.0 * z) * 1e6;
    // Minimum steel governs: max(0.0014, 0.0018·420/460)·b·h = 328.7 mm²/m → T10 at
    // floor25(1000·78.54/328.7 = 238.9) = 225 mm.
    let as_min = 0.0018 * 420.0 / 460.0 * 0.2 * 1e6;
    assert!(as_flex < as_min && (as_min - 328.7).abs() < 0.1);
    let x = sets(&s, id, "bottom, spanning x");
    let y = sets(&s, id, "bottom, spanning y");
    assert_eq!((x.len(), y.len()), (1, 1));
    // Bay area 20 m² (beam centrelines): bars along x (5 m + 2·10d) in 20/4 m at 225 mm,
    // bars along y (4 m + 2·10d) in 20/5 m.
    assert_eq!(
        (
            x[0].diameter_mm,
            x[0].spacing_mm,
            x[0].count,
            x[0].cut_length_mm
        ),
        (10, Some(225), 23, 5200)
    );
    assert_eq!(
        (
            y[0].diameter_mm,
            y[0].spacing_mm,
            y[0].count,
            y[0].cut_length_mm
        ),
        (10, Some(225), 18, 4200)
    );
    // Roof: top mesh both ways (+50d lap allowance); the edge bars (25 % of the span steel)
    // and the corner bars (the span steel) are within the mesh, so none are added.
    let top: Vec<_> = sets(&s, id, "top mesh");
    assert_eq!(top.len(), 2);
    assert_eq!((top[0].count, top[0].cut_length_mm), (23, 5500));
    assert_eq!((top[1].count, top[1].cut_length_mm), (18, 4500));
    assert!(sets(&s, id, "top, ").is_empty());
    let kg: f64 = s
        .rebar
        .iter()
        .filter(|r| r.host == id)
        .map(|r| r.count as f64 * r.cut_length_mm as f64 / 1000.0 * 0.617)
        .sum();
    // (23·5.2 + 18·4.2 + 23·5.5 + 18·4.5)·0.617 kg/m (T10) ≈ 247 kg over 20 m².
    assert!((kg - 0.617 * (23.0 * 5.2 + 18.0 * 4.2 + 23.0 * 5.5 + 18.0 * 4.5)).abs() < 1e-6);
}

#[test]
fn hand_checked_slab_on_grade_mesh() {
    let mut b = bay(5.0, 4.0);
    b.slabs[0].on_grade = true;
    let s = designed(&b);
    let d = s.slabs.iter().find(|d| d.slab == "floor").unwrap();
    assert_eq!((d.id.as_str(), d.thickness), ("s_floor", 0.15));
    // As = 0.0018·420/460·150·1000 = 246.5 mm²/m → T10 at min(318, 200) = 200 mm.
    // Slab 5.5 x 4.5 = 24.75 m²: x bars (5.5 − 2·0.05 m) in 4.5 m, y bars in 5.5 m.
    let x = sets(&s, "s_floor", "mesh x");
    let y = sets(&s, "s_floor", "mesh y");
    assert_eq!(
        (
            x[0].diameter_mm,
            x[0].spacing_mm,
            x[0].count,
            x[0].cut_length_mm
        ),
        (10, Some(200), 23, 5400)
    );
    assert_eq!(
        (
            y[0].diameter_mm,
            y[0].spacing_mm,
            y[0].count,
            y[0].cut_length_mm
        ),
        (10, Some(200), 28, 4400)
    );
    let thick = s
        .checks
        .iter()
        .find(|c| c.element == "s_floor" && c.check == "thickness")
        .unwrap();
    assert!(thick.pass && thick.limit == SOG_MIN_THICKNESS);
    // The design report names the slab on grade; without the flag the same slab is noted
    // as a non-structural floor and gets no design.
    assert!(
        s.assumptions
            .iter()
            .any(|a| a.contains("Slabs on grade (marked on_grade): floor"))
    );
    let plain = designed(&bay(5.0, 4.0));
    assert!(plain.slabs.iter().all(|d| d.slab != "floor"));
    assert!(
        plain
            .assumptions
            .iter()
            .any(|a| a.contains("not marked on_grade: floor"))
    );
}

#[test]
fn laps_links_and_slender_columns() {
    // A 13 m run of T10: two 12 m stock pieces lapped 50d = 500 mm.
    assert_eq!(members::lapped(13_000.0, 10), (2, 6_750.0));
    assert_eq!(members::lapped(9_000.0, 16), (1, 9_000.0));
    // 3 m column, 1.2 m of end zones at 100 mm, 250 mm elsewhere.
    let z = members::links(3000.0, 1200.0, 100.0, 250.0);
    assert_eq!((z.n_end, z.n_mid), (12, 8));
    let z = members::links(3000.0, 0.0, 250.0, 250.0);
    assert_eq!((z.n_end, z.n_mid), (0, 13));
    // Moment magnifier by hand: 0.28 x 0.4 m, lu 4.19 m, Pu 300 kN, βdns 0.8, C35.
    let sl = members::slender(300.0, 0.28, 0.4, 4.19, 0.01, 0.8, 35.0, 460.0, 30.0);
    let ei = 0.4 * 4700.0 * 35f64.sqrt() * (0.4 * 0.28f64.powi(3) / 12.0) / 1.8;
    let pc = std::f64::consts::PI.powi(2) * ei / (0.85 * 4.19f64).powi(2) * 1000.0;
    assert!((sl.pc - pc).abs() < 1e-6);
    assert!((sl.delta - 1.0 / (1.0 - 300.0 / (0.75 * pc))).abs() < 1e-9);
    assert!((sl.mc - sl.delta * 300.0 * (0.015 + 0.03 * 0.28)).abs() < 1e-9);
    // Footing one-way shear: qu (a − d) / (0.75·0.17√f'c·d).
    let v = members::oneway_shear(200.0, 0.8, 0.3, 40.0);
    assert!((v - 200.0 * 0.5 / (0.75 * 0.17 * 40f64.sqrt() * 0.3 * 1000.0)).abs() < 1e-12);
}

#[test]
fn slab_bays_cover_the_slab_between_beam_centrelines_once() {
    // 13 x 4 m: intermediate columns on the long walls, no crossing beam: one 52 m² bay
    // (the 0.25 m strips beyond the beam centrelines lie over the beams and walls).
    for (w, d) in [(13.0, 4.0), (5.0, 4.0), (9.0, 7.0)] {
        let b = bay(w, d);
        let s = designed(&b);
        let storeys = frame::storeys(&b, s.loads.masonry_density.value);
        let si = b.slabs.iter().position(|x| x.id == "roof").unwrap();
        let below = storeys.iter().find(|x| x.ceiling == Some(si)).unwrap();
        let beams = loads::beams_under(&b, &s, si);
        let found = bays(&b, &storeys, &s.loads, si, below, &beams);
        let area: f64 = found.iter().map(|x| x.area).sum();
        assert!((area - w * d).abs() < 1e-9, "{w} x {d}: {area}");
    }
}
