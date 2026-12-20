//! Device rules: sockets per room (EL-083, EL-084), no switches or sockets in wet rooms
//! (EL-076, EL-087), sockets at least 1 m from sinks (EL-078), kitchen switches at least 2 m
//! from the sink (EL-087). Paraphrased from the DoE rows in docs/VILLA-SPEC.md 5.7.

use crate::Finding;
use vastu_bim::{Building, DeviceKind, FixtureKind, Room, RoomUse, RulePack};
use vastu_core::{ELE_ROUTE, ELE_SOCKETS, ELE_WET};

/// Minimum double sockets for a room, or `None` when the room has no minimum.
pub fn min_double_sockets(r: &Room, pack: &RulePack) -> Option<f64> {
    Some(match r.room_use {
        RoomUse::Bedroom | RoomUse::MasterBedroom | RoomUse::MaidRoom => {
            pack.value_or("electrical.sockets_bedroom", 3.0)
        }
        RoomUse::Living | RoomUse::Family | RoomUse::Dining | RoomUse::Majlis => {
            pack.value_or("electrical.sockets_living", 4.0)
        }
        RoomUse::Entrance | RoomUse::Lobby | RoomUse::Corridor => {
            pack.value_or("electrical.sockets_hall", 1.0)
        }
        // Worktop length is not modelled, so only the base of EL-084 is checked.
        RoomUse::Kitchen => pack.value_or("electrical.sockets_kitchen", 2.0),
        _ => return None,
    })
}

fn near(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Run the device rules on every room.
pub fn check(b: &Building, pack: &RulePack) -> Vec<Finding> {
    let mut out = Vec::new();
    let sink_m = pack.value_or("electrical.socket_sink_m", 1.0);
    let sw_m = pack.value_or("electrical.switch_sink_m", 2.0);
    for r in &b.rooms {
        let devs: Vec<_> = b
            .devices
            .iter()
            .filter(|d| d.room.as_deref() == Some(r.id.as_str()))
            .collect();
        if let Some(min) = min_double_sockets(r, pack) {
            let have: f64 = devs
                .iter()
                .filter_map(|d| match d.kind {
                    DeviceKind::Socket { gangs, .. } => Some(f64::from(gangs.max(1)) / 2.0),
                    _ => None,
                })
                .sum();
            if have + 1e-9 < min {
                out.push(Finding::new(
                    &ELE_SOCKETS,
                    "power",
                    &r.id,
                    format!("{} has {have} of {min} double sockets", r.id),
                ));
            }
        }
        let wet = matches!(r.room_use, RoomUse::Bathroom | RoomUse::Wc);
        let sinks: Vec<_> = b
            .fixtures
            .iter()
            .filter(|f| {
                f.room == r.id && matches!(f.kind, FixtureKind::KitchenSink | FixtureKind::Basin)
            })
            .collect();
        let kitchen_sinks: Vec<_> = sinks
            .iter()
            .filter(|f| matches!(f.kind, FixtureKind::KitchenSink))
            .collect();
        for d in devs {
            match d.kind {
                DeviceKind::Switch { .. } | DeviceKind::Socket { .. } if wet => {
                    out.push(Finding::new(
                        &ELE_WET,
                        "power",
                        &d.id,
                        format!("{} is inside the wet room {} (EL-076, EL-087)", d.id, r.id),
                    ));
                }
                DeviceKind::Socket { .. } => {
                    if let Some(f) = sinks.iter().find(|f| near(f.position, d.position) < sink_m) {
                        out.push(Finding::new(
                            &ELE_WET,
                            "power",
                            &d.id,
                            format!(
                                "socket {} is {:.2} m from {} (needs {sink_m} m, EL-078)",
                                d.id,
                                near(f.position, d.position),
                                f.id
                            ),
                        ));
                    }
                }
                DeviceKind::Switch { .. } => {
                    if let Some(f) = kitchen_sinks
                        .iter()
                        .find(|f| near(f.position, d.position) < sw_m)
                    {
                        out.push(Finding::new(
                            &ELE_WET,
                            "power",
                            &d.id,
                            format!(
                                "switch {} is {:.2} m from {} (needs {sw_m} m, EL-087)",
                                d.id,
                                near(f.position, d.position),
                                f.id
                            ),
                        ));
                    }
                }
                _ => {}
            }
        }
    }
    // Power devices that sit on no circuit.
    for d in &b.devices {
        let power = matches!(
            d.kind,
            DeviceKind::Socket { .. }
                | DeviceKind::Light { .. }
                | DeviceKind::Isolator { .. }
                | DeviceKind::EmergencyLight
        );
        if power && !b.circuits.iter().any(|c| c.devices.contains(&d.id)) {
            out.push(Finding::new(
                &ELE_ROUTE,
                "power",
                &d.id,
                format!("{} is on no circuit", d.id),
            ));
        }
    }
    out
}
