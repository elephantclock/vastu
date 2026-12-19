//! The generic and UAE (Abu Dhabi villa) packs against the reference villa
//! (`examples/villa/world.toml`, VILLA-SPEC section 2).

use std::{collections::BTreeSet, fs, path::Path};
use vastu_build::{BuildOptions, build, plan};
use vastu_rules::{Outcome, check_building, generic_pack, load_pack};
use vastu_schema::validate;

#[test]
fn villa_passes_generic_and_uae_packs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let file = root.join("examples/villa/world.toml");
    let model = validate(file.to_str().unwrap(), &fs::read_to_string(&file).unwrap()).unwrap();
    let dir = std::env::temp_dir().join(format!("vastu-rules-villa-test-{}", std::process::id()));
    let out = build(plan(&model, &dir), BuildOptions::default());
    let b = out.building.expect("villa building");
    let uae = load_pack(&root.join("rules/uae-ad-villa.toml")).unwrap();
    let packs = [generic_pack(), uae];
    let results = check_building(&b, &packs).unwrap();
    assert_eq!(results, check_building(&b, &packs).unwrap());

    let failed: BTreeSet<(&str, &str)> = results
        .iter()
        .filter(|r| r.status == Outcome::Fail)
        .map(|r| (r.rule.as_str(), r.element.as_str()))
        .collect();
    // The reference villa's annex, service block and utility block stand on the street, west
    // and east plot lines (the annex at 0 m is what the AD accessory rule allows; the pack
    // measures every building). Nothing else fails; see docs/VILLA-SPEC.md 6.3.
    let expected: BTreeSet<(&str, &str)> = [
        ("uae_ad.plot.setback_street", "plot"),
        ("uae_ad.plot.setback_other", "plot"),
    ]
    .into_iter()
    .collect();
    assert_eq!(failed, expected);
    let passed = |rule: &str| {
        results
            .iter()
            .any(|r| r.rule == rule && r.status == Outcome::Pass)
    };
    for rule in [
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
