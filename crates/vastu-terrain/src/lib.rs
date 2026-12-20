//! Deterministic terrain and water in world metres, Z up.
use thiserror::Error;
use vastu_mesh::Mesh;

mod mesh;
pub use mesh::{heightfield_to_mesh, river_water_mesh};
#[cfg(test)]
mod tests;

type Point = [f64; 2];
type Result<T> = std::result::Result<T, TerrainError>;

/// Grid and ordered terrain modifiers. Distances and elevations are metres.
#[derive(Clone, Debug)]
pub struct TerrainSpec {
    /// Southwest corner.
    pub origin: Point,
    /// Width and height, each a positive multiple of resolution.
    pub size: Point,
    /// Grid spacing.
    pub resolution: f64,
    /// Natural elevation before noise.
    pub base_height: f64,
    /// Fractal relief.
    pub noise: Noise,
    /// First containing pad wins.
    pub pads: Vec<Pad>,
    /// Channels in carving order.
    pub rivers: Vec<River>,
}

/// Value noise with frequency doubling and amplitude halving per octave.
#[derive(Clone, Debug)]
pub struct Noise {
    /// Maximum absolute displacement, zero disables relief.
    pub amplitude: f64,
    /// Initial lattice spacing.
    pub wavelength: f64,
    /// Number of bands (1–32).
    pub octaves: u8,
    /// Seed derived by the caller from world seed and node ID.
    pub seed: u64,
}

/// Flat foundation.
#[derive(Clone, Debug)]
pub struct Pad {
    /// Simple polygon without a repeated closing point.
    pub polygon: Vec<Point>,
    /// Target elevation.
    pub height: f64,
    /// Exterior blending distance (zero for a hard edge).
    pub falloff: f64,
}

/// Constant-profile river with rounded ends.
#[derive(Clone, Debug, PartialEq)]
pub struct River {
    /// Centreline vertices.
    pub path: Vec<Point>,
    /// Full bed width.
    pub width: f64,
    /// Bed depth below the surface.
    pub depth: f64,
    /// Horizontal run of each bank.
    pub bank: f64,
    /// Surface elevation.
    pub water_level: f64,
}

/// Inclusive grid with river profiles retained for material classification.
#[derive(Clone, Debug)]
pub struct Heightfield {
    /// Southwest corner.
    pub origin: Point,
    /// Extent in X and Y.
    pub size: Point,
    /// Distance between neighbouring samples.
    pub resolution: f64,
    /// Row-major elevations, X varies fastest.
    pub heights: Vec<f64>,
    rivers: Vec<River>,
}

/// Invalid terrain inputs or geometry.
#[derive(Debug, Error, PartialEq)]
pub enum TerrainError {
    /// Field or operation and corrective action.
    #[error("E-TERRAIN at {0}: {1}")]
    Invalid(&'static str, &'static str),
    /// Query outside the closed grid.
    #[error("E-TERRAIN at {0:?}: use finite XY coordinates inside the heightfield")]
    Outside(Point),
}
use TerrainError::Invalid;

fn dimensions(origin: Point, size: Point, step: f64) -> Result<[usize; 2]> {
    let cells = size.map(|s| s / step);
    let dims = cells.map(|n| (n.round() as usize).saturating_add(1));
    if !step.is_finite()
        || dims[0] > u32::MAX as usize / dims[1]
        || (0..2).any(|i| {
            cells[i] < 1.0
                || (cells[i] - cells[i].round()).abs() > 1e-9
                || !(origin[i] + size[i]).is_finite()
                || origin[i] + step <= origin[i]
        })
    {
        return Err(Invalid("grid", "use whole steps and < 2^32 samples"));
    }
    Ok(dims)
}

fn sub([x, y]: Point, [a, b]: Point) -> Point {
    [x - a, y - b]
}
fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn edges(p: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    p.iter().copied().zip(p.iter().copied().cycle().skip(1))
}
fn validate_path(p: &[Point], polygon: bool) -> Result<()> {
    let mut area = 0.0;
    if p.len() < 2 || p.iter().flatten().any(|v| !v.is_finite()) {
        return Err(Invalid("path", "provide at least two finite XY points"));
    }
    for (a, b) in edges(p).take(p.len() - 1 + usize::from(polygon)) {
        let d = sub(b, a);
        if dot(d, d) == 0.0 || !dot(d, d).is_finite() {
            return Err(Invalid("path", "separate consecutive vertices"));
        }
        let [x, y] = sub(a, p[0]);
        area += x * d[1] - y * d[0];
    }
    if polygon && (area == 0.0 || !area.is_finite()) {
        return Err(Invalid("polygon", "provide a simple nonzero area"));
    }
    Ok(())
}

/// Even-odd crossings (Hormann & Agathos, 2001) and nearest segment distance.
fn distance(p: Point, path: &[Point], polygon: bool) -> f64 {
    let mut inside = false;
    let mut best = f64::INFINITY;
    for (a, b) in edges(path).take(path.len() - 1 + usize::from(polygon)) {
        let d = sub(b, a);
        let q = sub(p, a);
        if polygon && (a[1] > p[1]) != (b[1] > p[1]) && q[0] < q[1] * d[0] / d[1] {
            inside = !inside;
        }
        let t = (dot(q, d) / dot(d, d)).clamp(0.0, 1.0);
        let v = sub(q, d.map(|x| x * t));
        best = best.min(dot(v, v));
    }
    if inside { 0.0 } else { best.sqrt() }
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a * (1.0 - t) + b * t
}
fn smooth(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

/// Hash lattice coordinates with the SplitMix64 finalizer (Steele et al., 2014).
fn relief(n: &Noise, p: Point) -> f64 {
    if n.amplitude == 0.0 {
        return 0.0;
    }
    let (mut total, mut weight, mut scale) = (0.0, 1.0, n.wavelength);
    for _ in 0..n.octaves {
        let [x, y] = p.map(|v| v / scale);
        let value = |i: u64, j: u64| {
            let mut z =
                n.seed ^ i.wrapping_mul(0x9e3779b97f4a7c15) ^ j.wrapping_mul(0xd1b54a32d192ed03);
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
            (z ^ (z >> 31)) as i64 as f64 / (1u64 << 63) as f64
        };
        let [i, j] = [x, y].map(|v| v.floor() as i64 as u64);
        let u = smooth(x - x.floor());
        let row = |k| mix(value(i, k), value(i.wrapping_add(1), k), u);
        total += weight * mix(row(j), row(j.wrapping_add(1)), smooth(y - y.floor()));
        weight *= 0.5;
        scale *= 0.5;
    }
    n.amplitude * (total / (2.0 * (1.0 - weight)))
}

fn elevation(s: &TerrainSpec, p: Point) -> f64 {
    let mut z = s.base_height + relief(&s.noise, p);
    for pad in &s.pads {
        let d = distance(p, &pad.polygon, true);
        if d == 0.0 {
            return pad.height;
        }
        if d < pad.falloff {
            z = mix(pad.height, z, smooth(d / pad.falloff));
        }
    }
    for r in &s.rivers {
        let d = distance(p, &r.path, false) - r.width * 0.5;
        if d < r.bank {
            z = mix(r.water_level - r.depth, z, smooth(d.max(0.0) / r.bank));
        }
    }
    z
}

/// Sample the terrain. Pad interiors and channel beds are exact at grid vertices.
pub fn build_heightfield(s: &TerrainSpec) -> Result<Heightfield> {
    let [w, h] = dimensions(s.origin, s.size, s.resolution)?;
    let n = &s.noise;
    let positive = |v: f64| v.is_finite() && v > 0.0;
    let nonnegative = |v: f64| (0.0..f64::INFINITY).contains(&v);
    if !s.base_height.is_finite() || !nonnegative(n.amplitude) {
        return Err(Invalid("terrain", "use finite base and amplitude >= 0"));
    }
    if !positive(n.wavelength) || !(1..=32).contains(&n.octaves) {
        return Err(Invalid("noise", "use positive wavelength and 1–32 octaves"));
    }
    for pad in &s.pads {
        validate_path(&pad.polygon, true)?;
        if !pad.height.is_finite() || !nonnegative(pad.falloff) {
            return Err(Invalid("pad", "use finite height and nonnegative falloff"));
        }
    }
    for r in &s.rivers {
        validate_path(&r.path, false)?;
        let valid = [r.width, r.depth, r.bank].into_iter().all(positive);
        if !valid || !r.water_level.is_finite() {
            return Err(Invalid("river", "use finite level and positive dimensions"));
        }
    }
    let mut hf = Heightfield {
        origin: s.origin,
        size: s.size,
        resolution: s.resolution,
        heights: Vec::with_capacity(w * h),
        rivers: s.rivers.clone(),
    };
    for j in 0..h {
        for i in 0..w {
            hf.heights.push(elevation(s, hf.xy(i, j)));
        }
    }
    if hf.heights.iter().any(|z| !z.is_finite()) {
        return Err(Invalid("heights", "reduce height or frequency range"));
    }
    Ok(hf)
}

impl Heightfield {
    fn xy(&self, i: usize, j: usize) -> Point {
        [0, 1].map(|k| self.origin[k] + ([i, j][k] as f64 * self.resolution).min(self.size[k]))
    }

    fn shape(&self) -> Result<[usize; 2]> {
        let [w, h] = dimensions(self.origin, self.size, self.resolution)?;
        if self.heights.len() != w * h {
            return Err(Invalid("heights", "supply one elevation per grid vertex"));
        }
        Ok([w, h])
    }

    /// Bilinear elevation, including the east and north edges.
    pub fn height_at(&self, x: f64, y: f64) -> Result<f64> {
        let [w, h] = self.shape()?;
        let axis = |v: f64, k: usize, n: usize| {
            let a = self.origin[k];
            if !(a..=a + self.size[k]).contains(&v) {
                return Err(TerrainError::Outside([x, y]));
            }
            let u = ((v - a) / self.resolution).min((n - 1) as f64);
            let i = (u as usize).min(n - 2);
            Ok((i, u - i as f64))
        };
        let (i, u) = axis(x, 0, w)?;
        let (j, v) = axis(y, 1, h)?;
        let row = |a| mix(self.heights[a], self.heights[a + 1], u);
        Ok(mix(row(j * w + i), row((j + 1) * w + i), v))
    }

    /// Upward unit normal from centred differences, one-sided at boundaries.
    pub fn normal_at(&self, x: f64, y: f64) -> Result<[f64; 3]> {
        let slope = |mut p: Point, k: usize| -> Result<f64> {
            let a = (p[k] - self.resolution).max(self.origin[k]);
            let b = (p[k] + self.resolution).min(self.origin[k] + self.size[k]);
            p[k] = a;
            let low = self.height_at(p[0], p[1])?;
            p[k] = b;
            Ok((low - self.height_at(p[0], p[1])?) / (b - a))
        };
        let (dx, dy) = (slope([x, y], 0)?, slope([x, y], 1)?);
        let len = vastu_math::hypot(vastu_math::hypot(dx, dy), 1.0);
        Ok([dx / len, dy / len, 1.0 / len])
    }
}

/// Maximum positive clearance over a footprint, including sub-cell edge minima.
pub fn pad_check(hf: &Heightfield, footprint: &[Point], base_z: f64) -> Result<f64> {
    validate_path(footprint, true)?;
    if !base_z.is_finite() {
        return Err(Invalid("base_z", "use a finite elevation"));
    }
    let dims = hf.shape()?;
    let mut low = base_z;
    let mut bounds = vastu_mesh::Aabb::EMPTY;
    // A bilinear patch has no strict interior minimum. Test grid vertices and
    // each quadratic piece of the boundary between consecutive grid crossings.
    for (a, b) in edges(footprint) {
        bounds.expand([a[0], a[1], 0.0]);
        let mut cuts = vec![0.0, 1.0];
        for k in 0..2 {
            for i in 1..dims[k] - 1 {
                let t = (hf.origin[k] + i as f64 * hf.resolution - a[k]) / (b[k] - a[k]);
                if t > 0.0 && t < 1.0 {
                    cuts.push(t);
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        let z = |t| hf.height_at(mix(a[0], b[0], t), mix(a[1], b[1], t));
        for pair in cuts.windows(2) {
            let (u, v) = (pair[0], pair[1]);
            let (l, r) = (z(u)?, z(v)?);
            low = low.min(l).min(r);
            let curvature = 2.0 * (l + r - 2.0 * z((u + v) * 0.5)?);
            if curvature > (r - l).abs() {
                low = low.min(z(mix(u, v, 0.5 * (1.0 - (r - l) / curvature)))?);
            }
        }
    }
    let index = |k: usize, v: f64| ((v - hf.origin[k]) / hf.resolution) as usize;
    let range = |k: usize| index(k, bounds.min[k])..=index(k, bounds.max[k]).min(dims[k] - 1);
    for j in range(1) {
        for i in range(0) {
            let z = hf.heights[j * dims[0] + i];
            if z < low && distance(hf.xy(i, j), footprint, true) == 0.0 {
                low = z;
            }
        }
    }
    Ok(base_z - low)
}
