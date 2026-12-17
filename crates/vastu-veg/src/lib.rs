//! Seeded vegetation in metres, rooted at the origin with +Z up.
//! Supply a seed derived from the world seed and node ID. Scatter starts at
//! Z=0 and supports up to a million path stations or bounding grid cells.

mod scatter;
use glam::{DVec2, DVec3, dvec3};
pub use scatter::*;
use std::f64::consts::{PI, TAU};
use vastu_mesh::{Material, Mesh};

/// SplitMix64 (Steele, Lea & Flood, Fast Splittable Pseudorandom Number Generators, 2014).
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((x ^ (x >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// Presets with triangle ceilings in LOD0/1/2/3 order.
#[derive(Clone, Copy, Debug)]
pub enum Species {
    /// Italian cypress, 40,000 / 17,000 / 5,000 / 6.
    Cypress,
    /// Spreading deciduous crown, 60,000 / 24,000 / 7,200 / 6.
    Broadleaf,
    /// Arching palm fronds, 6,000 / 2,500 / 800 / 6.
    Palm,
    /// Low mounded shrub, 5,000 / 2,100 / 650 / 6.
    Shrub,
}

/// Finest requested level of detail.
#[derive(Clone, Copy)]
pub enum Lod {
    /// LOD0, full detail.
    Detailed,
    /// LOD1, roughly 40% of the triangles.
    Medium,
    /// LOD2, roughly 12% of the triangles.
    Coarse,
    /// LOD3, three crossed cards.
    Impostor,
}

/// One tree with consistent branching and foliage across levels.
#[derive(Debug, PartialEq)]
pub struct TreeLods {
    /// From the requested level through LOD3, in decreasing detail.
    pub lods: Vec<Mesh>,
}

/// Double-sided cutout for the scene's `foliage_impostor` slot, given an RGBA texture path.
pub fn impostor_material(texture: String) -> Material {
    Material {
        base_color_texture: Some(texture),
        double_sided: true,
        alpha_cutoff: Some(0.5),
        ..Material::default()
    }
}

/// Generate a tree. Each crossed card spans the full UV square of [`impostor_material`].
pub fn tree_mesh(species: Species, seed: u64, lod: Lod) -> TreeLods {
    let mut base = Mesh::default();
    let name = format!("foliage_{species:?}").to_lowercase();
    base.material_slots.extend(["bark".into(), name]);
    let lods = vec![base; 3 - lod as usize];
    let rng = Rng(seed);
    let mut tree = Tree { lods, rng };
    let (radius, height, grow): (_, _, fn(&mut Tree)) = match species {
        Species::Cypress => (1.8, 10.5, Tree::cypress),
        Species::Broadleaf => (4.1, 10.2, Tree::broadleaf),
        Species::Palm => (3.2, 9.6, Tree::palm),
        Species::Shrub => (1.4, 1.5, Tree::shrub),
    };
    if !tree.lods.is_empty() {
        grow(&mut tree);
    }
    let mut cards = Mesh::default();
    cards.material_slots.push("foliage_impostor".into());
    for i in 0..3 {
        let p = DVec2::from_angle(PI * i as f64 / 3.0).extend(0.0) * radius;
        let z = DVec3::Z * height;
        let quad = [-p, p, p + z, z - p];
        cards.positions.extend(quad.map(|q| q.to_array()));
        cards.uvs.extend([[0., 1.], [1., 1.], [1., 0.], [0., 0.]]);
        cards.indices.extend([0, 1, 2, 0, 2, 3].map(|k| 4 * i + k));
        cards.triangle_slots.extend([0, 0]);
    }
    tree.lods.push(cards);
    TreeLods { lods: tree.lods }
}

struct Tree {
    lods: Vec<Mesh>,
    rng: Rng,
}

type Detail = [(u32, u32); 3];

impl Tree {
    // Join circular sections with a single vertex at either pole.
    fn loft(&mut self, slot: u16, detail: Detail, point: impl Fn(u32, u32, DVec2) -> DVec3) {
        // Align from the coarse end when callers skip finer levels.
        for (mesh, (sides, rings)) in self.lods.iter_mut().rev().zip(detail.into_iter().rev()) {
            let base = mesh.vertex_count() as u32;
            mesh.positions.push(point(0, rings, DVec2::ZERO).into());
            for row in 1..=rings {
                let start = base + 1 + (row - 1) * sides;
                for i in 0..sides {
                    let dir = DVec2::from_angle(TAU * i as f64 / sides as f64);
                    mesh.positions.push(point(row, rings, dir).into());
                    let a = start + i;
                    let b = start + (i + 1) % sides;
                    if row == 1 {
                        mesh.indices.extend([base, b, a]);
                    } else {
                        mesh.indices
                            .extend([a - sides, b - sides, b, a - sides, b, a]);
                    }
                    if row == rings {
                        mesh.indices.extend([a, b, start + sides]);
                    }
                }
            }
            mesh.positions
                .push(point(rings + 1, rings, DVec2::ZERO).into());
            mesh.triangle_slots
                .extend(std::iter::repeat_n(slot, (2 * sides * rings) as usize));
        }
    }

    fn branch(&mut self, start: DVec3, end: DVec3, radius: f64) {
        let (u, v) = (end - start).normalize().any_orthonormal_pair();
        let sides = if start == DVec3::ZERO { 8 } else { 3 };
        self.loft(0, [(22, 2), (9, 2), (sides, 2)], |i, _, p| {
            let (center, taper) = if i < 2 { (start, 1.) } else { (end, 0.83) };
            center + (u * p.x + v * p.y) * radius * taper
        });
    }

    fn clump(&mut self, center: DVec3, size: DVec3) {
        self.loft(1, [(12, 8), (8, 5), (6, 2)], |i, rings, p| {
            // Compensate for chords cutting inside the curved surface.
            let fill = 0.94 + 0.54 / rings as f64;
            let (r, z) = (PI * i as f64 / (rings + 1) as f64).sin_cos();
            center + size * (p * r * fill).extend(-z)
        });
    }

    fn cypress(&mut self) {
        let radius = |t: f64| 1.75 * (PI * (0.12 + 0.88 * t)).sin().powf(0.8) * (1. - t).powf(0.35);
        self.branch(DVec3::ZERO, DVec3::Z, 0.19);
        self.loft(1, [(32, 36), (20, 22), (12, 12)], |i, rings, p| {
            let t = i.saturating_sub(1) as f64 / rings as f64;
            (p * radius(t)).extend(0.5 + 10. * t)
        });
        for i in 0..190 {
            let t = (i as f64 + self.rng.unit()) / 190.;
            let p = DVec2::from_angle(2.4 * i as f64 + self.rng.unit() * 0.6) * radius(t);
            let s = (0.22 + 0.16 * self.rng.unit()) * (1. - t * t).sqrt();
            self.clump(p.extend(0.7 + 9.7 * t), dvec3(s, s, 1.7 * s));
        }
    }

    fn shrub(&mut self) {
        self.branch(DVec3::ZERO, DVec3::Z * 0.7, 0.09);
        for i in 0..24 {
            let r = (i as f64 / 24.).sqrt();
            let p = DVec2::from_angle(i as f64 * 2.4 + self.rng.unit()) * r * 0.85;
            let s = 0.41 + self.rng.unit() * 0.16;
            self.clump(p.extend(1.0 - 0.42 * r), DVec3::splat(s));
        }
    }

    fn palm(&mut self) {
        let top = DVec3::Z * 8.;
        self.branch(DVec3::ZERO, top, 0.26);
        for i in 0..14 {
            let dir = DVec2::from_angle(2.4 * i as f64 + self.rng.unit() * 0.4);
            let droop = 3.7 + 3. * self.rng.unit();
            self.loft(1, [(12, 16), (8, 10), (5, 5)], |j, rings, p| {
                let t = j as f64 / (rings + 1) as f64;
                let q = p * (PI * t).sin() * (0.95 + 0.8 / rings as f64);
                top + (dir * 3.2 * t + dir.perp() * q.x * 0.43)
                    .extend(t * (5. - droop * t) + q.y * 0.08)
            });
        }
    }

    /// Runions, Lane & Prusinkiewicz, Modeling Trees with a Space Colonization Algorithm (2007).
    fn broadleaf(&mut self) {
        let mut targets = Vec::new();
        while targets.len() < 150 {
            let v = DVec3::from_array(std::array::from_fn(|_| self.rng.unit() * 2. - 1.));
            if v.length_squared() < 1. {
                targets.push(DVec3::Z * 6.6 + v * dvec3(3.6, 3.4, 3.2));
            }
        }
        let mut nodes = vec![(DVec3::Z * 2.6, 0)];
        for _ in 0..24 {
            let mut growth = vec![DVec3::ZERO; nodes.len()];
            targets.retain(|&p| {
                let mut nearest = 0;
                for (i, &(q, _)) in nodes.iter().enumerate() {
                    if q.distance_squared(p) < nodes[nearest].0.distance_squared(p) {
                        nearest = i;
                    }
                }
                let delta = p - nodes[nearest].0;
                if delta.length() < 0.72 {
                    return false;
                }
                growth[nearest] += delta.normalize();
                true
            });
            for (i, d) in growth.into_iter().enumerate() {
                if let Some(dir) = d.try_normalize() {
                    nodes.push((nodes[i].0 + dir * 0.5, i));
                }
            }
            if nodes.len() >= 200 || targets.is_empty() {
                break;
            }
        }
        nodes.truncate(200);
        // Pipe model: branch cross-sectional area tracks supported leaf clusters.
        let mut tips = vec![0.0_f64; nodes.len()];
        for (i, &(p, parent)) in nodes.iter().enumerate().rev() {
            if tips[i] == 0.0 {
                tips[i] = 1.;
                self.clump(p, dvec3(0.93, 0.93, 0.82));
            }
            let start = if i == 0 { DVec3::ZERO } else { nodes[parent].0 };
            self.branch(start, p, 0.041 * tips[i].sqrt());
            tips[parent] += tips[i];
        }
    }
}

#[cfg(test)]
mod tests;
