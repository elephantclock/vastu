//! Typed scene input (DESIGN §7). Lengths are metres, angles are degrees, +Z is up.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod document;
mod group;
mod look;
mod prefab;
mod project;
mod validate;
pub use group::{GroupError, group_parents};
pub use look::{LookError, SolarInput, solar_input};
pub use prefab::PrefabError;
pub use project::{FORMAT, valid_date};
pub use validate::{ValidationError, validate};

/// JSON Schema for the complete world document.
pub fn schema() -> schemars::Schema {
    prefab::world_schema()
}

/// Horizontal coordinates in metres.
pub type Xy = [f64; 2];
/// World coordinates in metres, Z up.
pub type Xyz = [f64; 3];

fn metres() -> String {
    "m".into()
}

// Keep serde and schemars in sync for every table, including inline tables.
macro_rules! tables {
    ($($name:ident { $($(#[$attr:meta])* $key:ident: $ty:ty),* $(,)? })*) => {$(
        #[doc = concat!(stringify!($name), " parameters in the scene file.")]
        #[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            $($(#[$attr])* #[doc = stringify!($key)] pub $key: $ty),*
        }
    )*};
}
/// Building input records and conversion to the shared BIM.
pub mod building;
tables! {
    SceneModel {
        /// File format number. Missing means 1, the only format this Vastu reads.
        #[serde(default, skip_serializing)] #[schemars(range(min = 1))] format: Option<i64>,
        /// Project name, revision, status and date for drawings and exports.
        #[serde(skip_serializing_if = "Option::is_none")] project: Option<Project>,
        /// Issue history, one table per revision.
        #[serde(default, skip_serializing_if = "Vec::is_empty")] revision: Vec<Revision>,
        #[serde(default)] world: World, look: Option<Look>, terrain: Option<Terrain>, checks: Option<Checks>,
        #[serde(default)] path: Vec<Path>, #[serde(default)] structure: Vec<Structure>,
        #[serde(default)] scatter: Vec<Scatter>, #[serde(default)] material: Vec<Material>,
        #[serde(default)] assert: Vec<Assertion>,
        #[serde(default)] camera: Vec<Camera>,
        #[serde(default)] include: Vec<String>,
        #[serde(default)] prefab: Vec<Prefab>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] level: Vec<building::Level>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] wall_type: Vec<building::WallType>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] wall: Vec<building::Wall>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] room: Vec<building::Room>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] door: Vec<building::Door>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] window: Vec<building::Window>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] slab: Vec<building::Slab>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] stair: Vec<building::Stair>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] shaft: Vec<building::Shaft>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] roof: Vec<building::Roof>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] fixture: Vec<building::Fixture>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] device: Vec<building::Device>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] equipment: Vec<building::Equipment>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] circuit: Vec<building::Circuit>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] system: Vec<building::System>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] sheet: Vec<building::Sheet>,
        #[serde(skip_serializing_if = "Option::is_none")] rules: Option<building::Rules>,
        #[serde(skip_serializing_if = "Option::is_none")] site: Option<building::Site>,
        #[serde(skip_serializing_if = "Option::is_none")] structural: Option<building::Structural>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] grid: Vec<building::GridAxis>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] column: Vec<building::Column>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] beam: Vec<building::Beam>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")] footing: Vec<building::Footing>,
        #[serde(skip)] sources: BTreeMap<String, Location>,
        /// The `[world].name` that `[project].name` replaced, when the two differ, and where.
        #[serde(skip)] name_conflict: Option<(String, Location)>,
    }
    Project {
        name: Option<String>,
        /// Current revision id; must be listed in `[[revision]]` when that list exists.
        revision: Option<String>,
        /// One of preliminary, for-review, for-permit.
        #[schemars(regex(pattern = "^(preliminary|for-review|for-permit)$"))]
        status: Option<String>,
        /// YYYY-MM-DD; defaults to the date of the current revision.
        #[schemars(regex(pattern = r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$"))]
        date: Option<String>,
    }
    Revision {
        id: String,
        #[schemars(regex(pattern = r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$"))]
        date: String,
        note: Option<String>,
    }
    Assertion { #[serde(alias = "expression")] expr: String, #[serde(alias = "tol")] tolerance: Option<f64>, message: Option<String> }
    Location { file: String, line: usize, col: usize }
    Prefab {
        id: String, params: Vec<String>, structures: Vec<BTreeMap<String, serde_json::Value>>,
    }
    Pishtaq { faces: String, width: f64, height: f64, projection: f64 }
    Crenellation { merlon_width: f64, gap: f64, height: f64 }
    PrefabUse {
        id: String, #[serde(rename = "use")] template: String,
        #[serde(default)] params: BTreeMap<String, f64>,
        position: Option<Xyz>, rotation: Option<f64>, material: Option<String>,
    }
    World { #[serde(default)] name: String, #[serde(default = "metres")] #[schemars(regex(pattern = "^m$"))] units: String,
        #[serde(default)] seed: u64, look: Option<String>, origin: Option<Origin> }
    Origin { lat: f64, lon: f64 }
    SunAngles { azimuth: f64, elevation: f64 }
    Look { utc_offset_hours: Option<f64>, sun: Option<Sun>, preset: Option<String>, exposure: Option<f64>, date: Option<String>, time: Option<String>,
        #[serde(alias = "azimuth")] sun_azimuth: Option<f64>, #[serde(alias = "elevation")] sun_elevation: Option<f64> }
    Terrain { size: Xy, resolution: f64, #[serde(default)] base_height: f64, noise: Option<Noise>,
        #[serde(default)] pads: Vec<Pad>, #[serde(default)] rivers: Vec<River>, river: Option<River>,
        /// World-space XY footprints with no terrain surface.
        #[serde(default, skip_serializing_if = "Vec::is_empty")] exclude: Vec<TerrainExclusion> }
    TerrainExclusion { #[schemars(length(min = 3))] polygon: Vec<Xy> }
    Noise { amplitude: f64, wavelength: f64, octaves: u32 }
    Pad { id: String, height: Option<f64>, polygon: Vec<Xy>, falloff: f64 }
    River { path: String, width: f64, depth: f64, bank: f64, water_level: f64 }
    Path { id: String, points: Vec<Xy> }
    Transform { position: Option<Xyz>, rotation: Option<f64>, scale: Option<Xyz> }
    Cap { #[serde(rename = "use")] template: String, s: Option<f64> }
    Array { count: u32, spacing: Option<f64>, angle: Option<f64>,
        /// Structure arrays default to world axes. Opening arrays always use the facade tangent.
        #[serde(skip_serializing_if = "Option::is_none")] frame: Option<ArrayFrame>,
        /// Direction of a linear structure array, normalized before applying spacing. Defaults to +X.
        #[serde(skip_serializing_if = "Option::is_none")] direction: Option<Xyz> }
    Opening {
        id: Option<String>, kind: OpeningKind,
        #[schemars(regex(pattern = r"^(all|cardinal|north|south|east|west|segment\([0-9]+\)|angle\([+-]?(?:[0-9]+\.?[0-9]*|\.[0-9]+)(?:[eE][+-]?[0-9]+)?\))$"))]
        face: String, width: f64, z0: f64, spring: f64, depth: Xy,
        offsets: Option<Vec<f64>>, levels: Option<Vec<f64>>, frame_steps: Option<Vec<FrameStep>>,
        hood: Option<Hood>, array: Option<Array>,
    }
    FrameStep { width: f64, depth: f64 }
    Hood { radius: Option<f64>, center_depth: Option<f64> }
    Band { id: Option<String>, around: String, width: f64, text_file: Option<String>, font: Option<String>, material: Option<String> }
    Panel { id: Option<String>, above: String, material: String }
    Scatter { id: String, species: String, along: Option<Vec<String>>, area: Option<Vec<Xy>>,
        spacing: f64, #[serde(default)] offset: f64, #[serde(default)] both_sides: bool, height: Xy }
    Material { id: String, base_color: Option<Color>, metallic: Option<f64>, roughness: Option<f64>,
        base_color_texture: Option<String>, normal_texture: Option<String>, roughness_texture: Option<String>,
        tile_m: Option<f64>, alpha_cutoff: Option<f64>, double_sided: Option<bool> }
    Camera { id: String, position: Xyz, target: Xyz, fov: Option<f64> }
    Checks { #[serde(default)] bounds: BTreeMap<String, Bounds>, budget: Option<Budget>,
        #[serde(default)] assert: Vec<String>, image: Option<Image> }
    Bounds { top: Option<f64>, size_xy: Option<Xy>, half_width: Option<f64>, tol: f64 }
    Budget { triangles: Option<u64>, memory_mb: Option<f64>, build_seconds: Option<f64>, share_mb: Option<f64>, textures_mb: Option<f64> }
    Image { cameras: Vec<String>, refs: String, max_diff: f64 }
}

impl Default for World {
    /// An unnamed metric world: `[world]` may be omitted when `[project].name` names the file.
    fn default() -> Self {
        Self {
            name: String::new(),
            units: metres(),
            seed: 0,
            look: None,
            origin: None,
        }
    }
}

macro_rules! choices {
    ($($(#[$attr:meta])* $name:ident { $($variant:ident $(($ty:ty))?),* })*) => {$(
        #[doc = concat!(stringify!($name), " alternatives.")]
        #[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
        #[serde(rename_all = "snake_case")]
        $(#[$attr])*
        pub enum $name { $(#[doc = stringify!($variant)] $variant $(($ty))?),* }
    )*};
}
choices! {
    OpeningKind { PointedArch, RoundArch, Rect }
    Axis { X, Y, Z }
    ArrayFrame { Local, World }
    NamedProfile { Onion, Bulb, Bell, Cone }
    #[serde(untagged)] Sun { Preset(String), Angles(SunAngles) }
    #[serde(untagged)] Profile { Named(NamedProfile), Points(Vec<Xy>) }
    #[serde(untagged)] Color { Hex(String), Linear(Xyz), Rgba([f64; 4]) }
}

// Expand shared modifiers into each variant so deny_unknown_fields also rejects
// valid parameters for the wrong kind. Serde flatten cannot enforce this.
macro_rules! structures {
    ($($kind:ident $key:literal { $($(#[$attr:meta])* $field:ident: $ty:ty),* })*) => {
        /// A named solid or a group, with optional placement and modifiers.
        #[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
        #[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
        pub enum Structure { $(
            #[doc = stringify!($kind)]
            $kind {
                /// Unique node identifier.
                id: String,
                /// Material library or override key.
                material: Option<String>,
                /// Translation in metres.
                position: Option<Xyz>,
                /// Rotation about +Z in degrees.
                rotation: Option<f64>,
                /// Cutters to merge before subtraction.
                #[serde(default)] openings: Vec<Opening>,
                /// Decorative strips around openings.
                #[serde(default)] bands: Vec<Band>,
                /// Inlay panels above openings.
                #[serde(default)] panels: Vec<Panel>,
                /// Axes to reflect the structure across.
                #[serde(default)] mirror: Vec<Axis>,
                /// Explicit mirror frame. Omit to inherit an enclosing or rotated frame,
                /// or use world axes on unrotated standalone structures.
                #[serde(skip_serializing_if = "Option::is_none")]
                mirror_frame: Option<ArrayFrame>,
                /// Linear or radial repetition.
                array: Option<Array>,
                $($(#[$attr])* #[doc = concat!(stringify!($kind), " parameter `", stringify!($field), "`.")] $field: $ty),*
            },
        )*
            /// A prefab instance, expanded into concrete nodes during planning.
            Use(PrefabUse),
        }

        impl Structure {
            /// Stable node ID before or after prefab expansion.
            pub fn id(&self) -> &str {
                match self {
                    $(Self::$kind {id, ..} => id,)*
                    Self::Use(instance) => &instance.id,
                }
            }

            /// Translation of the structure origin in metres.
            pub fn position(&self) -> Option<Xyz> {
                match self {
                    $(Self::$kind {position, ..} => *position,)*
                    Self::Use(instance) => instance.position,
                }
            }

            /// Counter-clockwise rotation around +Z in degrees.
            pub fn rotation(&self) -> Option<f64> {
                match self {
                    $(Self::$kind {rotation, ..} => *rotation,)*
                    Self::Use(instance) => instance.rotation,
                }
            }

            /// Explicit material key, if supplied.
            pub fn material(&self) -> Option<&str> {
                match self {
                    $(Self::$kind {material, ..} => material.as_deref(),)*
                    Self::Use(instance) => instance.material.as_deref(),
                }
            }

            /// Set the material inherited from a group where the child omitted it.
            pub fn inherit_material(&mut self, inherited: &str) {
                let material = match self {
                    $(Self::$kind {material, ..} => material,)*
                    Self::Use(instance) => &mut instance.material,
                };
                material.get_or_insert_with(|| inherited.to_owned());
            }

            /// Openings in declaration order.
            pub fn openings(&self) -> &[Opening] {
                match self {
                    $(Self::$kind {openings, ..} => openings,)*
                    Self::Use(_) => &[],
                }
            }

            /// Repetition modifiers, in array then mirror order.
            pub fn repetition(&self) -> (Option<&Array>, &[Axis]) {
                match self {
                    $(Self::$kind {array, mirror, ..} => (array.as_ref(), mirror),)*
                    Self::Use(_) => (None, &[]),
                }
            }

            /// Explicit mirror coordinate frame, when set.
            pub fn mirror_frame(&self) -> Option<&ArrayFrame> {
                match self {
                    $(Self::$kind {mirror_frame, ..} => mirror_frame.as_ref(),)*
                    Self::Use(_) => None,
                }
            }

            /// Whether ornamental strips or panels were requested.
            pub fn has_decoration(&self) -> bool {
                match self {
                    $(Self::$kind {bands, panels, ..} => !bands.is_empty() || !panels.is_empty(),)*
                    Self::Use(_) => false,
                }
            }

            /// Whether decoration or repetition requires the architecture backend.
            pub fn has_modifiers(&self) -> bool {
                match self {
                    $(Self::$kind {bands, panels, mirror, array, ..} =>
                        !bands.is_empty() || !panels.is_empty() || !mirror.is_empty() || array.is_some(),)*
                    Self::Use(_) => false,
                }
            }

            /// Scene-file spelling of this kind.
            pub fn kind(&self) -> &'static str {
                match self {
                    $(Self::$kind {..} => $key,)*
                    Self::Use(_) => "use",
                }
            }
        }
    };
}
structures! {
    Box "box" { size: Xyz }
    Prism "prism" { outline: Vec<Xy>, direction: Xyz, depth: f64 }
    Lathe "lathe" { profile: Profile, segments: Option<u32>, base: Option<Xyz>, height: Option<f64>, max_radius: Option<f64> }
    OctagonHall "octagon_hall" { half_width: f64, chamfer: f64, z0: f64, height: f64, pishtaq: Option<Pishtaq> }
    Wall "wall" { path: Option<String>, points: Option<Vec<Xy>>, height: f64, thickness: f64, crenellation: Option<Crenellation> }
    Stairs "stairs" { width: f64, rise: f64, run: f64, count: u32 }
    Sweep "sweep" { profile: Vec<Xy>, path: Option<String>, points3: Option<Vec<Xyz>>, #[serde(default)] closed: bool }
    Tower "tower" { base_radius: f64, top_radius: f64, height: f64, balconies: Option<Vec<f64>>, cap: Option<Cap>,
        #[schemars(range(min = 3, max = 65536))]
        #[serde(skip_serializing_if = "Option::is_none")] sides: Option<u32> }
    Kiosk "kiosk" { columns: u32, radius: f64, height: Option<f64>, dome: Profile, dome_height: Option<f64>, finial: Option<String> }
    Group "group" { children: Vec<String>, transform: Option<Transform> }
}

#[cfg(test)]
mod tests;
