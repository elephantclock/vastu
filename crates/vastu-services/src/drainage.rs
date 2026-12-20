//! Drainage, vents and rainwater.
//!
//! Implemented here: which fixtures discharge to drainage and which need a vent, soil
//! versus waste falls (rule pack `services.fall_soil` and `services.fall_waste`), and the
//! invert of inspection chambers. The router runs ground-floor drainage below the slab to the
//! chambers and upper-floor drainage in the ceiling void below to the stacks in the shafts.
//!
//! TODO (plumbing task): discharge units and pipe sizes, stack and branch vent sizes
//! (RAK-192: at least 50 mm branch, 75 mm stack), chamber spacing (RAK-194) and depths,
//! the separate ground-floor connection rule (RAK-193), cleanouts, BOQ lengths.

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
