//! Storeys, wall lines and the automatic frame layout.
//!
//! Layout rules (all documented in the design report assumptions):
//! 1. A storey is a level with rooms. Its ceiling is the lowest slab above its floor that
//!    covers one of its rooms (never a slab marked `on_grade`); its floor is the slab at its
//!    level with `top = 0`. A storey stands on the storey whose ceiling is its floor; the
//!    others are base storeys.
//! 2. Columns are placed on the base storey's walls: at external corners, at wall ends
//!    and wall junctions, merging candidates closer than [`MERGE`] (corners first, then
//!    points on external walls, then interior junctions). Wall lines whose consecutive
//!    columns are further apart than the span limit get evenly spaced extra columns.
//! 3. A column line continues into the storey above only where a wall of that storey
//!    passes through it, so columns stay inside walls; otherwise it stops under the slab.
//! 4. Beams run along wall lines (of the storey below and above each suspended slab)
//!    between supports. Supports start as the columns; a beam's interior points become
//!    supports for crossing lines (secondary beams). Wall ends that reach no support
//!    carry no beam (the wall stands on the slab).
//! 5. Ground (tie) beams follow the base storey's walls between base columns, below
//!    grade. Each base column gets an isolated pad; pads that would overlap merge into a
//!    combined pad.
use crate::geom::{self, TOL};
use std::collections::BTreeMap;
use vastu_bim::{self as bim, Building, P2};

/// Column candidates closer than this merge into one column, metres.
pub const MERGE: f64 = 0.6;
/// Plan distance within which a wall carries a column line upward, metres.
pub const ON_WALL: f64 = 0.05;
/// Members stop this far below slab tops so no faces coincide, metres.
pub const GAP: f64 = 0.01;

/// A straight wall segment with its build-up.
#[derive(Clone, Debug)]
pub struct Seg {
    pub id: String,
    pub a: P2,
    pub b: P2,
    pub thickness: f64,
    pub external: bool,
    pub height: f64,
    /// Self weight per metre run, kN/m (masonry and finish layers).
    pub kn_m: f64,
}

/// A door or window in a wall: plan interval along the wall from its start, and the
/// height band above the storey floor.
#[derive(Clone, Debug)]
pub struct Opening {
    pub id: String,
    pub wall: String,
    pub lo: f64,
    pub hi: f64,
    pub z0: f64,
    pub z1: f64,
}

#[derive(Clone, Debug)]
pub struct Storey {
    pub level: String,
    pub elevation: f64,
    pub height: f64,
    pub walls: Vec<Seg>,
    /// Walls under the ceiling slab: the ones that frame (columns, beams, ground beams).
    pub framed: Vec<Seg>,
    /// Door and window openings in this storey's walls.
    pub openings: Vec<Opening>,
    pub rooms: Vec<usize>,
    pub floor: Option<usize>,
    pub ceiling: Option<usize>,
    pub below: Option<usize>,
}

pub fn slab_top(b: &Building, s: &bim::Slab) -> f64 {
    b.levels
        .iter()
        .find(|l| l.id == s.level)
        .map_or(0.0, |l| l.elevation)
        + s.top
}

fn in_slab(p: P2, s: &bim::Slab) -> bool {
    geom::inside(p, &s.outline) && !s.holes.iter().any(|h| geom::inside(p, h))
}

/// Storeys in level order, with floors, ceilings and the storey each stands on.
pub fn storeys(b: &Building, masonry_kn_m3: f64) -> Vec<Storey> {
    let mut out: Vec<Storey> = vec![];
    for l in &b.levels {
        let rooms: Vec<usize> = (0..b.rooms.len())
            .filter(|&i| b.rooms[i].level == l.id)
            .collect();
        if rooms.is_empty() {
            continue;
        }
        let covers = |s: &bim::Slab| {
            rooms
                .iter()
                .any(|&r| geom::inside(geom::centroid(&b.rooms[r].boundary), &s.outline))
        };
        let ceiling = (0..b.slabs.len())
            .filter(|&i| {
                let z = slab_top(b, &b.slabs[i]);
                !b.slabs[i].on_grade
                    && z > l.elevation + 0.5
                    && z <= l.elevation + l.height + 0.6
                    && covers(&b.slabs[i])
            })
            .min_by(|&i, &j| {
                slab_top(b, &b.slabs[i])
                    .total_cmp(&slab_top(b, &b.slabs[j]))
                    .then(b.slabs[i].id.cmp(&b.slabs[j].id))
            });
        let floor = (0..b.slabs.len()).find(|&i| {
            let s = &b.slabs[i];
            s.level == l.id && s.top.abs() < 0.05 && covers(s)
        });
        let walls = b
            .walls
            .iter()
            .filter(|w| w.level == l.id && w.length() > TOL)
            .map(|w| {
                let t = b.wall_types.iter().find(|t| t.id == w.wall_type);
                let height = w.height.unwrap_or(l.height);
                let heavy: f64 = t.map_or(0.0, |t| {
                    t.layers
                        .iter()
                        .filter(|x| {
                            matches!(
                                x.function,
                                bim::LayerFunction::Structure | bim::LayerFunction::Finish
                            )
                        })
                        .map(|x| x.thickness)
                        .sum()
                });
                Seg {
                    id: w.id.clone(),
                    a: w.start,
                    b: w.end,
                    thickness: t.map_or(0.2, |t| t.thickness()),
                    external: t.is_some_and(|t| t.external),
                    height,
                    kn_m: heavy * height * masonry_kn_m3,
                }
            })
            .collect::<Vec<Seg>>();
        let framed = ceiling.map_or(vec![], |c| under(&walls, &b.slabs[c]));
        let on = |wall: &str| walls.iter().any(|w| w.id == wall);
        let openings = b
            .doors
            .iter()
            .filter(|d| on(&d.wall))
            .map(|d| Opening {
                id: d.id.clone(),
                wall: d.wall.clone(),
                lo: d.offset - d.width / 2.0,
                hi: d.offset + d.width / 2.0,
                z0: 0.0,
                z1: d.height,
            })
            .chain(b.windows.iter().filter(|w| on(&w.wall)).map(|w| Opening {
                id: w.id.clone(),
                wall: w.wall.clone(),
                lo: w.offset - w.width / 2.0,
                hi: w.offset + w.width / 2.0,
                z0: w.sill,
                z1: w.sill + w.height,
            }))
            .collect();
        out.push(Storey {
            level: l.id.clone(),
            elevation: l.elevation,
            height: l.height,
            walls,
            framed,
            openings,
            rooms,
            floor,
            ceiling,
            below: None,
        });
    }
    for i in 0..out.len() {
        out[i].below = out[i]
            .floor
            .and_then(|f| (0..out.len()).find(|&j| j != i && out[j].ceiling == Some(f)));
    }
    out
}

/// Walls whose midpoint lies under the slab outline (or within 0.3 m of its edge).
pub fn under(walls: &[Seg], s: &bim::Slab) -> Vec<Seg> {
    let n = s.outline.len();
    walls
        .iter()
        .filter(|w| {
            let m = geom::scale(geom::add(w.a, w.b), 0.5);
            geom::inside(m, &s.outline)
                || (0..n).any(|i| geom::seg_dist(m, s.outline[i], s.outline[(i + 1) % n]) <= 0.3)
        })
        .cloned()
        .collect()
}

/// The storey standing on storey `i`, if any.
pub fn above(storeys: &[Storey], i: usize) -> Option<usize> {
    (0..storeys.len()).find(|&j| storeys[j].below == Some(i))
}

// ---------------------------------------------------------------------------------------
// Wall lines and beams
// ---------------------------------------------------------------------------------------

/// Collinear walls merged into one interval `lo..hi` along `dir`.
#[derive(Clone, Debug)]
pub struct Line {
    pub dir: P2,
    pub offset: f64,
    pub lo: f64,
    pub hi: f64,
}

impl Line {
    pub fn at(&self, t: f64) -> P2 {
        let n = [-self.dir[1], self.dir[0]];
        geom::add(geom::scale(self.dir, t), geom::scale(n, self.offset))
    }
    pub fn param(&self, p: P2) -> f64 {
        geom::dot(self.dir, p)
    }
    pub fn dist(&self, p: P2) -> f64 {
        geom::seg_dist(p, self.at(self.lo), self.at(self.hi))
    }
}

pub fn lines(segs: &[Seg]) -> Vec<Line> {
    let mut raw: Vec<Line> = segs
        .iter()
        .map(|s| {
            let l = geom::dist(s.a, s.b);
            let mut d = geom::scale(geom::sub(s.b, s.a), 1.0 / l);
            if d[0] < -1e-9 || (d[0].abs() <= 1e-9 && d[1] < 0.0) {
                d = geom::scale(d, -1.0);
            }
            let (t0, t1) = (geom::dot(d, s.a), geom::dot(d, s.b));
            Line {
                dir: d,
                offset: geom::cross(d, s.a),
                lo: t0.min(t1),
                hi: t0.max(t1),
            }
        })
        .collect();
    raw.sort_by(|a, b| {
        (a.dir[0], a.dir[1], a.offset, a.lo)
            .partial_cmp(&(b.dir[0], b.dir[1], b.offset, b.lo))
            .expect("finite walls")
    });
    let mut out: Vec<Line> = vec![];
    for l in raw {
        if let Some(m) = out
            .iter_mut()
            .rev()
            .find(|m| geom::cross(m.dir, l.dir).abs() < 1e-6 && (m.offset - l.offset).abs() < TOL)
            && l.lo <= m.hi + TOL
        {
            m.hi = m.hi.max(l.hi);
            continue;
        }
        out.push(l);
    }
    out
}

/// What holds up a beam end.
#[derive(Clone, Debug, PartialEq)]
pub enum Support {
    Column(String),
    Beam(usize),
}

/// A beam found on the wall lines: plan ends and supports.
#[derive(Clone, Debug)]
pub struct Run {
    pub start: P2,
    pub end: P2,
    pub supports: [Support; 2],
}

/// Beams along `segs` between `columns` (plan point, column id), adding secondary beams
/// that land on earlier beams. Deterministic: lines and nodes are sorted.
pub fn beam_runs(segs: &[Seg], columns: &[(P2, String)]) -> (Vec<Run>, usize) {
    let lines = lines(segs);
    // Nodes on each line: ends, crossings with other lines and columns.
    let mut nodes: Vec<Vec<f64>> = vec![];
    for (i, l) in lines.iter().enumerate() {
        let mut ts = vec![l.lo, l.hi];
        for (j, m) in lines.iter().enumerate() {
            if i != j
                && let Some(p) = geom::intersect(l.at(l.lo), l.at(l.hi), m.at(m.lo), m.at(m.hi))
            {
                ts.push(l.param(p).clamp(l.lo, l.hi));
            }
        }
        for (p, _) in columns {
            if l.dist(*p) <= TOL {
                ts.push(l.param(*p).clamp(l.lo, l.hi));
            }
        }
        ts.sort_by(f64::total_cmp);
        ts.dedup_by(|a, b| (*a - *b).abs() < TOL);
        nodes.push(ts);
    }
    let mut runs: Vec<Run> = vec![];
    let mut covered: Vec<Vec<(f64, f64)>> = vec![vec![]; lines.len()];
    let support_at = |p: P2, runs: &[Run], skip: Option<usize>| -> Option<Support> {
        if let Some((_, id)) = columns.iter().find(|(c, _)| geom::dist(*c, p) <= TOL) {
            return Some(Support::Column(id.clone()));
        }
        (0..runs.len())
            .find(|&k| Some(k) != skip && geom::seg_dist(p, runs[k].start, runs[k].end) <= TOL)
            .map(Support::Beam)
    };
    loop {
        let mut added = false;
        for (i, l) in lines.iter().enumerate() {
            let held: Vec<f64> = nodes[i]
                .iter()
                .copied()
                .filter(|&t| support_at(l.at(t), &runs, None).is_some())
                .collect();
            for w in held.windows(2) {
                let mid = (w[0] + w[1]) / 2.0;
                if w[1] - w[0] < TOL || covered[i].iter().any(|&(a, b)| mid > a && mid < b) {
                    continue;
                }
                let (start, end) = (l.at(w[0]), l.at(w[1]));
                let s0 = support_at(start, &runs, None).expect("held");
                let s1 = support_at(end, &runs, None).expect("held");
                covered[i].push((w[0], w[1]));
                runs.push(Run {
                    start,
                    end,
                    supports: [s0, s1],
                });
                added = true;
            }
        }
        if !added {
            break;
        }
    }
    // Wall lengths with no beam: walls standing on the slab.
    let unsupported = lines
        .iter()
        .enumerate()
        .filter(|(i, l)| {
            let c: f64 = covered[*i].iter().map(|(a, b)| b - a).sum();
            l.hi - l.lo - c > 0.3
        })
        .count();
    (runs, unsupported)
}

// ---------------------------------------------------------------------------------------
// Column layout
// ---------------------------------------------------------------------------------------

/// A planned column line: plan point, orientation and the storeys it passes through.
#[derive(Clone, Debug)]
pub struct ColumnLine {
    pub at: P2,
    pub angle_deg: f64,
    pub storeys: Vec<usize>,
}

/// Junction candidates on `segs` with a priority (lower is kept first).
fn candidates(segs: &[Seg]) -> Vec<(u8, P2)> {
    let mut pts: Vec<P2> = vec![];
    for (i, s) in segs.iter().enumerate() {
        pts.push(s.a);
        pts.push(s.b);
        for t in &segs[i + 1..] {
            if let Some(p) = geom::intersect(s.a, s.b, t.a, t.b) {
                pts.push(p);
            }
        }
    }
    let mut unique: Vec<P2> = vec![];
    for p in pts {
        if !unique.iter().any(|q| geom::dist(*q, p) < TOL) {
            unique.push([geom::mm(p[0]), geom::mm(p[1])]);
        }
    }
    unique
        .into_iter()
        .map(|p| {
            let on: Vec<&Seg> = segs
                .iter()
                .filter(|s| geom::seg_dist(p, s.a, s.b) <= TOL)
                .collect();
            let arms: usize = on
                .iter()
                .map(|s| {
                    if geom::dist(p, s.a) <= TOL || geom::dist(p, s.b) <= TOL {
                        1
                    } else {
                        2
                    }
                })
                .sum();
            let external = on.iter().filter(|s| s.external).count();
            let priority = if external >= 2 {
                0
            } else if external == 1 {
                1
            } else if arms >= 3 {
                2
            } else {
                3
            };
            (priority, p)
        })
        .collect()
}

/// Column points for one base storey: junctions, merged, then span subdivision.
/// `upper` are junctions of the storeys above; those lying on a base wall are candidates
/// too, so columns can run inside walls on every floor.
/// Opening clearance a column point needs on the base walls: half a 0.40 m column
/// plus a margin, metres.
pub const OPENING_CLEAR: f64 = 0.3;

/// True when no door or window on a wall through `p` comes within `r` of it.
pub fn clear_of_openings(segs: &[Seg], openings: &[Opening], p: P2, r: f64) -> bool {
    openings.iter().all(|o| {
        let Some(w) = segs.iter().find(|w| w.id == o.wall) else {
            return true;
        };
        if geom::seg_dist(p, w.a, w.b) > ON_WALL {
            return true;
        }
        let t = geom::dot(geom::sub(p, w.a), unit(w));
        let d = if t < o.lo {
            o.lo - t
        } else if t > o.hi {
            t - o.hi
        } else {
            0.0
        };
        d >= r
    })
}

/// Column points for one base storey: junctions, merged, then span subdivision.
/// `upper` are junctions of the storeys above; those lying on a base wall away from its
/// doors and windows are candidates too, so columns can run inside walls on every floor.
/// Subdivision points slide along their wall (up to 1 m) to clear openings.
pub fn column_points(segs: &[Seg], openings: &[Opening], upper: &[P2], span_limit: f64) -> Vec<P2> {
    // A junction inside a door or window cannot take a column.
    let mut cands: Vec<(u8, P2)> = candidates(segs)
        .into_iter()
        .filter(|(_, p)| clear_of_openings(segs, openings, *p, 0.05))
        .collect();
    for p in upper {
        if segs.iter().any(|w| geom::seg_dist(*p, w.a, w.b) <= ON_WALL)
            && clear_of_openings(segs, openings, *p, OPENING_CLEAR)
        {
            cands.push((2, *p));
        }
    }
    cands.sort_by(|a, b| {
        (a.0, a.1[0], a.1[1])
            .partial_cmp(&(b.0, b.1[0], b.1[1]))
            .expect("finite")
    });
    let mut kept: Vec<P2> = vec![];
    for (_, p) in cands {
        if !kept.iter().any(|q| geom::dist(*q, p) < MERGE) {
            kept.push(p);
        }
    }
    for l in lines(segs) {
        let mut ts: Vec<f64> = kept
            .iter()
            .filter(|p| l.dist(**p) <= TOL)
            .map(|p| l.param(*p))
            .collect();
        ts.sort_by(f64::total_cmp);
        for w in ts.windows(2) {
            let gap = w[1] - w[0];
            if gap > span_limit + 1e-9 {
                let n = (gap / span_limit - 1e-9).ceil() as usize;
                for k in 1..n {
                    // Slide up to a bay length less MERGE either way to clear openings;
                    // no column goes in where every position is blocked.
                    let t = w[0] + gap * k as f64 / n as f64;
                    let steps = ((gap / n as f64 - MERGE) / 0.05).floor().max(0.0) as i64;
                    if let Some(p) = (0..=2 * steps)
                        .map(|q| if q % 2 == 0 { q / 2 } else { -(q + 1) / 2 })
                        .map(|q| l.at(t + q as f64 * 0.05))
                        .find(|p| clear_of_openings(segs, openings, *p, OPENING_CLEAR))
                    {
                        kept.push([geom::mm(p[0]), geom::mm(p[1])]);
                    }
                }
            }
        }
    }
    kept.sort_by(|a, b| (a[1], a[0]).partial_cmp(&(b[1], b[0])).expect("finite"));
    kept
}

/// Direction of the dominant wall through `p`, degrees in [0, 180): a wall passing
/// through `p` beats one ending there, then the thickest, then the longest.
pub fn orientation(segs: &[Seg], p: P2) -> f64 {
    let through = |s: &Seg| geom::dist(p, s.a) > TOL && geom::dist(p, s.b) > TOL;
    segs.iter()
        .filter(|s| geom::seg_dist(p, s.a, s.b) <= TOL)
        .max_by(|s, t| {
            through(s)
                .cmp(&through(t))
                .then(s.thickness.total_cmp(&t.thickness))
                .then(geom::dist(s.a, s.b).total_cmp(&geom::dist(t.a, t.b)))
        })
        .map_or(0.0, |s| {
            let d = geom::sub(s.b, s.a);
            let a = vastu_math::atan2(d[1], d[0]).to_degrees().rem_euclid(180.0);
            if (a - 180.0).abs() < 1e-9 {
                0.0
            } else {
                geom::mm(a)
            }
        })
}

fn unit(w: &Seg) -> P2 {
    let l = geom::dist(w.a, w.b);
    geom::scale(geom::sub(w.b, w.a), 1.0 / l)
}

/// How far a column centred at `p` may extend along `dir` and stay inside wall material:
/// along collinear walls up to their far end, or to the face of the wall it butts into,
/// stopping short of any door or window on those walls; less the clearance [`GAP`].
pub fn reach(walls: &[Seg], openings: &[Opening], p: P2, dir: P2) -> f64 {
    let collinear = |w: &Seg| geom::cross(dir, unit(w)).abs() < 1e-6;
    let mut far: f64 = 0.0;
    loop {
        let q = geom::add(p, geom::scale(dir, far));
        let next = walls
            .iter()
            .filter(|w| collinear(w) && geom::seg_dist(q, w.a, w.b) <= TOL)
            .map(|w| geom::dot(geom::sub(w.a, p), dir).max(geom::dot(geom::sub(w.b, p), dir)))
            .fold(far, f64::max);
        if next <= far + 1e-9 {
            break;
        }
        far = next;
    }
    let mut avail = if far > TOL {
        far
    } else {
        walls
            .iter()
            .filter(|w| !collinear(w) && geom::seg_dist(p, w.a, w.b) <= TOL)
            .map(|w| w.thickness / 2.0)
            .fold(0.0, f64::max)
    };
    avail = avail.min(opening_gap(walls, openings, p, dir));
    (avail - GAP).max(0.0)
}

/// Distance from `p` along `dir` to the nearest door or window edge in a wall on the
/// same line (infinite when there is none; zero when `p` is inside an opening).
pub fn opening_gap(walls: &[Seg], openings: &[Opening], p: P2, dir: P2) -> f64 {
    let mut gap = f64::INFINITY;
    for o in openings {
        let Some(w) = walls.iter().find(|w| w.id == o.wall) else {
            continue;
        };
        let u = unit(w);
        if geom::cross(dir, u).abs() > 1e-6 || geom::cross(u, geom::sub(p, w.a)).abs() > TOL {
            continue;
        }
        let ta = geom::dot(geom::sub(geom::add(w.a, geom::scale(u, o.lo)), p), dir);
        let tb = geom::dot(geom::sub(geom::add(w.a, geom::scale(u, o.hi)), p), dir);
        let (lo, hi) = (ta.min(tb), ta.max(tb));
        if hi > 0.0 {
            gap = gap.min(lo.max(0.0));
        }
    }
    gap
}

/// Directions (degrees in [0, 180)) of the walls through `p`, the preferred one first.
pub fn directions(segs: &[Seg], p: P2) -> Vec<f64> {
    let mut out = vec![orientation(segs, p)];
    for s in segs.iter().filter(|s| geom::seg_dist(p, s.a, s.b) <= TOL) {
        let d = geom::sub(s.b, s.a);
        let a = geom::mm(vastu_math::atan2(d[1], d[0]).to_degrees().rem_euclid(180.0)) % 180.0;
        if !out.iter().any(|o| (o - a).abs() < 1e-6) {
            out.push(a);
        }
    }
    out
}

/// Plan corners of a rectangle `along` × `across` centred at `at`, long side at `deg`.
pub fn corners(at: P2, along: f64, across: f64, deg: f64) -> [P2; 4] {
    let (s, c) = vastu_math::sin_cos(deg.to_radians());
    let (d, n) = ([c, s], [-s, c]);
    let pt = |i: f64, j: f64| {
        geom::add(
            at,
            geom::add(
                geom::scale(d, i * along / 2.0),
                geom::scale(n, j * across / 2.0),
            ),
        )
    };
    [pt(-1.0, -1.0), pt(1.0, -1.0), pt(1.0, 1.0), pt(-1.0, 1.0)]
}

/// Plan quad of an opening in its wall (full wall thickness).
pub fn opening_quad(w: &Seg, o: &Opening) -> [P2; 4] {
    let u = unit(w);
    let n = [-u[1] * w.thickness / 2.0, u[0] * w.thickness / 2.0];
    let a = geom::add(w.a, geom::scale(u, o.lo));
    let b = geom::add(w.a, geom::scale(u, o.hi));
    [
        geom::sub(a, n),
        geom::sub(b, n),
        geom::add(b, n),
        geom::add(a, n),
    ]
}

/// Separating-axis overlap test for two convex quads (touching does not count).
pub fn overlap(a: &[P2; 4], b: &[P2; 4]) -> bool {
    for poly in [a, b] {
        for i in 0..4 {
            let e = geom::sub(poly[(i + 1) % 4], poly[i]);
            let axis = [-e[1], e[0]];
            let span = |q: &[P2; 4]| {
                q.iter()
                    .map(|p| geom::dot(*p, axis))
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                        (lo.min(v), hi.max(v))
                    })
            };
            let ((a0, a1), (b0, b1)) = (span(a), span(b));
            let tol = 1e-6 * geom::dot(axis, axis).sqrt();
            if a1 <= b0 + tol || b1 <= a0 + tol {
                return false;
            }
        }
    }
    true
}

/// Column lines for every base storey, continued upward through walls.
pub fn column_lines(storeys: &[Storey], span_limit: f64) -> Vec<ColumnLine> {
    // Storeys a column at `p` passes through, from base storey `i` upward.
    let chain = |i: usize, p: P2| {
        let mut chain = vec![i];
        let mut k = i;
        while let Some(up) = above(storeys, k) {
            let u = &storeys[up];
            if u.ceiling.is_none()
                || !u
                    .framed
                    .iter()
                    .any(|w| geom::seg_dist(p, w.a, w.b) <= ON_WALL)
                || !clear_of_openings(&u.framed, &u.openings, p, 0.1)
            {
                break;
            }
            chain.push(up);
            k = up;
        }
        chain
    };
    let mut out = vec![];
    for (i, s) in storeys.iter().enumerate() {
        if s.below.is_some() || s.ceiling.is_none() {
            continue;
        }
        let mut upper = vec![];
        let mut k = i;
        while let Some(up) = above(storeys, k) {
            upper.extend(candidates(&storeys[up].framed).into_iter().map(|(_, p)| p));
            k = up;
        }
        let mut mine: Vec<ColumnLine> = column_points(&s.framed, &s.openings, &upper, span_limit)
            .into_iter()
            .map(|p| ColumnLine {
                at: p,
                angle_deg: orientation(&s.framed, p),
                storeys: chain(i, p),
            })
            .collect();
        // Where columns stopped under an upper opening, upper wall lines can span too far:
        // add full-height column lines in those gaps at points that lie on a wall and
        // clear of openings in every storey from the base up.
        let mut k = i;
        while let Some(up) = above(storeys, k) {
            let u = &storeys[up];
            // Repeat until no gap can be split further.
            for _ in 0..8 {
                let mut added = false;
                for l in lines(&u.framed) {
                    let mut ts: Vec<f64> = mine
                        .iter()
                        .filter(|c| c.storeys.contains(&up) && l.dist(c.at) <= TOL)
                        .map(|c| l.param(c.at))
                        .collect();
                    ts.sort_by(f64::total_cmp);
                    for w in ts.windows(2) {
                        let gap = w[1] - w[0];
                        if gap <= span_limit + 1e-9 {
                            continue;
                        }
                        // Search the whole gap (keeping MERGE from its ends), nearest to
                        // the middle first.
                        let mid = (w[0] + w[1]) / 2.0;
                        let steps = ((gap / 2.0 - MERGE) / 0.05).floor().max(0.0) as i64;
                        let found = (0..=2 * steps)
                            .map(|q| if q % 2 == 0 { q / 2 } else { -(q + 1) / 2 })
                            .map(|q| l.at(mid + q as f64 * 0.05))
                            .map(|p| [geom::mm(p[0]), geom::mm(p[1])])
                            .find(|p| {
                                s.framed
                                    .iter()
                                    .any(|w| geom::seg_dist(*p, w.a, w.b) <= ON_WALL)
                                    && clear_of_openings(&s.framed, &s.openings, *p, OPENING_CLEAR)
                                    && chain(i, *p).contains(&up)
                            });
                        if let Some(p) = found {
                            mine.push(ColumnLine {
                                at: p,
                                angle_deg: orientation(&s.framed, p),
                                storeys: chain(i, p),
                            });
                            added = true;
                        }
                    }
                }
                if !added {
                    break;
                }
            }
            k = up;
        }
        out.extend(mine);
    }
    out
}

/// Grid axes through column coordinates shared by at least two columns:
/// lettered X axes (x = const) and numbered Y axes.
pub fn grid(points: &[P2]) -> Vec<bim::GridAxis> {
    let mut xs: BTreeMap<i64, usize> = BTreeMap::new();
    let mut ys: BTreeMap<i64, usize> = BTreeMap::new();
    for p in points {
        *xs.entry((p[0] * 1000.0).round() as i64).or_default() += 1;
        *ys.entry((p[1] * 1000.0).round() as i64).or_default() += 1;
    }
    let mut out = vec![];
    for (n, (x, _)) in xs.iter().filter(|(_, c)| **c >= 2).enumerate() {
        out.push(bim::GridAxis {
            name: letters(n),
            direction: bim::GridDirection::X,
            offset: *x as f64 / 1000.0,
        });
    }
    for (n, (y, _)) in ys.iter().filter(|(_, c)| **c >= 2).enumerate() {
        out.push(bim::GridAxis {
            name: (n + 1).to_string(),
            direction: bim::GridDirection::Y,
            offset: *y as f64 / 1000.0,
        });
    }
    out
}

fn letters(mut n: usize) -> String {
    let mut s = vec![];
    loop {
        s.push(b'A' + (n % 26) as u8);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    s.reverse();
    String::from_utf8(s).expect("ascii")
}

/// Grid reference "B/3" for a point on one X and one Y axis.
pub fn grid_ref(grid: &[bim::GridAxis], p: P2) -> Option<String> {
    let x = grid
        .iter()
        .find(|a| a.direction == bim::GridDirection::X && (a.offset - p[0]).abs() < 0.0005)?;
    let y = grid
        .iter()
        .find(|a| a.direction == bim::GridDirection::Y && (a.offset - p[1]).abs() < 0.0005)?;
    Some(format!("{}/{}", x.name, y.name))
}

/// True when `p` lies inside the slab outline and outside its holes.
pub fn on_slab(p: P2, s: &bim::Slab) -> bool {
    in_slab(p, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(a: P2, b: P2) -> Seg {
        Seg {
            id: "w".into(),
            a,
            b,
            thickness: 0.3,
            external: true,
            height: 3.0,
            kn_m: 10.0,
        }
    }

    #[test]
    fn letters_and_lines() {
        assert_eq!(letters(0), "A");
        assert_eq!(letters(25), "Z");
        assert_eq!(letters(26), "AA");
        let l = lines(&[
            seg([0.0, 0.0], [3.0, 0.0]),
            seg([5.0, 0.0], [3.0, 0.0]),
            seg([0.0, 1.0], [0.0, 4.0]),
        ]);
        assert_eq!(l.len(), 2);
        assert!(l.iter().any(|l| (l.hi - l.lo - 5.0).abs() < 1e-9));
    }

    #[test]
    fn subdivides_long_walls_and_finds_secondary_beams() {
        // 13 x 4 box: corners plus two extra columns on each long side (13 / 3 = 4.33 m).
        let walls = [
            seg([0.0, 0.0], [13.0, 0.0]),
            seg([13.0, 0.0], [13.0, 4.0]),
            seg([13.0, 4.0], [0.0, 4.0]),
            seg([0.0, 4.0], [0.0, 0.0]),
        ];
        let pts = column_points(&walls, &[], &[], 6.0);
        assert_eq!(pts.len(), 8);
        // A partition from the south wall to the north wall between columns is a
        // secondary beam carried by the two perimeter beams.
        let mut with_partition = walls.to_vec();
        with_partition.push(Seg {
            external: false,
            ..seg([2.0, 0.0], [2.0, 4.0])
        });
        let cols: Vec<(P2, String)> = pts.iter().map(|p| (*p, format!("{p:?}"))).collect();
        let (runs, loose) = beam_runs(&with_partition, &cols);
        assert_eq!(loose, 0);
        let secondary = runs
            .iter()
            .find(|r| (r.start[0] - 2.0).abs() < 1e-9 && (r.end[0] - 2.0).abs() < 1e-9)
            .unwrap();
        assert!(matches!(
            secondary.supports,
            [Support::Beam(_), Support::Beam(_)]
        ));
        assert!(runs.iter().all(|r| geom::dist(r.start, r.end) <= 6.0));
    }
}
