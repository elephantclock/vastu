use super::*;

/// Architectural lathe control curves.
#[derive(Clone, Copy, Debug)]
pub enum Profile {
    /// Raised shoulder tapering to a pointed finial.
    Onion,
    /// Narrow foot and rounded crown.
    Bulb,
    /// Flared skirt and a pinched top.
    Bell,
    /// Straight sides meeting at the axis.
    Cone,
    /// Low eave beneath a rounded cupola.
    KioskDome,
}

/// Scale controls from Z=0. This is a coordinate mapping, with solid validation in [lathe].
pub fn named_profile(profile: Profile, height: f64, max_radius: f64) -> Vec<Point> {
    let controls: &[Point] = match profile {
        Profile::Onion => &[[0.72, 0.], [1., 0.32], [0.86, 0.55], [0.22, 0.87], [0., 1.]],
        Profile::Bulb => &[[0.48, 0.], [1., 0.48], [0.88, 0.8], [0.5, 0.95], [0., 1.]],
        Profile::Bell => &[[1., 0.], [0.68, 0.2], [0.48, 0.75], [0.3, 0.94], [0., 1.]],
        Profile::Cone => &[[1., 0.], [0., 1.]],
        Profile::KioskDome => &[[1., 0.], [0.84, 0.1], [0.8, 0.52], [0.55, 0.83], [0., 1.]],
    };
    controls
        .iter()
        .map(|[r, z]| [r * max_radius, z * height])
        .collect()
}

/// Uniform Catmull–Rom interpolation with repeated end controls (Catmull & Rom,
/// *A Class of Local Interpolating Splines*, 1974). Includes both endpoints.
pub fn smooth_profile(points: &[Point], per_segment: usize) -> Result<Vec<Point>> {
    let n = points.len();
    ensure(n >= 2 && per_segment > 0, TooFewPoints)?;
    ensure(
        points.windows(2).all(|pair| pair[0] != pair[1]),
        DegenerateProfile,
    )?;
    capacity(per_segment, n - 1)?;
    let mut out = Vec::new();
    for i in 0..n - 1 {
        let [a, b, c, d] =
            [i.saturating_sub(1), i, i + 1, (i + 2).min(n - 1)].map(|j| DVec2::from(points[j]));
        let (u, v) = ((c - a) / 2., (d - b) / 2.);
        for j in 0..per_segment {
            let t = j as f64 / per_segment as f64;
            let s = 1. - t;
            out.push((b.lerp(c, t * t * (3. - 2. * t)) + t * s * (s * u - t * v)).into());
        }
    }
    out.push(points[n - 1]);
    out.as_flattened()
        .iter()
        .try_for_each(|&x| check("coordinate", x, true))?;
    Ok(out)
}

/// CCW opening centred at u=0 between two elevations.
pub fn rect_opening(width: f64, z0: f64, top: f64) -> Result<Vec<Point>> {
    check("width", width, width > 0.)?;
    check("z0", z0, true)?;
    check("top", top, top > z0)?;
    let r = width / 2.;
    Ok(vec![[-r, z0], [r, z0], [r, top], [-r, top]])
}

fn arch(w: f64, z: f64, h: f64, n: usize, r: f64, angle: f64) -> Result<Vec<Point>> {
    ensure(n > 0, TooFewPoints)?;
    capacity(n, 2)?;
    let mut p = rect_opening(w, z, h)?;
    p.pop();
    for i in 1..2 * n {
        let (s, c) = vastu_math::sin_cos(angle * (i.min(2 * n - i) as f64 / n as f64));
        let x = w / 2. - r * (1. - c);
        p.push([x * (n as isize - i as isize).signum() as f64, h + r * s]);
    }
    p.push([-w / 2., h]);
    Ok(p)
}

/// Equilateral two-centre Mughal arch, steps segments per half.
pub fn pointed_arch(width: f64, z0: f64, spring: f64, steps: usize) -> Result<Vec<Point>> {
    arch(width, z0, spring, steps, width, PI / 3.)
}

/// Semicircular arch, steps segments per half.
pub fn round_arch(width: f64, z0: f64, spring: f64, steps: usize) -> Result<Vec<Point>> {
    arch(width, z0, spring, steps, width / 2., PI / 2.)
}
