//! Which elements a system serves, and where each connects.

use crate::{drainage, electrical, fire, hvac, plumbing};
use std::collections::{BTreeMap, BTreeSet};
use vastu_bim::{Building, DeviceKind, Id, P3, SystemKind};

/// Whether the element `id` (fixture, device or equipment) connects to systems of `kind`
/// by its kind. Explicit `connections` on fixtures and equipment also count.
pub fn connects(b: &Building, id: &str, kind: SystemKind) -> bool {
    if let Some(f) = b.fixtures.iter().find(|f| f.id == id) {
        if f.connections.iter().any(|c| c.system == kind) {
            return true;
        }
        return match kind {
            SystemKind::ColdWater => plumbing::takes_cold(&f.kind),
            SystemKind::HotWater => plumbing::takes_hot(&f.kind),
            SystemKind::Drainage => drainage::discharges(&f.kind),
            SystemKind::Vent => drainage::needs_vent(&f.kind),
            _ => false,
        };
    }
    if let Some(e) = b.equipment.iter().find(|e| e.id == id) {
        if e.connections.iter().any(|c| c.system == kind) {
            return true;
        }
        return match kind {
            SystemKind::ColdWater => plumbing::equipment_takes_cold(&e.kind),
            SystemKind::Drainage => drainage::is_chamber(&e.kind),
            SystemKind::Refrigerant | SystemKind::Condensate => hvac::is_indoor_unit(&e.kind),
            SystemKind::Power => electrical::is_board(&e.kind),
            _ => false,
        };
    }
    // --- HVAC block (w22-hvac): diffusers and grilles ---
    if let Some(d) = b.devices.iter().find(|d| d.id == id)
        && hvac::is_air_terminal(&d.kind)
    {
        return matches!(
            (&d.kind, kind),
            (
                DeviceKind::Diffuser { supply: true, .. },
                SystemKind::HvacSupply
            ) | (
                DeviceKind::Diffuser { supply: false, .. },
                SystemKind::HvacReturn
            )
        );
    }
    // --- end HVAC block ---
    if let Some(d) = b.devices.iter().find(|d| d.id == id) {
        return match kind {
            SystemKind::Data => electrical::is_data(&d.kind),
            SystemKind::FireAlarm => fire::on_fire_alarm(&d.kind),
            _ => false,
        };
    }
    false
}

fn elevation(b: &Building, level: &str) -> Option<f64> {
    b.levels.iter().find(|l| l.id == level).map(|l| l.elevation)
}

/// Offset of the supply (+x) and return (-x) duct spigots from the centre of a ducted indoor
/// unit, in its own frame, metres (practice).
pub const AHU_SPIGOT: f64 = 0.35;
/// Offset of the refrigerant (+y) and condensate (-y) connections of an indoor unit, in its
/// own frame, metres (practice).
pub const AHU_PIPES: f64 = 0.15;

/// Level and absolute position where `id` connects to a system of `kind`. Fixtures use their
/// explicit connection for that kind, else the practice heights in [`plumbing`] (drainage
/// and vents connect at floor level); devices and equipment connect at their own position,
/// or at an explicit equipment connection, or (indoor units) at [`AHU_SPIGOT`] and
/// [`AHU_PIPES`].
pub fn connection_point(b: &Building, id: &str, kind: SystemKind) -> Option<(Id, P3)> {
    if let Some(f) = b.fixtures.iter().find(|f| f.id == id) {
        let level = &b.rooms.iter().find(|r| r.id == f.room)?.level;
        let z0 = elevation(b, level)?;
        if let Some(c) = f.connections.iter().find(|c| c.system == kind) {
            let a = f.rotation_deg.to_radians();
            let (s, co) = vastu_math::sin_cos(a);
            let [x, y, z] = c.at;
            let p = [
                f.position[0] + x * co - y * s,
                f.position[1] + x * s + y * co,
                z0 + z,
            ];
            return Some((level.clone(), p));
        }
        let h = match kind {
            SystemKind::ColdWater | SystemKind::HotWater => plumbing::supply_height(&f.kind),
            _ => 0.0,
        };
        return Some((level.clone(), [f.position[0], f.position[1], z0 + h]));
    }
    if let Some(e) = b.equipment.iter().find(|e| e.id == id) {
        let z0 = elevation(b, &e.level)?;
        let [x, y, z] = e.position;
        // Coordination (w24-svc-coord): explicit equipment connections, and separate supply
        // and return spigots on ducted indoor units (practice), so the two ducts leave the
        // unit apart instead of from one point.
        let offset = match e.connections.iter().find(|c| c.system == kind) {
            Some(c) => Some((c.at[0], c.at[1], z0 + c.at[2])),
            None => match (&e.kind, kind) {
                (vastu_bim::EquipmentKind::AcIndoor { .. }, SystemKind::HvacSupply) => {
                    Some((AHU_SPIGOT, 0.0, z0 + z))
                }
                (vastu_bim::EquipmentKind::AcIndoor { .. }, SystemKind::HvacReturn) => {
                    Some((-AHU_SPIGOT, 0.0, z0 + z))
                }
                (vastu_bim::EquipmentKind::AcIndoor { .. }, SystemKind::Refrigerant) => {
                    Some((0.0, AHU_PIPES, z0 + z))
                }
                (vastu_bim::EquipmentKind::AcIndoor { .. }, SystemKind::Condensate) => {
                    Some((0.0, -AHU_PIPES, z0 + z))
                }
                _ => None,
            },
        };
        if let Some((dx, dy, zc)) = offset {
            let (s, co) = vastu_math::sin_cos(e.rotation_deg.to_radians());
            return Some((
                e.level.clone(),
                [x + dx * co - dy * s, y + dx * s + dy * co, zc],
            ));
        }
        return Some((e.level.clone(), [x, y, z0 + z]));
    }
    let d = b.devices.iter().find(|d| d.id == id)?;
    let level = b.device_level(d)?;
    let z0 = elevation(b, level)?;
    Some((level.into(), [d.position[0], d.position[1], z0 + d.height]))
}

fn distance(a: P3, b: P3) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// Terminals of every auto system, by system id.
///
/// A system's explicit `terminals` win. Otherwise it serves every element whose kind
/// connects to the system kind ([`connects`]) and that is neither one of its sources nor
/// listed by another system of the same kind. When several systems of one kind serve by
/// kind, each element goes to the system with the nearest source (ties: system order).
pub fn terminals(b: &Building) -> BTreeMap<Id, Vec<Id>> {
    let mut out: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
    let ids: Vec<&str> = b
        .fixtures
        .iter()
        .map(|f| f.id.as_str())
        .chain(b.equipment.iter().map(|e| e.id.as_str()))
        .chain(b.devices.iter().map(|d| d.id.as_str()))
        .collect();
    for s in b
        .systems
        .iter()
        .filter(|s| s.auto && !s.terminals.is_empty())
    {
        out.insert(s.id.clone(), s.terminals.clone());
    }
    let kinds: BTreeSet<SystemKind> = b.systems.iter().map(|s| s.kind).collect();
    for kind in kinds {
        let of_kind: Vec<_> = b.systems.iter().filter(|s| s.kind == kind).collect();
        let claimed: BTreeSet<&str> = of_kind
            .iter()
            .flat_map(|s| s.terminals.iter().map(String::as_str).chain(s.sources()))
            .collect();
        let by_kind: Vec<_> = of_kind
            .iter()
            .filter(|s| s.auto && s.terminals.is_empty())
            .collect();
        if by_kind.is_empty() {
            continue;
        }
        for &id in &ids {
            if claimed.contains(id) || !connects(b, id, kind) {
                continue;
            }
            let Some((_, at)) = connection_point(b, id, kind) else {
                continue;
            };
            let mut best: Option<(f64, &Id)> = None;
            for s in &by_kind {
                let d = s
                    .nodes
                    .iter()
                    .filter(|n| matches!(n.kind, vastu_bim::NodeKind::Source { .. }))
                    .map(|n| distance(n.position, at))
                    .fold(f64::INFINITY, f64::min);
                if best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, &s.id));
                }
            }
            if let Some((_, sid)) = best {
                out.entry(sid.clone()).or_default().push(id.into());
            }
        }
    }
    out
}
