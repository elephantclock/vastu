use std::collections::BTreeMap;

use geo::{BooleanOps, Polygon};
use vastu_bim::{Building, DeviceKind, DoorOperation, FixtureKind, LayerFunction};

use crate::ir::*;
use crate::model::{
    Host, Model, Opening, anchor, lookup, parapets, polygon, require, rings, slice, sorted, union,
    unique,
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
        .filter(|h| h.wall.level == level && !h.is_site())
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
    let parapets: Vec<_> = parapets(&model)?
        .into_iter()
        .filter(|p| p.level == level)
        .collect();
    let extents = hosts
        .iter()
        .flat_map(|h| h.footprint())
        .chain(parapets.iter().flat_map(|p| p.outer.iter().copied()))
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
    for parapet in &parapets {
        let mut rings = vec![parapet.outer.clone()];
        rings.extend((!parapet.inner.is_empty()).then(|| parapet.inner.clone()));
        view.push(
            "A-WALL-HATCH",
            Shape::Hatch {
                rings: rings.clone(),
                pattern: Hatch::Structure,
            },
        );
        for ring in rings {
            view.push("A-WALL", path(ring, true));
        }
    }
    let mut tags = Vec::new();
    for host in &cut {
        draw_openings(&mut view, &model, host, cut_height, &mut tags);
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
    room_tags(&mut view, &model, &rooms, level, mm);
    // Opening tags go last: they must avoid room tags and internal dimensions too.
    place_opening_tags(&mut view, tags, mm);
    external_dimensions(&mut view, &hosts, mul(add(lo, hi), 0.5), mm);
    plan_key(&mut view, lo, hi, mm);
    Ok(view)
}

/// Site plan of one level: every wall of the level (including site walls) as cut solids,
/// the building outline, a gate label where site walls leave a free opening, no openings or
/// room tags. Intended for small scales such as 1:100.
pub fn site_plan(building: &Building, level: &str, scale: u32) -> Result<View, DrawError> {
    let mm = paper_unit(scale)?;
    let model = Model::new(building)?;
    let storey = lookup(&model.levels, level, level, "level")?;
    let all: Vec<_> = model
        .walls
        .values()
        .filter(|h| h.wall.level == level)
        .collect();
    let [lo, hi] = bounds(all.iter().flat_map(|h| h.footprint()));
    require(
        finite(lo) && finite(hi),
        level,
        "empty site plan",
        "add walls to the requested level",
    )?;
    let mut view = View::default();
    let cut = storey.height.min(1.2);
    let site_hosts: Vec<_> = all.iter().copied().filter(|h| h.is_site()).collect();
    draw_walls(&mut view, &site_hosts, cut, level)?;
    // Building outline from the level's slabs, so door and window gaps do not break it.
    for slab in sorted(&building.slabs, |s| &s.id) {
        if slab.level == level {
            view.push("A-WALL", path(slab.outline.clone(), true));
        }
    }
    // Free ends of site walls delimit gates.
    let sites: Vec<_> = all.iter().filter(|h| h.is_site()).collect();
    let mut free = Vec::new();
    for host in &sites {
        for p in [host.wall.start, host.wall.end] {
            let joined = sites.iter().any(|o| {
                o.wall.id != host.wall.id
                    && [o.wall.start, o.wall.end]
                        .iter()
                        .any(|q| distance(*q, p) < 0.05)
            });
            if !joined {
                free.push(p);
            }
        }
    }
    free.sort_by(|a, b| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
    if free.len() % 2 == 0 {
        for pair in free.chunks(2) {
            let width = distance(pair[0], pair[1]);
            let mid = mul(add(pair[0], pair[1]), 0.5);
            view.push(
                "A-ANNO-TEXT",
                text(
                    add(mid, [0.0, 3.0 * mm]),
                    2.4 * mm,
                    Align::Centre,
                    format!("Gate {width:.1} m"),
                ),
            );
        }
    }
    let building_walls: Vec<_> = all.iter().filter(|h| !h.is_site()).collect();
    if !building_walls.is_empty() {
        let [blo, bhi] = bounds(building_walls.iter().flat_map(|h| h.footprint()));
        view.push(
            "A-ANNO-TEXT",
            text(
                [(blo[0] + bhi[0]) / 2.0, (blo[1] + bhi[1]) / 2.0],
                3.0 * mm,
                Align::Centre,
                format!("{} ({})", building.name, storey.name),
            ),
        );
    }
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

/// A door or window tag awaiting collision-free placement.
struct PendingTag {
    layer: &'static str,
    mid: Point,
    normal: Point,
    along: Point,
    half: f64,
    value: String,
}

fn draw_openings(
    view: &mut View,
    model: &Model<'_>,
    host: &Host<'_>,
    cut: f64,
    tags: &mut Vec<PendingTag>,
) {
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
        tags.push(PendingTag {
            layer,
            mid,
            normal: n,
            along: d,
            half,
            value: tag,
        });
    }
}

/// Place opening tags on the first candidate (either wall side, then shifted along the wall
/// and further out) that clears drawn geometry and earlier tags. Falls back to the default.
fn place_opening_tags(view: &mut View, tags: Vec<PendingTag>, mm: f64) {
    let mut blocked = obstacles(view);
    blocked.extend(dimension_rects(view));
    let margin = 0.4 * mm;
    let solids = wall_solids(view);
    for tag in tags {
        let height = 2.0 * mm;
        let width = crate::font::width(&tag.value, height);
        // First candidate with no clash wins; if every candidate clashes, the one with the
        // fewest clashes (earliest on ties) is used instead of a fixed default position.
        let mut best: Option<(usize, Shape, Rect)> = None;
        'search: for reach in [2.5, 4.5, 7.0, 10.0, 14.0] {
            for shift in [0.0, 1.0, -1.0, 2.0, -2.0, 3.0, -3.0, 4.0, -4.0, 6.0, -6.0] {
                for side in [1.0, -1.0] {
                    let along = shift * (width / 2.0 + mm);
                    let at = add(
                        add(tag.mid, mul(tag.normal, side * (tag.half + reach * mm))),
                        mul(tag.along, along),
                    );
                    let candidate = text(at, height, Align::Centre, tag.value.clone());
                    let Shape::Text(t) = &candidate else { continue };
                    let rect = text_rect(t);
                    let clashes = blocked
                        .iter()
                        .filter(|o| overlaps(rect, **o, margin))
                        .count()
                        + 2 * usize::from(hits_wall(&solids, rect, margin));
                    if best.as_ref().is_none_or(|(n, ..)| clashes < *n) {
                        best = Some((clashes, candidate, rect));
                    }
                    if clashes == 0 {
                        break 'search;
                    }
                }
            }
        }
        let (_, shape, rect) = best.expect("candidate list is not empty");
        blocked.push(rect);
        view.push(tag.layer, shape);
    }
}

/// Cut wall material as polygons, so a tag next to a perpendicular wall is not judged
/// against the whole wall network's bounding box but against the actual hatched solids.
fn wall_solids(view: &View) -> Vec<Polygon<f64>> {
    view.entities
        .iter()
        .filter(|e| e.layer == "A-WALL-HATCH")
        .filter_map(|e| match &e.shape {
            Shape::Hatch { rings, .. } => {
                let (outer, holes) = rings.split_first()?;
                let ring = |r: &Vec<Point>| geo::LineString::from(r.clone());
                Some(Polygon::new(ring(outer), holes.iter().map(ring).collect()))
            }
            _ => None,
        })
        .collect()
}

/// Dimension lines with their text band; opening tags keep clear of them.
fn dimension_rects(view: &View) -> Vec<Rect> {
    view.entities
        .iter()
        .filter_map(|e| match &e.shape {
            Shape::Dimension(d) if distance(d.from, d.to) > EPS => {
                let n = left(mul(sub(d.to, d.from), 1.0 / distance(d.from, d.to)));
                let shift = mul(n, d.offset);
                Some(grow_rect(
                    bounds([add(d.from, shift), add(d.to, shift)]),
                    1.2 * d.text_height,
                ))
            }
            _ => None,
        })
        .collect()
}

fn grow_rect([lo, hi]: Rect, by: f64) -> Rect {
    [sub(lo, [by; 2]), add(hi, [by; 2])]
}

fn hits_wall(solids: &[Polygon<f64>], rect: Rect, margin: f64) -> bool {
    use geo::Intersects;
    let [lo, hi] = rect;
    let probe = polygon(&[
        [lo[0] - margin, lo[1] - margin],
        [hi[0] + margin, lo[1] - margin],
        [hi[0] + margin, hi[1] + margin],
        [lo[0] - margin, hi[1] + margin],
    ]);
    solids.iter().any(|s| s.intersects(&probe))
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
    let power = vastu_math::powf(10_f64, vastu_math::log10(target).floor());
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
        if model.building.device_level(device) != Some(level) {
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

pub(crate) fn circle(centre: Point, radius: f64) -> Shape {
    Shape::Circle { centre, radius }
}

pub(crate) fn box_shape(x: f64, y: f64) -> Shape {
    path(rect([-x, -y], [x, y]), true)
}

pub(crate) fn fixture_symbol(kind: &FixtureKind) -> (&'static str, Vec<Shape>) {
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

pub(crate) type Rect = [Point; 2];

pub(crate) fn overlaps(a: Rect, b: Rect, margin: f64) -> bool {
    a[0][0] < b[1][0] + margin
        && b[0][0] < a[1][0] + margin
        && a[0][1] < b[1][1] + margin
        && b[0][1] < a[1][1] + margin
}

pub(crate) fn grow([lo, hi]: Rect, by: f64) -> Rect {
    [sub(lo, [by; 2]), add(hi, [by; 2])]
}

pub(crate) fn text_rect(t: &Text) -> Rect {
    let w = crate::font::width(&t.value, t.height);
    let [lo, hi] = match t.align {
        Align::Left => [[0.0, -0.3 * t.height], [w, 1.1 * t.height]],
        Align::Centre => [[-w / 2.0, -0.3 * t.height], [w / 2.0, 1.1 * t.height]],
    };
    let corners =
        [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]].map(|c| add(t.at, rotate(c, t.rotation_deg)));
    bounds(corners)
}

/// Rectangles already occupied by drawn geometry that room tags must keep clear of.
fn obstacles(view: &View) -> Vec<Rect> {
    let mut out = Vec::new();
    for entity in &view.entities {
        if matches!(
            entity.layer.as_str(),
            "A-WALL" | "A-WALL-FNSH" | "A-WALL-HATCH" | "A-ANNO-DIMS" | "A-AREA-IDEN"
        ) {
            continue;
        }
        match &entity.shape {
            Shape::Polyline { points, .. } => out.push(bounds(points.iter().copied())),
            Shape::Arc {
                centre,
                radius,
                start_deg,
                sweep_deg,
            } => {
                let at = |f: f64| add(*centre, mul(unit(start_deg + sweep_deg * f), *radius));
                out.push(bounds([*centre, at(0.0), at(0.5), at(1.0)]));
            }
            Shape::Circle { centre, radius } => out.push(grow([*centre; 2], *radius)),
            Shape::Text(t) => out.push(text_rect(t)),
            Shape::Insert { block, at, .. } => {
                let reach = view
                    .blocks
                    .get(block)
                    .map_or(0.5, |b| block_reach(&b.shapes));
                out.push(grow([*at; 2], reach));
            }
            _ => {}
        }
    }
    out
}

fn block_reach(shapes: &[Shape]) -> f64 {
    shapes
        .iter()
        .map(|s| match s {
            Shape::Polyline { points, .. } => points
                .iter()
                .map(|p| vastu_math::hypot(p[0], p[1]))
                .fold(0.0, f64::max),
            Shape::Circle { centre, radius } => vastu_math::hypot(centre[0], centre[1]) + radius,
            _ => 0.0,
        })
        .fold(0.0, f64::max)
}

struct TagLayout {
    /// Lines from top to bottom: text height in mm and content.
    lines: Vec<(f64, String)>,
}

fn tag_layouts(room: &vastu_bim::Room, ceiling: f64) -> [TagLayout; 3] {
    let area = format!("{:.2} m²", room.gross_area());
    let ch = format!("CH {ceiling:.2} m");
    [
        TagLayout {
            lines: vec![(2.8, room.name.clone()), (2.0, format!("{area} / {ch}"))],
        },
        TagLayout {
            lines: vec![
                (2.2, room.name.clone()),
                (1.8, area.clone()),
                (1.8, ch.clone()),
            ],
        },
        TagLayout {
            lines: vec![(1.5, room.name.clone()), (1.3, area), (1.3, ch)],
        },
    ]
}

impl TagLayout {
    /// Baselines relative to the tag centre plus the bounding rectangle, in model metres.
    fn place(&self, centre: Point, mm: f64) -> (Vec<Text>, Rect) {
        let pitch = |h: f64| 1.5 * h;
        let total: f64 = self.lines.iter().map(|(h, _)| pitch(*h)).sum();
        let mut y = centre[1] + total * mm / 2.0;
        let mut texts = Vec::new();
        for (h, value) in &self.lines {
            y -= pitch(*h) * mm;
            texts.push(Text {
                at: [centre[0], y + 0.25 * h * mm],
                height: h * mm,
                rotation_deg: 0.0,
                align: Align::Centre,
                value: value.clone(),
            });
        }
        let rects: Vec<Rect> = texts.iter().map(text_rect).collect();
        let lo = rects.iter().fold([f64::INFINITY; 2], |a, r| {
            [a[0].min(r[0][0]), a[1].min(r[0][1])]
        });
        let hi = rects.iter().fold([f64::NEG_INFINITY; 2], |a, r| {
            [a[0].max(r[1][0]), a[1].max(r[1][1])]
        });
        (texts, [lo, hi])
    }
}

/// Place each room's tag and internal dimensions without collisions. Candidate order is
/// fixed: dimension sets from richest to none, text layouts from largest to smallest, and
/// positions by distance from the room's interior point, so output is deterministic.
fn room_tags(view: &mut View, model: &Model<'_>, rooms: &[&vastu_bim::Room], level: &str, mm: f64) {
    use geo::Contains;
    let _ = level;
    let mut blocked = obstacles(view);
    let tag_margin = 0.5 * mm;
    for room in rooms {
        let at = anchor(&room.boundary);
        let poly = polygon(&room.boundary);
        let [a, b] = bounds(room.boundary.iter().copied());
        let mut dims: Vec<[Point; 2]> = Vec::new();
        for axis in 0..2 {
            let mut d = [0.0, 0.0];
            d[axis] = 1.0;
            let cross_axis = 1 - axis;
            let mut base = at;
            base[cross_axis] = (b[cross_axis] - a[cross_axis]) * 0.18 + a[cross_axis];
            let mut cut = slice(&poly, base, d);
            if cut.is_empty() {
                base = at;
                cut = slice(&poly, base, d);
            }
            if let Some([s, e]) = cut
                .iter()
                .max_by(|p, q| (p[1] - p[0]).total_cmp(&(q[1] - q[0])))
            {
                dims.push([add(base, mul(d, *s)), add(base, mul(d, *e))]);
            }
        }
        let longest = dims
            .iter()
            .copied()
            .max_by(|p, q| distance(p[0], p[1]).total_cmp(&distance(q[0], q[1])));
        let dim_sets: [Vec<[Point; 2]>; 3] =
            [dims.clone(), longest.into_iter().collect(), Vec::new()];
        let dim_rect = |[from, to]: [Point; 2]| grow(bounds([from, to]), 3.0 * mm);
        let layouts = tag_layouts(room, model.ceiling(room, at));
        let inner = [add(a, [0.15; 2]), sub(b, [0.15; 2])];
        let mut positions: Vec<Point> = vec![at];
        for iy in 0..=8 {
            for ix in 0..=8 {
                positions.push([
                    inner[0][0] + (inner[1][0] - inner[0][0]) * f64::from(ix) / 8.0,
                    inner[0][1] + (inner[1][1] - inner[0][1]) * f64::from(iy) / 8.0,
                ]);
            }
        }
        positions[1..].sort_by(|p, q| distance(*p, at).total_cmp(&distance(*q, at)));
        let mut chosen = None;
        'search: for (set_index, set) in dim_sets.iter().enumerate() {
            let dim_rects: Vec<Rect> = set.iter().map(|d| dim_rect(*d)).collect();
            for (layout_index, layout) in layouts.iter().enumerate() {
                if set_index < 2 && layout_index == 2 {
                    continue;
                }
                for &p in &positions {
                    let (texts, rect) = layout.place(p, mm);
                    let outline =
                        Polygon::new(geo::LineString::from(rect_points(grow(rect, 0.04))), vec![]);
                    if poly.contains(&outline)
                        && !blocked.iter().any(|o| overlaps(rect, *o, tag_margin))
                        && !dim_rects.iter().any(|o| overlaps(rect, *o, tag_margin))
                    {
                        chosen = Some((set.clone(), texts, rect));
                        break 'search;
                    }
                }
            }
        }
        let (set, texts, rect) = chosen.unwrap_or_else(|| {
            let (texts, rect) = layouts[2].place(at, mm);
            (Vec::new(), texts, rect)
        });
        for [from, to] in set {
            dimension(view, from, to, 0.8 * mm, mm);
            blocked.push(dim_rect([from, to]));
        }
        for t in texts {
            view.push("A-AREA-IDEN", Shape::Text(t));
        }
        blocked.push(rect);
    }
}

fn rect_points([lo, hi]: Rect) -> Vec<(f64, f64)> {
    vec![
        (lo[0], lo[1]),
        (hi[0], lo[1]),
        (hi[0], hi[1]),
        (lo[0], hi[1]),
        (lo[0], lo[1]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_tag_avoids_walls_and_dimensions() {
        let mm = 0.05;
        let mut view = View::default();
        // A wall block directly on the tag's default side, and a dimension on the other.
        view.push(
            "A-WALL-HATCH",
            Shape::Hatch {
                rings: vec![rect([-1.0, 0.1], [1.0, 0.4]).to_vec()],
                pattern: Hatch::Structure,
            },
        );
        dimension(&mut view, [-1.0, -0.3], [1.0, -0.3], 0.0, mm);
        let tag = PendingTag {
            layer: "A-DOOR",
            mid: [0.0, 0.0],
            normal: [0.0, 1.0],
            along: [1.0, 0.0],
            half: 0.1,
            value: "D-01".into(),
        };
        place_opening_tags(&mut view, vec![tag], mm);
        let Some(Shape::Text(t)) = view.entities.last().map(|e| &e.shape) else {
            panic!("tag text expected");
        };
        let rect = text_rect(t);
        assert!(!hits_wall(&wall_solids(&view), rect, 0.0));
        let dims = dimension_rects(&view);
        assert!(dims.iter().all(|d| !overlaps(rect, *d, 0.0)), "{rect:?}");
    }
}
