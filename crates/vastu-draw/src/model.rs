use std::collections::BTreeMap;

use geo::{Contains, InteriorPoint, Intersects, LineString, MultiPolygon, Polygon, Validation};
use vastu_bim::{Building, Door, Level, Room, Slab, Wall, WallType, Window};

use crate::ir::*;
use crate::{DrawError, invalid};

pub(crate) struct Model<'a> {
    pub building: &'a Building,
    pub levels: BTreeMap<&'a str, &'a Level>,
    pub rooms: BTreeMap<&'a str, &'a Room>,
    pub walls: BTreeMap<&'a str, Host<'a>>,
    pub doors: BTreeMap<&'a str, &'a Door>,
    pub windows: BTreeMap<&'a str, &'a Window>,
}

pub(crate) struct Host<'a> {
    pub wall: &'a Wall,
    pub kind: &'a WallType,
    pub level: &'a Level,
    pub openings: Vec<Opening<'a>>,
}

#[derive(Clone, Copy)]
pub(crate) enum Opening<'a> {
    Door(&'a Door),
    Window(&'a Window),
}

impl<'a> Opening<'a> {
    pub fn id(self) -> &'a str {
        match self {
            Self::Door(d) => &d.id,
            Self::Window(w) => &w.id,
        }
    }

    pub fn span(self) -> [f64; 2] {
        let (x, w) = match self {
            Self::Door(d) => (d.offset, d.width),
            Self::Window(w) => (w.offset, w.width),
        };
        [x - w / 2.0, x + w / 2.0]
    }

    pub fn heights(self) -> [f64; 2] {
        match self {
            Self::Door(d) => [0.0, d.height],
            Self::Window(w) => [w.sill, w.sill + w.height],
        }
    }

    pub fn tag(self) -> String {
        let prefix = match self {
            Self::Door(_) => "D",
            Self::Window(_) => "W",
        };
        format!("{prefix}-{}", self.id())
    }
}

impl Host<'_> {
    /// Site walls (wall type `boundary`: compound or street walls) are not part of the
    /// building envelope, so elevations, sections and building plans omit them.
    pub fn is_site(&self) -> bool {
        self.kind.id == "boundary"
    }

    pub fn heights(&self) -> [f64; 2] {
        [
            self.wall.base_offset,
            self.wall.height.unwrap_or(self.level.height),
        ]
    }

    pub fn footprint(&self) -> [Point; 4] {
        let d = mul(left(self.wall.direction()), self.kind.thickness() / 2.0);
        [
            sub(self.wall.start, d),
            sub(self.wall.end, d),
            add(self.wall.end, d),
            add(self.wall.start, d),
        ]
    }
}

pub(crate) fn require(
    valid: bool,
    id: &str,
    message: &'static str,
    hint: &'static str,
) -> Result<(), DrawError> {
    if valid {
        Ok(())
    } else {
        Err(invalid(id, message, hint))
    }
}

pub(crate) fn sorted<T>(items: &[T], id: impl Fn(&T) -> &str) -> Vec<&T> {
    let mut items: Vec<_> = items.iter().collect();
    items.sort_by_key(|item| id(item));
    items
}

fn index<T>(items: &[T], id: impl Fn(&T) -> &str) -> Result<BTreeMap<&str, &T>, DrawError> {
    let mut map = BTreeMap::new();
    for item in items {
        let key = id(item);
        require(
            !key.trim().is_empty() && map.insert(key, item).is_none(),
            key,
            "empty or duplicate model identifier",
            "give every element a unique identifier",
        )?;
    }
    Ok(map)
}

pub(crate) fn lookup<'a, T>(
    items: &BTreeMap<&str, &'a T>,
    id: &str,
    location: &str,
    kind: &str,
) -> Result<&'a T, DrawError> {
    items.get(id).copied().ok_or_else(|| {
        invalid(
            location,
            format!("unknown {kind} {id:?}"),
            "reference an existing model element",
        )
    })
}

impl<'a> Model<'a> {
    pub fn new(building: &'a Building) -> Result<Self, DrawError> {
        let levels = index(&building.levels, |l| &l.id)?;
        let rooms = index(&building.rooms, |r| &r.id)?;
        let types = index(&building.wall_types, |w| &w.id)?;
        let doors = index(&building.doors, |d| &d.id)?;
        let windows = index(&building.windows, |w| &w.id)?;
        let mut walls = BTreeMap::new();
        for level in levels.values() {
            require(
                level.elevation.is_finite()
                    && positive(level.height)
                    && (level.elevation + level.height).is_finite(),
                &level.id,
                "invalid level elevations",
                "set a finite elevation and positive height",
            )?;
        }
        for room in rooms.values() {
            lookup(&levels, &room.level, &room.id, "level")?;
            checked_polygon(&room.id, &room.boundary, &[])?;
            require(
                room.ceiling_height.is_none_or(positive),
                &room.id,
                "invalid ceiling height",
                "specify a positive ceiling height",
            )?;
        }
        for (id, wall) in index(&building.walls, |w| &w.id)? {
            let level = lookup(&levels, &wall.level, id, "level")?;
            let kind = lookup(&types, &wall.wall_type, id, "wall type")?;
            let host = Host {
                wall,
                kind,
                level,
                openings: Vec::new(),
            };
            let [base, top] = host.heights();
            require(
                finite(wall.start)
                    && finite(wall.end)
                    && positive(wall.length())
                    && base.is_finite()
                    && top.is_finite()
                    && positive(top - base),
                id,
                "degenerate wall",
                "give the wall a nonzero length and finite increasing heights",
            )?;
            require(
                positive(kind.thickness()) && kind.layers.iter().all(|l| positive(l.thickness)),
                &kind.id,
                "invalid wall layer thickness",
                "give each wall layer a positive thickness",
            )?;
            walls.insert(id, host);
        }
        for (host_id, opening) in doors
            .values()
            .map(|d| (d.wall.as_str(), Opening::Door(d)))
            .chain(
                windows
                    .values()
                    .map(|w| (w.wall.as_str(), Opening::Window(w))),
            )
        {
            let host = walls.get_mut(host_id).ok_or_else(|| {
                invalid(
                    opening.id(),
                    format!("unknown host wall {host_id:?}"),
                    "reference an existing host wall",
                )
            })?;
            let [a, b] = opening.span();
            let [bottom, top] = opening.heights();
            let [base, wall_top] = host.heights();
            require(
                finite([a, b])
                    && positive(b - a)
                    && a >= -EPS
                    && b <= host.wall.length() + EPS
                    && finite([bottom, top])
                    && positive(top - bottom)
                    && bottom >= base - EPS
                    && top <= wall_top + EPS,
                opening.id(),
                "opening is degenerate or extends past its host",
                "set a positive opening size and place the opening within the host wall",
            )?;
            for other in &host.openings {
                let [c, d] = other.span();
                let [low, high] = other.heights();
                require(
                    b.min(d) - a.max(c) <= EPS || top.min(high) - bottom.max(low) <= EPS,
                    opening.id(),
                    "openings overlap",
                    "move or resize the overlapping openings",
                )?;
            }
            if let Opening::Door(door) = opening
                && let Some(id) = &door.opens_into
            {
                let room = lookup(&rooms, id, opening.id(), "swing room")?;
                require(
                    room.level == host.wall.level,
                    &door.id,
                    "swing room is on another level",
                    "reference a room on the host level",
                )?;
            }
            host.openings.push(opening);
        }
        for wall in walls.values_mut() {
            wall.openings.sort_by(|a, b| {
                a.span()[0]
                    .total_cmp(&b.span()[0])
                    .then_with(|| a.id().cmp(b.id()))
            });
        }
        for slab in index(&building.slabs, |s| &s.id)?.into_values() {
            lookup(&levels, &slab.level, &slab.id, "level")?;
            checked_polygon(&slab.id, &slab.outline, &slab.holes)?;
            require(
                positive(slab.thickness) && slab.top.is_finite(),
                &slab.id,
                "invalid slab thickness or elevation",
                "set a positive thickness and finite slab top",
            )?;
        }
        for fixture in index(&building.fixtures, |f| &f.id)?.into_values() {
            lookup(&rooms, &fixture.room, &fixture.id, "room")?;
            require(
                finite(fixture.position) && fixture.rotation_deg.is_finite(),
                &fixture.id,
                "invalid fixture placement",
                "set finite coordinates and rotation",
            )?;
        }
        for device in index(&building.devices, |d| &d.id)?.into_values() {
            if let Some(room) = &device.room {
                lookup(&rooms, room, &device.id, "room")?;
            } else {
                let level = device.level.as_deref().unwrap_or_default();
                lookup(&levels, level, &device.id, "level")?;
            }
            require(
                finite(device.position)
                    && device.height.is_finite()
                    && device.load_w.is_finite()
                    && device.height >= 0.0
                    && device.load_w >= 0.0,
                &device.id,
                "invalid device placement or load",
                "set finite coordinates and nonnegative height and load",
            )?;
        }
        for stair in index(&building.stairs, |s| &s.id)?.into_values() {
            let from = lookup(&levels, &stair.from_level, &stair.id, "lower level")?;
            let to = lookup(&levels, &stair.to_level, &stair.id, "upper level")?;
            require(
                start_stair_valid(stair) && positive(to.elevation - from.elevation),
                &stair.id,
                "degenerate stair",
                "use ascending levels, finite placement, and positive width, going and riser count",
            )?;
        }
        Ok(Self {
            building,
            levels,
            rooms,
            walls,
            doors,
            windows,
        })
    }

    pub fn ceiling(&self, room: &Room, anchor: Point) -> f64 {
        room.ceiling_height.unwrap_or_else(|| {
            let level = self.levels[room.level.as_str()];
            self.building
                .slabs
                .iter()
                .filter_map(|slab| {
                    let underside = self.slab_top(slab) - slab.thickness - level.elevation;
                    (underside > EPS && slab_polygon(slab).contains(&geo::Point::from(anchor)))
                        .then_some(underside)
                })
                .fold(level.height, f64::min)
        })
    }

    pub fn slab_top(&self, slab: &Slab) -> f64 {
        self.levels[slab.level.as_str()].elevation + slab.top
    }
}

fn start_stair_valid(s: &vastu_bim::Stair) -> bool {
    use vastu_bim::StairKind;
    let flights_valid = match s.kind {
        StairKind::Straight => {
            s.risers >= 2 && s.landing_depth.is_finite() && s.landing_depth >= 0.0
        }
        StairKind::DogLeg | StairKind::LShaped => s.risers >= 4 && positive(s.landing_depth),
    };
    finite(s.origin)
        && s.direction_deg.is_finite()
        && positive(s.width)
        && positive(s.going)
        && s.risers <= 10_000
        && flights_valid
}

fn ring(points: &[Point]) -> LineString<f64> {
    points.iter().copied().map(geo::Coord::from).collect()
}

pub(crate) fn polygon(points: &[Point]) -> Polygon<f64> {
    Polygon::new(ring(points), Vec::new())
}

pub(crate) fn checked_polygon(
    id: &str,
    points: &[Point],
    holes: &[Vec<Point>],
) -> Result<Polygon<f64>, DrawError> {
    let valid_ring = |p: &[Point]| {
        p.len() >= 3 && p.iter().copied().all(finite) && positive(vastu_bim::polygon_area(p).abs())
    };
    require(
        valid_ring(points) && holes.iter().all(|h| valid_ring(h)),
        id,
        "degenerate polygon ring",
        "provide at least three finite points enclosing nonzero area",
    )?;
    let p = Polygon::new(ring(points), holes.iter().map(|h| ring(h)).collect());
    require(
        p.is_valid(),
        id,
        "invalid polygon or holes",
        "use simple rings with holes strictly within the exterior",
    )?;
    Ok(p)
}

pub(crate) fn slab_polygon(slab: &Slab) -> Polygon<f64> {
    Polygon::new(
        ring(&slab.outline),
        slab.holes.iter().map(|h| ring(h)).collect(),
    )
}

pub(crate) fn anchor(points: &[Point]) -> Point {
    // Validated nonzero simple polygons have a point on or within their interior.
    let p = polygon(points)
        .interior_point()
        .unwrap_or_else(|| geo::Point::from(points[0]));
    [p.x(), p.y()]
}

pub(crate) fn rings(poly: &Polygon<f64>) -> Vec<Vec<Point>> {
    std::iter::once(poly.exterior())
        .chain(poly.interiors())
        .map(|ring| {
            ring.0
                .iter()
                .take(ring.0.len().saturating_sub(1))
                .map(|c| [c.x, c.y])
                .collect()
        })
        .collect()
}

pub(crate) fn union(polys: &[Polygon<f64>]) -> MultiPolygon<f64> {
    use geo::{Orient, orient::Direction};
    let oriented: Vec<_> = polys.iter().map(|p| p.orient(Direction::Default)).collect();
    if oriented.is_empty() {
        MultiPolygon::new(Vec::new())
    } else {
        geo::algorithm::unary_union(&oriented)
    }
}

pub(crate) fn unique(values: &mut Vec<f64>) {
    values.sort_by(f64::total_cmp);
    values.dedup_by(|a, b| (*a - *b).abs() <= EPS);
}

/// Intervals where a line crosses a polygon. Boundary-collinear spans are included.
pub(crate) fn slice(poly: &Polygon<f64>, base: Point, dir: Point) -> Vec<[f64; 2]> {
    let mut positions = Vec::new();
    for ring in rings(poly) {
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (a, b) = (sub(*a, base), sub(*b, base));
            let (ya, yb) = (cross(dir, a), cross(dir, b));
            if ya.abs() <= EPS {
                positions.push(dot(dir, a));
            }
            if (ya > EPS && yb < -EPS) || (ya < -EPS && yb > EPS) {
                positions.push(dot(dir, add(a, mul(sub(b, a), ya / (ya - yb)))));
            }
        }
    }
    unique(&mut positions);
    positions
        .windows(2)
        .filter_map(|w| {
            let p = add(base, mul(dir, (w[0] + w[1]) / 2.0));
            poly.intersects(&geo::Point::from(p))
                .then_some([w[0], w[1]])
        })
        .collect()
}

/// Nominal parapet thickness (a 200 mm block upstand); the model stores height only.
pub(crate) const PARAPET_THICKNESS: f64 = 0.2;

/// A flat roof's perimeter upstand: outline, inner edge, and global base and top elevations.
pub(crate) struct Parapet {
    pub level: String,
    pub outer: Vec<Point>,
    pub inner: Vec<Point>,
    pub base: f64,
    pub top: f64,
}

/// Parapets of all flat roofs, sorted by roof id. Pitched roofs have none.
pub(crate) fn parapets(model: &Model<'_>) -> Result<Vec<Parapet>, DrawError> {
    let mut out = Vec::new();
    for roof in sorted(&model.building.roofs, |r| &r.id) {
        let vastu_bim::RoofKind::Flat { parapet_height, .. } = roof.kind else {
            continue;
        };
        if parapet_height <= EPS {
            continue;
        }
        let level = lookup(&model.levels, &roof.level, &roof.id, "level")?;
        checked_polygon(&roof.id, &roof.outline, &[])?;
        require(
            parapet_height.is_finite(),
            &roof.id,
            "invalid parapet height",
            "specify a finite parapet height",
        )?;
        let mut outer = roof.outline.clone();
        if vastu_bim::polygon_area(&outer) < 0.0 {
            outer.reverse();
        }
        let inner = inset(&outer, PARAPET_THICKNESS).unwrap_or_default();
        out.push(Parapet {
            level: roof.level.clone(),
            outer,
            inner,
            base: level.elevation,
            top: level.elevation + parapet_height,
        });
    }
    Ok(out)
}

/// Offset a counter-clockwise simple polygon inwards by `d`, joining offset edges at their
/// intersections. Returns `None` if an edge is degenerate or the result is not smaller.
fn inset(ring: &[Point], d: f64) -> Option<Vec<Point>> {
    let n = ring.len();
    let lines: Vec<(Point, Point)> = (0..n)
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % n]);
            let len = distance(a, b);
            (len > EPS).then(|| {
                let dir = mul(sub(b, a), 1.0 / len);
                (add(a, mul(left(dir), d)), dir)
            })
        })
        .collect::<Option<_>>()?;
    let out: Vec<Point> = (0..n)
        .map(|i| {
            let (p, u) = lines[(i + n - 1) % n];
            let (q, v) = lines[i];
            let denom = cross(u, v);
            (denom.abs() > EPS).then(|| add(q, mul(v, cross(sub(q, p), u) / denom)))
        })
        .collect::<Option<_>>()?;
    let (outer, inner) = (vastu_bim::polygon_area(ring), vastu_bim::polygon_area(&out));
    (inner > EPS && inner < outer && out.iter().copied().all(finite)).then_some(out)
}
