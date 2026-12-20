//! Preliminary building services (MEP) networks.
//!
//! [`design`] fills the nodes and segments of every `route = "auto"` [`System`] of a
//! [`Building`]: it decides which fixtures, devices and equipment each system serves
//! ([`terminals`]), routes them with one shared deterministic orthogonal router
//! ([`router`]) and gives gravity runs their fall. [`check`] runs the generic network checks
//! (`W-SVC-*` / `E-SVC-*`) on any system, routed or explicit.
//!
//! Every output is preliminary: [`PRELIMINARY`] and [`NOT_FOR_CONSTRUCTION`] must accompany
//! it. Values come from the rule pack (`services.*` values and `services.material.*` texts in
//! `rules/generic.toml`); nothing here claims code compliance.
//!
//! Discipline modules ([`plumbing`], [`drainage`], [`electrical`], [`fire`], [`hvac`]) hold
//! the connection rules each discipline needs for a valid tree. Sizing, loads and drawings
//! belong to later tasks and are listed as TODOs there.
//!
//! Conventions shared with the discipline tasks:
//! - Segments run from the source side to the terminal side (`from` is upstream in the
//!   tree). Gravity systems flow the other way, towards their source (the outlet).
//! - Element nodes use the element id; generated nodes are `j<n>` (junction) and `r<n>`
//!   (riser, one per plane a vertical run touches); segments are `s<n>`.
//! - A system with several sources is a forest: each connected part holds one source.

pub mod checks;
// --- Clash block (w23-svc-clash) ---
pub mod clash;
// --- end Clash block ---
mod connect;
pub mod drainage;
pub mod electrical;
mod electrical_route;
mod electrical_rules;
pub mod electrical_size;
pub mod fire;
mod fire_loop;
// w24-svc-coord: shared occupancy for coordinated routing
pub mod hvac;
mod occupancy;
pub mod plumbing;
mod plumbing_net;
pub mod router;
mod space;
// w23-svc-ifc-boq: shared take-off for IFC and BOQ
pub mod takeoff;
// end w23-svc-ifc-boq

pub use checks::check;
pub use connect::{connection_point, connects, terminals};
pub use vastu_bim::NOT_FOR_CONSTRUCTION;

use serde::Serialize;
use vastu_bim::{Building, Id, RulePack, Structure, System, SystemKind};
use vastu_core::Code;

/// Status line printed on every services output.
pub const PRELIMINARY: &str = "Preliminary: requires MEP engineer design and stamp";

/// A located services finding with a registry code (`W-SVC-*`, `E-SVC-*`).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Finding {
    /// Registry code, e.g. `W-SVC-004`.
    pub code: &'static str,
    /// System id.
    pub system: Id,
    /// Element, node or segment id the finding is about.
    pub element: Id,
    pub message: String,
}

impl Finding {
    pub(crate) fn new(code: &Code, system: &str, element: &str, message: String) -> Self {
        Self {
            code: code.code,
            system: system.into(),
            element: element.into(),
            message,
        }
    }
}

/// Result of [`design`]: the building's systems with auto networks filled, and findings.
#[derive(Clone, Debug, Default)]
pub struct ServicesOutput {
    /// Every system of the building, in order; explicit systems are returned unchanged.
    pub systems: Vec<System>,
    /// Final circuits with their cable walks (`Circuit.route`) filled (electrical).
    pub circuits: Vec<vastu_bim::Circuit>,
    /// Routing findings (unreachable terminals, shallow voids). [`check`] repeats the
    /// network-level ones on the result.
    pub findings: Vec<Finding>,
}

/// Fill every `route = "auto"` system of `building`.
///
/// `structure` supplies columns, beams and footings as obstacles and the beam soffits that
/// bound the ceiling voids (pass `building.structure.as_ref()`). Deterministic: the same
/// inputs give the same networks on every platform.
pub fn design(
    building: &Building,
    structure: Option<&Structure>,
    pack: &RulePack,
) -> ServicesOutput {
    let mut out = ServicesOutput {
        systems: building.systems.clone(),
        circuits: building.circuits.clone(),
        findings: Vec::new(),
    };
    if !building.systems.iter().any(|s| s.auto) {
        return out;
    }
    let space = space::Space::new(building, structure, pack, &mut out.findings);
    let assigned = terminals(building);
    // --- Coordination block (w24-svc-coord): route in priority order against a shared
    // occupancy, so each system keeps clear of the services placed before it. ---
    let mut occ = occupancy::Occupancy::new(pack);
    type Groups = Option<Vec<(Id, Vec<Id>)>>;
    let groups: Vec<Groups> = out
        .systems
        .iter()
        .map(|s| s.auto.then(|| hvac::groups(building, s, pack)).flatten())
        .collect();
    let mut elements: Vec<Vec<Id>> = Vec::new();
    for (i, s) in out.systems.iter().enumerate() {
        let mut e: Vec<Id> = s.sources().map(Into::into).collect();
        match &groups[i] {
            Some(g) => e.extend(g.iter().flat_map(|(_, t)| t.iter().cloned())),
            None => e.extend(assigned.get(&s.id).cloned().unwrap_or_default()),
        }
        e.sort();
        e.dedup();
        if s.auto {
            occ.reserve(building, &space, i, s.kind, &e);
        } else {
            occ.paint(i, s);
        }
        elements.push(e);
    }
    let circuits = out.systems.len();
    let mut circuit_elements: Vec<Id> = building
        .circuits
        .iter()
        .flat_map(|c| std::iter::once(c.board.clone()).chain(c.devices.iter().cloned()))
        .collect();
    circuit_elements.sort();
    circuit_elements.dedup();
    occ.reserve(
        building,
        &space,
        circuits,
        SystemKind::Power,
        &circuit_elements,
    );
    // Indoor units connect each system at its own point (ducts, refrigerant, condensate).
    for s in out.systems.iter_mut().filter(|s| s.auto) {
        let kind = s.kind;
        for n in &mut s.nodes {
            if let vastu_bim::NodeKind::Source { element } = &n.kind
                && building
                    .equipment
                    .iter()
                    .any(|e| &e.id == element && hvac::is_indoor_unit(&e.kind))
                && let Some((_, at)) = connection_point(building, element, kind)
            {
                n.position = at;
            }
        }
    }
    let mut order: Vec<usize> = (0..out.systems.len())
        .filter(|&i| out.systems[i].auto)
        .collect();
    order.sort_by(|&a, &c| {
        let (x, y) = (&out.systems[a], &out.systems[c]);
        (occupancy::priority(x.kind), &x.id).cmp(&(occupancy::priority(y.kind), &y.id))
    });
    for i in order {
        occ.clear(i);
        let kind = out.systems[i].kind;
        let mask = occ.mask(
            &space,
            structure,
            &occupancy::Profile {
                owner: i,
                kind,
                r: occupancy::provisional_radius(kind),
                elements: elements[i].clone(),
                sources: source_points(building, &out.systems[i]),
            },
        );
        let system = &mut out.systems[i];
        // --- HVAC block (w22-hvac): one tree per indoor unit or refrigerant pair ---
        if let Some(groups) = &groups[i] {
            hvac::route_groups(
                building,
                &space,
                pack,
                system,
                groups,
                Some(&mask),
                &mut out.findings,
            );
            hvac::size(building, &space, pack, system);
        } else {
            // --- end HVAC block ---
            let list = assigned.get(&system.id).cloned().unwrap_or_default();
            router::route(
                building,
                &space,
                pack,
                system,
                &list,
                Some(&mask),
                &mut out.findings,
            );
            hvac::size(building, &space, pack, system);
            // Electrical/fire (w22): close the fire alarm detection circuit into a loop.
            if system.kind == SystemKind::FireAlarm {
                fire_loop::add_return(
                    building,
                    &space,
                    pack,
                    system,
                    Some(&mask),
                    &mut out.findings,
                );
            }
        }
        // Interim pipe sizes, so the occupancy holds the sized sections.
        if matches!(
            kind,
            SystemKind::ColdWater
                | SystemKind::HotWater
                | SystemKind::Drainage
                | SystemKind::Vent
                | SystemKind::Rainwater
        ) {
            let sized = plumbing::analyse(building, &out.systems, pack);
            plumbing::apply_sizes(&mut out.systems, &sized);
            let sized = drainage::analyse(building, &out.systems, pack);
            plumbing::apply_sizes(&mut out.systems, &sized);
        }
        occ.clear(i);
        occ.paint(i, &out.systems[i]);
    }
    // Electrical (w22): route every final circuit from its board.
    if !building.circuits.is_empty() {
        occ.clear(circuits);
        let mask = occ.mask(
            &space,
            structure,
            &occupancy::Profile {
                owner: circuits,
                kind: SystemKind::Power,
                r: 0.02,
                sources: building
                    .circuits
                    .iter()
                    .filter_map(|c| {
                        connection_point(building, &c.board, SystemKind::Power)
                            .map(|(_, p)| (c.board.clone(), [p[0], p[1]]))
                    })
                    .collect(),
                elements: circuit_elements,
            },
        );
        out.circuits = electrical_route::route_circuits(
            building,
            &space,
            pack,
            Some(&mask),
            &mut out.findings,
        );
    }
    // --- end Coordination block ---
    // Pipe sizes of the auto systems (plumbing and drainage, w22).
    let sized = plumbing::analyse(building, &out.systems, pack);
    plumbing::apply_sizes(&mut out.systems, &sized);
    let sized = drainage::analyse(building, &out.systems, pack);
    plumbing::apply_sizes(&mut out.systems, &sized);
    out
}

/// Sources of a system with the plan point the system connects to each (w24-svc-coord).
fn source_points(b: &Building, s: &System) -> Vec<(Id, vastu_bim::P2)> {
    s.sources()
        .filter_map(|id| connection_point(b, id, s.kind).map(|(_, p)| (id.into(), [p[0], p[1]])))
        .collect()
}

/// Plumbing and drainage report block for `services.json`: sizes, design flows, pump and
/// booster duties, chamber levels and proposals. Preliminary, not for construction.
pub fn report(building: &Building, pack: &RulePack) -> serde_json::Value {
    serde_json::json!({
        "status": PRELIMINARY,
        "note": NOT_FOR_CONSTRUCTION,
        "plumbing": plumbing::analyse(building, &building.systems, pack).report,
        "drainage": drainage::analyse(building, &building.systems, pack).report,
        // --- Clash block (w23-svc-clash) ---
        "clash": clash::analyse(building, pack),
        // --- end Clash block ---
    })
}

/// [`design`] in place: replace the building's systems with the routed ones.
pub fn apply(building: &mut Building, pack: &RulePack) -> Vec<Finding> {
    let out = design(building, building.structure.as_ref(), pack);
    building.systems = out.systems;
    if !out.circuits.is_empty() {
        building.circuits = out.circuits;
        let report = electrical::analyze(building, pack);
        electrical::apply_sizes(building, &report);
    }
    out.findings
}

/// Minimum fall of a gravity system's horizontal runs (ratio), from the rule pack.
/// `soil` selects the soil-pipe fall for drainage runs that carry a WC.
pub fn min_fall(kind: SystemKind, soil: bool, pack: &RulePack) -> Option<f64> {
    match kind {
        SystemKind::Drainage if soil => Some(pack.value_or("services.fall_soil", 1.0 / 60.0)),
        SystemKind::Drainage => Some(pack.value_or("services.fall_waste", 1.0 / 80.0)),
        SystemKind::Rainwater => Some(pack.value_or("services.fall_rainwater", 1.0 / 90.0)),
        SystemKind::Condensate => Some(pack.value_or("services.fall_condensate", 0.01)),
        _ => None,
    }
}

/// Default segment material of a system kind (`services.material.<kind>` in the rule pack).
pub fn material(kind: SystemKind, pack: &RulePack) -> String {
    let (key, fallback) = match kind {
        SystemKind::ColdWater => ("cold_water", "pp_r"),
        SystemKind::HotWater => ("hot_water", "pp_r"),
        SystemKind::Drainage => ("drainage", "upvc"),
        SystemKind::Vent => ("vent", "upvc"),
        SystemKind::Rainwater => ("rainwater", "upvc"),
        SystemKind::Condensate => ("condensate", "upvc"),
        SystemKind::Refrigerant => ("refrigerant", "copper"),
        SystemKind::HvacSupply => ("hvac_supply", "galvanised_steel"),
        SystemKind::HvacReturn => ("hvac_return", "galvanised_steel"),
        SystemKind::Power => ("power", "lszh_cable"),
        SystemKind::Lighting => ("lighting", "lszh_cable"),
        SystemKind::Data => ("data", "cat6_lszh"),
        SystemKind::FireAlarm => ("fire_alarm", "ph120_cable"),
    };
    pack.text_or(&format!("services.material.{key}"), fallback)
        .to_owned()
}

/// Whether the network of this kind must be a tree from its source (supply, power,
/// drainage). Fire alarm loops and data stars are exempt.
pub fn must_be_tree(kind: SystemKind) -> bool {
    !matches!(kind, SystemKind::FireAlarm | SystemKind::Data)
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_clash;
#[cfg(test)]
mod tests_plumbing;
