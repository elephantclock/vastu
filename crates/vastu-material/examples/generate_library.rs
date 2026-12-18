//! Run with `cargo run --release -p vastu-material --example generate_library -- [OUT_DIR]`.
use image::{RgbImage, imageops};
use serde_json::json;
use std::{env, path::PathBuf, process::ExitCode};
use vastu_material::{Error, generate_library};

fn run() -> Result<(), Error> {
    let mut args = env::args_os().skip(1);
    let root = args
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| "target/library".into());
    if args.next().is_some() {
        return Err(Error::OutputPath);
    }
    let files = generate_library(&root, 1024, 42)?;
    let mut sheet = RgbImage::new(5 * 256, (files.len() as u32 / 3).div_ceil(5) * 256);
    for (i, path) in files.into_iter().step_by(3).enumerate() {
        let img = image::open(&path).map_err(|e| Error::Png(path, e))?;
        let tile = img.thumbnail(256, 256).to_rgb8();
        imageops::replace(
            &mut sheet,
            &tile,
            (i % 5 * 256) as i64,
            (i / 5 * 256) as i64,
        );
    }
    let file = root.join("contact_sheet.png");
    sheet.save(&file).map_err(|e| Error::Png(file, e))
}

fn main() -> ExitCode {
    let error = run().err().map(|e| e.to_string());
    let ok = error.is_none();
    println!(
        "{}",
        json!({"schema_version":1,"command":"generate_library","ok":ok,"error":error})
    );
    ExitCode::from(u8::from(!ok))
}
