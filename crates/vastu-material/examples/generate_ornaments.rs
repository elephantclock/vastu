//! Run with `cargo run -p vastu-material --example generate_ornaments -- OUT_DIR`.
use serde_json::json;
use std::{env, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let result = match args.as_slice() {
        [dir] => vastu_material::generate_ornaments(dir),
        _ => Err(vastu_material::Error::OutputPath),
    };
    let error = result.err().map(|e| e.to_string());
    let ok = error.is_none();
    println!(
        "{}",
        json!({"schema_version":1,"command":"generate_ornaments","ok":ok,"error":error})
    );
    ExitCode::from(u8::from(!ok))
}
