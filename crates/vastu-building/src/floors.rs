use super::*;
use geo::{Polygon, Relate};

fn plate(outline: &[P2], holes: &[Vec<P2>], bottom: f64, top: f64, mat: &str) -> Result<Mesh> {
    let mut cutters = vec![];
    for (i, hole) in holes.iter().enumerate() {
        cutters.push(Cutter {
            id: format!("hole_{i}"),
            mesh: prism(hole, bottom - 0.1, top + 0.1, "")?,
        });
    }
    subtract(prism(outline, bottom, top, mat)?, cutters)
}

pub(super) fn slab(out: &mut Output, b: &Building, s: &bim::Slab, id: &str) -> Result<()> {
    let top = level(b, &s.level)?.elevation + s.top;
    out.add(
        id,
        plate(&s.outline, &s.holes, top - s.thickness, top, &s.material)?,
        Transform::IDENTITY,
    )
}

fn edges(points: &[P2]) -> impl Iterator<Item = (V, V)> + '_ {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(&a, &z)| (a.into(), z.into()))
}

pub(super) fn roof(out: &mut Output, b: &Building, r: &bim::Roof, id: &str) -> Result<()> {
    let z = level(b, &r.level)?.elevation;
    let bim::RoofKind::Flat {
        fall,
        parapet_height,
    } = r.kind
    else {
        return Err(Failure::Invalid(
            "pitched roof geometry is unsupported. Use a flat roof.".into(),
        ));
    };
    // A co-located structural slab supplies the stair well and supports the
    // tapered weathering course. With no slab, the roof is itself the deck.
    let support = b
        .slabs
        .iter()
        .find(|s| s.level == r.level && s.outline == r.outline);
    let top = z + support.map_or(0., |s| s.top + r.thickness);
    let mut deck = plate(
        &r.outline,
        support.map_or(&[], |s| &s.holes),
        top - r.thickness,
        top,
        &r.material,
    )?;
    let low = deck.bounds().min[1];
    for p in &mut deck.positions {
        if (p[2] - top).abs() < 1e-8 {
            p[2] += fall * (p[1] - low);
        }
    }
    out.add(id, deck, Transform::IDENTITY)?;
    if parapet_height > 0. {
        // Intersect adjacent offset lines to mitre both edges of the coping.
        let mut corners = vec![];
        for (i, (a, z)) in edges(&r.outline).enumerate() {
            let prev = V::from(r.outline[(i + r.outline.len() - 1) % r.outline.len()]);
            let bisector = ((a - prev).normalize() + (z - a).normalize()).perp();
            let offset = bisector * 0.1 / bisector.dot((z - a).normalize().perp());
            corners.push([(a - offset).to_array(), (a + offset).to_array()]);
        }
        for (i, a) in corners.iter().enumerate() {
            let end = corners[(i + 1) % corners.len()];
            let ring = [a[0], end[0], end[1], a[1]];
            out.add(
                &format!("{id}/parapet_{i}"),
                prism(&ring, top, top + parapet_height, &r.material)?,
                Transform::IDENTITY,
            )?;
        }
    }
    Ok(())
}

fn penetrating_holes(b: &Building, r: &bim::Room, z: f64) -> Result<Vec<Vec<P2>>> {
    let shape = Polygon::new(r.boundary.clone().into(), vec![]);
    let mut holes = vec![];
    for slab in &b.slabs {
        if (level(b, &slab.level)?.elevation + slab.top - z).abs() > 1e-6 {
            continue;
        }
        for h in &slab.holes {
            let relation = shape.relate(&Polygon::new(h.clone().into(), vec![]));
            if relation.is_intersects() && !relation.is_touches() {
                holes.push(h.clone());
            }
        }
    }
    Ok(holes)
}

pub(super) fn room(out: &mut Output, b: &Building, r: &bim::Room, id: &str) -> Result<()> {
    use bim::RoomUse::*;
    let l = level(b, &r.level)?;
    let z = l.elevation;
    let mat = r.floor_finish.as_deref().unwrap_or(match r.room_use {
        Bedroom | MasterBedroom => "wood",
        Majlis | Entrance | Living | Family => "marble_floor",
        _ => "tiles_floor",
    });
    let holes = penetrating_holes(b, r, z)?;
    out.add(
        id,
        plate(&r.boundary, &holes, z, z + 0.01, mat)?,
        Transform::IDENTITY,
    )?;
    if let Some(h) = r.ceiling_height {
        let holes = penetrating_holes(b, r, z + l.height)?;
        out.add(
            &format!("ceiling/{}", r.id),
            plate(&r.boundary, &holes, z + h, z + h + 0.015, "plaster")?,
            Transform::IDENTITY,
        )?;
    }
    for (i, (a, end)) in edges(&r.boundary).enumerate() {
        let axis = (end - a).normalize();
        let length = (end - a).length();
        let pose = at(a.into(), z, axis.to_angle().to_degrees());
        for w in b.walls.iter().filter(|w| w.level == r.level) {
            let p = V::from(w.start) - a;
            let q = V::from(w.end) - a;
            if p.perp_dot(axis).abs() > 0.005001 || q.perp_dot(axis).abs() > 0.005001 {
                continue;
            }
            let mut left = p.dot(axis).min(q.dot(axis)).max(0.);
            let right = p.dot(axis).max(q.dot(axis)).min(length);
            if left >= right {
                continue;
            }
            let y = wall_type(b, w)?.thickness() / 2.;
            let mut gaps: Vec<_> = b
                .doors
                .iter()
                .filter(|d| d.wall == w.id)
                .map(|d| {
                    let x = (V::from(w.point_at(d.offset)) - a).dot(axis);
                    (x - d.width / 2. - 0.075, x + d.width / 2. + 0.075)
                })
                .collect();
            gaps.sort_by(|a, b| a.0.total_cmp(&b.0));
            gaps.push((right, right));
            for (j, (lo, hi)) in gaps.into_iter().enumerate() {
                if lo.min(right) > left + 1e-6 {
                    out.block(
                        &format!("{id}/skirting_{i}_{}_{j}", w.id),
                        pose,
                        mat,
                        [left, y, 0.01],
                        [lo.min(right), y + 0.018, 0.115],
                    )?;
                }
                left = left.max(hi);
            }
        }
    }
    Ok(())
}

pub(super) fn stair(out: &mut Output, b: &Building, s: &bim::Stair, id: &str) -> Result<()> {
    use bim::StairKind::*;
    let z = level(b, &s.from_level)?.elevation;
    let rise = s
        .riser_height(&b.levels)
        .filter(|&v| v > 0.)
        .ok_or_else(|| Failure::Invalid("check stair levels and riser count".into()))?;
    if !(2..=65536).contains(&s.risers) {
        return Err(Failure::Invalid("use 2 to 65536 risers".into()));
    }
    let pose = at(s.origin, z, s.direction_deg);
    let half = s.width / 2.;
    let first = if s.kind == Straight {
        s.risers
    } else {
        s.risers / 2
    };
    let run = f64::from(first) * s.going;
    let mid = f64::from(first) * rise;
    let depth = s.landing_depth;
    let mut flight = pose;
    for i in 0..s.risers {
        if i == first {
            let (turn, far) = match s.kind {
                DogLeg => (at([run, s.width], 0., 180.), 3. * half),
                LShaped => (at([run + depth / 2., half], 0., 90.), half),
                Straight => unreachable!(),
            };
            out.block(
                &format!("{id}/landing"),
                pose,
                &s.material,
                [run, -half, mid - 0.16],
                [run + depth, far, mid],
            )?;
            flight = pose.mul(&turn);
        }
        let k = if i < first { i } else { i - first };
        let x = f64::from(k) * s.going;
        let h = f64::from(i) * rise;
        let name = if i == 0 {
            id.into()
        } else {
            format!("{id}/tread_{i}")
        };
        out.block(
            &name,
            flight,
            &s.material,
            [x, -half, h],
            [x + s.going, half, h + rise],
        )?;
        if i % 2 == 0 {
            out.block(
                &format!("{id}/post_{i}"),
                flight,
                "aluminium",
                [x + 0.015, -half + 0.02, h + rise],
                [x + 0.04, -half + 0.045, h + rise + 0.9],
            )?;
        }
    }
    for (i, (base, count, frame)) in [(0., first, pose), (mid, s.risers - first, flight)]
        .into_iter()
        .enumerate()
    {
        if count == 0 {
            continue;
        }
        let mut rail = block(
            [0., -half + 0.005, 0.],
            [f64::from(count) * s.going, -half + 0.06, 0.06],
            "wood_door",
        )?;
        for p in &mut rail.positions {
            p[2] += base + rise + 0.86 + p[0] * rise / s.going;
        }
        out.add(&format!("{id}/rail_{i}"), rail, frame)?;
    }
    Ok(())
}
