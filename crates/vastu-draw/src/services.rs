//! Services drawings (w23): data handed in by the services design, and the rules that put a
//! run of pipe, duct or cable on a level. Preliminary: requires MEP engineer design and stamp.

use vastu_bim::{Building, CircuitPurpose, Level, SegmentSize, SystemKind};

use crate::ir::*;

/// One final circuit as printed on a board schedule.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CircuitData {
    /// Circuit id.
    pub id: String,
    /// Way number on the board.
    pub way: u32,
    /// Purpose name, e.g. `sockets`.
    pub purpose: String,
    /// MCB or RCBO rating, A.
    pub device_a: u32,
    /// RCD zone, e.g. `db_ground-rcd1 (30 mA)`, or `none`.
    pub rcd: String,
    /// Cable description, e.g. `3C 10 mm2 Cu`.
    pub cable: String,
    /// Cable length, m.
    pub length_m: f64,
    /// Design current, A.
    pub design_a: f64,
    /// Connected load, W.
    pub connected_w: f64,
    /// Number of devices served.
    pub devices: usize,
}

/// One distribution board with its circuits.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoardData {
    /// Board equipment id.
    pub id: String,
    /// Level id.
    pub level: String,
    /// Parent board feeding this one by a sub-main, `None` for the main board.
    pub parent: Option<String>,
    /// Number of ways.
    pub ways: u32,
    /// Incomer rating, A.
    pub incomer_a: u32,
    /// Sub-main cable description and length in metres.
    pub submain: Option<(String, f64)>,
    /// Diversified demand, A.
    pub demand_a: f64,
    /// Circuits in way order.
    pub circuits: Vec<CircuitData>,
}

/// Cover and invert levels of a drainage inspection chamber, from the drainage design.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChamberData {
    /// Chamber equipment id.
    pub id: String,
    /// Cover level, m.
    pub cover_m: f64,
    /// Invert level, m.
    pub invert_m: f64,
}

/// Results of the services design that are not stored on the building (RCD zones, sub-main
/// cables, lengths). `ServicesData::default()` makes the drawings fall back to the building.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ServicesData {
    /// Boards of the installation, main board first.
    pub boards: Vec<BoardData>,
    /// Drainage chambers with their levels. Missing chambers use their equipment depth.
    pub chambers: Vec<ChamberData>,
}

pub(crate) fn cable_text(size: &SegmentSize) -> String {
    match size {
        SegmentSize::Cable { cores, csa_mm2 } => format!("{cores}C {csa_mm2} mm2"),
        SegmentSize::Pipe { nominal_mm } => format!("{nominal_mm:.0}"),
        SegmentSize::Duct {
            width_mm,
            height_mm,
        } => format!("{width_mm:.0}x{height_mm:.0}"),
        SegmentSize::RoundDuct { diameter_mm } => format!("{diameter_mm:.0} dia"),
    }
}

pub(crate) fn purpose_name(p: &CircuitPurpose) -> String {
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

fn route_length(route: &[[f64; 3]]) -> f64 {
    route
        .windows(2)
        .map(|w| {
            vastu_math::hypot(
                vastu_math::hypot(w[1][0] - w[0][0], w[1][1] - w[0][1]),
                w[1][2] - w[0][2],
            )
        })
        .sum()
}

impl ServicesData {
    /// Boards from the building alone: circuits from `Building.circuits`, cables from their
    /// sizes, no RCD zones or sub-main cables.
    pub fn from_building(b: &Building) -> Self {
        let main = b
            .systems
            .iter()
            .find(|s| s.kind == SystemKind::Power)
            .and_then(|s| s.sources().next().map(str::to_string));
        let mut boards = Vec::new();
        let mut ids: Vec<&vastu_bim::Equipment> = b
            .equipment
            .iter()
            .filter(|e| matches!(e.kind, vastu_bim::EquipmentKind::DistributionBoard { .. }))
            .collect();
        ids.sort_by(|a, c| {
            (Some(&a.id) != main.as_ref(), &a.id).cmp(&(Some(&c.id) != main.as_ref(), &c.id))
        });
        for e in ids {
            let vastu_bim::EquipmentKind::DistributionBoard {
                ways,
                main_rating_a,
            } = e.kind
            else {
                continue;
            };
            let mut circuits: Vec<_> = b.circuits.iter().filter(|c| c.board == e.id).collect();
            circuits.sort_by_key(|c| (c.way, c.id.clone()));
            boards.push(BoardData {
                id: e.id.clone(),
                level: e.level.clone(),
                parent: main.clone().filter(|m| *m != e.id),
                ways,
                incomer_a: main_rating_a,
                submain: None,
                demand_a: 0.0,
                circuits: circuits
                    .into_iter()
                    .map(|c| CircuitData {
                        id: c.id.clone(),
                        way: c.way,
                        purpose: purpose_name(&c.purpose),
                        device_a: c.protective_device_a,
                        rcd: "-".into(),
                        cable: c.cable.as_ref().map(cable_text).unwrap_or_default(),
                        length_m: route_length(&c.route),
                        design_a: 0.0,
                        connected_w: 0.0,
                        devices: c.devices.len(),
                    })
                    .collect(),
            });
        }
        Self {
            boards,
            chambers: Vec::new(),
        }
    }

    pub(crate) fn effective(&self, b: &Building) -> Vec<BoardData> {
        if self.boards.is_empty() {
            Self::from_building(b).boards
        } else {
            self.boards.clone()
        }
    }
}

/// Levels with the plan box of their rooms, used to put a service run on a level.
pub(crate) struct Levels<'a> {
    items: Vec<(&'a Level, Option<[Point; 2]>)>,
    fallback: usize,
}

impl<'a> Levels<'a> {
    pub fn new(b: &'a Building) -> Self {
        let items: Vec<_> = b
            .levels
            .iter()
            .map(|l| {
                let pts = b
                    .rooms
                    .iter()
                    .filter(|r| r.level == l.id)
                    .flat_map(|r| r.boundary.iter().copied());
                let [lo, hi] = crate::plan::bounds(pts);
                (l, finite(lo).then_some([lo, hi]))
            })
            .collect();
        let lowest = |pred: &dyn Fn(&Option<[Point; 2]>) -> bool| {
            items
                .iter()
                .enumerate()
                .filter(|(_, (_, bb))| pred(bb))
                .min_by(|a, c| a.1.0.elevation.total_cmp(&c.1.0.elevation))
                .map(|(i, _)| i)
        };
        let fallback = lowest(&|bb| bb.is_none())
            .or_else(|| lowest(&|_| true))
            .unwrap_or(0);
        Self { items, fallback }
    }

    pub fn fallback(&self) -> &str {
        self.items.get(self.fallback).map_or("", |(l, _)| &l.id)
    }

    fn containing(&self, p: Point) -> impl Iterator<Item = &(&'a Level, Option<[Point; 2]>)> {
        self.items.iter().filter(move |(_, bb)| {
            bb.is_some_and(|[lo, hi]| {
                p[0] >= lo[0] - 0.3
                    && p[0] <= hi[0] + 0.3
                    && p[1] >= lo[1] - 0.3
                    && p[1] <= hi[1] + 0.3
            })
        })
    }

    /// Level a run belongs to at point `p` (x, y, z). Supply, vent, duct and cable runs
    /// belong to the level whose floor lies below them (its ceiling void); gravity drains
    /// belong to the level above (under its slab); anything outside every building and
    /// underground belongs to the lowest level without rooms (the site).
    pub fn of(&self, gravity: bool, p: [f64; 3]) -> &str {
        let xy = [p[0], p[1]];
        let pick = if gravity {
            self.containing(xy)
                .filter(|(l, _)| l.elevation > p[2] + 0.05)
                .min_by(|a, c| a.0.elevation.total_cmp(&c.0.elevation))
        } else {
            self.containing(xy)
                .filter(|(l, _)| l.elevation <= p[2] + 0.05)
                .max_by(|a, c| a.0.elevation.total_cmp(&c.0.elevation))
        };
        pick.map_or_else(|| self.fallback(), |(l, _)| &l.id)
    }

    /// Whether a run at `p` is drawn on the plan of `level`. The site plan also shows every
    /// underground gravity run, wherever it lies.
    pub fn includes(&self, level: &str, gravity: bool, p: [f64; 3]) -> bool {
        self.of(gravity, p) == level || (gravity && level == self.fallback() && p[2] < 0.5)
    }

    /// Whether a vertical run at `xy` between heights `z0` and `z1` crosses `level`.
    pub fn spans(&self, level: &str, xy: Point, z0: f64, z1: f64) -> bool {
        let Some((l, bb)) = self.items.iter().find(|(l, _)| l.id == level) else {
            return false;
        };
        let inside = if bb.is_some() {
            self.containing(xy).any(|(m, _)| m.id == level)
        } else {
            level == self.fallback()
        };
        let (lo, hi) = if z0 < z1 { (z0, z1) } else { (z1, z0) };
        inside && lo <= l.elevation + l.height && hi >= l.elevation - 0.05
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vastu_bim::Room;

    fn building() -> Building {
        let level = |id: &str, e: f64| Level {
            id: id.into(),
            name: id.into(),
            elevation: e,
            height: 4.0,
        };
        let room = |l: &str| Room {
            id: format!("r_{l}"),
            level: l.into(),
            name: l.into(),
            room_use: vastu_bim::RoomUse::Living,
            boundary: vec![[0.0, 0.0], [5.0, 0.0], [5.0, 5.0], [0.0, 5.0]],
            ceiling_height: None,
            floor_finish: None,
        };
        Building {
            levels: vec![
                level("site", 0.0),
                level("ground", 0.9),
                level("first", 4.9),
            ],
            rooms: vec![room("ground"), room("first")],
            ..Default::default()
        }
    }

    #[test]
    fn runs_land_on_the_level_that_carries_them() {
        let b = building();
        let l = Levels::new(&b);
        assert_eq!(l.fallback(), "site");
        // Supply in the ground ceiling void belongs to the ground floor.
        assert_eq!(l.of(false, [2.0, 2.0, 4.3]), "ground");
        // A drain in the same void serves the floor above.
        assert_eq!(l.of(true, [2.0, 2.0, 4.3]), "first");
        // Underground drains inside the building serve the ground floor and show on the
        // site plan too; outside every building they belong to the site.
        assert_eq!(l.of(true, [2.0, 2.0, -0.8]), "ground");
        assert!(l.includes("site", true, [2.0, 2.0, -0.8]));
        assert_eq!(l.of(false, [20.0, 2.0, -0.8]), "site");
        assert!(l.spans("ground", [2.0, 2.0], -0.3, 4.4));
        assert!(!l.spans("first", [2.0, 2.0], -0.3, 4.4));
    }
}
