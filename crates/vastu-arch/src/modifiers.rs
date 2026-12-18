use std::collections::BTreeSet;

use glam::DMat4;

use vastu_geom::box_uv;
use vastu_mesh::Transform;

use crate::{Built, Result, at, check_count, check_solid, invalid, require};

/// Increment from one placement to the next.
#[derive(Clone, Copy, Debug)]
pub enum ArrayStep {
    /// World-space displacement in metres.
    Spacing([f64; 3]),
    /// Degrees around the world Z axis.
    Angle(f64),
}

// Suffix the structure ID, preserving all child paths and cutter ownership.
fn renamed(id: &str, suffix: &str) -> String {
    match id.split_once('/') {
        Some((root, tail)) => format!("{root}{suffix}/{tail}"),
        None => format!("{id}{suffix}"),
    }
}

fn validate(built: &Built) -> Result<BTreeSet<String>> {
    require(
        !built.parts.is_empty(),
        "modifier",
        "supply a structure with at least one part",
    )?;
    let mut ids = BTreeSet::new();
    for part in &built.parts {
        require(
            ids.insert(part.id.clone()),
            &part.id,
            "give each part a unique ID",
        )?;
        check_solid(&part.id, &part.mesh)?;
    }
    for cutter in &built.cutters {
        require(
            ids.insert(cutter.id.clone()),
            &cutter.id,
            "give each opening a unique ID",
        )?;
        require(
            built
                .parts
                .iter()
                .any(|p| p.id == cutter.target_part && p.cut),
            &cutter.id,
            "target an existing cuttable part",
        )?;
        check_solid(&cutter.id, &cutter.mesh)?;
    }
    Ok(ids)
}

fn copies(built: &Built, placements: impl Iterator<Item = (String, Transform)>) -> Result<Built> {
    let mut ids = validate(built)?;
    let mut out = built.clone();
    for (suffix, transform) in placements {
        for mut part in built.parts.iter().cloned() {
            part.id = renamed(&part.id, &suffix);
            require(
                ids.insert(part.id.clone()),
                &part.id,
                "choose distinct structure IDs before instancing",
            )?;
            part.mesh.transform(&transform);
            check_solid(&part.id, &part.mesh)?;
            at(&part.id, box_uv(&mut part.mesh, 1.))?;
            out.parts.push(part);
        }
        for mut cutter in built.cutters.iter().cloned() {
            cutter.id = renamed(&cutter.id, &suffix);
            require(
                ids.insert(cutter.id.clone()),
                &cutter.id,
                "choose distinct cutter IDs before instancing",
            )?;
            cutter.target_part = renamed(&cutter.target_part, &suffix);
            cutter.transform(&transform);
            check_solid(&cutter.id, &cutter.mesh)?;
            out.cutters.push(cutter);
        }
    }
    Ok(out)
}

// Conjugate a repeat transform into the authored frame. The identity
// fast path preserves the exact legacy coordinates of world-space copies.
fn in_frame(frame: Transform) -> Result<impl Fn(Transform) -> Transform> {
    let m = DMat4::from_cols_array_2d(&frame.cols);
    let inverse = m.inverse();
    require(
        inverse.is_finite(),
        "repeat",
        "use a finite invertible frame",
    )?;
    let inverse = Transform {
        cols: inverse.to_cols_array_2d(),
    };
    Ok(move |step| {
        if frame == Transform::IDENTITY {
            step
        } else {
            frame.mul(&step).mul(&inverse)
        }
    })
}

/// Retain the original and reflect the assembly across world coordinate planes.
pub fn mirror<'a>(built: &Built, axes: impl AsRef<[&'a str]>) -> Result<Built> {
    mirror_in_frame(built, axes, Transform::IDENTITY)
}

/// Retain the original and reflect the assembly in the specified coordinate frame.
/// Copies include each nonempty subset of the requested axes in XYZ bit order.
pub fn mirror_in_frame<'a>(
    built: &Built,
    axes: impl AsRef<[&'a str]>,
    frame: Transform,
) -> Result<Built> {
    let into_world = in_frame(frame)?;
    let mut mask = 0;
    let names = ["x", "y", "z"];
    for &axis in axes.as_ref() {
        let index = names
            .iter()
            .position(|&name| name == axis)
            .ok_or_else(|| invalid("mirror", "choose the x, y or z axis"))?;
        let bit = 1 << index;
        require(
            mask & bit == 0,
            "mirror",
            "specify each mirror axis only once",
        )?;
        mask |= bit;
    }
    require(mask != 0, "mirror", "specify at least one axis")?;
    let placements = (1..8).filter(|bits| mask & bits == *bits).map(|bits| {
        let mut suffix = String::from("_m");
        let scale = std::array::from_fn(|axis| {
            if bits & (1 << axis) == 0 {
                1.
            } else {
                suffix.push_str(names[axis]);
                -1.
            }
        });
        (suffix, into_world(Transform::scale(scale)))
    });
    copies(built, placements)
}

/// Repeat an assembly in world coordinates, counting the original as placement zero.
pub fn array(built: &Built, count: usize, step: ArrayStep) -> Result<Built> {
    array_in_frame(built, count, step, Transform::IDENTITY)
}

/// Repeat using the specified frame's axes and origin. Copies end in
/// `_a1`, `_a2`, etc. Steps are evaluated from the original to avoid drift.
pub fn array_in_frame(
    built: &Built,
    count: usize,
    step: ArrayStep,
    frame: Transform,
) -> Result<Built> {
    check_count("array", count)?;
    let into_world = in_frame(frame)?;
    let valid = match step {
        ArrayStep::Spacing(v) => v != [0.; 3] && v.into_iter().all(f64::is_finite),
        ArrayStep::Angle(a) => a.is_finite() && a % 360. != 0.,
    };
    require(
        valid,
        "array",
        "use a finite nonzero displacement or rotation",
    )?;
    let placements = (1..count).map(|i| {
        let transform = match step {
            ArrayStep::Spacing(v) => Transform::translation(v.map(|x| x * i as f64)),
            ArrayStep::Angle(a) => Transform::rotation_z_deg(a * i as f64),
        };
        (format!("_a{i}"), into_world(transform))
    });
    copies(built, placements)
}
