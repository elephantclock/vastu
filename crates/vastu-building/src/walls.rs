//! In wall coordinates, each end is a line x = station + slope * y.
//! Mitres meet at the intersections of the two offset wall faces. At a T the
//! continuous wall wins, and at a crossing the smaller ID wins.
use super::*;
use bim::Wall;
use glam::DVec3;

const EPS: f64 = 1e-8;

#[derive(Clone, Copy)]
struct End {
    x: f64,
    slope: f64,
}
impl End {
    fn point(self, y: f64) -> P2 {
        [self.x + self.slope * y, y]
    }
}

fn spans(b: &Building, w: &Wall, h: f64) -> Result<Vec<(End, End)>> {
    let axis = V::from(w.direction());
    let length = w.length();
    let mut start = End { x: 0., slope: 0. };
    let mut end = End {
        x: length,
        slope: 0.,
    };
    let mut cuts = vec![];
    for other in b
        .walls
        .iter()
        .filter(|o| o.level == w.level && o.id != w.id)
    {
        let dir = V::from(other.direction());
        let sin = axis.perp_dot(dir);
        let cos = axis.dot(dir);
        let delta = V::from(other.start) - V::from(w.start);
        if sin.abs() < EPS {
            if axis.perp_dot(delta).abs() < EPS {
                let a = axis.dot(delta);
                let z = a + cos * other.length();
                if a.min(z) < length - EPS && a.max(z) > EPS {
                    return Err(Failure::Invalid(format!(
                        "collinear overlap with {}. Split the coincident walls.",
                        other.id
                    )));
                }
            }
            continue;
        }
        let x = delta.perp_dot(dir) / sin;
        let u = delta.perp_dot(axis) / sin;
        if x < -EPS || x > length + EPS || u < -EPS || u > other.length() + EPS {
            continue;
        }
        let half = wall_type(b, other)?.thickness() / 2.;
        let own_end = x < EPS || x > length - EPS;
        let other_end = u < EPS || u > other.length() - EPS;
        if other_end {
            if own_end {
                let sign = if (x < EPS) == (u < EPS) { 1. } else { -1. };
                let slope = (cos + sign * half / h) / sin;
                if x < EPS {
                    start.slope = slope;
                } else {
                    end.slope = slope;
                }
            }
        } else if own_end || w.id > other.id {
            let reach = half / sin.abs();
            cuts.push((
                End {
                    x: x - reach,
                    slope: cos / sin,
                },
                End {
                    x: x + reach,
                    slope: cos / sin,
                },
            ));
        }
    }
    cuts.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    let mut spans = vec![];
    for (left, right) in cuts {
        if left.x > start.x + EPS {
            spans.push((start, left));
        }
        if right.x > start.x {
            start = right;
        }
    }
    if end.x > start.x + EPS {
        spans.push((start, end));
    }
    if spans.is_empty()
        || spans
            .iter()
            .any(|(a, z)| z.x - a.x <= (z.slope - a.slope).abs() * h + EPS)
    {
        return Err(Failure::Invalid(
            "junction consumes wall. Lengthen the segment or reduce thickness.".into(),
        ));
    }
    Ok(spans)
}

pub(super) fn wall(out: &mut Output, b: &Building, w: &Wall, id: &str) -> Result<()> {
    let l = level(b, &w.level)?;
    let t = wall_type(b, w)?;
    let half = t.thickness() / 2.;
    let height = w.height.unwrap_or(l.height);
    if half <= 0.
        || t.layers.len() > u16::MAX as usize
        || t.layers.iter().any(|l| l.thickness <= 0.)
    {
        return Err(Failure::Invalid(
            "use 1 to 65535 positive wall layers".into(),
        ));
    }
    let mut solid = Mesh::default();
    for (a, z) in spans(b, w, half)? {
        solid.append(&prism(
            &[a.point(-half), z.point(-half), z.point(half), a.point(half)],
            0.,
            height,
            &t.layers[0].material,
        )?);
    }
    let doors = b
        .doors
        .iter()
        .filter(|d| d.wall == w.id)
        .map(|d| (&d.id, d.offset, d.width, 0., d.height));
    let windows = b
        .windows
        .iter()
        .filter(|d| d.wall == w.id)
        .map(|d| (&d.id, d.offset, d.width, d.sill, d.height));
    let mut cutters = vec![];
    // A pocket door slides into the wall thickness, so give the leaf a cavity.
    // It starts inside the opening cutter so both cuts merge cleanly.
    for d in b
        .doors
        .iter()
        .filter(|d| d.wall == w.id && d.operation == bim::DoorOperation::Pocket)
    {
        let right = d.offset + d.width / 2.;
        cutters.push(Cutter {
            id: format!("{}/pocket", d.id),
            mesh: block(
                [right - 0.05, -0.04, 0.005],
                [right + d.width * 0.32 + 0.02, 0.04, d.height],
                "",
            )?,
        });
    }
    for (name, x, width, z, rise) in doors.chain(windows) {
        let depth = half + 0.05;
        let min = [x - width / 2., -depth, if z == 0. { -0.05 } else { z }];
        let max = [x + width / 2., depth, z + rise];
        cutters.push(Cutter {
            id: name.clone(),
            mesh: block(min, max, "")?,
        });
    }
    let cut = subtract(solid, cutters)?;
    let mesh = layers(cut, t)?;
    out.add(
        id,
        mesh,
        at(
            w.start,
            l.elevation + w.base_offset,
            V::from(w.direction()).to_angle().to_degrees(),
        ),
    )
}

// Split the exterior skin, including reveals and caps, at every layer plane.
// Internal coincident faces would give the wall four-valent (non-manifold) edges.
fn layers(mut mesh: Mesh, t: &bim::WallType) -> Result<Mesh> {
    if t.layers.len() == 1 {
        return Ok(mesh);
    }
    let mut result = Mesh::default();
    let mut upper = t.thickness() / 2.;
    for (slot, layer) in t.layers.iter().enumerate() {
        let lower = upper - layer.thickness;
        result.material_slots.push(layer.material.clone());
        for tri in mesh.indices.as_chunks::<3>().0 {
            let points = tri.map(|i| DVec3::from(mesh.positions[i as usize]));
            let poly = clip(&clip(&points, upper, 1.), lower, -1.);
            for i in 2..poly.len() {
                let start = result.vertex_count() as u32;
                result.positions.extend([
                    poly[0].to_array(),
                    poly[i - 1].to_array(),
                    poly[i].to_array(),
                ]);
                result.indices.extend([start, start + 1, start + 2]);
                result.triangle_slots.push(slot as u16);
            }
        }
        upper = lower;
    }
    mesh = result;
    vastu_geom::weld(&mut mesh, 1e-9)?;
    Ok(mesh)
}

fn clip(points: &[DVec3], y: f64, sign: f64) -> Vec<DVec3> {
    let mut result = vec![];
    for (i, &a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        let da = (a.y - y) * sign;
        let db = (b.y - y) * sign;
        if da <= 1e-10 {
            result.push(a);
        }
        if (da > 1e-10 && db < -1e-10) || (db > 1e-10 && da < -1e-10) {
            result.push(a.lerp(b, da / (da - db)));
        }
    }
    result
}
