//! Deterministic, tile-parallel software previews for native hosts.

mod raster;
mod shade;
mod shadow;

use crate::{
    RenderError, RenderOptions, RenderReport,
    prepare::{self, Geometry, PreparedScene},
    validate_resolution,
};
use glam::{Mat3, Mat4, Vec2, Vec3, Vec4Swizzles, vec2};
use image::RgbaImage;
use raster::{AREA, Bins, TILE, Vertex};
use rayon::prelude::*;
use shade::{Lighting, Surface};
use shadow::Shadows;
use std::{collections::BTreeMap, time::Instant};
use vastu_mesh::Scene;

struct MaterialTable<'a> {
    slots: BTreeMap<&'a str, usize>,
    surfaces: Vec<Surface>,
}

/// Render the named camera to sRGB pixels and return statistics and asset warnings.
///
/// Uses the same scene validation, camera, lighting and material factors as the
/// GPU preview. Tiles are independent, so thread scheduling cannot change pixels.
pub fn render(
    scene: &Scene,
    camera_id: &str,
    width: u32,
    height: u32,
    opts: &RenderOptions,
) -> Result<(RgbaImage, RenderReport), RenderError> {
    let start = Instant::now();
    validate_resolution(width, height)?;
    let PreparedScene { frame, geometry } =
        prepare::prepare(scene, camera_id, f64::from(width) / f64::from(height))?;
    let mut report = RenderReport {
        width,
        height,
        ..RenderReport::default()
    };
    let mut materials = MaterialTable {
        slots: BTreeMap::new(),
        surfaces: Vec::new(),
    };
    for (&key, material) in &geometry.materials {
        materials.slots.insert(key, materials.surfaces.len());
        materials.surfaces.push(Surface::new(
            key,
            material,
            &opts.asset_root,
            &mut report.warnings,
            geometry.cut_height,
        ));
    }
    for batch in &geometry.batches {
        report.draw_calls += batch.indices.len();
        report.triangles_drawn += batch
            .indices
            .values()
            .map(|indices| indices.len() / 3)
            .sum::<usize>()
            * batch.instances.len();
    }

    let shadows = Shadows::render(&geometry, &materials, frame)?;
    let size = [width as usize, height as usize];
    let projection = Mat4::from_cols_array_2d(&frame.view_projection);
    let bins = project(&geometry, &materials, projection, size, None)?;
    let pixels = color(&bins, &materials, Lighting::new(frame), &shadows, size);
    report.millis = start.elapsed().as_millis();
    Ok((pixels, report))
}

fn project(
    geometry: &Geometry<'_>,
    materials: &MaterialTable<'_>,
    projection: Mat4,
    [width, height]: [usize; 2],
    shadow: Option<(Vec2, f32)>,
) -> Result<Bins, RenderError> {
    let mut bins = Bins::new(width, height);
    for batch in &geometry.batches {
        let draws: Vec<_> = batch
            .indices
            .iter()
            .filter_map(|(key, indices)| {
                let material = materials.slots[key];
                let surface = &materials.surfaces[material];
                (shadow.is_none() || surface.casts_shadow()).then_some((material, surface, indices))
            })
            .collect();
        let mut vertices = Vec::with_capacity(batch.vertices.len());
        for instance in &batch.instances {
            let model = Mat4::from_cols_array_2d(instance);
            let [a, b, c] = [model.x_axis.xyz(), model.y_axis.xyz(), model.z_axis.xyz()];
            let cofactor = Mat3::from_cols(b.cross(c), c.cross(a), a.cross(b));
            let orientation = a.dot(cofactor.x_axis).signum();
            vertices.clear();
            for source in &batch.vertices {
                let world = model.transform_point3(source.position.into());
                let mut clip = projection * world.extend(1.);
                let normal = if let Some((center, scale)) = shadow {
                    clip = ((clip.xy() - center) * scale).extend(clip.z).extend(clip.w);
                    Vec3::ZERO
                } else {
                    cofactor * Vec3::from(source.normal) * orientation
                };
                if !clip.is_finite()
                    || clip.abs().max_element() > f32::MAX / 4.
                    || !world.is_finite()
                    || !normal.is_finite()
                {
                    return Err(RenderError::Invalid(format!(
                        "mesh '{}' instance exceeds numeric range",
                        batch.name
                    )));
                }
                vertices.push(Vertex {
                    clip,
                    world,
                    normal,
                    uv: vec2(source.u, source.v),
                });
            }
            for &(material, surface, indices) in &draws {
                for indices in indices.as_chunks::<3>().0 {
                    bins.add(
                        indices.map(|i| vertices[i as usize]),
                        material,
                        orientation,
                        surface.double_sided(),
                    );
                }
            }
        }
    }
    Ok(bins)
}

#[derive(Clone, Copy, Default)]
struct Hit {
    // Zero means uncovered. The stored triangle index is one-based.
    triangle: u32,
    depth: f32,
    bary: Vec3,
}

fn color(
    bins: &Bins,
    materials: &MaterialTable<'_>,
    light: Lighting,
    shadows: &Shadows,
    [width, height]: [usize; 2],
) -> RgbaImage {
    let tiles: Vec<_> = bins
        .tiles
        .par_iter()
        .enumerate()
        .map(|(index, list)| {
            let origin @ [tx, ty] = bins.origin(index);
            let mut hits = [Hit::default(); AREA];
            let mut transparent = Vec::new();
            for &id in list {
                let tri = &bins.triangles[id as usize];
                let material = &materials.surfaces[tri.material];
                if material.blended {
                    transparent.push(id);
                    continue;
                }
                tri.rasterize(origin, |i, depth, bary| {
                    if depth >= hits[i].depth && material.visible(tri, bary) {
                        hits[i] = Hit {
                            triangle: id + 1,
                            depth,
                            bary,
                        };
                    }
                });
            }
            let mut tile = [[0; 4]; AREA];
            for y in ty..(ty + TILE).min(height) {
                for x in tx..(tx + TILE).min(width) {
                    let i = (y - ty) * TILE + x - tx;
                    let hit = hits[i];
                    tile[i] = if hit.triangle == 0 {
                        let ndc = vec2(
                            (x as f32 + 0.5) * 2. / width as f32 - 1.,
                            1. - (y as f32 + 0.5) * 2. / height as f32,
                        );
                        light.sky_pixel(ndc)
                    } else {
                        let tri = &bins.triangles[(hit.triangle - 1) as usize];
                        light.shade(tri, &materials.surfaces[tri.material], hit.bary, shadows)
                    };
                }
            }
            // Reverse Z: sort surviving samples from small to large depth.
            // Per-pixel ordering also handles intersecting panes.
            let mut fragments = Vec::new();
            for id in transparent {
                let tri = &bins.triangles[id as usize];
                tri.rasterize(origin, |i, depth, bary| {
                    if depth >= hits[i].depth && materials.surfaces[tri.material].visible(tri, bary)
                    {
                        fragments.push((depth, id, i, bary));
                    }
                });
            }
            fragments.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (_, id, i, bary) in fragments {
                let tri = &bins.triangles[id as usize];
                let surface = &materials.surfaces[tri.material];
                surface.blend(
                    &mut tile[i],
                    light.shade(tri, surface, bary, shadows),
                    tri,
                    bary,
                );
            }
            tile
        })
        .collect();

    let mut image = RgbaImage::new(width as u32, height as u32);
    let bytes: &mut [u8] = image.as_mut();
    for (index, tile) in tiles.iter().enumerate() {
        let [x, y] = bins.origin(index);
        let columns = (width - x).min(TILE);
        for row in 0..(height - y).min(TILE) {
            let offset = ((y + row) * width + x) * 4;
            bytes[offset..offset + columns * 4]
                .copy_from_slice(tile[row * TILE..row * TILE + columns].as_flattened());
        }
    }
    image
}
