#![cfg_attr(test, allow(clippy::disallowed_methods))] // test-only expectations; build code uses vastu_math
//! Deterministic, scrub-friendly replays of Vastu build events.

use glam::DVec3;
use serde::{Deserialize, Serialize};
use vastu_mesh::{Aabb, Camera, Look};
use vastu_render::reveal::{Presentation, Reveal};

#[cfg(not(target_arch = "wasm32"))]
mod build;
#[cfg(not(target_arch = "wasm32"))]
mod openings;
mod orbit;

#[cfg(not(target_arch = "wasm32"))]
pub use build::{TimelineOptions, Warning, read_events, timeline};
#[cfg(not(target_arch = "wasm32"))]
pub use openings::with_openings;

/// A replay input or asset could not be used.
#[derive(Debug, thiserror::Error)]
pub enum ReplayError {
    /// Invalid time, camera, geometry or timeline parameters.
    #[error("E-REPLAY-001 at {0}. Correct the replay input.")]
    Invalid(String),
    /// Openings from the build log could not be reconstructed.
    #[error("E-REPLAY-002 at node '{node}': {message}. Rebuild from the current world.")]
    Opening {
        /// Build node owning the opening.
        node: String,
        /// Geometry or mapping failure.
        message: String,
    },
    /// A build log could not be read or parsed.
    #[error("E-REPLAY-003 at {path}:{line}: {message}. Rebuild to regenerate events.jsonl.")]
    EventLog {
        /// Build log file.
        path: std::path::PathBuf,
        /// One-based event line.
        line: usize,
        /// File or record error.
        message: String,
    },
}

/// Curve used to interpolate a reveal between its endpoints.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Easing {
    /// Constant rate.
    Linear,
    /// Cubic interpolation with no velocity at either endpoint.
    Smoothstep,
}

impl Easing {
    fn apply(self, t: f64) -> f64 {
        match self {
            Self::Linear => t,
            Self::Smoothstep => t * t * (3. - 2. * t),
        }
    }
}

/// A reveal interval in seconds on the replay clock.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Interval {
    /// Time when the animation starts.
    pub start: f64,
    /// Time when the animation ends.
    pub end: f64,
    /// Interpolation inside the interval.
    pub easing: Easing,
}

impl Interval {
    /// Sample progress, clamped to zero before the interval and one after it.
    pub fn progress(self, time: f64) -> f64 {
        self.easing
            .apply(((time - self.start) / (self.end - self.start)).clamp(0., 1.))
    }
}

/// A per-node animation on the replay clock.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    /// Scene placement ID.
    pub node: String,
    /// Time span of the node's reveal.
    pub interval: Interval,
    /// Action driven by the interval.
    pub effect: Effect,
}

/// The animation applied to a placement or a scatter group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Effect {
    /// Raise the terrain from flat.
    Terrain,
    /// Move water up from below the riverbed.
    River {
        /// Initial distance below the final water level, in metres.
        depth: f64,
    },
    /// Reveal a structure through its ascending clip plane.
    Structure,
    /// Grow each plant from its base, using one interval per instance.
    Trees(Vec<Interval>),
    /// Extrude this solid, then swap to its matching cut mesh.
    BeforeCut {
        /// Swap time in seconds.
        at: f64,
    },
    /// Show the finished mesh once the cutters have been applied.
    AfterCut {
        /// Swap time in seconds.
        at: f64,
    },
    /// Highlight cutter geometry for the duration of the interval.
    Cutter,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
enum CameraPath {
    Orbit(orbit::Orbit),
    PushIn(Camera),
}

/// A deterministic replay. It stores tracks, independent of frame rate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    duration: f64,
    tracks: Vec<Track>,
    light: Interval,
    camera: CameraPath,
    world_bounds: Aabb,
    #[cfg(not(target_arch = "wasm32"))]
    #[serde(skip)]
    warnings: Vec<Warning>,
}

impl Timeline {
    /// Playback duration in seconds.
    pub fn duration(&self) -> f64 {
        self.duration
    }

    /// Per-node reveals in phase order, with logical event order breaking elevation ties.
    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    /// Nonfatal findings in logical event order.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }

    /// Sample at 16:9. Values outside playback are clamped.
    pub fn sample(&self, time: f64, look: &Look) -> Result<Presentation, ReplayError> {
        self.sample_at_aspect(time, look, 16. / 9.)
    }

    /// Sample at the output's width-to-height ratio.
    pub fn sample_at_aspect(
        &self,
        time: f64,
        look: &Look,
        aspect: f64,
    ) -> Result<Presentation, ReplayError> {
        if !aspect.is_finite() || aspect <= 0. {
            return Err(ReplayError::Invalid("replay aspect ratio".into()));
        }
        if !time.is_finite() || !(10. ..=20.).contains(&self.duration) {
            return Err(ReplayError::Invalid("replay clock or duration".into()));
        }
        let time = time.clamp(0., self.duration);
        let t = time / self.duration;
        let camera = match &self.camera {
            CameraPath::PushIn(camera) => {
                let position = DVec3::from(camera.position)
                    .lerp(camera.target.into(), 0.10 * Easing::Smoothstep.apply(t));
                Camera {
                    position: position.into(),
                    ..camera.clone()
                }
            }
            CameraPath::Orbit(orbit) => orbit.camera(t, aspect),
        };
        let light = self.light.progress(time) as f32;
        let lighting = dawn_to_look(look, light);
        let reveals = self
            .tracks
            .iter()
            .filter_map(|track| {
                let progress = track.interval.progress(time);
                let reveal = match &track.effect {
                    Effect::Terrain if progress < 1. => Reveal::Vertical(progress),
                    Effect::River { depth } if progress < 1. => {
                        if progress == 0. {
                            Reveal::Hidden
                        } else {
                            Reveal::Lower((1. - progress) * depth)
                        }
                    }
                    Effect::Structure | Effect::BeforeCut { .. } => {
                        if progress == 0.
                            || matches!(track.effect, Effect::BeforeCut { at } if time >= at)
                        {
                            Reveal::Hidden
                        } else if progress < 1. {
                            Reveal::Clip(progress)
                        } else {
                            return None;
                        }
                    }
                    Effect::AfterCut { at } if time < *at => Reveal::Hidden,
                    Effect::Cutter if time < track.interval.start || time >= track.interval.end => {
                        Reveal::Hidden
                    }
                    Effect::Trees(instances) if progress < 1. => {
                        Reveal::Growth(instances.iter().map(|i| i.progress(time)).collect())
                    }
                    _ => return None,
                };
                Some((track.node.clone(), reveal))
            })
            .collect();
        Ok(Presentation {
            camera,
            look: lighting,
            reveals,
            scene_bounds: Some(self.world_bounds),
            horizon_airlight: 0.8 * (1. - light),
        })
    }
}

fn dawn_to_look(look: &Look, light: f32) -> Look {
    if light >= 1. {
        return look.clone();
    }
    let sun = DVec3::from(look.sun_direction);
    let horizontal = DVec3::new(sun.x, sun.y, 0.)
        .try_normalize()
        .unwrap_or(DVec3::X);
    let low = horizontal * 0.999 + DVec3::Z * 0.045;
    let dawn = [0.82_f32, 0.62, 0.57];
    Look {
        sun_direction: low
            .lerp(sun.normalize_or_zero(), f64::from(light))
            .normalize()
            .into(),
        sky_color: std::array::from_fn(|i| {
            let start = dawn[i].max(look.sky_color[i] * 0.8);
            start + (look.sky_color[i] - start) * light
        }),
        sun_intensity: look.sun_intensity * (0.26 + 0.74 * light),
        fog_density: look.fog_density * light,
        ..look.clone()
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
