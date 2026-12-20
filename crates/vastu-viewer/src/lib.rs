#![allow(clippy::disallowed_methods)] // preview/viewer only: never part of a build output hash
//! Browser viewer data, navigation and offline HTML packaging for Z-up Vastu scenes.

mod camera;
mod frustum;
mod picking;
mod scene;

#[cfg(not(target_arch = "wasm32"))]
mod share;

pub use camera::{Controller, Mode, Motion, projection};
pub use frustum::{Frustum, placed_bounds};
pub use picking::{Hit, pick};
pub use scene::{
    Changes, Patch, ViewerScene, decode_scene, encode_patch, encode_scene, encode_with_textures,
    load_textures,
};
#[cfg(not(target_arch = "wasm32"))]
pub use share::{
    Quality, ShareOptions, SharePart, ShareReport, WebAssets, share_html, share_replay_html,
};

/// Failures that prevent rendering, patching or packaging a scene.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Malformed or unsupported binary input.
    #[error(
        "E-VSCN-001 at {0}: {1}. Regenerate the scene or patch with a compatible Vastu viewer."
    )]
    Format(&'static str, String),
    /// A scene element cannot be rendered.
    #[error("E-VSCN-002 at {0}. Correct the scene data or references.")]
    Invalid(String),
    /// A shared renderer validation failure.
    #[error(transparent)]
    Render(#[from] vastu_render::RenderError),
    /// A texture could not be read or converted.
    #[error(
        "E-VSCN-003 at texture {0:?}: {1}. Supply a readable PNG or JPEG under the asset root."
    )]
    Texture(String, String),
    /// Browser artifacts are missing or incompatible.
    #[error("E-VIEW-WEB at web/pkg: {0}. Run crates/vastu-viewer/build-web.sh and rebuild.")]
    WebAssets(&'static str),
    /// The offline HTML payload exceeds its configured budget.
    #[error(
        "E-SHARE-SIZE at share HTML: {bytes} bytes exceeds {limit} bytes. Lower quality or increase max_mb."
    )]
    ShareSize {
        /// Projected HTML size in bytes.
        bytes: usize,
        /// Configured maximum in bytes.
        limit: usize,
    },
}
