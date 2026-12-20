//! Cable arithmetic for the electrical design (preliminary; requires MEP engineer design and
//! stamp).
//!
//! Voltage drop is Ohm's law on a copper conductor: the resistivity at 20 C (rule pack) is
//! raised to the operating temperature, `mV/A/m = k * rho / csa * 1000` with `k = 2` for a
//! single-phase two-conductor run (out and back) and `k = sqrt(3)` for balanced three-phase.
//! Reactance and power factor are ignored (resistive, conservative for the small sizes used
//! on final circuits). The values it produces were checked against DoE row EL-106 but are
//! not copied from it.
//!
//! Current rating comes from the rule pack (`electrical.ampacity.<csa>`, practice, cf.
//! EL-105) up to 35 mm2; larger sizes extend that trend with an exponent of 0.61 (practice).

use vastu_bim::RulePack;

/// Standard conductor sizes, mm2.
pub const STANDARD_CSA: [f64; 11] = [1.5, 2.5, 4.0, 6.0, 10.0, 16.0, 25.0, 35.0, 50.0, 70.0, 95.0];

const TABLE: [(f64, f64); 8] = [
    (1.5, 14.0),
    (2.5, 18.5),
    (4.0, 25.0),
    (6.0, 32.0),
    (10.0, 43.0),
    (16.0, 57.0),
    (25.0, 75.0),
    (35.0, 92.0),
];

/// Copper resistivity at the operating temperature, ohm mm2 / m.
pub fn resistivity_hot(pack: &RulePack) -> f64 {
    let rho = pack.value_or("electrical.cu_resistivity", 0.0172);
    let alpha = pack.value_or("electrical.cu_temp_coeff", 0.00393);
    let t = pack.value_or("electrical.conductor_temp", 70.0);
    rho * (1.0 + alpha * (t - 20.0))
}

/// Voltage drop per ampere and metre of run, mV, for `csa` mm2.
pub fn mv_per_a_m(csa: f64, three_phase: bool, pack: &RulePack) -> f64 {
    let k = if three_phase { 3f64.sqrt() } else { 2.0 };
    k * resistivity_hot(pack) / csa * 1000.0
}

/// Current rating of a cable of `csa` mm2 before derating, amperes.
pub fn ampacity(csa: f64, pack: &RulePack) -> f64 {
    for (c, a) in TABLE {
        if (c - csa).abs() < 1e-9 {
            return pack.value_or(&format!("electrical.ampacity.{}", key(c)), a);
        }
    }
    let base = pack.value_or("electrical.ampacity.35", 92.0);
    base * vastu_math::powf(csa / 35.0, 0.61)
}

fn key(csa: f64) -> String {
    format!("{csa}").replace('.', "_")
}

/// Voltage drop as a percentage of the supply, for `amps` over `len_m` of `csa`.
pub fn vdrop_pct(csa: f64, amps: f64, len_m: f64, three_phase: bool, pack: &RulePack) -> f64 {
    let volts = if three_phase {
        pack.value_or("electrical.volts_3ph", 400.0)
    } else {
        pack.value_or("electrical.volts_1ph", 230.0)
    };
    mv_per_a_m(csa, three_phase, pack) * amps * len_m / 1000.0 / volts * 100.0
}

/// Inputs of one cable choice.
pub struct Duty {
    /// Smallest size allowed (circuit default), mm2.
    pub min_csa: f64,
    /// Protective device rating, A (the cable must carry at least `cable_margin` times it).
    pub device_a: f64,
    /// Design current, A.
    pub design_a: f64,
    /// Length to the far end, m.
    pub len_m: f64,
    /// Grouping factor (1 when the run shares no lane).
    pub group: f64,
    /// Voltage-drop budget left for this run, %.
    pub budget_pct: f64,
    pub three_phase: bool,
}

/// Smallest standard size meeting the rating (with derating) and the voltage-drop budget:
/// `(csa, voltage drop %)`, or `None` when even the largest size fails.
pub fn choose(d: &Duty, pack: &RulePack) -> Option<(f64, f64)> {
    let margin = pack.value_or("electrical.cable_margin", 1.15);
    let derate = pack.value_or("electrical.derate_ambient", 0.87) * d.group;
    let need = margin * d.device_a.max(d.design_a);
    STANDARD_CSA
        .iter()
        .copied()
        .filter(|&c| c + 1e-9 >= d.min_csa)
        .find_map(|c| {
            let vd = vdrop_pct(c, d.design_a, d.len_m, d.three_phase, pack);
            (ampacity(c, pack) * derate >= need && vd <= d.budget_pct).then_some((c, vd))
        })
}
