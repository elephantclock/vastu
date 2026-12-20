use std::f64::consts::FRAC_PI_2;

use glam::DVec3;
use vastu_geom::{Frame, lathe, pointed_arch, prism_on_plane, rect_opening, round_arch};
use vastu_mesh::{Mesh, Transform};

use crate::footprint::WallFace;
use crate::masonry::{PathWallFace, WallPath};
use crate::{
    CutterSpec, FaceSel, OpeningTarget, Result, at, check_count, check_id, check_solid, positive,
    require,
};

/// Shape of the primary cut and its stepped reveals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpeningKind {
    /// Equilateral two-centre arch.
    PointedArch,
    /// Semicircular arch.
    RoundArch,
    /// Flat lintel at the spring elevation.
    Rect,
}

/// A centred row along the face tangent.
#[derive(Clone, Copy, Debug)]
pub struct OpeningArray {
    /// Number of openings in each row.
    pub count: usize,
    /// Positive centre-to-centre distance.
    pub spacing: f64,
}

/// A wider, shallower cut, specified from the outside in.
#[derive(Clone, Copy, Debug)]
pub struct FrameStep {
    /// Full width, decreasing towards the primary opening.
    pub width: f64,
    /// Absolute end depth from the facade, increasing towards the primary cut.
    pub depth: f64,
}

/// An upper hemisphere closed at the spring plane.
#[derive(Clone, Copy, Debug, Default)]
pub struct Hood {
    /// Defaults to half the primary opening width.
    pub radius: Option<f64>,
    /// Inward distance of the sphere centre. Defaults to half the end depth.
    pub center_depth: Option<f64>,
}

/// One family of openings. Both elevations are absolute world Z coordinates.
#[derive(Clone, Debug)]
pub struct OpeningSpec {
    /// Local name under `<structure>/openings`.
    pub id: String,
    /// Outline shared by the primary and reveal cutters.
    pub kind: OpeningKind,
    /// Wall selection.
    pub face: FaceSel,
    /// Primary opening width.
    pub width: f64,
    /// Sill elevation.
    pub z0: f64,
    /// Elevation of the arch spring line, or the lintel of a rectangle.
    pub spring: f64,
    /// Start and end distances inward from the face. Negative is outside.
    /// For path walls the primary depth is derived from the wall thickness.
    pub depth: [f64; 2],
    /// Row centres along the facade tangent, relative to its midpoint.
    /// With a path wall segment selector, explicit offsets start at the path
    /// vertex instead. An empty list always uses the face midpoint.
    pub offsets: Vec<f64>,
    /// Shifts applied to sill and spring together. Empty means one at zero.
    pub levels: Vec<f64>,
    /// Optional row centred at each offset.
    pub array: Option<OpeningArray>,
    /// Additional cutters in outer-to-inner order.
    pub frame_steps: Vec<FrameStep>,
    /// Optional half-dome niche at the spring line.
    pub hood: Option<Hood>,
}

impl OpeningSpec {
    fn validate(&self, node: &str) -> Result<()> {
        check_id(&self.id)?;
        let [a, b] = self.depth;
        require(
            positive(self.width)
                && self.z0.is_finite()
                && self.spring.is_finite()
                && self.spring > self.z0,
            node,
            "use a positive width and a finite spring elevation above the sill",
        )?;
        require(
            a.is_finite() && b.is_finite() && b > a,
            node,
            "set finite depth endpoints with the start before the end",
        )?;
        require(
            self.levels
                .iter()
                .chain(&self.offsets)
                .all(|x| x.is_finite()),
            node,
            "use finite offsets and levels",
        )?;
        if let Some(row) = self.array {
            check_count(node, row.count)?;
            require(
                positive(row.spacing),
                node,
                "use positive finite opening spacing",
            )?;
        }
        let (mut width, mut depth) = (f64::INFINITY, a);
        for (i, step) in self.frame_steps.iter().enumerate() {
            require(
                step.width < width
                    && step.width > self.width
                    && step.depth > depth
                    && step.depth < b,
                &format!("{node}/step{}", i + 1),
                "narrow each reveal and increase its depth, keeping it wider and shallower than the opening",
            )?;
            (width, depth) = (step.width, step.depth);
        }
        if let Some(hood) = self.hood {
            require(
                hood.radius.is_none_or(positive) && hood.center_depth.is_none_or(f64::is_finite),
                &format!("{node}/hood"),
                "use a finite positive hood radius and finite centre depth",
            )?;
        }
        Ok(())
    }

    fn extrude(
        &self,
        id: &str,
        mut frame: Frame,
        level: f64,
        width: f64,
        end: f64,
    ) -> Result<Mesh> {
        // Frame's bottom is in world space. Convert elevations to wall-local v.
        let sill = self.z0 + level - frame.origin[2];
        let spring = self.spring + level - frame.origin[2];
        let outline = at(
            id,
            match self.kind {
                OpeningKind::PointedArch => pointed_arch(width, sill, spring, 24),
                OpeningKind::RoundArch => round_arch(width, sill, spring, 24),
                OpeningKind::Rect => rect_opening(width, sill, spring),
            },
        )?;
        let start = self.depth[0];
        frame.origin = (DVec3::from(frame.origin) + DVec3::from(frame.inward) * start).into();
        at(id, prism_on_plane(&outline, end - start, frame))
    }
}

fn hemisphere(id: &str, frame: Frame, spring: f64, radius: f64, depth: f64) -> Result<Mesh> {
    // Set the pole exactly on axis so the cap ends in one shared vertex.
    let mut profile: Vec<_> = (0..16)
        .map(|i| {
            let (s, c) = vastu_math::sin_cos(FRAC_PI_2 * i as f64 / 16.);
            [radius * c, radius * s]
        })
        .collect();
    profile.push([0., radius]);
    let mut mesh = at(id, lathe(&profile, 64))?;
    let mut center = DVec3::from(frame.origin) + DVec3::from(frame.inward) * depth;
    center.z = spring;
    // Align the first meridian with the outward face normal. This keeps
    // the sampled hemisphere aligned even on arbitrarily rotated walls.
    let outward = -DVec3::from(frame.inward);
    mesh.transform(&Transform {
        cols: [
            outward.extend(0.).into(),
            DVec3::from(frame.tangent).extend(0.).into(),
            DVec3::Z.extend(0.).into(),
            center.extend(1.).into(),
        ],
    });
    Ok(mesh)
}

fn emit(
    out: &mut Vec<CutterSpec>,
    target: &str,
    spec: &OpeningSpec,
    id: &str,
    frame: Frame,
    level: f64,
) -> Result<()> {
    let mut push = |id: &str, mesh: Mesh| -> Result<()> {
        check_solid(id, &mesh)?;
        out.push(CutterSpec {
            id: id.into(),
            target_part: target.into(),
            tangent: frame.tangent,
            mesh,
        });
        Ok(())
    };
    push(
        id,
        spec.extrude(id, frame, level, spec.width, spec.depth[1])?,
    )?;
    for (i, step) in spec.frame_steps.iter().enumerate() {
        let step_id = format!("{id}/step{}", i + 1);
        push(
            &step_id,
            spec.extrude(&step_id, frame, level, step.width, step.depth)?,
        )?;
    }
    if let Some(h) = spec.hood {
        let hood_id = format!("{id}/hood");
        let radius = h.radius.unwrap_or(spec.width / 2.);
        let depth = h.center_depth.unwrap_or(spec.depth[1] / 2.);
        push(
            &hood_id,
            hemisphere(&hood_id, frame, spec.spring + level, radius, depth)?,
        )?;
    }
    Ok(())
}

fn or_zero(values: &[f64]) -> &[f64] {
    if values.is_empty() { &[0.] } else { values }
}

enum OpeningFace {
    Facade(WallFace),
    Segment(PathWallFace),
}

impl OpeningFace {
    fn name(&self) -> String {
        match self {
            Self::Facade(f) => f.name.name().into(),
            Self::Segment(f) => format!("segment{}", f.index + 1),
        }
    }

    fn frame(&self, center: f64, spec: &OpeningSpec, node: &str) -> Result<Frame> {
        match self {
            Self::Facade(face) => Ok(face.front(center)),
            Self::Segment(face) => {
                let mut center = center;
                if !spec.offsets.is_empty() {
                    center += face.offsets_from_midpoint;
                }
                let radius = spec
                    .frame_steps
                    .iter()
                    .map(|step| step.width / 2.)
                    .chain(spec.hood.and_then(|h| h.radius))
                    .fold(spec.width / 2., f64::max);
                require(
                    center - radius > face.limits[0] && center + radius < face.limits[1],
                    node,
                    "move the opening offset away from the wall ends and miters or reduce its width",
                )?;
                let mut frame = face.frame;
                frame.origin =
                    (DVec3::from(frame.origin) + DVec3::from(frame.tangent) * center).into();
                Ok(frame)
            }
        }
    }
}

/// Generate closed cutters in face, level, offset and row order. Singletons
/// omit their index. Repeated dimensions receive one-based path components.
/// Pass the original [`crate::BoxParams`], [`crate::OctagonHallParams`] or
/// [`crate::WallParams`] by reference. A path wall cut crosses its full
/// thickness, with the segment tangent retained for opening measurements.
/// Its cutter ID uses the one-based path segment (for example, `segment1`).
/// A centre within a portal's width uses its projected front for the depth
/// datum. Centres on either side use the hall face. Use [`CutterSpec::applies_to`]
/// to find candidate parts for each cut.
pub fn openings<'a>(
    target: impl Into<OpeningTarget<'a>>,
    spec: &OpeningSpec,
) -> Result<Vec<CutterSpec>> {
    let target = target.into();
    let root = format!("{}/openings/{}", target.id(), spec.id);
    let wall_spec;
    let (faces, spec) = if let OpeningTarget::Wall(p) = target {
        check_id(&p.id)?;
        let path = WallPath::new(p)?;
        let faces = path
            .opening_faces(p, spec.face, &root)?
            .into_iter()
            .map(OpeningFace::Segment)
            .collect::<Vec<_>>();
        wall_spec = OpeningSpec {
            depth: [-0.01 * p.thickness, 1.01 * p.thickness],
            ..spec.clone()
        };
        wall_spec.validate(&root)?;
        (faces, &wall_spec)
    } else {
        spec.validate(&root)?;
        let faces = target
            .select(spec.face, &root)?
            .into_iter()
            .map(OpeningFace::Facade)
            .collect();
        (faces, spec)
    };
    let levels = or_zero(&spec.levels);
    let offsets = or_zero(&spec.offsets);
    let row = spec.array.unwrap_or(OpeningArray {
        count: 1,
        spacing: 0.,
    });
    let per_opening = 1 + spec.frame_steps.len() + usize::from(spec.hood.is_some());
    let count = [
        faces.len(),
        levels.len(),
        offsets.len(),
        row.count,
        per_opening,
    ]
    .into_iter()
    .fold(1usize, usize::saturating_mul);
    check_count(&root, count)?;
    let mut out = Vec::with_capacity(count);
    for face in faces {
        let base = format!("{root}/{}", face.name());
        for (l, &level) in levels.iter().enumerate() {
            for (o, &offset) in offsets.iter().enumerate() {
                for i in 0..row.count {
                    let mut id = base.clone();
                    for (name, index, len) in [
                        ("level", l, levels.len()),
                        ("offset", o, offsets.len()),
                        ("item", i, row.count),
                    ] {
                        if len > 1 {
                            id.push_str(&format!("/{name}{}", index + 1));
                        }
                    }
                    let center = offset + (i as f64 - (row.count - 1) as f64 / 2.) * row.spacing;
                    emit(
                        &mut out,
                        target.id(),
                        spec,
                        &id,
                        face.frame(center, spec, &id)?,
                        level,
                    )?;
                }
            }
        }
    }
    Ok(out)
}
