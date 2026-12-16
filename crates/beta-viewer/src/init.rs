use crate::*;
impl App {
    /// Creates the world GPU on the window already owned by `Client`. The
    /// window size is never changed here: menu and world share one window.
    pub(crate) fn init(
        &mut self,
        core: &GpuCore,
        w: Arc<Window>,
        menu_atlas: &image::RgbaImage,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mipmapped = terrain_mipmapped();
        w.set_title(&format!(
            "Beta 1.7.3 sandbox — WASD/Space/Shift | F flight, R reset, Enter mouse | LMB break, RMB place | {} | chunks {}, faces {}, water vertices {}, unsupported {}",
            HUD_NOTICE,
            self.loaded_chunks, self.visible_faces, self.fluid_mesh.vertices.len(), self.unsupported_blocks
        ));
        let surface = core.instance.create_surface(w.clone())?;
        let size = w.inner_size();
        let mut config = surface
            .get_default_config(&core.adapter, size.width.max(1), size.height.max(1))
            .ok_or("surface has no format")?;
        let capabilities = surface.get_capabilities(&core.adapter);
        config.format = preferred_surface_format(&capabilities.formats)
            .ok_or("surface supports no 8-bit RGBA/BGRA unorm or sRGB format")?;
        surface.configure(&core.device, &config);
        let device = core.device.clone();
        let queue = core.queue.clone();
        let atlas_mips = &self.atlas_mips.levels;
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Beta terrain.png"),
            size: wgpu::Extent3d {
                width: 256,
                height: 256,
                depth_or_array_layers: 1,
            },
            mip_level_count: atlas_mips.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, mip) in atlas_mips.iter().enumerate() {
            let (width, height) = mip.dimensions();
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &tex,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                mip.as_raw(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
        let view = tex.create_view(&Default::default());
        // Padded terrain atlas: the same native tiles, each centered in a
        // 32x32 cell with edge-cloned gutters, so minification filtering at a
        // face edge can only reach the tile's own gutter. The opaque terrain
        // draw binds this texture; every other terrain consumer keeps the
        // native 256x256 layout above.
        let padded_terrain_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Beta terrain.png (padded)"),
            size: wgpu::Extent3d {
                width: PADDED_ATLAS_DIMENSION,
                height: PADDED_ATLAS_DIMENSION,
                depth_or_array_layers: 1,
            },
            mip_level_count: ATLAS_MIP_LEVELS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, mip) in self.terrain_atlas.levels.iter().enumerate() {
            let (width, height) = mip.dimensions();
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &padded_terrain_texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                mip.as_raw(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        }
        let padded_view = padded_terrain_texture.create_view(&Default::default());
        // Native `ji.a` (the static flag that would select
        // GL_NEAREST_MIPMAP_LINEAR) is never set by the pinned client, so the
        // original always samples the base level with GL_NEAREST. That is the
        // default here. BETA_TEXTURE_MIPMAPS=1 opts into a smoother, mipmapped
        // minification using the tile-isolated atlas mips; it is a deliberate
        // quality deviation, not native parity.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: if mipmapped {
                wgpu::FilterMode::Linear
            } else {
                wgpu::FilterMode::Nearest
            },
            // Beta's default terrain filter uses only the base atlas. Sampling
            // averaged transparent texels darkens the grass side overlay.
            mipmap_filter: if mipmapped {
                wgpu::MipmapFilterMode::Linear
            } else {
                wgpu::MipmapFilterMode::Nearest
            },
            // Native terrain textures use GL_REPEAT; wgpu defaults to
            // ClampToEdge.
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            lod_min_clamp: 0.0,
            lod_max_clamp: if mipmapped { 4.0 } else { 0.0 },
            ..Default::default()
        });
        // Native `%blur%` textures (`ji.k = true`) select GL_LINEAR min/mag and
        // are not mipmapped; GL's default wrap mode is REPEAT.
        let overlay_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("native overlay linear sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            ..Default::default()
        });
        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("camera matrix"),
            contents: bytemuck::cast_slice(
                &self
                    .camera
                    .view_projection(size.width as f32 / size.height as f32)?
                    .to_cols_array(),
            ),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("atlas/camera layout"),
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
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atlas bind"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: camera_buffer.as_entire_binding(),
                },
            ],
        });
        let terrain_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("padded terrain atlas bind"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&padded_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: camera_buffer.as_entire_binding(),
                },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("terrain shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let output_srgb_constant = [(
            "OUTPUT_SRGB",
            if config.format.is_srgb() { 1.0 } else { 0.0 },
        )];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("terrain pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 32,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32x3],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &output_srgb_constant,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let crack_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("block breaking overlay"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 32,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32x3],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_crack"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Dst,
                            dst_factor: wgpu::BlendFactor::Src,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent::REPLACE,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: -3,
                    slope_scale: -3.0,
                    clamp: 0.0,
                },
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let crack_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("block breaking overlay vertices"),
            size: 36 * 32,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // Water and portal share the blended, depth-read-only vertex format;
        // the portal keeps its own pipeline/draw so it is a distinct
        // translucent pass after water.
        let translucent_pipeline = |label: &'static str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: 32,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x2,2=>Float32x3],
                    })],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_fluid"),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &output_srgb_constant,
                        ..Default::default()
                    },
                    targets: &[Some(wgpu::ColorTargetState {
                        format: config.format,
                        blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let fluid_pipeline = translucent_pipeline("transparent water pipeline");
        let portal_pipeline = translucent_pipeline("translucent portal pipeline");
        let hud_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("screen-space native HUD pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_hud"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x2],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_hud"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &output_srgb_constant,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            // HUD is drawn in the same color pass as the world. Keep an
            // attachment-compatible depth state but bypass world occlusion.
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let hud_cube_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("screen-space native inventory cube pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_hud_cube"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 28,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x2,2=>Float32x3],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_hud_cube"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &output_srgb_constant,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        // Native vignette: `glBlendFunc(GL_ZERO, GL_ONE_MINUS_SRC_COLOR)`
        // = (0, 769) for color; alpha is pinned to (Zero, One, Add). The
        // shared `vs_hud_cube`/`fs_hud_cube` entries are used unchanged.
        let vignette_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("screen-space native vignette pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_hud_cube"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 28,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x2,2=>Float32x3],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_hud_cube"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &output_srgb_constant,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Zero,
                            dst_factor: wgpu::BlendFactor::OneMinusSrc,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Zero,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        // PRESENT-009: additive P4d pipelines over the 32-byte RGBA HUD
        // vertex. `fs_p4d` reproduces the fixed-pipeline texture*color
        // modulate (alpha included); `fs_p4d_solid` is the textureless
        // `ub.a(IIIII)` rect. The native blend pair is (770, 771) for both.
        let p4d_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("P4d RGBA HUD shader"),
            source: wgpu::ShaderSource::Wgsl(hud_overlay::P4D_SHADER.into()),
        });
        let p4d_attributes = wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x2,2=>Float32x4];
        let p4d_vertex_layout = || wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<hud_overlay::P4dVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &p4d_attributes,
        };
        let native_alpha_blend = || wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let p4d_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("P4d RGBA HUD pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &p4d_shader,
                entry_point: Some("vs_p4d"),
                compilation_options: Default::default(),
                buffers: &[Some(p4d_vertex_layout())],
            },
            fragment: Some(wgpu::FragmentState {
                module: &p4d_shader,
                entry_point: Some("fs_p4d"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &output_srgb_constant,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(native_alpha_blend()),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let p4d_solid_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("P4d RGBA HUD solid pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &p4d_shader,
                entry_point: Some("vs_p4d"),
                compilation_options: Default::default(),
                buffers: &[Some(p4d_vertex_layout())],
            },
            fragment: Some(wgpu::FragmentState {
                module: &p4d_shader,
                entry_point: Some("fs_p4d_solid"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &output_srgb_constant,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(native_alpha_blend()),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let hud_shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("screen-space native HUD count shadow pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_hud"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 16,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x2],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_hud_shadow"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &output_srgb_constant,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let durability_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("native durability overlay pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_solid_hud"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: 20,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x3],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_solid_hud"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &output_srgb_constant,
                    ..Default::default()
                },
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });

        let create_hud_view = |label: &'static str, image: &image::RgbaImage| {
            let (width, height) = image.dimensions();
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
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
                    texture: &texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                image.as_raw(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            texture.create_view(&Default::default())
        };
        let gui_view = create_hud_view("Beta gui/gui.png", &self.gui_atlas);
        let icons_view = create_hud_view("Beta gui/icons.png", &self.icons_atlas);
        let inventory_view = create_hud_view("Beta gui/inventory.png", &self.inventory_atlas);
        let crafting_view = create_hud_view("Beta gui/crafting.png", &self.crafting_atlas);
        let furnace_view = create_hud_view("Beta gui/furnace.png", &self.furnace_atlas);
        let container_view = create_hud_view("Beta gui/container.png", &self.container_atlas);
        let trap_view = create_hud_view("Beta gui/trap.png", &self.trap_atlas);
        let items_view = create_hud_view("Beta gui/items.png", &self.items_atlas);
        let font_view = create_hud_view("Beta font/default.png", &self.font_atlas);
        let make_hud_bind = |label, texture_view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(texture_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: camera_buffer.as_entire_binding(),
                    },
                ],
            })
        };
        let gui_bind = make_hud_bind("native gui atlas bind", &gui_view);
        let icons_bind = make_hud_bind("native icons atlas bind", &icons_view);
        let inventory_bind = make_hud_bind("native inventory atlas bind", &inventory_view);
        let crafting_bind = make_hud_bind("native crafting atlas bind", &crafting_view);
        let furnace_bind = make_hud_bind("native furnace atlas bind", &furnace_view);
        let chest_bind = make_hud_bind("native chest atlas bind", &container_view);
        let trap_bind = make_hud_bind("native dispenser atlas bind", &trap_view);
        let items_bind = make_hud_bind("native items atlas bind", &items_view);
        let font_bind = make_hud_bind("native font atlas bind", &font_view);
        let mob_views: [wgpu::TextureView; 4] = std::array::from_fn(|index| {
            create_hud_view(hud::MOB_TEXTURE_NAMES[index], &self.mob_textures[index])
        });
        let mob_binds: [wgpu::BindGroup; 4] = std::array::from_fn(|index| {
            make_hud_bind("native mob texture bind", &mob_views[index])
        });
        let vignette_view = create_hud_view("Beta misc/vignette.png", &self.vignette_atlas);
        let pumpkinblur_view =
            create_hud_view("Beta misc/pumpkinblur.png", &self.pumpkinblur_atlas);
        let make_overlay_bind = |label, texture_view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(texture_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&overlay_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: camera_buffer.as_entire_binding(),
                    },
                ],
            })
        };
        let vignette_bind = make_overlay_bind("native vignette bind", &vignette_view);
        let pumpkinblur_bind = make_overlay_bind("native pumpkin blur bind", &pumpkinblur_view);
        let hud_gui_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native hotbar screen-space vertices"),
            size: 12 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hud_icons_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native hearts and crosshair screen-space vertices"),
            size: 306 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // Six vignette vertices followed by six pumpkin blur ones.
        let overlay_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native overlay vertices"),
            size: 12 * std::mem::size_of::<hud_overlay::OverlayVertex>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // One frame of P4d vertices in native draw order: portal quad, scaled
        // hotbar popup (widest: a 36-vertex cube plus a 6-vertex item), sleep
        // tint quad.
        let p4d_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("P4d RGBA HUD vertices"),
            size: (hud_overlay::P4D_VERTEX_CAPACITY * std::mem::size_of::<hud_overlay::P4dVertex>())
                as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let inventory_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native inventory panel screen-space vertices"),
            // Up to 18 vertices: panel plus furnace flame/progress indicators.
            size: 18 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let inventory_terrain_cubes_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native inventory terrain cube vertices"),
            // 63 chest slots + cursor; the player inventory screen needs 46.
            size: 64 * 36 * 28,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let inventory_terrain_icons_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native inventory terrain item vertices"),
            size: 64 * 6 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let inventory_icons_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native inventory item screen-space vertices"),
            size: 64 * 6 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cursor_terrain_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native inventory cursor terrain vertices"),
            size: 6 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cursor_terrain_cubes_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native inventory cursor terrain cube vertices"),
            size: 36 * 28,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cursor_items_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native inventory cursor item vertices"),
            size: 6 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hotbar_terrain_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native hotbar terrain item vertices"),
            size: 9 * 6 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hotbar_terrain_cubes_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native hotbar terrain cube vertices"),
            size: 9 * 36 * 28,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let hotbar_items_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native hotbar item vertices"),
            size: 9 * 6 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // 63 chest slots plus the cursor; the player inventory needs 41.
        let durability_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native durability overlay vertices"),
            size: 64 * 3 * 6 * 20,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let count_shadow_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native item count shadow vertices"),
            size: 64 * 12 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let count_foreground_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native item count foreground vertices"),
            size: 64 * 12 * 16,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let debug_text_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("native F3 debug text vertices"),
            size: (debug_overlay::MAX_VERTICES * std::mem::size_of::<debug_overlay::DebugVertex>())
                as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mob_vertex = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("textured mob vertices"),
            size: (mob_render::MAX_VIEWER_MOB_VERTICES
                * mob_render::VERTEX_FLOATS
                * std::mem::size_of::<f32>()) as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut gpu_section_meshes = BTreeMap::new();
        for (&key, mesh) in &self.section_meshes {
            if !mesh.indices.is_empty() {
                gpu_section_meshes.insert(
                    key,
                    create_gpu_section_mesh(
                        &device,
                        mesh,
                        self.sky_subtraction,
                        self.light_dimension,
                        mipmapped,
                    )?,
                );
            }
        }
        let (fluid_vertex, fluid_index, fluid_vertex_count) =
            prepare_fluid_gpu_buffers(&device, &self.fluid_mesh.vertices)?;
        let (portal_vertex, portal_vertex_count) =
            prepare_portal_gpu_buffer(&device, &self.portal_vertices)?;
        // Native menu atlas for the pause/options overlay drawn through this
        // same surface: only one surface exists per window at a time.
        let menu_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("native menu overlay shader"),
            source: wgpu::ShaderSource::Wgsl(MENU_SHADER.into()),
        });
        let menu_overlay_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("native menu overlay texture layout"),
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
        let menu_overlay_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("native menu overlay layout"),
                bind_group_layouts: &[Some(&menu_overlay_layout)],
                immediate_size: 0,
            });
        let menu_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("native menu overlay pipeline"),
            layout: Some(&menu_overlay_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &menu_shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<menu::Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0=>Float32x2,1=>Float32x2,2=>Float32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &menu_shader,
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
        let menu_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("native menu overlay atlas"),
            size: wgpu::Extent3d {
                width: menu_atlas.width(),
                height: menu_atlas.height(),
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
                texture: &menu_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            menu_atlas.as_raw(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(menu_atlas.width() * 4),
                rows_per_image: Some(menu_atlas.height()),
            },
            wgpu::Extent3d {
                width: menu_atlas.width(),
                height: menu_atlas.height(),
                depth_or_array_layers: 1,
            },
        );
        let menu_view = menu_texture.create_view(&Default::default());
        let menu_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("native menu overlay nearest sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let menu_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("native menu overlay bind group"),
            layout: &menu_overlay_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&menu_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&menu_sampler),
                },
            ],
        });
        let dep = depth(&device, w.inner_size());
        self.gpu = Some(Gpu {
            instance: core.instance.clone(),
            surface,
            device,
            queue,
            config,
            pipeline,
            crack_pipeline,
            crack_vertex,
            fluid_pipeline,
            portal_pipeline,
            hud_pipeline,
            hud_cube_pipeline,
            vignette_pipeline,
            p4d_pipeline,
            p4d_solid_pipeline,
            hud_shadow_pipeline,
            durability_pipeline,
            section_meshes: gpu_section_meshes,
            fluid_vertex,
            fluid_vertex_count,
            fluid_index,
            fluid_index_count: 0,
            portal_vertex,
            portal_vertex_count,
            depth: dep,
            bind,
            terrain_texture: tex,
            padded_terrain_texture,
            terrain_bind,
            terrain_mipmapped: mipmapped,
            mob_binds,
            gui_bind,
            icons_bind,
            vignette_bind,
            pumpkinblur_bind,
            inventory_bind,
            crafting_bind,
            furnace_bind,
            chest_bind,
            trap_bind,
            items_bind,
            hud_gui_vertex,
            hud_icons_vertex,
            overlay_vertex,
            p4d_vertex,
            inventory_vertex,
            inventory_terrain_cubes_vertex,
            inventory_terrain_icons_vertex,
            inventory_icons_vertex,
            cursor_terrain_cubes_vertex,
            cursor_terrain_vertex,
            cursor_items_vertex,
            hotbar_terrain_vertex,
            hotbar_terrain_cubes_vertex,
            hotbar_items_vertex,
            durability_vertex,
            count_shadow_vertex,
            count_foreground_vertex,
            debug_text_vertex,
            mob_vertex,
            font_bind,
            camera_buffer,
            menu_pipeline,
            menu_bind,
        });
        self.window = Some(w);
        Ok(())
    }
}
