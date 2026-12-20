//! Local joinery axes are along the host, towards its left face, and up.
use super::*;

fn host<'a>(
    b: &'a Building,
    id: &str,
    offset: f64,
    sill: f64,
) -> Result<(&'a bim::Wall, Transform, f64)> {
    let w = b
        .walls
        .iter()
        .find(|w| w.id == id)
        .ok_or_else(|| Failure::Invalid(format!("declare wall '{id}'")))?;
    let z = level(b, &w.level)?.elevation + w.base_offset + sill;
    Ok((
        w,
        at(
            w.point_at(offset),
            z,
            V::from(w.direction()).to_angle().to_degrees(),
        ),
        wall_type(b, w)?.thickness() / 2.,
    ))
}

/// Clearance between the hinge line and the leaf. With the 15 degree opening
/// the rear corner sweeps 0.022 * sin(15) = 5.7 mm back towards the jamb.
const LEAF_GAP: f64 = 0.01;

pub(super) fn door(out: &mut Output, b: &Building, d: &bim::Door, id: &str) -> Result<()> {
    use bim::DoorOperation::*;
    let (wall, pose, depth) = host(b, &d.wall, d.offset, 0.)?;
    let x = d.width / 2.;
    let h = d.height;
    // Casings sit around the aperture, preserving the BIM clear width.
    for (face, y) in [("front", -depth - 0.025), ("back", depth)] {
        for (side, u) in [("left", -x - 0.075), ("right", x)] {
            out.block(
                &format!("{id}/{face}/{side}"),
                pose,
                &d.frame_material,
                [u, y, 0.],
                [u + 0.075, y + 0.025, h],
            )?;
        }
        out.block(
            &format!("{id}/{face}/head"),
            pose,
            &d.frame_material,
            [-x - 0.075, y, h],
            [x + 0.075, y + 0.025, h + 0.075],
        )?;
    }
    let mut swing = 1.;
    if let Some(room) = &d.opens_into {
        let r = b
            .rooms
            .iter()
            .find(|r| &r.id == room)
            .ok_or_else(|| Failure::Invalid(format!("declare room '{room}'")))?;
        let axis = V::from(wall.direction());
        let point = V::from(wall.point_at(d.offset)) + axis.perp() * 0.02;
        use geo::Contains;
        if !geo::Polygon::new(r.boundary.clone().into(), vec![])
            .contains(&geo::Point::new(point.x, point.y))
        {
            swing = -1.;
        }
    }
    let sliding = matches!(d.operation, Sliding | Pocket);
    let count = if d.operation == Double { 2 } else { 1 };
    let width = d.width / f64::from(count);
    for i in 0..count {
        let side = if i == 1 || d.operation == SingleRight {
            -1.
        } else {
            1.
        };
        let frame = if sliding {
            at(
                [
                    -x + width * 0.32,
                    if d.operation == Pocket {
                        0.
                    } else {
                        depth + 0.055
                    },
                ],
                0.,
                0.,
            )
        } else {
            at([-x * side, 0.], 0., 15. * side * swing).mul(&Transform::scale([side, 1., 1.]))
        };
        let leaf = pose.mul(&frame);
        let name = if i == 0 {
            id.into()
        } else {
            format!("{id}/second")
        };
        out.block(
            &name,
            leaf,
            &d.leaf_material,
            [LEAF_GAP, -0.022, 0.012],
            [width - LEAF_GAP, 0.022, h - 0.004],
        )?;
        let handle = width * 0.88;
        let z = h.min(2.) * 0.5;
        // Sliding pulls stay on the room side of the leaf and pocket pulls are
        // flush, so neither reaches the wall.
        let (y0, y1) = match d.operation {
            Pocket => (-0.022, 0.022),
            Sliding => (-0.03, 0.06),
            _ => (-0.075, 0.075),
        };
        out.block(
            &format!("{id}/handle_{i}"),
            leaf,
            "gold",
            [handle - 0.055, y0, z - 0.018],
            [handle + 0.055, y1, z + 0.018],
        )?;
        if width > 0.45 && h > 1. {
            for (j, (a, z)) in [(0.15, 0.4 * h), (0.4 * h + 0.1, h - 0.15)]
                .into_iter()
                .enumerate()
            {
                out.block(
                    &format!("{id}/panel_{i}_{j}"),
                    leaf,
                    &d.leaf_material,
                    [0.105, -0.031, a],
                    [width - 0.105, -0.022, z],
                )?;
            }
        }
    }
    Ok(())
}

pub(super) fn window(out: &mut Output, b: &Building, w: &bim::Window, id: &str) -> Result<()> {
    let (_, pose, depth) = host(b, &w.wall, w.offset, w.sill)?;
    let x = w.width / 2.;
    let h = w.height;
    let f = 0.055;
    let mat = &w.frame_material;
    if w.panes == 0 || w.panes > 4096 || (2. * x - f) / f64::from(w.panes) <= f || h <= 2. * f {
        return Err(Failure::Invalid(
            "window too small for frame. Increase size or reduce pane count.".into(),
        ));
    }
    for (name, z) in [("bottom", 0.), ("top", h - f)] {
        out.block(
            &format!("{id}/{name}"),
            pose,
            mat,
            [-x, -0.045, z],
            [x, 0.045, z + f],
        )?;
    }
    let spacing = (2. * x - f) / f64::from(w.panes);
    for i in 0..=w.panes {
        let u = -x + f64::from(i) * spacing;
        out.block(
            &format!("{id}/upright_{i}"),
            pose,
            mat,
            [u, -0.045, f],
            [u + f, 0.045, h - f],
        )?;
        if i < w.panes {
            let pane = if i == 0 {
                id.into()
            } else {
                format!("{id}/pane_{i}")
            };
            let y = if w.operation == bim::WindowOperation::Sliding && i % 2 == 1 {
                0.02
            } else {
                0.
            };
            out.block(
                &pane,
                pose,
                &w.glazing,
                [u + f, y - 0.004, f],
                [u + spacing, y + 0.004, h - f],
            )?;
        }
    }
    for (name, z, overhang) in [("sill", -0.065, 0.09), ("lintel", h, 0.045)] {
        // Project only beyond the wall faces, since the wall is solid here.
        for (face, y0, y1) in [
            ("front", -depth - overhang, -depth),
            ("back", depth, depth + overhang),
        ] {
            out.block(
                &format!("{id}/{name}/{face}"),
                pose,
                "marble_floor",
                [-x - 0.09, y0, z],
                [x + 0.09, y1, z + 0.065],
            )?;
        }
    }
    Ok(())
}

fn room_z(b: &Building, id: &str) -> Result<f64> {
    let r = b
        .rooms
        .iter()
        .find(|r| r.id == id)
        .ok_or_else(|| Failure::Invalid(format!("declare room '{id}'")))?;
    Ok(level(b, &r.level)?.elevation)
}

pub(super) fn fixture(out: &mut Output, b: &Building, f: &bim::Fixture, id: &str) -> Result<()> {
    use bim::FixtureKind::*;
    let pose = at(f.position, room_z(b, &f.room)?, f.rotation_deg);
    let (x, y, z, h) = match f.kind {
        Wc | Bidet => (0.19, 0.32, 0., 0.43),
        Shower => (0.45, 0.45, 0., 0.07),
        Bathtub => (0.38, 0.85, 0., 0.52),
        FloorDrain => (0.06, 0.06, 0., 0.02),
        WashingMachine | Dishwasher => (0.30, 0.30, 0., 0.86),
        _ => (0.30, 0.23, 0.70, 0.86),
    };
    out.block(id, pose, "porcelain_white", [-x, -y, z], [x, y, h])?;
    if f.kind == Wc {
        out.block(
            &format!("{id}/cistern"),
            pose,
            "porcelain_white",
            [-x, 0.15, h],
            [x, y, 0.82],
        )?;
    }
    Ok(())
}

pub(super) fn device(out: &mut Output, b: &Building, d: &bim::Device, id: &str) -> Result<()> {
    let z = match &d.room {
        Some(room) => room_z(b, room)?,
        None => {
            let id = d.level.as_deref().unwrap_or_default();
            level(b, id)?.elevation
        }
    };
    let pose = at(d.position, z + d.height, 0.);
    let size = if matches!(d.kind, bim::DeviceKind::Light { .. }) {
        [0.16, 0.16, 0.032]
    } else {
        [0.07, 0.02, 0.045]
    };
    out.block(id, pose, "porcelain_white", size.map(|x| -x), size)
}

pub(super) fn equipment(
    out: &mut Output,
    b: &Building,
    e: &bim::Equipment,
    id: &str,
) -> Result<()> {
    let [x, y, z] = e.position;
    let pose = at([x, y], level(b, &e.level)?.elevation + z, e.rotation_deg);
    match e.kind {
        bim::EquipmentKind::WaterTank { litres } => {
            let r = vastu_math::cbrt(litres / 1000. / (2. * std::f64::consts::PI));
            let mut tank = vastu_geom::frustum(r, r, 2. * r, 40)?;
            tank.material_slots.push("porcelain_white".into());
            out.add(id, tank, pose)
        }
        bim::EquipmentKind::AcOutdoor { .. } => {
            out.block(
                id,
                pose,
                "porcelain_white",
                [-0.49, -0.19, 0.],
                [0.49, 0.19, 0.79],
            )?;
            for i in 0..9 {
                let z = 0.1 + i as f64 * 0.07;
                out.block(
                    &format!("{id}/vent_{i}"),
                    pose,
                    "aluminium",
                    [-0.41, -0.21, z],
                    [0.38, -0.19, z + 0.027],
                )?;
            }
            Ok(())
        }
        _ => out.block(
            id,
            pose,
            "aluminium",
            [-0.28, -0.08, -0.34],
            [0.28, 0.08, 0.34],
        ),
    }
}
