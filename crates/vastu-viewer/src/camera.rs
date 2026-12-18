use glam::{DMat4, DVec3};
use vastu_mesh::{Camera, Scene};

use crate::{Error, scene::render_bounds};

const TURN: f64 = 0.005;
const JUMP_SECONDS: f64 = 0.65;

/// Viewer navigation mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Inspect the scene about a pivot.
    Orbit,
    /// Move horizontally at the current eye elevation.
    Walk,
    /// Move in the look direction, including its vertical component.
    Fly,
}

/// Signed movement axes in the range −1 to 1.
#[derive(Clone, Copy, Debug, Default)]
pub struct Motion {
    /// Forward or backward.
    pub forward: f64,
    /// Right or left.
    pub right: f64,
}

#[derive(Clone, Debug)]
struct Jump {
    from: Camera,
    to: Camera,
    elapsed: f64,
}

/// A camera controller independent of the DOM, GPU and live scene updates.
#[derive(Clone, Debug)]
pub struct Controller {
    pose: Camera,
    mode: Mode,
    speed: f64,
    jump: Option<Jump>,
}

impl Controller {
    /// Start in orbit at the first authored camera or frame the world bounds.
    pub fn new(scene: &Scene) -> Result<Self, Error> {
        let bounds = render_bounds(scene);
        let center = (DVec3::from(bounds.min) + DVec3::from(bounds.max)) * 0.5;
        let extent = DVec3::from(bounds.size()).length().max(1.);
        let pose = scene.cameras.first().cloned().unwrap_or_else(|| Camera {
            id: "default".into(),
            position: (center + DVec3::new(0.7, -1., 0.6) * extent).into(),
            target: center.into(),
            vertical_fov_deg: 45.,
        });
        projection(&pose, 1.0)?;
        Ok(Self {
            pose,
            mode: Mode::Orbit,
            speed: (extent * 0.08).clamp(0.1, 10_000.),
            jump: None,
        })
    }

    /// Current camera pose in world metres.
    pub fn camera(&self) -> &Camera {
        &self.pose
    }

    /// Current navigation mode.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Change navigation mode while retaining the current view.
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
    }

    /// Toggle flight, entering walk mode when flight ends.
    pub fn toggle_fly(&mut self) {
        self.set_mode(if self.mode == Mode::Fly {
            Mode::Walk
        } else {
            Mode::Fly
        });
    }

    /// Drag to orbit the pivot or to look about the eye in walk and fly modes.
    pub fn rotate(&mut self, dx: f64, dy: f64) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        self.jump = None;
        let eye = DVec3::from(self.pose.position);
        let pivot = DVec3::from(self.pose.target);
        let offset = pivot - eye;
        let (yaw, pitch) = angles(offset.normalize());
        let direction = direction(yaw - dx * TURN, (pitch + dy * TURN).clamp(-1.569, 1.569));
        let offset = direction * offset.length();
        if self.mode == Mode::Orbit {
            self.pose.position = (pivot - offset).into();
        } else {
            self.pose.target = (eye + offset).into();
        }
    }

    /// Pan in the camera plane by a drag in CSS pixels.
    pub fn pan(&mut self, dx: f64, dy: f64, viewport_height: f64) {
        if !dx.is_finite()
            || !dy.is_finite()
            || !viewport_height.is_finite()
            || viewport_height <= 0.
        {
            return;
        }
        self.jump = None;
        let offset = DVec3::from(self.pose.target) - DVec3::from(self.pose.position);
        let forward = offset.normalize();
        let right = forward.cross(up(forward)).normalize();
        let scale = 2. * offset.length() * (self.pose.vertical_fov_deg.to_radians() * 0.5).tan()
            / viewport_height;
        self.translate((-dx * right + dy * right.cross(forward)) * scale);
    }

    /// Scale orbit distance, or walk and fly speed, by an exponential scroll increment.
    pub fn scroll(&mut self, delta: f64) {
        if !delta.is_finite() {
            return;
        }
        let factor = delta.clamp(-8., 8.).exp();
        if self.mode == Mode::Orbit {
            self.jump = None;
            let pivot = DVec3::from(self.pose.target);
            let offset = DVec3::from(self.pose.position) - pivot;
            let distance = (offset.length() * factor).clamp(0.08, 1e7);
            self.pose.position = (pivot + offset.normalize() * distance).into();
        } else {
            self.speed = (self.speed / factor).clamp(0.05, 10_000.);
        }
    }

    /// Smoothly move to the supplied authored camera.
    pub fn jump_to(&mut self, camera: &Camera) -> Result<(), Error> {
        projection(camera, 1.0)?;
        self.jump = Some(Jump {
            from: self.pose.clone(),
            to: camera.clone(),
            elapsed: 0.,
        });
        Ok(())
    }

    /// Advance camera interpolation and movement by elapsed seconds.
    pub fn update(&mut self, seconds: f64, motion: Motion) {
        if !seconds.is_finite() || seconds <= 0. {
            return;
        }
        let moving = motion.forward.is_finite()
            && motion.right.is_finite()
            && (motion.forward != 0. || motion.right != 0.);
        if moving {
            self.jump = None;
        }
        if let Some(jump) = &mut self.jump {
            jump.elapsed += seconds;
            self.pose = interpolate(jump, (jump.elapsed / JUMP_SECONDS).min(1.));
            if jump.elapsed >= JUMP_SECONDS {
                self.jump = None;
            }
        } else if moving {
            if self.mode == Mode::Orbit {
                self.mode = Mode::Walk;
            }
            let mut forward =
                (DVec3::from(self.pose.target) - DVec3::from(self.pose.position)).normalize();
            if self.mode == Mode::Walk {
                let (yaw, _) = angles(forward);
                forward = direction(yaw, 0.);
            }
            let right = forward.cross(up(forward)).normalize();
            let vector =
                forward * motion.forward.clamp(-1., 1.) + right * motion.right.clamp(-1., 1.);
            self.translate(vector.clamp_length_max(1.) * self.speed * seconds.min(0.1));
        }
    }

    fn translate(&mut self, delta: DVec3) {
        self.pose.position = (DVec3::from(self.pose.position) + delta).into();
        self.pose.target = (DVec3::from(self.pose.target) + delta).into();
    }
}

fn interpolate(jump: &Jump, t: f64) -> Camera {
    if t >= 1. {
        return jump.to.clone();
    }
    let t = t * t * (3. - 2. * t);
    let from_eye = DVec3::from(jump.from.position);
    let to_eye = DVec3::from(jump.to.position);
    let from = DVec3::from(jump.from.target) - from_eye;
    let to = DVec3::from(jump.to.target) - to_eye;
    let (yaw_a, pitch_a) = angles(from.normalize());
    let (yaw_b, pitch_b) = angles(to.normalize());
    let yaw_delta = (yaw_b - yaw_a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
        - std::f64::consts::PI;
    let eye = from_eye.lerp(to_eye, t);
    let forward = direction(yaw_a + yaw_delta * t, pitch_a + (pitch_b - pitch_a) * t);
    let distance = from.length() + (to.length() - from.length()) * t;
    Camera {
        id: jump.to.id.clone(),
        position: eye.into(),
        target: (eye + forward * distance).into(),
        vertical_fov_deg: jump.from.vertical_fov_deg
            + (jump.to.vertical_fov_deg - jump.from.vertical_fov_deg) * t,
    }
}

fn angles(direction: DVec3) -> (f64, f64) {
    (
        direction.y.atan2(direction.x),
        direction.z.clamp(-1., 1.).asin(),
    )
}

fn direction(yaw: f64, pitch: f64) -> DVec3 {
    DVec3::new(
        pitch.cos() * yaw.cos(),
        pitch.cos() * yaw.sin(),
        pitch.sin(),
    )
}

fn up(direction: DVec3) -> DVec3 {
    if direction.z.abs() > 0.999999 {
        DVec3::Y
    } else {
        DVec3::Z
    }
}

/// Reverse-Z view projection using the preview renderer's clip conventions.
pub fn projection(camera: &Camera, aspect: f64) -> Result<DMat4, Error> {
    Ok(vastu_render::prepare::view_projection(camera, aspect)?)
}
