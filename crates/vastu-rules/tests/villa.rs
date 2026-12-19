//! The generic pack against the real G+1 villa (`examples/villa/world.toml`).

use std::{collections::BTreeSet, fs, path::Path};
use vastu_build::{BuildOptions, build, plan};
use vastu_rules::{Outcome, check_building, generic_pack};
use vastu_schema::validate;

#[test]
fn villa_against_generic_pack() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/villa/world.toml");
    let model = validate(file.to_str().unwrap(), &fs::read_to_string(&file).unwrap()).unwrap();
    let dir = std::env::temp_dir().join(format!("vastu-rules-villa-test-{}", std::process::id()));
    let out = build(plan(&model, &dir), BuildOptions::default());
    let b = out.building.expect("villa building");
    let results = check_building(&b, &[generic_pack()]).unwrap();
    let again = check_building(&b, &[generic_pack()]).unwrap();
    assert_eq!(results, again);

    let failed: BTreeSet<&str> = results
        .iter()
        .filter(|r| r.status == Outcome::Fail)
        .map(|r| r.rule.as_str())
        .collect();
    // Geometry, openings, ceilings and daylight pass. The villa model lacks fixtures
    // (only the master WC exists) and its flat roof falls 0.6 %; both are villa gaps.
    assert_eq!(
        failed,
        BTreeSet::from(["bathroom.basin", "bathroom.wc", "kitchen.sink", "roof.fall"])
    );
    for rule in [
        "stair.riser",
        "stair.going",
        "stair.formula",
        "stair.width",
        "door.main_width",
        "door.internal_width",
        "door.height",
        "bedroom.area",
        "bedroom.width",
        "habitable.ceiling",
        "wet.ceiling",
        "habitable.window_ratio",
        "roof.parapet",
    ] {
        assert!(
            results
                .iter()
                .any(|r| r.rule == rule && r.status == Outcome::Pass),
            "{rule}"
        );
    }
    assert_eq!(
        results
            .iter()
            .find(|r| r.rule == "door.main_width")
            .unwrap()
            .element,
        "main_entrance"
    );
    let _ = fs::remove_dir_all(dir);
}
