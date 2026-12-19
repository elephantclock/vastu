//! CPU counterpart to preview.wgsl. Keep lighting constants in step with the shader.

use super::{raster::Triangle, shadow::Shadows};
use crate::prepare::{Frame, material_uniform};
use glam::{Mat4, Vec2, Vec3, Vec4, Vec4Swizzles, vec2, vec3};
use std::{f32::consts::PI, path::Path};
use vastu_mesh::Material;

struct Texture {
    pixels: Vec<Vec4>,
    width: i32,
    height: i32,
}

impl Texture {
    fn sample(&self, uv: Vec2) -> Vec4 {
        if self.pixels.len() == 1 {
            return self.pixels[0];
        }
        let pos = (uv - uv.floor()) * vec2(self.width as f32, self.height as f32) - 0.5;
        let floor = pos.floor();
        let frac = pos - floor;
        let x0 = (floor.x as i32).rem_euclid(self.width);
        let y0 = (floor.y as i32).rem_euclid(self.height);
        let x1 = if x0 + 1 == self.width { 0 } else { x0 + 1 };
        let y1 = if y0 + 1 == self.height { 0 } else { y0 + 1 };
        let texel = |x, y| self.pixels[(y * self.width + x) as usize];
        texel(x0, y0)
            .lerp(texel(x1, y0), frac.x)
            .lerp(texel(x0, y1).lerp(texel(x1, y1), frac.x), frac.y)
    }

    fn load(
        root: &Path,
        file: Option<&str>,
        srgb: bool,
        warnings: &mut Vec<String>,
    ) -> Option<Self> {
        let image = crate::load_map(root, file, warnings)?;
        let decode = if srgb { srgb_decode } else { unorm };
        let values: [f32; 256] = std::array::from_fn(|i| decode(i as u8));
        Some(Self {
            pixels: image
                .pixels()
                .map(|p| {
                    Vec4::new(
                        values[p[0] as usize],
                        values[p[1] as usize],
                        values[p[2] as usize],
                        unorm(p[3]),
                    )
                })
                .collect(),
            width: image.width() as i32,
            height: image.height() as i32,
        })
    }
}

fn unorm(v: u8) -> f32 {
    f32::from(v) / 255.
}

fn srgb_decode(v: u8) -> f32 {
    let x = unorm(v);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb_encode(x: f32) -> u8 {
    let encoded = if x <= 0.0031308 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.).round() as u8
}

pub(super) struct Surface {
    base: Vec4,
    metallic: f32,
    roughness: f32,
    cutoff: f32,
    pub blended: bool,
    cut_height: Option<f32>,
    flags: u8,
    albedo_map: Option<Texture>,
    normal_map: Option<Texture>,
    roughness_map: Option<Texture>,
}

impl Surface {
    pub fn new(
        key: &str,
        material: &Material,
        root: &Path,
        warnings: &mut Vec<String>,
        cut_height: Option<f32>,
    ) -> Self {
        let [base, [metallic, roughness, cutoff, flags]] = material_uniform(key, material);
        Self {
            base: base.into(),
            metallic,
            roughness,
            cutoff,
            blended: crate::prepare::blended(key, material),
            cut_height,
            flags: flags as u8,
            albedo_map: Texture::load(root, material.base_color_texture.as_deref(), true, warnings),
            normal_map: Texture::load(root, material.normal_texture.as_deref(), false, warnings),
            roughness_map: Texture::load(
                root,
                material.roughness_texture.as_deref(),
                false,
                warnings,
            ),
        }
    }

    pub fn double_sided(&self) -> bool {
        self.flags & 1 != 0
    }

    pub fn casts_shadow(&self) -> bool {
        !self.blended && self.flags & 8 == 0
    }

    // The GPU blends tone-mapped colours in a linear sRGB attachment.
    pub fn blend(&self, dst: &mut [u8; 4], src: [u8; 4], tri: &Triangle, bary: Vec3) {
        let alpha = self.albedo(tri.uv(tri.perspective(bary))).w;
        for k in 0..3 {
            dst[k] = srgb_encode(srgb_decode(src[k]) * alpha + srgb_decode(dst[k]) * (1. - alpha));
        }
    }

    fn albedo(&self, uv: Vec2) -> Vec4 {
        self.albedo_map
            .as_ref()
            .map_or(self.base, |map| self.base * map.sample(uv))
    }

    pub fn visible(&self, tri: &Triangle, bary: Vec3) -> bool {
        if self
            .cut_height
            .is_some_and(|z| tri.world(tri.perspective(bary)).z > z)
        {
            return false;
        }
        self.cutoff == 0. || self.albedo(tri.uv(tri.perspective(bary))).w >= self.cutoff
    }

    fn normal(&self, tri: &Triangle, uv: Vec2, weights: Vec3) -> Vec3 {
        let [a, b, c] = tri.vertices;
        let normal = a.normal * weights.x + b.normal * weights.y + c.normal * weights.z;
        let normal = normal
            .try_normalize()
            .map_or(tri.geometric, |n| if tri.front { n } else { -n });
        let Some(map) = &self.normal_map else {
            return normal;
        };
        let dx = b.uv - a.uv;
        let dy = c.uv - a.uv;
        let det = dx.perp_dot(dy);
        if det.abs() <= 1e-12 {
            return normal;
        }
        let px = b.world - a.world;
        let py = c.world - a.world;
        let tangent = ((px * dy.y - py * dx.y) * det.signum()).normalize_or_zero();
        let bitangent = ((py * dx.x - px * dy.x) * det.signum()).normalize_or_zero();
        let mapped = map.sample(uv).truncate() * 255. - vec3(128., 128., 127.5);
        (tangent * mapped.x + bitangent * mapped.y + normal * mapped.z)
            .try_normalize()
            .unwrap_or(normal)
    }
}

pub(super) fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn ripple(p: Vec2, footprint: Vec2, frequency: Vec2) -> f32 {
    let change = footprint.dot(frequency.abs());
    p.dot(frequency).sin() * (1. - smoothstep(1., PI, change))
}

fn water_normal(p: Vec2, footprint: Vec2, mapped: Vec3) -> Vec3 {
    let swell = ripple(p, footprint, vec2(0.71, 1.53));
    let wave = ripple(p, footprint, vec2(-2.45, 6.87));
    let chop = ripple(p, footprint, vec2(4.63, 14.2));
    let slope = vec2(0.012, 0.027) * swell + vec2(-0.013, 0.036) * wave + vec2(0.006, 0.018) * chop;
    let detail = 0.3 * (1. - smoothstep(0.03, 0.16, footprint.max_element()));
    (slope + mapped.truncate() * detail).extend(1.).normalize()
}

pub(super) struct Lighting {
    frame: Frame,
    eye: Vec3,
    sky: Vec3,
    sun: Vec3,
    radiance: Vec3,
    horizon: Vec3,
    zenith: Vec3,
    plain: Vec3,
    unproject: Mat4,
}

impl Lighting {
    pub fn new(frame: Frame) -> Self {
        let sky = Vec3::from(frame.sky_color);
        let sun = Vec3::from(frame.sun);
        let radiance = Vec3::from(frame.radiance);
        Self {
            frame,
            eye: frame.eye.into(),
            sky,
            sun,
            radiance,
            horizon: sky + 0.11,
            zenith: vec3(0.10, 0.35, 0.90) * sky.dot(vec3(0.25, 0.65, 0.10)),
            plain: vec3(0.18, 0.22, 0.10) * (sky * 0.42 + radiance * sun.z.max(0.) / PI),
            unproject: Mat4::from_cols_array_2d(&frame.inverse_view_projection),
        }
    }

    fn tone_map(&self, rgb: Vec3) -> [u8; 4] {
        // Narkowicz's ACES filmic fit (2016), followed by the IEC sRGB transfer.
        let x = rgb * self.frame.exposure;
        let mapped = x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14);
        let [r, g, b] = mapped
            .clamp(Vec3::ZERO, Vec3::ONE)
            .to_array()
            .map(srgb_encode);
        [r, g, b, 255]
    }

    fn atmosphere(&self, ray: Vec3) -> Vec3 {
        let height = 1. - (-5. * ray.z.max(0.)).exp();
        let angle = 1. - ray.dot(self.sun).clamp(0., 1.);
        let glow = 0.033 * (-12. * angle).exp() + 0.04 * (-110. * angle).exp();
        self.horizon.lerp(self.zenith, height) + self.radiance * glow
    }

    fn transmission(&self, metres: f32) -> f32 {
        if self.frame.fog_density == 0. {
            return 1.;
        }
        let far = if self.frame.terrain[2] > 0. {
            (metres - 450.).max(0.)
        } else {
            0.
        };
        (-self.frame.fog_density * (metres + 0.007 * far * far)).exp()
    }

    fn background(&self, ray: Vec3, haze: Vec3) -> Vec3 {
        if self.frame.terrain[2] > 0. && ray.z < 0. && self.eye.z > self.frame.ground_z {
            let metres = (self.eye.z - self.frame.ground_z) / -ray.z;
            let clear = self.transmission(metres) * (1. - self.frame.horizon_airlight);
            haze.lerp(self.plain, clear)
        } else {
            haze
        }
    }

    pub fn sky_pixel(&self, ndc: Vec2) -> [u8; 4] {
        let ray = (self.unproject * Vec4::new(ndc.x, ndc.y, 0., 1.))
            .xyz()
            .normalize();
        let disc = smoothstep(0.99995, 0.99998, ray.dot(self.sun));
        self.tone_map(self.background(ray, self.atmosphere(ray)) + self.radiance * (6. * disc))
    }

    fn direct(&self, base: Vec3, metallic: f32, roughness: f32, normal: Vec3, view: Vec3) -> Vec3 {
        // Cook–Torrance GGX with Schlick's Fresnel and geometry fits (Karis, SIGGRAPH 2013).
        let half = view + self.sun;
        let half = half / half.length().max(1e-6);
        let nl = normal.dot(self.sun).clamp(0., 1.);
        let nv = normal.dot(view).max(0.001);
        let nh = normal.dot(half).clamp(0., 1.);
        let vh = view.dot(half).clamp(0., 1.);
        let alpha_squared = roughness.powi(4);
        let denominator = nh * nh * (alpha_squared - 1.) + 1.;
        let distribution = alpha_squared / (PI * denominator * denominator);
        let f0 = Vec3::splat(0.04).lerp(base, metallic);
        let fresnel = f0 + (Vec3::ONE - f0) * (1. - vh).powi(5);
        let k = (roughness + 1.).powi(2) / 8.;
        let masking = nv * (1. - k) + k;
        let shadowing = nl * (1. - k) + k;
        let specular = fresnel * (distribution / (4. * masking * shadowing));
        let diffuse = (Vec3::ONE - fresnel) * ((1. - metallic) / PI) * base;
        (specular + diffuse) * self.radiance * nl
    }

    pub fn shade(
        &self,
        tri: &Triangle,
        material: &Surface,
        bary: Vec3,
        shadows: &Shadows,
    ) -> [u8; 4] {
        let weights = tri.perspective(bary);
        let uv = tri.uv(weights);
        let world = tri.world(weights);
        let base = material.albedo(uv).truncate();
        let mut normal = material.normal(tri, uv, weights);
        if material.flags & 8 != 0 {
            return self.tone_map(base * (0.75 + 0.45 * normal.z.abs()));
        }
        let eye = self.eye - world;
        let distance = eye.length();
        let view = eye / distance;
        let mut roughness = material.roughness
            * material
                .roughness_map
                .as_ref()
                .map_or(1., |map| map.sample(uv).x);
        let water = material.flags & 2 != 0 && normal.z > 0.5;
        if water {
            normal = water_normal(world.truncate(), tri.footprint(bary, world), normal);
            roughness = roughness.max(0.16);
        }
        let direct = self.direct(base, material.metallic, roughness.max(0.06), normal, view);
        let lit = shadows.visibility(world, tri.geometric, self.sun);
        let mut ambient = vec3(0.12, 0.09, 0.07).lerp(self.sky * 0.42, normal.z * 0.5 + 0.5);
        let mut extra = Vec3::ZERO;
        let [amount, ceiling, floor, _] = self.frame.interior;
        let room = amount * (1. - smoothstep(10., 22., distance));
        if room > 0. {
            // Mirrors the interior block of preview.wgsl.
            let up = normal.z * 0.5 + 0.5;
            let bounce = vec3(0.15, 0.115, 0.085).lerp(vec3(0.27, 0.22, 0.17), up);
            let side = 1. - normal.z.abs();
            let low = 1. - smoothstep(0., 0.9, world.z - floor);
            let high = 1. - smoothstep(0., 0.5, ceiling - world.z);
            let occlusion = 1. - side * (0.3 * low + 0.2 * high);
            ambient = ambient.lerp(bounce * occlusion, room);
            let lamp = vec3(self.eye.x, self.eye.y, ceiling - 0.6);
            let to_lamp = lamp - world;
            let d2 = to_lamp.length_squared();
            let wrap = ((normal.dot(to_lamp / d2.max(1e-6).sqrt()) + 0.35) / 1.35).clamp(0., 1.);
            extra = base * vec3(1., 0.80, 0.58) * (4.5 * wrap / (d2 + 2.) * room);
        }
        let mut color = direct * lit + ambient * base + extra;
        if water {
            // Schlick Fresnel for air/water, matching the fixed shader ripples.
            let fresnel = 0.0204 + 0.9796 * (1. - normal.dot(view).clamp(0., 1.)).powi(5);
            color = color.lerp(self.atmosphere((-view).reflect(normal)), fresnel);
        }
        let haze = self.atmosphere(-view);
        color = haze.lerp(color, self.transmission(distance));
        if material.flags & 6 != 0 && self.frame.terrain[2] > 0. {
            let terrain = Vec4::from(self.frame.terrain);
            let edge = (world.truncate() - terrain.xy()).abs() * terrain.zw();
            color = color.lerp(
                self.background(-view, haze),
                smoothstep(0.68, 0.98, edge.max_element()),
            );
        }
        self.tone_map(color)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texture_filters_in_linear_space_and_repeats_across_negative_uvs() {
        let map = Texture {
            pixels: vec![Vec4::ZERO, Vec4::ONE],
            width: 2,
            height: 1,
        };
        for shift in [-3., -1., 0., 2.] {
            assert_eq!(map.sample(vec2(0.25 + shift, 0.5)), Vec4::ZERO);
            assert_eq!(map.sample(vec2(0.75 + shift, 0.5)), Vec4::ONE);
            assert_eq!(map.sample(vec2(shift, 0.5)), Vec4::splat(0.5));
        }
        assert_eq!(srgb_encode(0.5), 188);
        assert!((srgb_decode(188) - 0.5).abs() < 0.003);
    }
}
