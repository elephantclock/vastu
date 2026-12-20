#![cfg_attr(test, allow(clippy::disallowed_methods))] // test-only expectations; build code uses vastu_math
//! Closed CCW solids in metres (Z up). Mesh utilities expect valid vastu_mesh triangle lists.
use geo::{Orient, Polygon, RemoveRepeatedPoints, TriangulateEarcut, Validation};
use glam::{DMat3, DMat4, DQuat, DVec2, DVec3 as V};
use std::f64::consts::{PI, TAU};
use vastu_mesh::{Mesh, Transform};

mod curves;
mod cut_surface;
mod mesh;
pub use curves::*;
pub use cut_surface::exclude_xy;
pub use mesh::*;

type Tri = [u32; 3];
type Point = [f64; 2];
type Position = [f64; 3];
type Result<T> = std::result::Result<T, GeomError>;
use GeomError::*;

/// Geometry diagnostics. The caller supplies the scene node location.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum GeomError {
    /// Zero length, area, volume or an undefined frame.
    #[error("E-GEOM-001 degenerate geometry: check profile, path and frame dimensions")]
    DegenerateProfile,
    /// Non-adjacent edges cross or touch.
    #[error("E-GEOM-002 outline intersects itself: remove crossing or overlapping edges")]
    SelfIntersectingOutline,
    /// Insufficient samples to construct the requested shape.
    #[error("E-GEOM-003 too few points: add distinct points or increase subdivisions")]
    TooFewPoints,
    /// A numeric argument is outside its documented domain.
    #[error("E-GEOM-004 invalid {name} ({value}): use a finite value in the supported range")]
    InvalidParameter {
        /// Argument name.
        name: &'static str,
        /// Supplied value.
        value: f64,
    },
}

fn ensure(ok: bool, error: GeomError) -> Result<()> {
    ok.then_some(()).ok_or(error)
}

fn capacity(n: usize, count: usize) -> Result<()> {
    check(
        "subdivisions",
        n as f64,
        n.saturating_mul(count) < u32::MAX as usize,
    )
}

fn check(name: &'static str, value: f64, valid: bool) -> Result<()> {
    ensure(valid && value.is_finite(), InvalidParameter { name, value })
}

fn simple(points: &[Point]) -> Result<Polygon> {
    points
        .as_flattened()
        .iter()
        .try_for_each(|&x| check("coordinate", x, true))?;
    let mut shape = Polygon::new(points.to_vec().into(), vec![]);
    shape.remove_repeated_points_mut();
    ensure(shape.exterior().0.len() >= 4, TooFewPoints)?;
    shape
        .check_validation()
        .map_err(|_| SelfIntersectingOutline)?;
    Ok(shape)
}

// Earcut requires a simple polygon. Use the same CCW ring for sides and caps.
fn polygon(points: &[Point]) -> Result<(Vec<Point>, Vec<Tri>)> {
    let shape = simple(points)?.orient(geo::orient::Direction::Default);
    let raw = shape.earcut_triangles_raw();
    let mut p = raw.vertices.as_chunks::<2>().0.to_vec();
    p.pop(); // Geo repeats the first point at the end.
    let tris = raw.triangle_indices.as_chunks::<3>().0;
    ensure(tris.len() == p.len() - 2, DegenerateProfile)?;
    let caps = tris
        .iter()
        .map(|t| t.map(|i| (i % p.len()) as u32))
        .collect();
    Ok((p, caps))
}

// Each section is either a full ring or a single pole.
type Ring = Vec<Position>;
fn loft(
    n: usize,
    rows: impl ExactSizeIterator<Item = Ring>,
    caps: &[Tri],
    closed: bool,
) -> Result<Mesh> {
    capacity(n, rows.len())?;
    let mut m = Mesh::default();
    let mut rings = Vec::new();
    for row in rows {
        rings.push((m.vertex_count(), row.len()));
        m.positions.extend(row);
    }
    if closed {
        rings.push(rings[0]);
    }
    let end = rings.last().unwrap().0 as u32;
    for &[a, b, c] in caps {
        m.indices.extend([a, c, b, end + a, end + b, end + c]);
    }
    for pair in rings.windows(2) {
        let at = |r: usize, j: usize| (pair[r].0 + j % pair[r].1) as u32;
        for j in 0..n {
            let (a, b, c, d) = (at(0, j), at(0, j + 1), at(1, j + 1), at(1, j));
            if a != b {
                m.indices.extend([a, b, c]);
            }
            if c != d {
                m.indices.extend([a, c, d]);
            }
        }
    }
    solid(m)
}

fn solid(m: Mesh) -> Result<Mesh> {
    let vol = signed_volume(&m);
    ensure(vol > 0. && vol.is_finite(), DegenerateProfile)?;
    ensure(
        mesh::faces(&m).all(|v| v.try_normalize().is_some()),
        DegenerateProfile,
    )?;
    Ok(m)
}

/// Revolve a simple (radius, Z) meridian. Only endpoints may touch the axis.
/// Open ends receive flat caps. At least three angular segments are required.
pub fn lathe(profile: &[Point], segments: usize) -> Result<Mesh> {
    ensure(profile.len() >= 2 && segments >= 3, TooFewPoints)?;
    profile
        .iter()
        .try_for_each(|&[r, _]| check("radius", r, r >= 0.))?;
    let (a, b) = (profile[0][1], profile.last().unwrap()[1]);
    let mut p = vec![[0., a]];
    p.extend_from_slice(profile);
    p.push([0., b]);
    p.dedup();
    ensure(a != b && p.len() > 2, DegenerateProfile)?;
    ensure(
        p[1..p.len() - 1].iter().all(|v| v[0] > 0.),
        DegenerateProfile,
    )?;
    if a > b {
        p.reverse();
    }
    simple(&p)?;
    let rows = p.iter().map(|&[r, z]| {
        let ring = 0..if r == 0. { 1 } else { segments };
        ring.map(|i| {
            V::new(r, 0., z)
                .rotate_z(TAU * i as f64 / segments as f64)
                .into()
        })
        .collect()
    });
    loft(segments, rows, &[], false)
}

/// Capped cylinder or truncated cone from Z=0. Either radius may be zero.
pub fn frustum(r_bottom: f64, r_top: f64, height: f64, segments: usize) -> Result<Mesh> {
    check("height", height, height > 0.)?;
    lathe(&[[r_bottom, 0.], [r_top, height]], segments)
}

/// Origin-centred sphere with at least two latitude bands and three longitudes.
pub fn sphere(radius: f64, lat: usize, lon: usize) -> Result<Mesh> {
    check("radius", radius, radius > 0.)?;
    ensure(lat >= 2 && lon >= 3, TooFewPoints)?;
    capacity(lat, lon)?;
    let mut p = vec![[0., -radius]];
    for i in 1..lat {
        let (s, c) = vastu_math::sin_cos(PI * i as f64 / lat as f64);
        p.push([radius * s, -radius * c]);
    }
    p.push([0., radius]);
    lathe(&p, lon)
}

/// Extrude a simple XY polygon along +Z by a positive depth.
pub fn prism(outline: &[Point], depth: f64) -> Result<Mesh> {
    check("depth", depth, depth > 0.)?;
    let (p, caps) = polygon(outline)?;
    extrude(&p, depth, &caps)
}

fn extrude(p: &[Point], depth: f64, caps: &[Tri]) -> Result<Mesh> {
    let rows = [0., depth]
        .into_iter()
        .map(|z| p.iter().map(|&[x, y]| [x, y, z]).collect());
    loft(p.len(), rows, caps, false)
}

/// Orthonormal wall frame of either handedness.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// World position of (0,0).
    pub origin: Position,
    /// Increasing u.
    pub tangent: Position,
    /// Increasing v.
    pub up: Position,
    /// Direction of extrusion.
    pub inward: Position,
}

/// Map the outline's (u,v) to the wall and extrude inward.
pub fn prism_on_plane(outline: &[Point], depth: f64, frame: Frame) -> Result<Mesh> {
    place_prism(prism(outline, depth)?, frame)
}

/// Extrude a simple CCW outline whose first vertex sees the entire interior.
/// Both caps use that vertex as the common point of their triangle fans.
/// Each fan triangle must have strictly positive area.
pub fn prism_on_plane_fan(outline: &[Point], depth: f64, frame: Frame) -> Result<Mesh> {
    check("depth", depth, depth > 0.)?;
    let shape = simple(outline)?;
    let coords = &shape.exterior().0;
    let p: Vec<Point> = coords[..coords.len() - 1]
        .iter()
        .map(|c| [c.x, c.y])
        .collect();
    capacity(p.len(), 2)?;
    let pivot = DVec2::from(p[0]);
    let caps = p[1..]
        .windows(2)
        .enumerate()
        .map(|(i, edge)| {
            let [a, b] = [DVec2::from(edge[0]), DVec2::from(edge[1])];
            ensure((a - pivot).perp_dot(b - pivot) > 0., DegenerateProfile)?;
            Ok([0, i as u32 + 1, i as u32 + 2])
        })
        .collect::<Result<Vec<Tri>>>()?;
    place_prism(extrude(&p, depth, &caps)?, frame)
}

fn place_prism(mut m: Mesh, frame: Frame) -> Result<Mesh> {
    let basis = DMat3::from_cols_array_2d(&[frame.tangent, frame.up, frame.inward]);
    ensure(
        (basis.transpose() * basis).abs_diff_eq(DMat3::IDENTITY, 1e-12),
        DegenerateProfile,
    )?;
    let world = DMat4::from_mat3_translation(basis, frame.origin.into());
    m.transform(&Transform {
        cols: world.to_cols_array_2d(),
    });
    solid(m)
}

/// Box rotated around its bottom centre. All three dimensions must be positive.
pub fn boxed(size: Position, center_base: Position, rot_z_deg: f64) -> Result<Mesh> {
    check("rot_z_deg", rot_z_deg, true)?;
    let [x, y, z] = size;
    let mut m = prism(&rect_opening(x, -y / 2., y / 2.)?, z)?;
    m.transform(&Transform::translation(center_base).mul(&Transform::rotation_z_deg(rot_z_deg)));
    solid(m)
}

/// Sweep a simple section along an open (capped) or cyclic path. Discrete parallel
/// transport per Bergou et al., *Discrete Elastic Rods* (2008), sharing closure
/// twist across the loop. The section must fit around bends without self-contact.
pub fn sweep(profile: &[Point], path: &[Position], closed: bool) -> Result<Mesh> {
    let (p, caps) = polygon(profile)?;
    let mut path: Vec<_> = path.iter().copied().map(V::from).collect();
    if closed && path.first() == path.last() {
        path.pop();
    }
    let n = path.len();
    ensure(n >= 2 + usize::from(closed), TooFewPoints)?;
    let unit = |v: V| v.try_normalize().ok_or(DegenerateProfile);
    let edges = 0..n - usize::from(!closed);
    let dirs = edges
        .map(|i| unit(path[(i + 1) % n] - path[i]))
        .collect::<Result<Vec<_>>>()?;
    let mut frames = Vec::new();
    let (mut prev, mut u) = (dirs[0], dirs[0].any_orthonormal_pair().0);
    for i in 0..n {
        let a = if closed {
            (i + n - 1) % n
        } else {
            i.saturating_sub(1)
        };
        let t = unit(dirs[a] + dirs[i.min(dirs.len() - 1)])?;
        u = unit((DQuat::from_rotation_arc(prev, t) * u).reject_from_normalized(t))?;
        frames.push((t, u));
        prev = t;
    }
    let (t, start) = frames[0];
    let last = DQuat::from_rotation_arc(prev, t) * u;
    let twist = if closed {
        vastu_math::atan2(t.dot(last.cross(start)), last.dot(start))
    } else {
        0.
    };
    let rows = frames.iter().enumerate().map(|(i, &(t, u))| {
        let x = u.rotate_axis(t, twist * i as f64 / n as f64);
        let y = t.cross(x);
        p.iter()
            .map(|&[a, b]| (path[i] + a * x + b * y).into())
            .collect()
    });
    loft(p.len(), rows, if closed { &[] } else { &caps }, closed)
}

#[cfg(test)]
mod tests;
