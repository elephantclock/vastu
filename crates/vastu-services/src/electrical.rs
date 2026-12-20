//! Electrical: sub-mains, final circuits, boards and structured cabling.
//!
//! Preliminary: requires MEP engineer design and stamp. Not for construction.
//!
//! - The main board to final board sub-mains are a power [`System`] routed by the shared
//!   router (source the main board, terminals every other distribution board).
//! - Final circuits are routed one by one ([`electrical_route`](crate::electrical_route)),
//!   filling `Circuit.route` with the cable walk and `Circuit.cable` with the sized cable.
//! - [`analyze`] sizes cables (rating at least 1.15 x the device rating after ambient and
//!   grouping derating, voltage drop to the end of the circuit plus the sub-main share at
//!   most 4 %, EL-100, EL-102, EL-107, EL-108), sizes sub-mains from the diversified demand
//!   (EL-115, EL-116), groups circuits into RCD zones (EL-045, EL-119 to EL-122) and checks
//!   device rules ([`electrical_rules`](crate::electrical_rules)) and data runs.
//!
//! Sources: DoE wiring regulations rows in docs/VILLA-SPEC.md 5.7; values live in
//! `rules/generic.toml` as `practice` defaults. Nothing here claims code compliance.
//!
//! [`System`]: vastu_bim::System

use crate::checks::polyline;
use crate::electrical_route::{lengths, shared_lane};
use crate::electrical_size::{self as size, Duty};
use crate::{Finding, PRELIMINARY};
use serde::Serialize;
use std::collections::BTreeMap;
use vastu_bim::{
    Building, Circuit, CircuitPurpose, DeviceKind, EquipmentKind, Id, RoomUse, RulePack,
    SegmentSize, System, SystemKind,
};
use vastu_core::{
    ELE_CABLE, ELE_DATA, ELE_DEMAND, ELE_FIRE_CIRCUIT, ELE_OVERLOAD, ELE_RCD, ELE_SPARE, ELE_VDROP,
};

/// Equipment fed by the power system: distribution boards (the source board excluded).
pub fn is_board(kind: &EquipmentKind) -> bool {
    matches!(kind, EquipmentKind::DistributionBoard { .. })
}

/// Devices on the data system.
pub fn is_data(kind: &DeviceKind) -> bool {
    matches!(kind, DeviceKind::DataPoint)
}

/// One circuit row of a board schedule.
#[derive(Clone, Debug, Serialize)]
pub struct CircuitRow {
    pub id: Id,
    pub way: u32,
    pub purpose: String,
    /// Protective device rating, A (MCB or RCBO).
    pub device_a: u32,
    /// RCD zone id, or `none` for fire and emergency circuits (EL-045).
    pub rcd: String,
    pub cable_csa_mm2: f64,
    pub cable: String,
    pub length_m: f64,
    pub far_end_m: f64,
    pub vd_pct: f64,
    pub vd_with_submain_pct: f64,
    pub connected_w: f64,
    pub diversified_w: f64,
    pub design_a: f64,
    pub grouping: f64,
    /// The size was raised above the circuit default by rating, derating or voltage drop.
    pub upsized: bool,
    pub devices: usize,
}

/// One RCD zone of a board.
#[derive(Clone, Debug, Serialize)]
pub struct RcdZone {
    pub id: String,
    pub ma: u32,
    pub circuits: Vec<Id>,
}

/// Sub-main feeding a board from the main board.
#[derive(Clone, Debug, Serialize)]
pub struct Submain {
    pub csa_mm2: f64,
    pub cable: String,
    pub length_m: f64,
    pub vd_pct: f64,
    pub design_a: f64,
}

/// Schedule of one board.
#[derive(Clone, Debug, Serialize)]
pub struct BoardRow {
    pub id: Id,
    pub level: Id,
    pub ways: u32,
    pub incomer_a: u32,
    pub used_ways: usize,
    pub spare_pct: f64,
    pub connected_w: f64,
    /// Diversified demand including the board level factor (EL-115, EL-116).
    pub demand_w: f64,
    pub demand_a: f64,
    pub submain: Option<Submain>,
    pub rcd_zones: Vec<RcdZone>,
    pub rcd_exempt: Vec<Id>,
    pub circuits: Vec<CircuitRow>,
}

/// Data (Cat6) home runs from the ELV rack.
#[derive(Clone, Debug, Default, Serialize)]
pub struct DataSummary {
    pub outlets: usize,
    pub longest_m: f64,
    pub total_m: f64,
}

/// Electrical design results for `services.json`.
#[derive(Clone, Debug, Serialize)]
pub struct ElectricalReport {
    pub status: &'static str,
    pub note: &'static str,
    pub boards: Vec<BoardRow>,
    /// Single-line structure: board, its parent, circuits by purpose.
    pub single_line: Vec<SingleLineNode>,
    pub main_demand_w: f64,
    pub main_demand_a: f64,
    pub main_incomer_a: u32,
    pub floor_area_m2: f64,
    pub demand_w_per_m2: f64,
    pub data: DataSummary,
    pub circuit_length_m: f64,
    pub findings: Vec<Finding>,
}

/// A board in the single-line structure.
#[derive(Clone, Debug, Serialize)]
pub struct SingleLineNode {
    pub board: Id,
    pub parent: Option<Id>,
    pub incomer_a: u32,
    pub submain: Option<String>,
    pub circuits: Vec<(Id, String, u32, String)>,
}

fn purpose_name(p: &CircuitPurpose) -> String {
    match p {
        CircuitPurpose::Lighting => "lighting".into(),
        CircuitPurpose::Sockets => "sockets".into(),
        CircuitPurpose::FixedAppliance => "fixed_appliance".into(),
        CircuitPurpose::AirConditioning => "air_conditioning".into(),
        CircuitPurpose::WaterHeating => "water_heating".into(),
        CircuitPurpose::Cooker => "cooker".into(),
        CircuitPurpose::Other(s) => s.clone(),
    }
}

/// Circuit default minimum size by purpose, mm2 (EL-103, EL-104).
fn default_csa(c: &Circuit) -> f64 {
    match &c.purpose {
        CircuitPurpose::Lighting => 1.5,
        CircuitPurpose::Sockets => 4.0,
        CircuitPurpose::FixedAppliance => 2.5,
        CircuitPurpose::WaterHeating => 4.0,
        CircuitPurpose::Cooker => 6.0,
        CircuitPurpose::AirConditioning => match c.protective_device_a {
            0..=10 => 1.5,
            11..=16 => 2.5,
            17..=20 => 4.0,
            _ => 6.0,
        },
        CircuitPurpose::Other(_) => 1.5,
    }
}

fn diversity(c: &Circuit, pack: &RulePack) -> f64 {
    match &c.purpose {
        CircuitPurpose::Lighting => pack.value_or("electrical.diversity_lighting", 0.75),
        CircuitPurpose::Sockets => pack.value_or("electrical.diversity_sockets", 0.5),
        CircuitPurpose::AirConditioning => pack.value_or("electrical.diversity_ac", 0.9),
        CircuitPurpose::FixedAppliance | CircuitPurpose::WaterHeating | CircuitPurpose::Cooker => {
            pack.value_or("electrical.diversity_fixed", 0.5)
        }
        CircuitPurpose::Other(_) => 1.0,
    }
}

/// Fire alarm and emergency circuits: outside RCD protection (EL-045), PH 120 or MICC
/// (EL-098, EL-099).
pub fn is_safety_circuit(b: &Building, c: &Circuit) -> bool {
    if let CircuitPurpose::Other(s) = &c.purpose
        && (s.contains("fire") || s.contains("emergency"))
    {
        return true;
    }
    !c.devices.is_empty()
        && c.devices.iter().all(|d| {
            b.devices
                .iter()
                .any(|x| &x.id == d && matches!(x.kind, DeviceKind::EmergencyLight))
        })
}

/// Whether the circuit needs a 30 mA RCD (sockets, wet rooms, kitchen, outdoors), else 100 mA.
fn wants_30ma(b: &Building, c: &Circuit) -> bool {
    if !matches!(
        c.purpose,
        CircuitPurpose::Lighting | CircuitPurpose::AirConditioning
    ) {
        return true;
    }
    c.devices.iter().any(|d| {
        let Some(dev) = b.devices.iter().find(|x| &x.id == d) else {
            return false;
        };
        match dev
            .room
            .as_deref()
            .and_then(|r| b.rooms.iter().find(|x| x.id == r))
        {
            Some(r) => matches!(
                r.room_use,
                RoomUse::Bathroom | RoomUse::Wc | RoomUse::Kitchen | RoomUse::Laundry
            ),
            None => true,
        }
    })
}

fn board_ways(b: &Building, id: &str) -> Option<(u32, u32, Id)> {
    b.equipment.iter().find_map(|e| match e.kind {
        EquipmentKind::DistributionBoard {
            ways,
            main_rating_a,
        } if e.id == id => Some((ways, main_rating_a, e.level.clone())),
        _ => None,
    })
}

/// Length along the system's segments between two nodes, metres.
fn path_len(s: &System, from: &str, to: &str) -> Option<f64> {
    let mut seen: BTreeMap<&str, f64> = BTreeMap::new();
    seen.insert(from, 0.0);
    let mut stack = vec![from];
    while let Some(n) = stack.pop() {
        let d = seen[n];
        for seg in &s.segments {
            let m = if seg.from == n {
                seg.to.as_str()
            } else if seg.to == n {
                seg.from.as_str()
            } else {
                continue;
            };
            if seen.contains_key(m) {
                continue;
            }
            let pts = polyline(s, seg)?;
            let l: f64 = pts
                .windows(2)
                .map(|w| {
                    ((w[1][0] - w[0][0]).powi(2)
                        + (w[1][1] - w[0][1]).powi(2)
                        + (w[1][2] - w[0][2]).powi(2))
                    .sqrt()
                })
                .sum();
            seen.insert(m, d + l);
            stack.push(m);
        }
    }
    seen.get(to).copied()
}

fn round(x: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (x * k).round() / k + 0.0
}

fn cable_text(csa: f64, cores: u32) -> String {
    format!("{cores}C {csa} mm2 Cu")
}

/// Size, group and check the electrical design of a building whose circuits are routed.
pub fn analyze(b: &Building, pack: &RulePack) -> ElectricalReport {
    let mut findings: Vec<Finding> = Vec::new();
    let v1 = pack.value_or("electrical.volts_1ph", 230.0);
    let v3 = pack.value_or("electrical.volts_3ph", 400.0);
    let pf = pack.value_or("electrical.power_factor", 0.95);
    let vd_max = pack.value_or("electrical.vd_max_pct", 4.0);
    let group_f = pack.value_or("electrical.derate_group", 0.80);
    let share_m = pack.value_or("electrical.group_share_m", 3.0);
    let board_div = pack.value_or("electrical.diversity_board", 0.9);
    let power = b.systems.iter().find(|s| s.kind == SystemKind::Power);
    let main_id = power.and_then(|s| s.sources().next()).map(str::to_owned);
    let amps3 = |w: f64| w / (3f64.sqrt() * v3 * pf);

    // Board ids in model order.
    let boards: Vec<&vastu_bim::Equipment> =
        b.equipment.iter().filter(|e| is_board(&e.kind)).collect();
    // Per-board final circuit data, first without sub-main shares.
    struct Pre {
        csa: f64,
        len: f64,
        far: f64,
        connected: f64,
        diversified: f64,
        design_a: f64,
        group: f64,
    }
    let mut pre: BTreeMap<&str, Pre> = BTreeMap::new();
    for c in &b.circuits {
        let (len, far) = lengths(&c.route);
        if c.route.is_empty() && !c.devices.is_empty() {
            findings.push(Finding::new(
                &vastu_core::ELE_ROUTE,
                "power",
                &c.id,
                format!("circuit {} has no cable route from {}", c.id, c.board),
            ));
        }
        let connected: f64 = c
            .devices
            .iter()
            .filter_map(|d| b.devices.iter().find(|x| &x.id == d))
            .map(|d| d.load_w)
            .sum();
        let shared = b.circuits.iter().any(|o| {
            o.id != c.id && o.board == c.board && shared_lane(&c.route, &o.route) >= share_m
        });
        pre.insert(
            &c.id,
            Pre {
                csa: 0.0,
                len,
                far,
                connected,
                diversified: connected * diversity(c, pack),
                design_a: connected / v1,
                group: if shared { group_f } else { 1.0 },
            },
        );
    }
    // Board demand and sub-mains.
    let mut demand: BTreeMap<&str, f64> = BTreeMap::new();
    for e in &boards {
        let own: f64 = b
            .circuits
            .iter()
            .filter(|c| c.board == e.id)
            .map(|c| pre[c.id.as_str()].diversified)
            .sum();
        if Some(&e.id) != main_id.as_ref() {
            demand.insert(&e.id, own * board_div);
        }
    }
    let down: f64 = demand.values().sum();
    let main_own: f64 = main_id.as_ref().map_or(0.0, |m| {
        b.circuits
            .iter()
            .filter(|c| &c.board == m)
            .map(|c| pre[c.id.as_str()].diversified)
            .sum()
    });
    let main_demand = (main_own + down) * board_div;
    let main_a = amps3(main_demand);
    let mut submains: BTreeMap<&str, Submain> = BTreeMap::new();
    let n_sub = demand.len();
    for (&id, &w) in &demand {
        let len = power
            .zip(main_id.as_deref())
            .and_then(|(s, m)| path_len(s, m, id))
            .unwrap_or(0.0);
        let a = amps3(w);
        let duty = Duty {
            min_csa: 4.0,
            device_a: 0.0,
            design_a: a,
            len_m: len,
            group: if n_sub >= 2 { group_f } else { 1.0 },
            budget_pct: vd_max,
            three_phase: true,
        };
        match size::choose(&duty, pack) {
            Some((csa, vd)) => {
                submains.insert(
                    id,
                    Submain {
                        csa_mm2: csa,
                        cable: cable_text(csa, 4),
                        length_m: round(len, 1),
                        vd_pct: round(vd, 2),
                        design_a: round(a, 1),
                    },
                );
            }
            None => findings.push(Finding::new(
                &ELE_CABLE,
                "power",
                id,
                format!(
                    "no sub-main size carries {a:.0} A over {len:.0} m to {id} within the limits"
                ),
            )),
        }
    }

    let mut rows_by_board: BTreeMap<&str, Vec<CircuitRow>> = BTreeMap::new();
    let mut zones_by_board: BTreeMap<&str, (Vec<RcdZone>, Vec<Id>)> = BTreeMap::new();
    let mut circuit_len = 0.0;
    for c in &b.circuits {
        let p = pre.get_mut(c.id.as_str()).expect("pre exists");
        let sub = submains.get(c.board.as_str());
        let sub_vd = sub.map_or(0.0, |s| s.vd_pct);
        let min = default_csa(c);
        let duty = Duty {
            min_csa: min,
            device_a: f64::from(c.protective_device_a),
            design_a: p.design_a,
            len_m: p.far,
            group: p.group,
            budget_pct: (vd_max - sub_vd).max(0.0),
            three_phase: false,
        };
        let (csa, vd) = size::choose(&duty, pack).unwrap_or_else(|| {
            findings.push(Finding::new(
                &ELE_CABLE,
                "power",
                &c.id,
                format!(
                    "no cable size fits circuit {} ({} A device, {:.0} m, voltage drop budget {:.1} %)",
                    c.id,
                    c.protective_device_a,
                    p.far,
                    (vd_max - sub_vd).max(0.0)
                ),
            ));
            let big = 95.0;
            (big, size::vdrop_pct(big, p.design_a, p.far, false, pack))
        });
        p.csa = csa;
        circuit_len += p.len;
        if f64::from(c.protective_device_a) + 1e-9 < p.design_a {
            findings.push(Finding::new(
                &ELE_OVERLOAD,
                "power",
                &c.id,
                format!(
                    "circuit {} design current {:.1} A exceeds its {} A device",
                    c.id, p.design_a, c.protective_device_a
                ),
            ));
        }
        if vd + sub_vd > vd_max + 1e-9 {
            findings.push(Finding::new(
                &ELE_VDROP,
                "power",
                &c.id,
                format!(
                    "circuit {} drops {:.2} % (limit {vd_max} %)",
                    c.id,
                    vd + sub_vd
                ),
            ));
        }
        if is_safety_circuit(b, c) {
            let mixed = c.devices.iter().any(|d| {
                b.devices.iter().any(|x| {
                    &x.id == d
                        && !matches!(
                            x.kind,
                            DeviceKind::EmergencyLight | DeviceKind::Isolator { .. }
                        )
                })
            });
            if mixed {
                findings.push(Finding::new(
                    &ELE_FIRE_CIRCUIT,
                    "power",
                    &c.id,
                    format!(
                        "circuit {} mixes emergency or fire devices with ordinary ones",
                        c.id
                    ),
                ));
            }
        }
        rows_by_board.entry(&c.board).or_default().push(CircuitRow {
            id: c.id.clone(),
            way: c.way,
            purpose: purpose_name(&c.purpose),
            device_a: c.protective_device_a,
            rcd: String::new(),
            cable_csa_mm2: csa,
            cable: cable_text(csa, 3),
            length_m: round(p.len, 1),
            far_end_m: round(p.far, 1),
            vd_pct: round(vd, 2),
            vd_with_submain_pct: round(vd + sub_vd, 2),
            connected_w: round(p.connected, 0),
            diversified_w: round(p.diversified, 0),
            design_a: round(p.design_a, 1),
            grouping: p.group,
            upsized: csa > min + 1e-9,
            devices: c.devices.len(),
        });
    }

    // RCD zones per board.
    let max_per = pack.value_or("electrical.rcd_max_circuits", 9.0).max(1.0) as usize;
    let min_zones = pack.value_or("electrical.rcd_zones_min", 2.0) as usize;
    for e in &boards {
        let mine: Vec<&Circuit> = {
            let mut v: Vec<&Circuit> = b.circuits.iter().filter(|c| c.board == e.id).collect();
            v.sort_by_key(|c| (c.way, c.id.clone()));
            v
        };
        let exempt: Vec<Id> = mine
            .iter()
            .filter(|c| is_safety_circuit(b, c))
            .map(|c| c.id.clone())
            .collect();
        let regular: Vec<&&Circuit> = mine.iter().filter(|c| !exempt.contains(&c.id)).collect();
        let (s30, s100): (Vec<&Circuit>, Vec<&Circuit>) =
            regular.iter().map(|c| **c).partition(|c| wants_30ma(b, c));
        let mut zones: Vec<(u32, Vec<Id>)> = Vec::new();
        for (ma, set) in [
            (pack.value_or("electrical.rcd_sockets_ma", 30.0) as u32, s30),
            (
                pack.value_or("electrical.rcd_lighting_ma", 100.0) as u32,
                s100,
            ),
        ] {
            if set.is_empty() {
                continue;
            }
            let groups = set.len().div_ceil(max_per);
            let base = set.len() / groups;
            let extra = set.len() % groups;
            let mut it = set.iter();
            for g in 0..groups {
                let n = base + usize::from(g < extra);
                zones.push((ma, it.by_ref().take(n).map(|c| c.id.clone()).collect()));
            }
        }
        if zones.len() < min_zones {
            let i = (0..zones.len()).max_by_key(|&i| zones[i].1.len());
            if let Some(i) = i
                && zones[i].1.len() >= 2
            {
                let at = zones[i].1.len() / 2;
                let half = zones[i].1.split_off(at);
                let ma = zones[i].0;
                zones.push((ma, half));
            }
        }
        if !mine.is_empty() && zones.len() < min_zones {
            findings.push(Finding::new(
                &ELE_RCD,
                "power",
                &e.id,
                format!(
                    "{} has {} RCD zone(s): at least {min_zones} are needed (add circuits or split them)",
                    e.id,
                    zones.len()
                ),
            ));
        }
        let out: Vec<RcdZone> = zones
            .into_iter()
            .enumerate()
            .map(|(i, (ma, circuits))| RcdZone {
                id: format!("{}-rcd{}", e.id, i + 1),
                ma,
                circuits,
            })
            .collect();
        if let Some(rows) = rows_by_board.get_mut(e.id.as_str()) {
            for r in rows.iter_mut() {
                r.rcd = out.iter().find(|z| z.circuits.contains(&r.id)).map_or_else(
                    || "none (EL-045)".into(),
                    |z| format!("{} ({} mA)", z.id, z.ma),
                );
            }
        }
        zones_by_board.insert(&e.id, (out, exempt));
    }

    // Board rows.
    let mut rows = Vec::new();
    let mut single = Vec::new();
    for e in &boards {
        let Some((ways, incomer, level)) = board_ways(b, &e.id) else {
            continue;
        };
        let mut circuits = rows_by_board.remove(e.id.as_str()).unwrap_or_default();
        circuits.sort_by_key(|r| (r.way, r.id.clone()));
        let is_main = Some(&e.id) == main_id.as_ref();
        let outgoing = if is_main { n_sub } else { 0 };
        let used = circuits.len() + outgoing;
        let spare = if ways == 0 {
            0.0
        } else {
            (f64::from(ways) - used as f64) / f64::from(ways) * 100.0
        };
        let want = pack.value_or("electrical.spare_pct", 10.0);
        if used as f64 > f64::from(ways) || spare + 1e-9 < want {
            findings.push(Finding::new(
                &ELE_SPARE,
                "power",
                &e.id,
                format!(
                    "{} uses {used} of {ways} ways: {spare:.0} % spare, {want:.0} % needed",
                    e.id
                ),
            ));
        }
        let own_connected: f64 = circuits.iter().map(|r| r.connected_w).sum();
        let (w, connected) = if is_main {
            (
                main_demand,
                own_connected + demand.values().map(|d| d / board_div).sum::<f64>(),
            )
        } else {
            (
                demand.get(e.id.as_str()).copied().unwrap_or(0.0),
                own_connected,
            )
        };
        let a = amps3(w);
        if a > f64::from(incomer) + 1e-9 {
            findings.push(Finding::new(
                &ELE_OVERLOAD,
                "power",
                &e.id,
                format!(
                    "{} diversified demand {a:.0} A exceeds its {incomer} A incomer",
                    e.id
                ),
            ));
        }
        let (zones, exempt) = zones_by_board.remove(e.id.as_str()).unwrap_or_default();
        single.push(SingleLineNode {
            board: e.id.clone(),
            parent: (!is_main).then(|| main_id.clone()).flatten(),
            incomer_a: incomer,
            submain: submains.get(e.id.as_str()).map(|s| s.cable.clone()),
            circuits: circuits
                .iter()
                .map(|r| (r.id.clone(), r.purpose.clone(), r.device_a, r.cable.clone()))
                .collect(),
        });
        rows.push(BoardRow {
            id: e.id.clone(),
            level,
            ways,
            incomer_a: incomer,
            used_ways: used,
            spare_pct: round(spare, 0),
            connected_w: round(connected, 0),
            demand_w: round(w, 0),
            demand_a: round(a, 1),
            submain: submains.get(e.id.as_str()).cloned(),
            rcd_zones: zones,
            rcd_exempt: exempt,
            circuits,
        });
    }

    // Demand benchmark (EL-117).
    let area: f64 = b
        .rooms
        .iter()
        .filter(|r| {
            !matches!(
                r.room_use,
                RoomUse::Roof | RoomUse::Terrace | RoomUse::Balcony
            ) && r.level != "site"
        })
        .map(|r| r.gross_area())
        .sum();
    let wm2 = if area > 0.0 { main_demand / area } else { 0.0 };
    let (lo, hi) = (
        pack.value_or("electrical.demand_min_w_m2", 30.0),
        pack.value_or("electrical.demand_max_w_m2", 80.0),
    );
    if main_demand > 0.0 && area > 0.0 && (wm2 < lo || wm2 > hi) {
        findings.push(Finding::new(
            &ELE_DEMAND,
            "power",
            main_id.as_deref().unwrap_or("main"),
            format!("demand {wm2:.0} W/m2 is outside the {lo:.0} to {hi:.0} W/m2 benchmark"),
        ));
    }
    let main_incomer = main_id
        .as_deref()
        .and_then(|m| board_ways(b, m))
        .map_or(0, |x| x.1);

    // Data home runs.
    let mut data = DataSummary::default();
    let max_data = pack.value_or("electrical.cat6_max_m", 90.0);
    if let Some(s) = b.systems.iter().find(|s| s.kind == SystemKind::Data)
        && let Some(src) = s.sources().next()
    {
        for n in &s.nodes {
            if let vastu_bim::NodeKind::Terminal { element } = &n.kind {
                data.outlets += 1;
                match path_len(s, src, &n.id) {
                    Some(l) => {
                        data.longest_m = data.longest_m.max(l);
                        data.total_m += l;
                        if l > max_data {
                            findings.push(Finding::new(
                                &ELE_DATA,
                                &s.id,
                                element,
                                format!("{element} is {l:.0} m from {src} (limit {max_data:.0} m)"),
                            ));
                        }
                    }
                    None => findings.push(Finding::new(
                        &ELE_DATA,
                        &s.id,
                        element,
                        format!("{element} has no route to {src}"),
                    )),
                }
            }
        }
        data.longest_m = round(data.longest_m, 1);
        data.total_m = round(data.total_m, 1);
    }

    findings.extend(crate::electrical_rules::check(b, pack));
    ElectricalReport {
        status: PRELIMINARY,
        note: crate::NOT_FOR_CONSTRUCTION,
        boards: rows,
        single_line: single,
        main_demand_w: round(main_demand, 0),
        main_demand_a: round(main_a, 1),
        main_incomer_a: main_incomer,
        floor_area_m2: round(area, 1),
        demand_w_per_m2: round(wm2, 1),
        data,
        circuit_length_m: round(circuit_len, 1),
        findings,
    }
}

/// Apply the sized cables to the building's circuits.
pub fn apply_sizes(b: &mut Building, report: &ElectricalReport) {
    for row in report.boards.iter().flat_map(|x| x.circuits.iter()) {
        if let Some(c) = b.circuits.iter_mut().find(|c| c.id == row.id) {
            c.cable = Some(SegmentSize::Cable {
                cores: 3,
                csa_mm2: row.cable_csa_mm2,
            });
        }
    }
}
