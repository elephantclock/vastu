//! Shared data contract for Vastu crates: meshes, materials and the built scene.
//!
//! Conventions (DESIGN §7.1, §8.4):
//! - Units are metres. Frame is right-handed, **Z up**, +Y north.
//! - Construction math is `f64`; exporters/renderers convert to `f32`.
//! - A [`Mesh`] is an indexed triangle list. Normals and UVs are per vertex; hard edges are
//!   expressed by duplicating vertices. Each triangle has a local material slot index into
//!   [`Mesh::material_slots`], which are names resolved through [`Scene::materials`].
//! - Everything here is plain data with deterministic ordering (`Vec`, `BTreeMap`); no hashing order leaks.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Stable identifier of a scene node (`[a-z0-9_]+`, unique per world).
pub type NodeId = String;

/// Axis-aligned bounding box in metres.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Aabb {
    pub min: [f64; 3],
    pub max: [f64; 3],
}

impl Aabb {
    /// An empty box that any point will expand.
    pub const EMPTY: Aabb = Aabb {
        min: [f64::INFINITY; 3],
        max: [f64::NEG_INFINITY; 3],
    };

    pub fn is_empty(&self) -> bool {
        self.min[0] > self.max[0] || self.min[1] > self.max[1] || self.min[2] > self.max[2]
    }

    pub fn expand(&mut self, p: [f64; 3]) {
        for i in 0..3 {
            self.min[i] = self.min[i].min(p[i]);
            self.max[i] = self.max[i].max(p[i]);
        }
    }

    pub fn union(&self, o: &Aabb) -> Aabb {
        let mut r = *self;
        if !o.is_empty() {
            r.expand(o.min);
            r.expand(o.max);
        }
        r
    }

    pub fn size(&self) -> [f64; 3] {
        [
            self.max[0] - self.min[0],
            self.max[1] - self.min[1],
            self.max[2] - self.min[2],
        ]
    }
}

/// Indexed triangle mesh (construction precision).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Mesh {
    pub positions: Vec<[f64; 3]>,
    /// Per-vertex unit normals; empty means "not computed yet".
    pub normals: Vec<[f32; 3]>,
    /// Per-vertex UVs (metres / tile size for world-box projection); may be empty.
    pub uvs: Vec<[f32; 2]>,
    /// Triangle list, counter-clockwise when seen from outside (outward normals).
    pub indices: Vec<u32>,
    /// Per-triangle index into `material_slots` (len = indices.len() / 3). Empty means slot 0 for all.
    pub triangle_slots: Vec<u16>,
    /// Material names used by this mesh, resolved via `Scene::materials`.
    pub material_slots: Vec<String>,
}

impl Mesh {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    pub fn bounds(&self) -> Aabb {
        let mut b = Aabb::EMPTY;
        for p in &self.positions {
            b.expand(*p);
        }
        b
    }

    /// Material slot of triangle `t` (0 when `triangle_slots` is empty).
    pub fn slot_of(&self, t: usize) -> u16 {
        self.triangle_slots.get(t).copied().unwrap_or(0)
    }

    /// Append `other`, remapping indices and material slots by name. Deterministic.
    pub fn append(&mut self, other: &Mesh) {
        let base = self.positions.len() as u32;
        let had_normals = !self.normals.is_empty() || self.positions.is_empty();
        let had_uvs = !self.uvs.is_empty() || self.positions.is_empty();
        // ensure slot vector is populated before mixing meshes with different slots
        if self.triangle_slots.is_empty() && !self.indices.is_empty() {
            self.triangle_slots = vec![0; self.triangle_count()];
        }
        if self.material_slots.is_empty() && !self.indices.is_empty() {
            self.material_slots.push(String::new());
        }
        let mut remap = Vec::with_capacity(other.material_slots.len().max(1));
        let other_slots: Vec<String> = if other.material_slots.is_empty() {
            vec![String::new()]
        } else {
            other.material_slots.clone()
        };
        for name in &other_slots {
            let idx = match self.material_slots.iter().position(|n| n == name) {
                Some(i) => i,
                None => {
                    self.material_slots.push(name.clone());
                    self.material_slots.len() - 1
                }
            };
            remap.push(idx as u16);
        }
        self.positions.extend_from_slice(&other.positions);
        if had_normals && other.normals.len() == other.positions.len() {
            self.normals.extend_from_slice(&other.normals);
        } else {
            self.normals.clear();
        }
        if had_uvs && other.uvs.len() == other.positions.len() {
            self.uvs.extend_from_slice(&other.uvs);
        } else {
            self.uvs.clear();
        }
        self.indices.extend(other.indices.iter().map(|i| i + base));
        for t in 0..other.triangle_count() {
            self.triangle_slots.push(remap[other.slot_of(t) as usize]);
        }
    }

    /// Apply a 4x4 column-major affine transform to positions (and normals, via the inverse-transpose
    /// of the upper 3x3; mirror transforms also flip triangle winding to keep outward normals).
    pub fn transform(&mut self, m: &Transform) {
        for p in &mut self.positions {
            *p = m.apply_point(*p);
        }
        if !self.normals.is_empty() {
            let nm = m.normal_matrix();
            for n in &mut self.normals {
                let v = [n[0] as f64, n[1] as f64, n[2] as f64];
                let r = [
                    nm[0][0] * v[0] + nm[1][0] * v[1] + nm[2][0] * v[2],
                    nm[0][1] * v[0] + nm[1][1] * v[1] + nm[2][1] * v[2],
                    nm[0][2] * v[0] + nm[1][2] * v[1] + nm[2][2] * v[2],
                ];
                let l = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt().max(1e-30);
                *n = [(r[0] / l) as f32, (r[1] / l) as f32, (r[2] / l) as f32];
            }
        }
        if m.determinant() < 0.0 {
            for tri in self.indices.as_chunks_mut::<3>().0 {
                tri.swap(1, 2);
            }
        }
    }
}

/// Column-major 4x4 affine transform (`cols[c][r]`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub cols: [[f64; 4]; 4],
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform {
    pub const IDENTITY: Transform = Transform {
        cols: [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ],
    };

    pub fn translation(t: [f64; 3]) -> Self {
        let mut m = Self::IDENTITY;
        m.cols[3] = [t[0], t[1], t[2], 1.0];
        m
    }

    pub fn scale(s: [f64; 3]) -> Self {
        let mut m = Self::IDENTITY;
        m.cols[0][0] = s[0];
        m.cols[1][1] = s[1];
        m.cols[2][2] = s[2];
        m
    }

    /// Rotation about +Z (degrees, counter-clockwise seen from above).
    pub fn rotation_z_deg(deg: f64) -> Self {
        let (s, c) = vastu_math::sin_cos(deg.to_radians());
        let mut m = Self::IDENTITY;
        m.cols[0] = [c, s, 0.0, 0.0];
        m.cols[1] = [-s, c, 0.0, 0.0];
        m
    }

    /// `self * other` (apply `other` first).
    pub fn mul(&self, o: &Transform) -> Transform {
        let mut r = [[0.0; 4]; 4];
        for (c, col) in r.iter_mut().enumerate() {
            for (row, v) in col.iter_mut().enumerate() {
                *v = (0..4).map(|k| self.cols[k][row] * o.cols[c][k]).sum();
            }
        }
        Transform { cols: r }
    }

    pub fn apply_point(&self, p: [f64; 3]) -> [f64; 3] {
        let m = &self.cols;
        [
            m[0][0] * p[0] + m[1][0] * p[1] + m[2][0] * p[2] + m[3][0],
            m[0][1] * p[0] + m[1][1] * p[1] + m[2][1] * p[2] + m[3][1],
            m[0][2] * p[0] + m[1][2] * p[1] + m[2][2] * p[2] + m[3][2],
        ]
    }

    fn upper3(&self) -> [[f64; 3]; 3] {
        let m = &self.cols;
        [
            [m[0][0], m[0][1], m[0][2]],
            [m[1][0], m[1][1], m[1][2]],
            [m[2][0], m[2][1], m[2][2]],
        ]
    }

    pub fn determinant(&self) -> f64 {
        let a = self.upper3();
        a[0][0] * (a[1][1] * a[2][2] - a[2][1] * a[1][2])
            - a[1][0] * (a[0][1] * a[2][2] - a[2][1] * a[0][2])
            + a[2][0] * (a[0][1] * a[1][2] - a[1][1] * a[0][2])
    }

    /// Inverse-transpose of the upper 3x3 in column-major `[col][row]` form.
    pub fn normal_matrix(&self) -> [[f64; 3]; 3] {
        let a = self.upper3();
        let det = self.determinant();
        let d = if det.abs() < 1e-300 { 1.0 } else { det };
        // cofactor matrix C[c][r]; inverse-transpose == cofactor / det
        let cof = |c0: usize, r0: usize| {
            let cs: Vec<usize> = (0..3).filter(|&i| i != c0).collect();
            let rs: Vec<usize> = (0..3).filter(|&i| i != r0).collect();
            let m = a[cs[0]][rs[0]] * a[cs[1]][rs[1]] - a[cs[1]][rs[0]] * a[cs[0]][rs[1]];
            if (c0 + r0).is_multiple_of(2) { m } else { -m }
        };
        let mut r = [[0.0; 3]; 3];
        for (c, col) in r.iter_mut().enumerate() {
            for (row, v) in col.iter_mut().enumerate() {
                *v = cof(c, row) / d;
            }
        }
        r
    }
}

/// Physically based material (metallic-roughness, glTF compatible).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    /// Linear RGBA base colour factor.
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    /// Optional texture files (relative to the world root or material library). sRGB for base colour.
    pub base_color_texture: Option<String>,
    pub normal_texture: Option<String>,
    pub roughness_texture: Option<String>,
    /// Size in metres covered by one texture repeat (UVs are already in tile units when built with
    /// world-box projection; renderers use this only for procedural fallbacks).
    pub tile_m: f32,
    /// Alpha-tested foliage / jali when `Some(cutoff)`.
    pub alpha_cutoff: Option<f32>,
    pub double_sided: bool,
}

impl Default for Material {
    fn default() -> Self {
        Material {
            base_color: [0.8, 0.8, 0.8, 1.0],
            metallic: 0.0,
            roughness: 0.6,
            base_color_texture: None,
            normal_texture: None,
            roughness_texture: None,
            tile_m: 4.0,
            alpha_cutoff: None,
            double_sided: false,
        }
    }
}

/// A placed mesh (or many instances of one mesh).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub id: NodeId,
    /// Key into `Scene::meshes`.
    pub mesh: String,
    /// One transform = single placement; several = instancing (scatter).
    pub instances: Vec<Transform>,
}

/// Named camera for previews and the viewer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub id: String,
    pub position: [f64; 3],
    pub target: [f64; 3],
    pub vertical_fov_deg: f64,
}

/// Sun and atmosphere settings for rendering.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Look {
    /// Sun direction *towards* the sun (unit vector, Z up).
    pub sun_direction: [f64; 3],
    pub sun_color: [f32; 3],
    pub sun_intensity: f32,
    pub sky_color: [f32; 3],
    pub fog_density: f32,
    pub exposure: f32,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            sun_direction: [0.35, -0.55, 0.30],
            sun_color: [1.0, 0.86, 0.68],
            sun_intensity: 3.0,
            sky_color: [0.55, 0.70, 0.95],
            fog_density: 0.0004,
            exposure: 1.0,
        }
    }
}

/// The built world: what renderers, exporters and checks consume.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Scene {
    pub name: String,
    pub meshes: BTreeMap<String, Mesh>,
    pub materials: BTreeMap<String, Material>,
    pub nodes: Vec<Node>,
    pub cameras: Vec<Camera>,
    pub look: Look,
}

impl Scene {
    /// World-space bounds of every instance of every node.
    pub fn bounds(&self) -> Aabb {
        let mut b = Aabb::EMPTY;
        for n in &self.nodes {
            if let Some(m) = self.meshes.get(&n.mesh) {
                let mb = m.bounds();
                if mb.is_empty() {
                    continue;
                }
                for t in &n.instances {
                    for i in 0..8 {
                        let c = [
                            if i & 1 == 0 { mb.min[0] } else { mb.max[0] },
                            if i & 2 == 0 { mb.min[1] } else { mb.max[1] },
                            if i & 4 == 0 { mb.min[2] } else { mb.max[2] },
                        ];
                        b.expand(t.apply_point(c));
                    }
                }
            }
        }
        b
    }

    pub fn triangle_count(&self) -> usize {
        self.nodes
            .iter()
            .filter_map(|n| {
                self.meshes
                    .get(&n.mesh)
                    .map(|m| m.triangle_count() * n.instances.len())
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tri() -> Mesh {
        Mesh {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            uvs: vec![[0.0, 0.0]; 3],
            indices: vec![0, 1, 2],
            triangle_slots: vec![0],
            material_slots: vec!["marble".into()],
        }
    }

    #[test]
    fn append_remaps_indices_and_slots() {
        let mut a = tri();
        let mut b = tri();
        b.material_slots = vec!["sandstone".into()];
        a.append(&b);
        assert_eq!(a.indices, vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(
            a.material_slots,
            vec!["marble".to_string(), "sandstone".to_string()]
        );
        assert_eq!(a.triangle_slots, vec![0, 1]);
    }

    #[test]
    fn mirror_transform_flips_winding() {
        let mut m = tri();
        m.transform(&Transform::scale([-1.0, 1.0, 1.0]));
        assert_eq!(m.indices, vec![0, 2, 1]);
    }

    #[test]
    fn scene_bounds_include_instances() {
        let mut s = Scene::default();
        s.meshes.insert("t".into(), tri());
        s.nodes.push(Node {
            id: "n".into(),
            mesh: "t".into(),
            instances: vec![
                Transform::IDENTITY,
                Transform::translation([10.0, 0.0, 5.0]),
            ],
        });
        let b = s.bounds();
        assert_eq!(b.max[0], 11.0);
        assert_eq!(b.max[2], 5.0);
        assert_eq!(s.triangle_count(), 2);
    }

    #[test]
    fn transform_mul_and_rotation() {
        let r = Transform::rotation_z_deg(90.0);
        let p = r.apply_point([1.0, 0.0, 0.0]);
        assert!((p[0]).abs() < 1e-12 && (p[1] - 1.0).abs() < 1e-12);
        let t = Transform::translation([1.0, 2.0, 3.0]).mul(&r);
        let q = t.apply_point([1.0, 0.0, 0.0]);
        assert!(
            (q[0] - 1.0).abs() < 1e-12 && (q[1] - 3.0).abs() < 1e-12 && (q[2] - 3.0).abs() < 1e-12
        );
    }
}
