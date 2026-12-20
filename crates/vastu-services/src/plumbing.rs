//! Plumbing: cold and hot water supply.
//!
//! Implemented here: which fixtures and equipment take cold and hot water, and the practice
//! height of their supply connection. The router builds one tree per source (tank or heater).
//!
//! Sizing (w22), all preliminary and all `practice` values from the rule pack
//! (`plumbing.*` in `rules/generic.toml`); nothing is copied from a code table:
//!
//! - **Demand.** Each outlet has a design flow (VILLA-SPEC 5.5 values where it has them).
//!   A mixer outlet draws `plumbing.hot_fraction` of its flow from the hot line and the rest
//!   from the cold line. A heater's cold feed carries the hot flow of the outlets it serves.
//!   Roof tanks fill at litres / `plumbing.transfer_fill_h`.
//! - **Simultaneity.** For `n` outlets below a pipe the design flow is
//!   `max(largest outlet, sum of flows / sqrt(n))` (square-root rule); tank fills add
//!   undiversified.
//! - **Size.** The smallest nominal PP-R size of 20, 25, 32, 40, 50, 63 mm whose velocity
//!   (flow / bore area, bore from SDR 6: `d * (1 - 2/6)`) is at most `plumbing.velocity_branch`
//!   (up to `plumbing.main_outlets` outlets) or `plumbing.velocity_main`.
//! - **Gradient.** The size also keeps the friction gradient at or below
//!   `plumbing.max_gradient` (m of head per m of pipe).
//! - **Head.** Friction by Hazen-Williams (`plumbing.hw_c`) plus a fitting allowance. The head
//!   at an outlet is the static head from the tank outlet minus friction. A pump duty is
//!   `9.81 * Q * H / efficiency`.
//! - **Hot dead leg.** Pipe length from the heater to the outlet against
//!   `plumbing.dead_leg_max_m` (no circulation loop is modelled).

use crate::Finding;
use crate::plumbing_net::Net;
use std::collections::BTreeMap;
use vastu_bim::{
    Building, EquipmentKind, FixtureKind, NodeKind, RulePack, SegmentSize, System, SystemKind,
};
use vastu_core::{PLB_DEAD_LEG, PLB_PRESSURE, PLB_PUMP, PLB_VELOCITY};

/// Nominal PP-R sizes tried in order, mm (practice).
pub const PPR_SIZES: [f64; 6] = [20.0, 25.0, 32.0, 40.0, 50.0, 63.0];

fn sink(name: &str) -> bool {
    name.contains("sink") || name.contains("basin") || name.contains("tap")
}

/// Whether a fixture takes cold water.
pub fn takes_cold(kind: &FixtureKind) -> bool {
    match kind {
        FixtureKind::FloorDrain => false,
        FixtureKind::Other(name) => sink(name),
        _ => true,
    }
}

/// Whether a fixture takes hot water (mixer outlets; WCs, shattafs and machines do not).
pub fn takes_hot(kind: &FixtureKind) -> bool {
    match kind {
        FixtureKind::Basin
        | FixtureKind::Shower
        | FixtureKind::Bathtub
        | FixtureKind::Bidet
        | FixtureKind::KitchenSink
        | FixtureKind::Ablution => true,
        FixtureKind::Other(name) => sink(name),
        _ => false,
    }
}

/// Equipment fed with cold water: heaters (cold feed) and, when listed, tanks.
pub fn equipment_takes_cold(kind: &EquipmentKind) -> bool {
    matches!(
        kind,
        EquipmentKind::WaterHeater { .. } | EquipmentKind::SolarWaterHeater { .. }
    )
}

/// Supply connection height above the floor, metres (practice).
pub fn supply_height(kind: &FixtureKind) -> f64 {
    match kind {
        FixtureKind::Wc | FixtureKind::Shattaf => 0.2,
        FixtureKind::Shower => 1.0,
        FixtureKind::Bathtub => 0.6,
        FixtureKind::Dishwasher => 0.3,
        FixtureKind::WashingMachine => 0.8,
        _ => 0.55,
    }
}

/// Bore of a PP-R pipe of nominal outside diameter `nominal_mm`, metres (SDR 6).
pub fn ppr_bore_m(nominal_mm: f64) -> f64 {
    nominal_mm * (1.0 - 2.0 / 6.0) / 1000.0
}

fn flow_key(kind: &FixtureKind) -> &'static str {
    match kind {
        FixtureKind::Wc => "wc",
        FixtureKind::Basin => "basin",
        FixtureKind::Shower => "shower",
        FixtureKind::Bathtub => "bathtub",
        FixtureKind::Bidet => "bidet",
        FixtureKind::Shattaf => "shattaf",
        FixtureKind::KitchenSink => "kitchen_sink",
        FixtureKind::Dishwasher => "dishwasher",
        FixtureKind::WashingMachine => "washing_machine",
        FixtureKind::FloorDrain => "other",
        FixtureKind::Ablution => "ablution",
        FixtureKind::Other(_) => "other",
    }
}

/// Design flow of one outlet, L/s.
pub fn outlet_flow(kind: &FixtureKind, pack: &RulePack) -> f64 {
    let default = match flow_key(kind) {
        "shower" | "washing_machine" => 8.0,
        "bathtub" => 12.0,
        "dishwasher" => 4.0,
        _ => 6.0,
    };
    pack.value_or(&format!("plumbing.flow.{}", flow_key(kind)), default) / 60.0
}

struct Load {
    flow: f64,
    /// A tank fill: no diversity.
    tank: bool,
}

/// Result of [`analyse`]: pipe sizes by (system, segment), findings and a report block.
#[derive(Debug, Default)]
pub struct Analysis {
    pub sizes: BTreeMap<(String, String), f64>,
    pub findings: Vec<Finding>,
    pub report: Vec<serde_json::Value>,
}

fn design_flow(loads: &[&Load]) -> f64 {
    let tank: f64 = loads.iter().filter(|l| l.tank).map(|l| l.flow).sum();
    let rest: Vec<f64> = loads.iter().filter(|l| !l.tank).map(|l| l.flow).collect();
    if rest.is_empty() {
        return tank;
    }
    let sum: f64 = rest.iter().sum();
    let max = rest.iter().copied().fold(0.0, f64::max);
    tank + max.max(sum / (rest.len() as f64).sqrt())
}

fn velocity(q_lps: f64, nominal: f64) -> f64 {
    let d = ppr_bore_m(nominal);
    q_lps / 1000.0 / (std::f64::consts::PI / 4.0 * d * d)
}

/// Hazen-Williams head loss, metres, for `q` L/s in `nominal` mm over `len` m.
fn friction(q: f64, nominal: f64, len: f64, c: f64) -> f64 {
    if q <= 0.0 {
        return 0.0;
    }
    let (qm, d) = (q / 1000.0, ppr_bore_m(nominal));
    10.67 * len * vastu_math::powf(qm, 1.852)
        / (vastu_math::powf(c, 1.852) * vastu_math::powf(d, 4.87))
}

fn pump_kw(q_lps: f64, head_m: f64, eff: f64) -> f64 {
    9.81 * q_lps / 1000.0 * head_m / eff
}

fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0 + 0.0
}

fn installed(b: &Building, word: &str) -> Option<(String, f64)> {
    b.equipment.iter().find_map(|e| match &e.kind {
        EquipmentKind::Pump { kw } if e.id.contains(word) => Some((e.id.clone(), *kw)),
        _ => None,
    })
}

/// Size the cold and hot water systems among `systems` (of building `b`) and check heads,
/// pumps and hot dead legs. Pure: the result depends only on the inputs.
pub fn analyse(b: &Building, systems: &[System], pack: &RulePack) -> Analysis {
    let mut out = Analysis::default();
    let hf = pack.value_or("plumbing.hot_fraction", 0.5);
    let fill_s = pack.value_or("plumbing.transfer_fill_h", 1.5) * 3600.0;
    let (v_branch, v_main) = (
        pack.value_or("plumbing.velocity_branch", 1.5),
        pack.value_or("plumbing.velocity_main", 2.0),
    );
    let main_n = pack.value_or("plumbing.main_outlets", 8.0) as usize;
    let c = pack.value_or("plumbing.hw_c", 140.0);
    let allow = 1.0 + pack.value_or("plumbing.fitting_allowance", 0.3);
    let eff = pack.value_or("plumbing.pump_efficiency", 0.55);
    let min_head = pack.value_or("plumbing.min_head_m", 5.0);
    let max_grad = pack.value_or("plumbing.max_gradient", 0.08);
    let dead_max = pack.value_or("plumbing.dead_leg_max_m", 10.0);
    let fixture = |id: &str| b.fixtures.iter().find(|f| f.id == id);
    let tank_of = |id: &str| {
        b.equipment.iter().find_map(|e| match &e.kind {
            EquipmentKind::WaterTank { litres } if e.id == id => Some(*litres),
            _ => None,
        })
    };
    // Hot flow drawn from each heater (L/s), from the hot systems' trees.
    let mut heater_hot: BTreeMap<String, f64> = BTreeMap::new();
    for s in systems.iter().filter(|s| s.kind == SystemKind::HotWater) {
        let net = Net::new(s);
        for (n, node) in s.nodes.iter().enumerate() {
            if let NodeKind::Terminal { element } = &node.kind
                && let Some(f) = fixture(element)
                && let NodeKind::Source { element: src } = &s.nodes[net.root(n)].kind
            {
                *heater_hot.entry(src.clone()).or_default() += outlet_flow(&f.kind, pack) * hf;
            }
        }
    }
    for s in systems
        .iter()
        .filter(|s| matches!(s.kind, SystemKind::ColdWater | SystemKind::HotWater))
    {
        let hot = s.kind == SystemKind::HotWater;
        let net = Net::new(s);
        let load = |id: &str| -> Load {
            if let Some(f) = fixture(id) {
                let q = outlet_flow(&f.kind, pack);
                let mixer = takes_hot(&f.kind);
                return Load {
                    flow: if hot {
                        q * hf
                    } else if mixer {
                        q * (1.0 - hf)
                    } else {
                        q
                    },
                    tank: false,
                };
            }
            if let Some(l) = tank_of(id) {
                return Load {
                    flow: l / fill_s,
                    tank: true,
                };
            }
            Load {
                flow: heater_hot.get(id).copied().unwrap_or(0.05).max(0.05),
                tank: false,
            }
        };
        let below = net.below();
        let mut flows = vec![0.0; s.segments.len()];
        let mut sizes = vec![PPR_SIZES[0]; s.segments.len()];
        let mut by_size: BTreeMap<u32, f64> = BTreeMap::new();
        for (k, g) in s.segments.iter().enumerate() {
            let loads: Vec<Load> = below[k].iter().map(|id| load(id)).collect();
            let refs: Vec<&Load> = loads.iter().collect();
            let q = design_flow(&refs);
            let limit = if below[k].len() > main_n {
                v_main
            } else {
                v_branch
            };
            let size = PPR_SIZES
                .iter()
                .copied()
                .find(|&n| velocity(q, n) <= limit && friction(q, n, 1.0, c) <= max_grad);
            if size.is_none() {
                out.findings.push(Finding::new(
                    &PLB_VELOCITY,
                    &s.id,
                    &g.id,
                    format!(
                        "segment {} of {} carries {:.2} L/s: above {:.1} m/s even at {:.0} mm",
                        g.id,
                        s.id,
                        q,
                        limit,
                        PPR_SIZES[PPR_SIZES.len() - 1]
                    ),
                ));
            }
            let size = size.unwrap_or(PPR_SIZES[PPR_SIZES.len() - 1]);
            flows[k] = q;
            sizes[k] = size;
            out.sizes.insert((s.id.clone(), g.id.clone()), size);
            *by_size.entry(size as u32).or_default() += net.len[k];
        }
        let mut entry = serde_json::json!({
            "system": s.id,
            "kind": s.kind,
            "segments": s.segments.len(),
            "length_by_nominal_mm": by_size
                .iter()
                .map(|(k, v)| (k.to_string(), r3(*v)))
                .collect::<BTreeMap<_, _>>(),
        });
        let roots: f64 = (0..s.segments.len())
            .filter(|&k| is_source(&s.nodes[net.from(k)].kind))
            .map(|k| flows[k])
            .sum();
        entry["design_flow_lps"] = r3(roots).into();
        let terminals: Vec<usize> = (0..s.nodes.len())
            .filter(|&n| matches!(s.nodes[n].kind, NodeKind::Terminal { .. }))
            .collect();
        let tank_only = !terminals.is_empty()
            && terminals.iter().all(|&n| match &s.nodes[n].kind {
                NodeKind::Terminal { element } => tank_of(element).is_some(),
                _ => false,
            });
        // Friction along the path to node n at the chosen sizes.
        let loss = |n: usize| -> f64 {
            net.path(n)
                .iter()
                .map(|&k| friction(flows[k], sizes[k], net.len[k], c))
                .sum::<f64>()
                * allow
        };
        if hot {
            let mut worst = 0.0f64;
            for &n in &terminals {
                let NodeKind::Terminal { element } = &s.nodes[n].kind else {
                    continue;
                };
                if fixture(element).is_none() {
                    continue;
                }
                let len: f64 = net.path(n).iter().map(|&k| net.len[k]).sum();
                worst = worst.max(len);
                if len > dead_max {
                    out.findings.push(Finding::new(
                        &PLB_DEAD_LEG,
                        &s.id,
                        element,
                        format!(
                            "hot pipe to {element} is {len:.1} m long; the practice limit is {dead_max:.0} m without circulation"
                        ),
                    ));
                }
            }
            entry["dead_leg_max_m"] = r3(worst).into();
            entry["dead_leg_limit_m"] = dead_max.into();
        } else if tank_only {
            // Transfer: underground tank to the roof tanks.
            let src = (0..s.nodes.len()).find(|&n| is_source(&s.nodes[n].kind));
            if let Some(src) = src {
                let z0 = net.pos(src)[2];
                let head = terminals
                    .iter()
                    .map(|&n| net.pos(n)[2] - z0 + loss(n))
                    .fold(0.0, f64::max)
                    + pack.value_or("plumbing.transfer_residual_m", 2.0);
                let kw = pump_kw(roots, head, eff);
                entry["transfer_pump"] = serde_json::json!({
                    "flow_lps": r3(roots), "head_m": r3(head), "duty_kw": r3(kw),
                    "installed": installed(b, "transfer").map(|(id, k)| serde_json::json!({"id": id, "kw": k})),
                });
                if let Some((id, installed_kw)) = installed(b, "transfer")
                    && installed_kw < kw
                {
                    out.findings.push(Finding::new(
                        &PLB_PUMP,
                        &s.id,
                        &id,
                        format!("{id} is {installed_kw:.2} kW; the transfer duty ({roots:.2} L/s at {head:.1} m) needs {kw:.2} kW"),
                    ));
                }
            }
        } else {
            // Distribution from tanks: head at every fixture.
            let mut worst: Option<(f64, String)> = None;
            let mut low = Vec::new();
            for &n in &terminals {
                let NodeKind::Terminal { element } = &s.nodes[n].kind else {
                    continue;
                };
                if fixture(element).is_none() {
                    continue;
                }
                let root = net.root(n);
                let head = net.pos(root)[2] - net.pos(n)[2] - loss(n);
                if worst.as_ref().is_none_or(|(h, _)| head < *h) {
                    worst = Some((head, element.clone()));
                }
                if head < min_head {
                    low.push((element.clone(), head));
                }
            }
            if let Some((h, id)) = &worst {
                entry["min_head_m"] = r3(*h).into();
                entry["min_head_at"] = id.clone().into();
            }
            entry["min_head_required_m"] = min_head.into();
            let deficit = worst.map_or(0.0, |(h, _)| (min_head - h).max(0.0));
            let booster = installed(b, "booster");
            if deficit > 0.0 {
                let kw = pump_kw(roots, deficit, eff);
                entry["booster"] = serde_json::json!({
                    "required": true, "flow_lps": r3(roots), "head_m": r3(deficit), "duty_kw": r3(kw),
                    "installed": booster.as_ref().map(|(id, k)| serde_json::json!({"id": id, "kw": k})),
                });
                match booster {
                    Some((id, installed_kw)) if installed_kw < kw => {
                        out.findings.push(Finding::new(
                            &PLB_PUMP,
                            &s.id,
                            &id,
                            format!("{id} is {installed_kw:.2} kW; the booster duty ({roots:.2} L/s at {deficit:.1} m) needs {kw:.2} kW"),
                        ));
                    }
                    Some(_) => {}
                    None => {
                        for (id, h) in low {
                            out.findings.push(Finding::new(
                                &PLB_PRESSURE,
                                &s.id,
                                &id,
                                format!("{id} gets {h:.1} m of head; {min_head:.0} m is the practice minimum and the model has no booster pump"),
                            ));
                        }
                    }
                }
            } else {
                entry["booster"] = serde_json::json!({"required": false});
            }
        }
        out.report.push(entry);
    }
    out
}

/// Write the sizes of `analysis` into `systems` (cold and hot water pipes).
pub fn apply_sizes(systems: &mut [System], analysis: &Analysis) {
    for s in systems.iter_mut().filter(|s| s.auto) {
        for g in &mut s.segments {
            if let Some(&n) = analysis.sizes.get(&(s.id.clone(), g.id.clone())) {
                g.size = Some(SegmentSize::Pipe { nominal_mm: n });
            }
        }
    }
}

pub(crate) fn is_source(k: &NodeKind) -> bool {
    matches!(k, NodeKind::Source { .. })
}
