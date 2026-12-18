/// Assemble the preview lighting and the browser-specific entry points.
pub(crate) fn source() -> String {
    format!(
        "{}\n{}",
        vastu_render::PREVIEW_WGSL,
        include_str!("browser.wgsl")
    )
}
