// Instance attributes work on both WebGPU and WebGL2.
struct Attributes {
    @location(0) position_u: vec4f,
    @location(1) normal_v: vec4f,
    @location(2) model_x: vec4f,
    @location(3) model_y: vec4f,
    @location(4) model_z: vec4f,
    @location(5) model_w: vec4f,
    @location(6) reveal: vec4f,
}

fn placement(a: Attributes) -> Placement {
    return Placement(mat4x4f(a.model_x, a.model_y, a.model_z, a.model_w), a.reveal);
}

@vertex
fn browser_vertex(a: Attributes) -> Surface {
    return transform_vertex(Vertex(a.position_u, a.normal_v), placement(a), frame.view_projection);
}

@vertex
fn browser_light(a: Attributes) -> Surface {
    return transform_caster(Vertex(a.position_u, a.normal_v), placement(a));
}

// Clear just the detail tile using its viewport when its neighbours are cached.
@vertex
fn clear_shadow_tile(@builtin(vertex_index) index: u32) -> @builtin(position) vec4f {
    let corner = vec2f(f32(index & 1u), f32(index >> 1u));
    return vec4f(corner * 4.0 - 1.0, 0.0, 1.0);
}

fn display_srgb(color: vec4f) -> vec4f {
    let low = 12.92 * color.rgb;
    let high = 1.055 * pow(color.rgb, vec3f(1.0 / 2.4)) - 0.055;
    return vec4f(select(high, low, color.rgb <= vec3f(0.0031308)), color.a);
}

@fragment
fn sky_srgb(input: Sky) -> @location(0) vec4f {
    return display_srgb(sky_color(input));
}

@fragment
fn shade_srgb(surface: Surface, @builtin(front_facing) face: bool) -> @location(0) vec4f {
    let lit = visibility(surface.world, dot(geometric_normal(surface), frame.sun));
    return display_srgb(shade_surface(surface, face, lit));
}

@fragment
fn unshadowed(surface: Surface, @builtin(front_facing) face: bool) -> @location(0) vec4f {
    return shade_surface(surface, face, 1.0);
}

@fragment
fn unshadowed_srgb(surface: Surface, @builtin(front_facing) face: bool) -> @location(0) vec4f {
    return display_srgb(shade_surface(surface, face, 1.0));
}
