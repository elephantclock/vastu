use vastu_bim::*;
use vastu_rules::*;

fn level(id: &str, elevation: f64) -> Level {
    Level {
        id: id.into(),
        name: id.into(),
        elevation,
        height: 3.0,
    }
}

fn wall(id: &str, ty: &str, a: P2, b: P2) -> Wall {
    Wall {
        id: id.into(),
        level: "ground".into(),
        wall_type: ty.into(),
        start: a,
        end: b,
        height: None,
        base_offset: 0.0,
    }
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

fn room(id: &str, level: &str, u: RoomUse, boundary: Vec<P2>) -> Room {
    Room {
        id: id.into(),
        level: level.into(),
        name: id.into(),
        room_use: u,
        boundary,
        ceiling_height: Some(2.8),
        floor_finish: None,
    }
}

fn door(id: &str, wall: &str, offset: f64, width: f64, into: &str) -> Door {
    Door {
        id: id.into(),
        wall: wall.into(),
        offset,
        width,
        height: 2.1,
        operation: DoorOperation::SingleLeft,
        opens_into: Some(into.into()),
        frame_material: "wood".into(),
        leaf_material: "wood".into(),
        fire_rating_min: None,
    }
}

fn fixture(id: &str, room: &str, kind: FixtureKind) -> Fixture {
    Fixture {
        id: id.into(),
        room: room.into(),
        kind,
        position: [0.5, 0.5],
        rotation_deg: 0.0,
        connections: vec![],
    }
}

fn stair(id: &str, kind: StairKind, origin: P2, dir: f64) -> Stair {
    Stair {
        id: id.into(),
        from_level: "ground".into(),
        to_level: "first".into(),
        kind,
        origin,
        direction_deg: dir,
        width: 1.0,
        risers: 18,
        going: 0.28,
        landing_depth: 1.2,
        material: "marble".into(),
    }
}

/// A small G+1 house that satisfies every generic check.
fn house() -> Building {
    let layer = |t| Layer {
        material: "block".into(),
        thickness: t,
        function: LayerFunction::Structure,
    };
    Building {
        id: "house".into(),
        name: "House".into(),
        levels: vec![level("ground", 0.0), level("first", 3.0)],
        wall_types: vec![
            WallType {
                id: "ext".into(),
                name: "ext".into(),
                layers: vec![layer(0.3)],
                external: true,
            },
            WallType {
                id: "part".into(),
                name: "part".into(),
                layers: vec![layer(0.1)],
                external: false,
            },
        ],
        walls: vec![
            wall("ext_s", "ext", [0.0, 0.0], [10.0, 0.0]),
            wall("ext_e", "ext", [10.0, 0.0], [10.0, 8.0]),
            wall("ext_n", "ext", [10.0, 8.0], [0.0, 8.0]),
            wall("ext_w", "ext", [0.0, 8.0], [0.0, 0.0]),
            wall("mid", "part", [5.0, 0.0], [5.0, 8.0]),
        ],
        rooms: vec![
            room("bed", "ground", RoomUse::Bedroom, rect(0.0, 0.0, 5.0, 4.0)),
            room(
                "kitchen",
                "ground",
                RoomUse::Kitchen,
                rect(0.0, 4.0, 5.0, 8.0),
            ),
            room(
                "entrance",
                "ground",
                RoomUse::Entrance,
                rect(5.0, 0.0, 10.0, 3.0),
            ),
            room(
                "majlis",
                "ground",
                RoomUse::Majlis,
                rect(5.0, 3.0, 10.0, 8.0),
            ),
            room("bath", "first", RoomUse::Bathroom, rect(0.0, 0.0, 3.0, 3.0)),
            room(
                "passage",
                "first",
                RoomUse::Corridor,
                rect(3.0, 0.0, 10.0, 1.5),
            ),
        ],
        slabs: vec![Slab {
            id: "slab_first".into(),
            level: "first".into(),
            outline: rect(0.0, 0.0, 10.0, 8.0),
            holes: vec![rect(1.5, 4.4, 7.0, 5.6), rect(6.4, 3.4, 8.6, 7.3)],
            thickness: 0.2,
            top: 0.0,
            material: "concrete".into(),
            on_grade: false,
        }],
        roofs: vec![Roof {
            id: "roof".into(),
            level: "first".into(),
            outline: rect(0.0, 0.0, 10.0, 8.0),
            thickness: 0.2,
            kind: RoofKind::Flat {
                fall: 0.02,
                parapet_height: 1.1,
            },
            material: "concrete".into(),
        }],
        stairs: vec![
            stair("s1", StairKind::Straight, [0.5, 5.0], 0.0),
            stair("s2", StairKind::DogLeg, [8.0, 3.5], 90.0),
        ],
        doors: vec![
            door("main", "ext_s", 7.5, 1.0, "entrance"),
            door("d_bed", "mid", 2.0, 0.9, "bed"),
        ],
        windows: vec![
            Window {
                id: "w_bed".into(),
                wall: "ext_w".into(),
                offset: 6.0,
                width: 2.0,
                height: 1.2,
                sill: 0.9,
                operation: WindowOperation::Casement,
                panes: 1,
                frame_material: "aluminium".into(),
                glazing: "glass".into(),
            },
            Window {
                id: "w_majlis".into(),
                wall: "ext_e".into(),
                offset: 5.5,
                width: 3.0,
                height: 1.2,
                sill: 0.9,
                operation: WindowOperation::Sliding,
                panes: 2,
                frame_material: "aluminium".into(),
                glazing: "glass".into(),
            },
        ],
        fixtures: vec![
            fixture("wc1", "bath", FixtureKind::Wc),
            fixture("basin1", "bath", FixtureKind::Basin),
            fixture("sink1", "kitchen", FixtureKind::KitchenSink),
        ],
        rule_packs: vec!["generic".into()],
        ..Default::default()
    }
}

fn run(b: &Building) -> Vec<RuleResult> {
    check_building(b, &[generic_pack()]).expect("generic pack valid")
}

fn statuses(results: &[RuleResult], rule: &str) -> Vec<Outcome> {
    results
        .iter()
        .filter(|r| r.rule == rule)
        .map(|r| r.status)
        .collect()
}

/// The mutated house must fail exactly this rule on `element`, and the good house must
/// pass it (or, for rules not evaluable on every element, at least not fail it).
fn pass_and_fail(rule: &str, element: &str, mutate: impl FnOnce(&mut Building)) {
    let good = run(&house());
    let st = statuses(&good, rule);
    assert!(!st.is_empty(), "{rule} produced no result");
    assert!(
        st.iter().all(|s| *s != Outcome::Fail),
        "{rule} fails on the good house: {good:#?}"
    );
    assert!(
        st.contains(&Outcome::Pass),
        "{rule} never passes on the good house"
    );
    let mut bad = house();
    mutate(&mut bad);
    let results = run(&bad);
    let hit = results
        .iter()
        .find(|r| r.rule == rule && r.element == element)
        .unwrap_or_else(|| panic!("no result for {rule} on {element}"));
    assert_eq!(hit.status, Outcome::Fail, "{hit:#?}");
    assert!(hit.measured.is_some() && hit.limit.is_some());
    assert!(hit.message.starts_with(ADVISORY));
}

#[test]
fn good_house_has_no_failures() {
    let r = run(&house());
    let failed: Vec<_> = r.iter().filter(|x| x.status == Outcome::Fail).collect();
    assert!(failed.is_empty(), "{failed:#?}");
    assert!(r.iter().all(|x| x.rule_status == RuleStatus::Default));
    assert!(r.iter().all(|x| x.message.starts_with(ADVISORY)));
}

#[test]
fn stair_checks() {
    pass_and_fail("stair.riser", "s1", |b| b.stairs[0].risers = 14);
    pass_and_fail("stair.going", "s1", |b| b.stairs[0].going = 0.2);
    pass_and_fail("stair.formula", "s1", |b| b.stairs[0].going = 0.4);
    pass_and_fail("stair.width", "s2", |b| b.stairs[1].width = 0.8);
    pass_and_fail("stair.landing", "s2", |b| b.stairs[1].landing_depth = 0.5);
    // The straight stair has no landing: not applicable, not a failure.
    let r = run(&house());
    let straight = r
        .iter()
        .find(|x| x.rule == "stair.landing" && x.element == "s1")
        .unwrap();
    assert_eq!(straight.status, Outcome::NotApplicable);
}

#[test]
fn stair_headroom_uses_the_slab_opening() {
    // s1 starts under the first-floor slab: clear height there is 2.8 - 0.667 = 2.13 m.
    let r = run(&house());
    let h = r
        .iter()
        .find(|x| x.rule == "stair.headroom" && x.element == "s1")
        .unwrap();
    assert_eq!(h.status, Outcome::Pass);
    assert!((h.measured.unwrap() - (2.8 - 4.0 * 3.0 / 18.0)).abs() < 1e-9);
    // s2 runs entirely inside its opening: no slab above, so headroom is not evaluated.
    let s2 = r
        .iter()
        .find(|x| x.rule == "stair.headroom" && x.element == "s2")
        .unwrap();
    assert_eq!(s2.status, Outcome::NotApplicable);
    pass_and_fail("stair.headroom", "s1", |b| {
        b.slabs[0].holes[0] = rect(3.0, 4.4, 7.0, 5.6);
    });
}

#[test]
fn door_checks() {
    pass_and_fail("door.main_width", "main", |b| b.doors[0].width = 0.8);
    pass_and_fail("door.internal_width", "d_bed", |b| b.doors[1].width = 0.6);
    pass_and_fail("door.height", "d_bed", |b| b.doors[1].height = 1.9);
    // The main entrance is judged only as main, not as internal.
    let r = run(&house());
    assert!(
        !r.iter()
            .any(|x| x.rule == "door.internal_width" && x.element == "main")
    );
    assert!(
        !r.iter()
            .any(|x| x.rule == "door.main_width" && x.element == "d_bed")
    );
}

#[test]
fn room_checks() {
    pass_and_fail("bedroom.area", "bed", |b| {
        b.rooms[0].boundary = rect(0.0, 0.0, 2.6, 2.9)
    });
    pass_and_fail("bedroom.width", "bed", |b| {
        b.rooms[0].boundary = rect(0.0, 0.0, 2.2, 5.0)
    });
    pass_and_fail("corridor.width", "passage", |b| {
        b.rooms[5].boundary = rect(3.0, 0.0, 10.0, 0.8)
    });
    pass_and_fail("habitable.ceiling", "bed", |b| {
        b.rooms[0].ceiling_height = Some(2.2)
    });
    pass_and_fail("wet.ceiling", "bath", |b| {
        b.rooms[4].ceiling_height = Some(2.0)
    });
    pass_and_fail("habitable.window_ratio", "majlis", |b| {
        b.windows[1].width = 0.5
    });
}

#[test]
fn fixture_checks() {
    pass_and_fail("bathroom.wc", "bath", |b| {
        b.fixtures.retain(|f| f.id != "wc1")
    });
    pass_and_fail("bathroom.basin", "bath", |b| {
        b.fixtures.retain(|f| f.id != "basin1")
    });
    pass_and_fail("kitchen.sink", "kitchen", |b| {
        b.fixtures.retain(|f| f.id != "sink1")
    });
}

#[test]
fn roof_checks() {
    pass_and_fail("roof.parapet", "roof", |b| {
        b.roofs[0].kind = RoofKind::Flat {
            fall: 0.02,
            parapet_height: 0.5,
        };
    });
    pass_and_fail("roof.fall", "roof", |b| {
        b.roofs[0].kind = RoofKind::Flat {
            fall: 0.005,
            parapet_height: 1.1,
        };
    });
    // Pitched roofs are not flat roofs.
    let mut b = house();
    b.roofs[0].kind = RoofKind::Pitched {
        pitch_deg: 30.0,
        ridge_direction: [1.0, 0.0],
    };
    let r = run(&b);
    assert_eq!(statuses(&r, "roof.parapet"), [Outcome::NotApplicable]);
}

#[test]
fn net_area_subtracts_half_wall_thickness() {
    // 5 x 4 bedroom: ext_s and ext_w (0.15 each), partition on x=5 (0.05), none on the top.
    let r = run(&house());
    let bed = r
        .iter()
        .find(|x| x.rule == "bedroom.area" && x.element == "bed")
        .unwrap();
    assert!((bed.measured.unwrap() - (5.0 - 0.15 - 0.05) * (4.0 - 0.15)).abs() < 1e-9);
    let w = r
        .iter()
        .find(|x| x.rule == "bedroom.width" && x.element == "bed")
        .unwrap();
    assert!((w.measured.unwrap() - 3.85).abs() < 1e-9);
}

#[test]
fn default_ceiling_is_level_height_minus_slab_above() {
    let mut b = house();
    b.rooms[0].ceiling_height = None;
    let r = run(&b);
    let c = r
        .iter()
        .find(|x| x.rule == "habitable.ceiling" && x.element == "bed")
        .unwrap();
    assert!((c.measured.unwrap() - 2.8).abs() < 1e-9);
}

#[test]
fn empty_selection_is_reported_not_hidden() {
    let r = run(&Building::default());
    assert!(
        r.iter()
            .all(|x| x.status == Outcome::NotApplicable && x.element == "*")
    );
    assert_eq!(r.len(), generic_pack().checks.len());
}

#[test]
fn results_are_deterministic() {
    assert_eq!(run(&house()), run(&house()));
}

#[test]
fn generic_pack_is_default_only_and_sized() {
    let p = generic_pack();
    assert!((15..=25).contains(&p.checks.len()), "{}", p.checks.len());
    assert!(p.values.values().all(|v| v.status == RuleStatus::Default));
    assert!(p.values.values().all(|v| !v.source.is_empty()));
}

fn pack_with(values: &str, checks: &str) -> String {
    format!("id = \"p\"\nname = \"P\"\nversion = \"1\"\n{values}\n{checks}")
}

const VALUE: &str = "[values.\"a.min\"]\nvalue = 2.4\nunit = \"m\"\ndescription = \"d\"\nsource = \"s\"\nstatus = \"verified\"\n";

#[test]
fn parser_errors_are_coded_with_positions() {
    let code = |src: &str| {
        let e = parse_pack("p.toml", src).unwrap_err();
        (e[0].code.code, e[0].line, e[0].col)
    };
    // Not TOML.
    assert_eq!(code("id = ").0, "E-RULE-001");
    // Unknown field is rejected.
    let e = parse_pack("p.toml", &pack_with("", "bogus = 1")).unwrap_err();
    assert_eq!(e[0].code.code, "E-RULE-001");
    assert!(e[0].message.contains("bogus"), "{}", e[0].message);
    assert_eq!(e[0].line, 5);
    // Missing source.
    let v =
        "[values.\"a.min\"]\nvalue = 1\nunit = \"m\"\ndescription = \"d\"\nstatus = \"default\"\n";
    assert_eq!(code(&pack_with(v, "")).0, "E-RULE-001");
    // Bad status.
    let v = VALUE.replace("verified", "checked");
    assert_eq!(code(&pack_with(&v, "")).0, "E-RULE-001");
    // Bad unit points at the value table.
    let v = VALUE.replace("\"m\"", "\"furlong\"");
    let (c, line, _) = code(&pack_with(&v, ""));
    assert_eq!((c, line), ("E-RULE-002", 4));
    // Empty source.
    let v = VALUE.replace("\"s\"", "\"\"");
    assert_eq!(code(&pack_with(&v, "")).0, "E-RULE-002");
    // Bad ids.
    let v = VALUE.replace("a.min", "A Min");
    assert_eq!(code(&pack_with(&v, "")).0, "E-RULE-008");
}

fn check(id: &str, applies: &str, expr: &str) -> String {
    format!(
        "[[checks]]\nid = \"{id}\"\napplies_to = \"{applies}\"\nexpr = \"{expr}\"\nmessage = \"m\"\n"
    )
}

#[test]
fn check_errors_point_into_the_expression() {
    let src = pack_with(VALUE, &check("c", "room:bedroom", "width >= "));
    let e = parse_pack("p.toml", &src).unwrap_err();
    assert_eq!(e[0].code.code, "E-RULE-003");
    assert_eq!(e[0].line, 14);
    let expr_line = src.lines().nth(13).unwrap();
    assert_eq!(
        e[0].col,
        expr_line.find("width >= ").unwrap() + "width >= ".len() + 1
    );

    let cases = [
        ("room:bedroom", "width >= $a.nope", "E-RULE-004"),
        ("room:bedroom", "colour >= 1m", "E-RULE-004"),
        ("room:bedroom", "sqrt(width) >= 1m", "E-RULE-004"),
        ("ceiling:*", "width >= 1m", "E-RULE-005"),
        ("room:garden", "width >= 1m", "E-RULE-005"),
        ("door:main", "width >= 2m2", "E-RULE-007"),
        ("room:bedroom", "width + area >= 1m", "E-RULE-007"),
        ("room:bedroom", "width", "E-RULE-007"),
        ("room:bedroom", "width >= 1m and 3", "E-RULE-007"),
    ];
    for (sel, ex, want) in cases {
        let e = parse_pack("p.toml", &pack_with(VALUE, &check("c", sel, ex))).unwrap_err();
        assert_eq!(e[0].code.code, want, "{sel} / {ex}: {e:?}");
        assert!(e[0].line > 0);
    }
    let dup = format!(
        "{}{}",
        check("c", "room:bedroom", "width >= 1m"),
        check("c", "room:bedroom", "width >= 1m")
    );
    let e = parse_pack("p.toml", &pack_with(VALUE, &dup)).unwrap_err();
    assert_eq!(e[0].code.code, "E-RULE-006");
    // Several problems are reported together.
    let two = format!(
        "{}{}",
        check("a", "room:bedroom", "width >= $x"),
        check("b", "wat:*", "1 < 2")
    );
    assert_eq!(
        parse_pack("p.toml", &pack_with(VALUE, &two))
            .unwrap_err()
            .len(),
        2
    );
    // Diagnostics convert with source locations.
    let d = e[0].to_diagnostic();
    assert_eq!(d.code, "E-RULE-006");
    assert!(d.source.is_some());
}

#[test]
fn registry_knows_every_rule_code() {
    for code in [
        "E-RULE-001",
        "E-RULE-002",
        "E-RULE-003",
        "E-RULE-004",
        "E-RULE-005",
        "E-RULE-006",
        "E-RULE-007",
        "E-RULE-008",
    ] {
        assert!(vastu_core::CODES.iter().any(|c| c.code == code), "{code}");
    }
}

#[test]
fn statuses_label_results_and_stack_in_order() {
    let base = parse_pack(
        "base.toml",
        &pack_with(
            &format!("{VALUE}\n[values.\"b.min\"]\nvalue = 1\nunit = \"m\"\ndescription = \"d\"\nsource = \"s\"\nstatus = \"unverified\"\n"),
            &format!(
                "{}{}{}",
                check("v", "room:bedroom", "width >= $a.min"),
                check("u", "room:bedroom", "width >= $a.min and width >= $b.min"),
                check("n", "room:bedroom", "width >= 1m"),
            ),
        ),
    )
    .unwrap();
    let r = check_building(&house(), std::slice::from_ref(&base)).unwrap();
    let get = |rule: &str| r.iter().find(|x| x.rule == rule).unwrap();
    assert_eq!(get("v").rule_status, RuleStatus::Verified);
    assert!(!get("v").message.contains(ADVISORY));
    assert_eq!(get("u").rule_status, RuleStatus::Unverified);
    assert!(get("u").message.starts_with(ADVISORY));
    assert_eq!(get("n").rule_status, RuleStatus::Default);
    assert!(get("n").message.starts_with(ADVISORY));

    // A later pack overrides values and replaces checks of the same id.
    let over = parse_pack(
        "over.toml",
        &pack_with(
            &VALUE
                .replace("2.4", "9.0")
                .replace("verified", "unverified"),
            &check("n", "room:bedroom", "width >= 99m"),
        ),
    )
    .unwrap();
    let r = check_building(&house(), &[base, over]).unwrap();
    let get = |rule: &str| r.iter().find(|x| x.rule == rule).unwrap();
    assert_eq!(get("v").status, Outcome::Fail);
    assert_eq!(get("v").limit, Some(9.0));
    assert_eq!(get("v").rule_status, RuleStatus::Unverified);
    assert_eq!(get("n").status, Outcome::Fail);
    assert_eq!(r.iter().filter(|x| x.rule == "n").count(), 1);
}

#[test]
fn selectors_cover_walls_levels_windows_and_door_classes() {
    let pack = parse_pack(
        "sel.toml",
        &pack_with(
            "",
            &[
                check("w.ext", "wall:external", "thickness >= 0.3m"),
                check(
                    "w.int",
                    "wall:internal",
                    "thickness >= 0.1m and height == 3m",
                ),
                check("l.height", "level:*", "height >= 2.4m"),
                check(
                    "win.sill",
                    "window:external",
                    "sill >= 0.9m and head <= 2.1m and area == width * height",
                ),
                check("d.ext", "door:external", "width >= 1m"),
                check("d.main", "door/main", "width >= 1m"),
                check("r.hab", "room:habitable,wet", "area > 0m2"),
            ]
            .concat(),
        ),
    )
    .unwrap();
    let r = check_building(&house(), &[pack]).unwrap();
    let count = |rule: &str| r.iter().filter(|x| x.rule == rule).count();
    assert_eq!((count("w.ext"), count("w.int")), (4, 1));
    assert_eq!(count("l.height"), 2);
    assert_eq!(count("win.sill"), 2);
    assert_eq!(count("d.ext"), 1);
    assert_eq!(count("d.main"), 1);
    assert_eq!(count("r.hab"), 3); // bed, majlis, bath
    assert!(r.iter().all(|x| x.status == Outcome::Pass), "{r:#?}");
}

#[test]
fn divide_by_zero_and_missing_data_are_not_applicable() {
    let pack = parse_pack(
        "z.toml",
        &pack_with(
            "",
            &check("z", "room:bedroom", "area / (width - width) > 1m"),
        ),
    )
    .unwrap();
    let r = check_building(&house(), &[pack]).unwrap();
    assert_eq!(r[0].status, Outcome::NotApplicable);
}

#[test]
fn programmatic_invalid_pack_is_rejected() {
    let mut p = generic_pack();
    p.checks[0].expr = "riser <= $nope".into();
    let e = check_building(&house(), &[p]).unwrap_err();
    assert_eq!(e[0].code.code, "E-RULE-004");
}

#[test]
fn report_carries_the_disclaimer() {
    let text = format_report(&run(&house()));
    assert!(
        text.ends_with("Not for construction: requires review and stamp by a licensed engineer\n")
    );
    assert!(text.contains("Rule check:"));
}

#[test]
fn results_serialise_with_snake_case_status() {
    let r = run(&house());
    let j = serde_json::to_string(&r[0]).unwrap();
    assert!(j.contains("\"status\":\"pass\"") || j.contains("\"status\":\"not_applicable\""));
    assert!(j.contains("\"rule_status\":\"default\""));
}

#[test]
fn text_values_parse_merge_and_reject_empty_sources() {
    let pack = |id: &str, value: &str, source: &str| {
        format!(
            "id = \"{id}\"\nname = \"t\"\nversion = \"1\"\n[texts.\"services.material.cold_water\"]\nvalue = \"{value}\"\ndescription = \"d\"\nsource = \"{source}\"\nstatus = \"default\"\n"
        )
    };
    let a = parse_pack("a.toml", &pack("a", "pp_r", "practice")).unwrap();
    let b = parse_pack("b.toml", &pack("b", "pex", "practice")).unwrap();
    assert_eq!(a.text_or("services.material.cold_water", "x"), "pp_r");
    let merged = merge_packs(&[a, b]);
    assert_eq!(merged.text_or("services.material.cold_water", "x"), "pex");
    assert_eq!(merged.text_or("services.material.vent", "upvc"), "upvc");
    let errs = parse_pack("c.toml", &pack("c", "pp_r", " ")).unwrap_err();
    assert_eq!(errs[0].code.code, "E-RULE-002");
}

#[test]
fn generic_pack_ships_services_practice_values_and_materials() {
    let p = generic_pack();
    for id in [
        "services.fall_soil",
        "services.fall_waste",
        "services.burial_depth",
    ] {
        assert!(p.values[id].source.contains("practice"), "{id}");
    }
    assert_eq!(p.text_or("services.material.refrigerant", ""), "copper");
    assert_eq!(p.text_or("services.material.fire_alarm", ""), "ph120_cable");
    assert!(p.texts.values().all(|t| t.status == RuleStatus::Default));
}
