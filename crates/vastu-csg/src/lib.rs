//! Deterministic solid booleans in metres. Inputs must be closed, outward-wound
//! triangle meshes. Output positions are welded geometrically, with separate
//! corners for flat normals and interpolated UVs. Empty results are errors.
//! Plane classification and geometric welding use a tolerance of 1e-9 m.
//! Features near this scale can collapse and cause a validation error.

mod bsp;
mod mesh;

use bsp::{Op, Solid, combine, parts};
use mesh::{assemble, read, validate};
use vastu_mesh::{Aabb, Mesh};

/// Named operand for batch subtraction.
#[derive(Clone, Debug)]
pub struct Cutter {
    /// Identifier reported in diagnostics.
    pub id: String,
    /// Closed cutting solid in target coordinates.
    pub mesh: Mesh,
}

/// A boolean diagnostic with a corrective action.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
#[error("{code} {message} (faces {faces:?})")]
pub struct BoolDiagnostic {
    /// Stable machine-readable code.
    pub code: &'static str,
    /// Source cutter, when known.
    pub cutter: Option<String>,
    /// Explanation and fix hint.
    pub message: String,
    /// Zero-based triangle indices in the affected mesh.
    pub faces: Vec<u32>,
}

/// Failed input or result validation.
#[derive(Debug, thiserror::Error)]
pub enum CsgError {
    /// Bad buffers, indices or attributes.
    #[error("E-BOOL-003 at {0}. Check finite attributes, buffer lengths and index ranges.")]
    Invalid(String),
    /// A zero-area triangle.
    #[error("E-BOOL-004 at {0} face {1}. Separate collapsed vertices.")]
    Degenerate(String, usize),
    /// Unpaired, inconsistently wound or non-manifold edges.
    #[error(transparent)]
    NonWatertight(BoolDiagnostic),
    /// Includes empty intersection and complete removal.
    #[error("E-BOOL-005 at {0}. Expected positive finite volume. Check winding and solid overlap.")]
    Volume(String),
}

type Result<T> = std::result::Result<T, CsgError>;

/// Triangle counts, excluding intermediate solids.
#[derive(Clone, Debug, PartialEq)]
pub struct BoolStats {
    /// All original operands combined.
    pub input_tris: usize,
    /// Final triangulated result.
    pub output_tris: usize,
}

/// Successful, validated solid and its warnings.
#[derive(Clone, Debug, PartialEq)]
pub struct BoolOutput {
    /// Closed mesh with positive signed volume.
    pub mesh: Mesh,
    /// Warnings in input order.
    pub diagnostics: Vec<BoolDiagnostic>,
    /// Deterministic operation counts.
    pub stats: BoolStats,
}

fn finish(mesh: Mesh, input_tris: usize, diagnostics: Vec<BoolDiagnostic>) -> Result<BoolOutput> {
    validate(&mesh, "result", None)?;
    let stats = BoolStats {
        input_tris,
        output_tris: mesh.triangle_count(),
    };
    Ok(BoolOutput {
        mesh,
        diagnostics,
        stats,
    })
}

/// Merge solids, matching material slots by name.
pub fn union(a: &Mesh, b: &Mesh) -> Result<BoolOutput> {
    binary(a, b, Op::Union)
}

/// Keep the common volume, preferring A on coincident boundaries.
pub fn intersect(a: &Mesh, b: &Mesh) -> Result<BoolOutput> {
    binary(a, b, Op::Intersection)
}

fn binary(a: &Mesh, b: &Mesh, op: Op) -> Result<BoolOutput> {
    let (left, _) = read(a, "left", None)?;
    let (mut right, _) = read(b, "right", None)?;
    let slots = merge_slots(a, b, &mut right)?;
    let mesh = assemble(combine(&left, &right, op), slots)?;
    finish(mesh, left.len() + right.len(), vec![])
}

// Match Mesh::append's implicit unnamed slot and stable first-use ordering
// without copying the geometry or dropping UVs if only one operand has them.
fn merge_slots(a: &Mesh, b: &Mesh, right: &mut Solid) -> Result<Vec<String>> {
    let mut slots = a.material_slots.clone();
    if slots.is_empty() {
        slots.push(String::new());
    }
    let mut remap = Vec::with_capacity(b.material_slots.len().max(1));
    for i in 0..b.material_slots.len().max(1) {
        let name = b.material_slots.get(i).map_or("", String::as_str);
        let index = slots.iter().position(|s| s == name).unwrap_or_else(|| {
            slots.push(name.to_owned());
            slots.len() - 1
        });
        remap.push(u16::try_from(index).map_err(|_| {
            CsgError::Invalid("merged material slots exceed 16-bit indices".into())
        })?);
    }
    for face in right {
        face.slot = remap[face.slot as usize];
    }
    Ok(slots)
}

/// Cut B out of A. New reveal faces have zero UVs and use the material
/// shared by the pierced target faces. For a cavity we consider all target
/// faces. When several slots are possible the reveal uses slot zero.
/// A miss produces W-BOOL-001. Complete removal returns a volume error.
pub fn subtract(a: &Mesh, b: &Mesh) -> Result<BoolOutput> {
    cut(a, [(None, b)])
}

/// Measure each cutter independently against the original target, union all
/// cutters, then subtract once. Each intersection below 1e-9 m³ or 1e-9 of
/// the target volume produces a named warning. Reveals follow [`subtract`].
pub fn subtract_many(target: &Mesh, cutters: &[Cutter]) -> Result<BoolOutput> {
    cut(
        target,
        cutters.iter().map(|c| (Some(c.id.as_str()), &c.mesh)),
    )
}

fn cut<'a>(
    target: &Mesh,
    cutters: impl IntoIterator<Item = (Option<&'a str>, &'a Mesh)>,
) -> Result<BoolOutput> {
    let (wall, volume) = read(target, "target", None)?;
    let mut input = wall.len();
    let mut merged = vec![];
    let mut bounds: Vec<Aabb> = vec![];
    let mut warnings = vec![];
    for (id, mesh) in cutters {
        let at = id.unwrap_or("cutter");
        let (mut solid, _) = read(mesh, at, id)?;
        input += solid.len();
        let removed = measure_cut(&wall, &mut solid, &target.material_slots, id)?;
        if removed < 1e-9 * volume.max(1.0) {
            warnings.push(BoolDiagnostic {
                code: "W-BOOL-001",
                cutter: id.map(String::from),
                faces: vec![],
                message: format!("{at} removes only {removed} m³. Move or enlarge the cutter."),
            });
        }

        // Disjoint closed shells already represent their union. Test each
        // original bound so independent arches can arrive in any order.
        let bb = mesh.bounds();
        if bounds.iter().all(|other| disjoint(other, &bb)) {
            merged.extend(solid);
        } else {
            merged = combine(&merged, &solid, Op::Union);
            let checked = assemble(merged.clone(), target.material_slots.clone())?;
            validate(&checked, &format!("cutter union at {at}"), id)?;
        }
        bounds.push(bb);
    }
    let result = if merged.is_empty() {
        wall
    } else {
        combine(&wall, &merged, Op::Difference)
    };
    let mesh = assemble(result, target.material_slots.clone())?;
    finish(mesh, input, warnings)
}

fn disjoint(a: &Aabb, b: &Aabb) -> bool {
    (0..3).any(|i| a.max[i] < b.min[i] || b.max[i] < a.min[i])
}

// Keep the original cutter geometry until union. Only the volume measurement
// uses its clipped copy, so overlapping cutters are credited independently.
fn measure_cut(
    target: &Solid,
    cutter: &mut Solid,
    slots: &[String],
    id: Option<&str>,
) -> Result<f64> {
    let (mut surface, mut interior) = parts(target, cutter, Op::Intersection);
    let contact = if surface.is_empty() { target } else { &surface };
    let slot = contact[0].slot;
    let reveal = if contact.iter().all(|face| face.slot == slot) {
        slot
    } else {
        0
    };
    for face in cutter.iter_mut().chain(&mut interior) {
        face.slot = reveal;
        for vertex in &mut face.vertices {
            vertex.uv = [0.0; 2];
        }
    }
    surface.extend(interior);
    if surface.is_empty() {
        return Ok(0.0);
    }
    let common = assemble(surface, slots.to_vec())?;
    let at = format!("intersection with {}", id.unwrap_or("cutter"));
    validate(&common, &at, id)
}

#[cfg(test)]
mod tests;
