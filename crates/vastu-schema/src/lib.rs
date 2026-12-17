//! Typed scene input (DESIGN §7). Lengths are metres, angles are degrees, +Z is up.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod validate;
pub use validate::{ValidationError, validate};

/// JSON Schema for the complete world document.
pub fn schema() -> schemars::Schema {
    schemars::schema_for!(SceneModel)
}

type Xy = [f64; 2];
type Xyz = [f64; 3];

fn metres() -> String {
    "m".into()
}

// Keep serde and schemars in sync for every table, including inline tables.
macro_rules! tables {
    ($($name:ident { $($(#[$attr:meta])* $key:ident: $ty:ty),* $(,)? })*) => {$(
        #[doc = concat!(stringify!($name), " parameters in the scene file.")]
        #[derive(Debug, Deserialize, Serialize, JsonSchema)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            $($(#[$attr])* #[doc = stringify!($key)] pub $key: $ty),*
        }
    )*};
}
tables! {
    SceneModel {
        world: World, look: Option<Look>, terrain: Option<Terrain>, checks: Option<Checks>,
        #[serde(default)] path: Vec<Path>, #[serde(default)] structure: Vec<Structure>,
        #[serde(default)] scatter: Vec<Scatter>, #[serde(default)] material: Vec<Material>,
        #[serde(default)] camera: Vec<Camera>,
    }
    World { name: String, #[serde(default = "metres")] #[schemars(regex(pattern = "^m$"))] units: String,
        #[serde(default)] seed: u64, look: Option<String>, origin: Option<Origin> }
    Origin { lat: f64, lon: f64 }
    SunAngles { azimuth: f64, elevation: f64 }
    Look { sun: Option<Sun>, preset: Option<String>, exposure: Option<f64>, date: Option<String>, time: Option<String>,
        #[serde(alias = "azimuth")] sun_azimuth: Option<f64>, #[serde(alias = "elevation")] sun_elevation: Option<f64> }
    Terrain { size: Xy, resolution: f64, #[serde(default)] base_height: f64, noise: Option<Noise>,
        #[serde(default)] pads: Vec<Pad>, #[serde(default)] rivers: Vec<River>, river: Option<River> }
    Noise { amplitude: f64, wavelength: f64, octaves: u32 }
    Pad { id: String, polygon: Vec<Xy>, falloff: f64 }
    River { path: String, width: f64, depth: f64, bank: f64, water_level: f64 }
    Path { id: String, points: Vec<Xy> }
    Transform { position: Option<Xyz>, rotation: Option<f64>, scale: Option<Xyz> }
    Cap { #[serde(rename = "use")] template: String, s: Option<f64> }
    Array { count: u32, spacing: Option<f64>, angle: Option<f64> }
    Opening {
        id: Option<String>, kind: OpeningKind,
        #[schemars(regex(pattern = r"^(all|cardinal|north|south|east|west|angle\([+-]?(?:[0-9]+\.?[0-9]*|\.[0-9]+)(?:[eE][+-]?[0-9]+)?\))$"))]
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

macro_rules! choices {
    ($($(#[$attr:meta])* $name:ident { $($variant:ident $(($ty:ty))?),* })*) => {$(
        #[doc = concat!(stringify!($name), " alternatives.")]
        #[derive(Debug, Deserialize, Serialize, JsonSchema)]
        #[serde(rename_all = "snake_case")]
        $(#[$attr])*
        pub enum $name { $(#[doc = stringify!($variant)] $variant $(($ty))?),* }
    )*};
}
choices! {
    OpeningKind { PointedArch, RoundArch, Rect }
    Axis { X, Y, Z }
    NamedProfile { Onion, Bulb, Bell, Cone }
    #[serde(untagged)] Sun { Preset(String), Angles(SunAngles) }
    #[serde(untagged)] Profile { Named(NamedProfile), Points(Vec<Xy>) }
    #[serde(untagged)] Color { Hex(String), Linear(Xyz), Rgba([f64; 4]) }
}

// Expand shared modifiers into each variant so deny_unknown_fields also rejects
// valid parameters for the wrong kind. Serde flatten cannot enforce this.
macro_rules! structures {
    ($($kind:ident { $($field:ident: $ty:ty),* })*) => {
        /// A named solid or a group, with optional placement and modifiers.
        #[derive(Debug, Deserialize, Serialize, JsonSchema)]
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
                /// Linear or radial repetition.
                array: Option<Array>,
                $(#[doc = concat!(stringify!($kind), " parameter `", stringify!($field), "`.")] $field: $ty),*
            },
        )* }
    };
}
structures! {
    Box { size: Xyz }
    Prism { outline: Vec<Xy>, direction: Xyz, depth: f64 }
    Lathe { profile: Profile, segments: Option<u32>, base: Option<Xyz>, height: Option<f64>, max_radius: Option<f64> }
    Tower { base_radius: f64, top_radius: f64, height: f64, balconies: Option<Vec<f64>>, cap: Option<Cap> }
    Kiosk { columns: u32, radius: f64, height: Option<f64>, dome: Profile, dome_height: Option<f64>, finial: Option<String> }
    Group { children: Vec<String>, transform: Option<Transform> }
}

#[cfg(test)]
mod tests;
