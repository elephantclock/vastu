use std::{fs, path::Path};
use vastu_build::{BuildOptions, build, plan};
use vastu_schema::validate;
use vastu_verify::{ChecksSpec, MeasurementScope, check_watertight_parts, run_checks_with_scope};

#[test]
fn villa_checks_and_cached_replay() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/villa/world.toml");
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
    assert_eq!(b.rule_packs, ["generic"]);
    for (id, area) in [("majlis", 30.), ("master", 20.)] {
        let r = b.rooms.iter().find(|r| r.id == id).unwrap();
        assert!(r.gross_area() >= area && r.ceiling_height.unwrap() >= 3.);
    }
    for s in &b.stairs {
        assert!(s.riser_height(&b.levels).unwrap() <= 0.18 && s.going >= 0.28);
    }
    assert!(b.doors.iter().all(|d| d.width >= 0.9));
    assert_eq!(out.scene.cameras.len(), 4);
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
