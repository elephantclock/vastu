//! Periodic material synthesis. Coordinates are fractions of one physical repeat.
use crate::{Error, library, ornaments::normal};
use image::{Pixel, RgbaImage};
use std::{
    f32::consts::TAU,
    fs,
    path::{Path, PathBuf},
};
use vastu_mesh::Material;

#[cfg(test)]
mod tests;

/// One square repeat of a library material, with all maps registered.
#[derive(Debug, PartialEq)]
pub struct TextureSet {
    /// Opaque sRGB. Opacity stays in the material factor.
    pub basecolor: RgbaImage,
    /// Linear tangent-space XYZ encoded from [-1, 1] to [0, 255].
    /// OpenGL +Y points up, opposite increasing image rows. Alpha is 255.
    pub normal: RgbaImage,
    /// Linear roughness in R, 0 smooth to 255 rough. G mirrors R for glTF
    /// metallic-roughness export, B preserves the metallic factor, A is opaque.
    pub roughness: RgbaImage,
}

/// SplitMix64 mixing function (Steele, Lea & Flood, "Fast Splittable
/// Pseudorandom Number Generators", OOPSLA 2014).
fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

fn unit(bits: u64) -> f32 {
    (bits & 0xffffff) as f32 / 16777216.
}

#[derive(Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
    seed: u64,
}

impl Point {
    fn hash(self, x: i32, y: i32, nx: i32, ny: i32) -> u64 {
        let key = ((x.rem_euclid(nx) as u64) << 32) | y.rem_euclid(ny) as u64;
        mix(self.seed ^ key)
    }

    /// Interpolate lattice contributions with the quintic interpolant from
    /// Perlin, "Improving Noise", SIGGRAPH 2002. Only lattice indices wrap.
    fn lattice(self, nx: i32, ny: i32, contribution: impl Fn(u64, f32, f32) -> f32) -> f32 {
        // Keep the wrap off the lattice, where all value derivatives vanish
        // together and quantized normals can flip sign along an entire row.
        let (x, y) = (self.x * nx as f32 + 0.24, self.y * ny as f32 + 0.76);
        let (i, j) = (x.floor() as i32, y.floor() as i32);
        let (u, v) = (x - i as f32, y - j as f32);
        let corner = |a, b| {
            let h = self.hash(i + a, j + b, nx, ny);
            contribution(h, u - a as f32, v - b as f32)
        };
        let fade = |t: f32| t * t * t * (t * (6. * t - 15.) + 10.);
        let row = |b| corner(0, b) * (1. - fade(u)) + corner(1, b) * fade(u);
        row(0) * (1. - fade(v)) + row(1) * fade(v)
    }

    fn value(self, nx: i32, ny: i32) -> f32 {
        self.lattice(nx, ny, |h, _, _| 2. * unit(h) - 1.)
    }

    fn gradient(self, nx: i32, ny: i32) -> f32 {
        self.lattice(nx, ny, |h, dx, dy| {
            let gx = if h & 1 == 0 { dx } else { -dx };
            let gy = if h & 2 == 0 { dy } else { -dy };
            match h & 12 {
                0 => gx * 1.4,
                4 => gy * 1.4,
                _ => gx + gy,
            }
        })
    }

    /// Three octaves, doubling frequency and halving amplitude.
    fn octaves(self, nx: i32, ny: i32, shape: impl Fn(f32) -> f32) -> f32 {
        let octave = |k| shape(self.gradient(nx * k, ny * k));
        (octave(1) + 0.5 * octave(2) + 0.25 * octave(4)) / 1.75
    }

    fn fbm(self, nx: i32, ny: i32) -> f32 {
        self.octaves(nx, ny, |n| n)
    }

    /// Fold each octave around its zero contours before summing.
    fn ridged_fbm(self, nx: i32, ny: i32) -> f32 {
        self.octaves(nx, ny, |n| 1. - n.abs())
    }

    fn warp(self, amplitude: f32) -> Self {
        Self {
            x: self.x + amplitude * self.fbm(4, 5),
            y: self.y + amplitude * self.fbm(5, 3),
            ..self
        }
    }

    /// Worley, "A Cellular Texture Basis Function", SIGGRAPH 1996.
    /// One feature per cell. Two rings suffice for both F1 and F2.
    fn cellular(self, n: i32) -> (f32, f32) {
        let (x, y) = (self.x * n as f32, self.y * n as f32);
        let (i, j) = (x.floor() as i32, y.floor() as i32);
        let (mut first, mut second) = (f32::INFINITY, f32::INFINITY);
        for b in j - 2..=j + 2 {
            for a in i - 2..=i + 2 {
                let h = self.hash(a, b, n, n);
                let dx = a as f32 - x + unit(h);
                let dy = b as f32 - y + unit(h >> 32);
                let d = dx * dx + dy * dy;
                second = second.min(d.max(first));
                first = first.min(d);
            }
        }
        (first.sqrt(), second.sqrt() - first.sqrt())
    }
}

// Offsets in sRGB and linear roughness, plus physical relief in millimetres.
struct Sample {
    tint: [f32; 3],
    rough: f32,
    mm: f32,
}

fn sample(tone: f32, warmth: f32, rough: f32, mm: f32) -> Sample {
    Sample {
        tint: [tone + warmth, tone, tone - warmth],
        rough,
        mm,
    }
}

fn masonry(p: Point, name: &str, metres: f32, pixel: f32, grain: f32) -> Sample {
    let mut tone = 0.045 * grain;
    let mut mm = 0.35 * grain;
    let paving = name == "paving_red";
    if name != "path_tiles" {
        let q = Point {
            y: p.y + 0.018 * p.fbm(3, 4),
            ..p
        };
        let beds = q.fbm(4, 24) + 0.35 * q.value(8, 110);
        tone += 0.09 * beds - 0.5 * (-grain - 0.68).max(0.);
        mm += 0.45 * beds;
    }
    if name == "red_sandstone" {
        return sample(tone, tone * 0.2, -tone, mm);
    }

    // Stagger 500 × 250 mm pavers, or lay 300 mm square path tiles.
    let (nx, ny) = if paving { (4, 8) } else { (4, 4) };
    let y = p.y * ny as f32 + 0.5;
    let row = y.floor() as i32;
    let x = p.x * nx as f32 + 0.25 + if paving { 0.5 * (row % 2) as f32 } else { 0. };
    let tint = unit(p.hash(x.floor() as i32, row, nx, ny)) - 0.5;
    let edge = |t: f32| (t - t.round()).abs();
    let distance = metres * (edge(x) / nx as f32).min(edge(y) / ny as f32);
    let width = 0.007 + pixel * 0.5;
    let joint = ((width - distance) / (width * 0.65)).clamp(0., 1.);
    tone += 0.12 * tint * (1. - joint) - 0.15 * joint;
    sample(
        tone,
        -0.03 * joint,
        0.14 * joint - 0.04 * grain,
        mm - 4. * joint,
    )
}

fn water(p: Point) -> Sample {
    let wave = |x: f32, y: f32, shift: u32| {
        vastu_math::sin(TAU * (p.x * x + p.y * y + unit(p.seed >> shift)))
    };
    let h = 5. * wave(4., 13., 0) + 2.4 * wave(-7., 19., 16) + 1.5 * wave(13., 31., 32);
    sample(0.0009 * h, 0., 0.002 * h, h)
}

fn ground(p: Point, cells: i32, sand: bool, cloud: f32, grain: f32) -> Sample {
    let (d, gap) = p.cellular(cells);
    let pebble = (1. - 4. * d).max(0.) * (6. * gap).min(1.);
    let ripple = if sand {
        vastu_math::sin(TAU * (3. * p.x + 28. * p.y + 0.52 * cloud))
    } else {
        0.
    };
    let tone = 0.12 * cloud + 0.06 * grain + 0.03 * ripple - 0.14 * pebble;
    sample(
        tone,
        0.025 * cloud,
        -0.06 * grain - 0.16 * pebble,
        0.75 * grain + 2. * ripple + 7. * pebble,
    )
}

fn surface(name: &str, p: Point, metres: f32, pixel: f32) -> Sample {
    if name == "water" {
        return water(p);
    }
    let count = |per_m: f32| (per_m * metres).round() as i32;
    let fine = count(110.).min((0.48 * metres / pixel) as i32);
    let grain = p.value(fine, fine);
    let cloud = p.fbm(5, 5);
    match name {
        "white_marble" | "marble_dome" | "marble_floor" => {
            let q = p.warp(0.16);
            let ridge = q.ridged_fbm(count(2.), count(0.7));
            let vein = ridge.powi(18);
            let honey = 0.5 + 0.5 * p.value(3, 3);
            let tone = 0.075 * cloud - 0.24 * vein + 0.009 * grain;
            sample(tone, 0.095 * honey * vein, -tone * 0.6, tone * 0.9)
        }
        "paving_red" | "red_sandstone" | "path_tiles" => masonry(p, name, metres, pixel, grain),
        "tiles_floor" => masonry(p, "path_tiles", metres, pixel, grain),
        "render" => sample(
            0.02 * cloud + 0.06 * grain,
            0.005 * cloud,
            0.08 * grain,
            0.85 * grain,
        ),
        "porcelain_white" => sample(
            0.012 * cloud + 0.003 * grain,
            0.,
            0.012 * grain,
            0.035 * grain,
        ),
        "lawn" | "terrain_grass" => {
            let q = p.warp(0.036);
            let blades = q.fbm(count(54.), count(9.));
            let tone = 0.22 * blades + 0.16 * cloud + 0.035 * grain;
            sample(tone, 0.11 * cloud, -0.32 * tone, 6. * blades + 0.6 * grain)
        }
        "terrain_dry" | "terrain_sand" => {
            ground(p, count(12.), name == "terrain_sand", cloud, grain)
        }
        "bark" => {
            let cracks = p.warp(0.042).ridged_fbm(23, 4).powi(5);
            let tone = 0.07 * grain + 0.12 * cloud - 0.32 * cracks;
            sample(tone, 0.024 * cloud, -0.4 * tone, grain - 6. * cracks)
        }
        key if key.starts_with("foliage_") => {
            let q = p.warp(0.045);
            let (_, edge) = q.cellular(count(18.));
            let leaves = q.fbm(count(18.), count(11.)) + 0.38 * edge.min(0.6);
            let tone = 0.32 * leaves + 0.18 * cloud + 0.03 * grain;
            sample(tone, 0.07 * leaves, -0.5 * tone, 6. * leaves + 0.5 * grain)
        }
        "wood" | "wood_door" => {
            let q = p.warp(0.042);
            let radius =
                (vastu_math::cos(TAU * q.x) + 0.14 * vastu_math::cos(TAU * q.y) + 1.17).sqrt();
            let rings = vastu_math::sin(TAU * radius * 14.);
            let fibres = p.value(145, 7);
            let tone = 0.045 * rings + 0.06 * fibres + 0.1 * cloud;
            sample(tone, 0.02 * rings, -tone, 0.25 * rings + 0.4 * fibres)
        }
        "gold" | "aluminium" => {
            let brush = p.warp(0.006).value(7, 144) + 0.28 * grain;
            sample(0.024 * brush, 0., 0.075 * brush, 0.04 * brush)
        }
        "glass" => {
            let haze = cloud + 0.07 * grain;
            sample(0.015 * haze, 0., 0.018 * haze, 0.35 * haze)
        }
        // Fine plaster and neutral mineral fallback.
        _ => sample(
            0.046 * cloud + 0.034 * grain,
            0.,
            0.07 * grain,
            0.55 * grain,
        ),
    }
}

/// IEC 61966-2-1 sRGB transfer function.
fn srgb(linear: f32) -> f32 {
    if linear <= 0.0031308 {
        12.92 * linear
    } else {
        1.055 * vastu_math::powf(linear, 1. / 2.4) - 0.055
    }
}

fn render(name: &str, m: &Material, size: u32, seed: u64) -> Result<TextureSet, Error> {
    if !(16..=4096).contains(&size) {
        return Err(Error::TextureSize(size));
    }
    let seed = name.bytes().fold(seed, |s, b| mix(s ^ u64::from(b)));
    let side = size as f32;
    let pixel = m.tile_m / side;
    let mut samples = Vec::with_capacity((size * size) as usize);
    let mut sums = [0_f64; 4];
    for y in 0..size {
        for x in 0..size {
            let p = Point {
                x: (x as f32 + 0.5) / side,
                y: (y as f32 + 0.5) / side,
                seed,
            };
            let s = surface(name, p, m.tile_m, pixel);
            for (sum, v) in sums.iter_mut().zip(s.tint.into_iter().chain([s.rough])) {
                *sum += f64::from(v);
            }
            samples.push(s);
        }
    }

    // Centre each channel before quantization, including the contribution
    // of sparse dark features such as grout and veins.
    let means = sums.map(|v| (v / samples.len() as f64) as f32);
    let rgb = m.base_color.map(srgb);
    let byte = |v: f32| (v * 255.).round() as u8;
    let mut basecolor = RgbaImage::new(size, size);
    let mut roughness = RgbaImage::new(size, size);
    for ((c, r), s) in basecolor
        .pixels_mut()
        .zip(roughness.pixels_mut())
        .zip(&samples)
    {
        for k in 0..3 {
            c[k] = byte(rgb[k] + s.tint[k] - means[k]);
        }
        c[3] = 255;
        let value = byte(m.roughness + s.rough - means[3]);
        r.0 = [value, value, 255, 255];
    }

    Ok(TextureSet {
        basecolor,
        normal: normal_map(&samples, size, pixel),
        roughness,
    })
}

fn normal_map(samples: &[Sample], size: u32, pixel: f32) -> RgbaImage {
    let height = |x: u32, y: u32| samples[(y * size + x) as usize].mm;
    let scale = 0.001 / (2. * pixel);
    RgbaImage::from_fn(size, size, |x, y| {
        let dx = height((x + size - 1) % size, y) - height((x + 1) % size, y);
        let dy = height(x, (y + 1) % size) - height(x, (y + size - 1) % size);
        normal(dx * scale, dy * scale).to_rgba()
    })
}

/// Synthesize one repeat at the material's `tile_m` scale. Accepts any
/// side length from 16 through 4096 pixels, including non-powers of two.
pub fn generate_material(name: &str, size: u32, seed: u64) -> Result<TextureSet, Error> {
    let m = library()
        .remove(name)
        .ok_or_else(|| Error::Material(name.into()))?;
    render(name, &m, size, seed)
}

/// Write the library PNGs and return paths rooted at `out_dir`, sorted
/// by material key, then basecolor, normal, roughness. Sizes as in [generate_material].
pub fn generate_library(
    out_dir: impl AsRef<Path>,
    size: u32,
    seed: u64,
) -> Result<Vec<PathBuf>, Error> {
    let root = out_dir.as_ref();
    if root.as_os_str().is_empty() {
        return Err(Error::OutputPath);
    }
    let mut files = Vec::new();
    // Flat-colour entries (building services) declare no textures.
    for (name, m) in library()
        .into_iter()
        .filter(|(_, m)| m.base_color_texture.is_some())
    {
        let maps = render(&name, &m, size, seed)?;
        let dir = root.join(name);
        fs::create_dir_all(&dir).map_err(|e| Error::Io(dir.clone(), e))?;
        for (file, img) in [
            ("basecolor.png", maps.basecolor),
            ("normal.png", maps.normal),
            ("roughness.png", maps.roughness),
        ] {
            let path = dir.join(file);
            img.save(&path).map_err(|e| Error::Png(path.clone(), e))?;
            files.push(path);
        }
    }
    Ok(files)
}
