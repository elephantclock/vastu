//! Drainage, vents and rainwater.
//!
//! Implemented here: which fixtures discharge to drainage and which need a vent, soil
//! versus waste falls (rule pack `services.fall_soil` and `services.fall_waste`), and the
//! invert of inspection chambers. The router runs ground-floor drainage below the slab to the
//! chambers and upper-floor drainage in the ceiling void below to the stacks in the shafts.
//!
//! Sizing and checks (w22), preliminary, from `drainage.*` rule-pack values (practice unless
//! a row cites RAK-192 to RAK-194, RAK-188):
//!
//! - **Loading.** Each fixture has loading units (`drainage.lu.*`, Vastu's own scale). The
//!   design flow below a pipe is `Q = K * sqrt(sum LU)` (`drainage.k_flow`).
//! - **Size.** Horizontal pipes: smallest of 40, 50, 75, 100, 150 mm whose half-bore
//!   Manning capacity (`drainage.manning_n`) at the soil or waste fall carries `Q`; a pipe that
//!   carries a WC is at least `drainage.soil_min_mm` and stacks are at least that too. Stacks:
//!   capacity `drainage.stack_k * d^(8/3)`. Sizes never shrink downstream. Vents: at least
//!   50 mm branch and 75 mm stack (RAK-192). Rainwater: roof area * `drainage.rain_mm_per_h`
//!   (at least 75 mm). Condensate: 0.5 L/h per kW cooling, at least 20 mm.
//! - **Checks.** RAK-193 (ground floor never drains through the foot of an upper stack),
//!   RAK-194 (inspection chambers at changes of direction and junctions of the buried
//!   external drain, at most `services.ic_spacing_max` apart; interior runs need rodding
//!   points, not modelled), soil fall, RAK-192 vent termination, RAK-188 (rainwater not to the
//!   sewer, condensate through a trap), chamber cover and invert levels.
//!
//! Gaps: no cleanouts under floors (RAK-194, 10 m), no vent-to-stack relief sizing, no
//! pumped drainage, no grease trap.

use vastu_bim::{Building, EquipmentKind, FixtureKind};

/// Whether a fixture discharges to drainage (shattafs discharge through the WC).
pub fn discharges(kind: &FixtureKind) -> bool {
    match kind {
        FixtureKind::Shattaf => false,
        FixtureKind::Other(name) => {
            name.contains("sink") || name.contains("basin") || name.contains("drain")
        }
        _ => true,
    }
}

/// Soil fixtures: runs carrying them use the soil fall.
pub fn is_soil(kind: &FixtureKind) -> bool {
    matches!(kind, FixtureKind::Wc)
}

/// Fixtures that get a branch vent (practice: WCs; other traps are vented by the stack).
pub fn needs_vent(kind: &FixtureKind) -> bool {
    matches!(kind, FixtureKind::Wc)
}

/// Equipment on the drainage network: inspection chambers and manholes.
pub fn is_chamber(kind: &EquipmentKind) -> bool {
    matches!(
        kind,
        EquipmentKind::InspectionChamber { .. } | EquipmentKind::Manhole
    )
}

/// Invert level of a chamber: cover at the lowest level's elevation (finished ground) minus
/// its depth. Manholes without a depth use 0.9 m (practice).
pub fn invert(b: &Building, kind: &EquipmentKind) -> Option<f64> {
    let depth = match kind {
        EquipmentKind::InspectionChamber { depth_m } => *depth_m,
        EquipmentKind::Manhole => 0.9,
        _ => return None,
    };
    let ground = b
        .levels
        .iter()
        .map(|l| l.elevation)
        .fold(f64::INFINITY, f64::min);
    Some(if ground.is_finite() { ground } else { 0.0 } - depth)
}

// ---------------------------------------------------------------------------------------
// Sizing and checks (w22 plumbing and drainage)
// ---------------------------------------------------------------------------------------

use crate::checks::polyline;
use crate::plumbing::{Analysis, is_source};
use crate::plumbing_net::Net;
use crate::space::inside;
use crate::{Finding, min_fall};
use std::collections::{BTreeMap, BTreeSet};
use vastu_bim::{NodeKind, P3, RulePack, SegmentSize, System, SystemKind};
use vastu_core::{
    DRN_CHAMBER, DRN_CONDENSATE, DRN_COVER, DRN_FALL, DRN_RAIN_TO_SEWER, DRN_SIZE, DRN_STACK_TIE,
    DRN_VENT,
};

/// Drain sizes tried in order, mm (practice).
pub const DRAIN_SIZES: [f64; 5] = [40.0, 50.0, 75.0, 100.0, 150.0];
/// Rainwater pipe sizes, mm (practice).
pub const RAIN_SIZES: [f64; 3] = [75.0, 100.0, 150.0];
/// Condensate pipe sizes, mm (practice).
pub const COND_SIZES: [f64; 4] = [20.0, 25.0, 32.0, 40.0];
/// Condensate produced per kW of cooling, L/h (practice).
pub const CONDENSATE_L_PER_H_KW: f64 = 0.5;
/// Distance within which an inspection chamber counts as being at a bend or junction, m:
/// the chamber sits on a short rodding branch off the run, clear of footings (the structural
/// design keeps chambers 0.9 m from pads, and drains often squeeze between pads).
const AT_CHAMBER: f64 = 3.5;
/// Legs shorter than this (chamber stubs, elbows at fixtures) are not fall-checked, m.
const STUB: f64 = 0.25;

fn lu_key(kind: &FixtureKind) -> &'static str {
    match kind {
        FixtureKind::Wc => "wc",
        FixtureKind::Basin => "basin",
        FixtureKind::Shower => "shower",
        FixtureKind::Bathtub => "bathtub",
        FixtureKind::Bidet => "bidet",
        FixtureKind::Shattaf => "other",
        FixtureKind::KitchenSink => "kitchen_sink",
        FixtureKind::Dishwasher => "dishwasher",
        FixtureKind::WashingMachine => "washing_machine",
        FixtureKind::FloorDrain => "floor_drain",
        FixtureKind::Ablution => "ablution",
        FixtureKind::Other(_) => "other",
    }
}

/// Loading units of a fixture (rule pack `drainage.lu.*`).
pub fn loading_units(kind: &FixtureKind, pack: &RulePack) -> f64 {
    if matches!(kind, FixtureKind::Shattaf) {
        return 0.0;
    }
    let default = match lu_key(kind) {
        "wc" => 4.0,
        "shower" | "dishwasher" | "other" => 2.0,
        "bathtub" | "kitchen_sink" | "washing_machine" => 3.0,
        _ => 1.0,
    };
    pack.value_or(&format!("drainage.lu.{}", lu_key(kind)), default)
}

fn min_branch(kind: &FixtureKind, pack: &RulePack) -> f64 {
    match kind {
        FixtureKind::Wc => pack.value_or("drainage.soil_min_mm", 100.0),
        FixtureKind::Basin | FixtureKind::Bidet => 40.0,
        _ => 50.0,
    }
}

fn is_vertical(pts: &[P3]) -> bool {
    let (a, b) = (pts[0], pts[pts.len() - 1]);
    (b[2] - a[2]).abs() > 0.3 && ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt() < 0.3
}

/// Half-bore Manning capacity of a round pipe of `d_mm` at fall `s`, L/s.
fn half_bore_lps(d_mm: f64, s: f64, n: f64) -> f64 {
    let d = d_mm / 1000.0;
    let full =
        (std::f64::consts::PI / 4.0 * d * d) * vastu_math::powf(d / 4.0, 2.0 / 3.0) * s.sqrt() / n;
    full * 1000.0 / 2.0
}

fn stack_lps(d_mm: f64, k: f64) -> f64 {
    k * vastu_math::powf(d_mm / 1000.0, 8.0 / 3.0) * 1000.0
}

fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0 + 0.0
}

fn area(poly: &[[f64; 2]]) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| poly[i][0] * poly[(i + 1) % n][1] - poly[(i + 1) % n][0] * poly[i][1])
        .sum::<f64>()
        .abs()
        / 2.0
}

/// Roof area drained by each roof outlet, m2: the outline that holds it, shared equally by
/// the outlets on it; outlets on no roof share the total.
fn outlet_areas(b: &Building, outlets: &[(String, P3)]) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    let total: f64 = b.roofs.iter().map(|r| area(&r.outline)).sum();
    let roof_of = |p: P3| {
        b.roofs
            .iter()
            .position(|r| inside(&r.outline, [p[0], p[1]]))
    };
    for (id, p) in outlets {
        let a = match roof_of(*p) {
            Some(k) => {
                let n = outlets
                    .iter()
                    .filter(|(_, q)| roof_of(*q) == Some(k))
                    .count();
                area(&b.roofs[k].outline) / n as f64
            }
            None => total / outlets.len() as f64,
        };
        out.insert(id.clone(), a);
    }
    out
}

fn size_of(list: &[f64], min: f64, ok: impl Fn(f64) -> bool) -> f64 {
    list.iter()
        .copied()
        .find(|&n| n >= min && ok(n))
        .unwrap_or(list[list.len() - 1])
}

/// Size drainage, vent, rainwater and condensate systems among `systems` and run the
/// drainage checks. Pure: depends only on the inputs.
pub fn analyse(b: &Building, systems: &[System], pack: &RulePack) -> Analysis {
    let mut out = Analysis::default();
    let k_flow = pack.value_or("drainage.k_flow", 0.5);
    let n_man = pack.value_or("drainage.manning_n", 0.011);
    let k_stack = pack.value_or("drainage.stack_k", 1.857);
    let rain = pack.value_or("drainage.rain_mm_per_h", 100.0);
    let (vent_b, vent_s) = (
        pack.value_or("drainage.vent_branch_min", 50.0),
        pack.value_or("drainage.vent_stack_min", 75.0),
    );
    let soil_min = pack.value_or("drainage.soil_min_mm", 100.0);
    let fixture = |id: &str| b.fixtures.iter().find(|f| f.id == id);
    let elev = |level: &str| {
        b.levels
            .iter()
            .find(|l| l.id == level)
            .map_or(0.0, |l| l.elevation)
    };
    let ground_z = b
        .levels
        .iter()
        .map(|l| l.elevation)
        .fold(f64::INFINITY, f64::min);
    let ground_z = if ground_z.is_finite() { ground_z } else { 0.0 };
    let chambers: Vec<(&str, [f64; 2], &str)> = b
        .equipment
        .iter()
        .filter(|e| is_chamber(&e.kind))
        .map(|e| {
            (
                e.id.as_str(),
                [e.position[0], e.position[1]],
                e.level.as_str(),
            )
        })
        .collect();
    let near_chamber = |p: P3| {
        chambers
            .iter()
            .any(|(_, c, _)| ((c[0] - p[0]).powi(2) + (c[1] - p[1]).powi(2)).sqrt() <= AT_CHAMBER)
    };
    let external =
        |p: P3| p[2] < ground_z && !b.rooms.iter().any(|r| inside(&r.boundary, [p[0], p[1]]));
    // Elements on the foul drainage network (for RAK-188).
    let mut foul: BTreeSet<&str> = BTreeSet::new();
    for s in systems.iter().filter(|s| s.kind == SystemKind::Drainage) {
        for n in &s.nodes {
            if let NodeKind::Source { element } | NodeKind::Terminal { element } = &n.kind {
                foul.insert(element);
            }
        }
    }
    let ic_max = pack.value_or("services.ic_spacing_max", 15.0);
    for s in systems {
        let net = Net::new(s);
        let below = net.below();
        let nseg = s.segments.len();
        let mut sizes = vec![0.0f64; nseg];
        let mut lus = vec![0.0f64; nseg];
        let mut flows = vec![0.0f64; nseg];
        let mut soil = vec![false; nseg];
        let outlets: Vec<(String, P3)> = s
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                NodeKind::Terminal { element } => Some((element.clone(), n.position)),
                _ => None,
            })
            .collect();
        let areas = outlet_areas(b, &outlets);
        for (k, g) in s.segments.iter().enumerate() {
            let pts = polyline(s, g).unwrap_or_default();
            let vertical = pts.len() >= 2 && is_vertical(&pts);
            let ids = &below[k];
            soil[k] = ids
                .iter()
                .any(|id| fixture(id).is_some_and(|f| is_soil(&f.kind)));
            let (q, min, list): (f64, f64, &[f64]) = match s.kind {
                SystemKind::Drainage => {
                    let lu: f64 = ids
                        .iter()
                        .filter_map(|id| fixture(id))
                        .map(|f| loading_units(&f.kind, pack))
                        .sum();
                    lus[k] = lu;
                    let min = ids
                        .iter()
                        .filter_map(|id| fixture(id))
                        .map(|f| min_branch(&f.kind, pack))
                        .fold(DRAIN_SIZES[0], f64::max);
                    let min = if vertical { min.max(soil_min) } else { min };
                    (k_flow * lu.sqrt(), min, &DRAIN_SIZES[..])
                }
                SystemKind::Vent => (
                    0.0,
                    if vertical { vent_s } else { vent_b },
                    &DRAIN_SIZES[..],
                ),
                SystemKind::Rainwater => (
                    ids.iter()
                        .map(|id| areas.get(*id).copied().unwrap_or(0.0) * rain / 3600.0)
                        .sum(),
                    RAIN_SIZES[0],
                    &RAIN_SIZES[..],
                ),
                SystemKind::Condensate => (
                    ids.iter()
                        .filter_map(|id| {
                            b.equipment.iter().find_map(|e| match &e.kind {
                                EquipmentKind::AcIndoor { cooling_kw } if e.id == *id => {
                                    Some(*cooling_kw)
                                }
                                _ => None,
                            })
                        })
                        .sum::<f64>()
                        * CONDENSATE_L_PER_H_KW
                        / 3600.0,
                    COND_SIZES[0],
                    &COND_SIZES[..],
                ),
                _ => continue,
            };
            flows[k] = q;
            let fall = min_fall(s.kind, soil[k], pack).unwrap_or(0.01);
            sizes[k] = size_of(list, min, |n| {
                if vertical {
                    stack_lps(n, k_stack) >= q
                } else {
                    half_bore_lps(n, fall, n_man) >= q
                }
            });
        }
        if !matches!(
            s.kind,
            SystemKind::Drainage
                | SystemKind::Vent
                | SystemKind::Rainwater
                | SystemKind::Condensate
        ) {
            continue;
        }
        // Sizes never shrink downstream (towards the outlet).
        fn grow(net: &Net, sizes: &mut [f64], k: usize) {
            let to = net.to(k);
            for &c in &net.children[to].clone() {
                grow(net, sizes, c);
                sizes[k] = sizes[k].max(sizes[c]);
            }
        }
        for n in 0..s.nodes.len() {
            if net.parent_seg[n].is_none() {
                for &k in &net.children[n].clone() {
                    grow(&net, &mut sizes, k);
                }
            }
        }
        let mut by_size: BTreeMap<u32, f64> = BTreeMap::new();
        for (k, g) in s.segments.iter().enumerate() {
            out.sizes.insert((s.id.clone(), g.id.clone()), sizes[k]);
            *by_size.entry(sizes[k] as u32).or_default() += net.len[k];
            if let Some(SegmentSize::Pipe { nominal_mm }) = g.size
                && nominal_mm + 1e-9 < sizes[k]
            {
                out.findings.push(Finding::new(
                    &DRN_SIZE,
                    &s.id,
                    &g.id,
                    format!(
                        "segment {} of {} is {nominal_mm:.0} mm; the practice minimum is {:.0} mm",
                        g.id, s.id, sizes[k]
                    ),
                ));
            }
        }
        let mut entry = serde_json::json!({
            "system": s.id,
            "kind": s.kind,
            "segments": nseg,
            "length_by_nominal_mm": by_size.iter().map(|(k, v)| (k.to_string(), r3(*v))).collect::<BTreeMap<_, _>>(),
            "design_flow_lps": r3(
                (0..nseg).filter(|&k| is_source(&s.nodes[net.from(k)].kind)).map(|k| flows[k]).sum::<f64>()
            ),
        });
        if s.kind == SystemKind::Drainage {
            entry["loading_units"] = r3((0..nseg)
                .filter(|&k| is_source(&s.nodes[net.from(k)].kind))
                .map(|k| lus[k])
                .sum::<f64>())
            .into();
            // Soil falls.
            let fall = min_fall(s.kind, true, pack).unwrap_or(1.0 / 60.0);
            for (k, g) in s.segments.iter().enumerate() {
                if !soil[k] {
                    continue;
                }
                let Some(pts) = polyline(s, g) else { continue };
                let worst = pts
                    .windows(2)
                    .filter_map(|w| {
                        let l = ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt();
                        let dz = w[1][2] - w[0][2];
                        (l > STUB && dz.abs() < l).then_some(dz / l)
                    })
                    .fold(f64::INFINITY, f64::min);
                if worst < fall - 1e-6 {
                    out.findings.push(Finding::new(
                        &DRN_FALL,
                        &s.id,
                        &g.id,
                        format!(
                            "soil segment {} of {} falls at {:.4}; the soil fall is {:.4}",
                            g.id, s.id, worst, fall
                        ),
                    ));
                }
            }
            // RAK-193: a ground-floor fixture must not drain through a stack's foot.
            let lowest = outlets
                .iter()
                .filter(|(id, _)| fixture(id).is_some())
                .map(|(_, p)| p[2])
                .fold(f64::INFINITY, f64::min);
            for (n, node) in s.nodes.iter().enumerate() {
                let NodeKind::Terminal { element } = &node.kind else {
                    continue;
                };
                if fixture(element).is_none() || node.position[2] > lowest + 2.0 {
                    continue;
                }
                let via = net.path(n).iter().find_map(|&k| {
                    let from = net.from(k);
                    matches!(s.nodes[from].kind, NodeKind::Riser { .. })
                        .then(|| s.nodes[from].id.clone())
                });
                if let Some(r) = via {
                    out.findings.push(Finding::new(
                        &DRN_STACK_TIE,
                        &s.id,
                        element,
                        format!("ground-floor {element} drains through riser {r}; route it to an inspection chamber separately (RAK-193)"),
                    ));
                }
            }
            // RAK-194: chambers at bends and junctions of the buried external drain, and at
            // most ic_max apart.
            let mut seen: BTreeSet<(i64, i64, u8)> = BTreeSet::new();
            let mut proposals: Vec<serde_json::Value> = Vec::new();
            let mut propose = |at: P3, why: &str, sid: &str, out: &mut Analysis| {
                let key = (
                    (at[0] * 4.0).round() as i64,
                    (at[1] * 4.0).round() as i64,
                    0,
                );
                if !seen.insert(key) {
                    return;
                }
                proposals.push(serde_json::json!({"x": r3(at[0]), "y": r3(at[1]), "reason": why}));
                out.findings.push(Finding::new(
                    &DRN_CHAMBER,
                    sid,
                    &format!("({:.2}, {:.2})", at[0], at[1]),
                    format!(
                        "add an inspection chamber at ({:.2}, {:.2}): {why} (RAK-194)",
                        at[0], at[1]
                    ),
                ));
            };
            let mut stack: Vec<(usize, f64)> = (0..s.nodes.len())
                .filter(|&n| net.parent_seg[n].is_none())
                .flat_map(|n| {
                    net.children[n]
                        .iter()
                        .map(|&k| (k, 0.0))
                        .collect::<Vec<_>>()
                })
                .collect();
            stack.reverse();
            while let Some((k, mut d)) = stack.pop() {
                let g = &s.segments[k];
                let Some(pts) = polyline(s, g) else { continue };
                for i in 1..pts.len() {
                    let (a, c) = (pts[i - 1], pts[i]);
                    let l = ((c[0] - a[0]).powi(2) + (c[1] - a[1]).powi(2)).sqrt();
                    let mid = [
                        (a[0] + c[0]) / 2.0,
                        (a[1] + c[1]) / 2.0,
                        (a[2] + c[2]) / 2.0,
                    ];
                    if external(mid) {
                        let before = d;
                        d += l;
                        if d > ic_max {
                            let at = if before >= 1.0 {
                                a
                            } else {
                                let t = (ic_max - before) / l.max(1e-9);
                                [a[0] + (c[0] - a[0]) * t, a[1] + (c[1] - a[1]) * t, a[2]]
                            };
                            propose(
                                at,
                                &format!("{ic_max:.0} m between chambers exceeded"),
                                &s.id,
                                &mut out,
                            );
                            d = if before >= 1.0 {
                                l
                            } else {
                                l * (1.0 - (ic_max - before) / l.max(1e-9))
                            };
                        }
                    }
                    let last = i == pts.len() - 1;
                    let node = &s.nodes[net.to(k)];
                    let junction = last
                        && matches!(node.kind, NodeKind::Junction)
                        && net.children[net.to(k)].len() >= 2;
                    let bend = !last && {
                        let n = pts[i + 1];
                        let (u, v) = ([c[0] - a[0], c[1] - a[1]], [n[0] - c[0], n[1] - c[1]]);
                        (u[0] * v[1] - u[1] * v[0]).abs() > 1e-6
                    };
                    if (junction || bend) && external(c) {
                        if near_chamber(c) {
                            d = 0.0;
                        } else {
                            propose(
                                c,
                                if junction {
                                    "junction without a chamber"
                                } else {
                                    "change of direction without a chamber"
                                },
                                &s.id,
                                &mut out,
                            );
                            d = 0.0;
                        }
                    }
                }
                for &c in net.children[net.to(k)].iter().rev() {
                    stack.push((c, d));
                }
            }
            entry["missing_chambers"] = proposals.into();
            // Chamber cover and invert levels.
            let cover_min = pack.value_or("services.drain_cover_min", 0.3);
            let mut table = Vec::new();
            for (n, node) in s.nodes.iter().enumerate() {
                let (NodeKind::Source { element } | NodeKind::Terminal { element }) = &node.kind
                else {
                    continue;
                };
                let Some(e) = b
                    .equipment
                    .iter()
                    .find(|e| &e.id == element && is_chamber(&e.kind))
                else {
                    continue;
                };
                let cover = elev(&e.level);
                let invert = node.position[2];
                let pipe = net.children[n]
                    .iter()
                    .copied()
                    .chain(net.parent_seg[n])
                    .map(|k| sizes[k])
                    .fold(0.0, f64::max);
                let depth = cover - invert;
                if depth + 0.01 < cover_min {
                    out.findings.push(Finding::new(
                        &DRN_COVER,
                        &s.id,
                        element,
                        format!(
                            "{element} is {depth:.2} m from cover to invert; the least is {cover_min:.2} m"
                        ),
                    ));
                }
                table.push(serde_json::json!({
                    "id": element, "x": r3(node.position[0]), "y": r3(node.position[1]),
                    "cover_level_m": r3(cover), "invert_level_m": r3(invert),
                    "depth_m": r3(depth), "pipe_mm": pipe, "outlet": is_source(&node.kind),
                }));
            }
            entry["chambers"] = table.into();
        }
        if s.kind == SystemKind::Rainwater {
            entry["roof_area_m2"] = r3(areas.values().sum::<f64>()).into();
            entry["rain_mm_per_h"] = rain.into();
            for n in &s.nodes {
                if let NodeKind::Source { element } = &n.kind
                    && (foul.contains(element.as_str())
                        || b.equipment
                            .iter()
                            .any(|e| &e.id == element && is_chamber(&e.kind)))
                {
                    out.findings.push(Finding::new(
                        &DRN_RAIN_TO_SEWER,
                        &s.id,
                        element,
                        format!("rainwater system {} discharges to {element} on the foul drainage network (RAK-188)", s.id),
                    ));
                }
            }
        }
        if s.kind == SystemKind::Condensate {
            for n in &s.nodes {
                let NodeKind::Source { element } = &n.kind else {
                    continue;
                };
                let trapped = fixture(element).is_some_and(|f| discharges(&f.kind))
                    && foul.contains(element.as_str());
                if !trapped {
                    out.findings.push(Finding::new(
                        &DRN_CONDENSATE,
                        &s.id,
                        element,
                        format!("condensate of {} leaves through {element}, which is not a trapped fixture on the drainage network (RAK-188)", s.id),
                    ));
                }
            }
        }
        if s.kind == SystemKind::Vent {
            let above = pack.value_or("drainage.vent_above_m", 1.0);
            let away = pack.value_or("drainage.vent_away_m", 2.0);
            let mut table = Vec::new();
            for n in &s.nodes {
                let NodeKind::Source { element } = &n.kind else {
                    continue;
                };
                let Some(e) = b.equipment.iter().find(|e| &e.id == element) else {
                    continue;
                };
                let z = elev(&e.level) + e.position[2];
                let mut worst: Option<(f64, String)> = None;
                let mut check = |id: &str, wall: &str, off: f64, w: f64, head: f64| {
                    let Some(wl) = b.walls.iter().find(|x| x.id == wall) else {
                        return;
                    };
                    let len = wl.length().max(1e-9);
                    let t = (off + w / 2.0) / len;
                    let p = [
                        wl.start[0] + (wl.end[0] - wl.start[0]) * t,
                        wl.start[1] + (wl.end[1] - wl.start[1]) * t,
                    ];
                    let dist =
                        ((p[0] - e.position[0]).powi(2) + (p[1] - e.position[1]).powi(2)).sqrt();
                    if dist <= away {
                        let abs = elev(&wl.level) + head;
                        if worst.as_ref().is_none_or(|(h, _)| abs > *h) {
                            worst = Some((abs, id.to_string()));
                        }
                    }
                };
                for w in &b.windows {
                    check(&w.id, &w.wall, w.offset, w.width, w.sill + w.height);
                }
                for d in &b.doors {
                    check(&d.id, &d.wall, d.offset, d.width, d.height);
                }
                if let Some((h, id)) = &worst
                    && z < h + above
                {
                    out.findings.push(Finding::new(
                        &DRN_VENT,
                        &s.id,
                        element,
                        format!(
                            "{element} ends {:.2} m above opening {id}; at least {above:.1} m is needed within {away:.0} m (RAK-192)",
                            z - h
                        ),
                    ));
                }
                table.push(serde_json::json!({
                    "id": element, "terminal_level_m": r3(z),
                    "highest_opening_within_m": worst.as_ref().map(|(h, id)| serde_json::json!({"opening": id, "head_level_m": r3(*h)})),
                }));
            }
            entry["terminations"] = table.into();
        }
        out.report.push(entry);
    }
    out
}
