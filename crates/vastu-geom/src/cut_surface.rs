use std::collections::BTreeMap;

use geo::{
    BooleanOps, BoundingRect, Coord, Intersects, Line, MultiPolygon, Orient, Polygon, Rect,
    TriangulateEarcut,
    algorithm::bool_ops::unary_union,
    line_intersection::{LineIntersection, line_intersection},
};
use glam::{DVec2, DVec3};
use vastu_mesh::Mesh;

use crate::{GeomError, Point, Result, ensure, simple};

/// Subtract world XY polygons from an upward terrain surface.
/// The new rim lies on the original triangles, so heights and material
/// boundaries follow the existing surface. Overlapping exclusions are unioned.
/// Fails on invalid footprints, collapsed geometry or a fully removed surface.
pub fn exclude_xy(surface: &Mesh, footprints: &[Vec<Point>]) -> Result<Mesh> {
    if footprints.is_empty() {
        return Ok(surface.clone());
    }
    validate_surface(surface)?;
    let shapes: Vec<_> = footprints
        .iter()
        .map(|p| simple(p).map(|shape| shape.orient(geo::orient::Direction::Default)))
        .collect::<Result<_>>()?;
    let cut = if shapes.len() == 1 {
        MultiPolygon(shapes)
    } else {
        unary_union(&shapes)
    };
    let bounds = cut.bounding_rect().ok_or(GeomError::DegenerateProfile)?;
    let boundaries: Vec<_> = cut.rings().flat_map(|ring| ring.lines()).collect();
    let mut clipped = Surface {
        mesh: Mesh {
            material_slots: surface.material_slots.clone(),
            ..Default::default()
        },
        vertices: BTreeMap::new(),
    };
    let mut triangles = Vec::new();
    for (i, indices) in surface.indices.as_chunks::<3>().0.iter().enumerate() {
        let indices = indices.map(|v| v as usize);
        let points = indices.map(|v| Coord::from(xy(surface.positions[v])));
        let area = cross(points[0], points[1], points[2]);
        ensure(area > 0. && area.is_finite(), GeomError::DegenerateProfile)?;
        keep_triangles(points, &cut, &bounds, &boundaries, &mut triangles)?;
        for tri in triangles.drain(..) {
            ensure(
                cross(tri[0], tri[1], tri[2]) > 0.,
                GeomError::DegenerateProfile,
            )?;
            for p in tri {
                let weights = if let Some(j) = points.iter().position(|v| *v == p) {
                    std::array::from_fn(|k| f64::from(j == k))
                } else {
                    std::array::from_fn(|j| {
                        cross(points[(j + 1) % 3], points[(j + 2) % 3], p) / area
                    })
                };
                let index = clipped.vertex(surface, indices, p, weights)?;
                clipped.mesh.indices.push(index);
            }
            clipped.mesh.triangle_slots.push(surface.slot_of(i));
        }
    }
    ensure(
        !clipped.mesh.indices.is_empty(),
        GeomError::DegenerateProfile,
    )?;
    Ok(clipped.mesh)
}

fn validate_surface(surface: &Mesh) -> Result<()> {
    let vertices = surface.vertex_count();
    ensure(
        crate::mesh::indexed(surface)
            && (surface.normals.is_empty() || surface.normals.len() == vertices)
            && (surface.uvs.is_empty() || surface.uvs.len() == vertices)
            && surface.positions.iter().flatten().all(|v| v.is_finite())
            && surface
                .normals
                .iter()
                .flatten()
                .chain(surface.uvs.iter().flatten())
                .all(|v| v.is_finite()),
        GeomError::DegenerateProfile,
    )
}

struct Surface {
    mesh: Mesh,
    vertices: BTreeMap<[u64; 2], u32>,
}

impl Surface {
    fn vertex(
        &mut self,
        source: &Mesh,
        indices: [usize; 3],
        p: Coord,
        weights: [f64; 3],
    ) -> Result<u32> {
        let key = [p.x, p.y].map(|v| if v == 0. { 0 } else { v.to_bits() });
        if let Some(&index) = self.vertices.get(&key) {
            return Ok(index);
        }
        let index =
            u32::try_from(self.mesh.vertex_count()).map_err(|_| GeomError::DegenerateProfile)?;
        let z: f64 = (0..3)
            .map(|j| weights[j] * source.positions[indices[j]][2])
            .sum();
        ensure(z.is_finite(), GeomError::DegenerateProfile)?;
        self.mesh.positions.push([p.x, p.y, z]);
        if !source.normals.is_empty() {
            let normal: DVec3 = (0..3)
                .map(|j| weights[j] * DVec3::from(source.normals[indices[j]].map(f64::from)))
                .sum();
            self.mesh.normals.push(
                normal
                    .try_normalize()
                    .ok_or(GeomError::DegenerateProfile)?
                    .as_vec3()
                    .into(),
            );
        }
        if !source.uvs.is_empty() {
            self.mesh.uvs.push(std::array::from_fn(|axis| {
                (0..3)
                    .map(|j| weights[j] * f64::from(source.uvs[indices[j]][axis]))
                    .sum::<f64>() as f32
            }));
        }
        self.vertices.insert(key, index);
        Ok(index)
    }
}

fn keep_triangles(
    points: [Coord; 3],
    cut: &MultiPolygon,
    bounds: &Rect,
    boundaries: &[Line],
    output: &mut Vec<[Coord; 3]>,
) -> Result<()> {
    let [a, b, c] = points;
    let face = Polygon::new(vec![a, b, c, a].into(), vec![]);
    let rect = face.bounding_rect().ok_or(GeomError::DegenerateProfile)?;
    if !rect.intersects(bounds) || !cut.intersects(&face) {
        output.push(points);
        return Ok(());
    }
    let edges = source_edges(points, boundaries);
    // Geo's floating overlay snaps through an integer grid internally.
    // Recover each overlay vertex from its exact input or edge intersection.
    let span = (rect.max().x.max(bounds.max().x) - rect.min().x.min(bounds.min().x))
        .max(rect.max().y.max(bounds.max().y) - rect.min().y.min(bounds.min().y));
    let snap = span * 2e-8;
    let candidates: Vec<_> = edges
        .iter()
        .flat_map(|e| e.iter().copied())
        .chain(
            boundaries
                .iter()
                .map(|e| e.start)
                .filter(|p| rect.intersects(p)),
        )
        .collect();
    for kept in face.difference(cut) {
        let triangulation = kept.earcut_triangles_raw();
        let exact = triangulation
            .vertices
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&p| snap_vertex(Coord::from(p), &candidates, snap))
            .collect::<Result<Vec<_>>>()?;
        for tri in triangulation.triangle_indices.as_chunks::<3>().0 {
            let mut tri = tri.map(|j| exact[j]);
            if cross(tri[0], tri[1], tri[2]) < 0. {
                tri.swap(1, 2);
            }
            stitch(tri, &edges, output);
        }
    }
    Ok(())
}

fn snap_vertex(p: Coord, candidates: &[Coord], tolerance: f64) -> Result<Coord> {
    let uv = |p: Coord| DVec2::new(p.x, p.y);
    candidates
        .iter()
        .copied()
        .map(|q| ((uv(q) - uv(p)).length_squared(), q))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .filter(|(d, _)| *d <= tolerance * tolerance)
        .map(|(_, q)| q)
        .ok_or(GeomError::DegenerateProfile)
}

fn xy(p: [f64; 3]) -> Point {
    [p[0], p[1]]
}

fn cross(a: Coord, b: Coord, c: Coord) -> f64 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

fn source_edges(points: [Coord; 3], boundaries: &[Line]) -> [Vec<Coord>; 3] {
    std::array::from_fn(|i| {
        let (mut a, mut b) = (points[i], points[(i + 1) % 3]);
        // Both incident faces use the same edge orientation for intersections.
        if (a.x, a.y) > (b.x, b.y) {
            std::mem::swap(&mut a, &mut b);
        }
        let edge = Line::new(a, b);
        let mut hits = vec![a, b];
        for line in boundaries {
            match line_intersection(edge, *line) {
                Some(LineIntersection::SinglePoint { intersection, .. }) => hits.push(intersection),
                Some(LineIntersection::Collinear { intersection }) => {
                    hits.extend([intersection.start, intersection.end]);
                }
                None => {}
            }
        }
        hits.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
        hits.dedup();
        hits
    })
}

// Earcut can omit points on a straight segment. Reinsert shared source-edge
// crossings before emitting triangles to avoid T-junctions at a tangent cut.
fn stitch(tri: [Coord; 3], edges: &[Vec<Coord>; 3], output: &mut Vec<[Coord; 3]>) {
    let mut ring = Vec::new();
    for i in 0..3 {
        let (a, b) = (tri[i], tri[(i + 1) % 3]);
        ring.push(a);
        for edge in edges {
            let (Some(first), Some(last)) = (
                edge.iter().position(|&p| p == a),
                edge.iter().position(|&p| p == b),
            ) else {
                continue;
            };
            if first < last {
                ring.extend(edge[first + 1..last].iter().copied());
            } else {
                ring.extend(edge[last + 1..first].iter().rev().copied());
            }
            break;
        }
    }
    if ring.len() == 3 {
        output.push(tri);
    } else {
        let center = Coord {
            x: tri[0].x + ((tri[1].x - tri[0].x) + (tri[2].x - tri[0].x)) / 3.,
            y: tri[0].y + ((tri[1].y - tri[0].y) + (tri[2].y - tri[0].y)) / 3.,
        };
        output.extend((0..ring.len()).map(|i| [center, ring[i], ring[(i + 1) % ring.len()]]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slope() -> Mesh {
        Mesh {
            positions: vec![
                [0., 0., 0.],
                [10., 0., 10.],
                [0., 10., 20.],
                [10., 10., 30.],
            ],
            indices: vec![0, 1, 2, 3, 2, 1],
            normals: vec![[-0.4082483, -0.8164966, 0.4082483]; 4],
            uvs: vec![[0., 0.], [1., 0.], [0., 1.], [1., 1.]],
            material_slots: vec!["sand".into(), "grass".into()],
            triangle_slots: vec![0, 1],
        }
    }

    #[test]
    fn rims_preserve_slopes_and_stitch_along_shared_edges() {
        for start in [1.0, 1.125, 3.5, 5.0, 5.75, 6.0, 6.625] {
            let end = start + 2.;
            let mesh = exclude_xy(
                &slope(),
                &[vec![[start, 3.], [end, 3.], [end, 5.], [start, 5.]]],
            )
            .unwrap();
            let mut edges = BTreeMap::new();
            let mut area = 0.;
            for tri in mesh.indices.as_chunks::<3>().0 {
                let [a, b, c] = tri.map(|i| Coord::from(xy(mesh.positions[i as usize])));
                area += cross(a, b, c) / 2.;
                for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                    *edges.entry([a.min(b), a.max(b)]).or_insert(0) += 1;
                }
            }
            assert!((area - 96.).abs() < 1e-10);
            for ([a, b], count) in edges {
                assert!(count <= 2);
                if count == 1 {
                    let [a, b] = [a, b].map(|i| mesh.positions[i as usize]);
                    let on = |axis: usize, coord: f64| {
                        [a, b].iter().all(|p| (p[axis] - coord).abs() < 1e-10)
                    };
                    assert!(
                        on(0, 0.)
                            || on(0, 10.)
                            || on(1, 0.)
                            || on(1, 10.)
                            || on(0, start)
                            || on(0, end)
                            || on(1, 3.)
                            || on(1, 5.),
                        "crack at {a:?}–{b:?}"
                    );
                }
            }
            for (i, &[x, y, z]) in mesh.positions.iter().enumerate() {
                assert!((x + 2. * y - z).abs() < 1e-10);
                assert!((f64::from(mesh.uvs[i][0]) - x / 10.).abs() < 1e-7);
            }
            assert!(mesh.triangle_slots.contains(&0) && mesh.triangle_slots.contains(&1));
        }
    }

    #[test]
    fn exclusion_unions_mixed_winding_and_rejects_invalid_polygons() {
        let a = vec![[2., 2.], [6., 2.], [6., 6.], [2., 6.]];
        let b = vec![[4., 4.], [4., 8.], [8., 8.], [8., 4.]];
        let cut = exclude_xy(&slope(), &[a, b]).unwrap();
        let area: f64 = cut
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|tri| {
                let [a, b, c] = tri.map(|i| Coord::from(xy(cut.positions[i as usize])));
                cross(a, b, c) / 2.
            })
            .sum();
        assert!((area - 72.).abs() < 1e-9);
        assert!(exclude_xy(&slope(), &[vec![[2., 2.], [6., 6.], [2., 6.], [6., 2.]]]).is_err());
        assert!(
            exclude_xy(
                &slope(),
                &[vec![[-1., -1.], [11., -1.], [11., 11.], [-1., 11.]]]
            )
            .is_err()
        );
    }
}
