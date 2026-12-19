//! Builds `examples/villa/world.toml` and writes `target/ifc-smoke/villa.ifc`.
//! Run with `cargo run -p vastu-ifc --example villa_ifc [-- out.ifc]`.

use std::{fs, path::PathBuf};
use vastu_build::{BuildOptions, build, plan};
use vastu_ifc::{IfcOptions, write_ifc};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let world = root.join("examples/villa/world.toml");
    let out = std::env::args()
        .nth(1)
        .map_or_else(|| root.join("target/ifc-smoke/villa.ifc"), PathBuf::from);
    let model = vastu_schema::validate(world.to_str().unwrap(), &fs::read_to_string(&world)?)
        .map_err(|e| format!("{e:?}"))?;
    let graph = plan(&model, root.join("examples/villa"));
    let built = build(
        &graph,
        BuildOptions {
            jobs: 1,
            cache_dir: root.join("target/ifc-smoke/cache"),
            ..Default::default()
        },
    );
    let building = built
        .building
        .ok_or("the villa build produced no building model")?;
    let text = write_ifc(
        &building,
        &IfcOptions {
            file_name: "villa.ifc".into(),
            ..Default::default()
        },
    )
    .map_err(|e| format!("{}: {e}", e.code().code))?;
    if let Some(dir) = out.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(&out, &text).map_err(|e| format!("E-IFC-002: {}: {e}", out.display()))?;
    println!(
        "wrote {} ({} bytes): {} levels, {} walls, {} doors, {} windows, {} rooms, {} slabs, {} roofs, {} stairs, {} fixtures, {} devices",
        out.display(),
        text.len(),
        building.levels.len(),
        building.walls.len(),
        building.doors.len(),
        building.windows.len(),
        building.rooms.len(),
        building.slabs.len(),
        building.roofs.len(),
        building.stairs.len(),
        building.fixtures.len(),
        building.devices.len(),
    );
    Ok(())
}
