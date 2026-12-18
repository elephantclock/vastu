use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use glam::Vec3;
use vastu_mesh::{Aabb, Camera, Material};
use vastu_render::{PREVIEW_WGSL, prepare};
use vastu_viewer::{Changes, Frustum, ViewerScene, placed_bounds};
use web_sys::HtmlCanvasElement;
use wgpu::{util::DeviceExt, *};

type Matrix = [[f32; 4]; 4];
type Result<T> = std::result::Result<T, String>;

const SHADOW_SIZE: u32 = 2048;
const VERTEX: [VertexAttribute; 2] = vertex_attr_array![0 => Float32x4, 1 => Float32x4];
const INSTANCE: [VertexAttribute; 4] =
    vertex_attr_array![2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4];
const INPUT: [Option<VertexBufferLayout<'static>>; 2] = [
    Some(VertexBufferLayout {
        array_stride: 32,
        step_mode: VertexStepMode::Vertex,
        attributes: &VERTEX,
    }),
    Some(VertexBufferLayout {
        array_stride: 64,
        step_mode: VertexStepMode::Instance,
        attributes: &INSTANCE,
    }),
];

fn fail(error: impl std::fmt::Display) -> String {
    format!(
        "E-VIEW-GPU at browser renderer: {error}. Check browser GPU support or try a smaller scene."
    )
}

pub(crate) struct Gpu {
    canvas: HtmlCanvasElement,
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    device: Device,
    queue: Queue,
    sky: RenderPipeline,
    forward: RenderPipeline,
    caster: Option<RenderPipeline>,
    shadow: Option<TextureView>,
    shadow_dirty: bool,
    depth_format: TextureFormat,
    depth: TextureView,
    sampler: Sampler,
    frame: Buffer,
    sky_bindings: BindGroup,
    materials: BTreeMap<String, GpuMaterial>,
    meshes: BTreeMap<String, GpuMesh>,
    fallback: GpuMaterial,
    white: TextureView,
    srgb_white: TextureView,
    flat_normal: TextureView,
    maps: BTreeMap<(String, bool), TextureView>,
    bounds: Aabb,
    webgpu: bool,
    device_lost: Arc<AtomicBool>,
    last_view: Option<Matrix>,
}

struct GpuMaterial {
    forward: BindGroup,
    caster: Option<BindGroup>,
}

struct Primitive {
    material: String,
    indices: Buffer,
    count: u32,
}

struct GpuMesh {
    vertices: Buffer,
    primitives: Vec<Primitive>,
    local: Aabb,
    placements: Option<Placements>,
}

struct Placements {
    all: Option<Buffer>,
    visible: Buffer,
    instances: Vec<InstanceBounds>,
    scratch: Vec<Matrix>,
}

struct InstanceBounds {
    model: Matrix,
    mid: Vec3,
    radius: Vec3,
}

impl Gpu {
    pub(crate) async fn new(canvas: HtmlCanvasElement, webgpu: bool) -> Result<Self> {
        let mut desc = InstanceDescriptor::new_without_display_handle();
        desc.backends = if webgpu {
            Backends::BROWSER_WEBGPU
        } else {
            Backends::GL
        };
        let instance = Instance::new(desc);
        let surface = instance
            .create_surface(SurfaceTarget::Canvas(canvas.clone()))
            .map_err(fail)?;
        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                power_preference: PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(fail)?;
        let limits = (if webgpu {
            Limits::default()
        } else {
            Limits::downlevel_webgl2_defaults()
        })
        .using_resolution(adapter.limits());
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor {
                label: Some("Vastu viewer"),
                required_limits: limits,
                ..Default::default()
            })
            .await
            .map_err(fail)?;
        device.on_uncaptured_error(Arc::new(|error| crate::report(&fail(error))));
        let device_lost = Arc::new(AtomicBool::new(false));
        let lost = device_lost.clone();
        device.set_device_lost_callback(move |_, _| lost.store(true, Ordering::Relaxed));
        let scope = device.push_error_scope(ErrorFilter::Validation);
        let mut config = surface
            .get_default_config(&adapter, 1, 1)
            .ok_or_else(|| fail("adapter has no compatible canvas format"))?;
        let formats = surface.get_capabilities(&adapter).formats;
        if let Some(srgb) = formats.into_iter().find(TextureFormat::has_srgb_suffix) {
            config.format = srgb;
        }
        let depth_format = if webgpu {
            TextureFormat::Depth32Float
        } else {
            TextureFormat::Depth24Plus
        };
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Vastu preview shader"),
            source: ShaderSource::Wgsl(
                format!("{PREVIEW_WGSL}\n{}", include_str!("browser.wgsl")).into(),
            ),
        });
        let srgb = config.format.has_srgb_suffix();
        let sky = pipeline(
            &device,
            &shader,
            "sky_vertex",
            if srgb { "sky" } else { "sky_srgb" },
            Some(config.format),
            depth_format,
            false,
        );
        let fragment = match (webgpu, srgb) {
            (true, true) => "shade",
            (true, false) => "shade_srgb",
            (false, true) => "unshadowed",
            (false, false) => "unshadowed_srgb",
        };
        let forward = pipeline(
            &device,
            &shader,
            "browser_vertex",
            fragment,
            Some(config.format),
            depth_format,
            true,
        );
        let caster = webgpu.then(|| {
            pipeline(
                &device,
                &shader,
                "browser_light",
                "caster",
                None,
                depth_format,
                true,
            )
        });
        let shadow =
            webgpu.then(|| depth_target(&device, SHADOW_SIZE, SHADOW_SIZE, depth_format, true));
        let frame = device.create_buffer(&BufferDescriptor {
            label: Some("frame uniforms"),
            size: size_of::<prepare::Frame>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&SamplerDescriptor {
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::Repeat,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..Default::default()
        });
        let sky_bindings = bind(&device, &sky, &[entry(0, frame.as_entire_binding())]);
        let white = upload_texture(&device, &queue, 1, 1, &[255; 4], false);
        let srgb_white = upload_texture(&device, &queue, 1, 1, &[255; 4], true);
        let flat_normal = upload_texture(&device, &queue, 1, 1, &[128, 128, 255, 255], false);
        let fallback = material_bindings(
            &device,
            &forward,
            caster.as_ref(),
            Maps {
                base: &srgb_white,
                normal: &flat_normal,
                roughness: &white,
                shadow: shadow.as_ref(),
            },
            &frame,
            &sampler,
            &Material::default(),
        );
        let depth = depth_target(&device, 1, 1, depth_format, false);
        let mut gpu = Self {
            canvas,
            surface,
            config,
            device,
            queue,
            sky,
            forward,
            caster,
            shadow,
            shadow_dirty: true,
            depth_format,
            depth,
            sampler,
            frame,
            sky_bindings,
            materials: BTreeMap::new(),
            meshes: BTreeMap::new(),
            fallback,
            white,
            srgb_white,
            flat_normal,
            maps: BTreeMap::new(),
            bounds: Aabb::EMPTY,
            webgpu,
            device_lost,
            last_view: None,
        };
        gpu.resize(true);
        if let Some(error) = scope.pop().await {
            return Err(fail(error));
        }
        Ok(gpu)
    }

    pub(crate) fn is_webgpu(&self) -> bool {
        self.webgpu
    }

    pub(crate) fn backend(&self) -> &'static str {
        if self.webgpu { "WebGPU" } else { "WebGL2" }
    }

    fn resize(&mut self, force: bool) {
        let pixel_ratio = if self.webgpu {
            web_sys::window().map_or(1., |w| w.device_pixel_ratio())
        } else {
            1.
        };
        let max = f64::from(self.device.limits().max_texture_dimension_2d);
        let width = f64::from(self.canvas.client_width().max(1)) * pixel_ratio;
        let height = f64::from(self.canvas.client_height().max(1)) * pixel_ratio;
        let scale = (max / width.max(height)).min(1.);
        let (width, height) = (
            (width * scale).round().max(1.) as u32,
            (height * scale).round().max(1.) as u32,
        );
        if force || width != self.config.width || height != self.config.height {
            self.canvas.set_width(width);
            self.canvas.set_height(height);
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
            self.depth = depth_target(&self.device, width, height, self.depth_format, false);
        }
    }

    pub(crate) fn sync(&mut self, world: &ViewerScene, patch: Option<&Changes>) -> Result<()> {
        if let Some(patch) = patch {
            self.maps
                .retain(|(key, _), _| !patch.textures.contains(key));
        }
        self.materials
            .retain(|key, _| world.scene.materials.contains_key(key));
        for (key, mat) in &world.scene.materials {
            let changed = patch.is_none_or(|p| {
                p.materials.contains(key)
                    || [
                        &mat.base_color_texture,
                        &mat.normal_texture,
                        &mat.roughness_texture,
                    ]
                    .into_iter()
                    .flatten()
                    .any(|key| p.textures.contains(key))
            });
            if changed {
                let base = self
                    .map(world, &mat.base_color_texture, true)?
                    .unwrap_or_else(|| self.srgb_white.clone());
                let normal = self
                    .map(world, &mat.normal_texture, false)?
                    .unwrap_or_else(|| self.flat_normal.clone());
                let roughness = self
                    .map(world, &mat.roughness_texture, false)?
                    .unwrap_or_else(|| self.white.clone());
                let gpu_mat = material_bindings(
                    &self.device,
                    &self.forward,
                    self.caster.as_ref(),
                    Maps {
                        base: &base,
                        normal: &normal,
                        roughness: &roughness,
                        shadow: self.shadow.as_ref(),
                    },
                    &self.frame,
                    &self.sampler,
                    mat,
                );
                self.materials.insert(key.clone(), gpu_mat);
            }
        }
        self.meshes
            .retain(|key, _| world.scene.meshes.contains_key(key));
        let placement_changed = patch.is_none_or(|p| !p.meshes.is_empty() || !p.nodes.is_empty());
        if placement_changed {
            let mut instances: BTreeMap<&str, Vec<Matrix>> = BTreeMap::new();
            for node in &world.scene.nodes {
                let group = instances.entry(&node.mesh).or_default();
                for transform in &node.instances {
                    group.push(
                        prepare::instance_matrix(&node.id, transform).map_err(|e| e.to_string())?,
                    );
                }
            }
            self.meshes
                .retain(|key, _| instances.contains_key(key.as_str()));
            for (key, models) in instances {
                if !self.meshes.contains_key(key) || patch.is_some_and(|p| p.meshes.contains(key)) {
                    let mesh = &world.scene.meshes[key];
                    let vertices = prepare::pack_vertices(key, mesh).map_err(|e| e.to_string())?;
                    let indices = prepare::group_triangles(key, mesh, &vertices)
                        .map_err(|e| e.to_string())?;
                    let vertices = upload(&self.device, BufferUsages::VERTEX, &vertices)?;
                    let primitives = indices
                        .into_iter()
                        .map(|(material, indices)| {
                            Ok(Primitive {
                                material: material.into(),
                                count: u32::try_from(indices.len()).map_err(fail)?,
                                indices: upload(&self.device, BufferUsages::INDEX, &indices)?,
                            })
                        })
                        .collect::<Result<Vec<_>>>()?;
                    self.meshes.insert(
                        key.into(),
                        GpuMesh {
                            vertices,
                            primitives,
                            local: mesh.bounds(),
                            placements: None,
                        },
                    );
                }
                let mesh = self.meshes.get_mut(key).unwrap();
                mesh.placements = Some(Placements::new(
                    &self.device,
                    self.webgpu,
                    mesh.local,
                    models,
                )?);
            }
            self.bounds = world.scene.bounds();
            self.last_view = None;
        }
        if self.bounds.is_empty() {
            self.bounds = Aabb {
                min: [-1.; 3],
                max: [1.; 3],
            };
        }
        self.shadow_dirty = true;
        Ok(())
    }

    fn map(
        &mut self,
        world: &ViewerScene,
        key: &Option<String>,
        srgb: bool,
    ) -> Result<Option<TextureView>> {
        let Some(key) = key else {
            return Ok(None);
        };
        let cache_key = (key.clone(), srgb);
        if let Some(texture) = self.maps.get(&cache_key) {
            return Ok(Some(texture.clone()));
        }
        let image =
            image::load_from_memory_with_format(&world.textures[key], image::ImageFormat::Png)
                .map_err(fail)?
                .into_rgba8();
        let max = self.device.limits().max_texture_dimension_2d;
        let image = if image.width().max(image.height()) > max {
            let scale = f64::from(max) / f64::from(image.width().max(image.height()));
            image::imageops::resize(
                &image,
                (f64::from(image.width()) * scale).round().max(1.) as u32,
                (f64::from(image.height()) * scale).round().max(1.) as u32,
                image::imageops::FilterType::Triangle,
            )
        } else {
            image
        };
        let texture = upload_texture(
            &self.device,
            &self.queue,
            image.width(),
            image.height(),
            &image,
            srgb,
        );
        self.maps.insert(cache_key, texture.clone());
        Ok(Some(texture))
    }

    pub(crate) fn draw(&mut self, scene: &ViewerScene, camera: &Camera) -> Result<()> {
        if self.device_lost.load(Ordering::Relaxed) {
            return Err(fail("graphics device was lost"));
        }
        self.resize(false);
        let aspect = f64::from(self.config.width) / f64::from(self.config.height);
        let frame = prepare::frame(&scene.scene.look, self.bounds, camera, aspect)
            .map_err(|e| e.to_string())?;
        self.queue
            .write_buffer(&self.frame, 0, bytemuck::bytes_of(&frame));
        if self.last_view != Some(frame.view_projection) {
            let frustum = Frustum::from_view_projection(frame.view_projection);
            for mesh in self.meshes.values_mut() {
                let placements = mesh.placements.as_mut().unwrap();
                placements.cull(&self.queue, &frustum);
            }
            self.last_view = Some(frame.view_projection);
        }
        let surface = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(surface)
            | CurrentSurfaceTexture::Suboptimal(surface) => surface,
            CurrentSurfaceTexture::Outdated => {
                self.resize(true);
                return Ok(());
            }
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => return Ok(()),
            other => return Err(fail(format!("canvas texture {other:?}"))),
        };
        let color = surface
            .texture
            .create_view(&TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor::default());
        if self.shadow_dirty
            && let (Some(shadow), Some(pipeline)) = (&self.shadow, &self.caster)
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("sun shadow map"),
                depth_stencil_attachment: Some(depth_attachment(shadow, StoreOp::Store)),
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            self.draw_meshes(&mut pass, true);
        }
        self.shadow_dirty = false;
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("sky and forward lighting"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::BLACK),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(depth_attachment(&self.depth, StoreOp::Discard)),
                ..Default::default()
            });
            pass.set_pipeline(&self.sky);
            pass.set_bind_group(0, &self.sky_bindings, &[]);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.forward);
            self.draw_meshes(&mut pass, false);
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(surface);
        Ok(())
    }

    fn draw_meshes(&self, pass: &mut RenderPass<'_>, shadow: bool) {
        for mesh in self.meshes.values() {
            let placements = mesh.placements.as_ref().unwrap();
            let (buffer, count) = if shadow {
                (placements.all.as_ref().unwrap(), placements.instances.len())
            } else {
                (&placements.visible, placements.scratch.len())
            };
            if count == 0 {
                continue;
            }
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_vertex_buffer(1, buffer.slice(..));
            for draw in &mesh.primitives {
                let material = self.materials.get(&draw.material).unwrap_or(&self.fallback);
                let bindings = if shadow {
                    material.caster.as_ref().unwrap()
                } else {
                    &material.forward
                };
                pass.set_bind_group(0, bindings, &[]);
                pass.set_index_buffer(draw.indices.slice(..), IndexFormat::Uint32);
                pass.draw_indexed(0..draw.count, 0, 0..count as u32);
            }
        }
    }
}

impl Placements {
    fn new(device: &Device, shadows: bool, local: Aabb, models: Vec<Matrix>) -> Result<Self> {
        let len = models.len();
        let size = (len as u64) * size_of::<Matrix>() as u64;
        if size > device.limits().max_buffer_size || len > u32::MAX as usize {
            return Err(fail("instance buffer exceeds adapter limits"));
        }
        let visible = device.create_buffer(&BufferDescriptor {
            label: Some("visible placements"),
            size,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let all = if shadows {
            Some(upload(device, BufferUsages::VERTEX, &models)?)
        } else {
            None
        };
        let instances = models
            .into_iter()
            .map(|model| {
                let (mid, radius) = placed_bounds(local, model);
                InstanceBounds { model, mid, radius }
            })
            .collect();
        Ok(Self {
            all,
            visible,
            instances,
            scratch: Vec::with_capacity(len),
        })
    }

    fn cull(&mut self, queue: &Queue, frustum: &Frustum) {
        self.scratch.clear();
        for instance in &self.instances {
            if frustum.intersects(instance.mid, instance.radius) {
                self.scratch.push(instance.model);
            }
        }
        if !self.scratch.is_empty() {
            queue.write_buffer(&self.visible, 0, bytemuck::cast_slice(&self.scratch));
        }
    }
}

fn upload<T: bytemuck::Pod>(device: &Device, usage: BufferUsages, data: &[T]) -> Result<Buffer> {
    let bytes = bytemuck::cast_slice(data);
    if bytes.len() as u64 > device.limits().max_buffer_size {
        return Err(fail("geometry buffer exceeds adapter limits"));
    }
    Ok(device.create_buffer_init(&util::BufferInitDescriptor {
        label: None,
        contents: bytes,
        usage,
    }))
}

fn pipeline(
    device: &Device,
    shader: &ShaderModule,
    vertex: &str,
    fragment: &str,
    color: Option<TextureFormat>,
    depth: TextureFormat,
    geometry: bool,
) -> RenderPipeline {
    let targets = [color.map(Into::into)];
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some(fragment),
        layout: None,
        vertex: VertexState {
            module: shader,
            entry_point: Some(vertex),
            compilation_options: Default::default(),
            buffers: if geometry { &INPUT } else { &[] },
        },
        fragment: Some(FragmentState {
            module: shader,
            entry_point: Some(fragment),
            compilation_options: Default::default(),
            targets: if color.is_some() { &targets } else { &[] },
        }),
        primitive: PrimitiveState::default(),
        depth_stencil: Some(DepthStencilState {
            format: depth,
            depth_write_enabled: Some(geometry),
            depth_compare: Some(CompareFunction::GreaterEqual),
            stencil: StencilState::default(),
            bias: DepthBiasState::default(),
        }),
        multisample: MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn depth_target(
    device: &Device,
    width: u32,
    height: u32,
    format: TextureFormat,
    sampled: bool,
) -> TextureView {
    texture(
        device,
        width,
        height,
        format,
        TextureUsages::RENDER_ATTACHMENT
            | if sampled {
                TextureUsages::TEXTURE_BINDING
            } else {
                TextureUsages::empty()
            },
    )
    .create_view(&TextureViewDescriptor::default())
}

fn depth_attachment(view: &TextureView, store: StoreOp) -> RenderPassDepthStencilAttachment<'_> {
    RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(Operations {
            load: LoadOp::Clear(0.),
            store,
        }),
        stencil_ops: None,
    }
}

fn texture(
    device: &Device,
    width: u32,
    height: u32,
    format: TextureFormat,
    usage: TextureUsages,
) -> Texture {
    device.create_texture(&TextureDescriptor {
        label: None,
        size: Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn upload_texture(
    device: &Device,
    queue: &Queue,
    width: u32,
    height: u32,
    data: &[u8],
    srgb: bool,
) -> TextureView {
    let format = if srgb {
        TextureFormat::Rgba8UnormSrgb
    } else {
        TextureFormat::Rgba8Unorm
    };
    let texture = texture(
        device,
        width,
        height,
        format,
        TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
    );
    queue.write_texture(
        texture.as_image_copy(),
        data,
        TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * 4),
            rows_per_image: Some(height),
        },
        texture.size(),
    );
    texture.create_view(&TextureViewDescriptor::default())
}

fn entry(binding: u32, resource: BindingResource<'_>) -> BindGroupEntry<'_> {
    BindGroupEntry { binding, resource }
}

fn bind(device: &Device, pipeline: &RenderPipeline, entries: &[BindGroupEntry<'_>]) -> BindGroup {
    device.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries,
    })
}

struct Maps<'a> {
    base: &'a TextureView,
    normal: &'a TextureView,
    roughness: &'a TextureView,
    shadow: Option<&'a TextureView>,
}

fn material_bindings(
    device: &Device,
    forward: &RenderPipeline,
    caster: Option<&RenderPipeline>,
    maps: Maps<'_>,
    frame: &Buffer,
    sampler: &Sampler,
    material: &Material,
) -> GpuMaterial {
    let factors = [
        material.metallic,
        material.roughness,
        material.alpha_cutoff.unwrap_or(0.),
        f32::from(material.double_sided),
    ];
    let params = device.create_buffer_init(&util::BufferInitDescriptor {
        label: Some("material factors"),
        contents: bytemuck::cast_slice(&[material.base_color, factors]),
        usage: BufferUsages::UNIFORM,
    });
    let mut entries = vec![
        entry(0, frame.as_entire_binding()),
        entry(3, params.as_entire_binding()),
        entry(4, BindingResource::Sampler(sampler)),
        entry(5, BindingResource::TextureView(maps.base)),
        entry(6, BindingResource::TextureView(maps.normal)),
        entry(7, BindingResource::TextureView(maps.roughness)),
    ];
    if let Some(shadow) = maps.shadow {
        entries.push(entry(8, BindingResource::TextureView(shadow)));
    }
    GpuMaterial {
        forward: bind(device, forward, &entries),
        caster: caster.map(|pipeline| bind(device, pipeline, &entries[..4])),
    }
}
