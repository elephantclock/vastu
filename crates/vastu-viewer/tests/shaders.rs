use naga::{
    ShaderStage,
    back::glsl,
    front::wgsl,
    valid::{Capabilities, ValidationFlags, Validator},
};

#[test]
fn browser_shader_validates_and_webgl_entries_translate_without_storage() {
    let shader = format!(
        "{}\n{}",
        vastu_render::PREVIEW_WGSL,
        include_str!("../web/src/browser.wgsl")
    );
    let module = wgsl::parse_str(&shader)
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&shader)));
    let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&module)
        .unwrap();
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
