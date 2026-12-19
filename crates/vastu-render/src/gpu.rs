//! Offscreen render passes and synchronous, row-aligned readback.

use crate::prepare::{Batch, Frame, Geometry};
use crate::prepare::{SHADOW_SIZE, material_uniform};
use crate::reveal::Placement;
use crate::{RenderError, RenderReport, gpu_error};
use bytemuck::Zeroable;
use glam::{Mat4, Vec3};
use image::RgbaImage;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;
use vastu_mesh::Material;
use wgpu_core::binding_model::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindingResource, BufferBinding,
};
use wgpu_core::command::{
    CommandEncoder, PassChannel, RenderPass, RenderPassColorAttachment,
    RenderPassDepthStencilAttachment, ResolvedRenderPassDescriptor,
};
use wgpu_core::device::{Device, queue::Queue};
use wgpu_core::pipeline::{
    FragmentState, ProgrammableStageDescriptor, RenderPipeline, RenderPipelineDescriptor,
    ShaderModule, ShaderModuleDescriptor, ShaderModuleSource, VertexState,
};
use wgpu_core::resource::{
    Buffer, ParentDevice, SamplerDescriptor, Texture, TextureDescriptor, TextureView,
};
use wgpu_types::{
    AddressMode, BufferDescriptor, BufferUsages, COPY_BYTES_PER_ROW_ALIGNMENT, CompareFunction,
    DepthStencilState, Extent3d, FilterMode, IndexFormat, LoadOp, MapMode, MultisampleState,
    Origin3d, PollType, StoreOp, TexelCopyBufferInfo, TexelCopyBufferLayout, TexelCopyTextureInfo,
    TextureAspect, TextureDimension, TextureFormat, TextureUsages,
};

use crate::PREVIEW_WGSL as SHADER;
const SAMPLES: u32 = 4;
const COLOR: TextureFormat = TextureFormat::Rgba8UnormSrgb;
const DEPTH: TextureFormat = TextureFormat::Depth32Float;

pub(super) struct DrawScene<'a> {
    frames: Vec<Arc<Buffer>>,
    targets: Targets,
    pipelines: Pipelines,
    sky: Arc<BindGroup>,
    batches: Vec<DrawBatch<'a>>,
}

impl<'a> DrawScene<'a> {
    pub(super) fn new(
        queue: &Queue,
        scene: Geometry<'a>,
        root: &Path,
        tiles: u32,
        report: &mut RenderReport,
    ) -> Self {
        let device = queue.device();
        let frames: Vec<_> = (0..tiles)
            .map(|_| {
                upload(
                    queue,
                    BufferUsages::UNIFORM,
                    bytemuck::bytes_of(&Frame::zeroed()),
                )
            })
            .collect();
        let targets = Targets::new(device, report.width, report.height, tiles);
        let pipelines = Pipelines::new(device);
        let sky = bind(&pipelines.sky, &[buffer_binding(&frames[0])]);
        let materials: BTreeMap<_, _> = scene
            .materials
            .into_iter()
            .map(|(key, material)| {
                let resources = upload_material(queue, key, &material, root, &mut report.warnings);
                (key, resources)
            })
            .collect();
        let batches = upload_batches(
            queue,
            &pipelines,
            &targets.shadow,
            &frames,
            &materials,
            scene.batches,
            scene.cut_height,
        );
        Self {
            frames,
            targets,
            pipelines,
            sky,
            batches,
        }
    }

    pub(super) fn draw(
        &mut self,
        queue: &Queue,
        frame: Frame,
        placements: Option<&BTreeMap<&str, Vec<Placement>>>,
        report: &mut RenderReport,
    ) -> Result<RgbaImage, RenderError> {
        let mut tiles = 0;
        for (buffer, settings) in self
            .frames
            .iter()
            .zip(std::iter::once(frame).chain(frame.focused_caster()))
        {
            queue.write_buffer(buffer.clone(), 0, bytemuck::bytes_of(&settings));
            tiles += 1;
        }
        report.draw_calls = 0;
        report.triangles_drawn = 0;
        for batch in &mut self.batches {
            if let Some(placements) = placements {
                let instances = placements
                    .get(batch.name)
                    .map(Vec::as_slice)
                    .unwrap_or_default();
                batch.instance_count = instances.len() as u32;
                batch.models.clear();
                batch.models.extend_from_slice(instances);
                if !instances.is_empty() {
                    queue.write_buffer(batch.instances.clone(), 0, bytemuck::cast_slice(instances));
                }
            }
            if batch.instance_count > 0 {
                report.draw_calls += batch
                    .draws
                    .iter()
                    .map(|d| {
                        if d.transparent_center.is_some() {
                            batch.models.len()
                        } else {
                            1
                        }
                    })
                    .sum::<usize>();
                report.triangles_drawn += batch
                    .draws
                    .iter()
                    .map(|draw| draw.index_count as usize / 3)
                    .sum::<usize>()
                    * batch.instance_count as usize;
            }
        }
        let encoder = queue.device().create_command_encoder(&Default::default());
        render_shadows(
            &encoder,
            &self.targets,
            &self.pipelines,
            &self.batches,
            tiles,
        );
        render_color(
            &encoder,
            &self.targets,
            &self.pipelines,
            &self.sky,
            frame.eye.into(),
            &self.batches,
        );
        readback(queue, encoder, self.targets.output.texture())
    }
}

struct Targets {
    shadow: Arc<TextureView>,
    depth: Arc<TextureView>,
    multisampled: Arc<TextureView>,
    output: Arc<TextureView>,
}

impl Targets {
    fn new(device: &Arc<Device>, width: u32, height: u32, tiles: u32) -> Self {
        let target = |width, height, samples, format, usage| {
            let desc = texture_descriptor(
                width,
                height,
                samples,
                format,
                TextureUsages::RENDER_ATTACHMENT | usage,
            );
            device
                .create_texture(&desc)
                .create_view(&Default::default())
        };
        Self {
            shadow: target(
                SHADOW_SIZE * tiles,
                SHADOW_SIZE,
                1,
                DEPTH,
                TextureUsages::TEXTURE_BINDING,
            ),
            depth: target(width, height, SAMPLES, DEPTH, TextureUsages::empty()),
            multisampled: target(width, height, SAMPLES, COLOR, TextureUsages::empty()),
            output: target(width, height, 1, COLOR, TextureUsages::COPY_SRC),
        }
    }
}

fn texture_descriptor(
    width: u32,
    height: u32,
    sample_count: u32,
    format: TextureFormat,
    usage: TextureUsages,
) -> TextureDescriptor<'static> {
    TextureDescriptor {
        label: None,
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        sample_count,
        format,
        usage,
        dimension: TextureDimension::D2,
        mip_level_count: 1,
        view_formats: vec![],
        texture_binding_view_dimension: None,
    }
}

fn copy_info(texture: &Arc<Texture>) -> TexelCopyTextureInfo<Arc<Texture>> {
    TexelCopyTextureInfo {
        texture: texture.clone(),
        mip_level: 0,
        origin: Origin3d::ZERO,
        aspect: TextureAspect::All,
    }
}

struct Pipelines {
    shadow: Arc<RenderPipeline>,
    sky: Arc<RenderPipeline>,
    forward: Arc<RenderPipeline>,
    transparent: Arc<RenderPipeline>,
}

impl Pipelines {
    fn new(device: &Arc<Device>) -> Self {
        let desc = ShaderModuleDescriptor {
            label: Some("preview.wgsl".into()),
            runtime_checks: Default::default(),
        };
        let shader = device.create_shader_module(&desc, ShaderModuleSource::Wgsl(SHADER.into()));
        Self {
            shadow: pipeline(&shader, "light_vertex", "caster", None, false),
            sky: pipeline(&shader, "sky_vertex", "sky", Some(COLOR), false),
            forward: pipeline(&shader, "vertex", "shade", Some(COLOR), false),
            transparent: pipeline(&shader, "vertex", "shade", Some(COLOR), true),
        }
    }
}

fn pipeline(
    shader: &Arc<ShaderModule>,
    vertex: &'static str,
    fragment: &'static str,
    color: Option<TextureFormat>,
    blend: bool,
) -> Arc<RenderPipeline> {
    let stage = |entry: &'static str| ProgrammableStageDescriptor {
        module: shader.clone(),
        entry_point: Some(entry.into()),
        constants: Default::default(),
        zero_initialize_workgroup_memory: true,
    };
    let targets = match color {
        Some(format) => vec![Some(wgpu_types::ColorTargetState {
            format,
            blend: blend.then_some(wgpu_types::BlendState::ALPHA_BLENDING),
            write_mask: wgpu_types::ColorWrites::ALL,
        })],
        None => Vec::new(),
    };
    let desc = RenderPipelineDescriptor {
        label: Some(fragment.into()),
        layout: None,
        multiview_mask: None,
        cache: None,
        vertex: VertexState {
            stage: stage(vertex),
            buffers: Default::default(),
        },
        fragment: Some(FragmentState {
            stage: stage(fragment),
            targets: targets.into(),
        }),
        primitive: Default::default(),
        multisample: MultisampleState {
            count: if color.is_some() { SAMPLES } else { 1 },
            ..Default::default()
        },
        depth_stencil: Some(DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(!blend),
            depth_compare: Some(CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
    };
    shader.device().create_render_pipeline(desc.into())
}

fn bind(pipeline: &Arc<RenderPipeline>, resources: &[BindingResource]) -> Arc<BindGroup> {
    let entries: Vec<_> = (0..)
        .zip(resources.iter().cloned())
        .map(|(binding, resource)| BindGroupEntry { binding, resource })
        .collect();
    pipeline.device().create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: pipeline.get_bind_group_layout(0),
        entries: entries.into(),
    })
}

fn upload(queue: &Queue, usage: BufferUsages, contents: &[u8]) -> Arc<Buffer> {
    let buffer = queue.device().create_buffer(&BufferDescriptor {
        label: None,
        size: contents.len() as u64,
        usage: usage | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(buffer.clone(), 0, contents);
    buffer
}

fn buffer_binding(buffer: &Arc<Buffer>) -> BindingResource<'static> {
    BindingResource::Buffer(BufferBinding {
        buffer: buffer.clone(),
        offset: 0,
        size: None,
    })
}

struct MaterialResources {
    blended: bool,
    params: Arc<Buffer>,
    base: Arc<TextureView>,
    normal: Arc<TextureView>,
    roughness: Arc<TextureView>,
}

fn upload_material(
    queue: &Queue,
    key: &str,
    material: &Material,
    root: &Path,
    warnings: &mut Vec<String>,
) -> MaterialResources {
    let params = upload(
        queue,
        BufferUsages::UNIFORM,
        bytemuck::cast_slice(&[material_uniform(key, material)]),
    );
    let mut load = |file: &Option<String>, format, neutral| {
        let pixels = crate::load_map(root, file.as_deref(), warnings)
            .unwrap_or_else(|| RgbaImage::from_pixel(1, 1, image::Rgba(neutral)));
        upload_map(queue, &pixels, format)
    };
    MaterialResources {
        blended: crate::prepare::blended(key, material),
        params,
        base: load(&material.base_color_texture, COLOR, [255; 4]),
        normal: load(
            &material.normal_texture,
            TextureFormat::Rgba8Unorm,
            [128, 128, 255, 255],
        ),
        roughness: load(
            &material.roughness_texture,
            TextureFormat::Rgba8Unorm,
            [255; 4],
        ),
    }
}

fn upload_map(queue: &Queue, image: &RgbaImage, format: TextureFormat) -> Arc<TextureView> {
    let desc = texture_descriptor(
        image.width(),
        image.height(),
        1,
        format,
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
    );
    let texture = queue.device().create_texture(&desc);
    let layout = TexelCopyBufferLayout {
        bytes_per_row: Some(image.width() * 4),
        ..Default::default()
    };
    queue.write_texture(copy_info(&texture), image, &layout, &desc.size);
    texture.create_view(&Default::default())
}

struct Draw {
    transparent_center: Option<Vec3>,
    shadow: Vec<Arc<BindGroup>>,
    forward: Arc<BindGroup>,
    indices: Arc<Buffer>,
    index_count: u32,
}

struct DrawBatch<'a> {
    name: &'a str,
    instances: Arc<Buffer>,
    instance_count: u32,
    draws: Vec<Draw>,
    models: Vec<Placement>,
}

impl Draw {
    fn submit(
        &self,
        pass: &mut RenderPass,
        bindings: &Arc<BindGroup>,
        instance_count: u32,
        first: u32,
    ) {
        pass.set_bind_group(0, Some(bindings.clone()), &[]);
        pass.set_index_buffer(self.indices.clone(), IndexFormat::Uint32, 0, None);
        pass.draw_indexed(self.index_count, instance_count, 0, 0, first);
    }
}

fn upload_batches<'a>(
    queue: &Queue,
    pipelines: &Pipelines,
    shadow: &Arc<TextureView>,
    frames: &[Arc<Buffer>],
    materials: &BTreeMap<&str, MaterialResources>,
    batches: Vec<Batch<'a>>,
    cut_height: Option<f32>,
) -> Vec<DrawBatch<'a>> {
    let sampler = queue.device().create_sampler(&SamplerDescriptor {
        label: None,
        address_modes: [AddressMode::Repeat; 3],
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        mipmap_filter: Default::default(),
        lod_min_clamp: 0.0,
        lod_max_clamp: 32.0,
        compare: None,
        anisotropy_clamp: 1,
        border_color: None,
    });
    batches
        .into_iter()
        .map(|batch| {
            let vertices = upload(
                queue,
                BufferUsages::STORAGE,
                bytemuck::cast_slice(&batch.vertices),
            );
            let models: Vec<_> = batch
                .instances
                .into_iter()
                .map(|model| Placement {
                    model,
                    clip: cut_height.map_or([0.; 4], |z| [z, 1., 0., 0.]),
                })
                .collect();
            let instances = upload(queue, BufferUsages::STORAGE, bytemuck::cast_slice(&models));
            let draws = batch
                .indices
                .into_iter()
                .map(|(key, indices)| {
                    let material = &materials[key];
                    let mut resources = [
                        buffer_binding(&frames[0]),
                        buffer_binding(&vertices),
                        buffer_binding(&instances),
                        buffer_binding(&material.params),
                        BindingResource::Sampler(sampler.clone()),
                        BindingResource::TextureView(material.base.clone()),
                        BindingResource::TextureView(material.normal.clone()),
                        BindingResource::TextureView(material.roughness.clone()),
                        BindingResource::TextureView(shadow.clone()),
                    ];
                    // The caster needs bindings 0 through 5 for its alpha mask. The shadow
                    // texture itself must never be sampled while it is a depth attachment.
                    let transparent_center = material.blended.then(|| {
                        let mut min = Vec3::splat(f32::INFINITY);
                        let mut max = Vec3::splat(f32::NEG_INFINITY);
                        for &i in &indices {
                            let p = Vec3::from(batch.vertices[i as usize].position);
                            min = min.min(p);
                            max = max.max(p);
                        }
                        (min + max) * 0.5
                    });
                    let pipeline = if material.blended {
                        &pipelines.transparent
                    } else {
                        &pipelines.forward
                    };
                    let forward = bind(pipeline, &resources);
                    let shadow = frames
                        .iter()
                        .map(|frame| {
                            resources[0] = buffer_binding(frame);
                            bind(&pipelines.shadow, &resources[..6])
                        })
                        .collect();
                    Draw {
                        transparent_center,
                        shadow,
                        forward,
                        indices: upload(queue, BufferUsages::INDEX, bytemuck::cast_slice(&indices)),
                        index_count: indices.len() as u32,
                    }
                })
                .collect();
            DrawBatch {
                name: batch.name,
                instances,
                instance_count: models.len() as u32,
                draws,
                models,
            }
        })
        .collect()
}

fn depth_attachment(
    view: &Arc<TextureView>,
    store: StoreOp,
) -> RenderPassDepthStencilAttachment<Arc<TextureView>> {
    RenderPassDepthStencilAttachment {
        view: view.clone(),
        depth: PassChannel {
            load_op: Some(LoadOp::Clear(Some(0.0))),
            store_op: Some(store),
            read_only: false,
        },
        stencil: PassChannel {
            load_op: None,
            store_op: None,
            read_only: true,
        },
    }
}

fn render_shadows(
    encoder: &Arc<CommandEncoder>,
    targets: &Targets,
    pipelines: &Pipelines,
    batches: &[DrawBatch<'_>],
    tiles: usize,
) {
    let mut pass = encoder.begin_render_pass(ResolvedRenderPassDescriptor {
        label: Some("sun shadow map".into()),
        depth_stencil_attachment: Some(depth_attachment(&targets.shadow, StoreOp::Store)),
        ..Default::default()
    });
    pass.set_pipeline(pipelines.shadow.clone());
    for tile in 0..tiles {
        let size = SHADOW_SIZE as f32;
        pass.set_viewport(tile as f32 * size, 0.0, size, size, 0.0, 1.0);
        for batch in batches.iter().filter(|batch| batch.instance_count > 0) {
            for draw in &batch.draws {
                if draw.transparent_center.is_none() {
                    draw.submit(&mut pass, &draw.shadow[tile], batch.instance_count, 0);
                }
            }
        }
    }
    pass.end();
}

fn render_color(
    encoder: &Arc<CommandEncoder>,
    targets: &Targets,
    pipelines: &Pipelines,
    sky: &Arc<BindGroup>,
    eye: Vec3,
    batches: &[DrawBatch<'_>],
) {
    let color = RenderPassColorAttachment {
        view: targets.multisampled.clone(),
        resolve_target: Some(targets.output.clone()),
        depth_slice: None,
        load_op: LoadOp::default(),
        store_op: StoreOp::Discard,
    };
    let mut pass = encoder.begin_render_pass(ResolvedRenderPassDescriptor {
        label: Some("sky and forward lighting".into()),
        color_attachments: vec![Some(color)].into(),
        depth_stencil_attachment: Some(depth_attachment(&targets.depth, StoreOp::Discard)),
        ..Default::default()
    });
    pass.set_pipeline(pipelines.sky.clone());
    pass.set_bind_group(0, Some(sky.clone()), &[]);
    pass.draw(3, 1, 0, 0);
    let mut transparent = vec![];
    pass.set_pipeline(pipelines.forward.clone());
    for batch in batches.iter().filter(|batch| batch.instance_count > 0) {
        for draw in &batch.draws {
            if let Some(center) = draw.transparent_center {
                for (index, placement) in batch.models.iter().enumerate() {
                    let world = Mat4::from_cols_array_2d(&placement.model).transform_point3(center);
                    transparent.push((world.distance_squared(eye), draw, index as u32));
                }
            } else {
                draw.submit(&mut pass, &draw.forward, batch.instance_count, 0);
            }
        }
    }
    transparent.sort_by(|a, b| b.0.total_cmp(&a.0));
    pass.set_pipeline(pipelines.transparent.clone());
    for (_, draw, index) in transparent {
        draw.submit(&mut pass, &draw.forward, 1, index);
    }
    pass.end();
}

fn readback(
    queue: &Queue,
    encoder: Arc<CommandEncoder>,
    output: &Arc<Texture>,
) -> Result<RgbaImage, RenderError> {
    let extent = output.descriptor().size;
    let row_bytes = extent.width * 4;
    let stride = row_bytes.next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = queue.device().create_buffer(&BufferDescriptor {
        label: Some("preview readback".into()),
        size: u64::from(stride) * u64::from(extent.height),
        usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let destination = TexelCopyBufferInfo {
        buffer: buffer.clone(),
        layout: TexelCopyBufferLayout {
            bytes_per_row: Some(stride),
            ..Default::default()
        },
    };
    encoder.copy_texture_to_buffer(&copy_info(output), &destination, &extent);
    queue.submit(&[encoder.finish(&Default::default())]);
    buffer.map_async(MapMode::Read, 0, None, None);
    queue
        .device()
        .poll(PollType::wait_indefinitely())
        .map_err(gpu_error)?;
    let data = buffer.get_mapped_range(0, None).map_err(gpu_error)?;
    let mut image = RgbaImage::new(extent.width, extent.height);
    let rows = data.read_slice().chunks_exact(stride as usize);
    for (dest, src) in image.chunks_exact_mut(row_bytes as usize).zip(rows) {
        dest.copy_from_slice(&src[..dest.len()]);
    }
    Ok(image)
}

#[test]
fn validate_shader() {
    use wgpu_core::naga::{front::wgsl, valid::*};
    let shader = wgsl::parse_str(SHADER).unwrap();
    Validator::new(ValidationFlags::all(), Capabilities::empty())
        .validate(&shader)
        .unwrap();
}

#[cfg(target_vendor = "apple")]
#[test]
fn translate_all_entry_points_to_metal() {
    use wgpu_core::naga::{back::msl, front::wgsl, valid::*};
    let shader = wgsl::parse_str(SHADER).unwrap();
    let info = Validator::new(ValidationFlags::all(), msl::supported_capabilities())
        .validate(&shader)
        .unwrap();
    let options = msl::Options {
        lang_version: (2, 4),
        ..Default::default()
    };
    let (_, translated) = msl::write_string(&shader, &info, &options, &Default::default()).unwrap();
    assert_eq!(translated.entry_point_names.len(), 6);
    for entry in translated.entry_point_names {
        entry.unwrap();
    }
}
