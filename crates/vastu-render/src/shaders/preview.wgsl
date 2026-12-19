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
    horizon_airlight: f32,
    sky_color: vec3f,
    ground_z: f32,
    focus: vec4f,
    terrain: vec4f,
    // Interior amount, ceiling z, floor z. Zero amount leaves exteriors unchanged.
    interior: vec4f,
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
    flags: f32,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> vertices: array<Vertex>;
struct Placement {
    model: mat4x4f,
    reveal: vec4f,
}

@group(0) @binding(2) var<storage, read> instances: array<Placement>;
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
    // Use the look's warm tint at the horizon and its brightness overhead.
    // Multiplying all three zenith channels by the tint cancels out the blue
    // in low-sun presets.
    let horizon = frame.sky_color + 0.11;
    let zenith = vec3f(0.10, 0.35, 0.90) * dot(frame.sky_color, vec3f(0.25, 0.65, 0.10));
    let height = 1.0 - exp(-5.0 * max(ray.z, 0.0));
    let angle = 1.0 - saturate(dot(ray, frame.sun));
    let glow = 0.033 * exp(-12.0 * angle) + 0.04 * exp(-110.0 * angle);
    return mix(horizon, zenith, height) + frame.radiance * glow;
}

fn transmission(metres: f32) -> f32 {
    // Keep the look's exponential extinction through the garden. Beyond it
    // the denser haze brings the distant plain to the exact horizon colour.
    let far = select(0.0, max(metres - 450.0, 0.0), frame.terrain.z > 0.0);
    return exp(-frame.fog_density * (metres + 0.007 * far * far));
}

// Analytic ground at infinity, drawn in the sky pass at reverse-Z zero.
// Use this same function on both sides of the finite heightfield boundary.
fn background(ray: vec3f, haze: vec3f) -> vec3f {
    if frame.terrain.z > 0.0 && ray.z < 0.0 && frame.eye.z > frame.ground_z {
        let metres = (frame.eye.z - frame.ground_z) / -ray.z;
        let light = frame.sky_color * 0.42 + frame.radiance * max(frame.sun.z, 0.0) / 3.141593;
        let plain = vec3f(0.18, 0.22, 0.10) * light;
        // Dawn airlight colours the skirt even before geometry fog fades in.
        let clear = transmission(metres) * (1.0 - frame.horizon_airlight);
        return mix(haze, plain, clear);
    }
    return haze;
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
    return tone_map(background(ray, atmosphere(ray)) + frame.radiance * 6.0 * disc);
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
    @location(4) @interpolate(flat) reveal: vec2f,
}

fn transform_vertex(source: Vertex, placement: Placement, projection: mat4x4f) -> Surface {
    let model = placement.model;
    let world = model * vec4f(source.position_u.xyz, 1.0);
    let uv = vec2f(source.position_u.w, source.normal_v.w);

    // The cofactor matrix times sign(det) is proportional to the inverse transpose.
    // Retain the sign separately to correct front-facing tests for mirrored instances.
    let a = model[0].xyz;
    let b = model[1].xyz;
    let c = model[2].xyz;
    let orientation = select(sign(dot(a, cross(b, c))), placement.reveal.z, placement.reveal.z != 0.0);
    let cofactor = mat3x3f(cross(b, c), cross(c, a), cross(a, b));
    let normal = cofactor * source.normal_v.xyz * orientation;
    return Surface(projection * world, world.xyz, normal, uv, orientation, placement.reveal.xy);
}

@vertex
fn vertex(index: Index) -> Surface {
    return transform_vertex(vertices[index.vertex], instances[index.instance], frame.view_projection);
}

fn transform_caster(source: Vertex, placement: Placement) -> Surface {
    var surface = transform_vertex(source, placement, frame.light_projection);
    if frame.focus.w > 0.0 {
        surface.clip = vec4f((surface.clip.xy - frame.focus.xy) * frame.focus.z, surface.clip.zw);
    }
    return surface;
}

@vertex
fn light_vertex(index: Index) -> Surface {
    return transform_caster(vertices[index.vertex], instances[index.instance]);
}

// Apply the same cutout and winding rules in both passes. Opaque casters
// need no texture fetch in either shadow tile.
fn albedo(surface: Surface, front: bool, depth_only: bool) -> vec3f {
    if surface.reveal.y > 0.0 && surface.world.z > surface.reveal.x {
        discard;
    }
    if !front && (u32(material.flags) & 1u) == 0u {
        discard;
    }
    if depth_only && material.alpha_cutoff == 0.0 {
        return material.base_color.rgb;
    }
    let rgba = material.base_color * textureSampleLevel(base_map, tile, surface.uv, 0);
    if rgba.a < material.alpha_cutoff {
        discard;
    }
    return rgba.rgb;
}

@fragment
fn caster(surface: Surface, @builtin(front_facing) face: bool) {
    if (u32(material.flags) & 8u) != 0u {
        discard;
    }
    _ = albedo(surface, face == (surface.orientation > 0.0), true);
}

// Quadratic B-spline weights for the three texels around the nearest centre.
// At a texel boundary the departing tap has zero weight and zero derivative.
fn weights(d: f32) -> vec3f {
    return vec3f(0.5 * (0.5 - d) * (0.5 - d), 0.75 - d * d, 0.5 * (0.5 + d) * (0.5 + d));
}

fn filtered_shadow(clip: vec3f, gradient: vec2f, scale: f32, tile_index: i32) -> f32 {
    let size = i32(textureDimensions(shadow_map).y);
    let uv = clip.xy * vec2f(0.5, -0.5) + 0.5;
    let pixel = uv * f32(size);
    let delta = fract(pixel) - 0.5;
    let wx = weights(delta.x);
    let wy = weights(delta.y);
    let center = vec2i(pixel) + vec2i(tile_index * size, 0);
    // A light texel spans less depth in the focused tile. Extrapolate the
    // receiver plane to each tap, leaving only a small reverse-Z bias for
    // depth quantisation and local curvature.
    let step_z = 1.0 / (f32(size) * scale);
    let bias = (0.06 + 0.12 * length(gradient)) * step_z;
    var lit = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let offset = vec2i(x, y);
            let caster_depth = textureLoad(shadow_map, center + offset, 0);
            let receiver = clip.z + dot(vec2f(offset) - delta, gradient) * step_z;
            lit += select(0.0, wx[x + 1] * wy[y + 1], receiver + bias >= caster_depth);
        }
    }
    return lit;
}

fn visibility(world: vec3f, cosine: f32) -> f32 {
    let projected = (frame.light_projection * vec4f(world, 1.0)).xyz;
    // Orthographic clip XY spans [-1,1], reverse Z spans [0,1], and
    // texture Y points down. In these units the light basis is orthogonal.
    let normal = normalize(cross(dpdy(world), dpdx(world)));
    let light = (frame.light_projection * vec4f(normal, 0.0)).xyz;
    let gradient = -normalize(light * vec3f(0.5, -0.5, 1.0)).xy / max(0.08, cosine);
    let local = (projected.xy - frame.focus.xy) * frame.focus.z;
    let edge = max(abs(local.x), abs(local.y));
    if frame.focus.z > 1.0 && edge < 0.99 {
        let fine = filtered_shadow(vec3f(local, projected.z), gradient, frame.focus.z, 1);
        if edge <= 0.85 {
            return fine;
        }
        let coarse = filtered_shadow(projected, gradient, 1.0, 0);
        return mix(fine, coarse, smoothstep(0.85, 0.99, edge));
    }
    return filtered_shadow(projected, gradient, 1.0, 0);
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

// The phase is fixed in metres, shared by separately tiled sections of water.
// Fade waves as their phase change approaches pi radians per screen pixel.
fn ripple(p: vec2f, footprint: vec2f, frequency: vec2f) -> f32 {
    let change = dot(footprint, abs(frequency));
    return sin(dot(p, frequency)) * (1.0 - smoothstep(1.0, 3.14, change));
}

fn water_normal(p: vec2f, footprint: vec2f, mapped: vec3f) -> vec3f {
    let swell = ripple(p, footprint, vec2f(0.71, 1.53));
    let wave = ripple(p, footprint, vec2f(-2.45, 6.87));
    let chop = ripple(p, footprint, vec2f(4.63, 14.2));
    let slope = vec2f(0.012, 0.027) * swell + vec2f(-0.013, 0.036) * wave
        + vec2f(0.006, 0.018) * chop;
    let detail = 0.3 * (1.0 - smoothstep(0.03, 0.16, max(footprint.x, footprint.y)));
    return normalize(vec3f(slope + mapped.xy * detail, 1.0));
}

fn shade_surface(surface: Surface, face: bool, lit: f32) -> vec4f {
    let front = face == (surface.orientation > 0.0);
    var normal = shading_normal(surface, front);
    let footprint = fwidth(surface.world.xy);
    let base = albedo(surface, front, false);
    if (u32(material.flags) & 8u) != 0u {
        return tone_map(base * (0.75 + 0.45 * abs(normal.z)));
    }
    let view = normalize(frame.eye - surface.world);
    var roughness = material.roughness * textureSampleLevel(roughness_map, tile, surface.uv, 0).r;
    let flags = u32(material.flags);
    let water = (flags & 2u) != 0u && normal.z > 0.5;
    if water {
        normal = water_normal(surface.world.xy, footprint, normal);
        roughness = max(0.16, roughness);
    }
    let sun = direct_light(base, max(0.06, roughness), normal, view);

    let ground = vec3f(0.12, 0.09, 0.07);
    var ambient = mix(ground, frame.sky_color * 0.42, normal.z * 0.5 + 0.5);
    var extra = vec3f(0.0);
    let room = frame.interior.x
        * (1.0 - smoothstep(10.0, 22.0, distance(frame.eye, surface.world)));
    if room > 0.0 {
        // Warm hemisphere bounce, contact darkening near floor and ceiling, and
        // one soft ceiling lamp above the camera. Keep in step with shade.rs.
        let up = normal.z * 0.5 + 0.5;
        let bounce = mix(vec3f(0.15, 0.115, 0.085), vec3f(0.27, 0.22, 0.17), up);
        let side = 1.0 - abs(normal.z);
        let low = 1.0 - smoothstep(0.0, 0.9, surface.world.z - frame.interior.z);
        let high = 1.0 - smoothstep(0.0, 0.5, frame.interior.y - surface.world.z);
        let occlusion = 1.0 - side * (0.3 * low + 0.2 * high);
        ambient = mix(ambient, bounce * occlusion, room);
        let lamp = vec3f(frame.eye.xy, frame.interior.y - 0.6);
        let to_lamp = lamp - surface.world;
        let d2 = dot(to_lamp, to_lamp);
        let wrap = saturate((dot(normal, to_lamp * inverseSqrt(max(d2, 1e-6))) + 0.35) / 1.35);
        extra = base * vec3f(1.0, 0.80, 0.58) * (4.5 * wrap / (d2 + 2.0)) * room;
    }
    var color = sun * lit + ambient * base + extra;
    if water {
        // Schlick Fresnel for air / water (relative IOR 1.333). The direct
        // GGX term already supplies the sun disc, so reflect only the sky.
        let fresnel = 0.0204 + 0.9796 * pow(1.0 - saturate(dot(normal, view)), 5.0);
        color = mix(color, atmosphere(reflect(-view, normal)), fresnel);
    }
    let haze = atmosphere(-view);
    color = mix(haze, color, transmission(distance(frame.eye, surface.world)));
    if (flags & 6u) != 0u && frame.terrain.z > 0.0 {
        let edge = abs(surface.world.xy - frame.terrain.xy) * frame.terrain.zw;
        let fade = smoothstep(0.68, 0.98, max(edge.x, edge.y));
        color = mix(color, background(-view, haze), fade);
    }
    return tone_map(color);
}

@fragment
fn shade(surface: Surface, @builtin(front_facing) face: bool) -> @location(0) vec4f {
    let color = shade_surface(surface, face, visibility(surface.world, dot(geometric_normal(surface), frame.sun)));
    if material.base_color.a < 1.0 && material.alpha_cutoff == 0.0 && (u32(material.flags) & 2u) == 0u {
        return vec4f(color.rgb, material.base_color.a * textureSampleLevel(base_map, tile, surface.uv, 0).a);
    }
    return color;
}
