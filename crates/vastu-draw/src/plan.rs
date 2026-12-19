use std::collections::BTreeMap;

use geo::{BooleanOps, Polygon};
use vastu_bim::{Building, DeviceKind, DoorOperation, FixtureKind, LayerFunction};

use crate::ir::*;
use crate::model::{
    Host, Model, Opening, anchor, lookup, polygon, require, rings, slice, sorted, union, unique,
};
use crate::{DrawError, stairs};

/// Generate a horizontal architectural plan at a height above a level's floor.
/// `scale` determines plotted annotation size. An optional grid spacing is in metres.
pub fn plan(
    building: &Building,
    level: &str,
    cut_height: f64,
    scale: u32,
    grid: Option<f64>,
) -> Result<View, DrawError> {
    let mm = paper_unit(scale)?;
    let model = Model::new(building)?;
    let storey = lookup(&model.levels, level, level, "level")?;
    require(
        cut_height.is_finite() && (0.0..=storey.height).contains(&cut_height),
        level,
        "cut height falls outside the level",
        "set the cut height between the floor and the next level",
    )?;
    let hosts: Vec<_> = model
        .walls
        .values()
        .filter(|h| h.wall.level == level)
        .collect();
    let cut: Vec<_> = hosts
        .iter()
        .copied()
        .filter(|h| at_height(h.heights(), cut_height))
        .collect();
    let rooms: Vec<_> = model
        .rooms
        .values()
        .copied()
        .filter(|r| r.level == level)
        .collect();
    let extents = hosts
        .iter()
        .flat_map(|h| h.footprint())
        .chain(rooms.iter().flat_map(|r| r.boundary.iter().copied()));
    let [lo, hi] = bounds(extents);
    require(
        finite(lo) && finite(hi),
        level,
        "empty plan",
        "add walls or room boundaries to the requested level",
    )?;
    let mut view = View::default();
    if let Some(spacing) = grid {
        draw_grid(&mut view, lo, hi, spacing, mm, level)?;
    }
    draw_walls(&mut view, &cut, cut_height, level)?;
    for host in &cut {
        draw_openings(&mut view, &model, host, cut_height, mm);
    }
    for room in rooms {
        let at = anchor(&room.boundary);
        let label = format!(
            "{:.2} m² / CH {:.2} m",
            room.gross_area(),
            model.ceiling(room, at)
        );
        view.push(
            "A-AREA-IDEN",
            text(
                add(at, [0.0, 1.7 * mm]),
                2.8 * mm,
                Align::Centre,
                &room.name,
            ),
        );
        view.push(
            "A-AREA-IDEN",
            text(add(at, [0.0, -1.3 * mm]), 2.0 * mm, Align::Centre, label),
        );
        let poly = polygon(&room.boundary);
        let [a, b] = bounds(room.boundary.iter().copied());
        for axis in 0..2 {
            let mut d = [0.0, 0.0];
            d[axis] = 1.0;
            let cross_axis = 1 - axis;
            let mut base = at;
            base[cross_axis] = (b[cross_axis] - a[cross_axis]) * 0.18 + a[cross_axis];
            let axis_cut = slice(&poly, base, d);
            let fallback;
            let candidates = if axis_cut.is_empty() {
                base = at;
                fallback = slice(&poly, base, d);
                &fallback
            } else {
                &axis_cut
            };
            if let Some([a, b]) = candidates
                .iter()
                .max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))
            {
                dimension(
                    &mut view,
                    add(base, mul(d, *a)),
                    add(base, mul(d, *b)),
                    0.8 * mm,
                    mm,
                );
            }
        }
    }
    for stair in sorted(&building.stairs, |s| &s.id) {
        if stair.from_level == level || stair.to_level == level {
            let rise = stair.riser_height(&building.levels).unwrap_or_default();
            stairs::draw_plan(
                &mut view,
                stair,
                stair.from_level == level,
                cut_height,
                rise,
                mm,
            );
        }
    }
    draw_services(&mut view, &model, level);
    external_dimensions(&mut view, &hosts, mul(add(lo, hi), 0.5), mm);
    plan_key(&mut view, lo, hi, mm);
    Ok(view)
}

pub(crate) fn bounds(points: impl IntoIterator<Item = Point>) -> [Point; 2] {
    points
        .into_iter()
        .fold([[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]], |[a, b], p| {
            [
                [a[0].min(p[0]), a[1].min(p[1])],
                [b[0].max(p[0]), b[1].max(p[1])],
            ]
        })
}

fn at_height([bottom, top]: [f64; 2], cut: f64) -> bool {
    bottom <= cut + EPS && cut < top - EPS
}

fn draw_grid(
    view: &mut View,
    lo: Point,
    hi: Point,
    spacing: f64,
    mm: f64,
    level: &str,
) -> Result<(), DrawError> {
    require(
        positive(spacing) && distance(lo, hi) / spacing < 500.0,
        level,
        "invalid or excessively fine grid",
        "choose a positive spacing with fewer than 500 gridlines",
    )?;
    for axis in 0..2 {
        let other = 1 - axis;
        let first = (lo[axis] / spacing).ceil();
        let count = ((hi[axis] / spacing).floor() - first + 1.0).max(0.0) as usize;
        for i in 0..count {
            let mut a = lo;
            let mut b = hi;
            a[axis] = (first + i as f64) * spacing;
            b[axis] = a[axis];
            a[other] -= 2.0 * mm;
            b[other] += 2.0 * mm;
            view.line("A-ANNO-GRID", a, b);
        }
    }
    Ok(())
}

struct Mitre {
    origin: Point,
    per_offset: Point,
    half: f64,
}

fn mitre(hosts: &[&Host<'_>], host: &Host<'_>, start: bool) -> Mitre {
    let wall = host.wall;
    let p = if start { wall.start } else { wall.end };
    let d = wall.direction();
    let n = left(d);
    let half = host.kind.thickness() / 2.0;
    let square = Mitre {
        origin: p,
        per_offset: n,
        half,
    };
    let mut joining = hosts
        .iter()
        .filter(|h| h.wall.id != wall.id)
        .filter_map(|h| {
            let w = h.wall;
            let along = dot(sub(p, w.start), w.direction());
            (cross(w.direction(), sub(p, w.start)).abs() <= EPS
                && along >= -EPS
                && along <= w.length() + EPS)
                .then_some(*h)
        });
    let Some(other) = joining.next() else {
        return square;
    };
    if joining.next().is_some() {
        return square;
    }
    let other_wall = other.wall;
    let other_sign = if distance(other_wall.start, p) <= EPS {
        1.0
    } else if distance(other_wall.end, p) <= EPS {
        -1.0
    } else {
        return square;
    };
    let e = other_wall.direction();
    let denom = cross(d, e);
    if denom.abs() < 0.1 {
        return square;
    }
    let ratio = other.kind.thickness() / host.kind.thickness();
    let mirrored = if start { -other_sign } else { other_sign };
    let along = cross(sub(mul(left(e), mirrored * ratio), n), e) / denom;
    let limit = (0.45 * wall.length()).min(4.0 * half.max(other.kind.thickness() / 2.0));
    if along.abs() * half > limit {
        return square;
    }
    Mitre {
        per_offset: add(n, mul(d, along)),
        ..square
    }
}

fn draw_walls(
    view: &mut View,
    hosts: &[&Host<'_>],
    cut: f64,
    level: &str,
) -> Result<(), DrawError> {
    let mut materials: BTreeMap<LayerFunction, Vec<Polygon<f64>>> = BTreeMap::new();
    let mut envelopes = Vec::new();
    for host in hosts {
        let wall = host.wall;
        let direction = wall.direction();
        let start = mitre(hosts, host, true);
        let end = mitre(hosts, host, false);
        let point = |t: f64, offset| {
            if t <= EPS {
                add(start.origin, mul(start.per_offset, offset))
            } else if t >= wall.length() - EPS {
                add(end.origin, mul(end.per_offset, offset))
            } else {
                add(wall.point_at(t), mul(left(direction), offset))
            }
        };
        let mut cursor = 0.0;
        let openings = host
            .openings
            .iter()
            .filter(|o| at_height(o.heights(), cut))
            .map(|o| o.span());
        for [gap_start, gap_end] in openings.chain(std::iter::once([wall.length(); 2])) {
            if gap_start - cursor > EPS {
                let strip = |low, high| {
                    polygon(&[
                        point(cursor, low),
                        point(gap_start, low),
                        point(gap_start, high),
                        point(cursor, high),
                    ])
                };
                // Jambs remain at the opening's centreline station. At an unusually
                // short corner return, limit the mitre before it crosses a jamb.
                let folds = |offset| {
                    dot(
                        sub(point(gap_start, offset), point(cursor, offset)),
                        direction,
                    ) <= EPS
                };
                require(
                    !folds(-start.half) && !folds(start.half),
                    &wall.id,
                    "opening cuts across a mitred return",
                    "move the opening clear of the junction",
                )?;
                envelopes.push(strip(-start.half, start.half));
                let mut offset = start.half;
                for layer in &host.kind.layers {
                    let next = offset - layer.thickness;
                    materials
                        .entry(layer.function)
                        .or_default()
                        .push(strip(next, offset));
                    offset = next;
                }
            }
            cursor = gap_end.max(cursor);
        }
    }
    let envelope = union(&envelopes);
    require(
        envelopes.is_empty() || !envelope.0.is_empty(),
        level,
        "wall outlines collapsed during joining",
        "check wall dimensions and drawing coordinate magnitudes",
    )?;
    let mut covered = geo::MultiPolygon::new(Vec::new());
    for (function, polygons) in materials {
        let regions = union(&polygons).difference(&covered);
        for region in &regions.0 {
            let rings = rings(region);
            match function {
                LayerFunction::Structure | LayerFunction::Insulation => {
                    let pattern = if function == LayerFunction::Structure {
                        Hatch::Structure
                    } else {
                        Hatch::Insulation
                    };
                    view.push(
                        "A-WALL-HATCH",
                        Shape::Hatch {
                            rings: rings.clone(),
                            pattern,
                        },
                    );
                }
                _ => {}
            }
            if function != LayerFunction::Structure {
                for ring in rings {
                    view.push("A-WALL-FNSH", path(ring, true));
                }
            }
        }
        covered = covered.union(&regions);
    }
    for region in &envelope.0 {
        for ring in rings(region) {
            view.push("A-WALL", path(ring, true));
        }
    }
    Ok(())
}

fn draw_openings(view: &mut View, model: &Model<'_>, host: &Host<'_>, cut: f64, mm: f64) {
    let wall = host.wall;
    let d = wall.direction();
    let n = left(d);
    let half = host.kind.thickness() / 2.0;
    for &opening in &host.openings {
        let [a, b] = opening.span().map(|x| wall.point_at(x));
        let mid = mul(add(a, b), 0.5);
        let is_cut = at_height(opening.heights(), cut);
        let [bottom, _] = opening.heights();
        let tag = opening.tag();
        let layer = match opening {
            Opening::Door(door) => {
                if !is_cut {
                    if cut < bottom {
                        view.line("A-DOOR-OVER", a, b);
                    }
                    continue;
                }
                if matches!(
                    door.operation,
                    DoorOperation::Sliding | DoorOperation::Pocket
                ) {
                    let gap = mul(n, half * 0.32);
                    view.line("A-DOOR", add(a, gap), add(mid, gap));
                    view.line("A-DOOR", sub(mid, gap), sub(b, gap));
                } else {
                    let side = door.opens_into.as_ref().map_or_else(
                        || {
                            // Infer the occupied (interior) side from adjacent room polygons.
                            // Doors without an explicit room swing to the exterior.
                            use geo::Contains;
                            let on_left = model.rooms.values().any(|room| {
                                room.level == wall.level
                                    && polygon(&room.boundary)
                                        .contains(&geo::Point::from(add(mid, mul(n, half + EPS))))
                            });
                            if on_left { -1.0 } else { 1.0 }
                        },
                        |id| {
                            let room = model.rooms[id.as_str()];
                            use geo::Contains;
                            let shape = polygon(&room.boundary);
                            let p = |sign| geo::Point::from(add(mid, mul(n, sign * (half + EPS))));
                            match (shape.contains(&p(1.0)), shape.contains(&p(-1.0))) {
                                (true, false) => 1.0,
                                (false, true) => -1.0,
                                _ => {
                                    if dot(n, sub(anchor(&room.boundary), mid)) >= 0.0 {
                                        1.0
                                    } else {
                                        -1.0
                                    }
                                }
                            }
                        },
                    );
                    match door.operation {
                        DoorOperation::Double => {
                            swing(view, a, mid, n, side, door.width / 2.0);
                            swing(view, b, mid, n, side, door.width / 2.0);
                        }
                        op => {
                            let left_hinge = op == DoorOperation::SingleLeft;
                            let (hinge, latch) = if left_hinge == (side > 0.0) {
                                (b, a)
                            } else {
                                (a, b)
                            };
                            swing(view, hinge, latch, n, side, door.width);
                        }
                    }
                }
                "A-DOOR"
            }
            Opening::Window(window) => {
                if !is_cut {
                    if cut < bottom {
                        view.line("A-GLAZ-OVER", a, b);
                    }
                    continue;
                }
                for offset in [-half, -half * 0.45, half * 0.45, half] {
                    let r = mul(n, offset);
                    view.line("A-GLAZ", add(a, r), add(b, r));
                }
                let sill = mul(n, half + 0.04);
                view.line("A-GLAZ", sub(a, sill), sub(b, sill));
                for pane in 1..window.panes.clamp(1, 256) {
                    let p = add(a, mul(sub(b, a), f64::from(pane) / f64::from(window.panes)));
                    let inset = mul(n, half * 0.45);
                    view.line("A-GLAZ", sub(p, inset), add(p, inset));
                }
                "A-GLAZ"
            }
        };
        view.push(
            layer,
            text(
                add(mid, mul(n, half + 2.5 * mm)),
                2.0 * mm,
                Align::Centre,
                tag,
            ),
        );
    }
}

fn swing(view: &mut View, hinge: Point, latch: Point, normal: Point, side: f64, radius: f64) {
    let open = mul(normal, side);
    view.line("A-DOOR", hinge, add(hinge, mul(open, radius)));
    let closed = sub(latch, hinge);
    view.push(
        "A-DOOR",
        Shape::Arc {
            centre: hinge,
            radius,
            start_deg: angle(closed),
            sweep_deg: 90.0 * cross(closed, open).signum(),
        },
    );
}

fn dimension(view: &mut View, from: Point, to: Point, offset: f64, mm: f64) {
    if distance(from, to) > EPS {
        view.push(
            "A-ANNO-DIMS",
            Shape::Dimension(Dimension {
                from,
                to,
                offset,
                text_height: 2.0 * mm,
            }),
        );
    }
}

struct Side {
    direction: Point,
    origin: Point,
    sign: f64,
    points: Vec<f64>,
    openings: Vec<f64>,
    thickness: f64,
}

fn external_dimensions(view: &mut View, hosts: &[&Host<'_>], centre: Point, mm: f64) {
    let mut sides: Vec<Side> = Vec::new();
    for host in hosts.iter().filter(|h| h.kind.external) {
        let w = host.wall;
        let mut d = w.direction();
        if d[0] < -EPS || (d[0].abs() <= EPS && d[1] < 0.0) {
            d = mul(d, -1.0);
        }
        let origin = w.start;
        let sign = if cross(d, sub(centre, origin)) > 0.0 {
            -1.0
        } else {
            1.0
        };
        let index = sides.iter().position(|s| {
            cross(s.direction, d).abs() < EPS
                && cross(d, sub(origin, s.origin)).abs() < EPS
                && s.sign == sign
        });
        let side = if let Some(i) = index {
            &mut sides[i]
        } else {
            sides.push(Side {
                direction: d,
                origin,
                sign,
                points: Vec::new(),
                openings: Vec::new(),
                thickness: 0.0,
            });
            sides.last_mut().expect("side was inserted")
        };
        let coordinate = |p| dot(d, sub(p, side.origin));
        side.points.extend([coordinate(w.start), coordinate(w.end)]);
        side.thickness = side.thickness.max(host.kind.thickness());
        for opening in &host.openings {
            side.openings
                .extend(opening.span().map(|x| coordinate(w.point_at(x))));
        }
    }
    for mut side in sides {
        let p = |x| add(side.origin, mul(side.direction, x));
        let offset = |mm_offset| side.sign * (side.thickness / 2.0 + mm_offset * mm);
        unique(&mut side.points);
        let a = side.points[0];
        let b = side.points[side.points.len() - 1];
        let chain = |view: &mut View, points: &[f64], y| {
            for w in points.windows(2) {
                dimension(view, p(w[0]), p(w[1]), offset(y), mm);
            }
        };
        if side.points.len() > 2 {
            chain(view, &side.points, 14.0);
        }
        dimension(view, p(a), p(b), offset(21.0), mm);
        side.openings.extend(side.points);
        unique(&mut side.openings);
        chain(view, &side.openings, 7.0);
    }
}

fn plan_key(view: &mut View, lo: Point, hi: Point, mm: f64) {
    let north = [hi[0] + 30.0 * mm, hi[1] - 8.0 * mm];
    stairs::arrow(
        view,
        "A-ANNO-NORTH",
        north,
        add(north, [0.0, 10.0 * mm]),
        3.0 * mm,
    );
    view.push(
        "A-ANNO-NORTH",
        text(add(north, [0.0, 11.5 * mm]), 2.7 * mm, Align::Centre, "N"),
    );
    let at = [lo[0], lo[1] - 32.0 * mm];
    let target = 32.0 * mm;
    let power = 10_f64.powf(target.log10().floor());
    let length = [1.0, 2.0, 5.0]
        .into_iter()
        .map(|n| n * power)
        .take_while(|n| *n <= target + EPS)
        .last()
        .unwrap_or(power);
    for i in 0..4 {
        let a = add(at, [f64::from(i) * length / 4.0, 0.0]);
        let b = add(a, [length / 4.0, 1.2 * mm]);
        let points = rect(a, b);
        if i % 2 == 0 {
            view.push(
                "A-ANNO-SCALE",
                Shape::Hatch {
                    rings: vec![points.to_vec()],
                    pattern: Hatch::Solid,
                },
            );
        }
        view.push("A-ANNO-SCALE", path(points, true));
    }
    for (x, label) in [(0.0, "0".to_owned()), (length, format!("{length} m"))] {
        view.push(
            "A-ANNO-SCALE",
            text(add(at, [x, 2.4 * mm]), 2.0 * mm, Align::Centre, label),
        );
    }
}

fn draw_services(view: &mut View, model: &Model<'_>, level: &str) {
    for fixture in sorted(&model.building.fixtures, |f| &f.id) {
        if model.rooms[fixture.room.as_str()].level != level {
            continue;
        }
        let (name, shapes) = fixture_symbol(&fixture.kind);
        symbol(
            view,
            "P-SANR",
            name,
            shapes,
            fixture.position,
            fixture.rotation_deg,
        );
    }
    for device in sorted(&model.building.devices, |d| &d.id) {
        if model.rooms[device.room.as_str()].level != level {
            continue;
        }
        let (layer, name, shapes) = device_symbol(&device.kind);
        symbol(view, layer, name, shapes, device.position, 0.0);
    }
}

fn symbol(
    view: &mut View,
    layer: &str,
    name: &str,
    shapes: Vec<Shape>,
    at: Point,
    rotation_deg: f64,
) {
    view.blocks.entry(name.into()).or_insert(Block { shapes });
    view.push(
        layer,
        Shape::Insert {
            block: name.into(),
            at,
            rotation_deg,
        },
    );
}

fn circle(centre: Point, radius: f64) -> Shape {
    Shape::Circle { centre, radius }
}

fn box_shape(x: f64, y: f64) -> Shape {
    path(rect([-x, -y], [x, y]), true)
}

fn fixture_symbol(kind: &FixtureKind) -> (&'static str, Vec<Shape>) {
    match kind {
        FixtureKind::Wc => (
            "WC",
            vec![
                path(rect([-0.19, 0.12], [0.19, 0.30]), true),
                circle([0.0, -0.07], 0.18),
                circle([0.0, -0.07], 0.11),
            ],
        ),
        FixtureKind::Basin => (
            "BASIN",
            vec![
                box_shape(0.23, 0.19),
                circle([0.0, -0.02], 0.12),
                circle([0.0, 0.14], 0.02),
            ],
        ),
        FixtureKind::Shower => (
            "SHOWER",
            vec![
                box_shape(0.40, 0.40),
                path([[-0.40, -0.40], [0.23, 0.23], [0.40, -0.40]], false),
                circle([0.23, 0.23], 0.04),
            ],
        ),
        FixtureKind::KitchenSink => (
            "SINK",
            vec![
                box_shape(0.39, 0.24),
                box_shape(0.29, 0.16),
                circle([0.0, 0.0], 0.035),
            ],
        ),
        FixtureKind::Bathtub => (
            "BATH",
            vec![
                box_shape(0.38, 0.83),
                box_shape(0.30, 0.70),
                circle([0.0, -0.58], 0.035),
            ],
        ),
        FixtureKind::Shattaf => (
            "SHATTAF",
            vec![
                circle([0.0, 0.05], 0.05),
                path([[0.0, 0.0], [0.0, -0.13], [0.10, -0.13]], false),
            ],
        ),
        _ => (
            "FIXTURE",
            vec![box_shape(0.18, 0.18), circle([0.0, 0.0], 0.06)],
        ),
    }
}

fn device_symbol(kind: &DeviceKind) -> (&'static str, &'static str, Vec<Shape>) {
    match kind {
        DeviceKind::Light { .. } => (
            "E-LITE",
            "LIGHT",
            vec![
                circle([0.0, 0.0], 0.12),
                path([[-0.085, -0.085], [0.085, 0.085]], false),
                path([[-0.085, 0.085], [0.085, -0.085]], false),
            ],
        ),
        DeviceKind::Switch { .. } => (
            "E-LITE",
            "SWITCH",
            vec![
                circle([0.0, 0.0], 0.065),
                path([[0.04, 0.05], [0.15, 0.15]], false),
            ],
        ),
        DeviceKind::Socket { .. } => (
            "E-POWR",
            "SOCKET",
            vec![
                circle([0.0, 0.0], 0.09),
                path([[-0.04, -0.12], [-0.04, 0.12]], false),
                path([[0.04, -0.12], [0.04, 0.12]], false),
            ],
        ),
        _ => (
            "E-POWR",
            "DEVICE",
            vec![box_shape(0.09, 0.09), circle([0.0, 0.0], 0.03)],
        ),
    }
}
