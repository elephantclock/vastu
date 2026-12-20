//! Coordination of services against the structure and each other (w23-svc-clash).
//!
//! Every pipe, duct and cable run is swept as a box (a round or rectangular section along
//! each leg of its route) and tested against columns, footings, beams, ground beams, slabs,
//! walls and the other services. Unsized runs use a practice default size.
//!
//! | Code | Meaning |
//! |---|---|
//! | E-CLS-001 | run through a column or footing |
//! | W-CLS-002 | run through a beam or ground beam: needs a sleeve (RAK-197) |
//! | E-CLS-003 | two services occupy the same space |
//! | W-CLS-004 | clearance between services below the practice value |
//! | W-CLS-005 | run through a slab outside a shaft or declared hole |
//!
//! Every beam, ground-beam, slab and wall penetration becomes a [`Sleeve`] record. Wall
//! penetrations are recorded only; they are allowed. Results are preliminary and not a code
//! check. The broad phase is a grid of 1 m buckets with sorted ids, so output is deterministic.

use crate::space::{inside, members};
use crate::{Finding, NOT_FOR_CONSTRUCTION, PRELIMINARY};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use vastu_bim::{Building, NodeKind, P2, P3, RulePack, SegmentSize, SystemKind};
use vastu_core::{CLS_BEAM, CLS_CLEARANCE, CLS_HARD, CLS_SERVICE, CLS_SLAB};

const BUCKET: f64 = 1.0;

/// Where a sleeve sits and what it passes through.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Sleeve {
    /// `SL001` ...; assigned in host, element, position order.
    pub id: String,
    /// Segment or circuit id of the run.
    pub element: String,
    /// System id (`circuits` for final circuits).
    pub system: String,
    /// `beam`, `ground_beam`, `slab` or `wall`.
    pub host_kind: &'static str,
    /// Host element id.
    pub host: String,
    /// Level the host belongs to.
    pub level: String,
    /// Centre of the penetration, metres.
    pub position: P3,
    /// Axis the run passes along: `x`, `y` or `z`.
    pub axis: &'static str,
    /// `round` or `rect`.
    pub shape: &'static str,
    /// Diameter (round) or width (rect), mm.
    pub width_mm: f64,
    /// Height of a rect sleeve, mm; equals `width_mm` for round.
    pub height_mm: f64,
}

/// One clash or clearance finding.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Clash {
    /// Registry code.
    pub code: &'static str,
    /// Run that causes it (system:segment).
    pub element: String,
    /// What it meets: a structure element id or another run.
    pub other: String,
    /// System of `element`.
    pub system: String,
    /// Where, metres.
    pub position: P3,
    /// Gap in mm (negative = overlap); `None` for structure hits.
    pub gap_mm: Option<f64>,
    /// Required clearance in mm, where it applies.
    pub required_mm: Option<f64>,
    /// Human text.
    pub message: String,
}

/// The `clash` block of `services.json`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ClashReport {
    pub status: &'static str,
    pub note: &'static str,
    /// Practice values used.
    pub basis: Vec<String>,
    pub runs: usize,
    pub clashes: Vec<Clash>,
    pub sleeves: Vec<Sleeve>,
}

impl ClashReport {
    /// Findings for `vastu check`.
    pub fn findings(&self) -> Vec<Finding> {
        self.clashes
            .iter()
            .map(|c| Finding {
                code: c.code,
                system: c.system.clone(),
                element: c.element.clone(),
                message: c.message.clone(),
            })
            .collect()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Section {
    Round(f64),
    Rect(f64, f64),
}

impl Section {
    /// Half size used for the swept box and clearance (equivalent round for rect).
    pub(crate) fn radius(self) -> f64 {
        match self {
            Self::Round(d) => d / 2.0,
            Self::Rect(w, h) => (w * h).sqrt() / 2.0,
        }
    }
    fn dims_mm(self, margin: f64) -> (&'static str, f64, f64) {
        match self {
            Self::Round(d) => (
                "round",
                up10(d * 1000.0 + margin),
                up10(d * 1000.0 + margin),
            ),
            Self::Rect(w, h) => ("rect", up10(w * 1000.0 + margin), up10(h * 1000.0 + margin)),
        }
    }
}

fn up10(v: f64) -> f64 {
    (v / 10.0).ceil() * 10.0
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Class {
    Water,
    Electrical,
    Other,
}

struct Run {
    id: String,
    element: String,
    system: String,
    class: Class,
    duct: bool,
    section: Section,
    pts: Vec<P3>,
    /// Terminal and source element ids; runs sharing one meet by design.
    ends: BTreeSet<String>,
}

pub(crate) fn class(kind: SystemKind) -> Class {
    match kind {
        SystemKind::ColdWater
        | SystemKind::HotWater
        | SystemKind::Drainage
        | SystemKind::Rainwater
        | SystemKind::Condensate => Class::Water,
        SystemKind::Power | SystemKind::Lighting | SystemKind::Data | SystemKind::FireAlarm => {
            Class::Electrical
        }
        _ => Class::Other,
    }
}

/// Practice default sizes of unsized runs.
pub(crate) fn section(size: Option<&SegmentSize>, kind: SystemKind) -> Section {
    match size {
        // Pipe outside diameter is taken as 1.1 x nominal bore (practice).
        Some(SegmentSize::Pipe { nominal_mm }) => Section::Round(nominal_mm * 1.1 / 1000.0),
        Some(SegmentSize::Duct {
            width_mm,
            height_mm,
        }) => Section::Rect(width_mm / 1000.0, height_mm / 1000.0),
        Some(SegmentSize::RoundDuct { diameter_mm }) => Section::Round(diameter_mm / 1000.0),
        // Cables run in conduit: 25 mm to 16 mm2, else 40 mm (practice).
        Some(SegmentSize::Cable { csa_mm2, .. }) => {
            Section::Round(if *csa_mm2 <= 16.0 { 0.025 } else { 0.04 })
        }
        None => match kind {
            SystemKind::HvacSupply | SystemKind::HvacReturn => Section::Rect(0.3, 0.2),
            SystemKind::Power | SystemKind::Lighting | SystemKind::Data | SystemKind::FireAlarm => {
                Section::Round(0.025)
            }
            _ => Section::Round(0.032),
        },
    }
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Closest distance between segments p1-q1 and p2-q2 and the point on the first
/// (Ericson, Real-Time Collision Detection 5.1.9).
fn seg_dist(p1: P3, q1: P3, p2: P3, q2: P3) -> (f64, P3) {
    let (d1, d2, r) = (sub(q1, p1), sub(q2, p2), sub(p1, p2));
    let (a, e, f) = (dot(d1, d1), dot(d2, d2), dot(d2, r));
    let eps = 1e-12;
    let (s, t);
    if a <= eps && e <= eps {
        (s, t) = (0.0, 0.0);
    } else if a <= eps {
        s = 0.0;
        t = (f / e).clamp(0.0, 1.0);
    } else {
        let c = dot(d1, r);
        if e <= eps {
            t = 0.0;
            s = (-c / a).clamp(0.0, 1.0);
        } else {
            let b = dot(d1, d2);
            let den = a * e - b * b;
            let mut s0 = if den > eps {
                ((b * f - c * e) / den).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t0 = (b * s0 + f) / e;
            if t0 < 0.0 {
                t0 = 0.0;
                s0 = (-c / a).clamp(0.0, 1.0);
            } else if t0 > 1.0 {
                t0 = 1.0;
                s0 = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t) = (s0, t0);
        }
    }
    let c1 = [p1[0] + d1[0] * s, p1[1] + d1[1] * s, p1[2] + d1[2] * s];
    let c2 = [p2[0] + d2[0] * t, p2[1] + d2[1] * t, p2[2] + d2[2] * t];
    let d = sub(c1, c2);
    (dot(d, d).sqrt(), c1)
}

/// Oriented box: a plan segment with half width, and a z range.
struct Obb {
    id: String,
    kind: &'static str,
    level: String,
    o: P2,
    dir: P2,
    len: f64,
    hw: f64,
    z0: f64,
    z1: f64,
}

impl Obb {
    fn local(&self, p: P3) -> P3 {
        let (x, y) = (p[0] - self.o[0], p[1] - self.o[1]);
        [
            x * self.dir[0] + y * self.dir[1],
            -x * self.dir[1] + y * self.dir[0],
            p[2],
        ]
    }
    /// Parameter range of segment a-b inside the box inflated by `r` (shrunk by `-r`).
    fn clip(&self, a: P3, b: P3, r: f64) -> Option<(f64, f64)> {
        let (a, b) = (self.local(a), self.local(b));
        let lo = [-r, -self.hw - r, self.z0 - r];
        let hi = [self.len + r, self.hw + r, self.z1 + r];
        let (mut t0, mut t1) = (0.0f64, 1.0f64);
        for k in 0..3 {
            let d = b[k] - a[k];
            if d.abs() < 1e-12 {
                if a[k] <= lo[k] || a[k] >= hi[k] {
                    return None;
                }
                continue;
            }
            let (mut u, mut v) = ((lo[k] - a[k]) / d, (hi[k] - a[k]) / d);
            if u > v {
                std::mem::swap(&mut u, &mut v);
            }
            t0 = t0.max(u);
            t1 = t1.min(v);
            if t0 >= t1 {
                return None;
            }
        }
        Some((t0, t1))
    }
}

fn rect_obb(id: &str, kind: &'static str, level: &str, r: [f64; 4], z0: f64, z1: f64) -> Obb {
    Obb {
        id: id.into(),
        kind,
        level: level.into(),
        o: [r[0], (r[1] + r[3]) / 2.0],
        dir: [1.0, 0.0],
        len: r[2] - r[0],
        hw: (r[3] - r[1]) / 2.0,
        z0,
        z1,
    }
}

fn line_obb(
    id: &str,
    kind: &'static str,
    level: &str,
    (s, e): (P2, P2),
    hw: f64,
    (z0, z1): (f64, f64),
) -> Option<Obb> {
    let (dx, dy) = (e[0] - s[0], e[1] - s[1]);
    let len = (dx * dx + dy * dy).sqrt();
    (len > 1e-9).then(|| Obb {
        id: id.into(),
        kind,
        level: level.into(),
        o: s,
        dir: [dx / len, dy / len],
        len,
        hw,
        z0,
        z1,
    })
}

fn collect_runs(b: &Building) -> Vec<Run> {
    let mut runs = Vec::new();
    for s in &b.systems {
        for g in &s.segments {
            let Some(pts) = crate::checks::polyline(s, g) else {
                continue;
            };
            let mut ends = BTreeSet::new();
            for id in [&g.from, &g.to] {
                if let Some(n) = s.nodes.iter().find(|n| &n.id == id)
                    && let NodeKind::Terminal { element } | NodeKind::Source { element } = &n.kind
                {
                    ends.insert(element.clone());
                }
            }
            runs.push(Run {
                id: format!("{}:{}", s.id, g.id),
                element: g.id.clone(),
                system: s.id.clone(),
                class: class(s.kind),
                duct: matches!(s.kind, SystemKind::HvacSupply | SystemKind::HvacReturn),
                section: section(g.size.as_ref(), s.kind),
                pts,
                ends,
            });
        }
    }
    for c in &b.circuits {
        if c.route.len() < 2 {
            continue;
        }
        let mut ends: BTreeSet<String> = c.devices.iter().cloned().collect();
        ends.insert(c.board.clone());
        runs.push(Run {
            id: format!("circuits:{}", c.id),
            element: c.id.clone(),
            system: "circuits".into(),
            class: Class::Electrical,
            duct: false,
            section: section(c.cable.as_ref(), SystemKind::Power),
            pts: c.route.clone(),
            ends,
        });
    }
    runs.sort_by(|a, c| a.id.cmp(&c.id));
    runs
}

fn mm(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0 + 0.0
}
fn p3(p: P3) -> P3 {
    [mm(p[0]), mm(p[1]), mm(p[2])]
}
fn at(a: P3, b: P3, t: f64) -> P3 {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn axis(a: P3, b: P3) -> &'static str {
    let d = [
        (b[0] - a[0]).abs(),
        (b[1] - a[1]).abs(),
        (b[2] - a[2]).abs(),
    ];
    if d[2] >= d[0] && d[2] >= d[1] {
        "z"
    } else if d[0] >= d[1] {
        "x"
    } else {
        "y"
    }
}

/// Run the coordination checks on a building.
pub fn analyse(b: &Building, pack: &RulePack) -> ClashReport {
    let clr_pipe = pack.value_or("services.clash.clearance_pipe", 0.025);
    let clr_duct = pack.value_or("services.clash.clearance_duct", 0.05);
    let clr_elec = pack.value_or("services.clash.elec_water_parallel", 0.15);
    let margin_mm = pack.value_or("services.clash.sleeve_margin", 0.05) * 1000.0;
    let runs = collect_runs(b);
    let mut clashes: Vec<Clash> = Vec::new();
    let mut sleeves: Vec<Sleeve> = Vec::new();

    // ---- structure ----
    let mut solids: Vec<Obb> = Vec::new(); // columns, footings: hard
    let mut passable: Vec<Obb> = Vec::new(); // beams, walls: sleeve
    if let Some(st) = &b.structure {
        for (id, r, z0, z1) in members(st) {
            solids.push(rect_obb(&id, "column_or_footing", "", r, z0, z1));
        }
        for bm in &st.beams {
            let kind = if bm.kind == vastu_bim::BeamKind::Ground {
                "ground_beam"
            } else {
                "beam"
            };
            if let Some(o) = line_obb(
                &bm.id,
                kind,
                &bm.level,
                (bm.start, bm.end),
                bm.b / 2.0,
                (bm.top - bm.h, bm.top),
            ) {
                passable.push(o);
            }
        }
    }
    for w in &b.walls {
        let Some(lv) = b.levels.iter().find(|l| l.id == w.level) else {
            continue;
        };
        let t = b
            .wall_types
            .iter()
            .find(|t| t.id == w.wall_type)
            .map_or(0.2, |t| t.thickness());
        let z0 = lv.elevation + w.base_offset;
        let z1 = z0 + w.height.unwrap_or(lv.height);
        if let Some(o) = line_obb(&w.id, "wall", &w.level, (w.start, w.end), t / 2.0, (z0, z1)) {
            passable.push(o);
        }
    }
    let shafts: Vec<(&[P2], f64, f64)> = b
        .shafts
        .iter()
        .filter_map(|s| {
            let a = b.levels.iter().find(|l| l.id == s.from_level)?;
            let c = b.levels.iter().find(|l| l.id == s.to_level)?;
            Some((
                s.outline.as_slice(),
                // A shaft that starts on a slab-on-grade level carries on below the slab
                // to the drain, so its slab opening reaches below the level (1 m, practice).
                a.elevation.min(c.elevation) - 1.0,
                a.elevation.max(c.elevation) + c.height.max(a.height),
            ))
        })
        .collect();

    for run in &runs {
        let r = run.section.radius();
        let (shape, w_mm, h_mm) = run.section.dims_mm(margin_mm);
        let mut hard: BTreeSet<&str> = BTreeSet::new();
        for w in run.pts.windows(2) {
            let (a, c) = (w[0], w[1]);
            for o in &solids {
                // shrink by 5 mm so a run touching a face is not a clash
                if let Some((t0, t1)) = o.clip(a, c, r - 0.005)
                    && hard.insert(o.id.as_str())
                {
                    let pos = p3(at(a, c, (t0 + t1) / 2.0));
                    clashes.push(Clash {
                        code: CLS_HARD.code,
                        element: run.id.clone(),
                        other: o.id.clone(),
                        system: run.system.clone(),
                        position: pos,
                        gap_mm: None,
                        required_mm: None,
                        message: format!("{} passes through {}", run.id, o.id),
                    });
                }
            }
            for o in &passable {
                if let Some((t0, t1)) = o.clip(a, c, 0.0) {
                    let pos = p3(at(a, c, (t0 + t1) / 2.0));
                    sleeves.push(Sleeve {
                        id: String::new(),
                        element: run.element.clone(),
                        system: run.system.clone(),
                        host_kind: o.kind,
                        host: o.id.clone(),
                        level: o.level.clone(),
                        position: pos,
                        axis: axis(a, c),
                        shape,
                        width_mm: w_mm,
                        height_mm: h_mm,
                    });
                }
            }
            // slabs
            for s in &b.slabs {
                let Some(lv) = b.levels.iter().find(|l| l.id == s.level) else {
                    continue;
                };
                let (z1, z0) = (lv.elevation + s.top, lv.elevation + s.top - s.thickness);
                let dz = c[2] - a[2];
                if dz.abs() < 1e-9 {
                    continue;
                }
                // Only legs that cross the whole thickness: a run ending in a slab
                // (a fitting set into the plinth) is not a penetration.
                if a[2].min(c[2]) > z0 + 0.01 || a[2].max(c[2]) < z1 - 0.01 {
                    continue;
                }
                let (ta, tb) = ((z0 - a[2]) / dz, (z1 - a[2]) / dz);
                let (lo, hi) = (ta.min(tb).max(0.0), ta.max(tb).min(1.0));
                if lo >= hi {
                    continue;
                }
                let pos = at(a, c, (lo + hi) / 2.0);
                let xy = [pos[0], pos[1]];
                if !inside(&s.outline, xy) {
                    continue;
                }
                let declared = s.holes.iter().any(|h| inside(h, xy))
                    || shafts
                        .iter()
                        .any(|(o, zl, zh)| pos[2] >= *zl && pos[2] <= *zh && inside(o, xy));
                sleeves.push(Sleeve {
                    id: String::new(),
                    element: run.element.clone(),
                    system: run.system.clone(),
                    host_kind: "slab",
                    host: s.id.clone(),
                    level: s.level.clone(),
                    position: p3(pos),
                    axis: axis(a, c),
                    shape,
                    width_mm: w_mm,
                    height_mm: h_mm,
                });
                if declared {
                    // Declared penetration: no clash, and no sleeve needed.
                    sleeves.pop();
                } else {
                    clashes.push(Clash {
                        code: CLS_SLAB.code,
                        element: run.id.clone(),
                        other: s.id.clone(),
                        system: run.system.clone(),
                        position: p3(pos),
                        gap_mm: None,
                        required_mm: None,
                        message: format!(
                            "{} passes through slab {} outside a shaft or declared hole",
                            run.id, s.id
                        ),
                    });
                }
            }
        }
    }

    // De-duplicate sleeves of one run and host closer than 0.3 m; number them.
    sleeves.sort_by(|a, c| {
        (a.host_kind, &a.host, &a.system, &a.element)
            .cmp(&(c.host_kind, &c.host, &c.system, &c.element))
            .then(a.position[0].total_cmp(&c.position[0]))
            .then(a.position[1].total_cmp(&c.position[1]))
            .then(a.position[2].total_cmp(&c.position[2]))
    });
    let mut kept: Vec<Sleeve> = Vec::new();
    for s in sleeves {
        let dup = kept
            .iter()
            .rev()
            .take_while(|k| k.host == s.host && k.element == s.element && k.system == s.system)
            .any(|k| {
                let d = sub(k.position, s.position);
                dot(d, d).sqrt() < 0.3
            });
        if !dup {
            kept.push(s);
        }
    }
    for (i, s) in kept.iter_mut().enumerate() {
        s.id = format!("SL{:03}", i + 1);
    }
    // One beam warning per run and beam (a sleeve needs approval).
    for s in kept
        .iter()
        .filter(|s| s.host_kind == "beam" || s.host_kind == "ground_beam")
    {
        clashes.push(Clash {
            code: CLS_BEAM.code,
            element: format!("{}:{}", s.system, s.element),
            other: s.host.clone(),
            system: s.system.clone(),
            position: s.position,
            gap_mm: None,
            required_mm: None,
            message: format!(
                "{} passes through {} {}: sleeve {} ({:.0} x {:.0} mm) needs the structural engineer's approval (RAK-197)",
                s.element, s.host_kind, s.host, s.id, s.width_mm, s.height_mm
            ),
        });
    }

    // ---- service to service ----
    struct Leg {
        run: usize,
        a: P3,
        b: P3,
    }
    let mut legs: Vec<Leg> = Vec::new();
    for (i, r) in runs.iter().enumerate() {
        for w in r.pts.windows(2) {
            legs.push(Leg {
                run: i,
                a: w[0],
                b: w[1],
            });
        }
    }
    let reach = clr_elec.max(clr_duct) + 0.35;
    let cell = |v: f64| (v / BUCKET).floor() as i64;
    let mut buckets: BTreeMap<(i64, i64, i64), Vec<usize>> = BTreeMap::new();
    for (li, l) in legs.iter().enumerate() {
        let rr = runs[l.run].section.radius() + reach / 2.0;
        let lo = [
            l.a[0].min(l.b[0]) - rr,
            l.a[1].min(l.b[1]) - rr,
            l.a[2].min(l.b[2]) - rr,
        ];
        let hi = [
            l.a[0].max(l.b[0]) + rr,
            l.a[1].max(l.b[1]) + rr,
            l.a[2].max(l.b[2]) + rr,
        ];
        for x in cell(lo[0])..=cell(hi[0]) {
            for y in cell(lo[1])..=cell(hi[1]) {
                for z in cell(lo[2])..=cell(hi[2]) {
                    buckets.entry((x, y, z)).or_default().push(li);
                }
            }
        }
    }
    let mut pairs: BTreeSet<(usize, usize)> = BTreeSet::new();
    for list in buckets.values() {
        for (i, &p) in list.iter().enumerate() {
            for &q in &list[i + 1..] {
                if legs[p].run != legs[q].run {
                    pairs.insert((p.min(q), p.max(q)));
                }
            }
        }
    }
    // worst gap per run pair
    let mut best: BTreeMap<(usize, usize), (f64, f64, P3)> = BTreeMap::new();
    for (p, q) in pairs {
        let (la, lb) = (&legs[p], &legs[q]);
        let (ra, rb) = (&runs[la.run], &runs[lb.run]);
        // Same system, and electrical runs among themselves (power, data and fire cables
        // share trays and conduit banks; ELV segregation is not checked here).
        if ra.system == rb.system
            || (ra.class == Class::Electrical && rb.class == Class::Electrical)
        {
            continue;
        }
        if ra.ends.intersection(&rb.ends).next().is_some() {
            continue;
        }
        let (d, pos) = seg_dist(la.a, la.b, lb.a, lb.b);
        let gap = d - ra.section.radius() - rb.section.radius();
        let base = if ra.duct || rb.duct {
            clr_duct
        } else {
            clr_pipe
        };
        let (da, db) = (sub(la.b, la.a), sub(lb.b, lb.a));
        let (na, nb) = (dot(da, da).sqrt(), dot(db, db).sqrt());
        let parallel = na > 1e-9 && nb > 1e-9 && (dot(da, db) / (na * nb)).abs() > 0.95;
        let elec_water = matches!(
            (ra.class, rb.class),
            (Class::Electrical, Class::Water) | (Class::Water, Class::Electrical)
        );
        let need = if elec_water && parallel {
            clr_elec
        } else {
            base
        };
        if gap < need {
            let e = best.entry((la.run, lb.run)).or_insert((gap, need, pos));
            if gap < e.0 {
                *e = (gap, need, pos);
            }
        }
    }
    for ((i, j), (gap, need, pos)) in best {
        let (a, c) = (&runs[i], &runs[j]);
        let (code, text) = if gap < 0.0 {
            (CLS_SERVICE.code, "clashes with")
        } else {
            (CLS_CLEARANCE.code, "is too close to")
        };
        clashes.push(Clash {
            code,
            element: a.id.clone(),
            other: c.id.clone(),
            system: a.system.clone(),
            position: p3(pos),
            gap_mm: Some((gap * 1e6).round() / 1e3 + 0.0),
            required_mm: Some((need * 1000.0).round()),
            message: format!(
                "{} {} {}: gap {:.0} mm, needs {:.0} mm",
                a.id,
                text,
                c.id,
                gap * 1000.0,
                need * 1000.0
            ),
        });
    }
    clashes.sort_by(|a, c| (a.code, &a.element, &a.other).cmp(&(c.code, &c.element, &c.other)));
    ClashReport {
        status: PRELIMINARY,
        note: NOT_FOR_CONSTRUCTION,
        basis: vec![
            format!("clearance between services: pipes {:.0} mm, ducts {:.0} mm (practice)", clr_pipe * 1000.0, clr_duct * 1000.0),
            format!("electrical to water, parallel runs: {:.0} mm (practice)", clr_elec * 1000.0),
            format!("sleeve size: outside size + {margin_mm:.0} mm, rounded up to 10 mm (practice)"),
            "pipe outside diameter taken as 1.1 x nominal; cables in 25 mm (to 16 mm2) or 40 mm conduit; unsized pipes 32 mm, ducts 300 x 200 mm (practice)".into(),
            "pipes through structure only through approved preformed openings with flexible joints (RAK-197, unverified)".into(),
        ],
        runs: runs.len(),
        clashes,
        sleeves: kept,
    }
}
