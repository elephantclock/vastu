//! The generic and UAE (Abu Dhabi villa) packs against the reference villa
//! (`examples/villa/build.toml`, VILLA-SPEC section 2).

use std::{collections::BTreeSet, fs, path::Path};
use vastu_build::{BuildOptions, build, plan};
use vastu_rules::{Outcome, check_building, generic_pack, load_pack};
use vastu_schema::validate;

#[test]
fn villa_passes_generic_and_uae_packs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let file = root.join("examples/villa/build.toml");
    let model = validate(file.to_str().unwrap(), &fs::read_to_string(&file).unwrap()).unwrap();
    let dir = std::env::temp_dir().join(format!("vastu-rules-villa-test-{}", std::process::id()));
    let out = build(plan(&model, &dir), BuildOptions::default());
    let b = out.building.expect("villa building");
    // The preliminary structural design has no failed check (no W-STRUCT warning).
    let failed_checks: Vec<String> = b
        .structure
        .as_ref()
        .expect("villa structure")
        .checks
        .iter()
        .filter(|c| !c.pass)
        .map(|c| format!("{} {} {} vs {}", c.element, c.check, c.value, c.limit))
        .collect();
    assert!(failed_checks.is_empty(), "{failed_checks:?}");
    assert!(
        !out.report
            .diagnostics
            .iter()
            .any(|d| d.code == "W-STRUCT-001"),
        "W-STRUCT warnings in the villa build"
    );
    let uae = load_pack(&root.join("rules/uae-ad-villa.toml")).unwrap();
    let packs = [generic_pack(), uae];
    let results = check_building(&b, &packs).unwrap();
    assert_eq!(results, check_building(&b, &packs).unwrap());

    let failed: BTreeSet<(&str, &str)> = results
        .iter()
        .filter(|r| r.status == Outcome::Fail)
        .map(|r| (r.rule.as_str(), r.element.as_str()))
        .collect();
    // Nothing fails: the annex, service block and utility block are accessory buildings
    // ([[site.building]]) checked against the AD accessory rows (height, single storey, gap
    // to other buildings, on or inside the plot lines, street frontage share), and the
    // street and side setbacks apply to the principal villa. See docs/VILLA-SPEC.md 6.3.
    let expected: BTreeSet<(&str, &str)> = BTreeSet::new();
    assert_eq!(failed, expected);
    let passed = |rule: &str| {
        results
            .iter()
            .any(|r| r.rule == rule && r.status == Outcome::Pass)
    };
    for rule in [
        "uae_ad.plot.setback_street",
        "uae_ad.plot.setback_other",
        "uae_ad.accessory.height",
        "uae_ad.accessory.storeys",
        "uae_ad.accessory.building_gap",
        "uae_ad.accessory.setback",
        "uae_ad.accessory.street_frontage",
        "stair.riser",
        "stair.headroom",
        "bathroom.wc",
        "bathroom.basin",
        "kitchen.sink",
        "roof.fall",
        "habitable.window_ratio",
        "uae_ad.pantry.area",
        "uae_ad.bathroom.width",
        "uae_ad.wall.thickness",
        "uae_ad.roof.parapet",
        "uae_ad.roof.fall",
        "uae_ad.stair.headroom",
        "uae_ad.stair.flight_steps",
        "uae_ad.corridor.width",
        "uae_ad.maid.area",
    ] {
        assert!(passed(rule), "{rule}");
    }
    // Only the villa's front door is a main door; every room-to-room door is internal.
    let main: Vec<_> = results
        .iter()
        .filter(|r| r.rule == "uae_ad.door.main_width")
        .map(|r| r.element.as_str())
        .collect();
    assert_eq!(main, ["main_entrance"]);
    let _ = fs::remove_dir_all(dir);
}
