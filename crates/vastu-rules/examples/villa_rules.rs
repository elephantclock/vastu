//! Run the generic rule pack against the G+1 villa.
//! `cargo run -p vastu-rules --example villa_rules`

use std::{fs, path::Path};
use vastu_build::{BuildOptions, build, plan};
use vastu_schema::validate;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let file = root.join("examples/villa/world.toml");
    let model = validate(file.to_str().unwrap(), &fs::read_to_string(&file)?)
        .map_err(|e| format!("villa does not validate: {e:?}"))?;
    let dir = std::env::temp_dir().join(format!("vastu-rules-villa-{}", std::process::id()));
    let out = build(plan(&model, &dir), BuildOptions::default());
    let building = out.building.ok_or("villa produced no building")?;
    let pack = vastu_rules::load_pack(&root.join("rules/generic.toml")).map_err(|e| {
        e.iter()
            .map(|x| x.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    let results = vastu_rules::check_building(&building, &[pack]).map_err(|e| {
        e.iter()
            .map(|x| x.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    print!("{}", vastu_rules::format_report(&results));
    let _ = fs::remove_dir_all(dir);
    Ok(())
}
