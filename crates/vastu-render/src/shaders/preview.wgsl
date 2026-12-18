// The uniform and storage layouts match Frame and Vertex in prepare.rs.
struct Frame {
    view_projection: mat4x4f,
    inverse_view_projection: mat4x4f,
    light_projection: mat4x4f,
    eye: vec3f,
    fog_density: f32,
    sun: vec3f,
    exposure: f32,
    radiance: vec3f,
    sky_color: vec3f,
}

struct Vertex {
    position_u: vec4f,
    normal_v: vec4f,
}

struct Material {
    base_color: vec4f,
    metallic: f32,
    roughness: f32,
    alpha_cutoff: f32,
    double_sided: f32,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> vertices: array<Vertex>;
@group(0) @binding(2) var<storage, read> instances: array<mat4x4f>;
@group(0) @binding(3) var<uniform> material: Material;
@group(0) @binding(4) var tile: sampler;
@group(0) @binding(5) var base_map: texture_2d<f32>;
@group(0) @binding(6) var normal_map: texture_2d<f32>;
@group(0) @binding(7) var roughness_map: texture_2d<f32>;
@group(0) @binding(8) var shadow_map: texture_depth_2d;

// Narkowicz's ACES fit. The colour attachment handles the linear-to-sRGB transfer.
fn tone_map(rgb: vec3f) -> vec4f {
    let x = rgb * frame.exposure;
    let mapped = x * (2.51 * x + 0.03) / (x * (2.43 * x + 0.59) + 0.14);
    return vec4f(saturate(mapped), 1.0);
}

fn atmosphere(ray: vec3f) -> vec3f {
    let horizon = frame.sky_color + 0.11;
    let zenith = frame.sky_color * vec3f(0.14, 0.37, 0.9);
    return mix(horizon, zenith, pow(saturate(ray.z), 0.35));
}

struct Sky {
    @builtin(position) clip: vec4f,
    @location(0) ray: vec3f,
}

@vertex
fn sky_vertex(@builtin(vertex_index) index: u32) -> Sky {
    // A full-screen triangle at reverse-Z depth zero unprojects to directions (w = 0).
    let corner = vec2f(f32(index & 1u), f32(index >> 1u));
    let clip = vec4f(corner * 4.0 - 1.0, 0.0, 1.0);
    return Sky(clip, (frame.inverse_view_projection * clip).xyz);
}

fn sky_color(input: Sky) -> vec4f {
    let ray = normalize(input.ray);
    let disc = smoothstep(0.99995, 0.99998, dot(ray, frame.sun));
    return tone_map(atmosphere(ray) + frame.radiance * 6.0 * disc);
}

@fragment
fn sky(input: Sky) -> @location(0) vec4f {
    return sky_color(input);
}

struct Index {
    @builtin(vertex_index) vertex: u32,
    @builtin(instance_index) instance: u32,
}

struct Surface {
    @builtin(position) clip: vec4f,
    @location(0) world: vec3f,
    @location(1) normal: vec3f,
    @location(2) uv: vec2f,
    @location(3) @interpolate(flat) orientation: f32,
}

fn transform_vertex(source: Vertex, model: mat4x4f, projection: mat4x4f) -> Surface {
    let world = model * vec4f(source.position_u.xyz, 1.0);
    let uv = vec2f(source.position_u.w, source.normal_v.w);

    // The cofactor matrix times sign(det) is proportional to the inverse transpose.
    // Retain the sign separately to correct front-facing tests for mirrored instances.
    let a = model[0].xyz;
    let b = model[1].xyz;
    let c = model[2].xyz;
    let orientation = sign(dot(a, cross(b, c)));
    let cofactor = mat3x3f(cross(b, c), cross(c, a), cross(a, b));
    let normal = cofactor * source.normal_v.xyz * orientation;
    return Surface(projection * world, world.xyz, normal, uv, orientation);
}

@vertex
fn vertex(index: Index) -> Surface {
    return transform_vertex(vertices[index.vertex], instances[index.instance], frame.view_projection);
}

@vertex
fn light_vertex(index: Index) -> Surface {
    return transform_vertex(vertices[index.vertex], instances[index.instance], frame.light_projection);
}

// Apply the same cutout and winding rules in both passes.
fn albedo(surface: Surface, front: bool) -> vec3f {
    let rgba = material.base_color * textureSampleLevel(base_map, tile, surface.uv, 0);
    if rgba.a < material.alpha_cutoff || (!front && material.double_sided == 0.0) {
        discard;
    }
    return rgba.rgb;
}

@fragment
fn caster(surface: Surface, @builtin(front_facing) face: bool) {
    _ = albedo(surface, face == (surface.orientation > 0.0));
}

fn visibility(world: vec3f, cosine: f32) -> f32 {
    let projected = (frame.light_projection * vec4f(world, 1.0)).xyz;
    let size = f32(textureDimensions(shadow_map).x);
    let uv = projected.xy * vec2f(0.5, -0.5) + 0.5;
    let pixel = vec2i(uv * size);

    // Reverse-Z receiver offset covers the slope across the 3x3 PCF footprint.
    let slope = sqrt(saturate(1.0 - cosine * cosine)) / max(0.1, cosine);
    let bias = (0.02 + 2.2 * slope) / size;
    var lit = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let caster_depth = textureLoad(shadow_map, pixel + vec2i(x, y), 0);
            lit += select(0.0, 1.0, projected.z + bias >= caster_depth);
        }
    }
    return lit / 9.0;
}

fn geometric_normal(surface: Surface) -> vec3f {
    // Screen Y grows down. This cross product points towards the visible side.
    return normalize(cross(dpdy(surface.world), dpdx(surface.world)));
}

fn shading_normal(surface: Surface, front: bool) -> vec3f {
    let px = dpdx(surface.world);
    let py = dpdy(surface.world);
    let dx = dpdx(surface.uv);
    let dy = dpdy(surface.uv);

    let geometric = geometric_normal(surface);
    var normal = geometric;
    if any(surface.normal != vec3f(0.0)) {
        normal = normalize(surface.normal) * select(-1.0, 1.0, front);
    }

    // Reconstruct the tangent frame from UV gradients. A constant UV has no frame.
    let det = dx.x * dy.y - dx.y * dy.x;
    if abs(det) > 1e-12 {
        let tangent = normalize((px * dy.y - py * dx.y) * sign(det));
        let bitangent = normalize((py * dx.x - px * dy.x) * sign(det));
        let texel = textureSampleLevel(normal_map, tile, surface.uv, 0).xyz;
        // Make the neutral 8-bit texel (128, 128, 255) point exactly along +Z.
        let mapped = texel * 255.0 - vec3f(128.0, 128.0, 127.5);
        normal = normalize(mat3x3f(tangent, bitangent, normal) * mapped);
    }
    return normal;
}

// Cook-Torrance microfacet model with GGX and Schlick's Fresnel/geometry fits.
fn direct_light(base: vec3f, roughness: f32, normal: vec3f, view: vec3f) -> vec3f {
    let halfway = (view + frame.sun) / max(length(view + frame.sun), 1e-6);
    let nl = saturate(dot(normal, frame.sun));
    let nv = max(0.001, dot(normal, view));
    let nh = saturate(dot(normal, halfway));
    let vh = saturate(dot(view, halfway));

    let pi = 3.141593;
    let alpha = roughness * roughness;
    let alpha_squared = alpha * alpha;
    let denominator = nh * nh * (alpha_squared - 1.0) + 1.0;
    let distribution = alpha_squared / (pi * denominator * denominator);
    let f0 = mix(vec3f(0.04), base, material.metallic);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - vh, 5.0);

    // The two Smith numerators cancel the N.V and N.L terms of the BRDF.
    let k = (roughness + 1.0) * (roughness + 1.0) / 8.0;
    let masking = nv * (1.0 - k) + k;
    let shadowing = nl * (1.0 - k) + k;
    let specular = fresnel * distribution / (4.0 * masking * shadowing);
    let diffuse = (1.0 - fresnel) * (1.0 - material.metallic) * base / pi;
    return (specular + diffuse) * frame.radiance * nl;
}

fn shade_surface(surface: Surface, face: bool, lit: f32) -> vec4f {
    let front = face == (surface.orientation > 0.0);
    let normal = shading_normal(surface, front);
    let base = albedo(surface, front);
    let view = normalize(frame.eye - surface.world);
    let roughness = material.roughness * textureSampleLevel(roughness_map, tile, surface.uv, 0).r;
    let sun = direct_light(base, max(0.06, roughness), normal, view);

    let ground = vec3f(0.12, 0.09, 0.07);
    let ambient = mix(ground, frame.sky_color * 0.42, normal.z * 0.5 + 0.5);
    let transmission = exp(-frame.fog_density * distance(frame.eye, surface.world));
    return tone_map(mix(atmosphere(-view), sun * lit + ambient * base, transmission));
}

@fragment
fn shade(surface: Surface, @builtin(front_facing) face: bool) -> @location(0) vec4f {
    return shade_surface(surface, face, visibility(surface.world, dot(geometric_normal(surface), frame.sun)));
}
