use std::{env, fs, path::PathBuf};

fn main() -> std::io::Result<()> {
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        return Ok(());
    }
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo sets OUT_DIR"));
    for name in ["viewer.js", "viewer_bg.wasm.gz"] {
        let input = format!("web/pkg/{name}");
        println!("cargo:rerun-if-changed={input}");
        let bytes = match fs::read(&input) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(e),
        };
        fs::write(output.join(name), bytes)?;
    }
    Ok(())
}
