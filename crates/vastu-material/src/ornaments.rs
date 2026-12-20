use crate::Error;
use image::{GenericImageView, GrayImage, Luma, Pixel, Rgb, RgbImage, RgbaImage, imageops};
use std::{f32::consts::TAU, fs, path::Path};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Transform};

/// Worst axis ratio of mean absolute wrap difference to interior neighbour
/// difference (8-bit channels). Near 1 is typical, larger indicates a seam.
/// A constant axis has no seam and contributes zero.
pub fn make_tileable_check<I: GenericImageView>(img: &I) -> Result<f64, Error>
where
    I::Pixel: Pixel<Subpixel = u8>,
{
    let (w, h) = img.dimensions();
    if w < 2 || h < 2 {
        return Err(Error::SmallTile);
    }
    let ratio = |horizontal, n, lines| {
        let mut sums = [0u64; 2];
        for j in 0..lines {
            let at = |i| {
                let (x, y) = if horizontal { (i, j) } else { (j, i) };
                img.get_pixel(x, y)
            };
            let mut prev = at(n - 1);
            for i in 0..n {
                let p = at(i);
                for (&a, &b) in p.channels().iter().zip(prev.channels()) {
                    sums[usize::from(i == 0)] += u64::from(a.abs_diff(b));
                }
                prev = p;
            }
        }
        sums[1] as f64 * f64::from(n - 1) / sums[0].max(1) as f64
    };
    Ok(ratio(true, w, h).max(ratio(false, h, w)))
}

// Two interlocking scales of octagrams, each the union of two squares.
fn jali() -> GrayImage {
    GrayImage::from_fn(1024, 1024, |x, y| {
        let distance = |offset: u32, radius| {
            let fold = |v| ((v + offset) % 128) as f32 - 63.5;
            let (a, b) = (fold(x).abs(), fold(y).abs());
            a.max(b).min((a + b) * std::f32::consts::FRAC_1_SQRT_2) - radius
        };
        let edge = distance(24, 35.).min(distance(88, 14.));
        Luma([((edge + 0.5) * 255.) as u8])
    })
}

fn floral() -> RgbaImage {
    let mut canvas = Pixmap::new(2048, 2048).unwrap();
    canvas.fill(Color::from_rgba8(249, 246, 235, 255));
    let mut fill = |path: PathBuilder, [r, g, b]: [u8; 3], transform| {
        let mut paint = Paint::default();
        paint.set_color_rgba8(r, g, b, 255);
        canvas.fill_path(
            &path.finish().unwrap(),
            &paint,
            FillRule::Winding,
            transform,
            None,
        );
    };
    let jade = [22, 91, 72];
    let carnelian = [172, 36, 34];
    let lapis = [30, 66, 129];
    // Draw a half vine twice, reflected about the central stalk.
    for side in [-1., 1.] {
        let mirror = Transform::from_row(side, 0., 0., 1., 1024., 0.);
        let mut stems = PathBuilder::new();
        stems.move_to(-18., 1880.);
        stems.line_to(-18., 320.);
        stems.line_to(18., 320.);
        stems.line_to(18., 1880.);
        for (y, x, top) in [(1800., 650., 1220.), (1350., 520., 650.)] {
            stems.move_to(0., y);
            stems.cubic_to(190., y - 390., x + 90., y - 100., x, top);
            stems.cubic_to(x + 155., y - 80., 230., y - 335., 0., y + 65.);
        }
        fill(stems, jade, mirror);
        for (x, y, angle, len) in [
            (0., 1810., -14., 540.),
            (0., 1610., -64., 460.),
            (0., 1200., -65., 455.),
            (0., 850., -52., 412.),
            (320., 1110., -68., 245.),
            (398., 1560., -70., 248.),
            (590., 1450., -18., 345.),
        ] {
            let (s, c) = vastu_math::sin_cos(f32::to_radians(angle));
            let leaf = Transform::from_row(side * c, s, -side * s, c, 1024. + side * x, y);
            for (width, color) in [(0.4, jade), (0.19, [85, 147, 105])] {
                let mut p = PathBuilder::new();
                p.move_to(0., 0.);
                p.cubic_to(len * 0.4, -len * width, len * 0.7, 0., len, 0.);
                let w = len * width;
                p.cubic_to(len * 0.7, w * 0.65, len * 0.3, w * 0.6, 0., 0.);
                fill(p, color, leaf);
            }
        }
    }
    for (x, y, r, color) in [
        (1024., 350., 308., carnelian),
        (504., 650., 220., lapis),
        (1544., 650., 220., lapis),
        (374., 1220., 208., carnelian),
        (1674., 1220., 208., carnelian),
    ] {
        for i in 0..8 {
            let (s, c) = vastu_math::sin_cos(TAU * i as f32 / 8.);
            let petal = Transform::from_row(c, s, -s, c, x, y);
            for (size, stone) in [(r, color), (r * 0.68, [233, 125, 51])] {
                let mut p = PathBuilder::new();
                p.move_to(0., 0.);
                p.cubic_to(-size * 0.39, -size * 0.68, -size * 0.28, -size, 0., -size);
                p.cubic_to(size * 0.28, -size, size * 0.39, -size * 0.68, 0., 0.);
                fill(p, stone, petal);
            }
        }
        for (radius, stone) in [(r * 0.25, jade), (r * 0.17, [246, 189, 64])] {
            let mut p = PathBuilder::new();
            p.push_circle(x, y, radius);
            fill(p, stone, Transform::identity());
        }
    }
    RgbaImage::from_raw(2048, 2048, canvas.take()).unwrap()
}

pub(super) fn normal(x: f32, y: f32) -> Rgb<u8> {
    let scale = 127.5 / (x * x + y * y + 1.).sqrt();
    Rgb([x, y, 1.].map(|v| (127.5 + v * scale).round() as u8))
}

fn ripples(x: u32, y: u32) -> Rgb<u8> {
    let (mut dx, mut dy) = (0., 0.);
    // Analytic slopes of sine waves with integer cycles across each tile.
    for (u, v, a) in [
        (3., 11., 0.012),
        (-7., 17., 0.007),
        (12., 5., 0.006),
        (17., 31., 0.003),
        (-23., 43., 0.002),
    ] {
        let phase = (u * x as f32 + v * y as f32).rem_euclid(1024.);
        let slope = a * vastu_math::cos(TAU * phase / 1024.);
        dx += u * slope;
        dy += v * slope;
    }
    normal(-dx, dy)
}

/// Create the output directory and write five PNG maps. Tangent normals use
/// OpenGL +Y (up, opposite the image row direction).
pub fn generate_ornaments(out_dir: impl AsRef<Path>) -> Result<(), Error> {
    let dir = out_dir.as_ref();
    if dir.as_os_str().is_empty() {
        return Err(Error::OutputPath);
    }
    fs::create_dir_all(dir).map_err(|e| Error::Io(dir.into(), e))?;
    let mut inlay = floral();
    // Stone chroma controls carving depth, before adding surface veins.
    let relief = GrayImage::from_fn(1024, 1024, |x, y| {
        let [r, g, b, _] = inlay.get_pixel(x * 2, y * 2).0;
        Luma([r.max(g).max(b) - r.min(g).min(b)])
    });
    // Warped, fine calcite veins across the marble and polished stones.
    for (x, y, pixel) in inlay.enumerate_pixels_mut() {
        let (u, v) = (x as f32 / 69., y as f32 / 97.);
        let phase = u + v + vastu_math::sin(u - v + vastu_math::sin(u * 3. + v) * 0.3);
        let vein = vastu_math::cos(phase + 0.05 * vastu_math::sin(u * 8. - v * 12.)).abs();
        let shade = (3. * vastu_math::sin(phase * 0.7) + 4. + 14. / (1. + 70. * vein)) as u8;
        for c in &mut pixel.0[..3] {
            *c = c.saturating_sub(shade);
        }
    }
    let height = imageops::fast_blur(&relief, 3.5);
    let h = |x, y| f32::from(height.get_pixel(x, y)[0]) / 32.;
    let carved = RgbImage::from_fn(1024, 1024, |x, y| {
        // Central differences with a flat border.
        normal(
            h(x.saturating_sub(1), y) - h((x + 1).min(1023), y),
            h(x, (y + 1).min(1023)) - h(x, y.saturating_sub(1)),
        )
    });
    use image::DynamicImage as Image;
    for (name, img) in [
        ("jali_mask.png", Image::from(jali())),
        ("pietra_dura.png", Image::from(inlay)),
        ("carved_relief_height.png", Image::from(height)),
        ("carved_relief_normal.png", Image::from(carved)),
        (
            "water_ripple_normal.png",
            Image::from(RgbImage::from_fn(1024, 1024, ripples)),
        ),
    ] {
        let file = dir.join(name);
        img.save(&file).map_err(|e| Error::Png(file, e))?;
    }
    Ok(())
}
