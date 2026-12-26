use std::collections::HashMap;
use std::mem::size_of;

use thiserror::Error;
use wgpu::util::DeviceExt;
use winimate_core::{EffectFrameData, EffectUniforms, MeshVertex, ParticleInstance, ShaderKind};

use crate::smoke_fluid::{PreparedSmokeDraw, SmokeFluidRenderer, SmokeQuality, SmokeStepInput};

pub struct ShaderSources;

impl ShaderSources {
    pub const BURN: &'static str = include_str!("../shaders/burn.wgsl");
    pub const CLOTH: &'static str = include_str!("../shaders/cloth.wgsl");
    pub const SMOKE: &'static str = include_str!("../shaders/smoke.wgsl");
    pub const SWARM: &'static str = include_str!("../shaders/swarm.wgsl");

    pub fn for_kind(kind: ShaderKind) -> &'static str {
        match kind {
            ShaderKind::Burn => Self::BURN,
            ShaderKind::Cloth => Self::CLOTH,
            ShaderKind::Smoke => Self::SMOKE,
            ShaderKind::Swarm => Self::SWARM,
        }
    }

    pub fn all() -> [(ShaderKind, &'static str); 4] {
        [
            (ShaderKind::Burn, Self::BURN),
            (ShaderKind::Cloth, Self::CLOTH),
            (ShaderKind::Smoke, Self::SMOKE),
            (ShaderKind::Swarm, Self::SWARM),
        ]
    }
}

#[derive(Debug, Error)]
pub enum RenderError {
    #[error("no compatible GPU adapter found")]
    NoAdapter,
    #[error("failed to create wgpu device: {0}")]
    Device(#[from] wgpu::RequestDeviceError),
    #[error("surface creation failed: {0}")]
    Surface(String),
}

struct StylePipelines {
    mesh: wgpu::RenderPipeline,
    particle: wgpu::RenderPipeline,
}

/// GPU draw input pairing one active window effect frame with its uploaded texture view.
pub struct DrawItem<'a> {
    pub anim_id: isize,
    pub window_id: u64,
    pub dt_sec: f32,
    pub dirty_origin: [f32; 2],
    pub frame: EffectFrameData<'a>,
    pub texture_view: &'a wgpu::TextureView,
}

/// Shared wgpu renderer supporting premultiplied-alpha offscreen rendering
/// plus multi-pass GPU fluid simulation for Smoke.
pub struct WinimateRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pipelines: HashMap<ShaderKind, StylePipelines>,
    smoke_fluid: Option<SmokeFluidRenderer>,
    format: wgpu::TextureFormat,
}

impl WinimateRenderer {
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        enable_float_fluid: bool,
        smoke_quality: SmokeQuality,
    ) -> Self {
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("winimate_bind_group_layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("winimate_linear_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("winimate_pipeline_layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let mut pipelines = HashMap::new();
        for (kind, src) in ShaderSources::all() {
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(&format!("winimate_shader_{kind:?}")),
                source: wgpu::ShaderSource::Wgsl(src.into()),
            });

            let mesh = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(&format!("winimate_mesh_{kind:?}")),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_mesh"),
                    compilation_options: Default::default(),
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: size_of::<MeshVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &[
                            wgpu::VertexAttribute {
                                offset: 0,
                                shader_location: 0,
                                format: wgpu::VertexFormat::Float32x3,
                            },
                            wgpu::VertexAttribute {
                                offset: 16,
                                shader_location: 1,
                                format: wgpu::VertexFormat::Float32x2,
                            },
                            wgpu::VertexAttribute {
                                offset: 24,
                                shader_location: 2,
                                format: wgpu::VertexFormat::Float32x2,
                            },
                            wgpu::VertexAttribute {
                                offset: 32,
                                shader_location: 3,
                                format: wgpu::VertexFormat::Float32x4,
                            },
                        ],
                    }],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_mesh"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            });

            let particle = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(&format!("winimate_particle_{kind:?}")),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_particle"),
                    compilation_options: Default::default(),
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: size_of::<ParticleInstance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &[
                            wgpu::VertexAttribute {
                                offset: 0,
                                shader_location: 0,
                                format: wgpu::VertexFormat::Float32x4,
                            },
                            wgpu::VertexAttribute {
                                offset: 16,
                                shader_location: 1,
                                format: wgpu::VertexFormat::Float32x4,
                            },
                            wgpu::VertexAttribute {
                                offset: 32,
                                shader_location: 2,
                                format: wgpu::VertexFormat::Float32x4,
                            },
                            wgpu::VertexAttribute {
                                offset: 48,
                                shader_location: 3,
                                format: wgpu::VertexFormat::Float32x4,
                            },
                        ],
                    }],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_particle"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleStrip,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            });

            pipelines.insert(kind, StylePipelines { mesh, particle });
        }

        let smoke_fluid =
            enable_float_fluid.then(|| SmokeFluidRenderer::new(&device, &queue, format, smoke_quality));

        Self {
            device,
            queue,
            bind_group_layout,
            sampler,
            pipelines,
            smoke_fluid,
            format,
        }
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    pub fn format(&self) -> wgpu::TextureFormat {
        self.format
    }

    pub fn has_fluid_smoke(&self) -> bool {
        self.smoke_fluid.is_some()
    }

    pub fn upload_rgba_texture(&self, width: u32, height: u32, rgba: &[u8]) -> wgpu::Texture {
        let size = wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        };
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("winimate_window_snapshot"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * size.width),
                rows_per_image: Some(size.height),
            },
            size,
        );
        tex
    }

    pub fn encode_to_view(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        items: &[DrawItem<'_>],
    ) {
        let active_smoke_ids: Vec<isize> = items
            .iter()
            .filter(|i| i.frame.shader == ShaderKind::Smoke)
            .map(|i| i.anim_id)
            .collect();
        if let Some(ref mut fluid) = self.smoke_fluid {
            fluid.retain_ids(&active_smoke_ids);
        }

        enum Prepared {
            Mesh {
                shader: ShaderKind,
                bind_group: wgpu::BindGroup,
                vbuf: wgpu::Buffer,
                ibuf: wgpu::Buffer,
                index_count: u32,
                pbuf: Option<(wgpu::Buffer, u32)>,
            },
            FluidSmoke(PreparedSmokeDraw),
        }

        let mut prepared = Vec::with_capacity(items.len());
        for item in items {
            if item.frame.shader == ShaderKind::Smoke {
                if let Some(ref mut fluid) = self.smoke_fluid {
                    let smoke_draw = fluid.step(
                        &self.device,
                        &self.queue,
                        encoder,
                        SmokeStepInput {
                            anim_id: item.anim_id,
                            window_id: item.window_id,
                            dt_sec: item.dt_sec,
                            dirty_origin: item.dirty_origin,
                            base_uniforms: item.frame.uniforms,
                            window_view: item.texture_view,
                        },
                    );
                    prepared.push(Prepared::FluidSmoke(smoke_draw));
                    continue;
                }
            }

            let mut u: EffectUniforms = item.frame.uniforms;
            if item.frame.shader != ShaderKind::Smoke {
                u.origin[0] = item.dirty_origin[0];
                u.origin[1] = item.dirty_origin[1];
                u.origin[2] = item.dt_sec;
            }
            let ubuf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("winimate_uniforms"),
                    contents: bytemuck::bytes_of(&u),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
            let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("winimate_draw_bg"),
                layout: &self.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: ubuf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(item.texture_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            let vbuf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("winimate_vbuf"),
                    contents: bytemuck::cast_slice(item.frame.vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                });
            let ibuf = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("winimate_ibuf"),
                    contents: bytemuck::cast_slice(item.frame.indices),
                    usage: wgpu::BufferUsages::INDEX,
                });
            let pbuf = if !item.frame.particles.is_empty() {
                let buf = self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("winimate_pbuf"),
                        contents: bytemuck::cast_slice(item.frame.particles),
                        usage: wgpu::BufferUsages::VERTEX,
                    });
                Some((buf, item.frame.particles.len() as u32))
            } else {
                None
            };
            prepared.push(Prepared::Mesh {
                shader: item.frame.shader,
                bind_group,
                vbuf,
                ibuf,
                index_count: item.frame.indices.len() as u32,
                pbuf,
            });
        }

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("winimate_overlay_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            occlusion_query_set: None,
            timestamp_writes: None,
        });

        for p in &prepared {
            match p {
                Prepared::FluidSmoke(smoke_draw) => {
                    if let Some(ref fluid) = self.smoke_fluid {
                        pass.set_pipeline(fluid.composite_pipeline());
                        pass.set_bind_group(0, &smoke_draw.bind_group, &[]);
                        pass.draw(0..4, 0..1);
                    }
                }
                Prepared::Mesh {
                    shader,
                    bind_group,
                    vbuf,
                    ibuf,
                    index_count,
                    pbuf,
                } => {
                    let Some(pipe) = self.pipelines.get(shader) else {
                        continue;
                    };
                    pass.set_bind_group(0, bind_group, &[]);
                    pass.set_pipeline(&pipe.mesh);
                    pass.set_vertex_buffer(0, vbuf.slice(..));
                    pass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..*index_count, 0, 0..1);

                    if let Some((ref pbuf, count)) = pbuf {
                        pass.set_pipeline(&pipe.particle);
                        pass.set_vertex_buffer(0, pbuf.slice(..));
                        pass.draw(0..4, 0..*count);
                    }
                }
            }
        }
    }

    pub fn render_to_view(&mut self, target: &wgpu::TextureView, items: &[DrawItem<'_>]) {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("winimate_frame_encoder"),
            });
        self.encode_to_view(&mut encoder, target, items);
        self.queue.submit(Some(encoder.finish()));
    }
}
