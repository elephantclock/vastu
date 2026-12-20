//! Building information model (BIM) for Vastu: the shared contract of the buildings track.
//!
//! Everything that produces or reads a building uses these types: the building compiler
//! (`build.toml` → model → geometry), drawings (plans, sections, elevations, MEP layouts),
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
    /// Plot, datum and ground conditions. `None` when the world declares no `[site]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<Site>,
    /// Structural frame and preliminary design. `None` when the world declares no structure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structure: Option<Structure>,
    /// Project revision, status and issue history. Defaults when the world declares none.
    #[serde(default, skip_serializing_if = "Project::is_default")]
    pub project: Project,
}

/// Issue state of the design. Construction issue is deliberately absent: it needs a licensed
/// engineer's stamp, outside Vastu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProjectStatus {
    /// Early design, not yet circulated.
    #[default]
    Preliminary,
    /// Issued for review by others.
    ForReview,
    /// Issued for a permit application.
    ForPermit,
}

impl ProjectStatus {
    /// File spelling, e.g. `for-review`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Preliminary => "preliminary",
            Self::ForReview => "for-review",
            Self::ForPermit => "for-permit",
        }
    }

    /// Printed form, e.g. `For review`.
    pub fn label(self) -> &'static str {
        match self {
            Self::Preliminary => "Preliminary",
            Self::ForReview => "For review",
            Self::ForPermit => "For permit",
        }
    }

    /// Parse the file spelling.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "preliminary" => Some(Self::Preliminary),
            "for-review" => Some(Self::ForReview),
            "for-permit" => Some(Self::ForPermit),
            _ => None,
        }
    }
}

/// One line of the issue history.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revision {
    pub id: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    pub note: String,
}

/// Revision, status, date and issue history printed on drawings, schedules and the IFC header.
/// Never read from the clock: every field comes from the world file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    /// Current revision id; `None` prints as `A`.
    pub revision: Option<String>,
    pub status: ProjectStatus,
    /// `YYYY-MM-DD`; defaults to the date of the current revision when that is listed.
    pub date: Option<String>,
    /// Issue history in file order.
    pub revisions: Vec<Revision>,
}

impl Building {
    /// Level of a device: its room's level, or its own `level` when it is outside any room.
    pub fn device_level<'a>(&'a self, d: &'a Device) -> Option<&'a str> {
        match &d.room {
            Some(room) => self
                .rooms
                .iter()
                .find(|r| &r.id == room)
                .map(|r| r.level.as_str()),
            None => d.level.as_deref(),
        }
    }

    /// Lines for the header rows of schedules and workbooks: project, revision, status, date
    /// (when known) and the issue history. `date` overrides the project date.
    pub fn header_lines(&self, date: Option<&str>) -> Vec<String> {
        let p = &self.project;
        let mut lines = vec![
            format!("Project: {}", self.name),
            format!("Revision: {}", p.revision_id()),
            format!("Status: {}", p.status.label()),
        ];
        if let Some(date) = date.or(p.date.as_deref()) {
            lines.push(format!("Date: {date}"));
        }
        for r in &p.revisions {
            lines.push(format!("Issue {}: {}: {}", r.id, r.date, r.note));
        }
        lines
    }
}

impl Project {
    /// Current revision id, `A` when the world names none.
    pub fn revision_id(&self) -> &str {
        self.revision.as_deref().unwrap_or("A")
    }

    fn is_default(&self) -> bool {
        *self == Self::default()
    }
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
/// Polyline walls in `build.toml` expand to one `Wall` per segment with ids `<id>_<n>` (n from 1).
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
    /// Cast on the ground (slab on grade, bearing on compacted fill) rather than spanning
    /// between beams or walls. Structural design gives it a crack-control mesh only and
    /// takes it as the lower lateral restraint of the columns through it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub on_grade: bool,
}

fn is_false(v: &bool) -> bool {
    !*v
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
    /// Fixed-temperature or rate-of-rise heat detector (kitchens, laundries).
    HeatDetector,
    /// Break-glass manual call point of the fire alarm system.
    ManualCallPoint,
    /// Fire alarm sounder or sounder-beacon.
    Sounder,
    /// Extract fan (bathroom, kitchen); `litres_per_s` is the design extract rate.
    ExtractFan {
        litres_per_s: f64,
    },
    /// Room thermostat or AC controller.
    Thermostat,
    /// Self-contained emergency luminaire.
    EmergencyLight,
    // --- HVAC block (w22-hvac) ---
    /// Air terminal on a ducted AC zone: a supply diffuser (`supply = true`) or a return
    /// grille (`supply = false`). `litres_per_s` is its design airflow.
    Diffuser {
        supply: bool,
        litres_per_s: f64,
    },
    // --- end HVAC block ---
    Other {
        name: String,
    },
}

/// A device on a wall or ceiling. `height` is above the level's floor (ceiling devices use
/// the room's ceiling height).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: Id,
    /// Room the device serves; `None` for devices outside rooms (rooftop AC isolators).
    #[serde(default)]
    pub room: Option<Id>,
    /// Level of a device outside any room. Ignored when `room` is set: the room's level wins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<Id>,
    pub kind: DeviceKind,
    pub position: P2,
    pub height: f64,
    /// Design load used by circuit checks, watts.
    pub load_w: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EquipmentKind {
    DistributionBoard {
        ways: u32,
        main_rating_a: u32,
    },
    Meter,
    WaterTank {
        litres: f64,
    },
    Pump {
        kw: f64,
    },
    WaterHeater {
        litres: f64,
        kw: f64,
    },
    AcIndoor {
        cooling_kw: f64,
    },
    AcOutdoor {
        cooling_kw: f64,
    },
    /// Legacy name of an inspection chamber of unknown depth; prefer `InspectionChamber`.
    Manhole,
    /// Fire alarm control panel (the source of the fire alarm system).
    FireAlarmPanel,
    /// Drainage inspection chamber; `depth_m` is cover level to invert.
    InspectionChamber {
        depth_m: f64,
    },
    /// Solar water heater with its storage cylinder.
    SolarWaterHeater {
        litres: f64,
    },
    /// Extra-low-voltage rack: router, NVR, intercom and data patching.
    ElvRack,
    Other {
        name: String,
    },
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
///
/// A system may have several sources (one [`NodeKind::Source`] node each, for example one
/// per water heater); it is then a forest and every component must hold exactly one source.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct System {
    pub id: Id,
    pub kind: SystemKind,
    pub name: String,
    pub nodes: Vec<Node>,
    pub segments: Vec<Segment>,
    /// `route = "auto"`: the services router (`vastu-services`) fills nodes and segments.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
    /// Elements served, by id. Empty means every element whose kind connects to this
    /// system kind and is not claimed by another system (see `vastu-services`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub terminals: Vec<Id>,
}

impl System {
    /// Ids of the elements feeding this system, in node order.
    pub fn sources(&self) -> impl Iterator<Item = &str> {
        self.nodes.iter().filter_map(|n| match &n.kind {
            NodeKind::Source { element } => Some(element.as_str()),
            _ => None,
        })
    }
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

/// One named text value of a rule pack, e.g. `services.material.cold_water = "pp_r"`.
/// Used for choices that are not numbers, such as default pipe and cable materials.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleText {
    pub id: Id,
    pub value: String,
    pub description: String,
    /// Citation (code, edition, clause), "engineering default" or "practice".
    pub source: String,
    pub status: RuleStatus,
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
    /// Text values (`[texts."id"]` tables); later packs override earlier ones by id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub texts: BTreeMap<Id, RuleText>,
}

impl RulePack {
    /// A numeric value by id, or `fallback` when the pack does not define it.
    pub fn value_or(&self, id: &str, fallback: f64) -> f64 {
        self.values.get(id).map_or(fallback, |v| v.value)
    }
    /// A text value by id, or `fallback` when the pack does not define it.
    pub fn text_or<'a>(&'a self, id: &str, fallback: &'a str) -> &'a str {
        self.texts.get(id).map_or(fallback, |t| t.value.as_str())
    }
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
    /// A plan showing services of the given system kinds (disciplines) on a level.
    ServicesPlan {
        level: Id,
        #[serde(alias = "disciplines")]
        systems: Vec<SystemKind>,
    },
    /// Schematic riser diagram of one or more systems.
    RiserDiagram { systems: Vec<SystemKind> },
    /// Electrical single-line diagram of one board and its circuits, or of the whole
    /// installation from the main board when `board` is `None`.
    SingleLine {
        #[serde(default)]
        board: Option<Id>,
    },
    /// Riser (schematic vertical) diagram of one system, by system id.
    Riser { system: Id },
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
// Site and structure
// ---------------------------------------------------------------------------------------

/// Mandatory note on every engineering output derived from this model.
pub const NOT_FOR_CONSTRUCTION: &str =
    "Not for construction: requires review and stamp by a licensed engineer";
/// Status carried by every structural result produced by the preliminary designer.
pub const PRELIMINARY: &str = "preliminary — requires structural engineer design and stamp";

/// How far a design input can be trusted. Mirrors [`RuleStatus`], with `practice` added
/// for values that are common UAE practice but not taken from a cited document.
/// Mapping to rule packs: `assumed`/`practice` → `default`, `unverified` → `unverified`,
/// `verified` → `verified`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueStatus {
    /// Placeholder chosen without a source; replace before design.
    #[default]
    Assumed,
    /// Common practice, not from a cited document.
    Practice,
    /// Taken from a cited document but not yet checked against it by a person.
    Unverified,
    /// Checked against the cited source by a person.
    Verified,
}

/// A design value with its provenance.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DesignValue {
    pub value: f64,
    /// Citation (document, page, requirement id) or "practice".
    pub source: String,
    pub status: ValueStatus,
}

impl DesignValue {
    pub fn new(value: f64, source: &str, status: ValueStatus) -> Self {
        Self {
            value,
            source: source.into(),
            status,
        }
    }
}

/// The plot and its ground. Levels are measured from the same datum as `ground_level`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Site {
    /// Plot boundary, closed polygon (no repeated last point), counter-clockwise.
    #[serde(default)]
    pub plot: Vec<P2>,
    /// Sector and plot number from the affection plan.
    #[serde(default)]
    pub plot_number: Option<String>,
    /// What level 0.00 is, e.g. "finished plot level, +4.35 m DMT datum".
    #[serde(default)]
    pub datum: String,
    /// Finished ground level around the building, relative to the datum.
    #[serde(default)]
    pub ground_level: f64,
    pub soil: Soil,
    /// Plot edges that face a street: edge `i` runs from `plot[i]` to `plot[i + 1]` (the
    /// last edge closes the polygon). Empty when not known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub street_edges: Vec<usize>,
    /// The buildings on the plot and their planning role. Elements are assigned to a
    /// building by plan position inside its outline. Empty when not classified (then the
    /// whole model is one principal building).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buildings: Vec<SiteBuilding>,
}

/// Planning role of a building on the plot.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildingRole {
    /// The main dwelling; the plot setbacks apply to it.
    #[default]
    Principal,
    /// An ancillary building with a secondary function (majlis, service block, utility
    /// room, garage); the accessory-building provisions apply to it.
    Accessory,
}

/// What an accessory building is for (planning codes give rows per use).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BuildingUse {
    #[default]
    Dwelling,
    Majlis,
    Service,
    Utility,
    Garage,
    Other,
}

/// One building on the plot: a plan outline (external wall faces) with its role.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SiteBuilding {
    pub id: Id,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub role: BuildingRole,
    #[serde(default, rename = "use")]
    pub building_use: BuildingUse,
    /// Closed plan polygon (no repeated last point) enclosing the building's walls, slabs
    /// and roofs.
    pub outline: Vec<P2>,
}

/// Ground conditions used by foundation design. From the approved geotechnical report
/// when one exists (GS-078, GS-079); otherwise a marked practice value.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Soil {
    /// Allowable (service) bearing pressure, kPa.
    pub allowable_bearing_kpa: f64,
    /// Design groundwater depth below `ground_level`, metres.
    pub groundwater_depth: f64,
    /// Bulk unit weight of backfill, kN/m3.
    pub unit_weight_kn_m3: f64,
    /// Depth of footing undersides below `ground_level`, metres.
    pub founding_depth: f64,
    pub source: String,
    pub status: ValueStatus,
}

/// Orientation of a grid axis: `x` is the line x = offset (it runs north-south).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GridDirection {
    X,
    Y,
}

/// One named setting-out axis, e.g. "A" at x = 3.15 or "1" at y = 6.15.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GridAxis {
    pub name: String,
    pub direction: GridDirection,
    pub offset: f64,
}

/// Structural element classes; concrete grade and cover are set per class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ElementClass {
    Foundation,
    GroundBeam,
    Column,
    Beam,
    Slab,
    Wall,
}

/// Concrete for one element class.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ConcreteSpec {
    pub element: ElementClass,
    /// Grade label, e.g. "C35".
    pub grade: String,
    /// Specified compressive strength (f'c / fck), MPa.
    pub fck_mpa: f64,
    /// Nominal cover to main reinforcement, mm.
    pub cover_mm: f64,
    /// Exposure class and cement, e.g. "below ground, sulphate-resisting cement".
    pub exposure: String,
    pub source: String,
    pub status: ValueStatus,
}

/// Concrete grades per element class and reinforcing steel.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StructuralMaterials {
    #[serde(default)]
    pub concrete: Vec<ConcreteSpec>,
    /// Yield strength of main bars, MPa.
    #[serde(default)]
    pub steel_main_fy_mpa: DesignValue,
    /// Yield strength of links and ties, MPa.
    #[serde(default)]
    pub steel_links_fy_mpa: DesignValue,
}

/// Live load for one room use.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LiveLoad {
    #[serde(rename = "use")]
    pub room_use: RoomUse,
    pub kn_m2: f64,
    pub source: String,
    pub status: ValueStatus,
}

/// Gravity loads and factors used by the preliminary design.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Loads {
    /// Live loads per room use; uses not listed take `default_live`.
    #[serde(default)]
    pub live: Vec<LiveLoad>,
    /// Live load for room uses without an entry, kN/m2.
    #[serde(default)]
    pub default_live: DesignValue,
    /// Finishes, screed, ceilings and services on floors, kN/m2.
    #[serde(default)]
    pub superimposed_dead: DesignValue,
    /// Insulation, screed to falls, membrane and tiles on roof slabs, kN/m2.
    #[serde(default)]
    pub roof_superimposed_dead: DesignValue,
    /// Live load on roofs without stair access, kN/m2 (equipment added separately).
    #[serde(default)]
    pub inaccessible_roof_live: DesignValue,
    /// Reinforced concrete unit weight, kN/m3.
    #[serde(default)]
    pub concrete_density: DesignValue,
    /// Masonry wall unit weight including plaster, kN/m3.
    #[serde(default)]
    pub masonry_density: DesignValue,
    /// Ultimate limit state factors (dead, live).
    #[serde(default)]
    pub dead_factor: f64,
    #[serde(default)]
    pub live_factor: f64,
}

/// A member cross-section in its local frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Section {
    /// `b` along the local x axis, `h` along local y.
    Rect {
        b: f64,
        h: f64,
    },
    Circle {
        d: f64,
    },
}

/// One storey length of a column. Segments of one vertical line share `line`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub id: Id,
    /// Vertical column line, e.g. "c07"; the footing supports the lowest segment.
    pub line: Id,
    /// Storey this segment belongs to.
    pub level: Id,
    pub at: P2,
    /// Grid reference such as "B/3", when the column sits on two axes.
    #[serde(default)]
    pub grid: Option<String>,
    /// Absolute bottom and top, metres.
    pub base: f64,
    pub top: f64,
    pub section: Section,
    /// Rotation of the local x axis from +X, degrees anticlockwise.
    #[serde(default)]
    pub rotation_deg: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BeamKind {
    /// Supports a suspended floor slab.
    Floor,
    /// Supports a roof slab.
    Roof,
    /// Ground (tie) beam below the ground floor, carrying ground-floor walls.
    Ground,
}

/// A beam between two supports (columns or other beams), described by its centreline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Beam {
    pub id: Id,
    pub kind: BeamKind,
    /// Level whose floor (or roof) the beam supports.
    pub level: Id,
    pub start: P2,
    pub end: P2,
    /// Absolute top of the beam, metres.
    pub top: f64,
    /// Width and overall depth.
    pub b: f64,
    pub h: f64,
    /// Supporting columns or beams at the ends, start first.
    #[serde(default)]
    pub supports: Vec<Id>,
}

impl Beam {
    pub fn span(&self) -> f64 {
        let (dx, dy) = (self.end[0] - self.start[0], self.end[1] - self.start[1]);
        (dx * dx + dy * dy).sqrt()
    }
}

/// Foundation shapes. `l` is along X, `w` along Y.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FootingShape {
    /// Pad under one column.
    Isolated { l: f64, w: f64 },
    /// Rectangular pad under several columns.
    Combined { l: f64, w: f64 },
    /// Strip along a centreline.
    Strip { path: Vec<P2>, width: f64 },
    /// Raft under an outline.
    Raft { outline: Vec<P2> },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Footing {
    pub id: Id,
    pub shape: FootingShape,
    /// Plan centre (isolated and combined pads).
    pub at: P2,
    pub thickness: f64,
    /// Absolute level of the underside (founding level), metres.
    pub bottom: f64,
    /// Column ids (lowest segments) carried by this footing.
    #[serde(default)]
    pub supports: Vec<Id>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpanDirection {
    /// Spans along X (supports on lines x = const).
    OneWayX,
    OneWayY,
    TwoWay,
}

/// Design of one slab panel: an architectural slab over (or under) a room.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlabDesign {
    pub id: Id,
    /// Architectural [`Slab`] id.
    pub slab: Id,
    /// Room whose plan defines the panel.
    #[serde(default)]
    pub panel: Option<Id>,
    pub span_direction: SpanDirection,
    pub short_span: f64,
    pub long_span: f64,
    /// Thickness from the span/depth rule, metres.
    pub required_thickness: f64,
    /// Thickness used (the architectural slab), metres.
    pub thickness: f64,
}

/// A set of identical bars, as on a bar bending schedule.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RebarSet {
    /// Bar mark, e.g. "f03-b1".
    pub mark: String,
    /// Element carrying the bars.
    pub host: Id,
    pub diameter_mm: u32,
    /// Shape code in the style of BS 8666 ("00" straight, "21" U-bar, "51" closed link).
    pub shape_code: String,
    pub count: u32,
    #[serde(default)]
    pub spacing_mm: Option<u32>,
    /// Cut length of one bar, mm.
    pub cut_length_mm: u32,
    /// Placement, e.g. "bottom x", "top", "links".
    pub layer: String,
}

/// Result of one design check on one member.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MemberCheck {
    pub element: Id,
    /// Check name, e.g. "bearing_pressure", "span_depth", "flexure", "axial", "cover".
    pub check: String,
    pub value: f64,
    pub limit: f64,
    pub unit: String,
    /// value / limit for upper limits (limit / value for lower limits).
    pub utilisation: f64,
    pub pass: bool,
    /// Formula or rule used.
    pub basis: String,
}

/// Structural frame of the building with its preliminary design.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Structure {
    /// [`PRELIMINARY`] for designer output.
    #[serde(default)]
    pub status: String,
    /// [`NOT_FOR_CONSTRUCTION`].
    #[serde(default)]
    pub note: String,
    /// Members laid out by the designer (true) or authored explicitly (false).
    #[serde(default)]
    pub auto: bool,
    /// Largest beam span between supports the layout aims for, metres.
    #[serde(default)]
    pub span_limit: f64,
    #[serde(default)]
    pub materials: StructuralMaterials,
    #[serde(default)]
    pub loads: Loads,
    #[serde(default)]
    pub grid: Vec<GridAxis>,
    #[serde(default)]
    pub columns: Vec<Column>,
    #[serde(default)]
    pub beams: Vec<Beam>,
    #[serde(default)]
    pub footings: Vec<Footing>,
    #[serde(default)]
    pub slabs: Vec<SlabDesign>,
    #[serde(default)]
    pub rebar: Vec<RebarSet>,
    #[serde(default)]
    pub checks: Vec<MemberCheck>,
    /// Assumptions and simplifications behind the design, in order.
    #[serde(default)]
    pub assumptions: Vec<String>,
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
    #[test]
    fn slab_on_grade_and_site_buildings_default_and_round_trip() {
        // Old JSON without the new fields loads with defaults and writes back unchanged.
        let old = r#"{"id":"s","level":"g","outline":[[0.0,0.0],[1.0,0.0],[1.0,1.0]],"holes":[],"thickness":0.15,"top":0.0,"material":"concrete"}"#;
        let slab: Slab = serde_json::from_str(old).unwrap();
        assert!(!slab.on_grade);
        assert_eq!(serde_json::to_string(&slab).unwrap(), old);
        let grade = Slab {
            on_grade: true,
            ..slab
        };
        let json = serde_json::to_string(&grade).unwrap();
        assert!(json.ends_with(r#","on_grade":true}"#));
        assert_eq!(serde_json::from_str::<Slab>(&json).unwrap(), grade);
        let site: Site = serde_json::from_str(
            r#"{"soil":{"allowable_bearing_kpa":150,"groundwater_depth":3,"unit_weight_kn_m3":18,
            "founding_depth":1.5,"source":"practice","status":"practice"}}"#,
        )
        .unwrap();
        assert!(site.street_edges.is_empty() && site.buildings.is_empty());
        let json = serde_json::to_string(&site).unwrap();
        assert!(!json.contains("street_edges") && !json.contains("buildings"));
        let annex: SiteBuilding = serde_json::from_str(
            r#"{"id":"annex","role":"accessory","use":"majlis","outline":[[0,0],[9,0],[9,4.5]]}"#,
        )
        .unwrap();
        assert_eq!(
            (annex.role, annex.building_use, annex.name.as_str()),
            (BuildingRole::Accessory, BuildingUse::Majlis, "")
        );
        let plain: SiteBuilding = serde_json::from_str(r#"{"id":"v","outline":[]}"#).unwrap();
        assert_eq!(
            (plain.role, plain.building_use),
            (BuildingRole::Principal, BuildingUse::Dwelling)
        );
        let full = Site {
            street_edges: vec![0],
            buildings: vec![annex],
            ..site
        };
        let json = serde_json::to_string(&full).unwrap();
        assert!(json.contains(r#""street_edges":[0]"#) && json.contains(r#""use":"majlis""#));
        assert_eq!(serde_json::from_str::<Site>(&json).unwrap(), full);
    }

    #[test]
    fn site_and_structure_round_trip_with_defaults() {
        // Worlds written before the structure contract still load, and keep their JSON.
        let old = Building {
            id: "b".into(),
            ..Default::default()
        };
        let json = serde_json::to_string(&old).unwrap();
        assert!(!json.contains("site") && !json.contains("structure"));
        let back: Building = serde_json::from_str(&json).unwrap();
        assert_eq!(back, old);
        // Minimal structure: everything but the soil has a default.
        let minimal: Building = serde_json::from_str(
            r#"{"id":"b","name":"","levels":[],"wall_types":[],"walls":[],"rooms":[],"slabs":[],
            "roofs":[],"stairs":[],"shafts":[],"doors":[],"windows":[],"fixtures":[],"devices":[],
            "equipment":[],"systems":[],"circuits":[],"rule_packs":[],"sheets":[],
            "site":{"soil":{"allowable_bearing_kpa":150,"groundwater_depth":3,"unit_weight_kn_m3":18,
            "founding_depth":1.5,"source":"practice","status":"practice"}},"structure":{"auto":true}}"#,
        )
        .unwrap();
        let site = minimal.site.as_ref().unwrap();
        assert_eq!(site.soil.status, ValueStatus::Practice);
        assert_eq!(site.ground_level, 0.0);
        let s = minimal.structure.as_ref().unwrap();
        assert!(s.auto && s.columns.is_empty() && s.loads.live.is_empty());
        // Full structure round trip.
        let full = Structure {
            status: PRELIMINARY.into(),
            note: NOT_FOR_CONSTRUCTION.into(),
            auto: true,
            span_limit: 6.0,
            grid: vec![GridAxis {
                name: "A".into(),
                direction: GridDirection::X,
                offset: 3.15,
            }],
            columns: vec![Column {
                id: "c01_ground".into(),
                line: "c01".into(),
                level: "ground".into(),
                at: [3.15, 6.15],
                grid: Some("A/1".into()),
                base: -1.0,
                top: 4.89,
                section: Section::Rect { b: 0.25, h: 0.4 },
                rotation_deg: 0.0,
            }],
            beams: vec![Beam {
                id: "b01".into(),
                kind: BeamKind::Ground,
                level: "ground".into(),
                start: [0.0, 0.0],
                end: [3.0, 4.0],
                top: -0.05,
                b: 0.25,
                h: 0.5,
                supports: vec!["c01_ground".into()],
            }],
            footings: vec![Footing {
                id: "f01".into(),
                shape: FootingShape::Isolated { l: 1.6, w: 1.6 },
                at: [3.15, 6.15],
                thickness: 0.5,
                bottom: -1.5,
                supports: vec!["c01_ground".into()],
            }],
            slabs: vec![SlabDesign {
                id: "s1".into(),
                slab: "slab_first".into(),
                panel: Some("majlis".into()),
                span_direction: SpanDirection::TwoWay,
                short_span: 4.0,
                long_span: 5.0,
                required_thickness: 0.15,
                thickness: 0.25,
            }],
            rebar: vec![RebarSet {
                mark: "f01-b1".into(),
                host: "f01".into(),
                diameter_mm: 12,
                shape_code: "00".into(),
                count: 9,
                spacing_mm: Some(200),
                cut_length_mm: 1450,
                layer: "bottom x".into(),
            }],
            checks: vec![MemberCheck {
                element: "f01".into(),
                check: "bearing_pressure".into(),
                value: 120.0,
                limit: 150.0,
                unit: "kPa".into(),
                utilisation: 0.8,
                pass: true,
                basis: "N / A".into(),
            }],
            ..Default::default()
        };
        assert_eq!(full.beams[0].span(), 5.0);
        let json = serde_json::to_string(&full).unwrap();
        assert!(json.contains(r#""shape":{"kind":"isolated","l":1.6,"w":1.6}"#));
        assert_eq!(serde_json::from_str::<Structure>(&json).unwrap(), full);
    }
}
