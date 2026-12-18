//! Extension points for architecture and boolean workstreams.
use crate::{diagnostics as diag, environment::Materials};
use glam::DVec3;
use std::collections::BTreeMap;
use vastu_core::{self as core, Diagnostic};
use vastu_geom as geom;
use vastu_mesh::{Mesh, Transform};
use vastu_schema::{NamedProfile, Profile, Structure, Xy, Xyz};

/// Shared diagnostic type used by structure backends.
pub type Diag = Diagnostic;

/// Read-only inputs for a single structure.
pub struct NodeCtx<'a> {
    /// Derived from the world seed and node ID.
    pub seed: u64,
    /// Horizontal paths by ID.
    pub paths: &'a BTreeMap<String, Vec<Xy>>,
    /// Resolved library and scene overrides.
    pub materials: &'a BTreeMap<String, vastu_mesh::Material>,
}

/// Geometry before any boolean operation.
#[derive(Default)]
pub struct NodeOutput {
    /// Independent architectural solids and their targeted cutters, when present.
    pub assembly: Option<vastu_arch::Built>,
    /// Base solid with material slots for single-mesh backends.
    pub mesh: Mesh,
    /// Named opening cutters in application order.
    pub cutters: Vec<(String, Mesh)>,
    /// Openings recorded in the model for which no cutters are available yet.
    pub openings_pending: bool,
    /// Modifiers awaiting the architecture backend.
    pub modifiers_pending: bool,
}

/// Constructs individual solids, without touching the filesystem.
pub trait StructureBackend: Sync {
    /// Build the target and any opening cutters in the same coordinate frame.
    fn build(&self, s: &Structure, ctx: &NodeCtx<'_>) -> Result<NodeOutput, Diag>;
}

/// Subtracts one complete set of cutters, after merging overlaps.
pub trait CutBackend: Sync {
    /// Return the resulting mesh and nonfatal diagnostics.
    fn subtract_many(
        &self,
        target: Mesh,
        cutters: Vec<(String, Mesh)>,
    ) -> Result<(Mesh, Vec<Diagnostic>), Diagnostic>;
}

/// Uses only the primitive constructors in vastu-geom.
pub struct GeometryBackend;

/// Records an uncut opening set as one warning.
pub struct NoCuts;

impl CutBackend for NoCuts {
    fn subtract_many(
        &self,
        target: Mesh,
        cutters: Vec<(String, Mesh)>,
    ) -> Result<(Mesh, Vec<Diagnostic>), Diagnostic> {
        let diagnostics = if cutters.is_empty() {
            Vec::new()
        } else {
            vec![uncut()]
        };
        Ok((target, diagnostics))
    }
}

pub(crate) fn uncut() -> Diagnostic {
    diag::NO_BOOL.diagnostic(
        "world.toml",
        "",
        None,
        "the selected backend left openings uncut".into(),
    )
}

fn prism(outline: &[Xy], direction: Xyz, depth: f64) -> Result<Mesh, geom::GeomError> {
    let normal = DVec3::from(direction)
        .try_normalize()
        .ok_or(geom::GeomError::DegenerateProfile)?;
    // A +Z extrusion preserves the original XY polygon. For other planes
    // project +X (or +Y near the singularity) onto the section plane.
    let axis = if normal.x.abs() > 0.999 {
        DVec3::Y
    } else {
        DVec3::X
    };
    let tangent = axis.reject_from_normalized(normal).normalize();
    let frame = geom::Frame {
        origin: [0.; 3],
        tangent: tangent.into(),
        up: normal.cross(tangent).into(),
        inward: normal.into(),
    };
    geom::prism_on_plane(outline, depth, frame)
}

fn lathe(
    profile: &Profile,
    height: Option<f64>,
    radius: Option<f64>,
    segments: Option<u32>,
) -> Result<Mesh, geom::GeomError> {
    let smoothed;
    let points = match profile {
        Profile::Points(points) => points,
        Profile::Named(name) => {
            let kind = match name {
                NamedProfile::Onion => geom::Profile::Onion,
                NamedProfile::Bulb => geom::Profile::Bulb,
                NamedProfile::Bell => geom::Profile::Bell,
                NamedProfile::Cone => geom::Profile::Cone,
            };
            let required = |name| geom::GeomError::InvalidParameter { name, value: 0.0 };
            let controls = geom::named_profile(
                kind,
                height.ok_or_else(|| required("height"))?,
                radius.ok_or_else(|| required("max_radius"))?,
            );
            smoothed = geom::smooth_profile(&controls, 8)?;
            &smoothed
        }
    };
    geom::lathe(points, segments.unwrap_or(64) as usize)
}

fn sweep(
    ctx: &NodeCtx<'_>,
    profile: &[Xy],
    path: Option<&String>,
    points: Option<&Vec<Xyz>>,
    closed: bool,
) -> Result<Mesh, geom::GeomError> {
    let lifted;
    let points = match (path, points) {
        (None, Some(points)) => points,
        (Some(id), None) => {
            let xy = ctx.paths.get(id).ok_or(geom::GeomError::TooFewPoints)?;
            lifted = xy.iter().map(|&[x, y]| [x, y, 0.]).collect();
            &lifted
        }
        _ => return Err(geom::GeomError::TooFewPoints),
    };
    geom::sweep(profile, points, closed)
}

pub(crate) fn material<'a>(
    id: &str,
    key: &str,
    materials: &'a Materials,
) -> Result<&'a vastu_mesh::Material, Diagnostic> {
    materials.get(key).ok_or_else(|| {
        let nearest = materials.keys().min_by_key(|k| strsim::levenshtein(key, k));
        let suggestion = nearest.map_or(String::new(), |k| format!(", did you mean '{k}'?"));
        diag::MATERIAL.diagnostic(
            "world.toml",
            "",
            Some(id),
            format!("unknown material '{key}'{suggestion}"),
        )
    })
}

impl StructureBackend for GeometryBackend {
    fn build(&self, s: &Structure, ctx: &NodeCtx<'_>) -> Result<NodeOutput, Diag> {
        let invalid = |e: geom::GeomError| {
            let code = match e {
                geom::GeomError::DegenerateProfile => core::GEOMETRY,
                geom::GeomError::SelfIntersectingOutline => diag::INTERSECTION,
                geom::GeomError::TooFewPoints => diag::POINTS,
                geom::GeomError::InvalidParameter { .. } => diag::PARAMETER,
            };
            code.diagnostic("world.toml", "", Some(s.id()), e.to_string())
        };
        let mut mesh = match s {
            Structure::Box { size, .. } => geom::boxed(*size, [0.; 3], 0.),
            Structure::Prism {
                outline,
                direction,
                depth,
                ..
            } => prism(outline, *direction, *depth),
            Structure::Lathe {
                profile,
                segments,
                height,
                max_radius,
                ..
            } => lathe(profile, *height, *max_radius, *segments),
            Structure::Sweep {
                profile,
                path,
                points3,
                closed,
                ..
            } => sweep(ctx, profile, path.as_ref(), points3.as_ref(), *closed),
            _ => {
                return Err(diag::ARCH.diagnostic(
                    "world.toml",
                    "",
                    Some(s.id()),
                    format!("kind '{}' is unsupported by this backend", s.kind()),
                ));
            }
        }
        .map_err(invalid)?;
        let base = match s {
            Structure::Lathe { base: Some(p), .. } => *p,
            _ => [0.; 3],
        };
        let placement = Transform::translation(s.position().unwrap_or_default())
            .mul(&Transform::rotation_z_deg(s.rotation().unwrap_or_default()))
            .mul(&Transform::translation(base));
        mesh.transform(&placement);
        let key = s.material().unwrap_or("white_marble");
        let m = material(s.id(), key, ctx.materials)?;
        mesh.material_slots.push(key.to_owned());
        geom::compute_normals_split(&mut mesh, 45.).map_err(invalid)?;
        geom::box_uv(&mut mesh, f64::from(m.tile_m)).map_err(invalid)?;
        Ok(NodeOutput {
            assembly: None,
            mesh,
            cutters: Vec::new(),
            openings_pending: !s.openings().is_empty(),
            modifiers_pending: s.has_modifiers(),
        })
    }
}

pub(crate) fn transform_output(output: &mut NodeOutput, transform: &Transform) {
    if *transform == Transform::IDENTITY {
        return;
    }
    output.mesh.transform(transform);
    for (_, cutter) in &mut output.cutters {
        cutter.transform(transform);
    }
    if let Some(assembly) = &mut output.assembly {
        transform_assembly(assembly, transform);
    }
}

pub(crate) fn transform_assembly(assembly: &mut vastu_arch::Built, transform: &Transform) {
    if *transform != Transform::IDENTITY {
        for part in &mut assembly.parts {
            part.mesh.transform(transform);
        }
        for cutter in &mut assembly.cutters {
            cutter.transform(transform);
        }
    }
}
