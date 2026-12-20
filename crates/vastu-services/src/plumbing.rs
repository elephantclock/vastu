//! Plumbing: cold and hot water supply.
//!
//! Implemented here: which fixtures and equipment take cold and hot water, and the practice
//! height of their supply connection. The router builds one tree per source (tank or heater).
//!
//! TODO (plumbing task): loading units from the rule pack, pipe sizing by flow, velocity and
//! pressure loss, tank and booster-pump checks, fittings count and pipe lengths for the BOQ.

use vastu_bim::{EquipmentKind, FixtureKind};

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
