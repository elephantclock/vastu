use glam::{DVec2, DVec3};
use vastu_geom::{Frame, GeomError, boxed, prism_on_plane};
use vastu_mesh::{Mesh, Transform};

use crate::{Built, Result, at, check_count, check_id, part, positive, require};

/// Building stair layouts corresponding to the variants of `vastu_bim::StairKind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StairKind {
    /// One flight in the supplied direction.
    Straight,
    /// Two adjacent parallel flights with a half landing and a left U-turn.
    DogLeg,
    /// Two perpendicular flights with a quarter landing and a left turn.
    LShaped,
}

/// Independent material slots for the four stair components.
#[derive(Clone, Debug)]
pub struct StairMaterials {
    /// Treads, including their projecting nosings.
    pub treads: String,
    /// Intermediate landing.
    pub landing: String,
    /// Under-tread stringers.
    pub stringer: String,
    /// Posts, infill bars and handrails.
    pub balustrade: String,
}

/// Dimensions of the two sloped supports underneath each flight.
#[derive(Clone, Copy, Debug)]
pub struct StringerParams {
    /// Width across the flight of each support.
    pub width: f64,
    /// Vertical depth of each support.
    pub depth: f64,
}

/// Dimensions of the guards on the flights and exposed landing edges.
#[derive(Clone, Copy, Debug)]
pub struct BalustradeParams {
    /// Height to the handrail top above the nosing pitch line or landing.
    pub height: f64,
    /// Side length of square posts.
    pub post_size: f64,
    /// Width and vertical depth of the handrail.
    pub handrail_size: f64,
    /// Side length of square infill bars.
    pub bar_size: f64,
    /// Maximum post centre spacing measured in plan.
    pub post_spacing: f64,
    /// Maximum infill centre spacing measured in plan between posts.
    pub bar_spacing: f64,
}

/// Layout and finish parameters for a stair between two building levels.
#[derive(Clone, Debug)]
pub struct BuildingStairParams {
    /// Structure ID.
    pub id: String,
    /// Arrangement of flights and landings.
    pub kind: StairKind,
    /// Overall horizontal width of each individual tread.
    pub width: f64,
    /// Number of equal vertical intervals, with an intermediate landing
    /// taking the place of the last tread of the lower flight.
    pub risers: u32,
    /// Floor-to-floor vertical distance.
    pub total_rise: f64,
    /// Distance from one riser to the next along a flight.
    pub going: f64,
    /// Landing length measured along the lower flight. Ignored for straight
    /// stairs. A quarter landing needs at least one flight width of depth.
    pub landing_depth: f64,
    /// Horizontal projection of each tread beyond its riser. Zero omits it.
    pub nosing: f64,
    /// First riser centre in world XY and the lower floor elevation in Z.
    pub origin: [f64; 3],
    /// Walking direction of the first flight, degrees CCW from +X.
    pub direction_deg: f64,
    /// Optional pair of sloped supports for each flight.
    pub stringers: Option<StringerParams>,
    /// Optional handrails, posts and infill bars.
    pub balustrade: Option<BalustradeParams>,
    /// Material slots by component.
    pub materials: StairMaterials,
}

impl BuildingStairParams {
    fn validate(&self) -> Result<()> {
        check_id(&self.id)?;
        let check = |ok, name, fix| require(ok, &format!("{}/{name}", self.id), fix);
        check_count(&format!("{}/risers", self.id), self.risers as usize)?;
        check(positive(self.width), "width", "use a positive finite width")?;
        check(
            positive(self.total_rise),
            "total_rise",
            "use a positive finite total rise",
        )?;
        check(
            positive(self.going) && (self.going * f64::from(self.risers)).is_finite(),
            "going",
            "use a positive finite going and keep the flight length finite",
        )?;
        check(
            (0. ..self.going).contains(&self.nosing),
            "nosing",
            "use a projection from zero up to, but smaller than, the going",
        )?;
        check(
            self.origin.into_iter().all(f64::is_finite),
            "origin",
            "use a finite position",
        )?;
        check(
            self.direction_deg.is_finite(),
            "direction_deg",
            "use a finite direction",
        )?;
        if self.kind != StairKind::Straight {
            check(
                self.risers >= 3,
                "risers",
                "use at least three risers for two flights",
            )?;
            check(
                positive(self.landing_depth)
                    && (self.kind != StairKind::LShaped || self.landing_depth >= self.width),
                "landing_depth",
                "use a positive depth of at least one flight width for a quarter landing",
            )?;
        }
        if let Some(s) = self.stringers {
            check(
                [s.width, s.depth].into_iter().all(positive) && s.width < self.width / 2.,
                "stringers",
                "use positive width and depth and keep each stringer narrower than half the flight",
            )?;
        }
        if let Some(b) = self.balustrade {
            check(
                (0.9..=1.0).contains(&b.height),
                "balustrade/height",
                "set the handrail top between 0.9 and 1.0 metres above the pitch line",
            )?;
            check(
                [
                    b.post_size,
                    b.handrail_size,
                    b.bar_size,
                    b.post_spacing,
                    b.bar_spacing,
                ]
                .into_iter()
                .all(positive)
                    && b.handrail_size >= b.post_size.max(b.bar_size)
                    && b.handrail_size < (self.width / 2.).min(self.going)
                    && (self.kind == StairKind::Straight || b.handrail_size < self.landing_depth)
                    && b.handrail_size < b.height
                    && b.post_spacing >= b.post_size
                    && b.bar_spacing >= b.post_size + b.bar_size,
                "balustrade",
                "use positive member sizes and spacings, with the rail covering the posts and bars and fitting on the flight",
            )?;
        }
        Ok(())
    }

    fn elevation(&self, riser: u32) -> f64 {
        if riser == self.risers {
            self.total_rise
        } else {
            self.riser_height() * f64::from(riser)
        }
    }

    fn riser_height(&self) -> f64 {
        self.total_rise / f64::from(self.risers)
    }

    fn tread_depth(&self) -> f64 {
        self.riser_height() / 3.
    }
}

#[derive(Clone, Copy)]
struct Flight {
    start: DVec2,
    direction: DVec2,
    base_riser: u32,
    treads: u32,
    ends_at_landing: bool,
}

impl Flight {
    fn length(self, p: &BuildingStairParams) -> f64 {
        f64::from(self.treads) * p.going
    }

    fn tread_top(self, p: &BuildingStairParams, index: u32) -> f64 {
        p.elevation(self.base_riser + index + 1)
    }
}

/// Build individually closed treads, an intermediate landing when needed,
/// and any optional supports and guards. The last tread reaches the upper
/// level. The lower flight takes the extra riser when the count is odd.
/// Treads and landing have a thickness of one third of a riser.
pub fn build_stair(p: &BuildingStairParams) -> Result<Built> {
    p.validate()?;
    let mut out = StairBuilder {
        params: p,
        placement: Transform::translation(p.origin)
            .mul(&Transform::rotation_z_deg(p.direction_deg)),
        built: Built::default(),
    };
    let mut first = Flight {
        start: DVec2::ZERO,
        direction: DVec2::X,
        base_riser: 0,
        treads: p.risers,
        ends_at_landing: false,
    };
    if p.kind == StairKind::Straight {
        out.flight(first, 1)?;
    } else {
        let lower_risers = p.risers.div_ceil(2);
        first.treads = lower_risers - 1;
        first.ends_at_landing = true;
        let end = first.length(p);
        let (upper_start, upper_direction, landing_width, landing_center_y) = match p.kind {
            StairKind::DogLeg => (
                DVec2::new(end, p.width),
                DVec2::NEG_X,
                2. * p.width,
                p.width / 2.,
            ),
            StairKind::LShaped => (
                DVec2::new(end + p.landing_depth - p.width / 2., p.width / 2.),
                DVec2::Y,
                p.width,
                0.,
            ),
            StairKind::Straight => unreachable!(),
        };
        out.flight(first, 1)?;
        out.flight(
            Flight {
                start: upper_start,
                direction: upper_direction,
                base_riser: lower_risers,
                treads: p.risers - lower_risers,
                ends_at_landing: false,
            },
            2,
        )?;
        let top = p.elevation(lower_risers);
        out.add(
            "landing",
            &p.materials.landing,
            slab(
                [p.landing_depth, landing_width],
                DVec2::new(end + p.landing_depth / 2., landing_center_y),
                top,
                p.tread_depth(),
                0.,
            ),
        )?;
        if let Some(b) = p.balustrade {
            out.landing_guard(end, top, b)?;
        }
    }
    Ok(out.built)
}

struct StairBuilder<'a> {
    params: &'a BuildingStairParams,
    placement: Transform,
    built: Built,
}

impl StairBuilder<'_> {
    fn add(
        &mut self,
        name: &str,
        material: &str,
        mesh: std::result::Result<Mesh, GeomError>,
    ) -> Result<()> {
        let id = format!("{}/{name}", self.params.id);
        check_count(&id, self.built.parts.len() + 1)?;
        let mut mesh = at(&id, mesh)?;
        mesh.transform(&self.placement);
        require(
            crate::masonry::exportable_stair_faces(&mesh),
            &id,
            "recenter the stair or increase component dimensions to survive vertex quantization",
        )?;
        self.built.parts.push(part(&id, material, false, mesh)?);
        Ok(())
    }

    fn flight(&mut self, f: Flight, number: u32) -> Result<()> {
        let p = self.params;
        let turn = f.direction.to_angle().to_degrees();
        let thickness = p.tread_depth();
        for i in 0..f.treads {
            let center = f.start + f.direction * (p.going * (f64::from(i) + 0.5) - p.nosing / 2.);
            self.add(
                &format!("tread/{number}/{}", i + 1),
                &p.materials.treads,
                slab(
                    [p.going + p.nosing, p.width],
                    center,
                    f.tread_top(p, i),
                    thickness,
                    turn,
                ),
            )?;
        }
        let length = f.length(p);
        if let Some(s) = p.stringers {
            let inset = (p.width - s.width) / 2.;
            let top = [
                p.elevation(f.base_riser) - thickness * 0.9,
                f.tread_top(p, f.treads - 1) - thickness * 0.9,
            ];
            for (index, across) in [-inset, inset].into_iter().enumerate() {
                let start = f.start + f.direction.perp() * across;
                self.add(
                    &format!("stringer/{number}/{}", index + 1),
                    &p.materials.stringer,
                    sloped_member(start, f.direction, length, top, s.width, s.depth),
                )?;
            }
        }
        if let Some(b) = p.balustrade {
            self.flight_guard(f, number, b)?;
        }
        Ok(())
    }

    fn flight_guard(&mut self, f: Flight, number: u32, b: BalustradeParams) -> Result<()> {
        let p = self.params;
        let inset = (p.width - b.handrail_size) / 2.;
        let sloped_length = f.length(p) - if f.ends_at_landing { 0. } else { p.going };
        let first = f.tread_top(p, 0);
        let last = f.tread_top(p, f.treads - 1);
        let crown = if f.ends_at_landing {
            p.elevation(f.base_riser + f.treads + 1)
        } else {
            last
        };
        for (side, across) in [-inset, inset].into_iter().enumerate() {
            let start = f.start + f.direction.perp() * across;
            let bend = start + f.direction * sloped_length;
            let name = format!("balustrade/{number}/{}", side + 1);
            if sloped_length > 0. {
                self.guard(
                    &format!("{name}/pitch"),
                    [start, bend],
                    [first + b.height, crown + b.height],
                    b,
                    |distance| f.tread_top(p, ((distance / p.going) as u32).min(f.treads - 1)),
                )?;
            }
            if !f.ends_at_landing {
                self.guard(
                    &format!("{name}/exit"),
                    [bend, bend + f.direction * p.going],
                    [last + b.height; 2],
                    b,
                    |_| last,
                )?;
            }
        }
        Ok(())
    }

    fn landing_guard(&mut self, x: f64, top: f64, b: BalustradeParams) -> Result<()> {
        let p = self.params;
        let inset = b.handrail_size / 2.;
        let far = x + p.landing_depth - inset;
        let near_side = -p.width / 2. + inset;
        let far_side = if p.kind == StairKind::DogLeg {
            p.width * 1.5 - inset
        } else {
            p.width / 2. - inset
        };
        let exit = if p.kind == StairKind::DogLeg {
            DVec2::new(x, far_side)
        } else {
            // The upper flight leaves through the left side of the landing,
            // aligned with its far edge.
            DVec2::new(far, p.width / 2.)
        };
        let points = [
            DVec2::new(x, near_side),
            DVec2::new(far, near_side),
            DVec2::new(far, far_side),
            exit,
        ];
        for (i, pair) in points.windows(2).enumerate() {
            self.guard(
                &format!("balustrade/landing/{}", i + 1),
                [pair[0], pair[1]],
                [top + b.height; 2],
                b,
                |_| top,
            )?;
        }
        if p.kind == StairKind::LShaped && p.landing_depth > p.width {
            self.guard(
                "balustrade/landing/inside",
                [
                    DVec2::new(x + inset, far_side),
                    DVec2::new(x + p.landing_depth - p.width + inset, far_side),
                ],
                [top + b.height; 2],
                b,
                |_| top,
            )?;
        }
        Ok(())
    }

    fn guard(
        &mut self,
        name: &str,
        [start, end]: [DVec2; 2],
        top: [f64; 2],
        b: BalustradeParams,
        deck: impl Fn(f64) -> f64,
    ) -> Result<()> {
        let p = self.params;
        let material = &p.materials.balustrade;
        let length = start.distance(end);
        let direction = (end - start) / length;
        self.add(
            &format!("{name}/handrail"),
            material,
            sloped_member(
                start,
                direction,
                length,
                top,
                b.handrail_size,
                b.handrail_size,
            ),
        )?;
        let post_length = length.min(b.post_size);
        let span = length - post_length;
        let bays = (span / b.post_spacing).ceil() as usize;
        check_count(&format!("{}/{name}/posts", p.id), bays.saturating_add(1))?;
        let pitch = span / bays.max(1) as f64;
        let turn = direction.to_angle().to_degrees();
        let member = |u: f64, size: [f64; 2]| {
            let base = deck(u);
            let height = top[0] + (top[1] - top[0]) * u / length - b.handrail_size / 2. - base;
            let xy = start + direction * u;
            boxed([size[0], size[1], height], xy.extend(base).into(), turn)
        };
        for i in 0..=bays {
            let u = post_length / 2. + i as f64 * pitch;
            self.add(
                &format!("{name}/post/{}", i + 1),
                material,
                member(u, [post_length, b.post_size]),
            )?;
        }
        let spaces = (pitch / b.bar_spacing).ceil() as usize;
        check_count(&format!("{}/{name}/infill", p.id), spaces.max(1))?;
        for bay in 0..bays {
            for bar in 1..spaces {
                let u = post_length / 2. + (bay as f64 + bar as f64 / spaces as f64) * pitch;
                self.add(
                    &format!("{name}/bar/{}/{}", bay + 1, bar),
                    material,
                    member(u, [b.bar_size; 2]),
                )?;
            }
        }
        Ok(())
    }
}

fn slab(
    [length, width]: [f64; 2],
    center: DVec2,
    top: f64,
    thickness: f64,
    direction_deg: f64,
) -> std::result::Result<Mesh, GeomError> {
    let mut mesh = boxed(
        [length, width, thickness],
        center.extend(0.).into(),
        direction_deg,
    )?;
    for point in &mut mesh.positions {
        point[2] = if point[2] == 0. { top - thickness } else { top };
    }
    Ok(mesh)
}

fn sloped_member(
    start: DVec2,
    direction: DVec2,
    length: f64,
    [start_top, end_top]: [f64; 2],
    width: f64,
    depth: f64,
) -> std::result::Result<Mesh, GeomError> {
    let across = direction.perp();
    prism_on_plane(
        &[
            [0., -depth],
            [length, end_top - start_top - depth],
            [length, end_top - start_top],
            [0., 0.],
        ],
        width,
        Frame {
            origin: (start - across * (width / 2.)).extend(start_top).into(),
            tangent: direction.extend(0.).into(),
            up: DVec3::Z.into(),
            inward: across.extend(0.).into(),
        },
    )
}
