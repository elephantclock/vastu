use super::*;
use geo::{Polygon, Validation};
use glam::DVec2 as V;
use std::collections::BTreeSet;

/// Semantic error with the original input table and token for source mapping.
#[derive(Debug, thiserror::Error)]
#[error("{table}/{id}.{field}: {message} {hint}")]
pub struct BuildingError {
    /// Registered diagnostic category.
    pub code: &'static code::Code,
    /// Input table name.
    pub table: &'static str,
    /// Authored identifier, before polyline expansion.
    pub id: String,
    /// Offending key.
    pub field: &'static str,
    /// Reason the building cannot be compiled.
    pub message: String,
    /// Suggested correction.
    pub hint: &'static str,
}

pub(super) fn invalid(
    table: &'static str,
    id: &str,
    field: &'static str,
    message: impl Into<String>,
    hint: &'static str,
) -> BuildingError {
    BuildingError {
        code: &code::RANGE,
        table,
        id: id.into(),
        field,
        message: message.into(),
        hint,
    }
}

pub(super) fn reference(
    table: &'static str,
    id: &str,
    field: &'static str,
    value: &str,
) -> BuildingError {
    BuildingError {
        code: &code::STRUCTURE,
        ..invalid(
            table,
            id,
            field,
            format!("unknown {field} reference '{value}'"),
            "Declare the referenced element or correct its ID. Use numbered segment IDs for path walls.",
        )
    }
}

fn level<'a>(
    b: &'a bim::Building,
    table: &'static str,
    id: &str,
    field: &'static str,
    value: &str,
) -> Result<&'a bim::Level, BuildingError> {
    b.levels
        .iter()
        .find(|l| l.id == value)
        .ok_or_else(|| reference(table, id, field, value))
}

pub(super) fn expand(w: &Wall, b: &mut bim::Building) -> Result<(), BuildingError> {
    level(b, "wall", &w.id, "level", &w.level)?;
    if !b.wall_types.iter().any(|t| t.id == w.wall_type) {
        return Err(reference("wall", &w.id, "type", &w.wall_type));
    }
    let mut points = match (&w.path, w.from, w.to, w.closed) {
        (None, Some(a), Some(z), false) => vec![a, z],
        (Some(p), None, None, _) if p.len() >= 2 + usize::from(w.closed) => p.clone(),
        _ => {
            return Err(BuildingError {
                code: &code::CHOICE,
                ..invalid(
                    "wall",
                    &w.id,
                    "path",
                    "invalid wall endpoints",
                    "Use from and to, or a path with at least two points (three if closed).",
                )
            });
        }
    };
    if w.closed && points.first() != points.last() {
        points.push(points[0]);
    }
    for (i, pair) in points.windows(2).enumerate() {
        let id = if w.path.is_some() {
            format!("{}_{}", w.id, i + 1)
        } else {
            w.id.clone()
        };
        if b.walls.iter().any(|s| s.id == id) {
            return Err(BuildingError {
                code: &code::DUPLICATE,
                ..invalid(
                    "wall",
                    &w.id,
                    "id",
                    format!("duplicate wall segment '{id}'"),
                    "Rename the wall or its path.",
                )
            });
        }
        if pair[0] == pair[1] {
            return Err(invalid(
                "wall",
                &w.id,
                "path",
                "zero-length wall",
                "Separate adjacent wall points.",
            ));
        }
        b.walls.push(bim::Wall {
            id,
            level: w.level.clone(),
            wall_type: w.wall_type.clone(),
            start: pair[0],
            end: pair[1],
            height: w.height,
            base_offset: w.base_offset,
        });
    }
    Ok(())
}

const TOL: f64 = 0.005;

// Merge projected wall spans. Checking just the corners accepts diagonal shortcuts
// and edges with a missing segment in the middle.
fn supported(a: Xy, z: Xy, walls: &[bim::Wall], level: &str) -> bool {
    let a = V::from(a);
    let length = (V::from(z) - a).length();
    if length <= TOL {
        return false;
    }
    let axis = (V::from(z) - a) / length;
    let mut spans = vec![];
    for w in walls.iter().filter(|w| w.level == level) {
        let p = V::from(w.start) - a;
        let q = V::from(w.end) - a;
        let (p, q) = if p.dot(axis) < q.dot(axis) {
            (p, q)
        } else {
            (q, p)
        };
        let (lo, hi) = (p.dot(axis).max(0.), q.dot(axis).min(length));
        if hi <= lo {
            continue;
        }
        let distance = |x: f64| (q - p).normalize().perp_dot(axis * x - p).abs();
        if distance(lo) <= TOL + 1e-10 && distance(hi) <= TOL + 1e-10 {
            spans.push((lo, hi));
        }
    }
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut end: f64 = 0.;
    for (lo, hi) in spans {
        if lo > end + TOL + 1e-10 {
            return false;
        }
        end = end.max(hi);
    }
    end + TOL + 1e-10 >= length
}

fn rooms(b: &mut bim::Building) -> Result<(), BuildingError> {
    for r in &mut b.rooms {
        let Some(l) = b.levels.iter().find(|l| l.id == r.level) else {
            return Err(reference("room", &r.id, "level", &r.level));
        };
        if r.ceiling_height.is_some_and(|h| h <= 0. || h > l.height) {
            return Err(invalid(
                "room",
                &r.id,
                "ceiling_height",
                "ceiling outside storey",
                "Choose a positive height within the storey.",
            ));
        }
        let p = &mut r.boundary;
        if p.first() == p.last() {
            p.pop();
        }
        if p.len() < 3
            || bim::polygon_area(p).abs() < 1e-10
            || !Polygon::new(p.clone().into(), vec![]).is_valid()
        {
            return Err(BuildingError {
                code: &code::GEOMETRY,
                ..invalid(
                    "room",
                    &r.id,
                    "boundary",
                    "unclosed or invalid room polygon",
                    "Give at least three distinct vertices in perimeter order without self-intersections.",
                )
            });
        }
        for i in 0..p.len() {
            if !supported(p[i], p[(i + 1) % p.len()], &b.walls, &r.level) {
                let reason = if i + 1 == p.len() {
                    "unclosed room polygon"
                } else {
                    "room boundary off wall centrelines"
                };
                return Err(invalid(
                    "room",
                    &r.id,
                    "boundary",
                    format!("{reason} at edge {}", i + 1),
                    "Place the entire edge including the closing span on same-level wall centrelines within 5 mm.",
                ));
            }
        }
        if bim::polygon_area(p) < 0. {
            p.reverse();
        }
    }
    Ok(())
}

fn openings(b: &bim::Building) -> Result<(), BuildingError> {
    let doors = b
        .doors
        .iter()
        .map(|d| ("door", &d.id, &d.wall, d.offset, d.width, 0., d.height));
    let windows = b.windows.iter().map(|w| {
        (
            "window", &w.id, &w.wall, w.offset, w.width, w.sill, w.height,
        )
    });
    let mut placed = Vec::new();
    for (table, id, host, x, width, z, h) in doors.chain(windows) {
        let w = b
            .walls
            .iter()
            .find(|w| w.id == *host)
            .ok_or_else(|| reference(table, id, "wall", host))?;
        let height = w
            .height
            .unwrap_or(level(b, table, id, "wall", &w.level)?.height);
        let (left, right) = (x - width / 2., x + width / 2.);
        if left < 0. || right > w.length() + 1e-9 || z < 0. || z + h > height + 1e-9 {
            return Err(invalid(
                table,
                id,
                "offset",
                format!("opening extends beyond wall '{host}'"),
                "Move or resize the opening so its full width and height fit the host.",
            ));
        }
        for &(other, wall, l, r, bottom, top) in &placed {
            if host == wall
                && left < r - 1e-9
                && right > l + 1e-9
                && z < top - 1e-9
                && z + h > bottom + 1e-9
            {
                return Err(invalid(
                    table,
                    id,
                    "offset",
                    format!("overlaps opening '{other}' on '{host}'"),
                    "Separate the openings horizontally or vertically.",
                ));
            }
        }
        placed.push((id, host, left, right, z, z + h));
    }
    for w in &b.windows {
        if !(1..=4096).contains(&w.panes) {
            return Err(invalid(
                "window",
                &w.id,
                "panes",
                "invalid pane count",
                "Choose 1 to 4096 panes.",
            ));
        }
    }
    for d in &b.doors {
        if let Some(room) = &d.opens_into
            && !b.rooms.iter().any(|r| r.id == *room)
        {
            return Err(reference("door", &d.id, "opens_into", room));
        }
    }
    Ok(())
}

pub(super) fn check(b: &mut bim::Building, scene: &SceneModel) -> Result<(), BuildingError> {
    rooms(b)?;
    openings(b)?;
    for s in &b.slabs {
        level(b, "slab", &s.id, "level", &s.level)?;
        if !Polygon::new(
            s.outline.clone().into(),
            s.holes.iter().cloned().map(Into::into).collect(),
        )
        .is_valid()
            || s.holes.iter().any(|p| p.len() < 3)
        {
            return Err(invalid(
                "slab",
                &s.id,
                "holes",
                "invalid slab outline or holes",
                "Use simple holes inside the slab without intersections.",
            ));
        }
    }
    for r in &b.roofs {
        level(b, "roof", &r.id, "level", &r.level)?;
        if let bim::RoofKind::Flat {
            fall,
            parapet_height,
        } = r.kind
            && (fall < 0. || parapet_height < 0.)
        {
            return Err(invalid(
                "roof",
                &r.id,
                "kind",
                "negative fall or parapet",
                "Use nonnegative roof parameters.",
            ));
        }
    }
    for (s, input) in b.stairs.iter().zip(&scene.stair) {
        let from = level(b, "stair", &s.id, "from", &s.from_level)?;
        let to = level(b, "stair", &s.id, "to", &s.to_level)?;
        let rise = to.elevation - from.elevation;
        if rise <= 0. || (rise - input.rise.unwrap_or(from.height)).abs() > 1e-6 {
            return Err(invalid(
                "stair",
                &s.id,
                "to",
                format!("stair rise does not match level difference of {rise} m"),
                "Check the destination elevation and source floor-to-floor height or specify the total rise.",
            ));
        }
        if !(2..=65536).contains(&s.risers) || s.going <= 0. || s.landing_depth <= 0. {
            return Err(invalid(
                "stair",
                &s.id,
                "risers",
                "invalid stair dimensions",
                "Use 2 to 65536 risers and positive going and landing depth.",
            ));
        }
    }
    services(b)
}

fn services(b: &bim::Building) -> Result<(), BuildingError> {
    let board = |id: &str| {
        b.equipment
            .iter()
            .any(|e| e.id == id && matches!(e.kind, bim::EquipmentKind::DistributionBoard { .. }))
    };
    for e in &b.equipment {
        level(b, "equipment", &e.id, "level", &e.level)?;
    }
    for s in &b.shafts {
        let from = level(b, "shaft", &s.id, "from", &s.from_level)?;
        let to = level(b, "shaft", &s.id, "to", &s.to_level)?;
        if from.elevation > to.elevation {
            return Err(invalid(
                "shaft",
                &s.id,
                "to",
                "shaft ends below its start level",
                "Set from to the lowest level and to to the highest level served.",
            ));
        }
        if s.outline.len() < 3 || bim::polygon_area(&s.outline).abs() < 1e-4 {
            return Err(invalid(
                "shaft",
                &s.id,
                "outline",
                "shaft outline has no area",
                "Give at least three plan points enclosing the shaft.",
            ));
        }
    }
    for d in &b.devices {
        match (&d.room, &d.level) {
            (None, None) => {
                return Err(invalid(
                    "device",
                    &d.id,
                    "room",
                    "device has neither a room nor a level",
                    "Set room, or level for a device outside any room.",
                ));
            }
            (None, Some(l)) => {
                level(b, "device", &d.id, "level", l)?;
            }
            _ => {}
        }
    }
    let rooms = b
        .fixtures
        .iter()
        .map(|v| ("fixture", &v.id, &v.room))
        .chain(
            b.devices
                .iter()
                .filter_map(|v| Some(("device", &v.id, v.room.as_ref()?))),
        )
        .chain(
            b.equipment
                .iter()
                .filter_map(|v| Some(("equipment", &v.id, v.room.as_ref()?))),
        );
    for (table, id, room) in rooms {
        if !b.rooms.iter().any(|r| r.id == *room) {
            return Err(reference(table, id, "room", room));
        }
    }
    for c in &b.circuits {
        if !board(&c.board) {
            return Err(reference("circuit", &c.id, "board", &c.board));
        }
        for id in &c.devices {
            if !b.devices.iter().any(|d| d.id == *id) {
                return Err(reference("circuit", &c.id, "devices", id));
            }
        }
    }
    for s in &b.sheets {
        match &s.view {
            bim::SheetView::Plan { level: l, .. }
            | bim::SheetView::ServicesPlan { level: l, .. } => {
                level(b, "sheet", &s.id, "view", l)?;
            }
            bim::SheetView::SingleLine { board: Some(id) } if !board(id) => {
                return Err(reference("sheet", &s.id, "view", id));
            }
            bim::SheetView::Riser { system } if !b.systems.iter().any(|x| x.id == *system) => {
                return Err(reference("sheet", &s.id, "view", system));
            }
            _ => {}
        }
    }
    for s in &b.systems {
        let mut nodes = BTreeSet::new();
        for n in &s.nodes {
            if !nodes.insert(&n.id) {
                return Err(invalid(
                    "system",
                    &s.id,
                    "nodes",
                    "duplicate network node",
                    "Use unique node IDs within a system.",
                ));
            }
            if let bim::NodeKind::Source { element } | bim::NodeKind::Terminal { element } = &n.kind
                && !b.equipment.iter().any(|e| e.id == *element)
                && !b.devices.iter().any(|d| d.id == *element)
                && !b.fixtures.iter().any(|f| f.id == *element)
            {
                return Err(reference("system", &s.id, "nodes", element));
            }
        }
        for v in &s.segments {
            for end in [&v.from, &v.to] {
                if !nodes.contains(end) {
                    return Err(reference("system", &s.id, "segments", end));
                }
            }
        }
        for t in &s.terminals {
            if !b.equipment.iter().any(|e| e.id == *t)
                && !b.devices.iter().any(|d| d.id == *t)
                && !b.fixtures.iter().any(|f| f.id == *t)
            {
                return Err(reference("system", &s.id, "terminals", t));
            }
        }
    }
    Ok(())
}
