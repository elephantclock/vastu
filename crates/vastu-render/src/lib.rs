#![allow(clippy::disallowed_methods)] // preview rasteriser and GPU path: never part of a build output hash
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
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Instant;
#[cfg(not(target_arch = "wasm32"))]
use vastu_mesh::Scene;
#[cfg(not(target_arch = "wasm32"))]
use wgpu_core::{
    device::{Device, queue::Queue},
    instance::Instance,
    resource::ParentDevice,
};
#[cfg(not(target_arch = "wasm32"))]
use wgpu_types::{Backends, InstanceDescriptor, Limits, error::ErrorFilter};

#[cfg(not(target_arch = "wasm32"))]
pub mod cpu;
#[cfg(not(target_arch = "wasm32"))]
mod gpu;
pub mod prepare;
pub mod reveal;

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
    /// Name reported by wgpu, or an empty string for a CPU render.
    pub gpu_adapter: String,
    /// Monotonic elapsed time through pixel generation, in milliseconds. Excludes PNG encoding.
    pub millis: u128,
    /// Recoverable asset diagnostics in deterministic material order.
    pub warnings: Vec<String>,
}

/// Failures in scene preparation, rendering or output.
#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    /// No usable headless adapter.
    #[error(
        "E-GPU-001 at adapter discovery: no adapter available. For preview, use --backend cpu or enable Metal, Vulkan or DX12."
    )]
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

#[cfg(not(target_arch = "wasm32"))]
fn load_map(root: &Path, file: Option<&str>, warnings: &mut Vec<String>) -> Option<RgbaImage> {
    let path = root.join(file?);
    match image::open(&path) {
        Ok(image) => Some(image.into_rgba8()),
        Err(error) => {
            warnings.push(format!(
                "W-TEXTURE at {}: {error}. Using factor only. Check file and encoding.",
                path.display()
            ));
            None
        }
    }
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
    validate_resolution(width, height)?;
    let aspect = f64::from(width) / f64::from(height);
    let prepare::PreparedScene { frame, geometry } = prepare::prepare(scene, camera_id, aspect)?;
    let (queue, mut report) = headless(width, height)?;
    let result = scoped(queue.device(), || {
        let tiles = 1 + u32::from(frame.focused_caster().is_some());
        gpu::DrawScene::new(&queue, geometry, &opts.asset_root, tiles, &mut report).draw(
            &queue,
            frame,
            None,
            &mut report,
        )
    })?;
    report.millis = start.elapsed().as_millis();
    Ok((result, report))
}

/// A headless session that reuses the adapter, pipelines, textures and mesh buffers
/// across frames. Every frame is a pure rendering of its supplied presentation.
#[cfg(not(target_arch = "wasm32"))]
pub struct SequenceRenderer<'a> {
    scene: &'a Scene,
    bounds: vastu_mesh::Aabb,
    horizon: prepare::Horizon,
    reveals: reveal::RevealGeometry,
    queue: Arc<Queue>,
    draws: gpu::DrawScene<'a>,
    report: RenderReport,
}

#[cfg(not(target_arch = "wasm32"))]
impl<'a> SequenceRenderer<'a> {
    /// Prepare a scene once for deterministic rendering at a fixed resolution.
    pub fn new(
        scene: &'a Scene,
        width: u32,
        height: u32,
        opts: &RenderOptions,
    ) -> Result<Self, RenderError> {
        validate_resolution(width, height)?;
        let geometry = prepare::geometry(scene)?;
        let horizon = prepare::Horizon::from_scene(scene)?;
        let (queue, mut report) = headless(width, height)?;
        let draws = scoped(queue.device(), || {
            Ok(gpu::DrawScene::new(
                &queue,
                geometry,
                &opts.asset_root,
                2,
                &mut report,
            ))
        })?;
        Ok(Self {
            scene,
            bounds: scene.bounds(),
            horizon,
            reveals: reveal::RevealGeometry::new(scene),
            queue,
            draws,
            report,
        })
    }

    /// Adapter, dimensions and texture warnings, with statistics from the latest frame.
    pub fn report(&self) -> &RenderReport {
        &self.report
    }

    /// Render the given camera, light and reveal state to sRGB pixels.
    pub fn render(
        &mut self,
        presentation: &reveal::Presentation,
    ) -> Result<RgbaImage, RenderError> {
        let start = Instant::now();
        let aspect = f64::from(self.report.width) / f64::from(self.report.height);
        let bounds = presentation.scene_bounds.unwrap_or(self.bounds);
        let mut frame = prepare::frame(&presentation.look, bounds, &presentation.camera, aspect)?;
        frame.set_shadow_focus(frame.shadow_focus(bounds, &presentation.camera));
        frame.set_replay_horizon(self.horizon, presentation);
        let placements = self.reveals.placements(self.scene, presentation)?;
        let image = scoped(self.queue.device(), || {
            self.draws
                .draw(&self.queue, frame, Some(&placements), &mut self.report)
        })?;
        self.report.millis = start.elapsed().as_millis();
        Ok(image)
    }

    /// Render and encode one frame at the supplied PNG path.
    pub fn render_to_png(
        &mut self,
        presentation: &reveal::Presentation,
        out: &Path,
    ) -> Result<(), RenderError> {
        self.render(presentation)?
            .save_with_format(out, image::ImageFormat::Png)
            .map_err(|error| RenderError::Png(out.into(), error))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn validate_resolution(width: u32, height: u32) -> Result<(), RenderError> {
    let max_dimension = Limits::default().max_texture_dimension_2d;
    if width.min(height) == 0 || width.max(height) > max_dimension {
        return Err(RenderError::Invalid(format!(
            "resolution {width}x{height} outside 1..={max_dimension} pixels per axis"
        )));
    }
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn headless(width: u32, height: u32) -> Result<(Arc<Queue>, RenderReport), RenderError> {
    let instance = Instance::new(
        "vastu",
        InstanceDescriptor::new_without_display_handle(),
        None,
    );
    let adapter = instance
        .request_adapter(&Default::default(), Backends::PRIMARY)
        .map_err(|_| RenderError::NoAdapter)?;
    let (_, queue) = adapter
        .request_device(&Default::default())
        .map_err(gpu_error)?;
    let report = RenderReport {
        width,
        height,
        gpu_adapter: adapter.get_info().name,
        ..Default::default()
    };
    Ok((queue, report))
}

#[cfg(not(target_arch = "wasm32"))]
fn scoped<T>(
    device: &Device,
    draw: impl FnOnce() -> Result<T, RenderError>,
) -> Result<T, RenderError> {
    // Native wgpu reports most resource and encoder failures through nested error scopes.
    let filters = [
        ErrorFilter::Internal,
        ErrorFilter::OutOfMemory,
        ErrorFilter::Validation,
    ];
    let mut scopes = filters.map(|filter| device.push_error_scope_with_index(filter));
    let result = draw();
    scopes.reverse();
    let errors = scopes.map(|index| device.pop_error_scope_checked(index));
    if let Some(error) = errors.into_iter().flatten().next() {
        return Err(gpu_error(error));
    }
    result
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
