//! Synchronous headless previews of Z-up Vastu scenes.
//!
//! The renderer uses wgpu's native implementation directly to keep the optional
//! RenderDoc bindings out of the build. The shaders follow Karis, *Real Shading in
//! Unreal Engine 4* (SIGGRAPH 2013) and Narkowicz, *ACES Filmic Tone Mapping Curve*
//! (2016). All sampling, exposure and lighting are fixed by the scene.

#[cfg(not(target_arch = "wasm32"))]
use image::RgbaImage;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(not(target_arch = "wasm32"))]
use vastu_mesh::Scene;
#[cfg(not(target_arch = "wasm32"))]
use wgpu_core::instance::Instance;
#[cfg(not(target_arch = "wasm32"))]
use wgpu_types::{Backends, InstanceDescriptor, Limits, error::ErrorFilter};

#[cfg(not(target_arch = "wasm32"))]
mod gpu;
pub mod prepare;

/// Preview shading shared by the native and browser hosts.
pub const PREVIEW_WGSL: &str = include_str!("shaders/preview.wgsl");

/// Filesystem settings for local preview assets.
#[derive(Default, Debug, Clone)]
pub struct RenderOptions {
    /// Root for relative PNG/JPEG texture paths. Defaults to the working directory.
    pub asset_root: PathBuf,
}

/// Preview statistics. Geometry counts describe the colour pass.
#[derive(Debug, Default)]
pub struct RenderReport {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Submitted triangles including all placements.
    pub triangles_drawn: usize,
    /// Indexed draws after grouping by mesh and material.
    pub draw_calls: usize,
    /// Name reported by wgpu.
    pub gpu_adapter: String,
    /// Monotonic elapsed time through readback, in milliseconds. Excludes PNG encoding.
    pub millis: u128,
    /// Recoverable asset diagnostics in deterministic material order.
    pub warnings: Vec<String>,
}

/// Failures in scene preparation, rendering or output.
#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    /// No usable headless adapter.
    #[error("E-GPU-001 at adapter discovery: no adapter available. Enable Metal, Vulkan or DX12.")]
    NoAdapter,
    /// Malformed preview input.
    #[error("E-RENDER-001 at {0}. Correct the scene or preview parameters.")]
    Invalid(String),
    /// Driver, pipeline or readback failure.
    #[error("E-GPU-002 at preview: {0}. Check adapter limits and drivers.")]
    Gpu(String),
    /// Failed to encode or write the image.
    #[error("E-PNG at {0}: {1}. Check the output directory and permissions.")]
    Png(PathBuf, #[source] image::ImageError),
}

/// Render the named camera to tightly packed, top-to-bottom sRGB pixels.
///
/// Unreadable texture maps fall back to their material factors. Warnings go to stderr.
#[cfg(not(target_arch = "wasm32"))]
pub fn render_to_rgba(
    scene: &Scene,
    camera_id: &str,
    width: u32,
    height: u32,
    opts: &RenderOptions,
) -> Result<RgbaImage, RenderError> {
    let (image, report) = render(scene, camera_id, width, height, opts)?;
    for warning in report.warnings {
        eprintln!("{warning}");
    }
    Ok(image)
}

/// Render the named camera to a PNG and return statistics and texture warnings.
#[cfg(not(target_arch = "wasm32"))]
pub fn render_to_png(
    scene: &Scene,
    camera_id: &str,
    width: u32,
    height: u32,
    out: &Path,
    opts: &RenderOptions,
) -> Result<RenderReport, RenderError> {
    let (image, report) = render(scene, camera_id, width, height, opts)?;
    image
        .save_with_format(out, image::ImageFormat::Png)
        .map_err(|error| RenderError::Png(out.into(), error))?;
    Ok(report)
}

#[cfg(not(target_arch = "wasm32"))]
fn gpu_error(error: impl std::fmt::Display) -> RenderError {
    RenderError::Gpu(error.to_string())
}

/// Render pixels and statistics together, so callers can validate the readback
/// before encoding it. Texture warnings are retained in the report.
#[cfg(not(target_arch = "wasm32"))]
pub fn render(
    scene: &Scene,
    camera_id: &str,
    width: u32,
    height: u32,
    opts: &RenderOptions,
) -> Result<(RgbaImage, RenderReport), RenderError> {
    let start = Instant::now();
    let max_dimension = Limits::default().max_texture_dimension_2d;
    if width.min(height) == 0 || width.max(height) > max_dimension {
        return Err(RenderError::Invalid(format!(
            "resolution {width}x{height} outside 1..={max_dimension} pixels per axis"
        )));
    }

    let aspect = f64::from(width) / f64::from(height);
    let prepared = prepare::prepare(scene, camera_id, aspect)?;
    let instance = Instance::new(
        "vastu",
        InstanceDescriptor::new_without_display_handle(),
        None,
    );
    let adapter = instance
        .request_adapter(&Default::default(), Backends::PRIMARY)
        .map_err(|_| RenderError::NoAdapter)?;
    let (device, queue) = adapter
        .request_device(&Default::default())
        .map_err(gpu_error)?;
    let mut report = RenderReport {
        width,
        height,
        gpu_adapter: adapter.get_info().name,
        triangles_drawn: scene.triangle_count(),
        ..Default::default()
    };

    // Native wgpu reports most resource and encoder failures through nested error scopes.
    let filters = [
        ErrorFilter::Internal,
        ErrorFilter::OutOfMemory,
        ErrorFilter::Validation,
    ];
    let mut scopes = filters.map(|filter| device.push_error_scope_with_index(filter));
    let result = gpu::draw(&queue, prepared, &opts.asset_root, &mut report);
    scopes.reverse();
    let errors = scopes.map(|index| device.pop_error_scope_checked(index));
    if let Some(error) = errors.into_iter().flatten().next() {
        return Err(gpu_error(error));
    }

    report.millis = start.elapsed().as_millis();
    Ok((result?, report))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn rgba_rejects_missing_camera_before_initializing_wgpu() {
        let scene = Scene::default();
        let error =
            render_to_rgba(&scene, "absent", 256, 256, &RenderOptions::default()).unwrap_err();
        assert!(matches!(error, RenderError::Invalid(_)));
        assert!(error.to_string().contains("camera 'absent'"));
    }

    #[test]
    fn png_rejects_invalid_resolution_before_writing() {
        let scene = Scene::default();
        let options = RenderOptions::default();
        let path = Path::new("unused.png");
        for (width, height) in [(0, 256), (256, 0), (u32::MAX, 1), (1, u32::MAX)] {
            let error = render_to_png(&scene, "main", width, height, path, &options).unwrap_err();
            assert!(matches!(error, RenderError::Invalid(_)));
            assert!(error.to_string().contains("resolution"));
        }
    }
}
