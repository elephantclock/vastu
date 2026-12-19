//! Builds examples/villa/world.toml and writes target/boq-smoke/villa.csv and villa.xlsx.
use std::{fs, path::Path};
use vastu_build::{BuildOptions, build, plan};

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let file = root.join("examples/villa/world.toml");
    let model = vastu_schema::validate(file.to_str().unwrap(), &fs::read_to_string(&file).unwrap())
        .expect("villa validates");
    let graph = plan(&model, std::env::temp_dir().join("vastu-boq-villa"));
    let out = build(&graph, BuildOptions::default());
    let b = out.building.expect("villa has a building");
    let boq = vastu_boq::quantities(&b);
    let dir = root.join("target/boq-smoke");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("villa.csv"), vastu_boq::to_csv(&boq)).unwrap();
    fs::write(dir.join("villa.xlsx"), vastu_boq::to_xlsx(&boq)).unwrap();
    println!("{} items -> {}", boq.items.len(), dir.display());
}
