use super::{
    MaterialTable, project,
    raster::{AREA, TILE},
    shade::smoothstep,
};
use crate::{
    RenderError,
    prepare::{Frame, Geometry},
};
use glam::{Mat4, Vec2, Vec3, vec2, vec3};
use rayon::prelude::*;

const SIZE: usize = 1024;

struct DepthMap(Vec<[f32; AREA]>);

impl DepthMap {
    fn render(
        geometry: &Geometry<'_>,
        materials: &MaterialTable<'_>,
        light: Mat4,
        center: Vec2,
        scale: f32,
    ) -> Result<Self, RenderError> {
        let bins = project(geometry, materials, light, [SIZE; 2], Some((center, scale)))?;
        let tiles = bins
            .tiles
            .par_iter()
            .enumerate()
            .map(|(index, list)| {
                let mut depth = [0.; AREA];
                for &id in list {
                    let tri = &bins.triangles[id as usize];
                    let material = &materials.surfaces[tri.material];
                    tri.rasterize(bins.origin(index), |i, z, bary| {
                        if z >= depth[i] && material.visible(tri, bary) {
                            depth[i] = z;
                        }
                    });
                }
                depth
            })
            .collect();
        Ok(Self(tiles))
    }

    fn depth(&self, x: i32, y: i32) -> f32 {
        if !(0..SIZE as i32).contains(&x) || !(0..SIZE as i32).contains(&y) {
            return 0.;
        }
        let (x, y) = (x as usize, y as usize);
        self.0[y / TILE * (SIZE / TILE) + x / TILE][y % TILE * TILE + x % TILE]
    }

    fn filter(&self, clip: Vec3, gradient: Vec2, scale: f32) -> f32 {
        // Same three-tap quadratic B-spline and receiver-plane bias as preview.wgsl.
        let weights = |d: f32| {
            [
                0.5 * (0.5 - d).powi(2),
                0.75 - d * d,
                0.5 * (0.5 + d).powi(2),
            ]
        };
        let pixel = (clip.truncate() * vec2(0.5, -0.5) + 0.5) * SIZE as f32;
        let center = pixel.floor();
        let delta = pixel - center - 0.5;
        let step = (SIZE as f32 * scale).recip();
        let bias = (0.06 + 0.12 * gradient.length()) * step;
        let z = clip.z + bias - delta.dot(gradient) * step;
        let gradient = gradient * step;
        let mut lit = 0.;
        for (y, wy) in (-1..=1).zip(weights(delta.y)) {
            let receiver = z + y as f32 * gradient.y;
            for (x, wx) in (-1..=1).zip(weights(delta.x)) {
                if receiver + x as f32 * gradient.x
                    >= self.depth(center.x as i32 + x, center.y as i32 + y)
                {
                    lit += wx * wy;
                }
            }
        }
        lit
    }
}

pub(super) struct Shadows {
    light: Mat4,
    coarse: DepthMap,
    focused: Option<(Vec2, f32, DepthMap)>,
}

impl Shadows {
    pub fn render(
        geometry: &Geometry<'_>,
        materials: &MaterialTable<'_>,
        frame: Frame,
    ) -> Result<Self, RenderError> {
        let light = Mat4::from_cols_array_2d(&frame.light_projection);
        let [cx, cy, scale, _] = frame.focus;
        let coarse = DepthMap::render(geometry, materials, light, Vec2::ZERO, 1.)?;
        let center = vec2(cx, cy);
        let focused = if scale > 1. {
            Some((
                center,
                scale,
                DepthMap::render(geometry, materials, light, center, scale)?,
            ))
        } else {
            None
        };
        Ok(Self {
            light,
            coarse,
            focused,
        })
    }

    pub fn visibility(&self, world: Vec3, normal: Vec3, sun: Vec3) -> f32 {
        let clip = self.light.transform_point3(world);
        let light = self.light.transform_vector3(normal) * vec3(0.5, -0.5, 1.);
        let gradient = -light.normalize_or_zero().truncate() / normal.dot(sun).max(0.08);
        if let Some((center, scale, map)) = &self.focused {
            let local = (clip.truncate() - *center) * *scale;
            let edge = local.abs().max_element();
            if edge < 0.99 {
                let fine = map.filter(local.extend(clip.z), gradient, *scale);
                if edge <= 0.85 {
                    return fine;
                }
                let coarse = self.coarse.filter(clip, gradient, 1.);
                return fine + (coarse - fine) * smoothstep(0.85, 0.99, edge);
            }
        }
        self.coarse.filter(clip, gradient, 1.)
    }
}
