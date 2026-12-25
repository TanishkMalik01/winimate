use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;
use winimate_core::EffectUniforms;

pub const SMOKE_VELOCITY_WGSL: &str = include_str!("../shaders/smoke_velocity.wgsl");
pub const SMOKE_DIVERGENCE_WGSL: &str = include_str!("../shaders/smoke_divergence.wgsl");
pub const SMOKE_PRESSURE_WGSL: &str = include_str!("../shaders/smoke_pressure.wgsl");
pub const SMOKE_PROJECT_WGSL: &str = include_str!("../shaders/smoke_project.wgsl");
pub const SMOKE_DYE_WGSL: &str = include_str!("../shaders/smoke_dye.wgsl");
pub const SMOKE_COMPOSITE_WGSL: &str = include_str!("../shaders/smoke_composite.wgsl");

const GRID_MAX: f32 = 144.0;
const JACOBI_ITERS: usize = 14;
const NOISE_SIZE: u32 = 32;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct SmokeUniforms {
    pub viewport: [f32; 4],
    pub window_rect: [f32; 4],
    pub timing: [f32; 4],
    pub style_a: [f32; 4],
    pub style_b: [f32; 4],
    pub style_c: [f32; 4],
    pub domain: [f32; 4],
    pub step: [f32; 4],  // [dt, prev_smoke, grid_w, grid_h]
    pub dirty: [f32; 4], // [dirty_ox, dirty_oy, 0, 0]
}

impl SmokeUniforms {
    pub fn from_effect(
        u: EffectUniforms,
        dt: f32,
        prev_smoke: f32,
        grid_w: u32,
        grid_h: u32,
        dirty_origin: [f32; 2],
    ) -> Self {
        Self {
            viewport: u.viewport,
            window_rect: u.window_rect,
            timing: u.timing,
            style_a: u.style_a,
            style_b: u.style_b,
            style_c: u.style_c,
            domain: u.origin,
            step: [dt, prev_smoke, grid_w as f32, grid_h as f32],
            dirty: [dirty_origin[0], dirty_origin[1], 0.0, 0.0],
        }
    }
}

struct FieldTex {
    _tex: wgpu::Texture,
    view: wgpu::TextureView,
}

impl FieldTex {
    fn new(device: &wgpu::Device, label: &str, w: u32, h: u32) -> Self {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: w.max(1),
                height: h.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        Self { _tex: tex, view }
    }
}

pub struct SmokeFluidState {
    w: u32,
    h: u32,
    vel: [FieldTex; 2],
    dye: [FieldTex; 2],
    age: [FieldTex; 2],
    pressure: [FieldTex; 2],
    div: FieldTex,
    prev_smoke: f32,
    last_seed: f32,
    needs_clear: bool,
}

impl SmokeFluidState {
    fn new(device: &wgpu::Device, domain_w: f32, domain_h: f32, seed: f32) -> Self {
        let (w, h) = choose_grid(domain_w, domain_h);
        Self {
            w,
            h,
            vel: [
                FieldTex::new(device, "smoke_vel_0", w, h),
                FieldTex::new(device, "smoke_vel_1", w, h),
            ],
            dye: [
                FieldTex::new(device, "smoke_dye_0", w, h),
                FieldTex::new(device, "smoke_dye_1", w, h),
            ],
            age: [
                FieldTex::new(device, "smoke_age_0", w, h),
                FieldTex::new(device, "smoke_age_1", w, h),
            ],
            pressure: [
                FieldTex::new(device, "smoke_pres_0", w, h),
                FieldTex::new(device, "smoke_pres_1", w, h),
            ],
            div: FieldTex::new(device, "smoke_div", w, h),
            prev_smoke: 0.0,
            last_seed: seed,
            needs_clear: true,
        }
    }

    fn matches(&self, domain_w: f32, domain_h: f32, seed: f32, elapsed: f32) -> bool {
        let (w, h) = choose_grid(domain_w, domain_h);
        self.w == w && self.h == h && (self.last_seed - seed).abs() < 1e-4 && elapsed >= 0.001
    }
}

fn choose_grid(domain_w: f32, domain_h: f32) -> (u32, u32) {
    let dw = domain_w.max(64.0);
    let dh = domain_h.max(64.0);
    if dw >= dh {
        let w = GRID_MAX as u32;
        let h = ((GRID_MAX * dh / dw).round() as u32).clamp(32, GRID_MAX as u32);
        (w, h)
    } else {
        let h = GRID_MAX as u32;
        let w = ((GRID_MAX * dw / dh).round() as u32).clamp(32, GRID_MAX as u32);
        (w, h)
    }
}

fn hash3(x: u32, y: u32, z: u32) -> u8 {
    let mut h = x.wrapping_mul(374_761_393)
        ^ y.wrapping_mul(668_265_263)
        ^ z.wrapping_mul(2_147_483_647);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xFF) as u8
}

fn build_noise_3d(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let n = NOISE_SIZE;
    let mut data = vec![0u8; (n * n * n) as usize];
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                // Smooth wrap-around value noise tile so textureSampleLevel wraps seamlessly.
                let idx = ((z * n + y) * n + x) as usize;
                data[idx] = hash3(x % n, y % n, z % n);
            }
        }
    }
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("smoke_noise_3d"),
        size: wgpu::Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: n,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::R8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(n),
            rows_per_image: Some(n),
        },
        wgpu::Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: n,
        },
    );
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

pub struct PreparedSmokeDraw {
    pub bind_group: wgpu::BindGroup,
}

pub struct SmokeFluidRenderer {
    noise_view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    vel_bgl: wgpu::BindGroupLayout,
    vel_pipe: wgpu::RenderPipeline,
    div_bgl: wgpu::BindGroupLayout,
    div_pipe: wgpu::RenderPipeline,
    pres_bgl: wgpu::BindGroupLayout,
    pres_pipe: wgpu::RenderPipeline,
    proj_bgl: wgpu::BindGroupLayout,
    proj_pipe: wgpu::RenderPipeline,
    dye_bgl: wgpu::BindGroupLayout,
    dye_pipe: wgpu::RenderPipeline,
    comp_bgl: wgpu::BindGroupLayout,
    comp_pipe: wgpu::RenderPipeline,
    states: HashMap<isize, SmokeFluidState>,
}

fn tex2d_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn tex3d_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D3,
            multisampled: false,
        },
        count: None,
    }
}

fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn build_fullscreen_pipe(
    device: &wgpu::Device,
    label: &str,
    src: &str,
    bgl: &wgpu::BindGroupLayout,
    targets: &[Option<wgpu::ColorTargetState>],
    topology: wgpu::PrimitiveTopology,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(src.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(&format!("{label}_layout")),
        bind_group_layouts: &[bgl],
        push_constant_ranges: &[],
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets,
        }),
        primitive: wgpu::PrimitiveState {
            topology,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

fn float_target() -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format: wgpu::TextureFormat::Rgba16Float,
        blend: None,
        write_mask: wgpu::ColorWrites::ALL,
    }
}

impl SmokeFluidRenderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, overlay_format: wgpu::TextureFormat) -> Self {
        let noise_view = build_noise_3d(device, queue);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("smoke_linear_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            ..Default::default()
        });

        let vel_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("smoke_vel_bgl"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                tex2d_entry(1),
                tex2d_entry(2),
                tex2d_entry(3),
                tex3d_entry(4),
                sampler_entry(5),
            ],
        });
        let vel_pipe = build_fullscreen_pipe(
            device,
            "smoke_velocity",
            SMOKE_VELOCITY_WGSL,
            &vel_bgl,
            &[Some(float_target())],
            wgpu::PrimitiveTopology::TriangleList,
        );

        let div_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("smoke_div_bgl"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                tex2d_entry(1),
                sampler_entry(2),
            ],
        });
        let div_pipe = build_fullscreen_pipe(
            device,
            "smoke_divergence",
            SMOKE_DIVERGENCE_WGSL,
            &div_bgl,
            &[Some(float_target())],
            wgpu::PrimitiveTopology::TriangleList,
        );

        let pres_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("smoke_pres_bgl"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                tex2d_entry(1),
                tex2d_entry(2),
                sampler_entry(3),
            ],
        });
        let pres_pipe = build_fullscreen_pipe(
            device,
            "smoke_pressure",
            SMOKE_PRESSURE_WGSL,
            &pres_bgl,
            &[Some(float_target())],
            wgpu::PrimitiveTopology::TriangleList,
        );

        let proj_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("smoke_proj_bgl"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                tex2d_entry(1),
                tex2d_entry(2),
                sampler_entry(3),
            ],
        });
        let proj_pipe = build_fullscreen_pipe(
            device,
            "smoke_project",
            SMOKE_PROJECT_WGSL,
            &proj_bgl,
            &[Some(float_target())],
            wgpu::PrimitiveTopology::TriangleList,
        );

        let dye_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("smoke_dye_bgl"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                tex2d_entry(1),
                tex2d_entry(2),
                tex2d_entry(3),
                tex2d_entry(4),
                tex3d_entry(5),
                sampler_entry(6),
            ],
        });
        let dye_pipe = build_fullscreen_pipe(
            device,
            "smoke_dye",
            SMOKE_DYE_WGSL,
            &dye_bgl,
            &[Some(float_target()), Some(float_target())],
            wgpu::PrimitiveTopology::TriangleList,
        );

        let comp_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("smoke_comp_bgl"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                tex2d_entry(1),
                tex2d_entry(2),
                tex2d_entry(3),
                tex2d_entry(4),
                tex3d_entry(5),
                sampler_entry(6),
            ],
        });
        let comp_pipe = build_fullscreen_pipe(
            device,
            "smoke_composite",
            SMOKE_COMPOSITE_WGSL,
            &comp_bgl,
            &[Some(wgpu::ColorTargetState {
                format: overlay_format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            wgpu::PrimitiveTopology::TriangleStrip,
        );

        Self {
            noise_view,
            sampler,
            vel_bgl,
            vel_pipe,
            div_bgl,
            div_pipe,
            pres_bgl,
            pres_pipe,
            proj_bgl,
            proj_pipe,
            dye_bgl,
            dye_pipe,
            comp_bgl,
            comp_pipe,
            states: HashMap::new(),
        }
    }

    pub fn composite_pipeline(&self) -> &wgpu::RenderPipeline {
        &self.comp_pipe
    }

    pub fn retain_ids(&mut self, active_ids: &[isize]) {
        self.states.retain(|id, _| active_ids.contains(id));
    }
}

pub struct SmokeStepInput<'a> {
    pub anim_id: isize,
    pub dt_sec: f32,
    pub dirty_origin: [f32; 2],
    pub base_uniforms: EffectUniforms,
    pub window_view: &'a wgpu::TextureView,
}

impl SmokeFluidRenderer {
    pub fn step(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input: SmokeStepInput<'_>,
    ) -> PreparedSmokeDraw {
        let SmokeStepInput {
            anim_id,
            dt_sec,
            dirty_origin,
            base_uniforms,
            window_view,
        } = input;
        let domain_w = base_uniforms.origin[2];
        let domain_h = base_uniforms.origin[3];
        let seed = base_uniforms.timing[3];
        let elapsed = base_uniforms.timing[1];
        let cur_smoke = base_uniforms.style_b[1];

        let needs_new = self
            .states
            .get(&anim_id)
            .map(|s| !s.matches(domain_w, domain_h, seed, elapsed))
            .unwrap_or(true);
        if needs_new {
            self.states
                .insert(anim_id, SmokeFluidState::new(device, domain_w, domain_h, seed));
        }

        let state = self.states.get_mut(&anim_id).expect("smoke state inserted");
        let prev_smoke = if state.needs_clear { 0.0 } else { state.prev_smoke };
        let su = SmokeUniforms::from_effect(base_uniforms, dt_sec, prev_smoke, state.w, state.h, dirty_origin);
        let ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("smoke_uniforms"),
            contents: bytemuck::bytes_of(&su),
            usage: wgpu::BufferUsages::UNIFORM,
        });

        if state.needs_clear {
            for target in [
                &state.vel[0].view,
                &state.vel[1].view,
                &state.dye[0].view,
                &state.dye[1].view,
                &state.age[0].view,
                &state.age[1].view,
                &state.pressure[0].view,
                &state.pressure[1].view,
                &state.div.view,
            ] {
                let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("smoke_clear"),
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
            }
            state.needs_clear = false;
        }

        // 1. Velocity advection + curl turbulence + buoyancy + vorticity confinement.
        let vel_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("smoke_vel_bg"),
            layout: &self.vel_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&state.vel[0].view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&state.dye[0].view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&state.age[0].view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&self.noise_view) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        run_fs_pass(encoder, "smoke_vel_pass", &state.vel[1].view, &self.vel_pipe, &vel_bg);

        // 2. Divergence.
        let div_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("smoke_div_bg"),
            layout: &self.div_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&state.vel[1].view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        run_fs_pass(encoder, "smoke_div_pass", &state.div.view, &self.div_pipe, &div_bg);

        // 3. Jacobi pressure solve.
        for _ in 0..JACOBI_ITERS {
            let p_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("smoke_pres_bg"),
                layout: &self.pres_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&state.pressure[0].view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&state.div.view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                ],
            });
            run_fs_pass(encoder, "smoke_pres_pass", &state.pressure[1].view, &self.pres_pipe, &p_bg);
            state.pressure.swap(0, 1);
        }

        // 4. Incompressible projection -> vel[0].
        let proj_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("smoke_proj_bg"),
            layout: &self.proj_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&state.vel[1].view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&state.pressure[0].view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        run_fs_pass(encoder, "smoke_proj_pass", &state.vel[0].view, &self.proj_pipe, &proj_bg);

        // 5. MacCormack dye + age advection seeded directly from the window snapshot.
        let dye_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("smoke_dye_bg"),
            layout: &self.dye_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&state.vel[0].view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&state.dye[0].view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&state.age[0].view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(window_view) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&self.noise_view) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("smoke_dye_pass"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: &state.dye[1].view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: &state.age[1].view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                ],
                depth_stencil_attachment: None,
                occlusion_query_set: None,
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.dye_pipe);
            pass.set_bind_group(0, &dye_bg, &[]);
            pass.draw(0..3, 0..1);
        }
        state.dye.swap(0, 1);
        state.age.swap(0, 1);
        state.prev_smoke = cur_smoke;

        let comp_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("smoke_comp_bg"),
            layout: &self.comp_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(window_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&state.dye[0].view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&state.vel[0].view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&state.age[0].view) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&self.noise_view) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });

        PreparedSmokeDraw { bind_group: comp_bg }
    }
}

fn run_fs_pass(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    target: &wgpu::TextureView,
    pipe: &wgpu::RenderPipeline,
    bg: &wgpu::BindGroup,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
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
    pass.set_pipeline(pipe);
    pass.set_bind_group(0, bg, &[]);
    pass.draw(0..3, 0..1);
}
