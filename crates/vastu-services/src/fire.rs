//! Fire detection and alarm (preliminary; requires MEP engineer design and stamp).
//!
//! Detectors, call points and sounders are terminals of the fire alarm system fed from the
//! panel. The router builds a tree; [`fire_loop`](crate::fire_loop) then adds the Class A
//! return leg so the detection circuit closes into a loop (practice).
//!
//! Checks (practice, VILLA-SPEC 5.8; Civil Defence's approved design governs):
//! - smoke detectors in bedrooms, corridors and halls, living rooms, family rooms, dining
//!   rooms, majlis, stairs and stores; heat detectors in kitchens and laundries (`E-FIR-001`);
//! - every point of such a room within 7.5 m of a smoke detector or 5.3 m of a heat
//!   detector (`E-FIR-002`, rule-pack values);
//! - a manual call point in the entrance room and a sounder on every floor with detectors
//!   (`E-FIR-003`);
//! - the loop returns by a route of its own (`W-FIR-004`).
//!
//! PH 120 or MICC segregation of the cable is EL-098 and EL-099 (see `services.material.fire_alarm`).

use crate::checks::polyline;
use crate::space::inside;
use crate::{Finding, PRELIMINARY};
use serde::Serialize;
use std::collections::BTreeSet;
use vastu_bim::{Building, DeviceKind, P2, Room, RoomUse, RulePack, System, SystemKind};
use vastu_core::{FIR_CALLPOINT, FIR_COVERAGE, FIR_LOOP, FIR_SPACING};

/// Devices on the fire alarm system.
pub fn on_fire_alarm(kind: &DeviceKind) -> bool {
    matches!(
        kind,
        DeviceKind::SmokeDetector
            | DeviceKind::HeatDetector
            | DeviceKind::ManualCallPoint
            | DeviceKind::Sounder
    )
}

/// Detector type a room needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Smoke,
    Heat,
}

/// Detector a room of this use requires, if any.
pub fn need(r: &Room) -> Option<Need> {
    match r.room_use {
        RoomUse::Bedroom
        | RoomUse::MasterBedroom
        | RoomUse::MaidRoom
        | RoomUse::Corridor
        | RoomUse::Lobby
        | RoomUse::Living
        | RoomUse::Family
        | RoomUse::Dining
        | RoomUse::Majlis
        | RoomUse::Stair
        | RoomUse::Store => Some(Need::Smoke),
        RoomUse::Kitchen | RoomUse::Laundry => Some(Need::Heat),
        _ => None,
    }
}

/// Sample points of a room: a 0.5 m grid inside it plus its corners.
fn samples(r: &Room) -> Vec<P2> {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in &r.boundary {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let mut out: Vec<P2> = r.boundary.clone();
    let mut y = lo[1] + 0.25;
    while y < hi[1] {
        let mut x = lo[0] + 0.25;
        while x < hi[0] {
            if inside(&r.boundary, [x, y]) {
                out.push([x, y]);
            }
            x += 0.5;
        }
        y += 0.5;
    }
    out
}

/// Fire alarm design summary for `services.json`.
#[derive(Clone, Debug, Default, Serialize)]
pub struct FireReport {
    pub status: &'static str,
    pub smoke: usize,
    pub heat: usize,
    pub call_points: usize,
    pub sounders: usize,
    pub rooms_needing_detectors: usize,
    pub rooms_covered: usize,
    pub loop_out_m: f64,
    pub loop_return_m: f64,
    /// Share of the return leg that lies on the outgoing route, percent.
    pub loop_shared_pct: f64,
    pub findings: Vec<Finding>,
}

/// Coverage, call point, sounder and loop checks.
pub fn report(b: &Building, pack: &RulePack) -> FireReport {
    let r_smoke = pack.value_or("fire.smoke_radius_m", 7.5);
    let r_heat = pack.value_or("fire.heat_radius_m", 5.3);
    let mut f = FireReport {
        status: PRELIMINARY,
        ..Default::default()
    };
    let count = |pred: fn(&DeviceKind) -> bool| b.devices.iter().filter(|d| pred(&d.kind)).count();
    f.smoke = count(|k| matches!(k, DeviceKind::SmokeDetector));
    f.heat = count(|k| matches!(k, DeviceKind::HeatDetector));
    f.call_points = count(|k| matches!(k, DeviceKind::ManualCallPoint));
    f.sounders = count(|k| matches!(k, DeviceKind::Sounder));
    for r in &b.rooms {
        let Some(n) = need(r) else { continue };
        f.rooms_needing_detectors += 1;
        let (want, radius, name): (fn(&DeviceKind) -> bool, f64, &str) = match n {
            Need::Smoke => (|k| matches!(k, DeviceKind::SmokeDetector), r_smoke, "smoke"),
            Need::Heat => (|k| matches!(k, DeviceKind::HeatDetector), r_heat, "heat"),
        };
        let det: Vec<P2> = b
            .devices
            .iter()
            .filter(|d| d.room.as_deref() == Some(r.id.as_str()) && want(&d.kind))
            .map(|d| d.position)
            .collect();
        if det.is_empty() {
            f.findings.push(Finding::new(
                &FIR_COVERAGE,
                "fire_alarm",
                &r.id,
                format!("{} ({:?}) has no {name} detector", r.id, r.room_use),
            ));
            continue;
        }
        let worst = samples(r)
            .iter()
            .map(|s| {
                det.iter()
                    .map(|d| ((s[0] - d[0]).powi(2) + (s[1] - d[1]).powi(2)).sqrt())
                    .fold(f64::MAX, f64::min)
            })
            .fold(0.0, f64::max);
        if worst > radius + 1e-9 {
            f.findings.push(Finding::new(
                &FIR_SPACING,
                "fire_alarm",
                &r.id,
                format!("a point of {} is {worst:.1} m from the nearest {name} detector (limit {radius} m)", r.id),
            ));
        } else {
            f.rooms_covered += 1;
        }
    }
    // Call point at the entrance, sounder per floor.
    let entrance_ok = b.rooms.iter().any(|r| {
        matches!(r.room_use, RoomUse::Entrance)
            && b.devices.iter().any(|d| {
                d.room.as_deref() == Some(r.id.as_str())
                    && matches!(d.kind, DeviceKind::ManualCallPoint)
            })
    });
    if !entrance_ok
        && b.rooms
            .iter()
            .any(|r| matches!(r.room_use, RoomUse::Entrance))
    {
        f.findings.push(Finding::new(
            &FIR_CALLPOINT,
            "fire_alarm",
            "entrance",
            "no manual call point in the entrance room".into(),
        ));
    }
    // Floors that hold rooms needing detectors.
    let levels: BTreeSet<&str> = b
        .rooms
        .iter()
        .filter(|r| need(r).is_some())
        .map(|r| r.level.as_str())
        .collect();
    for l in levels {
        let has = b
            .devices
            .iter()
            .any(|d| matches!(d.kind, DeviceKind::Sounder) && b.device_level(d) == Some(l));
        if !has {
            f.findings.push(Finding::new(
                &FIR_CALLPOINT,
                "fire_alarm",
                l,
                format!("level {l} has detector rooms but no sounder"),
            ));
        }
    }
    if let Some(s) = b.systems.iter().find(|s| s.kind == SystemKind::FireAlarm) {
        let (out, ret, shared) = loop_lengths(s);
        f.loop_out_m = out;
        f.loop_return_m = ret;
        f.loop_shared_pct = shared;
        if !s.nodes.is_empty() && !s.segments.is_empty() && (ret == 0.0 || shared > 50.0) {
            f.findings.push(Finding::new(
                &FIR_LOOP,
                &s.id,
                &s.id,
                if ret == 0.0 {
                    "the detection circuit has no return leg (not a Class A loop)".into()
                } else {
                    format!(
                        "the return leg shares {shared:.0} % of its length with the outgoing route"
                    )
                },
            ));
        }
    }
    f
}

type Cell = [i64; 3];

fn cells(pts: &[[f64; 3]]) -> Vec<Cell> {
    let mut out = Vec::new();
    for w in pts.windows(2) {
        let d = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let n = ((l / 0.1).ceil() as usize).max(1);
        for i in 0..=n {
            let t = i as f64 / n as f64;
            out.push([
                ((w[0][0] + d[0] * t) * 10.0).floor() as i64,
                ((w[0][1] + d[1] * t) * 10.0).floor() as i64,
                ((w[0][2] + d[2] * t) / 0.2).round() as i64,
            ]);
        }
    }
    out
}

/// Outgoing length, return length (segment `loop_return`) and the share of the return that
/// lies on the outgoing route, percent.
pub fn loop_lengths(s: &System) -> (f64, f64, f64) {
    let len = |p: &[[f64; 3]]| -> f64 {
        p.windows(2)
            .map(|w| {
                ((w[1][0] - w[0][0]).powi(2)
                    + (w[1][1] - w[0][1]).powi(2)
                    + (w[1][2] - w[0][2]).powi(2))
                .sqrt()
            })
            .sum()
    };
    let mut out_cells: BTreeSet<Cell> = BTreeSet::new();
    let (mut out, mut ret) = (0.0, 0.0);
    let mut ret_cells = Vec::new();
    for seg in &s.segments {
        let Some(p) = polyline(s, seg) else { continue };
        if seg.id == "loop_return" {
            ret += len(&p);
            ret_cells.extend(cells(&p));
        } else {
            out += len(&p);
            out_cells.extend(cells(&p));
        }
    }
    let shared = if ret_cells.is_empty() {
        0.0
    } else {
        ret_cells.iter().filter(|c| out_cells.contains(*c)).count() as f64 / ret_cells.len() as f64
            * 100.0
    };
    (
        (out * 10.0).round() / 10.0,
        (ret * 10.0).round() / 10.0,
        (shared * 10.0).round() / 10.0,
    )
}
