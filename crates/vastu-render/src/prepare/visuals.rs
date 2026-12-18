//! Host-independent inputs to the preview's lighting and atmosphere.

use super::{Frame, shadow_radius};
use crate::{
    RenderError::{self, Invalid},
    reveal::{Presentation, Reveal},
};
use glam::{DVec3, Mat4};
use vastu_mesh::{Aabb, Camera, Material, Scene};

/// Side length of one tile in the preview's horizontal sun shadow atlas.
pub const SHADOW_SIZE: u32 = 2048;

/// The analytic ground and its blend region at the edge of the finite terrain.
#[derive(Clone, Copy, Default)]
pub struct Horizon {
    ground_z: f32,
    base_z: f32,
    terrain: [f32; 4],
}

impl Horizon {
    /// Fit to the compiler's single heightfield placement, excluding river end caps.
    /// Without a stock heightfield, the sky extends below the horizon.
    pub fn from_scene(scene: &Scene) -> Result<Self, RenderError> {
        let Some(node) = scene.nodes.iter().find(|node| node.id == "terrain") else {
            return Ok(Self::default());
        };
        let mesh = scene.meshes.get(&node.mesh).ok_or_else(|| {
            Invalid(format!(
                "terrain node refers to missing mesh '{}'",
                node.mesh
            ))
        })?;
        let [transform] = node.instances.as_slice() else {
            return Ok(Self::default());
        };
        if !mesh.material_slots.iter().any(|key| key == "terrain_grass") {
            return Ok(Self::default());
        }
        let mut extent = Aabb::EMPTY;
        for &point in &mesh.positions {
            extent.expand(transform.apply_point(point));
        }
        let [w, h, _] = extent.size();
        let center = (DVec3::from(extent.min) + DVec3::from(extent.max)) * 0.5;
        let terrain = [center.x, center.y, 2.0 / w, 2.0 / h].map(|v| v as f32);
        let ground_z = center.z as f32;
        if !terrain.iter().all(|v| v.is_finite()) || !ground_z.is_finite() || w <= 0.0 || h <= 0.0 {
            return Err(Invalid(
                "terrain needs a finite, nonempty XY footprint".into(),
            ));
        }
        let base_z = extent.min[2] as f32;
        if !base_z.is_finite() {
            return Err(Invalid("terrain base exceeds numeric range".into()));
        }
        Ok(Self {
            ground_z,
            base_z,
            terrain,
        })
    }
}

/// The camera-dependent crop of the sun's orthographic clip volume.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShadowFocus {
    /// Crop centre in coarse light clip coordinates.
    pub center: [f32; 2],
    /// XY magnification relative to the coarse shadow tile.
    pub scale: f32,
}

impl Frame {
    /// Enable the same horizon fallback and terrain fade as the preview.
    pub fn set_horizon(&mut self, horizon: Horizon) {
        self.ground_z = horizon.ground_z;
        self.terrain = horizon.terrain;
    }

    /// Keep the analytic skirt attached to the rising heightfield and blend its dawn airlight.
    pub fn set_replay_horizon(&mut self, mut horizon: Horizon, presentation: &Presentation) {
        if let Some(Reveal::Vertical(scale)) = presentation.reveals.get("terrain") {
            horizon.ground_z = horizon.base_z + (horizon.ground_z - horizon.base_z) * *scale as f32;
        }
        self.set_horizon(horizon);
        self.horizon_airlight = presentation.horizon_airlight;
    }

    /// Fit a detail tile around the camera target when it improves sun shadow resolution.
    /// The crop retains the coarse tile's depth range for distant, off-camera casters.
    pub fn shadow_focus(&self, bounds: Aabb, camera: &Camera) -> Option<ShadowFocus> {
        let target = DVec3::from(camera.target);
        let distance = target.distance(DVec3::from(camera.position));
        let half_height = distance * (camera.vertical_fov_deg.to_radians() * 0.5).tan();
        let scale = (shadow_radius(bounds) / half_height).min(128.0);
        let center =
            Mat4::from_cols_array_2d(&self.light_projection).transform_point3(target.as_vec3());
        if scale < 1.5 || !center.is_finite() || center.truncate().abs().max_element() > 1.0 {
            return None;
        }
        Some(ShadowFocus {
            center: [center.x, center.y],
            scale: scale as f32,
        })
    }

    /// Set the focus corresponding to the detail tile currently in the shadow atlas.
    pub fn set_shadow_focus(&mut self, focus: Option<ShadowFocus>) {
        self.focus = focus.map_or([0.0; 4], |focus| {
            [focus.center[0], focus.center[1], focus.scale, 0.0]
        });
    }

    /// Build the caster uniforms for the detail tile, if the frame uses one.
    pub fn focused_caster(&self) -> Option<Self> {
        (self.focus[2] > 1.0).then(|| {
            let mut caster = *self;
            caster.focus[3] = 1.0;
            caster
        })
    }
}

/// Pack material factors and classify stock water and terrain for the shared shader.
pub fn material_uniform(key: &str, material: &Material) -> [[f32; 4]; 2] {
    let kind = match key {
        "__replay_highlight" => 8,
        "water" => 2,
        "terrain_grass" | "terrain_dry" | "terrain_sand" => 4,
        _ => 0,
    };
    [
        material.base_color,
        [
            material.metallic,
            material.roughness,
            material.alpha_cutoff.unwrap_or(0.0),
            f32::from(kind | u8::from(material.double_sided)),
        ],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_distinguish_water_terrain_and_sidedness() {
        let material = Material {
            double_sided: true,
            ..Material::default()
        };
        for (key, flags) in [("water", 3.), ("terrain_sand", 5.), ("marble_dome", 1.)] {
            assert_eq!(material_uniform(key, &material)[1][3], flags);
        }
    }
}
