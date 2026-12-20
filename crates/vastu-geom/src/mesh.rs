use super::*;
use rstar::{RTree, primitives::GeomWithData};

pub(super) fn indexed(m: &Mesh) -> bool {
    m.indices.len().is_multiple_of(3) && m.indices.iter().all(|&i| (i as usize) < m.vertex_count())
}

fn triangles(m: &Mesh) -> impl Iterator<Item = [V; 3]> {
    m.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| t.map(|i| V::from(m.positions[i as usize])))
}

pub(super) fn faces(m: &Mesh) -> impl Iterator<Item = V> {
    triangles(m).map(|[a, b, c]| (b - a).cross(c - a))
}

/// Oriented cubic metres, relative to a nearby origin to limit cancellation.
pub fn signed_volume(m: &Mesh) -> f64 {
    let o = V::from(m.positions.first().copied().unwrap_or_default());
    triangles(m)
        .map(|[a, b, c]| (a - o).dot((b - o).cross(c - o)))
        .sum::<f64>()
        / 6.
}

/// Total triangle area in square metres.
pub fn surface_area(m: &Mesh) -> f64 {
    faces(m).map(V::length).sum::<f64>() / 2.
}

/// Test for exactly one use of each directed edge and its reverse.
/// Coincident positions across normal and UV seams share topology.
pub fn is_watertight(m: &Mesh) -> bool {
    if !indexed(m) {
        return false;
    }
    let mut edges = std::collections::BTreeSet::new();
    for tri in triangles(m) {
        let [a, b, c] = tri.map(|v| v.to_array().map(|x| (x + 0.).to_bits()));
        for (i, j) in [(a, b), (b, c), (c, a)] {
            if i == j || !edges.insert((i, j)) {
                return false;
            }
        }
    }
    !edges.is_empty() && edges.iter().all(|&(a, b)| edges.contains(&(b, a)))
}

/// Drop zero-area triangles, preserving face slots. Returns the number dropped.
pub fn remove_degenerate(m: &mut Mesh) -> usize {
    let (mut keep, mut slots) = (Vec::new(), Vec::new());
    for (i, v) in faces(m).enumerate() {
        if v.length_squared() > 0. {
            keep.extend_from_slice(&m.indices[i * 3..i * 3 + 3]);
            slots.extend(m.triangle_slots.get(i));
        }
    }
    let removed = m.triangle_count() - keep.len() / 3;
    m.indices = keep;
    m.triangle_slots = slots;
    removed
}

/// Merge positions within positive Euclidean tolerance and return the merge count.
/// Clears seam attributes. Call remove_degenerate afterwards to count collapsed faces.
pub fn weld(m: &mut Mesh, eps: f64) -> Result<usize> {
    check("eps", eps, eps > 0.)?;
    ensure(indexed(m), DegenerateProfile)?;
    let mut tree = RTree::<GeomWithData<Position, u32>>::new();
    let (mut points, mut ids) = (Vec::new(), Vec::new());
    for &p in &m.positions {
        ensure(V::from(p).is_finite(), DegenerateProfile)?;
        let matches = tree.locate_within_distance(p, eps * eps);
        if let Some(i) = matches.map(|x| x.data).min() {
            ids.push(i);
        } else {
            let i = points.len() as u32;
            points.push(p);
            tree.insert(GeomWithData::new(p, i));
            ids.push(i);
        }
    }
    m.indices.iter_mut().for_each(|i| *i = ids[*i as usize]);
    m.positions = points;
    m.normals.clear();
    m.uvs.clear();
    Ok(ids.len() - m.vertex_count())
}

// Flood each incident fan, copying the other vertex attributes at seams.
fn split(m: &Mesh, same: impl Fn(usize, usize) -> bool) -> Mesh {
    let mut out = m.clone();
    out.positions.clear();
    out.uvs.clear();
    out.normals.clear();
    let mut corners = vec![vec![]; m.vertex_count()];
    for (i, &v) in m.indices.iter().enumerate() {
        corners[v as usize].push(i);
    }
    for (v, mut todo) in corners.into_iter().enumerate() {
        while let Some(first) = todo.pop() {
            let mut stack = vec![first];
            while let Some(i) = stack.pop() {
                stack.extend(todo.extract_if(.., |j| same(i / 3, *j / 3)));
                out.indices[i] = out.vertex_count() as u32;
            }
            out.positions.push(m.positions[v]);
            out.uvs.extend(m.uvs.get(v));
            out.normals.extend(m.normals.get(v));
        }
    }
    out
}

/// Split at dihedral angles above the threshold (0–180°), then average face
/// normals by area. Run before UV projection to smooth across texture seams.
pub fn compute_normals_split(m: &mut Mesh, angle_deg: f64) -> Result<()> {
    check("angle_deg", angle_deg, (0.0..=180.).contains(&angle_deg))?;
    ensure(indexed(m), DegenerateProfile)?;
    let normals: Vec<_> = faces(m).collect();
    ensure(
        normals.iter().all(|v| v.try_normalize().is_some()),
        DegenerateProfile,
    )?;
    let tris = m.indices.as_chunks::<3>().0;
    let cos = vastu_math::cos(angle_deg.to_radians());
    let mut out = split(m, |a, b| {
        normals[a].normalize().dot(normals[b].normalize()) >= cos - 1e-14
            && tris[a].iter().filter(|i| tris[b].contains(i)).count() == 2
    });
    let mut sums = vec![V::ZERO; out.vertex_count()];
    for (i, &v) in out.indices.iter().enumerate() {
        sums[v as usize] += normals[i / 3];
    }
    ensure(
        sums.iter().all(|s| s.try_normalize().is_some()),
        DegenerateProfile,
    )?;
    out.normals = sums
        .iter()
        .map(|s| s.normalize().as_vec3().into())
        .collect();
    *m = out;
    Ok(())
}

/// World-space box mapping by dominant face axis, in repeats of tile_m metres.
pub fn box_uv(m: &mut Mesh, tile_m: f64) -> Result<()> {
    check("tile_m", tile_m, tile_m > 0.)?;
    ensure(
        indexed(m) && faces(m).all(|v| v.try_normalize().is_some()),
        DegenerateProfile,
    )?;
    let axes: Vec<_> = faces(m).map(|v| v.abs().max_position()).collect();
    let mut out = split(m, |a, b| axes[a] == axes[b]);
    out.uvs = vec![[0.; 2]; out.vertex_count()];
    for (i, &v) in out.indices.iter().enumerate() {
        let [x, y, z] = out.positions[v as usize].map(|x| (x / tile_m) as f32);
        out.uvs[v as usize] = [[y, z], [x, z], [x, y]][axes[i / 3]];
    }
    check(
        "tile_m",
        tile_m,
        out.uvs.as_flattened().iter().all(|x| x.is_finite()),
    )?;
    *m = out;
    Ok(())
}
