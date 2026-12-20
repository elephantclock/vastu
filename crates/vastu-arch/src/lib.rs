#![cfg_attr(test, allow(clippy::disallowed_methods))] // test-only expectations; build code uses vastu_math
//! Architectural solids in metres, +Z up. Angles are counterclockwise degrees.
//!
//! Build a structure, then append [`openings()`] to its [`Built::cutters`] using
//! the same parameters as the builder. Apply [`mirror`] and [`array()`] last.
//! The caller unions the applicable cutters before subtracting them from each
//! part. No boolean operations take place here.
//!
//! Procedural counts are limited to 65,536 per expansion. For openings the
//! limit applies to the total cutter count after expanding all dimensions.
//!
//! ```
//! use vastu_arch::{BoxParams, Face, FaceSel, OpeningKind, OpeningSpec, build_box_structure, openings};
//!
//! let block = BoxParams {
//!     id: "gate".into(),
//!     material: "red_sandstone".into(),
//!     size: [6., 2., 5.],
//!     position: [0.; 3],
//!     rotation_z: 0.,
//! };
//! let doorway = OpeningSpec {
//!     id: "entry".into(),
//!     kind: OpeningKind::RoundArch,
//!     face: FaceSel::Named(Face::South),
//!     width: 2.,
//!     z0: -0.1,
//!     spring: 3.,
//!     depth: [-0.1, 2.1],
//!     offsets: vec![],
//!     levels: vec![],
//!     array: None,
//!     frame_steps: vec![],
//!     hood: None,
//! };
//! let mut gate = build_box_structure(&block)?;
//! gate.cutters = openings(&block, &doorway)?;
//! assert!(gate.cutters[0].applies_to(&gate.parts[0]));
//! # Ok::<(), vastu_arch::ArchError>(())
//! ```

use vastu_geom::{GeomError, box_uv, compute_normals_split, is_watertight, signed_volume};
use vastu_mesh::{Mesh, Transform};

mod footprint;
mod masonry;
mod modifiers;
mod openings;
mod stairs;
mod towers;

pub use footprint::*;
pub use masonry::*;
pub use modifiers::*;
pub use openings::*;
pub use stairs::*;
pub use towers::*;
pub use vastu_geom::Profile;

#[cfg(test)]
mod tests;

type Result<T> = std::result::Result<T, ArchError>;

/// Ordered, independently closed solids awaiting the build step's booleans.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Built {
    /// Structure and detail meshes in construction order.
    pub parts: Vec<Part>,
    /// Volumes to merge before subtraction.
    pub cutters: Vec<CutterSpec>,
}

/// One solid, with world-space positions, split normals and metre-scale UVs.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// Hierarchical node path, rooted at the structure ID.
    pub id: String,
    /// Outward CCW triangle list with a named material slot.
    pub mesh: Mesh,
    /// Whether this part participates in opening subtraction.
    pub cut: bool,
}

/// A closed, unshaded volume in the same world coordinates as its target.
#[derive(Clone, Debug, PartialEq)]
pub struct CutterSpec {
    /// Diagnostic path, e.g. `mausoleum/openings/iwan/south/step1`.
    pub id: String,
    /// ID of the main solid. Its cuttable pishtaqs share the same cutter set.
    pub target_part: String,
    /// Facade tangent used to measure the actual cut width.
    pub tangent: [f64; 3],
    /// Solid to subtract.
    pub mesh: Mesh,
}

impl CutterSpec {
    /// Move the cutting solid and its facade axis together.
    pub fn transform(&mut self, transform: &Transform) {
        self.mesh.transform(transform);
        self.tangent = std::array::from_fn(|row| {
            (0..3)
                .map(|axis| transform.cols[axis][row] * self.tangent[axis])
                .sum()
        });
    }

    /// Match the target or its cuttable descendants, excluding disjoint bounds.
    /// A deep opening can pass through both a portal block and the hall behind it.
    pub fn applies_to(&self, part: &Part) -> bool {
        if !part.cut
            || !part
                .id
                .strip_prefix(&self.target_part)
                .is_some_and(|tail| tail.is_empty() || tail.starts_with('/'))
        {
            return false;
        }
        let a = self.mesh.bounds();
        let b = part.mesh.bounds();
        (0..3).all(|i| a.min[i] < b.max[i] && b.min[i] < a.max[i])
    }
}

/// A parameter or construction failure located at a structure or child node.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ArchError {
    /// The specified parameters cannot describe the requested structure.
    #[error("E-GEOM-101 at {node}: {fix}")]
    Invalid {
        /// Node or modifier path.
        node: String,
        /// Constraint and suggested correction.
        fix: &'static str,
    },
    /// A primitive failed construction or mesh validation.
    #[error("at {node}: {source}")]
    Geometry {
        /// Path of the affected solid.
        node: String,
        /// Geometry diagnostic with its original error code and fix.
        #[source]
        source: GeomError,
    },
}

fn invalid(node: &str, fix: &'static str) -> ArchError {
    ArchError::Invalid {
        node: node.into(),
        fix,
    }
}

fn require(ok: bool, node: &str, fix: &'static str) -> Result<()> {
    if ok { Ok(()) } else { Err(invalid(node, fix)) }
}

fn at<T>(node: &str, result: std::result::Result<T, GeomError>) -> Result<T> {
    result.map_err(|source| ArchError::Geometry {
        node: node.into(),
        source,
    })
}

fn check_id(id: &str) -> Result<()> {
    require(
        !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
        if id.is_empty() { "node.id" } else { id },
        "use a nonempty node ID with only lowercase letters, digits and underscores",
    )
}

fn positive(x: f64) -> bool {
    x.is_finite() && x > 0.
}

// Bound user-controlled procedural expansions before allocating or looping.
const MAX_COUNT: usize = 65_536;

fn check_count(node: &str, count: usize) -> Result<()> {
    require(
        (1..=MAX_COUNT).contains(&count),
        node,
        "use between 1 and 65536 elements per expansion",
    )
}

fn check_solid(id: &str, mesh: &Mesh) -> Result<()> {
    // Check indices before signed_volume, which assumes an indexed mesh.
    require(
        is_watertight(mesh) && positive(signed_volume(mesh)),
        id,
        "check dimensions and placement to produce a closed outward solid with positive volume",
    )
}

fn part(id: &str, material: &str, cut: bool, mesh: Mesh) -> Result<Part> {
    part_with_crease(id, material, cut, mesh, 32.)
}

fn part_with_crease(
    id: &str,
    material: &str,
    cut: bool,
    mut mesh: Mesh,
    crease: f64,
) -> Result<Part> {
    require(
        !material.trim().is_empty(),
        id,
        "supply a material slot name",
    )?;
    check_solid(id, &mesh)?;
    at(id, compute_normals_split(&mut mesh, crease))?;
    at(id, box_uv(&mut mesh, 1.))?;
    mesh.material_slots = vec![material.into()];
    Ok(Part {
        id: id.into(),
        mesh,
        cut,
    })
}

impl Built {
    fn single(part: Part) -> Self {
        Self {
            parts: vec![part],
            cutters: Vec::new(),
        }
    }
}
