//! Strict input tables. The BIM deliberately has no dependency on TOML or JSON Schema.
use super::{SceneModel, Xy, Xyz};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vastu_bim as bim;
use vastu_core as code;

mod validation;
pub use validation::BuildingError;
use validation::{invalid, reference};

tables! {
    Level { id: String, name: Option<String>, elevation: f64, height: f64 }
    Layer { material: String, thickness: f64, function: LayerFunction }
    WallType { id: String, name: Option<String>, #[serde(default)] external: bool, layers: Vec<Layer> }
    Wall {
        id: String, level: String, #[serde(rename = "type")] wall_type: String,
        from: Option<Xy>, to: Option<Xy>, path: Option<Vec<Xy>>,
        #[serde(default)] closed: bool, height: Option<f64>, #[serde(default)] base_offset: f64
    }
    Room {
        id: String, level: String, name: String, #[serde(rename = "use")] room_use: RoomUse,
        boundary: Vec<Xy>, ceiling_height: Option<f64>, floor_finish: Option<String>
    }
    Door {
        id: String, wall: String, offset: f64, width: f64, height: f64, operation: DoorOperation,
        opens_into: Option<String>, frame_material: Option<String>, leaf_material: Option<String>,
        fire_rating_min: Option<u32>
    }
    Window {
        id: String, wall: String, offset: f64, width: f64, height: f64, sill: f64,
        operation: WindowOperation, panes: Option<u32>, frame_material: Option<String>, glazing: Option<String>
    }
    Slab {
        id: String, level: String, outline: Vec<Xy>, #[serde(default)] holes: Vec<Vec<Xy>>,
        thickness: f64, #[serde(default)] top: f64, material: Option<String>,
        /// Cast on the ground (slab on grade) instead of spanning between beams.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")] on_grade: bool
    }
    Roof { id: String, level: String, outline: Vec<Xy>, thickness: Option<f64>, kind: RoofKind, material: Option<String> }
    Stair {
        id: String, from: String, to: String, kind: StairKind, origin: Xy, direction: f64,
        width: f64, risers: u32, going: f64, landing_depth: Option<f64>, material: Option<String>,
        /// Optional explicit total rise for cross-checking imported designs.
        rise: Option<f64>
    }
    Shaft {
        id: String,
        /// Plan outline of the shaft's clear inside, counter-clockwise.
        outline: Vec<Xy>,
        /// Lowest level served; a shaft from an on-grade level also reaches below the slab.
        from: String,
        /// Highest level served.
        to: String,
        purpose: ShaftPurpose
    }
    Connection { system: SystemKind, at: Xyz }
    Fixture {
        id: String, room: String, kind: FixtureKind, position: Xy, #[serde(default)] rotation: f64,
        #[serde(default)] connections: Vec<Connection>
    }
    Device {
        id: String,
        /// Room served; omit for devices outside rooms and give `level` instead.
        room: Option<String>,
        /// Level of a device outside any room (for example a rooftop AC isolator).
        level: Option<String>,
        kind: DeviceKind, position: Xy, height: f64, load_w: Option<f64>
    }
    Equipment {
        id: String, level: String, room: Option<String>, kind: EquipmentKind, position: Xyz,
        #[serde(default)] rotation: f64, #[serde(default)] connections: Vec<Connection>
    }
    Circuit {
        id: String, board: String, way: u32, purpose: CircuitPurpose, protective_device_a: u32,
        devices: Vec<String>, cable: Option<SegmentSize>, #[serde(default)] route: Vec<Xyz>
    }
    System {
        id: String, kind: SystemKind, name: Option<String>,
        /// Single feeding element (equipment or fixture); same as a one-item `sources`.
        source: Option<String>,
        /// Feeding elements, each becoming a source node; the network is then a forest.
        #[serde(default)] sources: Vec<String>,
        /// Elements served. Empty: every element of a connecting kind not claimed elsewhere.
        #[serde(default)] terminals: Vec<String>,
        route: Option<Route>,
        #[serde(default)] nodes: Vec<Node>, #[serde(default)] segments: Vec<Segment>
    }
    Node { id: String, position: Xyz, kind: NodeKind }
    Segment { id: String, from: String, to: String, #[serde(default)] route: Vec<Xyz>, size: Option<SegmentSize>, material: String }
    Rules { packs: Vec<String> }
    Sheet { id: String, title: String, paper: String, scale: u32, view: SheetView }
}

/// Routing request. Explicit networks use nodes and segments.
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Route {
    /// Defer network construction to the services router.
    Auto,
}

macro_rules! choices {
    ($($name:ident { $($variant:ident $(($value:ident: $ty:ty))?),* })*) => {$(
        #[doc = concat!(stringify!($name), " alternatives.")]
        #[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $(#[doc = stringify!($variant)] $variant $(($ty))?),* }
        impl From<$name> for bim::$name {
            fn from(input: $name) -> Self {
                match input {
                    $($name::$variant $( ($value) )? =>
                        Self::$variant $( ($value) )?),*
                }
            }
        }
    )*};
}
choices! {
    LayerFunction { Structure, Insulation, Membrane, Cavity, Finish }
    RoomUse { Entrance, Majlis, Living, Dining, Family, Kitchen, Pantry, Bedroom, MasterBedroom,
        MaidRoom, Bathroom, Wc, Laundry, Store, Corridor, Stair, Lobby, Garage, Plant, Balcony, Terrace, Roof, Other(name: String) }
    DoorOperation { SingleLeft, SingleRight, Double, Sliding, Pocket }
    WindowOperation { Fixed, Casement, Sliding, TopHung }
    StairKind { Straight, DogLeg, LShaped }
    ShaftPurpose { Plumbing, Electrical, Hvac, Mixed }
    FixtureKind { Wc, Basin, Shower, Bathtub, Bidet, Shattaf, KitchenSink, Dishwasher, WashingMachine, FloorDrain, Ablution, Other(name: String) }
    SystemKind { ColdWater, HotWater, Drainage, Vent, Rainwater, Power, Lighting, Data, HvacSupply,
        HvacReturn, Refrigerant, Condensate, FireAlarm }
    CircuitPurpose { Lighting, Sockets, FixedAppliance, AirConditioning, WaterHeating, Cooker, Other(name: String) }
    Compass { North, East, South, West }
    ScheduleOf { Rooms, Doors, Windows, Fixtures, Circuits, Equipment }
}

// Keep tagged inline tables strict too, including fields of individual variants.
macro_rules! tagged {
    ($($name:ident { $($variant:ident $({$($field:ident: $ty:ty),*})?),* })*) => {$(
        #[doc = concat!(stringify!($name), " parameters.")]
        #[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        pub enum $name {
            $(#[doc = stringify!($variant)] $variant $({$(#[doc = stringify!($field)] $field: $ty),*})?),*
        }
        impl From<$name> for bim::$name {
            fn from(input: $name) -> Self {
                match input {
                    $($name::$variant $({$($field),*})? => Self::$variant $({$($field),*})?),*
                }
            }
        }
    )*};
}
tagged! {
    RoofKind { Flat { fall: f64, parapet_height: f64 }, Pitched { pitch_deg: f64, ridge_direction: Xy } }
    DeviceKind { Socket { amps: u32, gangs: u32 }, Switch { gangs: u32, two_way: bool },
        Light { watts: f64 }, Isolator { amps: u32 }, DataPoint, SmokeDetector, HeatDetector,
        ManualCallPoint, Sounder, ExtractFan { litres_per_s: f64 }, Thermostat, EmergencyLight,
        Diffuser { supply: bool, litres_per_s: f64 },
        Other { name: String } }
    EquipmentKind { DistributionBoard { ways: u32, main_rating_a: u32 }, Meter, WaterTank { litres: f64 },
        Pump { kw: f64 }, WaterHeater { litres: f64, kw: f64 }, AcIndoor { cooling_kw: f64 },
        AcOutdoor { cooling_kw: f64 }, Manhole, FireAlarmPanel, InspectionChamber { depth_m: f64 },
        SolarWaterHeater { litres: f64 }, ElvRack, Other { name: String } }
    NodeKind { Source { element: String }, Terminal { element: String }, Junction, Riser { shaft: Option<String> }, Cap }
    SegmentSize { Pipe { nominal_mm: f64 }, Cable { cores: u32, csa_mm2: f64 },
        Duct { width_mm: f64, height_mm: f64 }, RoundDuct { diameter_mm: f64 } }
}

/// Sheet views, with references resolved against the building.
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SheetView {
    /// Horizontal cut.
    Plan {
        level: String,
        cut_height: Option<f64>,
    },
    /// Vertical cut.
    Section { from: Xy, to: Xy },
    /// Exterior elevation.
    Elevation { facing: Compass },
    /// Routed services of the given system kinds (disciplines) on a level.
    ServicesPlan {
        level: String,
        #[serde(alias = "disciplines")]
        systems: Vec<SystemKind>,
    },
    /// Vertical distribution.
    RiserDiagram { systems: Vec<SystemKind> },
    /// Board schematic; the whole installation when `board` is omitted.
    SingleLine { board: Option<String> },
    /// Riser diagram of one system, by system id.
    Riser { system: String },
    /// Element schedule.
    Schedule { of: ScheduleOf },
}
impl From<SheetView> for bim::SheetView {
    fn from(view: SheetView) -> Self {
        match view {
            SheetView::Plan { level, cut_height } => Self::Plan {
                level,
                cut_height: cut_height.unwrap_or(1.2),
            },
            SheetView::Section { from, to } => Self::Section { from, to },
            SheetView::Elevation { facing } => Self::Elevation {
                facing: facing.into(),
            },
            SheetView::ServicesPlan { level, systems } => Self::ServicesPlan {
                level,
                systems: convert(systems),
            },
            SheetView::RiserDiagram { systems } => Self::RiserDiagram {
                systems: convert(systems),
            },
            SheetView::SingleLine { board } => Self::SingleLine { board },
            SheetView::Riser { system } => Self::Riser { system },
            SheetView::Schedule { of } => Self::Schedule { of: of.into() },
        }
    }
}

mod structural;
pub use structural::{
    Beam, BeamKind, Column, Concrete, ElementClass, Footing, FootingShape, GridAxis, GridDirection,
    LiveLoad, Site, Soil, Structural, ValueStatus,
};

fn convert<T: Into<U>, U>(items: Vec<T>) -> Vec<U> {
    items.into_iter().map(Into::into).collect()
}
impl From<Connection> for bim::Connection {
    fn from(c: Connection) -> Self {
        Self {
            system: c.system.into(),
            at: c.at,
        }
    }
}

/// Absolute position of an equipment item or fixture (fixtures sit on their room's floor).
/// `None` when no such element exists; `Some(Err)` when its level or room is unknown.
fn element_position(b: &bim::Building, id: &str) -> Option<Result<bim::P3, BuildingError>> {
    let elevation = |table, owner: &str, level: &str| {
        b.levels
            .iter()
            .find(|l| l.id == level)
            .map(|l| l.elevation)
            .ok_or_else(|| reference(table, owner, "level", level))
    };
    if let Some(e) = b.equipment.iter().find(|e| e.id == id) {
        return Some(elevation("equipment", &e.id, &e.level).map(|z| {
            let [x, y, h] = e.position;
            [x, y, h + z]
        }));
    }
    let f = b.fixtures.iter().find(|f| f.id == id)?;
    Some(
        b.rooms
            .iter()
            .find(|r| r.id == f.room)
            .ok_or_else(|| reference("fixture", &f.id, "room", &f.room))
            .and_then(|r| elevation("room", &r.id, &r.level))
            .map(|z| [f.position[0], f.position[1], z]),
    )
}

fn material(value: Option<String>, default: &str) -> String {
    value.unwrap_or_else(|| default.to_owned())
}

impl SceneModel {
    /// Expand paths, apply construction defaults and resolve forward references.
    /// Ordinary scenery without building tables returns `None`.
    pub fn building(&self) -> Result<Option<bim::Building>, BuildingError> {
        let mut b = bim::Building {
            name: self.world.name.clone(),
            id: self
                .world
                .name
                .to_ascii_lowercase()
                .replace(|c: char| !c.is_ascii_alphanumeric(), "_"),
            rule_packs: self
                .rules
                .as_ref()
                .map(|r| r.packs.clone())
                .unwrap_or_default(),
            project: self.project_info(),
            ..Default::default()
        };
        for l in self.level.iter().cloned() {
            b.levels.push(bim::Level {
                name: l.name.unwrap_or_else(|| l.id.clone()),
                id: l.id,
                elevation: l.elevation,
                height: l.height,
            });
        }
        for t in self.wall_type.iter().cloned() {
            if t.layers.is_empty() {
                return Err(invalid(
                    "wall_type",
                    &t.id,
                    "layers",
                    "empty wall type",
                    "Supply at least one layer.",
                ));
            }
            b.wall_types.push(bim::WallType {
                name: t.name.unwrap_or_else(|| t.id.clone()),
                id: t.id,
                external: t.external,
                layers: t
                    .layers
                    .into_iter()
                    .map(|l| bim::Layer {
                        material: l.material,
                        thickness: l.thickness,
                        function: l.function.into(),
                    })
                    .collect(),
            });
        }
        for w in &self.wall {
            validation::expand(w, &mut b)?;
        }
        for r in self.room.iter().cloned() {
            b.rooms.push(bim::Room {
                id: r.id,
                name: r.name,
                level: r.level,
                room_use: r.room_use.into(),
                boundary: r.boundary,
                ceiling_height: r.ceiling_height,
                floor_finish: r.floor_finish,
            });
        }
        for d in self.door.iter().cloned() {
            b.doors.push(bim::Door {
                id: d.id,
                wall: d.wall,
                offset: d.offset,
                width: d.width,
                height: d.height,
                operation: d.operation.into(),
                opens_into: d.opens_into,
                fire_rating_min: d.fire_rating_min,
                frame_material: material(d.frame_material, "wood_door"),
                leaf_material: material(d.leaf_material, "wood_door"),
            });
        }
        for w in self.window.iter().cloned() {
            b.windows.push(bim::Window {
                id: w.id,
                wall: w.wall,
                offset: w.offset,
                width: w.width,
                height: w.height,
                operation: w.operation.into(),
                sill: w.sill,
                panes: w.panes.unwrap_or(2),
                frame_material: material(w.frame_material, "aluminium"),
                glazing: material(w.glazing, "glass"),
            });
        }
        for s in self.slab.iter().cloned() {
            b.slabs.push(bim::Slab {
                id: s.id,
                level: s.level,
                outline: s.outline,
                holes: s.holes,
                top: s.top,
                thickness: s.thickness,
                material: material(s.material, "concrete"),
                on_grade: s.on_grade,
            });
        }
        for r in self.roof.iter().cloned() {
            b.roofs.push(bim::Roof {
                id: r.id,
                level: r.level,
                outline: r.outline,
                kind: r.kind.into(),
                thickness: r.thickness.unwrap_or(0.25),
                material: material(r.material, "render"),
            });
        }
        for s in self.stair.iter().cloned() {
            b.stairs.push(bim::Stair {
                id: s.id,
                from_level: s.from,
                to_level: s.to,
                kind: s.kind.into(),
                origin: s.origin,
                direction_deg: s.direction,
                width: s.width,
                risers: s.risers,
                going: s.going,
                landing_depth: s.landing_depth.unwrap_or(s.width),
                material: material(s.material, "marble_floor"),
            });
        }
        for s in self.shaft.iter().cloned() {
            b.shafts.push(bim::Shaft {
                id: s.id,
                outline: s.outline,
                from_level: s.from,
                to_level: s.to,
                purpose: s.purpose.into(),
            });
        }
        self.services(&mut b)?;
        self.structural(&mut b)?;
        for s in self.sheet.iter().cloned() {
            b.sheets.push(bim::Sheet {
                id: s.id,
                title: s.title,
                paper: s.paper,
                scale: s.scale,
                view: s.view.into(),
            });
        }
        validation::check(&mut b, self)?;
        Ok((!b.levels.is_empty()
            || !b.wall_types.is_empty()
            || !b.sheets.is_empty()
            || !b.systems.is_empty()
            || self.rules.is_some())
        .then_some(b))
    }

    fn services(&self, b: &mut bim::Building) -> Result<(), BuildingError> {
        for f in self.fixture.iter().cloned() {
            b.fixtures.push(bim::Fixture {
                id: f.id,
                room: f.room,
                kind: f.kind.into(),
                position: f.position,
                rotation_deg: f.rotation,
                connections: convert(f.connections),
            });
        }
        for d in self.device.iter().cloned() {
            let load = match d.kind {
                DeviceKind::Light { watts } => watts,
                _ => 0.,
            };
            b.devices.push(bim::Device {
                id: d.id,
                room: d.room,
                level: d.level,
                kind: d.kind.into(),
                position: d.position,
                height: d.height,
                load_w: d.load_w.unwrap_or(load),
            });
        }
        for e in self.equipment.iter().cloned() {
            b.equipment.push(bim::Equipment {
                id: e.id,
                level: e.level,
                room: e.room,
                kind: e.kind.into(),
                position: e.position,
                rotation_deg: e.rotation,
                connections: convert(e.connections),
            });
        }
        for c in self.circuit.iter().cloned() {
            b.circuits.push(bim::Circuit {
                id: c.id,
                board: c.board,
                way: c.way,
                purpose: c.purpose.into(),
                protective_device_a: c.protective_device_a,
                devices: c.devices,
                cable: c.cable.map(Into::into),
                route: c.route,
            });
        }
        for s in self.system.iter().cloned() {
            let mut nodes: Vec<_> = s
                .nodes
                .into_iter()
                .map(|n| bim::Node {
                    id: n.id,
                    position: n.position,
                    kind: n.kind.into(),
                })
                .collect();
            let mut sources = s.source.clone().into_iter().collect::<Vec<_>>();
            sources.extend(s.sources.iter().cloned());
            for (i, element) in sources.into_iter().enumerate() {
                let position = element_position(b, &element)
                    .ok_or_else(|| reference("system", &s.id, "source", &element))??;
                nodes.insert(
                    i,
                    bim::Node {
                        id: element.clone(),
                        position,
                        kind: bim::NodeKind::Source { element },
                    },
                );
            }
            let segments = s
                .segments
                .into_iter()
                .map(|v| bim::Segment {
                    id: v.id,
                    from: v.from,
                    to: v.to,
                    route: v.route,
                    size: v.size.map(Into::into),
                    material: v.material,
                })
                .collect();
            b.systems.push(bim::System {
                name: s.name.unwrap_or_else(|| s.id.clone()),
                id: s.id,
                kind: s.kind.into(),
                nodes,
                segments,
                auto: matches!(s.route, Some(Route::Auto)),
                terminals: s.terminals,
            });
        }
        Ok(())
    }
}
