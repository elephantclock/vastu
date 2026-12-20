use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use serde_json::Number;

use crate::{CheckResult, Error, Result};

/// Comparison of two equal-sized RGBA images.
#[derive(Debug, Serialize)]
pub struct ImageDiff {
    /// Mean structural similarity on luma, in [-1, 1].
    pub ssim: f64,
    /// Mean absolute difference over all RGBA channels, normalized to [0, 1].
    pub mean_abs: f64,
    /// Largest absolute channel difference, normalized to [0, 1].
    pub max_abs: f64,
    /// Fraction of pixels with at least one channel differing by more than 8/255.
    pub diff_fraction: f64,
    /// Opaque red intensity encodes each pixel's maximum channel difference.
    #[serde(skip)]
    pub heatmap: RgbaImage,
}

/// Compare named previews with approved PNGs.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageCheck {
    /// Camera ids in report order.
    pub cameras: Vec<String>,
    /// Reference directory containing `<camera>.png`, resolved by the caller.
    pub refs: PathBuf,
    /// Largest permitted value of 1 − SSIM.
    pub max_diff: f64,
}

fn luma([red, green, blue, _]: [u8; 4]) -> f64 {
    0.2126 * red as f64 + 0.7152 * green as f64 + 0.0722 * blue as f64
}

#[derive(Default)]
struct Window {
    weight: f64,
    x: f64,
    y: f64,
    xx: f64,
    yy: f64,
    xy: f64,
}

impl Window {
    fn add(&mut self, x: f64, y: f64, weight: f64) {
        self.weight += weight;
        self.x += weight * x;
        self.y += weight * y;
        self.xx += weight * (x * x);
        self.yy += weight * (y * y);
        self.xy += weight * (x * y);
    }

    fn ssim(&self) -> f64 {
        let x = self.x / self.weight;
        let y = self.y / self.weight;
        let variance_x = self.xx / self.weight - x * x;
        let variance_y = self.yy / self.weight - y * y;
        let covariance = self.xy / self.weight - x * y;
        let c1 = (0.01_f64 * 255.0).powi(2);
        let c2 = (0.03_f64 * 255.0).powi(2);
        let luminance = (2.0 * x * y + c1) / (x * x + y * y + c1);
        let structure = (2.0 * covariance + c2) / (variance_x + variance_y + c2);
        luminance * structure
    }
}

/// Wang et al., "Image Quality Assessment: From Error Visibility to Structural Similarity" (2004).
/// Average SSIM over nonoverlapping 8×8 Rec.709 luma tiles with Gaussian weights
/// (σ = 1.5 pixels). Partial edge tiles are clipped and their weights renormalized.
/// Alpha contributes to the absolute error statistics and heatmap only.
pub fn image_diff(a: &RgbaImage, b: &RgbaImage) -> Result<ImageDiff> {
    let (width, height) = a.dimensions();
    if (width, height) != b.dimensions() || width == 0 || height == 0 {
        return Err(Error::Dimensions(a.dimensions(), b.dimensions()));
    }

    let mut heatmap = RgbaImage::new(width, height);
    let mut absolute_sum = 0u64;
    let mut peak = 0u8;
    let mut changed = 0u64;
    let mut score = 0.0;
    let weights: [f64; 8] = std::array::from_fn(|i| {
        let distance = (i as f64 - 3.5) / 1.5;
        vastu_math::exp(-0.5 * distance * distance)
    });
    for top in (0..height).step_by(8) {
        for left in (0..width).step_by(8) {
            let mut window = Window::default();
            for y in top..height.min(top.saturating_add(8)) {
                for x in left..width.min(left.saturating_add(8)) {
                    let first = a[(x, y)].0;
                    let second = b[(x, y)].0;
                    let mut error = 0;
                    for (u, v) in first.into_iter().zip(second) {
                        let diff = u.abs_diff(v);
                        error = error.max(diff);
                        absolute_sum += u64::from(diff);
                    }
                    peak = peak.max(error);
                    changed += u64::from(error > 8);
                    heatmap[(x, y)] = Rgba([error, 0, 0, 255]);
                    let weight = weights[(y - top) as usize] * weights[(x - left) as usize];
                    window.add(luma(first), luma(second), weight);
                }
            }
            score += window.ssim();
        }
    }
    let pixels = width as f64 * height as f64;
    let windows = width.div_ceil(8) as f64 * height.div_ceil(8) as f64;
    Ok(ImageDiff {
        ssim: (score / windows).clamp(-1.0, 1.0),
        mean_abs: absolute_sum as f64 / (4.0 * 255.0 * pixels),
        max_abs: peak as f64 / 255.0,
        diff_fraction: changed as f64 / pixels,
        heatmap,
    })
}

fn load(path: &Path, reference: bool) -> Result<RgbaImage> {
    match image::open(path) {
        Ok(image) => Ok(image.into_rgba8()),
        Err(image::ImageError::IoError(e))
            if reference && e.kind() == std::io::ErrorKind::NotFound =>
        {
            Err(Error::Missing(path.into()))
        }
        Err(error) => Err(Error::Image(format!(
            "{}: {error}. Supply a readable PNG.",
            path.display()
        ))),
    }
}

impl ImageCheck {
    /// Return 1 − SSIM for the named camera and its rendered preview.
    pub fn diff_score(&self, camera: &str, rendered: &BTreeMap<String, PathBuf>) -> Result<f64> {
        if camera.is_empty() || camera.contains(['/', '\\', ':']) {
            return Err(Error::Image(format!("use a camera name, got {camera:?}")));
        }
        let reference = load(&self.refs.join(format!("{camera}.png")), true)?;
        let path = rendered
            .get(camera)
            .ok_or_else(|| Error::Image(format!("render preview for {camera}")))?;
        Ok(1.0 - image_diff(&reference, &load(path, false)?)?.ssim)
    }

    pub(crate) fn evaluate(
        &self,
        rendered: &BTreeMap<String, PathBuf>,
        rows: &mut Vec<CheckResult>,
    ) {
        if self.cameras.is_empty() {
            let mut row = CheckResult::new("image", "cameras");
            row.fail(
                "E-IMAGE-004",
                None,
                "Specify at least one preview camera.".into(),
            );
            rows.push(row);
        }
        for camera in &self.cameras {
            let mut row = CheckResult::new("image", camera);
            row.limit = Number::from_f64(self.max_diff);
            if !self.max_diff.is_finite() || self.max_diff < 0.0 {
                row.fail(
                    "E-IMAGE-003",
                    None,
                    "Use a finite nonnegative max_diff.".into(),
                );
            } else {
                match self.diff_score(camera, rendered) {
                    Ok(score) => {
                        row.value = Number::from_f64(score);
                        if score > self.max_diff {
                            row.fail("E-IMAGE-003", None, format!(
                                "Image difference {score} exceeds limit {} by {}. Inspect the preview and heatmap.",
                                self.max_diff, score - self.max_diff
                            ));
                        }
                    }
                    Err(error) => row.error(error, None),
                }
            }
            rows.push(row);
        }
    }
}
