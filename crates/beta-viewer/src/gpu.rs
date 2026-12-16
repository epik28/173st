use crate::mesh_cache::SectionMeshKey;
use crate::render::preferred_surface_format;
use crate::{MENU_SHADER, backend, menu};
use std::{collections::BTreeMap, sync::Arc};
use wgpu::util::DeviceExt;
use winit::{event_loop::ActiveEventLoop, window::Window};
/// GPU objects shared by the menu (and pause/options) surface and the world
/// surface: one `wgpu::Instance`, adapter, device and queue for the session.
#[derive(Clone)]
pub(crate) struct GpuCore {
    pub(crate) instance: wgpu::Instance,
    pub(crate) adapter: wgpu::Adapter,
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
}

impl GpuCore {
    pub(crate) fn new(
        event: &ActiveEventLoop,
        window: &Arc<Window>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let backend_choice = backend::from_file(std::path::Path::new("config/local.toml"))?;
        let mut descriptor = wgpu::InstanceDescriptor::new_with_display_handle(Box::new(
            event.owned_display_handle(),
        ));
        backend_choice.apply(&mut descriptor);
        let instance = wgpu::Instance::new(descriptor);
        // A surface is needed only to pick the adapter; the menu GPU creates
        // its own surface from the same instance below.
        let surface = instance.create_surface(window.clone())?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .map_err(|error| {
            format!("no compatible adapter for renderer.backend={backend_choice:?}: {error}")
        })?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("beta-viewer shared device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                ..Default::default()
            }))?;
        drop(surface);
        Ok(Self {
            instance,
            adapter,
            device,
            queue,
        })
    }
}
pub(crate) struct ChooserGpu {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    menu_bind: wgpu::BindGroup,
}

impl ChooserGpu {
    pub(crate) fn new(
        core: &GpuCore,
        window: Arc<Window>,
        assets: &menu::MenuAssets,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let surface = core.instance.create_surface(window.clone())?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&core.adapter, size.width.max(1), size.height.max(1))
            .ok_or("chooser surface has no format")?;
        let capabilities = surface.get_capabilities(&core.adapter);
        config.format = preferred_surface_format(&capabilities.formats)
            .ok_or("chooser surface lacks supported 8-bit format")?;
        surface.configure(&core.device, &config);
        let device = &core.device;
        let queue = &core.queue;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("native menu texture shader"),
            source: wgpu::ShaderSource::Wgsl(MENU_SHADER.into()),
        });
        let menu_bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("native menu texture layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("world chooser color layout"),
            bind_group_layouts: &[Some(&menu_bind_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("world chooser UI pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<menu::Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x2,2=>Float32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let atlas_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("verified native menu resource atlas"),
            size: wgpu::Extent3d {
                width: assets.atlas.width(),
                height: assets.atlas.height(),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &atlas_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            assets.atlas.as_raw(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(assets.atlas.width() * 4),
                rows_per_image: Some(assets.atlas.height()),
            },
            wgpu::Extent3d {
                width: assets.atlas.width(),
                height: assets.atlas.height(),
                depth_or_array_layers: 1,
            },
        );
        let atlas_view = atlas_texture.create_view(&Default::default());
        let atlas_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("native GUI nearest sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let menu_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("native menu texture bind group"),
            layout: &menu_bind_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&atlas_sampler),
                },
            ],
        });
        config.width = window.inner_size().width.max(1);
        config.height = window.inner_size().height.max(1);
        Ok(Self {
            surface,
            device: core.device.clone(),
            queue: core.queue.clone(),
            config,
            pipeline,
            menu_bind,
        })
    }

    pub(crate) fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_vertices(
        &mut self,
        window: &Window,
        vertices: Vec<menu::Vertex>,
    ) -> Result<(), wgpu::CurrentSurfaceTexture> {
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return Ok(());
        }
        if self.config.width != size.width || self.config.height != size.height {
            self.resize(size.width, size.height);
        }
        let buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("native menu UI vertices"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            error => return Err(error),
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("native menu frame"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("native menu pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.menu_bind, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..vertices.len() as u32, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
        Ok(())
    }
}
pub(crate) struct Gpu {
    pub(crate) instance: wgpu::Instance,
    pub(crate) surface: wgpu::Surface<'static>,
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    pub(crate) config: wgpu::SurfaceConfiguration,
    pub(crate) pipeline: wgpu::RenderPipeline,
    pub(crate) crack_pipeline: wgpu::RenderPipeline,
    pub(crate) crack_vertex: wgpu::Buffer,
    pub(crate) fluid_pipeline: wgpu::RenderPipeline,
    /// Same blended, depth-read-only state as water, submitted as its own
    /// portal draw pass immediately after the water draw.
    pub(crate) portal_pipeline: wgpu::RenderPipeline,
    pub(crate) hud_pipeline: wgpu::RenderPipeline,
    pub(crate) hud_cube_pipeline: wgpu::RenderPipeline,
    /// Dedicated vignette pipeline: same shader entries as the HUD cube
    /// pipeline with the native multiply-style blend `(0, 769)`.
    pub(crate) vignette_pipeline: wgpu::RenderPipeline,
    /// Additive P4d HUD pipeline: 32-byte RGBA vertices with the native
    /// alpha blend, used by the portal wash and the hotbar popup.
    pub(crate) p4d_pipeline: wgpu::RenderPipeline,
    /// Textureless variant of the P4d pipeline for `ub.a(IIIII)` rects such
    /// as the sleep tint.
    pub(crate) p4d_solid_pipeline: wgpu::RenderPipeline,
    pub(crate) hud_shadow_pipeline: wgpu::RenderPipeline,
    pub(crate) durability_pipeline: wgpu::RenderPipeline,
    // Keep one GPU mesh per 16³ section. BTreeMap's (x, z, y) ordering
    // preserves the previous opaque draw order: chunks by (x, z), then each
    // chunk's section meshes in ascending Y order.
    pub(crate) section_meshes: BTreeMap<SectionMeshKey, GpuChunkMesh>,
    pub(crate) fluid_vertex: wgpu::Buffer,
    pub(crate) fluid_vertex_count: u32,
    pub(crate) fluid_index: wgpu::Buffer,
    pub(crate) fluid_index_count: u32,
    pub(crate) portal_vertex: wgpu::Buffer,
    pub(crate) portal_vertex_count: u32,
    pub(crate) depth: wgpu::TextureView,
    pub(crate) bind: wgpu::BindGroup,
    /// Terrain atlas kept alive for the per-frame mip-0 animation writes.
    pub(crate) terrain_texture: wgpu::Texture,
    /// Padded 512x512 terrain atlas with its mip chain; only the opaque
    /// terrain draw binds it.
    pub(crate) padded_terrain_texture: wgpu::Texture,
    /// Padded terrain atlas, sampler and camera for the opaque terrain draw.
    pub(crate) terrain_bind: wgpu::BindGroup,
    /// Whether section meshes were packed with padded UVs and the terrain
    /// draw binds `terrain_bind` (`BETA_TEXTURE_MIPMAPS=1`).
    pub(crate) terrain_mipmapped: bool,
    pub(crate) mob_binds: [wgpu::BindGroup; 4],
    pub(crate) gui_bind: wgpu::BindGroup,
    pub(crate) icons_bind: wgpu::BindGroup,
    pub(crate) vignette_bind: wgpu::BindGroup,
    pub(crate) pumpkinblur_bind: wgpu::BindGroup,
    pub(crate) inventory_bind: wgpu::BindGroup,
    pub(crate) crafting_bind: wgpu::BindGroup,
    pub(crate) furnace_bind: wgpu::BindGroup,
    pub(crate) chest_bind: wgpu::BindGroup,
    pub(crate) trap_bind: wgpu::BindGroup,
    pub(crate) items_bind: wgpu::BindGroup,
    pub(crate) hud_gui_vertex: wgpu::Buffer,
    pub(crate) hud_icons_vertex: wgpu::Buffer,
    /// Both full-screen overlays share one 12-vertex buffer (28-byte
    /// `OverlayVertex`): six vignette vertices then six pumpkin blur ones.
    pub(crate) overlay_vertex: wgpu::Buffer,
    /// One frame of 32-byte P4d vertices, uploaded once per frame in native
    /// draw order (portal, popup, sleep tint).
    pub(crate) p4d_vertex: wgpu::Buffer,
    pub(crate) inventory_vertex: wgpu::Buffer,
    pub(crate) inventory_terrain_cubes_vertex: wgpu::Buffer,
    pub(crate) inventory_terrain_icons_vertex: wgpu::Buffer,
    pub(crate) inventory_icons_vertex: wgpu::Buffer,
    pub(crate) cursor_terrain_cubes_vertex: wgpu::Buffer,
    pub(crate) cursor_terrain_vertex: wgpu::Buffer,
    pub(crate) cursor_items_vertex: wgpu::Buffer,
    pub(crate) hotbar_terrain_vertex: wgpu::Buffer,
    pub(crate) hotbar_terrain_cubes_vertex: wgpu::Buffer,
    pub(crate) hotbar_items_vertex: wgpu::Buffer,
    pub(crate) durability_vertex: wgpu::Buffer,
    pub(crate) count_shadow_vertex: wgpu::Buffer,
    pub(crate) count_foreground_vertex: wgpu::Buffer,
    /// F3 debug text quads (28-byte `DebugVertex`, `hud_cube_pipeline` with
    /// the font atlas bind): shadow and text for all eleven native lines.
    pub(crate) debug_text_vertex: wgpu::Buffer,
    pub(crate) mob_vertex: wgpu::Buffer,
    pub(crate) font_bind: wgpu::BindGroup,
    pub(crate) camera_buffer: wgpu::Buffer,
    /// Native menu atlas pipeline for the in-game pause/options overlay.
    pub(crate) menu_pipeline: wgpu::RenderPipeline,
    pub(crate) menu_bind: wgpu::BindGroup,
}
pub(crate) struct GpuChunkMesh {
    pub(crate) vertex: wgpu::Buffer,
    pub(crate) index: wgpu::Buffer,
    pub(crate) index_count: u32,
}
