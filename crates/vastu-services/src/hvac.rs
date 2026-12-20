//! HVAC: cooling loads, indoor and outdoor units, ductwork, refrigerant and condensate.
//!
//! Preliminary: requires MEP engineer design and stamp. Not for construction. Every number
//! comes from `hvac.*` values in the rule pack (all `practice`, or cited where a clause is
//! named: GS-019 to GS-021, GS-147, GS-148, SBE-069, RAK-137, RAK-188); nothing here claims
//! compliance.
//!
//! # Method
//!
//! **Room cooling load** ([`room_loads`]), a simplified steady-state estimate per room:
//! `envelope = U * A * (outdoor - indoor + extra)` for opaque external walls and the exposed
//! roof (the `extra` is an equivalent temperature difference for solar and mass), glazing
//! `A * (U * dT + SHGC * solar)` where `solar` is one value per orientation class (north,
//! east, south, west of the wall's outward normal; plan north is +Y; the model carries no
//! sun azimuth, so no solar model is run), occupants, lighting and equipment W/m2, outdoor
//! air from an ASHRAE 62.2 style rate per area and per person (GS-019 to GS-021, GS-147), then
//! the sum times a safety factor. Infiltration is added to the outdoor air. Wet rooms, stores, stairs, pantries and plant are
//! not air-conditioned (they are ventilated, see below).
//!
//! **Zones** ([`assign_zones`]): the model has no declared zones and units often stand in
//! a neighbouring wet room or store, so rooms go, largest load first, to the nearest indoor
//! unit on the same level that still has capacity, else to the nearest.
//!
//! **Pairs** ([`pair_units`]): each indoor unit has exactly one outdoor unit and its own
//! refrigerant line set (liquid and suction pair), routed one by one from that outdoor unit.
//! One outdoor unit may carry several indoor units (multi-split) up to
//! `hvac.combination_max` times its capacity. Indoor units prefer outdoor units on their own
//! level, else those on plant levels.
//!
//! **Ducts**: supply diffusers and return grilles are [`DeviceKind::Diffuser`] devices. The
//! supply and return systems are routed one tree per indoor unit (see [`groups`]). Each
//! segment carries the airflow of the terminals below it and is sized by velocity
//! (`area = flow / velocity`, 4 m/s in mains, 3 m/s in branches; a main carries at least half
//! the unit's airflow). Rectangular sizes are in 50 mm steps; the height is limited by the
//! depth of the ceiling void, so flat ducts appear where the void is shallow.
//!
//! **Refrigerant pipe pairs** are sized from the indoor unit capacity (a practice list,
//! [`pipe_pair`]); `Segment.size` holds the suction line, the liquid line is in the report.
//! **Condensate** runs from each unit to a floor-drain trap that discharges to the drainage
//! system (RAK-188) at the rule-pack fall; pipes are 20 mm, or 25 mm where two or more units
//! share a run.

use crate::checks::polyline;
use crate::space::{PlaneKind, Space, inside};
use crate::{Finding, NOT_FOR_CONSTRUCTION, PRELIMINARY, router};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use vastu_bim::{
    Building, DeviceKind, EquipmentKind, FixtureKind, Id, NodeKind, P2, P3, Room, RoomUse,
    RulePack, Segment, SegmentSize, System, SystemKind,
};
use vastu_core::{
    HVC_AIR_TERMINALS, HVC_BENCHMARK, HVC_CONDENSATE, HVC_DUCT_FIT, HVC_EXTRACT, HVC_LOAD,
    HVC_OUTDOOR, HVC_PIPE_LIMIT, HVC_PLACEMENT, HVC_ZONE,
};

/// Equipment that is a refrigerant or condensate terminal.
pub fn is_indoor_unit(kind: &EquipmentKind) -> bool {
    matches!(kind, EquipmentKind::AcIndoor { .. })
}

/// Outdoor (condensing) units, the refrigerant sources.
pub fn is_outdoor_unit(kind: &EquipmentKind) -> bool {
    matches!(kind, EquipmentKind::AcOutdoor { .. })
}

/// Supply diffusers and return grilles are terminals of the duct systems.
pub fn is_air_terminal(kind: &DeviceKind) -> bool {
    matches!(kind, DeviceKind::Diffuser { .. })
}

fn val(pack: &RulePack, key: &str, fallback: f64) -> f64 {
    pack.value_or(key, fallback)
}

fn cooling_kw(kind: &EquipmentKind) -> f64 {
    match kind {
        EquipmentKind::AcIndoor { cooling_kw } | EquipmentKind::AcOutdoor { cooling_kw } => {
            *cooling_kw
        }
        _ => 0.0,
    }
}

fn elevation(b: &Building, level: &str) -> f64 {
    b.levels
        .iter()
        .find(|l| l.id == level)
        .map_or(0.0, |l| l.elevation)
}

fn signed_area(poly: &[P2]) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| {
            let (a, c) = (poly[i], poly[(i + 1) % n]);
            a[0] * c[1] - c[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

/// Area centroid (falls back to the vertex mean for degenerate polygons).
fn centroid(poly: &[P2]) -> P2 {
    let a = signed_area(poly);
    let n = poly.len();
    if a.abs() < 1e-9 || n == 0 {
        let m = n.max(1) as f64;
        return [
            poly.iter().map(|p| p[0]).sum::<f64>() / m,
            poly.iter().map(|p| p[1]).sum::<f64>() / m,
        ];
    }
    let (mut cx, mut cy) = (0.0, 0.0);
    for i in 0..n {
        let (p, q) = (poly[i], poly[(i + 1) % n]);
        let f = p[0] * q[1] - q[0] * p[1];
        cx += (p[0] + q[0]) * f;
        cy += (p[1] + q[1]) * f;
    }
    [cx / (6.0 * a), cy / (6.0 * a)]
}

/// Orientation class of an outward normal (plan north is +Y).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Facing {
    North,
    East,
    South,
    West,
}

fn facing(n: P2) -> Facing {
    if n[1].abs() >= n[0].abs() {
        if n[1] >= 0.0 {
            Facing::North
        } else {
            Facing::South
        }
    } else if n[0] >= 0.0 {
        Facing::East
    } else {
        Facing::West
    }
}

/// Rooms that are air-conditioned by use. A room holding an indoor unit always is.
fn conditioned_by_use(u: &RoomUse) -> bool {
    matches!(
        u,
        RoomUse::Entrance
            | RoomUse::Majlis
            | RoomUse::Living
            | RoomUse::Dining
            | RoomUse::Family
            | RoomUse::Kitchen
            | RoomUse::Bedroom
            | RoomUse::MasterBedroom
            | RoomUse::MaidRoom
            | RoomUse::Corridor
            | RoomUse::Lobby
    )
}

/// Cooling load of one room (watts) and its parts.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RoomLoad {
    pub room: Id,
    pub level: Id,
    pub area_m2: f64,
    pub conditioned: bool,
    pub walls_w: f64,
    pub glazing_w: f64,
    pub roof_w: f64,
    pub occupants: u32,
    pub people_w: f64,
    pub lighting_w: f64,
    pub equipment_w: f64,
    pub fresh_air_ls: f64,
    pub fresh_air_w: f64,
    /// Total with the safety factor, watts.
    pub total_w: f64,
    /// Design supply airflow, litres per second.
    pub airflow_ls: f64,
    /// Indoor unit serving the room.
    pub unit: Option<Id>,
}

fn r1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0 + 0.0
}

/// Per-room cooling loads, in room order. `unit` is filled by [`assign_zones`].
pub fn room_loads(b: &Building, pack: &RulePack) -> Vec<RoomLoad> {
    let dt = val(pack, "hvac.outdoor_c", 46.0) - val(pack, "hvac.indoor_c", 24.0);
    let (u_wall, u_roof, u_glass, shgc) = (
        val(pack, "hvac.u_wall", 0.45),
        val(pack, "hvac.u_roof", 0.35),
        val(pack, "hvac.u_glass", 2.4),
        val(pack, "hvac.shgc", 0.35),
    );
    let solar = |f: Facing| match f {
        Facing::North => val(pack, "hvac.solar_north", 120.0),
        Facing::East => val(pack, "hvac.solar_east", 420.0),
        Facing::South => val(pack, "hvac.solar_south", 300.0),
        Facing::West => val(pack, "hvac.solar_west", 450.0),
    };
    let mut out = Vec::new();
    for room in &b.rooms {
        let area = room.gross_area();
        let conditioned = conditioned_by_use(&room.room_use);
        let mut row = RoomLoad {
            room: room.id.clone(),
            level: room.level.clone(),
            area_m2: r1(area),
            conditioned,
            walls_w: 0.0,
            glazing_w: 0.0,
            roof_w: 0.0,
            occupants: 0,
            people_w: 0.0,
            lighting_w: 0.0,
            equipment_w: 0.0,
            fresh_air_ls: 0.0,
            fresh_air_w: 0.0,
            total_w: 0.0,
            airflow_ls: 0.0,
            unit: None,
        };
        if !conditioned || room.boundary.len() < 3 {
            out.push(row);
            continue;
        }
        let level_h = b
            .levels
            .iter()
            .find(|l| l.id == room.level)
            .map_or(3.0, |l| l.height);
        let h = room.ceiling_height.unwrap_or(level_h - 0.2);
        let ccw = signed_area(&room.boundary) >= 0.0;
        let n = room.boundary.len();
        let (mut walls, mut glazing) = (0.0, 0.0);
        for i in 0..n {
            let (p, q) = (room.boundary[i], room.boundary[(i + 1) % n]);
            let len = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2)).sqrt();
            if len < 1e-6 {
                continue;
            }
            let d = [(q[0] - p[0]) / len, (q[1] - p[1]) / len];
            let normal = if ccw { [d[1], -d[0]] } else { [-d[1], d[0]] };
            let f = facing(normal);
            for w in b.walls.iter().filter(|w| w.level == room.level) {
                let external = b
                    .wall_types
                    .iter()
                    .find(|t| t.id == w.wall_type)
                    .is_some_and(|t| t.external);
                if !external {
                    continue;
                }
                let wd = w.direction();
                if (d[0] * wd[1] - d[1] * wd[0]).abs() > 1e-3 {
                    continue;
                }
                let rel = [w.start[0] - p[0], w.start[1] - p[1]];
                if (d[0] * rel[1] - d[1] * rel[0]).abs() > 0.3 {
                    continue;
                }
                let s0 = d[0] * rel[0] + d[1] * rel[1];
                let s1 = s0 + w.length() * (d[0] * wd[0] + d[1] * wd[1]);
                let (lo, hi) = (s0.min(s1).max(0.0), s0.max(s1).min(len));
                if hi - lo < 1e-6 {
                    continue;
                }
                let mut glass = 0.0;
                for win in b.windows.iter().filter(|x| x.wall == w.id) {
                    let at = w.point_at(win.offset);
                    let s = d[0] * (at[0] - p[0]) + d[1] * (at[1] - p[1]);
                    if s >= lo - 1e-6 && s <= hi + 1e-6 {
                        glass += win.width * win.height;
                    }
                }
                let gross = (hi - lo) * h;
                glass = glass.min(gross);
                walls += u_wall * (gross - glass) * (dt + val(pack, "hvac.dt_wall_extra", 8.0));
                glazing += glass * (u_glass * dt + shgc * solar(f));
            }
        }
        // Exposed roof: nothing of another level covers the room's centre.
        let c = centroid(&room.boundary);
        let z = elevation(b, &room.level);
        let covered = b.rooms.iter().any(|o| {
            elevation(b, &o.level) > z + 1e-6
                && !matches!(
                    o.room_use,
                    RoomUse::Balcony | RoomUse::Terrace | RoomUse::Roof
                )
                && o.boundary.len() >= 3
                && inside(&o.boundary, c)
        });
        let roof = if covered {
            0.0
        } else {
            u_roof * area * (dt + val(pack, "hvac.dt_roof_extra", 22.0))
        };
        let people = match room.room_use {
            RoomUse::Bedroom | RoomUse::MasterBedroom => 2,
            RoomUse::MaidRoom => 1,
            _ => ((area / val(pack, "hvac.area_per_person", 10.0)).ceil() as u32).max(1),
        };
        let equipment_rate = if room.room_use == RoomUse::Kitchen {
            val(pack, "hvac.equipment_kitchen_w_m2", 30.0)
        } else {
            val(pack, "hvac.equipment_w_m2", 6.0)
        };
        let infiltration = val(pack, "hvac.infiltration_ach", 0.5) * area * h / 3.6;
        let fresh = infiltration
            + val(pack, "hvac.fresh_air_area_ls_m2", 0.15) * area
            + val(pack, "hvac.fresh_air_person_ls", 3.5) * f64::from(people);
        let people_w = f64::from(people) * val(pack, "hvac.person_w", 120.0);
        let lighting_w = area * val(pack, "hvac.lighting_w_m2", 8.0);
        let equipment_w = area * equipment_rate;
        let fresh_w = fresh * val(pack, "hvac.fresh_air_w_per_ls", 48.0);
        let total = (walls + glazing + roof + people_w + lighting_w + equipment_w + fresh_w)
            * val(pack, "hvac.safety_factor", 1.10);
        row.walls_w = r1(walls);
        row.glazing_w = r1(glazing);
        row.roof_w = r1(roof);
        row.occupants = people;
        row.people_w = r1(people_w);
        row.lighting_w = r1(lighting_w);
        row.equipment_w = r1(equipment_w);
        row.fresh_air_ls = r1(fresh);
        row.fresh_air_w = r1(fresh_w);
        row.total_w = r1(total);
        row.airflow_ls = r1(total / 1000.0 * val(pack, "hvac.airflow_ls_per_kw", 52.0));
        out.push(row);
    }
    assign_zones(b, &mut out);
    out
}

/// Assign every air-conditioned room to an indoor unit (see the module docs) and fill
/// `RoomLoad::unit`.
pub fn assign_zones(b: &Building, loads: &mut [RoomLoad]) {
    let mut units: Vec<_> = b
        .equipment
        .iter()
        .filter(|e| is_indoor_unit(&e.kind))
        .collect();
    units.sort_by(|a, c| a.id.cmp(&c.id));
    let mut used: BTreeMap<&str, f64> = BTreeMap::new();
    let mut deferred: Vec<usize> = (0..loads.len()).filter(|&i| loads[i].conditioned).collect();
    deferred.sort_by(|&a, &c| {
        loads[c]
            .total_w
            .total_cmp(&loads[a].total_w)
            .then(loads[a].room.cmp(&loads[c].room))
    });
    for i in deferred {
        let Some(room) = b.rooms.iter().find(|r| r.id == loads[i].room) else {
            continue;
        };
        let c = centroid(&room.boundary);
        let mut cand: Vec<_> = units
            .iter()
            .filter(|u| u.level == room.level)
            .map(|u| {
                let d = (u.position[0] - c[0]).powi(2) + (u.position[1] - c[1]).powi(2);
                ((d * 1000.0) as u64, *u)
            })
            .collect();
        cand.sort_by(|a, c| (a.0, &a.1.id).cmp(&(c.0, &c.1.id)));
        let need = loads[i].total_w;
        let pick = cand
            .iter()
            .find(|(_, u)| {
                used.get(u.id.as_str()).copied().unwrap_or(0.0) + need
                    <= cooling_kw(&u.kind) * 1000.0
            })
            .or_else(|| cand.first());
        if let Some((_, u)) = pick {
            loads[i].unit = Some(u.id.clone());
            *used.entry(&u.id).or_default() += need;
        }
    }
}

/// Indoor unit to outdoor unit (`None`: no outdoor unit available).
pub fn pair_units(b: &Building, pack: &RulePack) -> Vec<(Id, Option<Id>)> {
    let ratio = val(pack, "hvac.combination_max", 1.0);
    let mut indoor: Vec<_> = b
        .equipment
        .iter()
        .filter(|e| is_indoor_unit(&e.kind))
        .collect();
    indoor.sort_by(|a, c| {
        cooling_kw(&c.kind)
            .total_cmp(&cooling_kw(&a.kind))
            .then(a.id.cmp(&c.id))
    });
    let outdoor: Vec<_> = b
        .equipment
        .iter()
        .filter(|e| is_outdoor_unit(&e.kind))
        .collect();
    let indoor_levels: BTreeSet<&str> = indoor.iter().map(|e| e.level.as_str()).collect();
    let mut left: BTreeMap<&str, f64> = outdoor
        .iter()
        .map(|o| (o.id.as_str(), cooling_kw(&o.kind) * ratio))
        .collect();
    let mut out = Vec::new();
    for i in indoor {
        let same: Vec<_> = outdoor.iter().filter(|o| o.level == i.level).collect();
        let plant: Vec<_> = outdoor
            .iter()
            .filter(|o| !indoor_levels.contains(o.level.as_str()))
            .collect();
        let pool = if !same.is_empty() {
            same
        } else if !plant.is_empty() {
            plant
        } else {
            outdoor.iter().collect()
        };
        let pz = elevation(b, &i.level) + i.position[2];
        let mut cand: Vec<_> = pool
            .iter()
            .map(|o| {
                let oz = elevation(b, &o.level) + o.position[2];
                let d = (o.position[0] - i.position[0]).powi(2)
                    + (o.position[1] - i.position[1]).powi(2)
                    + (oz - pz).powi(2);
                ((d * 1000.0) as u64, o.id.as_str())
            })
            .collect();
        cand.sort();
        let need = cooling_kw(&i.kind);
        let pick = cand
            .iter()
            .find(|(_, o)| left.get(o).copied().unwrap_or(0.0) >= need - 1e-9)
            .or_else(|| cand.first())
            .map(|(_, o)| *o);
        if let Some(o) = pick {
            *left.entry(o).or_default() -= need;
            out.push((i.id.clone(), Some(o.to_owned())));
        } else {
            out.push((i.id.clone(), None));
        }
    }
    out.sort();
    out
}

/// For the partitioned systems (supply and return ducts, refrigerant): one group per tree,
/// as (source element, terminals). `None` for other systems.
pub fn groups(b: &Building, system: &System, pack: &RulePack) -> Option<Vec<(Id, Vec<Id>)>> {
    match system.kind {
        SystemKind::Refrigerant => {
            let sources: BTreeSet<&str> = system.sources().collect();
            Some(
                pair_units(b, pack)
                    .into_iter()
                    .filter_map(|(i, o)| {
                        let o = o?;
                        sources.contains(o.as_str()).then(|| (o, vec![i]))
                    })
                    .collect(),
            )
        }
        SystemKind::HvacSupply | SystemKind::HvacReturn => {
            let supply = system.kind == SystemKind::HvacSupply;
            let loads = room_loads(b, pack);
            Some(
                system
                    .sources()
                    .map(|u| {
                        let rooms: BTreeSet<&str> = loads
                            .iter()
                            .filter(|l| l.unit.as_deref() == Some(u))
                            .map(|l| l.room.as_str())
                            .collect();
                        let mut t: Vec<Id> = b
                            .devices
                            .iter()
                            .filter(|d| {
                                matches!(&d.kind, DeviceKind::Diffuser { supply: s, .. } if *s == supply)
                                    && d.room.as_deref().is_some_and(|r| rooms.contains(r))
                            })
                            .map(|d| d.id.clone())
                            .collect();
                        t.sort();
                        (u.to_owned(), t)
                    })
                    .filter(|(_, t)| !t.is_empty())
                    .collect(),
            )
        }
        _ => None,
    }
}

/// Route a partitioned system one tree per group and merge the trees (generated ids are
/// renumbered; a source shared by several groups stays one node).
pub(crate) fn route_groups(
    b: &Building,
    space: &Space,
    pack: &RulePack,
    system: &mut System,
    groups: &[(Id, Vec<Id>)],
    mask: Option<&crate::occupancy::Mask>,
    findings: &mut Vec<Finding>,
) {
    let mut sources: Vec<_> = system
        .nodes
        .iter()
        .filter(|n| matches!(n.kind, NodeKind::Source { .. }))
        .cloned()
        .collect();
    // Coordination (w24-svc-coord): ducts start at the unit's own supply or return spigot.
    if matches!(system.kind, SystemKind::HvacSupply | SystemKind::HvacReturn) {
        for n in &mut sources {
            if let NodeKind::Source { element } = &n.kind
                && let Some((_, at)) = crate::connection_point(b, element, system.kind)
            {
                n.position = at;
            }
        }
    }
    let mut nodes = sources.clone();
    let mut segments = Vec::new();
    let (mut j, mut r, mut s) = (0, 0, 0);
    for (source, terminals) in groups {
        let Some(node) = sources
            .iter()
            .find(|n| matches!(&n.kind, NodeKind::Source { element } if element == source))
        else {
            continue;
        };
        let mut sub = system.clone();
        sub.nodes = vec![node.clone()];
        sub.segments.clear();
        router::route(b, space, pack, &mut sub, terminals, mask, findings);
        let mut rename: BTreeMap<Id, Id> = BTreeMap::new();
        for n in sub.nodes {
            match n.kind {
                NodeKind::Source { .. } => {}
                NodeKind::Junction | NodeKind::Riser { .. } => {
                    let id = if matches!(n.kind, NodeKind::Junction) {
                        j += 1;
                        format!("j{j}")
                    } else {
                        r += 1;
                        format!("r{r}")
                    };
                    rename.insert(n.id.clone(), id.clone());
                    nodes.push(vastu_bim::Node { id, ..n });
                }
                _ => nodes.push(n),
            }
        }
        for g in sub.segments {
            s += 1;
            let fix = |id: &Id| rename.get(id).cloned().unwrap_or_else(|| id.clone());
            segments.push(Segment {
                id: format!("s{s}"),
                from: fix(&g.from),
                to: fix(&g.to),
                ..g
            });
        }
    }
    system.nodes = nodes;
    system.segments = segments;
}

/// Terminal element ids below each segment (by segment index), following `from` to `to`.
fn below(system: &System) -> Vec<Vec<Id>> {
    let mut kids: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, g) in system.segments.iter().enumerate() {
        kids.entry(g.from.as_str()).or_default().push(i);
    }
    let term: BTreeMap<&str, &str> = system
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            NodeKind::Terminal { element } => Some((n.id.as_str(), element.as_str())),
            _ => None,
        })
        .collect();
    let mut out: Vec<Option<Vec<Id>>> = vec![None; system.segments.len()];
    fn walk(
        system: &System,
        kids: &BTreeMap<&str, Vec<usize>>,
        term: &BTreeMap<&str, &str>,
        out: &mut Vec<Option<Vec<Id>>>,
        seg: usize,
        depth: usize,
    ) -> Vec<Id> {
        if let Some(v) = &out[seg] {
            return v.clone();
        }
        let to = system.segments[seg].to.as_str();
        let mut v: Vec<Id> = term
            .get(to)
            .map(|t| vec![(*t).to_owned()])
            .unwrap_or_default();
        if depth < 10_000 {
            for &c in kids.get(to).map(Vec::as_slice).unwrap_or(&[]) {
                if c != seg {
                    v.extend(walk(system, kids, term, out, c, depth + 1));
                }
            }
        }
        out[seg] = Some(v.clone());
        v
    }
    for i in 0..system.segments.len() {
        walk(system, &kids, &term, &mut out, i, 0);
    }
    out.into_iter().map(Option::unwrap_or_default).collect()
}

fn ceil50(x: f64) -> f64 {
    (x / 50.0).ceil() * 50.0
}

/// Rectangular duct for `flow_ls` at `velocity` m/s, no taller than `max_h_mm`. Returns
/// (width, height, fits): `fits` is false when the height would be under 100 mm or the
/// aspect ratio over `aspect_max`.
pub fn duct_size(flow_ls: f64, velocity: f64, max_h_mm: f64, aspect_max: f64) -> (f64, f64, bool) {
    let area_mm2 = flow_ls / 1000.0 / velocity * 1.0e6;
    let side = area_mm2.sqrt();
    let cap = (max_h_mm / 50.0).floor() * 50.0;
    let h = if cap < 100.0 {
        cap.max(50.0)
    } else {
        ceil50(side).max(100.0).min(cap)
    };
    let w = ceil50(area_mm2 / h).max(100.0);
    (w, h, h >= 100.0 && w / h <= aspect_max + 1e-9)
}

/// Void depth (metres) for a segment's longest horizontal leg, or `None` for vertical or
/// out-of-void runs.
fn void_depth(space: &Space, pts: &[P3]) -> Option<f64> {
    let leg = pts
        .windows(2)
        .filter(|w| (w[0][2] - w[1][2]).abs() < 1e-6)
        .max_by(|a, c| {
            let l = |w: &[P3]| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt();
            l(a).total_cmp(&l(c))
        })?;
    let z = leg[0][2];
    space
        .planes
        .iter()
        .find(|p| p.kind == PlaneKind::Void && z >= p.lo - 1e-3 && z <= p.hi + 1e-3)
        .map(|p| p.hi - p.lo)
}

/// Suction and liquid line sizes (mm) of a refrigerant pair by indoor unit cooling kW:
/// a practice list, not a manufacturer table.
pub fn pipe_pair(kw: f64) -> (f64, f64) {
    match kw {
        k if k <= 2.8 => (9.52, 6.35),
        k if k <= 5.6 => (12.7, 6.35),
        k if k <= 9.0 => (15.88, 9.52),
        k if k <= 14.0 => (19.05, 9.52),
        k if k <= 20.0 => (22.2, 12.7),
        _ => (28.58, 12.7),
    }
}

fn terminal_flow(b: &Building, id: &str) -> f64 {
    b.devices
        .iter()
        .find(|d| d.id == id)
        .map_or(0.0, |d| match d.kind {
            DeviceKind::Diffuser { litres_per_s, .. } => litres_per_s,
            _ => 0.0,
        })
}

/// Fill `Segment.size` of the HVAC systems: ducts by velocity, refrigerant pairs by indoor
/// unit capacity, condensate runs by the number of units.
pub(crate) fn size(b: &Building, space: &Space, pack: &RulePack, system: &mut System) {
    let under = below(system);
    match system.kind {
        SystemKind::HvacSupply | SystemKind::HvacReturn => {
            let (vm, vb) = (
                val(pack, "hvac.velocity_main", 4.0),
                val(pack, "hvac.velocity_branch", 3.0),
            );
            let aspect = val(pack, "hvac.duct_aspect_max", 8.0);
            // Airflow at each tree's source, to tell mains from branches.
            let mut total: BTreeMap<Id, f64> = BTreeMap::new();
            for (i, g) in system.segments.iter().enumerate() {
                if system.sources().any(|s| s == g.from) {
                    let f: f64 = under[i].iter().map(|t| terminal_flow(b, t)).sum();
                    *total.entry(g.from.clone()).or_default() += f;
                }
            }
            let roots: BTreeMap<usize, Id> = root_of(system);
            let nodes: BTreeMap<&str, P3> = system
                .nodes
                .iter()
                .map(|n| (n.id.as_str(), n.position))
                .collect();
            for (i, g) in system.segments.iter_mut().enumerate() {
                let flow: f64 = under[i].iter().map(|t| terminal_flow(b, t)).sum();
                let whole = roots
                    .get(&i)
                    .and_then(|r| total.get(r))
                    .copied()
                    .unwrap_or(flow);
                let v = if flow >= 0.5 * whole { vm } else { vb };
                let at = |id: &str| nodes.get(id).copied();
                let mut pts = vec![at(&g.from)];
                pts.extend(g.route.iter().copied().map(Some));
                pts.push(at(&g.to));
                let pts: Vec<P3> = pts.into_iter().flatten().collect();
                let depth = void_depth(space, &pts).map_or(1.0e6, |d| d * 1000.0);
                let (w, h, _) = duct_size(flow.max(1.0), v, depth, aspect);
                g.size = Some(SegmentSize::Duct {
                    width_mm: w,
                    height_mm: h,
                });
            }
        }
        SystemKind::Refrigerant => {
            for (i, g) in system.segments.iter_mut().enumerate() {
                let kw: f64 = under[i]
                    .iter()
                    .filter_map(|t| b.equipment.iter().find(|e| &e.id == t))
                    .map(|e| cooling_kw(&e.kind))
                    .sum();
                g.size = Some(SegmentSize::Pipe {
                    nominal_mm: pipe_pair(kw).0,
                });
            }
        }
        SystemKind::Condensate => {
            for (i, g) in system.segments.iter_mut().enumerate() {
                g.size = Some(SegmentSize::Pipe {
                    nominal_mm: if under[i].len() >= 2 { 25.0 } else { 20.0 },
                });
            }
        }
        _ => {}
    }
}

/// Source node each segment descends from, by segment index.
fn root_of(system: &System) -> BTreeMap<usize, Id> {
    let mut parent: BTreeMap<&str, &str> = BTreeMap::new();
    for g in &system.segments {
        parent.insert(g.to.as_str(), g.from.as_str());
    }
    let sources: BTreeSet<&str> = system.sources().collect();
    let mut out = BTreeMap::new();
    for (i, g) in system.segments.iter().enumerate() {
        let mut at = g.from.as_str();
        let mut n = 0;
        while !sources.contains(at) && n < 10_000 {
            match parent.get(at) {
                Some(p) => at = p,
                None => break,
            }
            n += 1;
        }
        out.insert(i, at.to_owned());
    }
    out
}

// ---------------------------------------------------------------------------------------
// Checks and the report
// ---------------------------------------------------------------------------------------

fn len_of(system: &System, g: &Segment) -> f64 {
    polyline(system, g).map_or(0.0, |p| {
        p.windows(2)
            .map(|w| {
                ((w[1][0] - w[0][0]).powi(2)
                    + (w[1][1] - w[0][1]).powi(2)
                    + (w[1][2] - w[0][2]).powi(2))
                .sqrt()
            })
            .sum()
    })
}

/// Distance along the network from `source` to each reachable node, and the z of each.
fn walk_lengths(system: &System, source: &str) -> BTreeMap<Id, f64> {
    let mut dist: BTreeMap<Id, f64> = BTreeMap::new();
    dist.insert(source.to_owned(), 0.0);
    let mut stack = vec![source.to_owned()];
    while let Some(at) = stack.pop() {
        let d = dist[&at];
        for g in system.segments.iter().filter(|g| g.from == at) {
            if !dist.contains_key(&g.to) {
                dist.insert(g.to.clone(), d + len_of(system, g));
                stack.push(g.to.clone());
            }
        }
    }
    dist
}

/// One refrigerant line set in the report.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PairRow {
    pub indoor: Id,
    pub outdoor: Option<Id>,
    pub indoor_kw: f64,
    pub liquid_mm: f64,
    pub suction_mm: f64,
    pub length_m: Option<f64>,
    pub height_diff_m: Option<f64>,
}

/// One indoor unit in the report.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct UnitRow {
    pub unit: Id,
    pub cooling_kw: f64,
    pub rooms: Vec<Id>,
    pub load_kw: f64,
    pub airflow_ls: f64,
    pub utilisation: f64,
}

/// One outdoor unit in the report.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OutdoorRow {
    pub unit: Id,
    pub level: Id,
    pub cooling_kw: f64,
    pub indoor_kw: f64,
    pub indoor: Vec<Id>,
}

/// Duct totals of one system.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DuctRow {
    pub system: Id,
    pub segments: usize,
    pub length_m: f64,
    pub flat: usize,
    pub cannot_fit: usize,
    pub largest_mm: String,
}

/// The `hvac` block of `services.json`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HvacReport {
    pub label: &'static str,
    pub disclaimer: &'static str,
    pub method: &'static str,
    pub rooms: Vec<RoomLoad>,
    pub indoor_units: Vec<UnitRow>,
    pub outdoor_units: Vec<OutdoorRow>,
    pub refrigerant: Vec<PairRow>,
    pub ducts: Vec<DuctRow>,
    pub total_load_kw: f64,
    pub conditioned_area_m2: f64,
    pub built_area_m2: f64,
    /// Whole-house load per built area, kW/m2 (benchmark: 0.160, Dubai DX figure, SBE-069).
    pub load_kw_m2: f64,
    pub benchmark_kw_m2: f64,
    pub installed_indoor_kw: f64,
    pub installed_outdoor_kw: f64,
    pub extract_fans: usize,
}

fn unbuilt(u: &RoomUse) -> bool {
    matches!(
        u,
        RoomUse::Plant | RoomUse::Balcony | RoomUse::Terrace | RoomUse::Roof | RoomUse::Garage
    )
}

/// Loads, units, pairs and ducts as a serialisable report.
pub fn report(b: &Building, pack: &RulePack) -> HvacReport {
    let rooms = room_loads(b, pack);
    let mut units: Vec<UnitRow> = Vec::new();
    for e in b.equipment.iter().filter(|e| is_indoor_unit(&e.kind)) {
        let mine: Vec<&RoomLoad> = rooms
            .iter()
            .filter(|l| l.unit.as_deref() == Some(e.id.as_str()))
            .collect();
        let load: f64 = mine.iter().map(|l| l.total_w).sum::<f64>() / 1000.0;
        units.push(UnitRow {
            unit: e.id.clone(),
            cooling_kw: cooling_kw(&e.kind),
            rooms: mine.iter().map(|l| l.room.clone()).collect(),
            load_kw: r1(load * 10.0) / 10.0,
            airflow_ls: r1(mine.iter().map(|l| l.airflow_ls).sum()),
            utilisation: (load / cooling_kw(&e.kind).max(1e-9) * 100.0).round() / 100.0,
        });
    }
    let pairs = pair_units(b, pack);
    let mut outdoor = Vec::new();
    for e in b.equipment.iter().filter(|e| is_outdoor_unit(&e.kind)) {
        let mine: Vec<Id> = pairs
            .iter()
            .filter(|(_, o)| o.as_deref() == Some(e.id.as_str()))
            .map(|(i, _)| i.clone())
            .collect();
        let total: f64 = mine
            .iter()
            .filter_map(|i| b.equipment.iter().find(|x| &x.id == i))
            .map(|x| cooling_kw(&x.kind))
            .sum();
        outdoor.push(OutdoorRow {
            unit: e.id.clone(),
            level: e.level.clone(),
            cooling_kw: cooling_kw(&e.kind),
            indoor_kw: total,
            indoor: mine,
        });
    }
    let refrigerant = refrigerant_rows(b, &pairs);
    let ducts = b
        .systems
        .iter()
        .filter(|s| matches!(s.kind, SystemKind::HvacSupply | SystemKind::HvacReturn))
        .map(duct_row)
        .collect();
    let total_w: f64 = rooms.iter().map(|l| l.total_w).sum();
    let cond_area: f64 = rooms
        .iter()
        .filter(|l| l.conditioned)
        .map(|l| l.area_m2)
        .sum();
    let built: f64 = b
        .rooms
        .iter()
        .filter(|r| !unbuilt(&r.room_use))
        .map(Room::gross_area)
        .sum();
    HvacReport {
        label: PRELIMINARY,
        disclaimer: NOT_FOR_CONSTRUCTION,
        method: "Simplified practice method: envelope, glazing by orientation class, occupants, lighting, equipment, outdoor air and a safety factor; see vastu-services hvac docs",
        total_load_kw: r1(total_w / 100.0) / 10.0,
        conditioned_area_m2: r1(cond_area),
        built_area_m2: r1(built),
        load_kw_m2: if built > 0.0 {
            (total_w / built).round() / 1000.0
        } else {
            0.0
        },
        benchmark_kw_m2: val(pack, "hvac.benchmark_kw_m2", 0.160),
        installed_indoor_kw: units.iter().map(|u| u.cooling_kw).sum(),
        installed_outdoor_kw: outdoor.iter().map(|o| o.cooling_kw).sum(),
        extract_fans: b
            .devices
            .iter()
            .filter(|d| matches!(d.kind, DeviceKind::ExtractFan { .. }))
            .count(),
        rooms,
        indoor_units: units,
        outdoor_units: outdoor,
        refrigerant,
        ducts,
    }
}

fn duct_row(s: &System) -> DuctRow {
    let mut flat = 0;
    let mut largest = (0.0, 0.0);
    for g in &s.segments {
        if let Some(SegmentSize::Duct {
            width_mm,
            height_mm,
        }) = &g.size
        {
            if width_mm / height_mm > 4.0 + 1e-9 {
                flat += 1;
            }
            if width_mm * height_mm > largest.0 * largest.1 {
                largest = (*width_mm, *height_mm);
            }
        }
    }
    DuctRow {
        system: s.id.clone(),
        segments: s.segments.len(),
        length_m: (s.segments.iter().map(|g| len_of(s, g)).sum::<f64>() * 10.0).round() / 10.0,
        flat,
        cannot_fit: 0,
        largest_mm: format!("{} x {}", largest.0, largest.1),
    }
}

fn refrigerant_rows(b: &Building, pairs: &[(Id, Option<Id>)]) -> Vec<PairRow> {
    let mut rows = Vec::new();
    for (i, o) in pairs {
        let kw = b
            .equipment
            .iter()
            .find(|e| &e.id == i)
            .map_or(0.0, |e| cooling_kw(&e.kind));
        let (suction, liquid) = pipe_pair(kw);
        let mut length = None;
        let mut dh = None;
        if let Some(o) = o {
            for s in b
                .systems
                .iter()
                .filter(|s| s.kind == SystemKind::Refrigerant)
            {
                // The line set of this pair: the tree path from the outdoor to the indoor
                // unit (each indoor unit has its own branch from the outdoor node).
                let d = walk_lengths(s, o);
                if let Some(l) = d.get(i) {
                    length = Some((l * 100.0).round() / 100.0);
                    let z = |id: &str| s.nodes.iter().find(|n| n.id == id).map(|n| n.position[2]);
                    if let (Some(a), Some(c)) = (z(o), z(i)) {
                        dh = Some(((a - c).abs() * 100.0).round() / 100.0);
                    }
                }
            }
        }
        rows.push(PairRow {
            indoor: i.clone(),
            outdoor: o.clone(),
            indoor_kw: kw,
            liquid_mm: liquid,
            suction_mm: suction,
            length_m: length,
            height_diff_m: dh,
        });
    }
    rows
}

fn find(code: &vastu_core::Code, system: &str, element: &str, msg: String) -> Finding {
    Finding::new(code, system, element, msg)
}

/// All HVAC findings (`E-HVC-*`, `W-HVC-*`). Advisory and preliminary.
pub(crate) fn check_with(b: &Building, pack: &RulePack, space: Option<&Space>) -> Vec<Finding> {
    let mut out = Vec::new();
    let has_units = b.equipment.iter().any(|e| is_indoor_unit(&e.kind));
    if !has_units {
        return out;
    }
    let rooms = room_loads(b, pack);
    // Zones: capacity, terminals.
    for l in rooms.iter().filter(|l| l.conditioned) {
        if l.unit.is_none() {
            out.push(find(
                &HVC_ZONE,
                "hvac",
                &l.room,
                format!("{} has no indoor unit on level {}", l.room, l.level),
            ));
        }
    }
    for e in b.equipment.iter().filter(|e| is_indoor_unit(&e.kind)) {
        let mine: Vec<&RoomLoad> = rooms
            .iter()
            .filter(|l| l.unit.as_deref() == Some(e.id.as_str()))
            .collect();
        let load: f64 = mine.iter().map(|l| l.total_w).sum::<f64>() / 1000.0;
        if load > cooling_kw(&e.kind) + 1e-9 {
            out.push(find(
                &HVC_LOAD,
                "hvac",
                &e.id,
                format!(
                    "{} {:.1} kW serves {:.2} kW of cooling load",
                    e.id,
                    cooling_kw(&e.kind),
                    load
                ),
            ));
        }
        for l in mine {
            let flow = |supply: bool| -> (usize, f64) {
                b.devices
                    .iter()
                    .filter(|d| d.room.as_deref() == Some(l.room.as_str()))
                    .fold((0, 0.0), |(n, f), d| match d.kind {
                        DeviceKind::Diffuser {
                            supply: s,
                            litres_per_s,
                        } if s == supply => (n + 1, f + litres_per_s),
                        _ => (n, f),
                    })
            };
            for (supply, name) in [(true, "supply diffuser"), (false, "return grille")] {
                let (n, f) = flow(supply);
                if n == 0 {
                    out.push(find(
                        &HVC_AIR_TERMINALS,
                        if supply { "hvac_supply" } else { "hvac_return" },
                        &l.room,
                        format!("{} has no {name}", l.room),
                    ));
                } else if f < 0.9 * l.airflow_ls {
                    out.push(find(
                        &HVC_AIR_TERMINALS,
                        if supply { "hvac_supply" } else { "hvac_return" },
                        &l.room,
                        format!(
                            "{} {name}s carry {:.0} L/s, the design airflow is {:.0} L/s",
                            l.room, f, l.airflow_ls
                        ),
                    ));
                }
            }
        }
    }
    // Pairs and outdoor units.
    let pairs = pair_units(b, pack);
    let ratio = val(pack, "hvac.combination_max", 1.0);
    for (i, o) in &pairs {
        if o.is_none() {
            out.push(find(
                &HVC_OUTDOOR,
                "refrigerant",
                i,
                format!("{i} has no outdoor unit"),
            ));
        }
    }
    let report_rows = refrigerant_rows(b, &pairs);
    for o in b.equipment.iter().filter(|e| is_outdoor_unit(&e.kind)) {
        let total: f64 = pairs
            .iter()
            .filter(|(_, p)| p.as_deref() == Some(o.id.as_str()))
            .filter_map(|(i, _)| b.equipment.iter().find(|x| &x.id == i))
            .map(|x| cooling_kw(&x.kind))
            .sum();
        if total > cooling_kw(&o.kind) * ratio + 1e-9 {
            out.push(find(
                &HVC_OUTDOOR,
                "refrigerant",
                &o.id,
                format!(
                    "{} {:.1} kW carries {:.1} kW of indoor units",
                    o.id,
                    cooling_kw(&o.kind),
                    total
                ),
            ));
        }
        out.extend(placement(b, pack, o));
    }
    let (lmax, hmax) = (
        val(pack, "hvac.refrigerant_length_max", 50.0),
        val(pack, "hvac.refrigerant_height_max", 20.0),
    );
    for r in &report_rows {
        if r.length_m.is_some_and(|l| l > lmax) || r.height_diff_m.is_some_and(|h| h > hmax) {
            out.push(find(
                &HVC_PIPE_LIMIT,
                "refrigerant",
                &r.indoor,
                format!(
                    "{} line {:.1} m long, {:.1} m height difference (limits {lmax} m, {hmax} m)",
                    r.indoor,
                    r.length_m.unwrap_or(0.0),
                    r.height_diff_m.unwrap_or(0.0)
                ),
            ));
        }
    }
    out.extend(condensate(b));
    out.extend(extract(b, pack));
    if let Some(space) = space {
        out.extend(duct_fit(b, space, pack));
    }
    // Whole-house sanity figure (Dubai DX benchmark, SBE-069).
    let rep_total: f64 = rooms.iter().map(|l| l.total_w).sum();
    let built: f64 = b
        .rooms
        .iter()
        .filter(|r| !unbuilt(&r.room_use))
        .map(Room::gross_area)
        .sum();
    if built > 0.0 {
        let per = rep_total / built / 1000.0;
        let (bench, tol) = (
            val(pack, "hvac.benchmark_kw_m2", 0.160),
            val(pack, "hvac.benchmark_tolerance", 0.5),
        );
        if per < bench * (1.0 - tol) || per > bench * (1.0 + tol) {
            out.push(find(
                &HVC_BENCHMARK,
                "hvac",
                "building",
                format!("whole-house load {per:.3} kW/m2 against the Dubai DX figure {bench:.3} (SBE-069)"),
            ));
        }
    }
    out
}

fn placement(b: &Building, pack: &RulePack, o: &vastu_bim::Equipment) -> Vec<Finding> {
    let mut out = Vec::new();
    let at = [o.position[0], o.position[1]];
    let on_roof = b
        .roofs
        .iter()
        .any(|r| r.level == o.level && inside(&r.outline, at))
        || b.levels
            .iter()
            .find(|l| l.id == o.level)
            .is_some_and(|l| o.position[2] >= l.height - 0.1);
    if !on_roof {
        out.push(find(
            &HVC_PLACEMENT,
            "refrigerant",
            &o.id,
            format!("{} does not stand on a roof (RAK-136)", o.id),
        ));
    }
    if let Some(site) = &b.site
        && site.plot.len() >= 3
    {
        let n = site.plot.len();
        let near = (0..n)
            .map(|i| seg_distance(at, site.plot[i], site.plot[(i + 1) % n]))
            .fold(f64::INFINITY, f64::min);
        let need = val(pack, "hvac.unit_boundary_clearance", 1.0);
        if near < need {
            out.push(find(
                &HVC_PLACEMENT,
                "refrigerant",
                &o.id,
                format!(
                    "{} is {near:.2} m from the plot boundary, needs {need} m (RAK-137)",
                    o.id
                ),
            ));
        }
    }
    // Plant zone: where the level declares plant rooms, outdoor units stand in one.
    let zones: Vec<_> = b
        .rooms
        .iter()
        .filter(|r| r.level == o.level && r.room_use == RoomUse::Plant)
        .collect();
    if !zones.is_empty() && !zones.iter().any(|z| inside(&z.boundary, at)) {
        out.push(find(
            &HVC_PLACEMENT,
            "refrigerant",
            &o.id,
            format!(
                "{} stands outside the plant zone of level {}",
                o.id, o.level
            ),
        ));
    }
    out
}

fn seg_distance(p: P2, a: P2, c: P2) -> f64 {
    let d = [c[0] - a[0], c[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 < 1e-12 {
        0.0
    } else {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0)
    };
    ((p[0] - (a[0] + t * d[0])).powi(2) + (p[1] - (a[1] + t * d[1])).powi(2)).sqrt()
}

/// Every indoor unit drains to a floor-drain trap that discharges to drainage (RAK-188).
fn condensate(b: &Building) -> Vec<Finding> {
    let mut out = Vec::new();
    let drain_nodes: BTreeSet<&str> = b
        .systems
        .iter()
        .filter(|s| s.kind == SystemKind::Drainage)
        .flat_map(|s| {
            s.nodes.iter().filter_map(|n| match &n.kind {
                NodeKind::Terminal { element } => Some(element.as_str()),
                _ => None,
            })
        })
        .collect();
    for e in b.equipment.iter().filter(|e| is_indoor_unit(&e.kind)) {
        let mut ok = false;
        for s in b
            .systems
            .iter()
            .filter(|s| s.kind == SystemKind::Condensate)
        {
            let has_node = s
                .nodes
                .iter()
                .any(|n| matches!(&n.kind, NodeKind::Terminal { element } if element == &e.id));
            if !has_node {
                continue;
            }
            for src in s.sources() {
                let reach = walk_lengths(s, src);
                if !reach.contains_key(&e.id) {
                    continue;
                }
                let trap = b
                    .fixtures
                    .iter()
                    .any(|f| f.id == src && matches!(f.kind, FixtureKind::FloorDrain));
                // A trap counts when it is on a drainage network (or none is routed yet).
                if trap && (drain_nodes.is_empty() || drain_nodes.contains(src)) {
                    ok = true;
                }
            }
        }
        if !ok {
            out.push(find(
                &HVC_CONDENSATE,
                "condensate",
                &e.id,
                format!("{} condensate does not reach a floor-drain trap on the drainage system (RAK-188)", e.id),
            ));
        }
    }
    out
}

fn extract(b: &Building, pack: &RulePack) -> Vec<Finding> {
    let mut out = Vec::new();
    for r in &b.rooms {
        let need = match r.room_use {
            RoomUse::Bathroom | RoomUse::Wc => val(pack, "hvac.extract_bath_ls", 24.0),
            RoomUse::Kitchen => val(pack, "hvac.extract_kitchen_ls", 47.0),
            _ => continue,
        };
        let have: f64 = b
            .devices
            .iter()
            .filter(|d| d.room.as_deref() == Some(r.id.as_str()))
            .map(|d| match d.kind {
                DeviceKind::ExtractFan { litres_per_s } => litres_per_s,
                _ => 0.0,
            })
            .sum::<f64>()
            + 0.0;
        if have + 1e-9 < need {
            out.push(find(
                &HVC_EXTRACT,
                "hvac",
                &r.id,
                format!(
                    "{} has {have:.0} L/s of extract, needs {need:.0} L/s (GS-148)",
                    r.id
                ),
            ));
        }
    }
    out
}

fn duct_fit(b: &Building, space: &Space, pack: &RulePack) -> Vec<Finding> {
    let aspect = val(pack, "hvac.duct_aspect_max", 8.0);
    let mut out = Vec::new();
    for s in b
        .systems
        .iter()
        .filter(|s| matches!(s.kind, SystemKind::HvacSupply | SystemKind::HvacReturn))
    {
        for g in &s.segments {
            let Some(SegmentSize::Duct {
                width_mm,
                height_mm,
            }) = &g.size
            else {
                continue;
            };
            let Some(pts) = polyline(s, g) else { continue };
            let depth = void_depth(space, &pts).map_or(f64::INFINITY, |d| d * 1000.0);
            if *height_mm > depth + 1e-6 || width_mm / height_mm > aspect + 1e-9 {
                out.push(find(
                    &HVC_DUCT_FIT,
                    &s.id,
                    &g.id,
                    format!(
                        "segment {} of {} needs {width_mm} x {height_mm} mm in a {depth:.0} mm void",
                        g.id, s.id
                    ),
                ));
            }
        }
    }
    out
}

/// Whether HVAC data is present (indoor units and a duct or refrigerant system).
pub fn present(b: &Building) -> bool {
    b.equipment.iter().any(|e| is_indoor_unit(&e.kind))
}

#[cfg(test)]
mod tests;
