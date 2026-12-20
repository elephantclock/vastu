//! Fit the orbit in camera space using the perspective projection of the subject box.

#[cfg(not(target_arch = "wasm32"))]
use std::f64::consts::{FRAC_PI_2, TAU};

use glam::DVec3;
use serde::{Deserialize, Serialize};
use vastu_mesh::{Aabb, Camera};

const ELEVATION: f64 = 27.;
const VERTICAL_FOV: f64 = 64.;
const WIDTH_FRACTION: f64 = 0.60;
const HEIGHT_FRACTION: f64 = 0.86;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Orbit {
    bounds: Aabb,
    end_angle: f64,
    sweep: f64,
}

impl Orbit {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn new(bounds: Aabb, first_camera: Option<&Camera>, seed_phase: f64) -> Self {
        let end_angle = first_camera
            .and_then(|camera| {
                let outward = DVec3::from(camera.position) - DVec3::from(camera.target);
                outward
                    .truncate()
                    .try_normalize()
                    .map(|axis| vastu_math::atan2(axis.y, axis.x))
            })
            .unwrap_or(seed_phase * TAU);
        let sweep = if seed_phase < 0.5 {
            FRAC_PI_2
        } else {
            -FRAC_PI_2
        };
        Self {
            bounds,
            end_angle,
            sweep,
        }
    }

    pub(crate) fn camera(&self, t: f64, aspect: f64) -> Camera {
        let (sin, cos) = vastu_math::sin_cos(self.end_angle - self.sweep * (1. - t));
        let (up, horizontal) = vastu_math::sin_cos(ELEVATION.to_radians());
        let outward = DVec3::new(cos * horizontal, sin * horizontal, up);
        let right = DVec3::new(-sin, cos, 0.);
        let camera_up = outward.cross(right);
        let center = DVec3::from(std::array::from_fn(|axis| {
            self.bounds.min[axis].midpoint(self.bounds.max[axis])
        }));

        // For every corner, perspective depth is distance minus its projection
        // toward the camera. Solve the screen-space margin inequalities for distance.
        let tan_half_fov = vastu_math::tan(VERTICAL_FOV.to_radians() * 0.5);
        let max_x = tan_half_fov * aspect * WIDTH_FRACTION;
        let max_y = tan_half_fov * HEIGHT_FRACTION;
        let distance = corners(self.bounds)
            .map(|point| {
                let offset = DVec3::from(point) - center;
                let depth = (offset.dot(right).abs() / max_x)
                    .max(offset.dot(camera_up).abs() / max_y)
                    .max(0.06);
                outward.dot(offset) + depth
            })
            .into_iter()
            .fold(0.06, f64::max);
        Camera {
            id: "replay_orbit".into(),
            position: (center + distance * outward).into(),
            target: center.into(),
            vertical_fov_deg: VERTICAL_FOV,
        }
    }
}

pub(crate) fn corners(bounds: Aabb) -> [[f64; 3]; 8] {
    std::array::from_fn(|corner| {
        std::array::from_fn(|axis| {
            if corner & (1 << axis) == 0 {
                bounds.min[axis]
            } else {
                bounds.max[axis]
            }
        })
    })
}
