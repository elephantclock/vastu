//! Services sections of the bill: pipework, pipe fittings, ductwork, cabling, containment,
//! insulation, and terminals and equipment by system.
//!
//! Conventions (practice allowances, not cited from a standard):
//! - Lengths are measured along segment routes (and circuit routes), centreline, net.
//! - Fittings are counted by the shared take-off in `vastu_services::takeoff`: a bend at each
//!   change of direction over 5 degrees, `degree - 2` tees at each node with three or more
//!   segments. Couplings, valves, clips and supports are not counted.
//! - Ducts: sheet area = perimeter x length, no allowance for flanges, joints or waste.
//! - Cables: circuit route length plus [`CABLE_BOARD_TAIL_M`] at the board and
//!   [`CABLE_DEVICE_TAIL_M`] per device served, then [`CABLE_WASTE`] waste.
//!   Cable systems with unsized segments (sub-mains, data, fire alarm) are measured by
//!   material with "size not set".
//! - Containment (conduit or trunking) = [`CONTAINMENT_FACTOR`] x measured cable route length.
//! - Insulation: hot water and refrigerant pipes, measured as pipe length.
//!
//! Preliminary: requires MEP engineer design and stamp. Estimates only. Not for construction:
//! requires review and stamp by a licensed engineer.

use super::{device_name, equipment_name, fixture_name};
use crate::structural::Row;
use std::collections::BTreeMap;
use vastu_bim::{Building, NodeKind, SegmentSize, System, SystemKind};
use vastu_services::takeoff::{self, FittingKind};

/// Practice allowance of cable at the board end of each circuit, metres.
pub const CABLE_BOARD_TAIL_M: f64 = 1.5;
/// Practice allowance of cable per device served (drop and termination), metres.
pub const CABLE_DEVICE_TAIL_M: f64 = 0.5;
/// Practice cable waste factor.
pub const CABLE_WASTE: f64 = 0.10;
/// Containment length as a fraction of cable route length (practice).
pub const CONTAINMENT_FACTOR: f64 = 1.0;

pub(crate) const SECTION_NAMES: [&str; 7] = [
    "Services: pipework",
    "Services: pipe fittings",
    "Services: ductwork",
    "Services: cabling",
    "Services: containment",
    "Services: insulation",
    "Services: terminals and equipment",
];

const PIPE: usize = 0;
const FIT: usize = 1;
const DUCT: usize = 2;
const CABLE: usize = 3;
const CONT: usize = 4;
const INS: usize = 5;
const TERM: usize = 6;

type Key = (usize, String, String);
type Acc = (&'static str, f64, Vec<String>);

#[derive(Default)]
struct Rows(BTreeMap<Key, Acc>);

impl Rows {
    fn add(&mut self, s: usize, key: String, desc: String, unit: &'static str, q: f64, src: &str) {
        let e = self.0.entry((s, key, desc)).or_insert((unit, 0.0, vec![]));
        e.1 += q;
        e.2.push(src.to_owned());
    }
}

fn mm(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn size_text(s: &Option<SegmentSize>) -> String {
    match s {
        Some(SegmentSize::Pipe { nominal_mm }) => format!("{} mm", mm(*nominal_mm)),
        Some(SegmentSize::Duct {
            width_mm,
            height_mm,
        }) => format!("{} x {} mm", mm(*width_mm), mm(*height_mm)),
        Some(SegmentSize::RoundDuct { diameter_mm }) => format!("dia {} mm", mm(*diameter_mm)),
        Some(SegmentSize::Cable { cores, csa_mm2 }) => format!("{cores}C x {} mm2", mm(*csa_mm2)),
        None => "size not set".into(),
    }
}

/// Sort key for a size: numeric so 9.52 sorts before 15.88.
fn size_key(s: &Option<SegmentSize>) -> String {
    format!("{:09.2}", s.as_ref().map_or(0.0, takeoff::size_mm))
}

fn is_cable_kind(k: SystemKind) -> bool {
    matches!(
        k,
        SystemKind::Power | SystemKind::Lighting | SystemKind::Data | SystemKind::FireAlarm
    )
}

fn is_duct_kind(k: SystemKind) -> bool {
    matches!(k, SystemKind::HvacSupply | SystemKind::HvacReturn)
}

fn insulated(k: SystemKind) -> bool {
    matches!(k, SystemKind::HotWater | SystemKind::Refrigerant)
}

fn piece_len(p: &takeoff::Piece) -> f64 {
    p.length()
}

fn system_rows(r: &mut Rows, sys: &System) {
    let mat: BTreeMap<&str, &str> = sys
        .segments
        .iter()
        .map(|s| (s.id.as_str(), s.material.as_str()))
        .collect();
    let sizes: BTreeMap<&str, &Option<SegmentSize>> = sys
        .segments
        .iter()
        .map(|s| (s.id.as_str(), &s.size))
        .collect();
    for p in takeoff::pieces(sys) {
        let len = piece_len(&p);
        let material = mat.get(p.segment.as_str()).copied().unwrap_or("");
        let size = sizes.get(p.segment.as_str()).copied().unwrap_or(&None);
        let src = format!("{}:{}", sys.id, p.segment);
        if is_cable_kind(sys.kind) {
            let d = format!(
                "Cable {material}, {}, system {} (sub-main or low-voltage run)",
                size_text(size),
                sys.id
            );
            let k = format!("{}|{}|{material}", sys.id, size_key(size));
            r.add(CABLE, k.clone(), d, "m", len, &src);
            r.add(
                CONT,
                k,
                format!("Containment allowance, system {} cable runs", sys.id),
                "m",
                len * CONTAINMENT_FACTOR,
                &src,
            );
        } else if is_duct_kind(sys.kind) {
            let (area_per_m, label) = match size {
                Some(SegmentSize::Duct {
                    width_mm,
                    height_mm,
                }) => (2.0 * (width_mm + height_mm) / 1000.0, size_text(size)),
                Some(SegmentSize::RoundDuct { diameter_mm }) => {
                    (std::f64::consts::PI * diameter_mm / 1000.0, size_text(size))
                }
                _ => (0.0, size_text(size)),
            };
            let k = format!("{}|{}", sys.id, size_key(size));
            let d = format!("Duct {material}, {label}, system {}", sys.id);
            r.add(
                DUCT,
                format!("{k}|a"),
                format!("{d}, length"),
                "m",
                len,
                &src,
            );
            r.add(
                DUCT,
                format!("{k}|b"),
                format!("{d}, sheet area (perimeter x length)"),
                "m2",
                len * area_per_m,
                &src,
            );
        } else {
            let d = format!("Pipe {material}, {}, system {}", size_text(size), sys.id);
            let k = format!("{}|{}|{material}", sys.id, size_key(size));
            r.add(PIPE, k.clone(), d, "m", len, &src);
            if insulated(sys.kind) {
                let d = format!(
                    "Insulation to {} {}, {}, system {}",
                    sys.kind_name(),
                    material,
                    size_text(size),
                    sys.id
                );
                r.add(INS, k, d, "m", len, &src);
            }
        }
    }
    if !is_cable_kind(sys.kind) {
        for f in takeoff::fittings(sys) {
            let what = match (f.kind, is_duct_kind(sys.kind)) {
                (FittingKind::Bend, false) => "Pipe bend",
                (FittingKind::Tee, false) => "Pipe tee",
                (FittingKind::Bend, true) => "Duct bend",
                (FittingKind::Tee, true) => "Duct tee",
            };
            let m = f
                .segments
                .first()
                .and_then(|s| mat.get(s.as_str()))
                .copied()
                .unwrap_or("");
            let d = format!("{what} {m}, {}, system {}", size_text(&f.size), sys.id);
            let k = format!("{}|{what}|{}", sys.id, size_key(&f.size));
            r.add(FIT, k, d, "nr", 1.0, &format!("{}:{}", sys.id, f.id));
        }
    }
}

trait KindName {
    fn kind_name(&self) -> &'static str;
}

impl KindName for System {
    fn kind_name(&self) -> &'static str {
        match self.kind {
            SystemKind::HotWater => "hot water pipe",
            SystemKind::Refrigerant => "refrigerant pipe",
            _ => "pipe",
        }
    }
}

fn element_name(b: &Building, id: &str) -> String {
    if let Some(f) = b.fixtures.iter().find(|f| f.id == id) {
        return fixture_name(&f.kind);
    }
    if let Some(d) = b.devices.iter().find(|d| d.id == id) {
        return device_name(d);
    }
    if let Some(e) = b.equipment.iter().find(|e| e.id == id) {
        return equipment_name(e);
    }
    format!("Element {id}")
}

fn circuit_rows(r: &mut Rows, b: &Building) {
    for c in &b.circuits {
        let pieces = takeoff::polyline_pieces(&c.route);
        let route: f64 = pieces.iter().map(|(a, z)| dist(*a, *z)).sum();
        let size = c.cable.clone();
        let k = format!("circuits|{}", size_key(&size));
        let name = format!("Cable LSZH, {}, final circuits", size_text(&size));
        let tails = CABLE_BOARD_TAIL_M + CABLE_DEVICE_TAIL_M * c.devices.len() as f64;
        r.add(
            CABLE,
            format!("{k}|a"),
            format!("{name}, route length"),
            "m",
            route,
            &c.id,
        );
        r.add(
            CABLE,
            format!("{k}|b"),
            format!("{name}, allowance for board tail, device drops and terminations"),
            "m",
            tails,
            &c.id,
        );
        r.add(
            CABLE,
            format!("{k}|c"),
            format!("{name}, waste allowance {:.0}%", CABLE_WASTE * 100.0),
            "m",
            (route + tails) * CABLE_WASTE,
            &c.id,
        );
        r.add(
            CONT,
            "circuits".into(),
            "Containment allowance, final circuit routes (conduit or trunking)".into(),
            "m",
            route * CONTAINMENT_FACTOR,
            &c.id,
        );
    }
}

fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The services rows, sections indexed within [`SECTION_NAMES`].
pub(crate) fn rows(b: &Building) -> Vec<Row> {
    let mut r = Rows::default();
    for sys in &b.systems {
        system_rows(&mut r, sys);
        for n in &sys.nodes {
            let id = match &n.kind {
                NodeKind::Source { element } | NodeKind::Terminal { element } => element,
                _ => continue,
            };
            let role = if matches!(n.kind, NodeKind::Source { .. }) {
                "source"
            } else {
                "terminal"
            };
            let d = format!("{} on {}: {}", role, sys.id, element_name(b, id));
            r.add(TERM, format!("{}|{role}", sys.id), d, "nr", 1.0, id);
        }
    }
    circuit_rows(&mut r, b);
    r.0.into_iter()
        .map(|((s, _, d), (u, q, src))| (s, d, u, q, src))
        .collect()
}

/// Notes describing the allowances and conventions behind the services sections.
pub(crate) fn notes() -> Vec<String> {
    vec![
        "Services: Preliminary: requires MEP engineer design and stamp.".into(),
        format!(
            "Services cables: circuit route + {CABLE_BOARD_TAIL_M} m board tail + {CABLE_DEVICE_TAIL_M} m per device + {:.0}% waste (practice allowances).",
            CABLE_WASTE * 100.0
        ),
        format!(
            "Services containment: {CONTAINMENT_FACTOR} x cable route length (practice allowance)."
        ),
        "Services fittings: bends over 5 degrees and tees counted from the network; valves, couplings and supports are not counted.".into(),
        "Services insulation: hot water and refrigerant pipe length; thickness not specified.".into(),
    ]
}
