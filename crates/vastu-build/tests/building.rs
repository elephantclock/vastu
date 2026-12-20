use std::{fs, path::Path};
use vastu_build::{BuildOptions, build, plan};
use vastu_schema::validate;
use vastu_verify::{ChecksSpec, MeasurementScope, check_watertight_parts, run_checks_with_scope};

#[test]
fn villa_checks_and_cached_replay() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/villa/build.toml");
    let model = validate(file.to_str().unwrap(), &fs::read_to_string(&file).unwrap()).unwrap();
    let dir = std::env::temp_dir().join(format!("vastu-villa-test-{}", std::process::id()));
    let graph = plan(&model, &dir);
    let run = |jobs| {
        build(
            &graph,
            BuildOptions {
                jobs,
                ..Default::default()
            },
        )
    };
    let out = run(1);
    assert!(out.report.ok, "{:?}", out.report.diagnostics);
    let b = out.building.as_ref().unwrap();
    assert_eq!(b.rule_packs, ["generic", "uae-ad-villa"]);
    // VILLA-SPEC section 2: G+1+roof plus the majlis annex, service block and site levels.
    assert_eq!(b.levels.len(), 6);
    for (id, area) in [("majlis", 26.), ("master", 29.), ("family_living", 36.)] {
        let r = b.rooms.iter().find(|r| r.id == id).unwrap();
        assert!(r.gross_area() >= area && r.ceiling_height.unwrap() >= 2.7);
    }
    let ground = b.levels.iter().find(|l| l.id == "ground").unwrap();
    assert!(ground.elevation >= 0.9 && ground.height >= 4.);
    for s in &b.stairs {
        assert!(s.riser_height(&b.levels).unwrap() <= 0.18 && s.going >= 0.28);
    }
    assert!(b.doors.iter().all(|d| d.width >= 0.9));
    assert_eq!(out.scene.cameras.len(), 9);
    assert!(out.scene.meshes.contains_key("roof/roof/parapet_0"));
    assert_eq!(out.scene.materials["glass"].base_color[3], 0.25);
    let mut scope = MeasurementScope::new(&out.measurement_targets);
    for o in &out.openings {
        scope.add_opening(&o.id, &o.host, o.bounds, o.clear_width, o.clear_height);
    }
    assert_eq!(out.openings.len(), b.doors.len() + b.windows.len());
    let spec = ChecksSpec {
        assert: model
            .assert
            .iter()
            .filter(|a| a.expr != "watertight(*)")
            .map(|a| a.expr.parse().unwrap())
            .collect(),
        ..Default::default()
    };
    let checks = run_checks_with_scope(&out.scene, &spec, &Default::default(), &scope);
    assert_eq!(checks.summary.passed + 1, model.assert.len(), "{checks:?}");
    assert!(check_watertight_parts(&out.scene, &out.watertight_exclusions).pass);
    let warm = run(4);
    assert_eq!(warm.report.totals.cached, warm.report.totals.nodes);
    assert_eq!(out.report.output_hash, warm.report.output_hash);
    assert_eq!(out.building, warm.building);
    assert_eq!(out.events, warm.events);
    fs::remove_dir_all(dir).unwrap();
}

/// VILLA-SPEC 3.5/3.6 preliminary frame: complete load path, spans and bearing within limits.
#[test]
fn villa_structure_is_complete_and_within_limits() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/villa/build.toml");
    let model = validate(file.to_str().unwrap(), &fs::read_to_string(&file).unwrap()).unwrap();
    let dir = std::env::temp_dir().join(format!("vastu-villa-structure-{}", std::process::id()));
    let out = build(plan(&model, &dir), BuildOptions::default());
    assert!(out.report.ok, "{:?}", out.report.diagnostics);
    let b = out.building.as_ref().unwrap();
    let site = b.site.as_ref().unwrap();
    assert_eq!(site.soil.allowable_bearing_kpa, 150.);
    assert_eq!(site.soil.status, vastu_bim::ValueStatus::Practice);
    assert_eq!(
        b.slabs
            .iter()
            .find(|s| s.id == "slab_ground")
            .unwrap()
            .material,
        "concrete"
    );
    let s = b.structure.as_ref().unwrap();
    assert!(s.auto && s.status == vastu_bim::PRELIMINARY);
    assert!(s.columns.len() > 40 && s.beams.len() > 60 && s.footings.len() > 20);
    // Every column line stands on a footing; every footing support is a column.
    let lines: std::collections::BTreeSet<_> = s.columns.iter().map(|c| &c.line).collect();
    for line in lines {
        let lowest = s
            .columns
            .iter()
            .filter(|c| &c.line == line)
            .min_by(|a, c| a.base.total_cmp(&c.base))
            .unwrap();
        let f = s
            .footings
            .iter()
            .find(|f| f.supports.contains(&lowest.id))
            .unwrap_or_else(|| panic!("{} has no footing", lowest.id));
        assert!((lowest.base - (f.bottom + f.thickness)).abs() < 1e-9);
        assert!(
            f.bottom + f.thickness < site.ground_level,
            "{} above grade",
            f.id
        );
    }
    // Every beam is supported at both ends by a column or another beam.
    for m in &s.beams {
        assert_eq!(m.supports.len(), 2, "{}", m.id);
        for id in &m.supports {
            assert!(
                s.columns.iter().any(|c| &c.id == id) || s.beams.iter().any(|o| &o.id == id),
                "{}: {id}",
                m.id
            );
        }
        assert!(
            m.span() <= s.span_limit + 1e-9,
            "{} spans {}",
            m.id,
            m.span()
        );
        if m.kind == vastu_bim::BeamKind::Ground {
            assert!(m.top < site.ground_level);
        }
    }
    // Columns sit inside the walls of their storey: both ends of the long axis lie in a
    // wall footprint (walls extended by half their thickness at the ends, which the wall
    // junctions fill), and across the wall they exceed it by at most a 25 mm nib.
    for c in &s.columns {
        let vastu_bim::Section::Rect {
            b: along,
            h: across,
        } = c.section
        else {
            panic!("rect columns")
        };
        let walls: Vec<_> = b.walls.iter().filter(|w| w.level == c.level).collect();
        let thickness = |w: &vastu_bim::Wall| {
            b.wall_types
                .iter()
                .find(|t| t.id == w.wall_type)
                .unwrap()
                .thickness()
        };
        let inside = |p: [f64; 2]| {
            walls.iter().any(|w| {
                let (d, t) = (w.direction(), thickness(w));
                let q = [p[0] - w.start[0], p[1] - w.start[1]];
                let s = q[0] * d[0] + q[1] * d[1];
                let n = (q[1] * d[0] - q[0] * d[1]).abs();
                s >= -t / 2.0 - 1e-6 && s <= w.length() + t / 2.0 + 1e-6 && n <= t / 2.0 + 1e-6
            })
        };
        let (sn, cs) = vastu_math::sin_cos(c.rotation_deg.to_radians());
        for k in [-0.5, 0.0, 0.5] {
            let p = [c.at[0] + cs * along * k, c.at[1] + sn * along * k];
            assert!(inside(p), "{} end {p:?} outside its walls", c.id);
        }
        let host = walls
            .iter()
            .filter(|w| {
                let (d, q) = (w.direction(), [c.at[0] - w.start[0], c.at[1] - w.start[1]]);
                (q[1] * d[0] - q[0] * d[1]).abs() < 0.06
            })
            .map(|w| thickness(w))
            .fold(0.0, f64::max);
        assert!(
            across <= host + 0.05 + 1e-9,
            "{} across {across} in {host} wall",
            c.id
        );
    }
    let checks = |kind: &'static str| s.checks.iter().filter(move |c| c.check == kind);
    // Doors and windows: no column cuts one; a beam may only meet an opening whose head is
    // above the slab soffit (an architectural conflict no beam can clear).
    for c in checks("opening_clearance").filter(|c| !c.pass) {
        let m = s
            .beams
            .iter()
            .find(|m| m.id == c.element)
            .unwrap_or_else(|| panic!("{} cuts an opening", c.element));
        assert!(c.value > m.top + 0.01 - 0.25, "{}: {c:?}", m.id);
    }
    for kind in [
        "ceiling_clearance",
        "inside_plot",
        "strap_beam",
        "eccentricity",
    ] {
        assert!(checks(kind).all(|c| c.pass), "{kind}");
    }
    assert!(checks("inside_plot").count() == s.footings.len());
    assert!(checks("bearing_pressure").count() == s.footings.len());
    assert!(checks("bearing_pressure").all(|c| c.pass && c.value <= 150.));
    for kind in [
        "axial", "flexure", "shear", "punching", "span", "support", "cover",
    ] {
        assert!(checks(kind).all(|c| c.pass), "{kind}");
    }
    // Members are scene solids; the report is written next to the scene.
    for (prefix, ids) in [
        (
            "column",
            s.columns.iter().map(|c| &c.id).collect::<Vec<_>>(),
        ),
        ("beam", s.beams.iter().map(|c| &c.id).collect()),
        ("footing", s.footings.iter().map(|c| &c.id).collect()),
    ] {
        for id in ids {
            assert!(
                out.scene.meshes.contains_key(&format!("{prefix}/{id}")),
                "{prefix}/{id}"
            );
        }
    }
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(dir.join(".vastu/out/structure.json")).unwrap()).unwrap();
    assert_eq!(report["status"], vastu_bim::PRELIMINARY);
    assert_eq!(report["note"], vastu_bim::NOT_FOR_CONSTRUCTION);
    assert_eq!(report["summary"]["footings"], s.footings.len());
    fs::remove_dir_all(dir).unwrap();
}

fn hash(world: &str, tag: &str) -> String {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(world);
    let model = validate(file.to_str().unwrap(), &fs::read_to_string(&file).unwrap()).unwrap();
    let dir = std::env::temp_dir().join(format!("vastu-hash-{tag}-{}", std::process::id()));
    let out = build(plan(&model, &dir), BuildOptions::default());
    assert!(out.report.ok, "{world}: {:?}", out.report.diagnostics);
    fs::remove_dir_all(dir).ok();
    out.report.output_hash
}

#[test]
fn villa_is_deterministic_across_cold_builds() {
    let a = hash("examples/villa/build.toml", "a");
    assert_eq!(a, hash("examples/villa/build.toml", "b"));
}

/// Output hashes of the worlds without buildings. Re-recorded once when all transcendental math moved to
/// pure-Rust libm (`vastu-math`) so Linux, macOS and Windows agree bit for bit; they must not move again.
#[test]
fn existing_worlds_keep_their_output_hash() {
    let mut wrong = Vec::new();
    for (world, expected) in [
        (
            "examples/taj/build.toml",
            "bdfdcad6a817da6a6b0ddbd97d4e954984e3eb8c431615ea94e473128272fc09",
        ),
        (
            "templates/courtyard-house/build.toml",
            "6090b6ced03aa0142af96bbfa786c4b4029abddbf01878c81f9d7e581bba28a6",
        ),
        (
            "templates/hill-fort/build.toml",
            "c81bf5608a0a9d9568165110f3e29802ff99768141f489e5ddeb1816c21f80d0",
        ),
        (
            "templates/minaret/build.toml",
            "94636a4fc2978791129bf962afee234ebef19bdcd745c516b3269ec978c11cbc",
        ),
        (
            "templates/pavilion-garden/build.toml",
            "7f14899819c9138155d4eb614e9fb5726e0eccbcb2952dcb6f5448a08321d4fd",
        ),
        (
            "templates/river-village/build.toml",
            "638ee26c22336905416cf27082af48d7bfe0c5e72930358e1ec5da1e1b5048ea",
        ),
    ] {
        let got = hash(world, "w");
        if got != expected {
            wrong.push(format!("{world}: {got}"));
        }
    }
    assert!(wrong.is_empty(), "output hash moved:\n{}", wrong.join("\n"));
}

/// Services: every auto system of the villa is routed as trees through its shafts and passes
/// the generic network checks (preliminary: requires MEP engineer design and stamp).
#[test]
fn villa_services_are_routed_and_pass_network_checks() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/villa/build.toml");
    let model = validate(file.to_str().unwrap(), &fs::read_to_string(&file).unwrap()).unwrap();
    let dir = std::env::temp_dir().join(format!("vastu-villa-services-{}", std::process::id()));
    let out = build(plan(&model, &dir), BuildOptions::default());
    assert!(out.report.ok, "{:?}", out.report.diagnostics);
    let b = out.building.as_ref().unwrap();
    assert_eq!(b.shafts.len(), 5);
    assert_eq!(b.systems.len(), 13);
    let summary = vastu_services::checks::summary(b);
    for s in &summary {
        let routed = s.terminals == 0 || s.segments > 0;
        assert!(routed, "{s:?}");
    }
    let by = |id: &str| summary.iter().find(|s| s.system == id).unwrap();
    // 46 fixtures and 3 chambers, plus 15 inspection chambers added for RAK-194 (w22).
    assert_eq!(by("drainage").terminals, 61);
    assert_eq!(by("power").terminals, 4);
    assert_eq!(by("fire_alarm").terminals, 39);
    // Risers run in the declared shafts.
    let risers: std::collections::BTreeSet<_> = b
        .systems
        .iter()
        .flat_map(|s| &s.nodes)
        .filter_map(|n| match &n.kind {
            vastu_bim::NodeKind::Riser { shaft: Some(s) } => Some(s.as_str()),
            _ => None,
        })
        .collect();
    assert!(
        risers.is_superset(&["shaft_e1", "shaft_h1", "shaft_p1", "shaft_p2", "shaft_p3"].into())
    );
    // Electrical and fire alarm design: every circuit is routed and sized, and the villa ends
    // with no ELE/FIR errors (the demand benchmark is a warning).
    assert!(
        b.circuits
            .iter()
            .all(|c| !c.route.is_empty() && c.cable.is_some())
    );
    let findings = vastu_services::check(b, &vastu_rules::generic_pack());
    let bad: Vec<_> = findings
        .iter()
        // Coordination findings (E-CLS, w23-svc-clash) are counted in their own test below:
        // the router does not yet avoid other services (see reports/w23-svc-clash.md).
        .filter(|f| {
            (f.code.starts_with("E-") && !f.code.starts_with("E-CLS"))
                || f.code.starts_with("W-SVC")
        })
        .collect();
    assert!(bad.is_empty(), "{bad:?}");
    let fire = b.systems.iter().find(|s| s.id == "fire_alarm").unwrap();
    assert!(fire.segments.iter().any(|s| s.id == "loop_return"));
    // Plumbing and drainage (w22): every pipe of the water, drainage, vent, rainwater and
    // condensate networks is sized, and the report carries chamber levels.
    for s in &b.systems {
        use vastu_bim::SystemKind::*;
        if matches!(
            s.kind,
            ColdWater | HotWater | Drainage | Vent | Rainwater | Condensate
        ) {
            assert!(
                s.segments.iter().all(|g| g.size.is_some()),
                "{} has unsized segments",
                s.id
            );
        }
    }
    let report = vastu_services::report(b, &vastu_rules::generic_pack());
    let drainage = &report["drainage"][0];
    assert!(drainage["chambers"].as_array().unwrap().len() >= 3);
    assert!(drainage["missing_chambers"].as_array().unwrap().is_empty());
    fs::remove_dir_all(dir).ok();
}

// --- clash and sleeves (w23-svc-clash) ---

#[test]
fn villa_clash_report_lists_sleeves_and_has_no_structure_clash_in_pipes() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/villa/build.toml");
    let model = validate(file.to_str().unwrap(), &fs::read_to_string(&file).unwrap()).unwrap();
    let dir = std::env::temp_dir().join(format!("vastu-villa-clash-{}", std::process::id()));
    let out = build(plan(&model, &dir), BuildOptions::default());
    let b = out.building.as_ref().unwrap();
    let r = vastu_services::clash::analyse(b, &vastu_rules::generic_pack());
    // Every beam and ground-beam crossing is a warning with a sleeve record.
    let beams = r
        .sleeves
        .iter()
        .filter(|s| s.host_kind.ends_with("beam"))
        .count();
    assert!(beams > 0);
    assert_eq!(
        r.clashes.iter().filter(|c| c.code == "W-CLS-002").count(),
        beams
    );
    assert!(r.sleeves.iter().any(|s| s.host_kind == "wall"));
    // No pipe goes through a column or footing (circuits, ducts and data have known hits,
    // listed in the report).
    assert!(r.clashes.iter().filter(|c| c.code == "E-CLS-001").all(|c| {
        ["circuits", "data", "hvac"]
            .iter()
            .any(|p| c.element.starts_with(p))
    }));
    // Deterministic.
    assert_eq!(
        r,
        vastu_services::clash::analyse(b, &vastu_rules::generic_pack())
    );
}
