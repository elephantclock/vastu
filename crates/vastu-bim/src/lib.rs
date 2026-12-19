//! Building information model (BIM) for Vastu: the shared contract of the buildings track.
//!
//! Everything that produces or reads a building uses these types: the building compiler
//! (`world.toml` → model → geometry), drawings (plans, sections, elevations, MEP layouts),
//! IFC / DXF / PDF writers, the bill of quantities, services sizing and the rule checks.
//! See `docs/BUILDINGS.md`.
//!
//! Conventions (same as `vastu-mesh`):
//! - Units are metres, except where a field name says otherwise (`_mm`, `_a`, `_w`, `_kw`).
//! - Right-handed frame, Z up, +Y north. Plan coordinates are `[x, y]`; a point's Z comes
//!   from its [`Level`] elevation plus any explicit height.
//! - Ids are `[a-z0-9_]+`, unique within their collection. References are by id.
//! - Plain data with deterministic ordering (`Vec`, `BTreeMap`); no behaviour that hides
//!   errors. Validation lives in the building compiler and in rule checks, with codes.
//!
//! Engineering note: this model supports design and coordination drawings. Drawings used
//! for permits or construction must be reviewed and stamped by a licensed engineer.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Identifier of any model element.
pub type Id = String;
/// A point in plan, metres.
pub type P2 = [f64; 2];
/// A point in space, metres.
pub type P3 = [f64; 3];

/// The whole building: architecture, services, rules and drawing sheets.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Building {
    pub id: Id,
    pub name: String,
    pub levels: Vec<Level>,
    pub wall_types: Vec<WallType>,
    pub walls: Vec<Wall>,
    pub rooms: Vec<Room>,
    pub slabs: Vec<Slab>,
    pub roofs: Vec<Roof>,
    pub stairs: Vec<Stair>,
    pub shafts: Vec<Shaft>,
    pub doors: Vec<Door>,
    pub windows: Vec<Window>,
    pub fixtures: Vec<Fixture>,
    pub devices: Vec<Device>,
    pub equipment: Vec<Equipment>,
    pub systems: Vec<System>,
    pub circuits: Vec<Circuit>,
    /// Rule packs applied to this building, in order; later packs override earlier values.
    pub rule_packs: Vec<Id>,
    pub sheets: Vec<Sheet>,
}

// ---------------------------------------------------------------------------------------
// Spatial structure
// ---------------------------------------------------------------------------------------

/// A storey. `elevation` is the finished floor level above the site datum.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Level {
    pub id: Id,
    pub name: String,
    pub elevation: f64,
    /// Floor-to-floor height.
    pub height: f64,
}

/// What a wall layer does; drives drawing hatches, IFC material layers and quantities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerFunction {
    Structure,
    Insulation,
    Membrane,
    Cavity,
    Finish,
}

/// One layer of a wall build-up, listed from the wall's left side to its right side
/// (looking from `start` to `end`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    pub material: String,
    pub thickness: f64,
    pub function: LayerFunction,
}

/// A reusable wall build-up such as "external 300 mm block with insulation".
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WallType {
    pub id: Id,
    pub name: String,
    pub layers: Vec<Layer>,
    pub external: bool,
}

impl WallType {
    /// Total thickness of all layers.
    pub fn thickness(&self) -> f64 {
        self.layers.iter().map(|l| l.thickness).sum()
    }
}

/// A straight wall segment on a level, described by its centreline.
/// Polyline walls in `world.toml` expand to one `Wall` per segment with ids `<id>_<n>` (n from 1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    pub id: Id,
    pub level: Id,
    pub wall_type: Id,
    pub start: P2,
    pub end: P2,
    /// Height above the level's floor; `None` means up to the next level (floor-to-floor).
    pub height: Option<f64>,
    /// Offset of the wall base from the level's floor (negative for downstand walls).
    pub base_offset: f64,
}

impl Wall {
    pub fn length(&self) -> f64 {
        let (dx, dy) = (self.end[0] - self.start[0], self.end[1] - self.start[1]);
        (dx * dx + dy * dy).sqrt()
    }

    /// Unit direction from `start` to `end`; `[0, 0]` for a zero-length wall.
    pub fn direction(&self) -> P2 {
        let l = self.length();
        if l == 0.0 {
            [0.0, 0.0]
        } else {
            [
                (self.end[0] - self.start[0]) / l,
                (self.end[1] - self.start[1]) / l,
            ]
        }
    }

    /// Plan point at `offset` metres along the centreline from `start`.
    pub fn point_at(&self, offset: f64) -> P2 {
        let d = self.direction();
        [self.start[0] + d[0] * offset, self.start[1] + d[1] * offset]
    }
}

/// Room use; drives rule checks (minimum areas, ventilation), fixtures and loads.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomUse {
    Entrance,
    Majlis,
    Living,
    Dining,
    Family,
    Kitchen,
    Pantry,
    Bedroom,
    MasterBedroom,
    MaidRoom,
    Bathroom,
    Wc,
    Laundry,
    Store,
    Corridor,
    Stair,
    Lobby,
    Garage,
    Plant,
    Balcony,
    Terrace,
    Roof,
    Other(String),
}

/// A space bounded by walls. The boundary follows wall centrelines (closed polygon,
/// counter-clockwise, no repeated last point). Net areas subtract half wall thicknesses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Room {
    pub id: Id,
    pub level: Id,
    pub name: String,
    #[serde(rename = "use")]
    pub room_use: RoomUse,
    pub boundary: Vec<P2>,
    /// Finished ceiling height above the floor; `None` means level height minus slab.
    pub ceiling_height: Option<f64>,
    pub floor_finish: Option<String>,
}

impl Room {
    /// Gross area enclosed by the centreline boundary (shoelace formula).
    pub fn gross_area(&self) -> f64 {
        polygon_area(&self.boundary).abs()
    }
}

/// A floor or ceiling slab. `top` is the slab's top relative to the level's floor (usually 0).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Slab {
    pub id: Id,
    pub level: Id,
    pub outline: Vec<P2>,
    /// Holes such as stair openings and shafts.
    pub holes: Vec<Vec<P2>>,
    pub thickness: f64,
    pub top: f64,
    pub material: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RoofKind {
    /// Flat roof with a fall for drainage (ratio, e.g. 0.01 = 1 %) and a parapet.
    Flat { fall: f64, parapet_height: f64 },
    /// Duo-pitch roof; `pitch_deg` from horizontal, ridge parallel to `ridge_direction`.
    Pitched { pitch_deg: f64, ridge_direction: P2 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Roof {
    pub id: Id,
    pub level: Id,
    pub outline: Vec<P2>,
    pub thickness: f64,
    pub kind: RoofKind,
    pub material: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StairKind {
    Straight,
    /// Two parallel flights with a half landing (U-turn).
    DogLeg,
    /// Two flights at a right angle with a quarter landing.
    LShaped,
}

/// A stair between two levels. Riser count and going are explicit so checks can test them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stair {
    pub id: Id,
    pub from_level: Id,
    pub to_level: Id,
    pub kind: StairKind,
    /// Plan position of the first riser's centre.
    pub origin: P2,
    /// Walking direction of the first flight, degrees anticlockwise from +X.
    pub direction_deg: f64,
    pub width: f64,
    pub risers: u32,
    /// Horizontal depth of each tread.
    pub going: f64,
    pub landing_depth: f64,
    pub material: String,
}

impl Stair {
    /// Riser height derived from the level difference; checks compare this to the rule pack.
    pub fn riser_height(&self, levels: &[Level]) -> Option<f64> {
        let from = levels.iter().find(|l| l.id == self.from_level)?;
        let to = levels.iter().find(|l| l.id == self.to_level)?;
        (self.risers > 0).then(|| (to.elevation - from.elevation) / self.risers as f64)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShaftPurpose {
    Plumbing,
    Electrical,
    Hvac,
    Mixed,
}

/// A vertical service shaft or riser through several levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shaft {
    pub id: Id,
    pub outline: Vec<P2>,
    pub from_level: Id,
    pub to_level: Id,
    pub purpose: ShaftPurpose,
}

// ---------------------------------------------------------------------------------------
// Openings
// ---------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoorOperation {
    /// Single leaf hinged on the left when viewed from the side it opens towards.
    SingleLeft,
    SingleRight,
    Double,
    Sliding,
    Pocket,
}

/// A door hosted in a wall. `offset` is from the wall's `start` to the door's centre.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Door {
    pub id: Id,
    pub wall: Id,
    pub offset: f64,
    /// Clear opening width.
    pub width: f64,
    pub height: f64,
    pub operation: DoorOperation,
    /// Room the leaf swings into; `None` for sliding doors or exterior swing.
    pub opens_into: Option<Id>,
    pub frame_material: String,
    pub leaf_material: String,
    pub fire_rating_min: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowOperation {
    Fixed,
    Casement,
    Sliding,
    TopHung,
}

/// A window hosted in a wall. `sill` is the sill height above the level's floor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub id: Id,
    pub wall: Id,
    pub offset: f64,
    pub width: f64,
    pub height: f64,
    pub sill: f64,
    pub operation: WindowOperation,
    pub panes: u32,
    pub frame_material: String,
    pub glazing: String,
}

// ---------------------------------------------------------------------------------------
// Services (MEP)
// ---------------------------------------------------------------------------------------

/// Plumbing fixture kinds; drive fixture units (from the rule pack), symbols and connections.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixtureKind {
    Wc,
    Basin,
    Shower,
    Bathtub,
    Bidet,
    /// Hand-held bidet spray, common in the Gulf.
    Shattaf,
    KitchenSink,
    Dishwasher,
    WashingMachine,
    FloorDrain,
    Ablution,
    Other(String),
}

/// A plumbing fixture placed in a room. `position` is in plan; the connection heights come
/// from the fixture kind's defaults in the rule pack unless `connections` overrides them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fixture {
    pub id: Id,
    pub room: Id,
    pub kind: FixtureKind,
    pub position: P2,
    pub rotation_deg: f64,
    pub connections: Vec<Connection>,
}

/// A connection point on a fixture, device or equipment item, by system kind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Connection {
    pub system: SystemKind,
    /// Offset from the element's origin, in its own rotated frame, metres (z above floor).
    pub at: P3,
}

/// Electrical and low-voltage devices.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DeviceKind {
    Socket {
        amps: u32,
        gangs: u32,
    },
    Switch {
        gangs: u32,
        two_way: bool,
    },
    Light {
        watts: f64,
    },
    /// Fused spur or isolator for a fixed appliance (water heater, AC, cooker).
    Isolator {
        amps: u32,
    },
    DataPoint,
    SmokeDetector,
    Other {
        name: String,
    },
}

/// A device on a wall or ceiling. `height` is above the level's floor (ceiling devices use
/// the room's ceiling height).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: Id,
    pub room: Id,
    pub kind: DeviceKind,
    pub position: P2,
    pub height: f64,
    /// Design load used by circuit checks, watts.
    pub load_w: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EquipmentKind {
    DistributionBoard { ways: u32, main_rating_a: u32 },
    Meter,
    WaterTank { litres: f64 },
    Pump { kw: f64 },
    WaterHeater { litres: f64, kw: f64 },
    AcIndoor { cooling_kw: f64 },
    AcOutdoor { cooling_kw: f64 },
    Manhole,
    Other { name: String },
}

/// Plant and equipment items.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Equipment {
    pub id: Id,
    pub level: Id,
    pub room: Option<Id>,
    pub kind: EquipmentKind,
    pub position: P3,
    pub rotation_deg: f64,
    pub connections: Vec<Connection>,
}

/// Service system kinds. One [`System`] per network (for example one cold-water network).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemKind {
    ColdWater,
    HotWater,
    Drainage,
    Vent,
    Rainwater,
    Power,
    Lighting,
    Data,
    HvacSupply,
    HvacReturn,
    Refrigerant,
    Condensate,
    FireAlarm,
}

impl SystemKind {
    /// Gravity systems must fall towards their outlet; checks use the rule pack's minimum.
    pub fn is_gravity(self) -> bool {
        matches!(self, Self::Drainage | Self::Rainwater | Self::Condensate)
    }
}

/// What sits at a network node.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NodeKind {
    /// Where the system is fed or discharges: tank, board, main, manhole.
    Source {
        element: Id,
    },
    /// A connection on a fixture, device or equipment item.
    Terminal {
        element: Id,
    },
    Junction,
    /// A vertical riser passing through a shaft.
    Riser {
        shaft: Option<Id>,
    },
    /// An open end; always a check failure unless capped.
    Cap,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: Id,
    pub position: P3,
    pub kind: NodeKind,
}

/// Size of a segment; the kind matches its system (pipes, cables, ducts).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SegmentSize {
    Pipe { nominal_mm: f64 },
    Cable { cores: u32, csa_mm2: f64 },
    Duct { width_mm: f64, height_mm: f64 },
    RoundDuct { diameter_mm: f64 },
}

/// A run between two nodes. `route` holds intermediate bend points (absolute, metres);
/// the run goes `from` → route… → `to`. `size` is `None` until sizing fills it in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Segment {
    pub id: Id,
    pub from: Id,
    pub to: Id,
    pub route: Vec<P3>,
    pub size: Option<SegmentSize>,
    pub material: String,
}

/// A connected service network. Must form a tree from its source for supply, power and
/// drainage systems; checks report open ends, loops, missing falls and undersized runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct System {
    pub id: Id,
    pub kind: SystemKind,
    pub name: String,
    pub nodes: Vec<Node>,
    pub segments: Vec<Segment>,
}

/// A final circuit from a distribution board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Circuit {
    pub id: Id,
    pub board: Id,
    pub way: u32,
    pub purpose: CircuitPurpose,
    pub protective_device_a: u32,
    pub devices: Vec<Id>,
    /// Cable size; `None` until sizing fills it in.
    pub cable: Option<SegmentSize>,
    /// Route of the cable run from the board (absolute points), for lengths and drawings.
    pub route: Vec<P3>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CircuitPurpose {
    Lighting,
    Sockets,
    FixedAppliance,
    AirConditioning,
    WaterHeating,
    Cooker,
    Other(String),
}

// ---------------------------------------------------------------------------------------
// Rule packs
// ---------------------------------------------------------------------------------------

/// How much a rule value can be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleStatus {
    /// Engineering default chosen by the project; not tied to a jurisdiction.
    Default,
    /// Taken from a cited code clause and checked against the source by a person.
    Verified,
    /// Believed correct but not yet checked against the cited source.
    Unverified,
}

/// One named value of a rule pack, e.g. `stair.riser_max = 0.18 m`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleValue {
    pub id: Id,
    pub value: f64,
    pub unit: String,
    pub description: String,
    /// Citation (code, edition, clause) or "engineering default".
    pub source: String,
    pub status: RuleStatus,
}

/// A check expressed in the assertion language, using rule values by id (`$stair.riser_max`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleCheck {
    pub id: Id,
    pub applies_to: String,
    pub expr: String,
    pub message: String,
}

/// A rule pack: values and checks. Packs are data files under `rules/` and stack in order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RulePack {
    pub id: Id,
    pub name: String,
    pub jurisdiction: Option<String>,
    pub version: String,
    pub values: BTreeMap<Id, RuleValue>,
    pub checks: Vec<RuleCheck>,
}

// ---------------------------------------------------------------------------------------
// Drawing sheets
// ---------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SheetView {
    /// Horizontal cut at `cut_height` above the level's floor (default 1.2 m).
    Plan { level: Id, cut_height: f64 },
    /// Vertical cut along a line, looking to the left of `from`→`to`.
    Section { from: P2, to: P2 },
    /// Elevation of the building seen from a compass direction.
    Elevation { facing: Compass },
    /// A plan showing one discipline's services on a level.
    ServicesPlan { level: Id, systems: Vec<SystemKind> },
    /// Schematic riser diagram of one or more systems.
    RiserDiagram { systems: Vec<SystemKind> },
    /// Electrical single-line diagram of a board and its circuits.
    SingleLine { board: Id },
    /// Tabular schedule.
    Schedule { of: ScheduleOf },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Compass {
    North,
    East,
    South,
    West,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScheduleOf {
    Rooms,
    Doors,
    Windows,
    Fixtures,
    Circuits,
    Equipment,
}

/// One drawing sheet. `scale` is the denominator (100 = 1:100). Paper sizes are ISO (A0–A4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub id: Id,
    pub title: String,
    pub paper: String,
    pub scale: u32,
    pub view: SheetView,
}

// ---------------------------------------------------------------------------------------
// Geometry helpers
// ---------------------------------------------------------------------------------------

/// Signed area of a simple polygon (positive when counter-clockwise), shoelace formula.
pub fn polygon_area(points: &[P2]) -> f64 {
    let n = points.len();
    if n < 3 {
        return 0.0;
    }
    let mut twice = 0.0;
    for i in 0..n {
        let (a, b) = (points[i], points[(i + 1) % n]);
        twice += a[0] * b[1] - b[0] * a[1];
    }
    twice / 2.0
}

/// Length of a polyline through 3D points.
pub fn polyline_length(points: &[P3]) -> f64 {
    points
        .windows(2)
        .map(|w| {
            let d = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wall_type_thickness_sums_layers() {
        let t = WallType {
            id: "ext_300".into(),
            name: "External block".into(),
            external: true,
            layers: vec![
                Layer {
                    material: "render".into(),
                    thickness: 0.02,
                    function: LayerFunction::Finish,
                },
                Layer {
                    material: "block".into(),
                    thickness: 0.2,
                    function: LayerFunction::Structure,
                },
                Layer {
                    material: "insulation".into(),
                    thickness: 0.05,
                    function: LayerFunction::Insulation,
                },
                Layer {
                    material: "plaster".into(),
                    thickness: 0.015,
                    function: LayerFunction::Finish,
                },
            ],
        };
        assert!((t.thickness() - 0.285).abs() < 1e-12);
    }

    #[test]
    fn room_area_and_wall_points() {
        let room = Room {
            id: "majlis".into(),
            level: "ground".into(),
            name: "Majlis".into(),
            room_use: RoomUse::Majlis,
            boundary: vec![[0.0, 0.0], [6.0, 0.0], [6.0, 5.0], [0.0, 5.0]],
            ceiling_height: Some(3.3),
            floor_finish: None,
        };
        assert_eq!(room.gross_area(), 30.0);
        let wall = Wall {
            id: "w".into(),
            level: "ground".into(),
            wall_type: "ext_300".into(),
            start: [0.0, 0.0],
            end: [0.0, 4.0],
            height: None,
            base_offset: 0.0,
        };
        assert_eq!(wall.length(), 4.0);
        assert_eq!(wall.point_at(1.5), [0.0, 1.5]);
    }

    #[test]
    fn stair_riser_height_from_levels() {
        let levels = vec![
            Level {
                id: "ground".into(),
                name: "Ground".into(),
                elevation: 0.0,
                height: 3.6,
            },
            Level {
                id: "first".into(),
                name: "First".into(),
                elevation: 3.6,
                height: 3.4,
            },
        ];
        let stair = Stair {
            id: "s".into(),
            from_level: "ground".into(),
            to_level: "first".into(),
            kind: StairKind::DogLeg,
            origin: [0.0, 0.0],
            direction_deg: 90.0,
            width: 1.2,
            risers: 20,
            going: 0.28,
            landing_depth: 1.2,
            material: "marble".into(),
        };
        assert!((stair.riser_height(&levels).unwrap() - 0.18).abs() < 1e-12);
        assert!(SystemKind::Drainage.is_gravity());
        assert!(!SystemKind::ColdWater.is_gravity());
        assert!(
            (polyline_length(&[[0.0, 0.0, 0.0], [3.0, 4.0, 0.0], [3.0, 4.0, 2.0]]) - 7.0).abs()
                < 1e-12
        );
    }

    #[test]
    fn serde_uses_snake_case_and_tags() {
        assert_eq!(
            serde_json::to_string(&RoomUse::MasterBedroom).unwrap(),
            "\"master_bedroom\""
        );
        let device = DeviceKind::Socket { amps: 13, gangs: 2 };
        let json = serde_json::to_string(&device).unwrap();
        assert_eq!(json, r#"{"kind":"socket","amps":13,"gangs":2}"#);
        let back: DeviceKind = serde_json::from_str(&json).unwrap();
        assert_eq!(back, device);
        let roof = RoofKind::Flat {
            fall: 0.01,
            parapet_height: 1.1,
        };
        let round: RoofKind = serde_json::from_str(&serde_json::to_string(&roof).unwrap()).unwrap();
        assert_eq!(round, roof);
    }
}
