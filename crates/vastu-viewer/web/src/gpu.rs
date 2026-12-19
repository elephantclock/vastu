use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use glam::Vec3;
use vastu_mesh::{Aabb, Camera, Look, Material};
use vastu_render::{
    prepare::{self, Horizon, InteriorProbe, SHADOW_SIZE},
    reveal::{Placement, Presentation},
};
use vastu_viewer::{Changes, Frustum, ViewerScene, placed_bounds};
use web_sys::HtmlCanvasElement;
use wgpu::{util::DeviceExt, *};

use crate::{
    materials::{embedded_map, generated_maps},
    shader,
    shadow_cache::{ShadowCache, ShadowUpdate},
};

type Matrix = [[f32; 4]; 4];
type Result<T> = std::result::Result<T, String>;

const VERTEX: [VertexAttribute; 2] = vertex_attr_array![0 => Float32x4, 1 => Float32x4];
const INSTANCE: [VertexAttribute; 5] = vertex_attr_array![2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4];
const INPUT: [Option<VertexBufferLayout<'static>>; 2] = [
    Some(VertexBufferLayout {
        array_stride: 32,
        step_mode: VertexStepMode::Vertex,
        attributes: &VERTEX,
    }),
    Some(VertexBufferLayout {
        array_stride: size_of::<Placement>() as u64,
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
    shadows: Option<Shadows>,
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
    horizon: Horizon,
    webgpu: bool,
    device_lost: Arc<AtomicBool>,
    last_view: Option<Matrix>,
    probe: InteriorProbe,
    probe_cache: Option<([f64; 3], [f32; 4])>,
}

struct GpuMaterial {
    forward: BindGroup,
    casters: Option<[BindGroup; 2]>,
}

struct Shadows {
    atlas: TextureView,
    caster: RenderPipeline,
    clear_tile: RenderPipeline,
    focused_frame: Buffer,
    cache: ShadowCache,
}

#[derive(Clone, Copy)]
enum ShadowTile {
    Coarse,
    Focused,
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
    scratch: Vec<Placement>,
}

struct InstanceBounds {
    placement: Placement,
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
            source: ShaderSource::Wgsl(shader::source().into()),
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
        let shadows = webgpu.then(|| Shadows::new(&device, &shader, depth_format));
        let frame = frame_buffer(&device, "frame uniforms");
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
            shadows.as_ref(),
            Maps {
                base: &srgb_white,
                normal: &flat_normal,
                roughness: &white,
            },
            &frame,
            &sampler,
            prepare::material_uniform("", &Material::default()),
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
            shadows,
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
            horizon: Horizon::default(),
            webgpu,
            device_lost,
            last_view: None,
            probe: InteriorProbe::default(),
            probe_cache: None,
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
        self.meshes
            .retain(|key, _| world.scene.meshes.contains_key(key));
        let placement_changed = patch.is_none_or(|p| !p.meshes.is_empty() || !p.nodes.is_empty());
        if placement_changed {
            let mut instances: BTreeMap<&str, Vec<Placement>> = BTreeMap::new();
            for node in &world.scene.nodes {
                let group = instances.entry(&node.mesh).or_default();
                for transform in &node.instances {
                    group.push(
                        prepare::instance_matrix(&node.id, transform)
                            .map_err(|e| e.to_string())?
                            .into(),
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
                    self.shadows.is_some(),
                    mesh.local,
                    models,
                )?);
            }
            self.bounds = world.scene.bounds();
            self.horizon = Horizon::from_scene(&world.scene).map_err(|e| e.to_string())?;
            self.probe = InteriorProbe::new(&world.scene);
            self.probe_cache = None;
            self.last_view = None;
        }
        if self.bounds.is_empty() {
            self.bounds = Aabb {
                min: [-1.; 3],
                max: [1.; 3],
            };
        }
        self.sync_materials(world, patch)?;
        if let Some(shadows) = &mut self.shadows {
            shadows.cache.dirty = true;
        }
        Ok(())
    }

    fn sync_materials(&mut self, world: &ViewerScene, patch: Option<&Changes>) -> Result<()> {
        if let Some(patch) = patch {
            self.maps
                .retain(|(path, _), _| !patch.textures.contains(path));
        } else {
            self.maps.clear();
        }
        let used: BTreeSet<_> = self
            .meshes
            .values()
            .flat_map(|mesh| mesh.primitives.iter().map(|draw| draw.material.clone()))
            .collect();
        self.materials.retain(|key, _| used.contains(key.as_str()));
        let library = vastu_material::library();
        for (key, mat) in &world.scene.materials {
            if !used.contains(key.as_str()) {
                continue;
            }
            let changed = !self.materials.contains_key(key)
                || patch.is_none_or(|p| {
                    p.materials.contains(key)
                        || [
                            &mat.base_color_texture,
                            &mat.normal_texture,
                            &mat.roughness_texture,
                        ]
                        .into_iter()
                        .flatten()
                        .any(|path| p.textures.contains(path))
                });
            if !changed {
                continue;
            }
            let mut material = mat.clone();
            let [base, normal, roughness] =
                generated_maps(key, &mut material, library.get(key)).map_err(|e| e.to_string())?;
            let base = self
                .map(world, mat.base_color_texture.as_deref(), base, true)?
                .unwrap_or_else(|| self.srgb_white.clone());
            let normal = self
                .map(world, mat.normal_texture.as_deref(), normal, false)?
                .unwrap_or_else(|| self.flat_normal.clone());
            let roughness = self
                .map(world, mat.roughness_texture.as_deref(), roughness, false)?
                .unwrap_or_else(|| self.white.clone());
            let gpu_mat = material_bindings(
                &self.device,
                &self.forward,
                self.shadows.as_ref(),
                Maps {
                    base: &base,
                    normal: &normal,
                    roughness: &roughness,
                },
                &self.frame,
                &self.sampler,
                prepare::material_uniform(key, &material),
            );
            self.materials.insert(key.clone(), gpu_mat);
        }
        Ok(())
    }

    fn map(
        &mut self,
        world: &ViewerScene,
        path: Option<&str>,
        generated: Option<image::RgbaImage>,
        srgb: bool,
    ) -> Result<Option<TextureView>> {
        let Some(path) = path else {
            return Ok(generated.map(|image| self.upload_map(image, srgb)));
        };
        let cache_key = (path.to_owned(), srgb);
        if let Some(texture) = self.maps.get(&cache_key) {
            return Ok(Some(texture.clone()));
        }
        let image = embedded_map(world, path).map_err(|e| e.to_string())?;
        let texture = self.upload_map(image, srgb);
        self.maps.insert(cache_key, texture.clone());
        Ok(Some(texture))
    }

    fn upload_map(&self, image: image::RgbaImage, srgb: bool) -> TextureView {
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
        upload_texture(
            &self.device,
            &self.queue,
            image.width(),
            image.height(),
            &image,
            srgb,
        )
    }

    pub(crate) fn replay_placements(&mut self, groups: &BTreeMap<&str, Vec<Placement>>) {
        for (key, mesh) in &mut self.meshes {
            let models = groups
                .get(key.as_str())
                .map(Vec::as_slice)
                .unwrap_or_default();
            mesh.placements
                .as_mut()
                .unwrap()
                .replace(&self.queue, mesh.local, models);
        }
        self.last_view = None;
        if let Some(shadows) = &mut self.shadows {
            shadows.cache.dirty = true;
        }
    }

    pub(crate) fn draw(&mut self, scene: &ViewerScene, camera: &Camera) -> Result<()> {
        self.draw_view(
            &scene.scene.look,
            camera,
            scene.scene.cameras.contains(camera),
            None,
        )
    }

    pub(crate) fn draw_replay(&mut self, frame: &Presentation) -> Result<()> {
        self.draw_view(&frame.look, &frame.camera, true, Some(frame))
    }

    fn draw_view(
        &mut self,
        look: &Look,
        camera: &Camera,
        exact: bool,
        replay: Option<&Presentation>,
    ) -> Result<()> {
        if self.device_lost.load(Ordering::Relaxed) {
            return Err(fail("graphics device was lost"));
        }
        self.resize(false);
        let aspect = f64::from(self.config.width) / f64::from(self.config.height);
        let bounds = replay
            .and_then(|frame| frame.scene_bounds)
            .unwrap_or(self.bounds);
        let mut frame = prepare::frame(look, bounds, camera, aspect).map_err(|e| e.to_string())?;
        if let Some(replay) = replay {
            frame.set_replay_horizon(self.horizon, replay);
        } else {
            frame.set_horizon(self.horizon);
        }
        // Interior lighting as in `vastu preview`; re-probed only after the eye moves 0.25 m.
        let eye = camera.position;
        let interior = match self.probe_cache {
            Some((at, value))
                if (glam::DVec3::from(at) - glam::DVec3::from(eye)).length() < 0.25 =>
            {
                value
            }
            _ => {
                let value = self.probe.probe(eye);
                self.probe_cache = Some((eye, value));
                value
            }
        };
        frame.set_interior_value(interior);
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
        if let Some(shadows) = &mut self.shadows {
            let ideal = frame.shadow_focus(bounds, camera);
            // A camera jump ends at the exact crop used by `vastu preview`.
            let exact = ideal != shadows.cache.focus && exact;
            let update = shadows.cache.update(ideal, exact);
            frame.set_shadow_focus(shadows.cache.focus);
            if update != ShadowUpdate::Reuse {
                self.render_shadows(&mut encoder, &frame, update);
            }
        }
        self.queue
            .write_buffer(&self.frame, 0, bytemuck::bytes_of(&frame));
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
                depth_stencil_attachment: Some(depth_attachment(
                    &self.depth,
                    LoadOp::Clear(0.0),
                    StoreOp::Discard,
                )),
                ..Default::default()
            });
            pass.set_pipeline(&self.forward);
            self.draw_meshes(&mut pass, None);
            // Sky sits at reverse-Z zero, so opaque geometry can reject it early.
            pass.set_pipeline(&self.sky);
            pass.set_bind_group(0, &self.sky_bindings, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(surface);
        Ok(())
    }

    fn render_shadows(
        &self,
        encoder: &mut CommandEncoder,
        frame: &prepare::Frame,
        update: ShadowUpdate,
    ) {
        let shadows = self.shadows.as_ref().unwrap();
        let rebuild = update == ShadowUpdate::Rebuild;
        let load = if rebuild {
            LoadOp::Clear(0.0)
        } else {
            LoadOp::Load
        };
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("sun shadow atlas"),
            depth_stencil_attachment: Some(depth_attachment(&shadows.atlas, load, StoreOp::Store)),
            ..Default::default()
        });
        let size = SHADOW_SIZE as f32;
        if rebuild {
            pass.set_viewport(0.0, 0.0, size, size, 0.0, 1.0);
            pass.set_pipeline(&shadows.caster);
            self.draw_meshes(&mut pass, Some(ShadowTile::Coarse));
        }
        if let Some(focused) = frame.focused_caster() {
            self.queue
                .write_buffer(&shadows.focused_frame, 0, bytemuck::bytes_of(&focused));
            pass.set_viewport(size, 0.0, size, size, 0.0, 1.0);
            pass.set_scissor_rect(SHADOW_SIZE, 0, SHADOW_SIZE, SHADOW_SIZE);
            if !rebuild {
                pass.set_pipeline(&shadows.clear_tile);
                pass.draw(0..3, 0..1);
            }
            pass.set_pipeline(&shadows.caster);
            self.draw_meshes(&mut pass, Some(ShadowTile::Focused));
        }
    }

    fn draw_meshes(&self, pass: &mut RenderPass<'_>, shadow: Option<ShadowTile>) {
        for mesh in self.meshes.values() {
            let placements = mesh.placements.as_ref().unwrap();
            let (buffer, count) = if shadow.is_some() {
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
                let bindings = if let Some(tile) = shadow {
                    &material.casters.as_ref().unwrap()[tile as usize]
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

impl Shadows {
    fn new(device: &Device, shader: &ShaderModule, format: TextureFormat) -> Self {
        let caster = pipeline(
            device,
            shader,
            "browser_light",
            "caster",
            None,
            format,
            true,
        );
        let clear_tile = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("clear focused shadow tile"),
            layout: None,
            vertex: VertexState {
                module: shader,
                entry_point: Some("clear_shadow_tile"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: None,
            primitive: PrimitiveState::default(),
            depth_stencil: Some(DepthStencilState {
                format,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::Always),
                stencil: StencilState::default(),
                bias: DepthBiasState::default(),
            }),
            multisample: MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Self {
            atlas: depth_target(device, SHADOW_SIZE * 2, SHADOW_SIZE, format, true),
            caster,
            clear_tile,
            focused_frame: frame_buffer(device, "focused shadow uniforms"),
            cache: ShadowCache {
                dirty: true,
                ..ShadowCache::default()
            },
        }
    }
}

fn frame_buffer(device: &Device, label: &str) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some(label),
        size: size_of::<prepare::Frame>() as u64,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl Placements {
    fn new(device: &Device, shadows: bool, local: Aabb, models: Vec<Placement>) -> Result<Self> {
        let len = models.len();
        let size = (len as u64) * size_of::<Placement>() as u64;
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
            Some(upload(
                device,
                BufferUsages::VERTEX | BufferUsages::COPY_DST,
                &models,
            )?)
        } else {
            None
        };
        let instances = models
            .into_iter()
            .map(|placement| instance_bounds(local, placement))
            .collect();
        Ok(Self {
            all,
            visible,
            instances,
            scratch: Vec::with_capacity(len),
        })
    }

    fn replace(&mut self, queue: &Queue, local: Aabb, models: &[Placement]) {
        self.instances.clear();
        self.instances.extend(
            models
                .iter()
                .map(|&placement| instance_bounds(local, placement)),
        );
        if !models.is_empty()
            && let Some(buffer) = &self.all
        {
            queue.write_buffer(buffer, 0, bytemuck::cast_slice(models));
        }
    }

    fn cull(&mut self, queue: &Queue, frustum: &Frustum) {
        self.scratch.clear();
        for instance in &self.instances {
            if frustum.intersects(instance.mid, instance.radius) {
                self.scratch.push(instance.placement);
            }
        }
        if !self.scratch.is_empty() {
            queue.write_buffer(&self.visible, 0, bytemuck::cast_slice(&self.scratch));
        }
    }
}

fn instance_bounds(local: Aabb, placement: Placement) -> InstanceBounds {
    let (mid, radius) = placed_bounds(local, placement.model);
    InstanceBounds {
        placement,
        mid,
        radius,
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

fn depth_attachment(
    view: &TextureView,
    load: LoadOp<f32>,
    store: StoreOp,
) -> RenderPassDepthStencilAttachment<'_> {
    RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(Operations { load, store }),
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
}

fn material_bindings(
    device: &Device,
    forward: &RenderPipeline,
    shadows: Option<&Shadows>,
    maps: Maps<'_>,
    frame: &Buffer,
    sampler: &Sampler,
    uniform: [[f32; 4]; 2],
) -> GpuMaterial {
    let params = device.create_buffer_init(&util::BufferInitDescriptor {
        label: Some("material factors"),
        contents: bytemuck::bytes_of(&uniform),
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
    if let Some(shadows) = shadows {
        entries.push(entry(8, BindingResource::TextureView(&shadows.atlas)));
    }
    GpuMaterial {
        forward: bind(device, forward, &entries),
        casters: shadows.map(|shadows| {
            [frame, &shadows.focused_frame].map(|frame| {
                entries[0] = entry(0, frame.as_entire_binding());
                bind(device, &shadows.caster, &entries[..4])
            })
        }),
    }
}
