//! Per-frame placement changes shared by the headless renderer and browser viewer.

use std::collections::BTreeMap;

use bytemuck::{Pod, Zeroable};
use vastu_mesh::{Aabb, Camera, Look, Scene, Transform};

use crate::{RenderError, prepare::instance_matrix};

/// A presentation change applied to every placement of a scene node.
#[derive(Clone, Debug, PartialEq)]
pub enum Reveal {
    /// Suppress colour and shadow draws.
    Hidden,
    /// World Z scale about the bottom of each placement, in 0..=1.
    Vertical(f64),
    /// Lower the geometry by the given number of metres.
    Lower(f64),
    /// Clip fragments above this fraction of the placement's world height.
    Clip(f64),
    /// Uniform local scale around the base of each instance, in placement order.
    Growth(Vec<f64>),
}

/// A single sampled frame. Nodes absent from the map are drawn normally.
#[derive(Clone, Debug, PartialEq)]
pub struct Presentation {
    /// Camera used for this frame.
    pub camera: Camera,
    /// Sun and atmosphere used for this frame.
    pub look: Look,
    /// Overrides keyed by the scene node ID.
    pub reveals: BTreeMap<String, Reveal>,
    /// Set shadow projection to the finished world's bounds when the scene includes temporary geometry.
    pub scene_bounds: Option<Aabb>,
    /// Fraction of sky colour mixed into the analytic ground, independent of geometry fog.
    pub horizon_airlight: f32,
}

/// Instance data shared by the WGSL storage buffer and browser vertex attributes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Placement {
    /// Column-major instance transform.
    pub model: [[f32; 4]; 4],
    /// World-space maximum Z, clip enable flag, and optional winding sign for flat geometry.
    pub clip: [f32; 4],
}

impl From<[[f32; 4]; 4]> for Placement {
    fn from(model: [[f32; 4]; 4]) -> Self {
        Self {
            model,
            clip: [0.; 4],
        }
    }
}

/// Cached mesh bounds for resolving per-instance pivots and clip heights.
pub struct RevealGeometry(BTreeMap<String, Aabb>);

impl RevealGeometry {
    /// Cache the bounds of the meshes in a scene before sampling frames.
    pub fn new(scene: &Scene) -> Self {
        Self(
            scene
                .meshes
                .iter()
                .map(|(key, mesh)| (key.clone(), mesh.bounds()))
                .collect(),
        )
    }

    /// Resolve overrides to GPU placements, grouped by mesh in draw order.
    pub fn placements<'a>(
        &self,
        scene: &'a Scene,
        frame: &Presentation,
    ) -> Result<BTreeMap<&'a str, Vec<Placement>>, RenderError> {
        let invalid = |id: &str| RenderError::Invalid(format!("invalid reveal for node '{id}'"));
        let mut groups = BTreeMap::<&str, Vec<Placement>>::new();
        for node in &scene.nodes {
            let bounds = self.0.get(&node.mesh).ok_or_else(|| invalid(&node.id))?;
            let reveal = frame.reveals.get(&node.id);
            if matches!(reveal, Some(Reveal::Hidden)) {
                continue;
            }
            if let Some(Reveal::Growth(scales)) = reveal
                && scales.len() != node.instances.len()
            {
                return Err(invalid(&node.id));
            }
            for (index, original) in node.instances.iter().enumerate() {
                let no_clip = [0.; 4];
                let (transform, clip) = match reveal {
                    Some(Reveal::Lower(metres)) if *metres >= 0. => (
                        Transform::translation([0., 0., -*metres]).mul(original),
                        no_clip,
                    ),
                    Some(Reveal::Vertical(scale)) if (0. ..=1.).contains(scale) => {
                        let [base, _] = elevation(*bounds, original);
                        if *scale == 0. {
                            let mut model = instance_matrix(&node.id, original)?;
                            for column in &mut model[..3] {
                                column[2] = 0.;
                            }
                            model[3][2] = base as f32;
                            if !model[3][2].is_finite() {
                                return Err(invalid(&node.id));
                            }
                            let orientation = original.determinant().signum() as f32;
                            groups.entry(&node.mesh).or_default().push(Placement {
                                model,
                                clip: [0., 0., orientation, 0.],
                            });
                            continue;
                        }
                        let flatten = Transform::translation([0., 0., base * (1. - scale)])
                            .mul(&Transform::scale([1., 1., *scale]));
                        (flatten.mul(original), no_clip)
                    }
                    Some(Reveal::Clip(scale)) if (0. ..=1.).contains(scale) => {
                        let [low, high] = elevation(*bounds, original);
                        let z = (low + scale * (high - low)) as f32;
                        if !z.is_finite() {
                            return Err(invalid(&node.id));
                        }
                        (*original, [z, 1., 0., 0.])
                    }
                    Some(Reveal::Growth(scales)) if (0. ..=1.).contains(&scales[index]) => {
                        let scale = scales[index];
                        if scale <= 1e-8 {
                            continue;
                        }
                        let base = [0, 1, 2].map(|axis| {
                            if axis == 2 {
                                bounds.min[2]
                            } else {
                                bounds.min[axis].midpoint(bounds.max[axis])
                            }
                        });
                        let growth = Transform::translation(base.map(|v| v * (1. - scale)))
                            .mul(&Transform::scale([scale; 3]));
                        (original.mul(&growth), no_clip)
                    }
                    None => (*original, no_clip),
                    _ => return Err(invalid(&node.id)),
                };
                groups.entry(&node.mesh).or_default().push(Placement {
                    model: instance_matrix(&node.id, &transform)?,
                    clip,
                });
            }
        }
        Ok(groups)
    }
}

fn elevation(bounds: Aabb, transform: &Transform) -> [f64; 2] {
    let mut z = [transform.cols[3][2]; 2];
    for (axis, column) in transform.cols[..3].iter().enumerate() {
        let a = column[2] * bounds.min[axis];
        let b = column[2] * bounds.max[axis];
        z[0] += a.min(b);
        z[1] += a.max(b);
    }
    z
}

#[cfg(test)]
mod tests {
    use super::*;
    use vastu_mesh::{Mesh, Node};

    #[test]
    fn clip_and_scale_keep_the_base_of_placed_geometry() {
        let scene = Scene {
            meshes: [(
                "tree".into(),
                Mesh {
                    positions: vec![[-1., -1., 1.], [1., 1., 5.]],
                    ..Default::default()
                },
            )]
            .into(),
            nodes: vec![Node {
                id: "trees".into(),
                mesh: "tree".into(),
                instances: vec![Transform::translation([4., 8., 10.])],
            }],
            ..Default::default()
        };
        let mut frame = Presentation {
            camera: Camera {
                id: "orbit".into(),
                position: [4.; 3],
                target: [0.; 3],
                vertical_fov_deg: 50.,
            },
            look: Look::default(),
            reveals: BTreeMap::new(),
            scene_bounds: None,
            horizon_airlight: 0.,
        };
        let geometry = RevealGeometry::new(&scene);
        assert_eq!(
            geometry.placements(&scene, &frame).unwrap()["tree"][0].clip,
            [0.; 4]
        );
        for step in 1..10 {
            let f = f64::from(step) / 10.;
            frame.reveals.insert("trees".into(), Reveal::Clip(f));
            assert_eq!(
                geometry.placements(&scene, &frame).unwrap()["tree"][0].clip[0],
                (11. + f * 4.) as f32
            );
            for reveal in [Reveal::Vertical(f), Reveal::Growth(vec![f])] {
                frame.reveals.insert("trees".into(), reveal);
                let model = geometry.placements(&scene, &frame).unwrap()["tree"][0].model;
                assert!((model[2][2] + model[3][2] - 11.).abs() < 1e-5);
            }
        }
        frame.reveals.insert("trees".into(), Reveal::Growth(vec![]));
        assert!(geometry.placements(&scene, &frame).is_err());
    }
}
