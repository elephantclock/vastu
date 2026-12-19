use glam::{DVec2, DVec3};
use vastu_geom::{Frame, boxed, prism, prism_on_plane, rect_opening};
use vastu_mesh::Transform;

use crate::{Built, Result, at, check_id, invalid, part, positive, require};

/// Rectangular block measured from its bottom centre.
#[derive(Clone, Debug)]
pub struct BoxParams {
    /// Structure ID.
    pub id: String,
    /// Surface material slot.
    pub material: String,
    /// Local width, depth and height.
    pub size: [f64; 3],
    /// Base centre in world coordinates.
    pub position: [f64; 3],
    /// Rotation about the base centre in degrees.
    pub rotation_z: f64,
}

/// A simple polygon extruded vertically.
#[derive(Clone, Debug)]
pub struct PrismParams {
    /// Structure ID.
    pub id: String,
    /// Surface material slot.
    pub material: String,
    /// Local XY vertices, possibly concave.
    pub outline: Vec<[f64; 2]>,
    /// Extrusion along +Z.
    pub depth: f64,
    /// World position of the local origin.
    pub position: [f64; 3],
    /// Rotation around +Z in degrees, before placement.
    pub rotation: f64,
}

/// A chamfered square hall centred on the Z axis.
#[derive(Clone, Debug)]
pub struct OctagonHallParams {
    /// Structure ID.
    pub id: String,
    /// Surface material slot.
    pub material: String,
    /// Centre to any cardinal face, before projecting portals.
    pub half_width: f64,
    /// Distance removed along each side at a corner, in (0, half_width).
    pub chamfer: f64,
    /// Base elevation.
    pub z0: f64,
    /// Height of the body.
    pub height: f64,
    /// Optional projecting portal blocks.
    pub pishtaq: Option<PishtaqParams>,
}

/// Rectangular portal blocks centred on selected faces.
#[derive(Clone, Copy, Debug)]
pub struct PishtaqParams {
    /// Faces receiving a portal.
    pub faces: FaceSel,
    /// Full frontage of one portal.
    pub width: f64,
    /// Height from the hall's base.
    pub height: f64,
    /// Outward distance from the original facade.
    pub projection: f64,
}

/// Local compass face, before any rotation of the structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// +Y.
    North,
    /// -Y.
    South,
    /// +X.
    East,
    /// -X.
    West,
    /// Northeast chamfer.
    Ne,
    /// Northwest chamfer.
    Nw,
    /// Southeast chamfer.
    Se,
    /// Southwest chamfer.
    Sw,
}

impl Face {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::South => "south",
            Self::East => "east",
            Self::West => "west",
            Self::Ne => "ne",
            Self::Nw => "nw",
            Self::Se => "se",
            Self::Sw => "sw",
        }
    }

    pub(crate) fn normal(self) -> DVec2 {
        match self {
            Self::East => DVec2::X,
            Self::Ne => DVec2::new(1., 1.).normalize(),
            Self::North => DVec2::Y,
            Self::Nw => DVec2::new(-1., 1.).normalize(),
            Self::West => DVec2::NEG_X,
            Self::Sw => DVec2::new(-1., -1.).normalize(),
            Self::South => DVec2::NEG_Y,
            Self::Se => DVec2::new(1., -1.).normalize(),
        }
    }
}

/// Select walls by local name or world orientation.
#[derive(Clone, Copy, Debug)]
pub enum FaceSel {
    /// Every facade in CCW order starting with south. On a path wall,
    /// use the right-hand face of each segment in path order.
    All,
    /// South, east, north and west. On a path wall, use each cardinal
    /// segment's right-hand face.
    Cardinal,
    /// One local face. On a path wall, matches either side of each segment.
    Named(Face),
    /// Outward normal in world degrees from +X. Must match an existing face.
    Angle(f64),
    /// Zero-based path wall segment. Offsets run from the segment's start.
    Segment(usize),
}

/// The original footprint parameters supply the frames for [`crate::openings`].
/// Pass a parameter reference directly via its `From` conversion.
#[derive(Clone, Copy, Debug)]
pub enum OpeningTarget<'a> {
    /// Four walls, with the box transform applied.
    Box(&'a BoxParams),
    /// Eight walls, including projected portal fronts wherever present.
    Hall(&'a OctagonHallParams),
    /// Through-openings in a mitered path wall.
    Wall(&'a crate::WallParams),
}

impl<'a> From<&'a BoxParams> for OpeningTarget<'a> {
    fn from(value: &'a BoxParams) -> Self {
        Self::Box(value)
    }
}

impl<'a> From<&'a OctagonHallParams> for OpeningTarget<'a> {
    fn from(value: &'a OctagonHallParams) -> Self {
        Self::Hall(value)
    }
}

impl<'a> From<&'a crate::WallParams> for OpeningTarget<'a> {
    fn from(value: &'a crate::WallParams) -> Self {
        Self::Wall(value)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct WallFace {
    pub name: Face,
    pub frame: Frame,
    pub portal: Option<PishtaqParams>,
}

impl WallFace {
    fn matches(&self, selection: FaceSel) -> bool {
        match selection {
            FaceSel::All => true,
            FaceSel::Cardinal => matches!(
                self.name,
                Face::North | Face::South | Face::East | Face::West
            ),
            FaceSel::Named(face) => face == self.name,
            FaceSel::Angle(deg) => {
                let normal = -DVec3::from(self.frame.inward).truncate();
                (normal - DVec2::from_angle(deg.to_radians())).length() < 1e-10
            }
            FaceSel::Segment(_) => false,
        }
    }

    // Side alcoves outside a portal keep the original wall as their depth datum.
    pub(crate) fn front(self, offset: f64) -> Frame {
        let projection = self
            .portal
            .filter(|p| offset.abs() <= p.width / 2.)
            .map_or(0., |p| p.projection);
        let mut frame = self.frame;
        frame.origin = (DVec3::from(frame.origin) + DVec3::from(frame.tangent) * offset
            - DVec3::from(frame.inward) * projection)
            .into();
        frame
    }
}

fn faces(vertices: &[[f64; 2]], position: [f64; 3], angle: f64) -> Vec<WallFace> {
    use Face::*;
    let names = [South, Se, East, Ne, North, Nw, West, Sw];
    let rotation = DVec2::from_angle(angle.to_radians());
    let n = vertices.len();
    (0..n)
        .map(|i| {
            let a = DVec2::from(vertices[i]);
            let b = DVec2::from(vertices[(i + 1) % n]);
            let tangent = rotation.rotate((b - a).normalize());
            let mid = rotation.rotate((a + b) / 2.);
            WallFace {
                name: names[i * 8 / n],
                frame: Frame {
                    origin: (DVec3::from(position) + mid.extend(0.)).into(),
                    tangent: tangent.extend(0.).into(),
                    up: DVec3::Z.into(),
                    inward: tangent.perp().extend(0.).into(),
                },
                portal: None,
            }
        })
        .collect()
}

impl OctagonHallParams {
    fn outline(&self) -> Result<[[f64; 2]; 8]> {
        check_id(&self.id)?;
        let h = self.half_width;
        let s = h - self.chamfer;
        require(
            positive(h) && s > 0. && s < h,
            &self.id,
            "use a finite half_width and a chamfer strictly between zero and half_width",
        )?;
        require(
            self.z0.is_finite() && positive(self.height),
            &self.id,
            "use a finite base elevation and positive hall height",
        )?;
        Ok([
            [-s, -h],
            [s, -h],
            [h, -s],
            [h, s],
            [s, h],
            [-s, h],
            [-h, s],
            [-h, -s],
        ])
    }

    fn walls(&self) -> Result<Vec<WallFace>> {
        let mut walls = faces(&self.outline()?, [0., 0., self.z0], 0.);
        if let Some(p) = self.pishtaq {
            let id = format!("{}/pishtaq", self.id);
            require(
                [p.width, p.height, p.projection].into_iter().all(positive),
                &id,
                "use positive finite portal width, height and projection",
            )?;
            for face in &mut walls {
                if face.matches(p.faces) {
                    face.portal = Some(p);
                }
            }
            require(
                walls.iter().any(|f| f.portal.is_some()),
                &id,
                "select a portal face present on the hall",
            )?;
        }
        Ok(walls)
    }
}

impl<'a> OpeningTarget<'a> {
    pub(crate) fn id(self) -> &'a str {
        match self {
            Self::Box(p) => &p.id,
            Self::Hall(p) => &p.id,
            Self::Wall(p) => &p.id,
        }
    }

    pub(crate) fn select(self, selection: FaceSel, node: &str) -> Result<Vec<WallFace>> {
        let mut walls = match self {
            Self::Box(p) => {
                check_id(&p.id)?;
                require(
                    p.size.into_iter().all(positive)
                        && p.rotation_z.is_finite()
                        && p.position.into_iter().all(f64::is_finite),
                    &p.id,
                    "use positive box dimensions and finite placement",
                )?;
                let [x, y, _] = p.size.map(|s| s / 2.);
                faces(
                    &[[-x, -y], [x, -y], [x, y], [-x, y]],
                    p.position,
                    p.rotation_z,
                )
            }
            Self::Hall(p) => p.walls()?,
            Self::Wall(_) => return Err(invalid(node, "select the path wall segment or face")),
        };
        walls.retain(|f| f.matches(selection));
        require(
            !walls.is_empty(),
            node,
            "select an existing face or its outward angle in degrees",
        )?;
        Ok(walls)
    }
}

/// Build a cuttable rectangular block.
pub fn build_box_structure(p: &BoxParams) -> Result<Built> {
    check_id(&p.id)?;
    let mesh = at(&p.id, boxed(p.size, p.position, p.rotation_z))?;
    Ok(Built::single(part(&p.id, &p.material, true, mesh)?))
}

/// Extrude and place a simple outline, including concave polygons.
pub fn build_prism_structure(p: &PrismParams) -> Result<Built> {
    check_id(&p.id)?;
    let mut mesh = at(&p.id, prism(&p.outline, p.depth))?;
    mesh.transform(&Transform::translation(p.position).mul(&Transform::rotation_z_deg(p.rotation)));
    Ok(Built::single(part(&p.id, &p.material, true, mesh)?))
}

/// Build the hall body and a separate cuttable block for each selected portal.
pub fn build_octagon_hall(p: &OctagonHallParams) -> Result<Built> {
    let walls = p.walls()?;
    let mut mesh = at(&p.id, prism(&p.outline()?, p.height))?;
    mesh.transform(&Transform::translation([0., 0., p.z0]));
    let mut built = Built::single(part(&p.id, &p.material, true, mesh)?);
    for face in walls {
        if let Some(portal) = face.portal {
            let id = format!("{}/pishtaq/{}", p.id, face.name.name());
            let outline = at(&id, rect_opening(portal.width, 0., portal.height))?;
            let mesh = at(
                &id,
                prism_on_plane(&outline, portal.projection, face.front(0.)),
            )?;
            built.parts.push(part(&id, &p.material, true, mesh)?);
        }
    }
    Ok(built)
}
