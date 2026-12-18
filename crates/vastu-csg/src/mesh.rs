//! Triangle contract validation and reconstruction from convex fragments.
use std::collections::BTreeMap;
use vastu_mesh::{Aabb, Mesh};

use super::bsp::{EPS, Face, Point, Solid, Vertex, cross, dot, sub};
use super::{BoolDiagnostic, CsgError, Result};

fn check_buffers(mesh: &Mesh, at: &str) -> Result<()> {
    let vertex_count = mesh.vertex_count();
    let wrong_length = |n| n != 0 && n != vertex_count;
    let invalid = |reason: &str| CsgError::Invalid(format!("{at} ({reason})"));
    if !mesh.indices.len().is_multiple_of(3) {
        return Err(invalid("incomplete triangle"));
    }
    if mesh.indices.iter().any(|&i| i as usize >= vertex_count) {
        return Err(invalid("vertex index out of range"));
    }
    if wrong_length(mesh.uvs.len()) || wrong_length(mesh.normals.len()) {
        return Err(invalid("attribute count differs from vertex count"));
    }
    if !mesh.triangle_slots.is_empty() && mesh.triangle_slots.len() != mesh.triangle_count() {
        return Err(invalid("expected one material slot per triangle"));
    }
    let slot_count = mesh.material_slots.len().max(1);
    if mesh
        .triangle_slots
        .iter()
        .any(|&s| s as usize >= slot_count)
    {
        return Err(invalid("material index out of range"));
    }
    let attributes = mesh
        .uvs
        .iter()
        .flatten()
        .chain(mesh.normals.iter().flatten());
    if mesh.positions.iter().flatten().any(|x| !x.is_finite())
        || attributes.into_iter().any(|x| !x.is_finite())
    {
        return Err(invalid("non-finite vertex data"));
    }
    Ok(())
}

fn norm2(a: Point) -> f64 {
    dot(a, a)
}

fn area_vector([a, b, c]: [Point; 3]) -> Point {
    cross(sub(b, a), sub(c, a))
}

// Attribute seams can duplicate positions. Require exact agreement after
// reconstruction, allowing the two floating-point representations of zero.
fn position_key(p: Point) -> [u64; 3] {
    p.map(|x| (x + 0.0).to_bits())
}

pub(super) fn validate(mesh: &Mesh, at: &str, cutter: Option<&str>) -> Result<f64> {
    check_buffers(mesh, at)?;
    let Some(&first) = mesh.indices.first() else {
        return Err(CsgError::Volume(at.into()));
    };
    // Referencing a point on the surface reduces cancellation far from world zero.
    let origin = mesh.positions[first as usize];
    let mut edges = BTreeMap::<_, Vec<_>>::new();
    let mut six_volume = 0.0;
    for (i, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        let points = tri.map(|index| mesh.positions[index as usize]);
        let normal = area_vector(points);
        let length = norm2(normal).sqrt();
        if !length.is_finite() || length <= EPS * EPS {
            return Err(CsgError::Degenerate(at.into(), i));
        }
        six_volume += dot(sub(points[0], origin), normal);
        let [a, b, c] = points.map(position_key);
        for (x, y) in [(a, b), (b, c), (c, a)] {
            edges
                .entry((x.min(y), x.max(y)))
                .or_default()
                .push((i as u32, x < y));
        }
    }

    let mut faces: Vec<_> = edges
        .values()
        .filter(|uses| uses.len() != 2 || uses[0].1 == uses[1].1)
        .flatten()
        .map(|&(face, _)| face)
        .collect();
    if !faces.is_empty() {
        faces.sort_unstable();
        faces.dedup();
        return Err(CsgError::NonWatertight(BoolDiagnostic {
            code: "E-BOOL-002",
            cutter: cutter.map(String::from),
            faces,
            message: format!("{at} is not watertight. Close gaps and correct face winding."),
        }));
    }
    let volume = six_volume / 6.0;
    if !volume.is_finite() || volume <= 0.0 {
        return Err(CsgError::Volume(at.into()));
    }
    Ok(volume)
}

pub(super) fn read(mesh: &Mesh, at: &str, cutter: Option<&str>) -> Result<(Solid, f64)> {
    let volume = validate(mesh, at, cutter)?;
    let mut solid = Vec::with_capacity(mesh.triangle_count());
    for (i, tri) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
        let vertices = tri.map(|j| {
            let j = j as usize;
            let uv = mesh.uvs.get(j).copied().unwrap_or_default();
            Vertex {
                position: mesh.positions[j],
                uv: uv.map(f64::from),
            }
        });
        let normal = area_vector(vertices.map(|v| v.position));
        let length = norm2(normal).sqrt();
        solid.push(Face {
            vertices: vertices.to_vec(),
            normal: normal.map(|x| x / length),
            slot: mesh.slot_of(i),
        });
    }
    Ok((solid, volume))
}

// Sweep the longest axis. Both welding and edge splitting can skip points
// outside their interval, especially on a long wall with many openings.
fn weld(solid: &mut Solid) -> (usize, Vec<Point>) {
    let mut vertices: Vec<_> = solid
        .iter_mut()
        .flat_map(|face| &mut face.vertices)
        .collect();
    let mut bounds = Aabb::EMPTY;
    for vertex in &vertices {
        bounds.expand(vertex.position);
    }
    let size = bounds.size();
    let axis = (0..3).max_by(|&i, &j| size[i].total_cmp(&size[j])).unwrap();
    vertices.sort_by(|a, b| a.position[axis].total_cmp(&b.position[axis]));

    let mut points: Vec<Point> = vec![];
    let mut start = 0;
    for vertex in vertices {
        let p = vertex.position;
        while start < points.len() && points[start][axis] < p[axis] - EPS {
            start += 1;
        }
        if let Some(&same) = points[start..]
            .iter()
            .find(|&&q| norm2(sub(p, q)) <= EPS * EPS)
        {
            vertex.position = same;
        } else {
            points.push(p);
        }
    }
    (axis, points)
}

// Insert T-junctions before triangulation. Each side interpolates its own UVs
// while using the very same coordinates for the new edge chain.
fn split_edges(face: &Face, axis: usize, points: &[Point]) -> Vec<Vertex> {
    let mut ring = vec![];
    for (a, b) in face.edges() {
        ring.push(a);
        let direction = sub(b.position, a.position);
        let length2 = norm2(direction);
        let low = a.position[axis].min(b.position[axis]) - EPS;
        let high = a.position[axis].max(b.position[axis]) + EPS;
        let start = points.partition_point(|p| p[axis] < low);
        let mut splits = vec![];
        for &point in &points[start..] {
            if point[axis] > high {
                break;
            }
            let t = dot(sub(point, a.position), direction) / length2;
            if t > 0.0 && t < 1.0 {
                let mut vertex = a.mix(b, t);
                if norm2(sub(vertex.position, point)) <= EPS * EPS {
                    vertex.position = point;
                    splits.push((t, vertex));
                }
            }
        }
        splits.sort_by(|a, b| a.0.total_cmp(&b.0));
        ring.extend(splits.into_iter().map(|(_, vertex)| vertex));
    }
    ring
}

fn triangulate(mesh: &mut Mesh, face: &Face, mut ring: Vec<Vertex>) -> Result<()> {
    let limit = mesh.vertex_count().saturating_add(ring.len());
    if limit > u32::MAX as usize {
        return Err(CsgError::Invalid(
            "result exceeds 32-bit vertex indices".into(),
        ));
    }
    let base = mesh.vertex_count() as u32;
    let n = ring.len() as u32;
    if n == 3 {
        mesh.indices.extend([base, base + 1, base + 2]);
    } else {
        // The ring is convex. A centre fan keeps every collinear boundary vertex.
        let centre = ring
            .iter()
            .enumerate()
            .fold(ring[0], |mean, (i, &v)| mean.mix(v, 1.0 / (i + 1) as f64));
        ring.push(centre);
        for i in 0..n {
            mesh.indices
                .extend([base + n, base + i, base + (i + 1) % n]);
        }
    }
    mesh.triangle_slots.resize(mesh.triangle_count(), face.slot);
    for vertex in ring {
        mesh.positions.push(vertex.position);
        mesh.uvs.push(vertex.uv.map(|x| x as f32));
        mesh.normals.push(face.normal.map(|x| x as f32));
    }
    Ok(())
}

pub(super) fn assemble(mut solid: Solid, material_slots: Vec<String>) -> Result<Mesh> {
    let mut mesh = Mesh {
        material_slots,
        ..Mesh::default()
    };
    let (axis, points) = weld(&mut solid);
    for face in solid {
        let ring = split_edges(&face, axis, &points);
        triangulate(&mut mesh, &face, ring)?;
    }
    Ok(mesh)
}
