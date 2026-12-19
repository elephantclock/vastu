//! Small plan-geometry helpers (metres).
use vastu_bim::P2;

/// Points closer than this are the same node.
pub const TOL: f64 = 0.02;

pub fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}
pub fn add(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}
pub fn scale(a: P2, k: f64) -> P2 {
    [a[0] * k, a[1] * k]
}
pub fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
pub fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
pub fn dist(a: P2, b: P2) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}

/// Distance from `p` to the segment `a`–`b`.
pub fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    if l2 == 0.0 {
        return dist(p, a);
    }
    let t = (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0);
    dist(p, add(a, scale(ab, t)))
}

/// Intersection point of two segments (touching ends included), if any.
pub fn intersect(a: P2, b: P2, c: P2, d: P2) -> Option<P2> {
    let r = sub(b, a);
    let s = sub(d, c);
    let den = cross(r, s);
    if den.abs() < 1e-12 {
        return None; // parallel or collinear: collinear overlaps are handled as shared lines
    }
    let t = cross(sub(c, a), s) / den;
    let u = cross(sub(c, a), r) / den;
    let (lr, ls) = (dot(r, r).sqrt(), dot(s, s).sqrt());
    let (et, eu) = (TOL / lr, TOL / ls);
    ((-et..=1.0 + et).contains(&t) && (-eu..=1.0 + eu).contains(&u)).then(|| add(a, scale(r, t)))
}

/// Even-odd point-in-polygon test.
pub fn inside(p: P2, poly: &[P2]) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            c = !c;
        }
    }
    c
}

/// Area-weighted centroid of a simple polygon (vertex mean for degenerate input).
pub fn centroid(poly: &[P2]) -> P2 {
    let a = vastu_bim::polygon_area(poly);
    if a.abs() < 1e-12 {
        let n = poly.len().max(1) as f64;
        let s = poly.iter().fold([0.0, 0.0], |s, p| add(s, *p));
        return scale(s, 1.0 / n);
    }
    let mut c = [0.0, 0.0];
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        let k = cross(p, q);
        c = add(c, scale(add(p, q), k));
    }
    scale(c, 1.0 / (6.0 * a))
}

/// Axis-aligned bounds `(min, max)`.
pub fn bounds(poly: &[P2]) -> (P2, P2) {
    poly.iter().fold(
        ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
        |(lo, hi), p| {
            (
                [lo[0].min(p[0]), lo[1].min(p[1])],
                [hi[0].max(p[0]), hi[1].max(p[1])],
            )
        },
    )
}

/// Round up to a multiple of `step`, tolerant of floating noise.
pub fn ceil_to(v: f64, step: f64) -> f64 {
    ((v / step) - 1e-9).ceil() * step
}
/// Round down to a multiple of `step`.
pub fn floor_to(v: f64, step: f64) -> f64 {
    ((v / step) + 1e-9).floor() * step
}
/// Round to millimetres so derived values are stable in reports.
pub fn mm(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}
