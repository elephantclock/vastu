use naga::{
    ShaderStage,
    back::glsl,
    front::wgsl,
    valid::{Capabilities, GlobalUse, ValidationFlags, Validator},
};

#[path = "../web/src/shader.rs"]
mod shader;
#[path = "../web/src/shadow_cache.rs"]
mod shadow_cache;

#[test]
fn browser_uses_native_preview_lighting_source() {
    let browser = shader::source();
    let extensions = browser.strip_prefix(vastu_render::PREVIEW_WGSL).unwrap();
    assert!(extensions.contains("fn browser_vertex"));
    assert!(extensions.contains("transform_caster("));
    assert!(extensions.contains("shade_surface("));
}

#[test]
fn browser_shader_validates_and_webgl_entries_translate_without_storage() {
    let shader = shader::source();
    let module = wgsl::parse_str(&shader)
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&shader)));
    let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .unwrap();
    for name in ["shade", "shade_srgb", "unshadowed", "unshadowed_srgb"] {
        let index = module
            .entry_points
            .iter()
            .position(|entry| entry.name == name)
            .unwrap();
        let entry = info.get_entry_point(index);
        for (binding, map) in [(5, "base_map"), (6, "normal_map"), (7, "roughness_map")] {
            let (handle, _) = module
                .global_variables
                .iter()
                .find(|(_, global)| {
                    global.name.as_deref() == Some(map)
                        && global.binding == Some(naga::ResourceBinding { group: 0, binding })
                })
                .unwrap();
            assert!(
                entry[handle].contains(GlobalUse::READ),
                "{name} must sample {map}"
            );
        }
    }
    let options = glsl::Options {
        version: glsl::Version::new_gles(300),
        ..Default::default()
    };
    for (stage, entry_point) in [
        (ShaderStage::Vertex, "browser_vertex"),
        (ShaderStage::Vertex, "sky_vertex"),
        (ShaderStage::Fragment, "unshadowed"),
        (ShaderStage::Fragment, "unshadowed_srgb"),
        (ShaderStage::Fragment, "sky"),
        (ShaderStage::Fragment, "sky_srgb"),
    ] {
        let mut output = String::new();
        glsl::Writer::new(
            &mut output,
            &module,
            &info,
            &options,
            &glsl::PipelineOptions {
                shader_stage: stage,
                entry_point: entry_point.into(),
                multiview: None,
            },
            Default::default(),
        )
        .unwrap()
        .write()
        .unwrap();
        assert!(output.starts_with("#version 300 es"), "{entry_point}");
        assert!(
            !output.contains("shadow_map") && !output.contains("buffer "),
            "{entry_point}"
        );
    }
}
