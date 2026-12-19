//! Selectors and element properties: what a check's `applies_to` picks and what an
//! expression can read from each element. All measurements are in metres, square metres
//! and degrees; ratios and counts are plain numbers.

use crate::expr::Dim;
use std::collections::BTreeMap;
use vastu_bim::{
    BeamKind, Building, ElementClass, FixtureKind, Id, P2, RoofKind, Room, RoomUse, Section,
    StairKind, Wall, polygon_area,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Room,
    Door,
    Window,
    Stair,
    Wall,
    Level,
    Roof,
    /// The plot with the buildings on it (one element, `plot`); needs `Building.site`.
    Plot,
    Column,
    Beam,
    Footing,
    /// One concrete specification per element class, from the structural materials.
    Concrete,
    /// One design live load per room use, from the structural loads.
    Load,
}

/// A parsed `applies_to` selector.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selector {
    pub kind: Kind,
    /// Filter words; empty means all elements of the kind.
    pub words: Vec<String>,
}

const USES: &[&str] = &[
    "entrance",
    "majlis",
    "living",
    "dining",
    "family",
    "kitchen",
    "pantry",
    "bedroom",
    "master_bedroom",
    "maid_room",
    "bathroom",
    "wc",
    "laundry",
    "store",
    "corridor",
    "stair",
    "lobby",
    "garage",
    "plant",
    "balcony",
    "terrace",
    "roof",
    "other",
];
const HABITABLE: &[&str] = &[
    "living",
    "majlis",
    "dining",
    "family",
    "bedroom",
    "master_bedroom",
    "maid_room",
];
const WET: &[&str] = &["bathroom", "wc", "laundry"];
const CLASSES: &[&str] = &[
    "foundation",
    "ground_beam",
    "column",
    "beam",
    "slab",
    "wall",
];

impl Selector {
    /// Parse `kind[:filter,...]` (`/` is accepted in place of `:`).
    /// Kinds: room, door, window, stair, wall, level, roof, plot, column, beam, footing,
    /// concrete, load. Filters: rooms take uses (for example `bedroom,master_bedroom`) or
    /// the groups `habitable` and `wet`; doors take `main`, `internal`, `external` (main
    /// entrances are external) or a room use or group (the room it opens into, or every room it touches
    /// if it has none, so `door:bedroom` is every bedroom door); windows and walls take `internal` or
    /// `external`; roofs take `flat` or `pitched`; beams take `floor`, `roof` or `ground`;
    /// concrete takes an element class (`foundation`, `ground_beam`, `column`, `beam`,
    /// `slab`, `wall`); loads take room uses or groups, or `inaccessible_roof`; `*`
    /// selects all.
    pub fn parse(text: &str) -> Result<Selector, String> {
        let text = text.trim();
        let (k, f) = match text.find([':', '/']) {
            Some(i) => (&text[..i], &text[i + 1..]),
            None => (text, "*"),
        };
        let kind = match k.trim() {
            "room" | "rooms" => Kind::Room,
            "door" | "doors" => Kind::Door,
            "window" | "windows" => Kind::Window,
            "stair" | "stairs" => Kind::Stair,
            "wall" | "walls" => Kind::Wall,
            "level" | "levels" => Kind::Level,
            "roof" | "roofs" => Kind::Roof,
            "plot" | "site" => Kind::Plot,
            "column" | "columns" => Kind::Column,
            "beam" | "beams" => Kind::Beam,
            "footing" | "footings" => Kind::Footing,
            "concrete" => Kind::Concrete,
            "load" | "loads" => Kind::Load,
            other => {
                return Err(format!(
                    "unknown selector kind `{other}`; use room, door, window, stair, wall, level, roof, plot, column, beam, footing, concrete or load"
                ));
            }
        };
        let words: Vec<String> = f
            .split(',')
            .map(|w| w.trim().to_string())
            .filter(|w| !w.is_empty() && w != "*")
            .collect();
        for w in &words {
            let ok = match kind {
                Kind::Room => w == "habitable" || w == "wet" || USES.contains(&w.as_str()),
                Kind::Door => {
                    matches!(w.as_str(), "main" | "internal" | "external")
                        || w == "habitable"
                        || w == "wet"
                        || USES.contains(&w.as_str())
                }
                Kind::Window | Kind::Wall => matches!(w.as_str(), "internal" | "external"),
                Kind::Roof => matches!(w.as_str(), "flat" | "pitched"),
                Kind::Beam => matches!(w.as_str(), "floor" | "roof" | "ground"),
                Kind::Concrete => CLASSES.contains(&w.as_str()),
                Kind::Load => {
                    w == "habitable"
                        || w == "wet"
                        || w == "inaccessible_roof"
                        || USES.contains(&w.as_str())
                }
                Kind::Stair | Kind::Level | Kind::Plot | Kind::Column | Kind::Footing => false,
            };
            if !ok {
                return Err(format!("unknown filter `{w}` for this selector kind"));
            }
        }
        Ok(Selector { kind, words })
    }
}

fn room_matches(r: &Room, word: &str) -> bool {
    let u = use_name(&r.room_use);
    match word {
        "habitable" => HABITABLE.contains(&u.as_str()),
        "wet" => WET.contains(&u.as_str()),
        "other" => matches!(r.room_use, RoomUse::Other(_)),
        x => x == u,
    }
}

/// Dimension of a property, or `None` if the kind has no such property.
pub fn prop_dim(kind: Kind, name: &str) -> Option<Dim> {
    let (l, a, n, g) = (Dim::LEN, Dim::AREA, Dim::NONE, Dim::ANGLE);
    Some(match (kind, name) {
        (Kind::Room, "area" | "gross_area" | "window_area") => a,
        (Kind::Room, "width" | "ceiling_height") => l,
        (
            Kind::Room,
            "window_ratio" | "window_count" | "door_count" | "fixture_count" | "wc_count"
            | "basin_count" | "sink_count" | "shower_count" | "bath_count",
        ) => n,
        (Kind::Door, "width" | "height") => l,
        (Kind::Door, "fire_rating") => n,
        (Kind::Window, "width" | "height" | "sill" | "head") => l,
        (Kind::Window, "area") => a,
        (
            Kind::Stair,
            "width" | "riser" | "going" | "headroom" | "landing_depth" | "rise" | "two_r_plus_g",
        ) => l,
        (Kind::Stair, "risers") => n,
        (Kind::Wall, "length" | "thickness" | "height") => l,
        (Kind::Level, "elevation" | "height") => l,
        (Kind::Level, "window_area" | "floor_area") => a,
        (Kind::Level, "window_floor_ratio") => n,
        (Kind::Stair, "flight_risers") => n,
        (Kind::Plot, "area" | "footprint") => a,
        (Kind::Plot, "coverage") => n,
        (
            Kind::Plot,
            "height" | "setback_street" | "setback_other" | "setback_min" | "setback_south"
            | "setback_north" | "setback_east" | "setback_west",
        ) => l,
        (Kind::Roof, "structure_area" | "area") => a,
        (Kind::Roof, "structure_coverage") => n,
        (Kind::Column, "width" | "height") => l,
        (Kind::Column, "slenderness" | "kl_r") => n,
        (Kind::Beam, "span" | "depth" | "width") => l,
        (Kind::Beam, "span_depth") => n,
        (Kind::Footing, "thickness") => l,
        (Kind::Footing, "bearing_utilisation") => n,
        (Kind::Concrete, "cover") => l,
        (Kind::Concrete, "fck") => n,
        (Kind::Load, "live") => n,
        (Kind::Roof, "thickness" | "parapet_height") => l,
        (Kind::Roof, "fall") => n,
        (Kind::Roof, "pitch") => g,
        _ => return None,
    })
}

pub type Props = BTreeMap<&'static str, f64>;

/// One selected element with its properties. Missing properties are absent.
pub struct Element {
    pub id: Id,
    pub props: Props,
}

fn dist_point_segment(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 == 0.0 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
    };
    let (qx, qy) = (a[0] + t * dx, a[1] + t * dy);
    ((p[0] - qx).powi(2) + (p[1] - qy).powi(2)).sqrt()
}

fn dist_to_boundary(p: P2, poly: &[P2]) -> f64 {
    (0..poly.len())
        .map(|i| dist_point_segment(p, poly[i], poly[(i + 1) % poly.len()]))
        .fold(f64::INFINITY, f64::min)
}

/// Even-odd point in polygon.
pub fn inside(p: P2, poly: &[P2]) -> bool {
    let mut c = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            c = !c;
        }
    }
    c
}

/// Smallest side of the bounding rectangle over the polygon's edge directions.
fn min_width(poly: &[P2]) -> f64 {
    let n = poly.len();
    let mut best = f64::INFINITY;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = (dx * dx + dy * dy).sqrt();
        if l == 0.0 {
            continue;
        }
        let (nx, ny) = (-dy / l, dx / l);
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in poly {
            let s = (p[0] - a[0]) * nx + (p[1] - a[1]) * ny;
            lo = lo.min(s);
            hi = hi.max(s);
        }
        best = best.min(hi - lo);
    }
    best
}

fn ccw(poly: &[P2]) -> Vec<P2> {
    let mut v = poly.to_vec();
    if polygon_area(&v) < 0.0 {
        v.reverse();
    }
    v
}

fn is_convex(poly: &[P2]) -> bool {
    let n = poly.len();
    (0..n).all(|i| {
        let (a, b, c) = (poly[i], poly[(i + 1) % n], poly[(i + 2) % n]);
        (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]) >= -1e-9
    })
}

/// Keep the part of `poly` at least `inset` to the left of the directed line a→b.
fn clip_left(poly: &[P2], a: P2, b: P2, inset: f64) -> Vec<P2> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = (dx * dx + dy * dy).sqrt();
    let side = |p: P2| ((p[0] - a[0]) * -dy + (p[1] - a[1]) * dx) / l - inset;
    let mut out = Vec::new();
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        let (sp, sq) = (side(p), side(q));
        if sp >= 0.0 {
            out.push(p);
        }
        if (sp >= 0.0) != (sq >= 0.0) {
            let t = sp / (sp - sq);
            out.push([p[0] + t * (q[0] - p[0]), p[1] + t * (q[1] - p[1])]);
        }
    }
    out
}

/// Room polygon with half the thickness of each bounding wall removed (convex rooms only).
fn net_polygon(room: &Room, walls: &[&Wall], half: &dyn Fn(&Wall) -> f64) -> Option<Vec<P2>> {
    let poly = ccw(&room.boundary);
    if poly.len() < 3 || !is_convex(&poly) {
        return None;
    }
    let mut net = poly.clone();
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        if len == 0.0 {
            continue;
        }
        let mut inset: f64 = 0.0;
        for w in walls {
            // The wall centreline must run along this edge for more than a token length.
            let d = |p: P2| {
                let (wx, wy) = (w.end[0] - w.start[0], w.end[1] - w.start[1]);
                let wl = (wx * wx + wy * wy).sqrt();
                if wl == 0.0 {
                    f64::INFINITY
                } else {
                    (((p[0] - w.start[0]) * -wy + (p[1] - w.start[1]) * wx) / wl).abs()
                }
            };
            if d(a) > 0.05 || d(b) > 0.05 {
                continue;
            }
            let (ex, ey) = ((b[0] - a[0]) / len, (b[1] - a[1]) / len);
            let proj = |p: P2| (p[0] - a[0]) * ex + (p[1] - a[1]) * ey;
            let (s, e) = (proj(w.start), proj(w.end));
            let overlap = s.max(e).min(len) - s.min(e).max(0.0);
            if overlap > 0.05 {
                inset = inset.max(half(w));
            }
        }
        net = clip_left(&net, a, b, inset);
        if net.len() < 3 {
            return None;
        }
    }
    Some(net)
}

/// Everything derived once per building.
pub struct Context<'a> {
    pub b: &'a Building,
    half_thickness: BTreeMap<&'a str, f64>,
    external_type: BTreeMap<&'a str, bool>,
    /// room id -> (net polygon)
    nets: BTreeMap<&'a str, Option<Vec<P2>>>,
}

impl<'a> Context<'a> {
    pub fn new(b: &'a Building) -> Self {
        let half_thickness = b
            .wall_types
            .iter()
            .map(|t| (t.id.as_str(), t.thickness() / 2.0))
            .collect();
        let external_type = b
            .wall_types
            .iter()
            .map(|t| (t.id.as_str(), t.external))
            .collect();
        let mut ctx = Context {
            b,
            half_thickness,
            external_type,
            nets: BTreeMap::new(),
        };
        let nets = b
            .rooms
            .iter()
            .map(|r| {
                let walls: Vec<&Wall> = b.walls.iter().filter(|w| w.level == r.level).collect();
                let half = |w: &Wall| {
                    ctx.half_thickness
                        .get(w.wall_type.as_str())
                        .copied()
                        .unwrap_or(0.0)
                };
                (r.id.as_str(), net_polygon(r, &walls, &half))
            })
            .collect();
        ctx.nets = nets;
        ctx
    }

    fn wall(&self, id: &str) -> Option<&'a Wall> {
        self.b.walls.iter().find(|w| w.id == id)
    }

    fn wall_external(&self, w: &Wall) -> bool {
        self.external_type
            .get(w.wall_type.as_str())
            .copied()
            .unwrap_or(false)
    }

    fn level_of(&self, id: &str) -> Option<&'a vastu_bim::Level> {
        self.b.levels.iter().find(|l| l.id == id)
    }

    fn tol(&self, w: &Wall) -> f64 {
        self.half_thickness
            .get(w.wall_type.as_str())
            .copied()
            .unwrap_or(0.0)
            + 0.05
    }

    /// Rooms on the wall's level whose boundary runs along the point.
    fn rooms_at(&self, w: &Wall, p: P2) -> Vec<&'a Room> {
        self.b
            .rooms
            .iter()
            .filter(|r| r.level == w.level && dist_to_boundary(p, &r.boundary) <= self.tol(w))
            .collect()
    }

    fn is_main_door(&self, d: &vastu_bim::Door) -> bool {
        let Some(w) = self.wall(&d.wall) else {
            return false;
        };
        if !self.wall_external(w) {
            return false;
        }
        let entrance = |r: &Room| matches!(r.room_use, RoomUse::Entrance | RoomUse::Lobby);
        if let Some(room) = &d.opens_into
            && self.b.rooms.iter().any(|r| &r.id == room && entrance(r))
        {
            return true;
        }
        self.rooms_at(w, w.point_at(d.offset))
            .iter()
            .any(|r| entrance(r))
    }

    /// Does the door lead to a room whose use or group is one of the selector words? The room
    /// the leaf swings into is the destination; a door without one (sliding, exterior swing)
    /// counts for every room it touches.
    fn door_room_match(&self, d: &vastu_bim::Door, words: &[String]) -> bool {
        let Some(w) = self.wall(&d.wall) else {
            return false;
        };
        let rooms: Vec<&Room> = match &d.opens_into {
            Some(id) => self.b.rooms.iter().filter(|r| &r.id == id).collect(),
            None => self.rooms_at(w, w.point_at(d.offset)),
        };
        words
            .iter()
            .filter(|x| !matches!(x.as_str(), "main" | "internal" | "external"))
            .any(|x| rooms.iter().any(|r| room_matches(r, x)))
    }

    fn ceiling_height(&self, r: &Room) -> Option<f64> {
        if let Some(h) = r.ceiling_height {
            return Some(h);
        }
        let level = self.level_of(&r.level)?;
        let above = self
            .b
            .levels
            .iter()
            .filter(|l| l.elevation > level.elevation + 1e-9)
            .min_by(|a, c| a.elevation.total_cmp(&c.elevation));
        let soffit = above
            .and_then(|l| {
                self.b
                    .slabs
                    .iter()
                    .filter(|s| s.level == l.id)
                    .map(|s| s.thickness)
                    .reduce(f64::max)
            })
            .or_else(|| {
                self.b
                    .roofs
                    .iter()
                    .filter(|x| x.level == level.id)
                    .map(|x| x.thickness)
                    .reduce(f64::max)
            })
            .unwrap_or(0.0);
        Some(level.height - soffit)
    }

    fn room_props(&self, r: &Room) -> Props {
        let mut p = Props::new();
        let gross = r.gross_area();
        p.insert("gross_area", gross);
        let net = self.nets.get(r.id.as_str()).and_then(|n| n.as_ref());
        p.insert("area", net.map_or(gross, |n| polygon_area(n).abs()));
        p.insert("width", min_width(net.map_or(&r.boundary[..], |n| &n[..])));
        if let Some(h) = self.ceiling_height(r) {
            p.insert("ceiling_height", h);
        }
        let mut win_area = 0.0;
        let mut win_count = 0.0;
        for win in &self.b.windows {
            if let Some(w) = self.wall(&win.wall)
                && w.level == r.level
                && dist_to_boundary(w.point_at(win.offset), &r.boundary) <= self.tol(w)
            {
                win_area += win.width * win.height;
                win_count += 1.0;
            }
        }
        p.insert("window_area", win_area);
        p.insert("window_count", win_count);
        if p["area"] > 0.0 {
            p.insert("window_ratio", win_area / p["area"]);
        }
        let door_count = self
            .b
            .doors
            .iter()
            .filter(|d| {
                self.wall(&d.wall).is_some_and(|w| {
                    w.level == r.level
                        && dist_to_boundary(w.point_at(d.offset), &r.boundary) <= self.tol(w)
                })
            })
            .count();
        p.insert("door_count", door_count as f64);
        let count = |f: &dyn Fn(&FixtureKind) -> bool| {
            self.b
                .fixtures
                .iter()
                .filter(|x| x.room == r.id && f(&x.kind))
                .count() as f64
        };
        p.insert("fixture_count", count(&|_| true));
        p.insert("wc_count", count(&|k| *k == FixtureKind::Wc));
        p.insert("basin_count", count(&|k| *k == FixtureKind::Basin));
        p.insert("sink_count", count(&|k| *k == FixtureKind::KitchenSink));
        p.insert("shower_count", count(&|k| *k == FixtureKind::Shower));
        p.insert("bath_count", count(&|k| *k == FixtureKind::Bathtub));
        p
    }

    /// Plan sample points on the stair run with the height of the walking surface above
    /// the lower level's floor. Mirrors the stair geometry built by the building compiler.
    fn stair_samples(&self, s: &vastu_bim::Stair, rise: f64) -> Vec<(P2, f64)> {
        let (sin, cos) = s.direction_deg.to_radians().sin_cos();
        let to_plan = |lx: f64, ly: f64| {
            [
                s.origin[0] + cos * lx - sin * ly,
                s.origin[1] + sin * lx + cos * ly,
            ]
        };
        let first = if s.kind == StairKind::Straight {
            s.risers
        } else {
            s.risers / 2
        };
        let run = f64::from(first) * s.going;
        let half = s.width / 2.0;
        let mut out = Vec::new();
        for i in 0..s.risers {
            let top = f64::from(i + 1) * rise;
            if i < first {
                out.push((to_plan((f64::from(i) + 0.5) * s.going, 0.0), top));
                continue;
            }
            let x = (f64::from(i - first) + 0.5) * s.going;
            let at = match s.kind {
                StairKind::DogLeg => to_plan(run - x, s.width),
                _ => to_plan(run + s.landing_depth / 2.0, half + x),
            };
            out.push((at, top));
        }
        if first > 0 && first < s.risers {
            let c = match s.kind {
                StairKind::DogLeg => to_plan(run + s.landing_depth / 2.0, half),
                _ => to_plan(run + s.landing_depth / 2.0, 0.0),
            };
            out.push((c, f64::from(first) * rise));
        }
        out
    }

    /// Smallest clear height between the walking surface and the underside of the slab
    /// above, over the parts of the stair that run under solid slab.
    fn stair_headroom(&self, s: &vastu_bim::Stair, rise: f64) -> Option<f64> {
        let from = self.level_of(&s.from_level)?;
        let to = self.level_of(&s.to_level)?;
        let slabs: Vec<_> = self
            .b
            .slabs
            .iter()
            .filter(|x| x.level == s.to_level)
            .collect();
        let mut best: Option<f64> = None;
        for (p, h) in self.stair_samples(s, rise) {
            for slab in &slabs {
                if inside(p, &slab.outline) && !slab.holes.iter().any(|hole| inside(p, hole)) {
                    let soffit = to.elevation + slab.top - slab.thickness;
                    let clear = soffit - (from.elevation + h);
                    best = Some(best.map_or(clear, |b| b.min(clear)));
                }
            }
        }
        best
    }

    /// Select elements and compute their properties.
    pub fn select(&self, sel: &Selector) -> Vec<Element> {
        let b = self.b;
        let has = |w: &str| sel.words.iter().any(|x| x == w);
        let any = sel.words.is_empty();
        match sel.kind {
            Kind::Room => b
                .rooms
                .iter()
                .filter(|r| {
                    let u = use_name(&r.room_use);
                    any || sel.words.iter().any(|w| match w.as_str() {
                        "habitable" => HABITABLE.contains(&u.as_str()),
                        "wet" => WET.contains(&u.as_str()),
                        "other" => matches!(r.room_use, RoomUse::Other(_)),
                        x => x == u,
                    })
                })
                .map(|r| Element {
                    id: r.id.clone(),
                    props: self.room_props(r),
                })
                .collect(),
            Kind::Door => b
                .doors
                .iter()
                .filter(|d| {
                    let ext = self.wall(&d.wall).is_some_and(|w| self.wall_external(w));
                    any || (has("main") && self.is_main_door(d))
                        || (has("internal") && !ext)
                        || (has("external") && ext)
                        || self.door_room_match(d, &sel.words)
                })
                .map(|d| {
                    let mut p = Props::new();
                    p.insert("width", d.width);
                    p.insert("height", d.height);
                    if let Some(f) = d.fire_rating_min {
                        p.insert("fire_rating", f64::from(f));
                    }
                    Element {
                        id: d.id.clone(),
                        props: p,
                    }
                })
                .collect(),
            Kind::Window => b
                .windows
                .iter()
                .filter(|x| {
                    let ext = self.wall(&x.wall).is_some_and(|w| self.wall_external(w));
                    any || (has("external") && ext) || (has("internal") && !ext)
                })
                .map(|x| {
                    let mut p = Props::new();
                    p.insert("width", x.width);
                    p.insert("height", x.height);
                    p.insert("sill", x.sill);
                    p.insert("head", x.sill + x.height);
                    p.insert("area", x.width * x.height);
                    Element {
                        id: x.id.clone(),
                        props: p,
                    }
                })
                .collect(),
            Kind::Stair => b
                .stairs
                .iter()
                .map(|s| {
                    let mut p = Props::new();
                    p.insert("width", s.width);
                    p.insert("going", s.going);
                    p.insert("risers", f64::from(s.risers));
                    let first = if s.kind == StairKind::Straight {
                        s.risers
                    } else {
                        s.risers / 2
                    };
                    p.insert("flight_risers", f64::from(first.max(s.risers - first)));
                    if s.kind != StairKind::Straight {
                        p.insert("landing_depth", s.landing_depth);
                    }
                    if let Some(r) = s.riser_height(&b.levels) {
                        p.insert("riser", r);
                        p.insert("rise", r * f64::from(s.risers));
                        p.insert("two_r_plus_g", 2.0 * r + s.going);
                        if let Some(h) = self.stair_headroom(s, r) {
                            p.insert("headroom", h);
                        }
                    }
                    Element {
                        id: s.id.clone(),
                        props: p,
                    }
                })
                .collect(),
            Kind::Wall => b
                .walls
                .iter()
                .filter(|w| {
                    let ext = self.wall_external(w);
                    any || (has("external") && ext) || (has("internal") && !ext)
                })
                .map(|w| {
                    let mut p = Props::new();
                    p.insert("length", w.length());
                    if let Some(t) = self.half_thickness.get(w.wall_type.as_str()) {
                        p.insert("thickness", t * 2.0);
                    }
                    if let Some(h) = w
                        .height
                        .or_else(|| self.level_of(&w.level).map(|l| l.height))
                    {
                        p.insert("height", h);
                    }
                    Element {
                        id: w.id.clone(),
                        props: p,
                    }
                })
                .collect(),
            Kind::Level => b
                .levels
                .iter()
                .map(|l| {
                    let mut p = Props::new();
                    p.insert("elevation", l.elevation);
                    p.insert("height", l.height);
                    let floor: f64 = b
                        .rooms
                        .iter()
                        .filter(|r| r.level == l.id)
                        .map(Room::gross_area)
                        .fold(0.0, |a, v| a + v);
                    let glazing: f64 = b
                        .windows
                        .iter()
                        .filter(|x| self.wall(&x.wall).is_some_and(|w| w.level == l.id))
                        .map(|x| x.width * x.height)
                        .fold(0.0, |a, v| a + v);
                    p.insert("floor_area", floor);
                    p.insert("window_area", glazing);
                    if floor > 0.0 {
                        p.insert("window_floor_ratio", glazing / floor);
                    }
                    Element {
                        id: l.id.clone(),
                        props: p,
                    }
                })
                .collect(),
            Kind::Roof => b
                .roofs
                .iter()
                .filter(|r| {
                    let flat = matches!(r.kind, RoofKind::Flat { .. });
                    any || (has("flat") && flat) || (has("pitched") && !flat)
                })
                .map(|r| {
                    let mut p = Props::new();
                    p.insert("thickness", r.thickness);
                    let area = polygon_area(&r.outline).abs();
                    p.insert("area", area);
                    // Enclosed rooms standing on the roof (stair head, store, plant room),
                    // not open terraces.
                    let structures: f64 = b
                        .rooms
                        .iter()
                        .filter(|x| {
                            x.level == r.level
                                && !matches!(
                                    x.room_use,
                                    RoomUse::Roof | RoomUse::Terrace | RoomUse::Balcony
                                )
                        })
                        .map(Room::gross_area)
                        .sum();
                    p.insert("structure_area", structures);
                    if area > 0.0 {
                        p.insert("structure_coverage", structures / area);
                    }
                    match r.kind {
                        RoofKind::Flat {
                            fall,
                            parapet_height,
                        } => {
                            p.insert("fall", fall);
                            p.insert("parapet_height", parapet_height);
                        }
                        RoofKind::Pitched { pitch_deg, .. } => {
                            p.insert("pitch", pitch_deg);
                        }
                    }
                    Element {
                        id: r.id.clone(),
                        props: p,
                    }
                })
                .collect(),
            Kind::Plot => self.plot_elements(),
            Kind::Column => b
                .structure
                .iter()
                .flat_map(|st| st.columns.iter())
                .map(|c| {
                    let mut p = Props::new();
                    let (least, radius_factor) = match c.section {
                        Section::Rect { b, h } => (b.min(h), 0.288_675),
                        Section::Circle { d } => (d, 0.25),
                    };
                    let height = c.top - c.base;
                    p.insert("width", least);
                    p.insert("height", height);
                    if least > 0.0 {
                        p.insert("slenderness", height / least);
                        p.insert("kl_r", height / (least * radius_factor));
                    }
                    Element {
                        id: c.id.clone(),
                        props: p,
                    }
                })
                .collect(),
            Kind::Beam => b
                .structure
                .iter()
                .flat_map(|st| st.beams.iter())
                .filter(|x| {
                    any || sel.words.iter().any(|w| {
                        matches!(
                            (w.as_str(), x.kind),
                            ("floor", BeamKind::Floor)
                                | ("roof", BeamKind::Roof)
                                | ("ground", BeamKind::Ground)
                        )
                    })
                })
                .map(|x| {
                    let mut p = Props::new();
                    p.insert("span", x.span());
                    p.insert("depth", x.h);
                    p.insert("width", x.b);
                    if x.h > 0.0 {
                        p.insert("span_depth", x.span() / x.h);
                    }
                    Element {
                        id: x.id.clone(),
                        props: p,
                    }
                })
                .collect(),
            Kind::Footing => b
                .structure
                .iter()
                .flat_map(|st| st.footings.iter().map(move |f| (st, f)))
                .map(|(st, f)| {
                    let mut p = Props::new();
                    p.insert("thickness", f.thickness);
                    if let Some(c) = st
                        .checks
                        .iter()
                        .find(|c| c.element == f.id && c.check == "bearing_pressure")
                    {
                        p.insert("bearing_utilisation", c.utilisation);
                    }
                    Element {
                        id: f.id.clone(),
                        props: p,
                    }
                })
                .collect(),
            Kind::Concrete => b
                .structure
                .iter()
                .flat_map(|st| st.materials.concrete.iter())
                .filter(|c| any || sel.words.iter().any(|w| *w == class_name(c.element)))
                .map(|c| {
                    let mut p = Props::new();
                    p.insert("cover", c.cover_mm / 1000.0);
                    p.insert("fck", c.fck_mpa);
                    Element {
                        id: class_name(c.element).to_string(),
                        props: p,
                    }
                })
                .collect(),
            Kind::Load => {
                let Some(st) = &b.structure else {
                    return Vec::new();
                };
                let mut out: Vec<Element> = st
                    .loads
                    .live
                    .iter()
                    .filter(|l| {
                        any || sel.words.iter().any(|w| {
                            let u = use_name(&l.room_use);
                            match w.as_str() {
                                "habitable" => HABITABLE.contains(&u.as_str()),
                                "wet" => WET.contains(&u.as_str()),
                                x => x == u,
                            }
                        })
                    })
                    .map(|l| {
                        let mut p = Props::new();
                        p.insert("live", l.kn_m2);
                        Element {
                            id: use_name(&l.room_use),
                            props: p,
                        }
                    })
                    .collect();
                if any || has("inaccessible_roof") {
                    let mut p = Props::new();
                    p.insert("live", st.loads.inaccessible_roof_live.value);
                    out.push(Element {
                        id: "inaccessible_roof".into(),
                        props: p,
                    });
                }
                out
            }
        }
    }

    /// The plot and everything built on it: footprint, coverage, setbacks and height.
    ///
    /// The plot is assumed convex. The street is taken to be the edge facing south (outward
    /// normal pointing to -y) because `Site` carries no street edge yet. The building
    /// outline is every wall that bounds a room (fences do not), every roof outline and
    /// every slab that is not thin ground paving (top below 0.1 m on a level below 0.5 m),
    /// so annexes and service blocks count.
    fn plot_elements(&self) -> Vec<Element> {
        let b = self.b;
        let Some(site) = b.site.as_ref().filter(|s| s.plot.len() >= 3) else {
            return Vec::new();
        };
        let plot = ccw(&site.plot);
        let plot_area = polygon_area(&plot).abs();
        let mut p = Props::new();
        p.insert("area", plot_area);

        // Building outline: closed polygons for coverage, points with a clearance for setbacks.
        let mut polys: Vec<Vec<P2>> = Vec::new();
        let mut pts: Vec<(P2, f64)> = Vec::new();
        for r in &b.roofs {
            polys.push(r.outline.clone());
        }
        for s in &b.slabs {
            let level_elev = self.level_of(&s.level).map_or(0.0, |l| l.elevation);
            if s.top >= 0.1 || level_elev >= 0.5 {
                polys.push(s.outline.clone());
            }
        }
        for w in &b.walls {
            // Only walls that bound a room belong to a building; fences and boundary walls
            // have none.
            if self.rooms_at(w, w.point_at(w.length() / 2.0)).is_empty() {
                continue;
            }
            let half = self
                .half_thickness
                .get(w.wall_type.as_str())
                .copied()
                .unwrap_or(0.0);
            pts.push((w.start, half));
            pts.push((w.end, half));
        }
        for poly in &polys {
            pts.extend(poly.iter().map(|q| (*q, 0.0)));
        }
        if pts.is_empty() {
            return vec![Element {
                id: "plot".into(),
                props: p,
            }];
        }

        // Footprint: union of the outlines on a 0.1 m grid (cell centres).
        let step = 0.1;
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for q in &plot {
            x0 = x0.min(q[0]);
            y0 = y0.min(q[1]);
            x1 = x1.max(q[0]);
            y1 = y1.max(q[1]);
        }
        let (nx, ny) = (
            ((x1 - x0) / step).ceil() as usize,
            ((y1 - y0) / step).ceil() as usize,
        );
        let mut cells = 0usize;
        for iy in 0..ny {
            for ix in 0..nx {
                let c = [x0 + (ix as f64 + 0.5) * step, y0 + (iy as f64 + 0.5) * step];
                if polys.iter().any(|poly| inside(c, poly)) {
                    cells += 1;
                }
            }
        }
        let footprint = cells as f64 * step * step;
        p.insert("footprint", footprint);
        if plot_area > 0.0 {
            p.insert("coverage", footprint / plot_area);
        }

        // Setbacks: smallest distance from the building to each plot edge (convex plot).
        let n = plot.len();
        let mut min_all = f64::INFINITY;
        let mut other = f64::INFINITY;
        for i in 0..n {
            let (a, c) = (plot[i], plot[(i + 1) % n]);
            let (dx, dy) = (c[0] - a[0], c[1] - a[1]);
            let l = (dx * dx + dy * dy).sqrt();
            if l == 0.0 {
                continue;
            }
            // Inward normal of a counter-clockwise polygon is the left normal.
            let (nxn, nyn) = (-dy / l, dx / l);
            let gap = pts
                .iter()
                .map(|(q, half)| (q[0] - a[0]) * nxn + (q[1] - a[1]) * nyn - half)
                .fold(f64::INFINITY, f64::min);
            let gap = (gap * 1e6).round() / 1e6 + 0.0;
            // Outward normal is the negative of the inward one.
            let name = if nyn > 0.7 {
                "setback_south"
            } else if nyn < -0.7 {
                "setback_north"
            } else if nxn > 0.7 {
                "setback_west"
            } else if nxn < -0.7 {
                "setback_east"
            } else {
                "setback_other_edge"
            };
            if name == "setback_south" {
                p.insert("setback_street", gap);
            } else {
                other = other.min(gap);
            }
            if name != "setback_other_edge" {
                p.entry(name)
                    .and_modify(|v| *v = f64::min(*v, gap))
                    .or_insert(gap);
            }
            min_all = min_all.min(gap);
        }
        if other.is_finite() {
            p.insert("setback_other", other);
        }
        p.insert("setback_min", min_all);

        // Height of the highest point above the ground level of the site.
        let mut top = f64::NEG_INFINITY;
        for w in &b.walls {
            if let Some(l) = self.level_of(&w.level) {
                top = top.max(l.elevation + w.base_offset + w.height.unwrap_or(l.height));
            }
        }
        for r in &b.roofs {
            if let Some(l) = self.level_of(&r.level) {
                top = top.max(match r.kind {
                    RoofKind::Flat { parapet_height, .. } => {
                        l.elevation + r.thickness + parapet_height
                    }
                    RoofKind::Pitched { .. } => l.elevation + l.height,
                });
            }
        }
        for s in &b.slabs {
            if let Some(l) = self.level_of(&s.level) {
                top = top.max(l.elevation + s.top);
            }
        }
        if top.is_finite() {
            p.insert("height", top - site.ground_level);
        }
        vec![Element {
            id: "plot".into(),
            props: p,
        }]
    }
}

fn class_name(c: ElementClass) -> &'static str {
    match c {
        ElementClass::Foundation => "foundation",
        ElementClass::GroundBeam => "ground_beam",
        ElementClass::Column => "column",
        ElementClass::Beam => "beam",
        ElementClass::Slab => "slab",
        ElementClass::Wall => "wall",
    }
}

/// snake_case name of a room use, as written in `world.toml`.
pub fn use_name(u: &RoomUse) -> String {
    match u {
        RoomUse::Entrance => "entrance",
        RoomUse::Majlis => "majlis",
        RoomUse::Living => "living",
        RoomUse::Dining => "dining",
        RoomUse::Family => "family",
        RoomUse::Kitchen => "kitchen",
        RoomUse::Pantry => "pantry",
        RoomUse::Bedroom => "bedroom",
        RoomUse::MasterBedroom => "master_bedroom",
        RoomUse::MaidRoom => "maid_room",
        RoomUse::Bathroom => "bathroom",
        RoomUse::Wc => "wc",
        RoomUse::Laundry => "laundry",
        RoomUse::Store => "store",
        RoomUse::Corridor => "corridor",
        RoomUse::Stair => "stair",
        RoomUse::Lobby => "lobby",
        RoomUse::Garage => "garage",
        RoomUse::Plant => "plant",
        RoomUse::Balcony => "balcony",
        RoomUse::Terrace => "terrace",
        RoomUse::Roof => "roof",
        RoomUse::Other(s) => return s.to_lowercase(),
    }
    .to_string()
}
