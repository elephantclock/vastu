use super::{DVec2 as V, Rng, TAU};
use std::collections::BTreeMap;
use vastu_mesh::Transform;

/// Errors in scatter geometry or terrain data.
#[derive(Debug, thiserror::Error)]
pub enum ScatterError {
    /// Invalid layout or ambiguous geometry.
    #[error("E-GEOM-VEG: invalid scatter input. {0}")]
    Invalid(&'static str),
    /// The height function returned a non-finite value at the indicated XY.
    #[error("E-GEOM-HEIGHT: missing height at ({0}, {1}). Extend terrain coverage here")]
    Height(f64, f64),
}
use ScatterError::Invalid;
type Placements = Result<Vec<Transform>, ScatterError>;

fn place(points: Vec<V>, [lo, hi]: [f64; 2], seed: u64) -> Placements {
    if !(0. < lo && lo <= hi && hi.is_finite()) {
        return Err(Invalid("Use a positive, ordered, finite scale range"));
    }
    let mut rng = Rng(seed);
    let mut result = Vec::with_capacity(points.len());
    for p in points {
        let scale = Transform::scale([lo + rng.unit() * (hi - lo); 3]);
        let mut t = Transform::rotation_z_deg(rng.unit() * 360.).mul(&scale);
        t.cols[3] = [p.x, p.y, 0., 1.];
        result.push(t);
    }
    Ok(result)
}

/// Set ground heights after scatter and exclusions, preserving scale and yaw.
pub fn on_terrain(mut trees: Vec<Transform>, height_at: impl Fn(f64, f64) -> f64) -> Placements {
    for t in &mut trees {
        let [x, y, _, _] = t.cols[3];
        let z = height_at(x, y);
        if !z.is_finite() {
            return Err(ScatterError::Height(x, y));
        }
        t.cols[3][2] = z;
    }
    Ok(trees)
}

fn check_density(spacing: f64, count: f64) -> Result<(), ScatterError> {
    if !(spacing > 0. && spacing.is_finite() && count <= 1e6) {
        return Err(Invalid("Use positive finite spacing and at most 1M cells"));
    }
    Ok(())
}

/// Sample XY arc length from zero through the last exact station. Positive offset
/// is left of travel (incoming tangent at corners). Jitter is lateral, ± metres.
pub fn along_path(
    points: &[[f64; 2]],
    spacing: f64,
    offset: f64,
    both_sides: bool,
    jitter: f64,
    scale_range: [f64; 2],
    seed: u64,
) -> Placements {
    if points.len() < 2 || !(offset.abs() + jitter).is_finite() || jitter < 0. {
        return Err(Invalid("Use 2+ points, finite offset and jitter >= 0"));
    }
    if both_sides && offset == 0. && jitter == 0. {
        return Err(Invalid("Use a nonzero offset to separate the two rows"));
    }
    let offsets = [offset, -offset];
    let mut rng = Rng(seed);
    let mut out = Vec::new();
    let (mut length, mut station) = (0., 0);
    for edge in points.windows(2) {
        let a = V::from(edge[0]);
        let delta = V::from(edge[1]) - a;
        let dir = delta
            .try_normalize()
            .ok_or(Invalid("Use distinct finite points"))?;
        let end = length + delta.length();
        check_density(spacing, (end / spacing).floor() + 1.)?;
        while station as f64 <= end / spacing + 1e-10 {
            let p = a + dir * (station as f64 * spacing - length);
            for &side in &offsets[..=usize::from(both_sides)] {
                out.push(p + dir.perp() * (side + jitter * (2. * rng.unit() - 1.)));
            }
            station += 1;
        }
        length = end;
    }
    place(out, scale_range, !seed)
}

const BAD_RING: ScatterError = Invalid("Use a simple ring of 3+ distinct finite points");

// Store the closing edge explicitly, accepting either ring convention.
fn ring(poly: &[[f64; 2]]) -> Result<Vec<V>, ScatterError> {
    let mut p: Vec<_> = poly.iter().copied().map(V::from).collect();
    if p.first() != p.last() {
        p.push(p[0]);
    }
    if p.len() < 4 || p.iter().any(|v| !v.length_squared().is_finite()) {
        return Err(BAD_RING);
    }
    let n = p.len() - 1;
    for i in 0..n {
        let (a, b, c) = (p[i], p[i + 1], p[(i + 2) % n]);
        if a == b || ((b - a).perp_dot(c - b) == 0. && (b - a).dot(c - b) < 0.) {
            return Err(BAD_RING);
        }
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let (c, d) = (p[j], p[j + 1]);
            let separated = |a: V, b: V, c: V, d: V| {
                (b - a).perp_dot(c - a) * (b - a).perp_dot(d - a) > 0.
                    || a.max(b).cmplt(c.min(d)).any()
            };
            if !separated(a, b, c, d) && !separated(c, d, a, b) {
                return Err(BAD_RING);
            }
        }
    }
    Ok(p)
}

fn contains(poly: &[V], p: V) -> bool {
    let mut inside = false;
    for edge in poly.windows(2) {
        let (a, b) = (edge[0], edge[1]);
        let side = (b - a).perp_dot(p - a);
        if side == 0. && (p - a).dot(p - b) <= 0. {
            return true;
        }
        if (a.y > p.y) != (b.y > p.y) && (side > 0.) == (b.y > a.y) {
            inside = !inside;
        }
    }
    inside
}

fn region(poly: &[[f64; 2]], spacing: f64) -> Result<(Vec<V>, V, V), ScatterError> {
    let p = ring(poly)?;
    let lo = p.iter().copied().fold(p[0], V::min);
    let extent = p.iter().copied().fold(p[0], V::max) - lo;
    let cells = (extent / spacing).floor() + V::ONE;
    check_density(spacing, cells.x * cells.y)?;
    Ok((p, lo, extent))
}

/// Boundary-inclusive XY grid anchored at the bounding minimum, X fastest.
/// Area layouts use uniform scale 0.9–1.1 and random yaw (fixed seed zero here).
pub fn grid_in_polygon(polygon: &[[f64; 2]], spacing: f64) -> Placements {
    let (poly, lo, extent) = region(polygon, spacing)?;
    let mut points = Vec::new();
    let last = (extent / spacing + V::splat(1e-10)).as_uvec2();
    for y in 0..=last.y {
        for x in 0..=last.x {
            let p = lo + (V::new(x as f64, y as f64) * spacing).min(extent);
            if contains(&poly, p) {
                points.push(p);
            }
        }
    }
    if points.is_empty() {
        return Err(Invalid("Decrease grid spacing to hit the polygon"));
    }
    place(points, [0.9, 1.1], 0)
}

/// Bridson, Fast Poisson Disk Sampling in Arbitrary Dimensions (2007).
/// Uses 30 area-uniform annulus attempts per active point and 0.9–1.1 scale.
pub fn poisson_in_polygon(polygon: &[[f64; 2]], min_dist: f64, seed: u64) -> Placements {
    let (poly, lo, extent) = region(polygon, min_dist)?;
    let mut rng = Rng(seed);
    let first = (0..64)
        .map(|_| lo + V::new(rng.unit(), rng.unit()) * extent)
        .find(|&p| contains(&poly, p))
        .unwrap_or(poly[0]);
    let cell = |p: V| ((p - lo) / min_dist * 2.).floor().as_ivec2().to_array();
    let mut grid = BTreeMap::from([(cell(first), first)]);
    let mut active = vec![first];
    let mut points = vec![first];
    'grow: while !active.is_empty() {
        let i = (rng.unit() * active.len() as f64) as usize;
        for _ in 0..30 {
            let radius = min_dist * (1. + 3. * rng.unit()).sqrt();
            let p = active[i] + V::from_angle(TAU * rng.unit()) * radius;
            if !contains(&poly, p) {
                continue;
            }
            let [x, y] = cell(p);
            let nearby = (x - 2..=x + 2).any(|a| {
                (y - 2..=y + 2).any(|b| grid.get(&[a, b]).is_some_and(|q| q.distance(p) < min_dist))
            });
            if !nearby {
                grid.insert([x, y], p);
                active.push(p);
                points.push(p);
                continue 'grow;
            }
        }
        active.swap_remove(i);
    }
    place(points, [0.9, 1.1], !seed)
}

/// Remove origins inside or on any exclusion polygon, retaining input order.
pub fn exclude(mut transforms: Vec<Transform>, polygons: &[Vec<[f64; 2]>]) -> Placements {
    for polygon in polygons {
        let poly = ring(polygon)?;
        transforms.retain(|t| !contains(&poly, V::new(t.cols[3][0], t.cols[3][1])));
    }
    Ok(transforms)
}
