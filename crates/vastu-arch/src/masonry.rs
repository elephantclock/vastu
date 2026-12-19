use geo::{Area, Polygon, Validation};
use glam::{DVec2, DVec3};
use vastu_geom::{Frame, boxed, prism, prism_on_plane, prism_on_plane_fan};
use vastu_mesh::Mesh;

use crate::{Built, FaceSel, Result, at, check_count, check_id, invalid, part, positive, require};

/// Wall centred on a polyline at Z = 0.
#[derive(Clone, Debug)]
pub struct WallParams {
    /// Structure ID.
    pub id: String,
    /// Surface material slot.
    pub material: String,
    /// XY centreline. Repeat the first point to close a circuit.
    pub path: Vec<[f64; 2]>,
    /// Height to the bottom of the crenellations.
    pub height: f64,
    /// Full wall thickness, shared by the merlons.
    pub thickness: f64,
    /// Optional battlements, centred on the usable portion of each run.
    pub crenellation: Option<Crenellation>,
}

/// One repeating battlement.
#[derive(Clone, Copy, Debug)]
pub struct Crenellation {
    /// Solid length along the wall.
    pub merlon_width: f64,
    /// Clear space between consecutive merlons.
    pub gap: f64,
    /// Height above the wall body.
    pub height: f64,
}

/// Straight flight with a solid underside.
#[derive(Clone, Debug)]
pub struct StairsParams {
    /// Structure ID.
    pub id: String,
    /// Surface material slot.
    pub material: String,
    /// Flight width across the local X axis.
    pub width: f64,
    /// Height of one riser.
    pub rise: f64,
    /// Depth of one tread.
    pub run: f64,
    /// Number of risers and treads.
    pub count: usize,
    /// Bottom centre of the first riser.
    pub position: [f64; 3],
    /// Rotation in degrees about +Z. Zero climbs towards +Y.
    pub rotation: f64,
}

/// Extrude the entire sawtooth section as one concave prism.
pub fn build_stairs(p: &StairsParams) -> Result<Built> {
    check_id(&p.id)?;
    check_count(&format!("{}/count", p.id), p.count)?;
    for (name, value) in [("width", p.width), ("rise", p.rise), ("run", p.run)] {
        require(
            positive(value),
            &format!("{}/{name}", p.id),
            "use a positive finite dimension",
        )?;
    }
    require(
        (p.rise * p.count as f64).is_finite(),
        &format!("{}/rise", p.id),
        "reduce rise or count to keep the total height finite",
    )?;
    let length = p.run * p.count as f64;
    require(
        length.is_finite(),
        &format!("{}/run", p.id),
        "reduce run or count to keep the total length finite",
    )?;
    require(
        p.position.into_iter().all(f64::is_finite),
        &format!("{}/position", p.id),
        "use a finite position",
    )?;
    require(
        p.rotation.is_finite(),
        &format!("{}/rotation", p.id),
        "use a finite rotation",
    )?;
    let mut section = vec![[0., 0.], [length, 0.]];
    for i in (1..=p.count).rev() {
        let z = i as f64 * p.rise;
        section.extend([[i as f64 * p.run, z], [(i - 1) as f64 * p.run, z]]);
    }
    let across = DVec2::from_angle(p.rotation.to_radians()).extend(0.);
    let frame = Frame {
        origin: (DVec3::from(p.position) - across * (p.width / 2.)).into(),
        tangent: DVec3::Z.cross(across).into(),
        up: DVec3::Z.into(),
        inward: across.into(),
    };
    let mesh = match prism_on_plane(&section, p.width, frame) {
        // Preserve the original triangulation where it is well conditioned.
        Ok(mesh) if stable_stair_faces(&mesh) => mesh,
        _ => {
            // Successive corners of the sawtooth are nominally collinear.
            // Earcut can skip vertices on that diagonal or form slivers from
            // rounding in i*run and i*rise. The lower rear corner sees the
            // whole section and gives each boundary edge a nonzero fan area.
            section.rotate_left(1);
            at(
                &format!("{}/profile", p.id),
                prism_on_plane_fan(&section, p.width, frame),
            )?
        }
    };
    require(
        exportable_stair_faces(&mesh),
        &format!("{}/position", p.id),
        "recenter the stair or increase its width, run or rise to survive vertex quantization",
    )?;
    Ok(Built::single(part(&p.id, &p.material, false, mesh)?))
}

fn stable_stair_faces(mesh: &Mesh) -> bool {
    mesh.indices.as_chunks::<3>().0.iter().all(|tri| {
        let [a, b, c] = tri.map(|i| DVec3::from(mesh.positions[i as usize]));
        let (u, v) = (b - a, c - a);
        u.cross(v).length() > 1e-12 * u.length() * v.length()
    }) && exportable_stair_faces(mesh)
}

pub(crate) fn exportable_stair_faces(mesh: &Mesh) -> bool {
    mesh.indices.as_chunks::<3>().0.iter().all(|tri| {
        let [a, b, c] = tri.map(|i| {
            let point = DVec3::from(mesh.positions[i as usize]).as_vec3();
            point.as_dvec3()
        });
        a.is_finite() && b.is_finite() && c.is_finite() && (b - a).cross(c - a) != DVec3::ZERO
    })
}

// Join two corresponding CCW loops, leaving the centre open. At each station
// walk the rectangular section from the inner foot towards the outer foot.
pub(crate) fn ring(stations: impl Iterator<Item = (DVec2, DVec2)>, height: f64) -> Mesh {
    let mut mesh = Mesh::default();
    for (inner, outer) in stations {
        for (xy, z) in [(inner, 0.), (outer, 0.), (outer, height), (inner, height)] {
            mesh.positions.push(xy.extend(z).into());
        }
    }
    let n = mesh.vertex_count() as u32;
    for base in (0..n).step_by(4) {
        let next = (base + 4) % n;
        for j in 0..4 {
            let k = (j + 1) % 4;
            mesh.indices
                .extend([base + j, next + j, next + k, base + j, next + k, base + k]);
        }
    }
    mesh
}

pub(crate) struct WallPath {
    points: Vec<DVec2>,
    directions: Vec<DVec2>,
    left: Vec<DVec2>,
    right: Vec<DVec2>,
    closed: bool,
}

impl WallPath {
    pub(crate) fn new(p: &WallParams) -> Result<Self> {
        require(
            p.path.len() >= 2 && positive(p.height) && positive(p.thickness),
            &p.id,
            "supply at least two wall points and positive finite height and thickness",
        )?;
        check_count(&p.id, p.path.len())?;
        let closed = p.path.first() == p.path.last();
        let n = p.path.len() - usize::from(closed);
        require(
            !closed || n >= 3,
            &p.id,
            "use at least three distinct points for a closed wall",
        )?;
        let points: Vec<_> = p.path[..n].iter().copied().map(DVec2::from).collect();
        let directions = p
            .path
            .windows(2)
            .map(|pair| {
                (DVec2::from(pair[1]) - DVec2::from(pair[0]))
                    .try_normalize()
                    .ok_or_else(|| invalid(&p.id, "remove repeated or non-finite wall points"))
            })
            .collect::<Result<Vec<_>>>()?;

        let mut left = Vec::with_capacity(n);
        let mut right = Vec::with_capacity(n);
        for (i, &point) in points.iter().enumerate() {
            let prev = if i == 0 && closed {
                n - 1
            } else {
                i.saturating_sub(1)
            };
            let a = directions[prev];
            let b = directions[i.min(directions.len() - 1)];
            // Intersection of both parallel offsets. The displacement projects
            // onto each segment's unit left normal by exactly half the thickness.
            let divisor = 1. + a.dot(b);
            require(divisor > 0., &p.id, "remove reversing wall turns")?;
            let miter = (a + b).perp() * (p.thickness / 2. / divisor);
            left.push(point + miter);
            right.push(point - miter);
        }
        for (i, &dir) in directions.iter().enumerate() {
            let j = (i + 1) % n;
            require(
                [&left, &right]
                    .iter()
                    .all(|side| (side[j] - side[i]).dot(dir) > 0.),
                &p.id,
                "reduce wall thickness or lengthen segments that collapse at a miter",
            )?;
        }
        Ok(Self {
            points,
            directions,
            left,
            right,
            closed,
        })
    }

    fn usable_run(&self, i: usize) -> [f64; 2] {
        let j = (i + 1) % self.points.len();
        let along = |point: DVec2| (point - self.points[i]).dot(self.directions[i]);
        [
            along(self.left[i]).max(along(self.right[i])),
            along(self.left[j]).min(along(self.right[j])),
        ]
    }

    pub(crate) fn opening_faces(
        &self,
        p: &WallParams,
        selection: FaceSel,
        node: &str,
    ) -> Result<Vec<PathWallFace>> {
        let mut faces = Vec::new();
        for (i, &dir) in self.directions.iter().enumerate() {
            let right = -dir.perp();
            let matches = |normal: DVec2| (normal - right).length() < 1e-10;
            let named_side = |normal: DVec2| {
                if matches(normal) {
                    Some(1.)
                } else if matches(-normal) {
                    Some(-1.)
                } else {
                    None
                }
            };
            let side = match selection {
                FaceSel::Segment(index) => (index == i).then_some(1.),
                FaceSel::All => Some(1.),
                FaceSel::Cardinal => (right.x.abs().max(right.y.abs()) > 1. - 1e-14).then_some(1.),
                FaceSel::Named(face) => named_side(face.normal()),
                FaceSel::Angle(deg) => named_side(DVec2::from_angle(deg.to_radians())),
            };
            let Some(side) = side else { continue };
            let normal = right * side;
            let end = self.points[(i + 1) % self.points.len()];
            let length = (end - self.points[i]).length();
            let midpoint = length / 2.;
            let [start, end] = self.usable_run(i).map(|x| x - midpoint);
            let limits = if side > 0. {
                [start, end]
            } else {
                [-end, -start]
            };
            faces.push(PathWallFace {
                index: i,
                limits,
                offsets_from_midpoint: if matches!(selection, FaceSel::Segment(_)) {
                    -midpoint
                } else {
                    0.
                },
                frame: Frame {
                    origin: (self.points[i] + dir * midpoint + normal * (p.thickness / 2.))
                        .extend(0.)
                        .into(),
                    tangent: (dir * side).extend(0.).into(),
                    up: DVec3::Z.into(),
                    inward: (-normal).extend(0.).into(),
                },
            });
        }
        require(
            !faces.is_empty(),
            node,
            "select an existing zero-based wall segment or a matching outward face",
        )?;
        Ok(faces)
    }

    fn body(&self, p: &WallParams) -> Result<Mesh> {
        if !self.closed {
            let outline: Vec<_> = self
                .right
                .iter()
                .chain(self.left.iter().rev())
                .map(|v| v.to_array())
                .collect();
            return at(&p.id, prism(&outline, p.height));
        }
        // Check both offsets and the hole before stitching matching miters.
        let coords = |v: &[DVec2]| v.iter().map(|v| v.to_array()).collect::<Vec<_>>().into();
        let ccw = Polygon::new(coords(&self.points), vec![]).signed_area() > 0.;
        let (inner, outer) = if ccw {
            (&self.left, &self.right)
        } else {
            (&self.right, &self.left)
        };
        let band = Polygon::new(coords(outer), vec![coords(inner)]);
        require(
            band.check_validation().is_ok(),
            &p.id,
            "remove intersecting wall runs or reduce the wall thickness",
        )?;
        let stations = inner.iter().copied().zip(outer.iter().copied());
        Ok(if ccw {
            ring(stations, p.height)
        } else {
            ring(stations.rev(), p.height)
        })
    }

    fn merlons(&self, p: &WallParams, c: Crenellation, built: &mut Built) -> Result<()> {
        let pitch = c.merlon_width + c.gap;
        require(
            [c.merlon_width, c.gap, c.height, pitch]
                .into_iter()
                .all(positive),
            &p.id,
            "use positive finite merlon width, gap and height",
        )?;
        for (i, &dir) in self.directions.iter().enumerate() {
            // Keep each full-width block supported up to both miter lines.
            let [start, end] = self.usable_run(i);
            let count = ((end - start + c.gap) / pitch).floor() as usize;
            check_count(&p.id, (built.parts.len() - 1).saturating_add(count).max(1))?;
            for k in 0..count {
                let distance = (start + end) / 2. + (k as f64 - (count - 1) as f64 / 2.) * pitch;
                let position = (self.points[i] + distance * dir).extend(p.height);
                let id = format!("{}/merlon/{}/{}", p.id, i + 1, k + 1);
                let size = [c.merlon_width, p.thickness, c.height];
                let mesh = at(
                    &id,
                    boxed(size, position.into(), dir.to_angle().to_degrees()),
                )?;
                built.parts.push(part(&id, &p.material, false, mesh)?);
            }
        }
        require(
            built.parts.len() > 1,
            &p.id,
            "reduce merlon width to fit at least one wall run",
        )
    }
}

pub(crate) struct PathWallFace {
    pub index: usize,
    pub frame: Frame,
    pub limits: [f64; 2],
    pub offsets_from_midpoint: f64,
}

/// Construct a cuttable watertight mitered wall with optional separate merlons.
pub fn build_wall(p: &WallParams) -> Result<Built> {
    check_id(&p.id)?;
    let path = WallPath::new(p)?;
    let mut built = Built::single(part(&p.id, &p.material, true, path.body(p)?)?);
    if let Some(c) = p.crenellation {
        path.merlons(p, c, &mut built)?;
    }
    Ok(built)
}

/// Construct a mitered wall and attach named through-cutters for the build backend.
/// The wall body is the target. Merlons remain individual solids above it.
pub fn build_wall_with_openings(p: &WallParams, specs: &[crate::OpeningSpec]) -> Result<Built> {
    let mut built = build_wall(p)?;
    let mut ids = std::collections::BTreeSet::new();
    for spec in specs {
        require(
            ids.insert(&spec.id),
            &format!("{}/openings/{}", p.id, spec.id),
            "give each opening family a unique ID",
        )?;
        built.cutters.extend(crate::openings(p, spec)?);
        check_count(&format!("{}/openings", p.id), built.cutters.len())?;
    }
    Ok(built)
}
