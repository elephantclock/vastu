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
mod connect;
pub mod drainage;
pub mod electrical;
mod electrical_route;
mod electrical_rules;
pub mod electrical_size;
pub mod fire;
mod fire_loop;
pub mod hvac;
pub mod plumbing;
pub mod router;
mod space;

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
    for system in out.systems.iter_mut().filter(|s| s.auto) {
        let list = assigned.get(&system.id).cloned().unwrap_or_default();
        router::route(building, &space, pack, system, &list, &mut out.findings);
        // Electrical/fire (w22): close the fire alarm detection circuit into a loop.
        if system.kind == SystemKind::FireAlarm {
            fire_loop::add_return(building, &space, pack, system, &mut out.findings);
        }
    }
    // Electrical (w22): route every final circuit from its board.
    if !building.circuits.is_empty() {
        out.circuits = electrical_route::route_circuits(building, &space, pack, &mut out.findings);
    }
    out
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
