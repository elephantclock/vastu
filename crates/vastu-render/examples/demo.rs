//! Run with `cargo run -p vastu-render --example demo` to write demo.png.

mod common;

use std::path::Path;
use vastu_render::{RenderError, RenderOptions, render_to_png};

fn main() -> Result<(), RenderError> {
    let report = render_to_png(
        &common::scene(),
        "main",
        768,
        512,
        Path::new("demo.png"),
        &RenderOptions::default(),
    )?;
    eprintln!("{report:?}");
    Ok(())
}
