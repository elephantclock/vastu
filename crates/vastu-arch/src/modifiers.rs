use std::collections::BTreeSet;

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
            cutter.mesh.transform(&transform);
            check_solid(&cutter.id, &cutter.mesh)?;
            out.cutters.push(cutter);
        }
    }
    Ok(out)
}

/// Retain the original and reflect the entire assembly, including cutters.
/// `["x", "y"]` negates X, Y and both, appending `_mx`, `_my`, `_mxy` to
/// structure IDs in that order, independent of input axis order.
pub fn mirror<'a>(built: &Built, axes: impl AsRef<[&'a str]>) -> Result<Built> {
    let mut mask = 0;
    for &axis in axes.as_ref() {
        let bit = match axis {
            "x" => 1,
            "y" => 2,
            _ => return Err(invalid("mirror", "choose the x or y axis")),
        };
        require(
            mask & bit == 0,
            "mirror",
            "specify each mirror axis only once",
        )?;
        mask |= bit;
    }
    require(mask != 0, "mirror", "specify at least one axis")?;
    let placements = [
        (1, "_mx", [-1., 1., 1.]),
        (2, "_my", [1., -1., 1.]),
        (3, "_mxy", [-1., -1., 1.]),
    ];
    copies(
        built,
        placements
            .into_iter()
            .filter(|(bits, _, _)| mask & bits == *bits)
            .map(|(_, suffix, scale)| (suffix.into(), Transform::scale(scale))),
    )
}

/// Repeat an assembly, counting the original as placement zero. Structure IDs
/// of subsequent copies end in `_a1`, `_a2`, etc. All transforms are evaluated
/// from the original to avoid drift.
pub fn array(built: &Built, count: usize, step: ArrayStep) -> Result<Built> {
    check_count("array", count)?;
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
        (format!("_a{i}"), transform)
    });
    copies(built, placements)
}
