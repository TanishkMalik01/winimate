use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;
use winimate_core::EffectUniforms;

pub const SMOKE_VELOCITY_WGSL: &str = include_str!("../shaders/smoke_velocity.wgsl");
pub const SMOKE_DIVERGENCE_WGSL: &str = include_str!("../shaders/smoke_divergence.wgsl");
pub const SMOKE_PRESSURE_WGSL: &str = include_str!("../shaders/smoke_pressure.wgsl");
pub const SMOKE_PROJECT_WGSL: &str = include_str!("../shaders/smoke_project.wgsl");
pub const SMOKE_ADVECT_WGSL: &str = include_str!("../shaders/smoke_advect.wgsl");
pub const SMOKE_DYE_WGSL: &str = include_str!("../shaders/smoke_dye.wgsl");
pub const SMOKE_COMPOSITE_WGSL: &str = include_str!("../shaders/smoke_composite.wgsl");

const NOISE_SIZE: u32 = 32;

/// Fluid solver quality preset. Automatically dialed down on software/VM adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SmokeQuality {
    pub grid_max: u32,
    pub jacobi_iters: usize,
}

impl SmokeQuality {
    /// Smooth hardware GPU preset (96 px max grid, 10 Jacobi iterations, even for warm-start stability).
    pub const fn balanced() -> Self {
        Self {
            grid_max: 96,
            jacobi_iters: 10,
        }
    }

    /// Lightweight preset for software rasterizers (WARP) and virtualized VM GPUs.
    pub const fn fast() -> Self {
        Self {
            grid_max: 64,
            jacobi_iters: 6,
        }
    }
}

impl Default for SmokeQuality {
    fn default() -> Self {
        Self::balanced()
    }
}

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
    pub step: [f32; 4],   // [dt, prev_smoke, grid_w, grid_h]
    pub dirty: [f32; 4],  // [dirty_ox, dirty_oy, shift_u, shift_v]
    pub body: [f32; 4],   // [body_half_x, body_half_y, body_radius, mass]
    pub head: [f32; 4],   // [body_offset_x, body_offset_y, transit, attract]
    pub motion: [f32; 4], // [head_or_move_vx, head_or_move_vy, wind, dispersal]
    pub flow: [f32; 4],   // [cohesion, settle, life, 0.0]
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl SmokeUniforms {
    pub fn from_effect(
        u: EffectUniforms,
        dt: f32,
        prev_smoke: f32,
        grid_w: u32,
        grid_h: u32,
        dirty_origin: [f32; 2],
        shift: [f32; 2],
    ) -> Self {
        let p = u.timing[0].clamp(0.0, 1.0);
        let elapsed = u.timing[1];
        let mode = u.timing[2];
        let seed = u.timing[3];
        let moving = mode > 1.5;
        let closing = !moving && mode > 0.5;
        let trail = u.style_a[2].clamp(0.0, 1.0);
        let variation = u.style_b[0].clamp(0.0, 1.0);
        let smoke_amt = u.style_b[1].clamp(0.0, 1.0);
        let win_w = u.window_rect[2].max(16.0);
        let win_h = u.window_rect[3].max(16.0);
        let half_x = win_w * 0.5;
        let half_y = win_h * 0.5;
        let shortest = half_x.min(half_y);
        let life = 0.55 + 0.65 * trail;

        // Hyprimate `SmokeTransit.cpp` rounded billowing head/body choreography.
        let mass_target_x = half_x * 0.72;
        let mass_target_y = half_y * 0.72;
        let inside_x = ((seed * 17.31).sin()) * (half_x - 0.6 * mass_target_x).max(0.0) * variation;
        let inside_y = ((seed * 23.73).cos()) * (half_y - 0.6 * mass_target_y).max(0.0) * variation;
        let wander_x = (elapsed * 1.1 + seed * std::f32::consts::TAU).sin() * 0.045 * shortest;
        let wander_y = (elapsed * 0.8 + seed * std::f32::consts::TAU * 1.5).cos() * 0.045 * shortest;
        let spin = if (seed * 3.7).sin() < 0.0 { -1.0 } else { 1.0 };

        let (body, head, motion, flow) = if moving {
            let mvx = u.style_c[0] * 1800.0;
            let mvy = u.style_c[1] * 1800.0;
            let m_amt = smoke_amt;
            let bhx = half_x * (1.0 - 0.16 * m_amt);
            let bhy = half_y * (1.0 - 0.16 * m_amt);
            let rad = shortest * 0.35 * m_amt;
            (
                [bhx, bhy, rad, m_amt],
                [0.0, 0.0, 0.0, 0.0],
                [mvx, mvy, 0.0, 0.0],
                [0.0, (1.0 - m_amt) * 0.4, life, 0.0],
            )
        } else if closing {
            let grow = smoothstep(0.0, 0.4, p);
            let shrink = smoothstep(0.55, 1.0, p);
            let s_in = 0.3 + 0.7 * grow;
            let s_out = 1.0 - 0.88 * shrink;
            let scale_f = s_in * s_out;
            let bhx = (mass_target_x * scale_f).max(4.0);
            let bhy = (mass_target_y * scale_f).max(4.0);
            let rad = bhx.min(bhy);
            let attract = smoothstep(0.0, 0.2, p) * (1.0 - 0.5 * smoothstep(0.8, 1.0, p));
            let wind = spin * 0.9 * smoothstep(0.1, 0.4, p) * (1.0 - 0.6 * smoothstep(0.7, 1.0, p));
            let dispersal = 0.8 * smoothstep(0.62, 1.0, p);
            let hx = inside_x + wander_x;
            let hy = inside_y + wander_y;
            (
                [bhx, bhy, rad, 1.0],
                [hx, hy, 1.0, attract],
                [0.0, -shortest * 0.25 * p, wind, dispersal],
                [0.0, 0.0, life, 0.0],
            )
        } else {
            // Opening: gather a rounded billowing head inside the window, then expand into the full surface.
            let tiny = (0.02 * shortest).max(3.0);
            let grow = smoothstep(0.0, 0.55, p);
            let fill = smoothstep(0.28, 0.94, p);
            let mid_x = tiny + (mass_target_x - tiny) * grow;
            let mid_y = tiny + (mass_target_y - tiny) * grow;
            let bhx = mid_x + (half_x - mid_x) * fill;
            let bhy = mid_y + (half_y - mid_y) * fill;
            let rad = bhx.min(bhy) * (1.0 - smoothstep(0.5, 0.95, p));
            let hx = inside_x * (1.0 - fill) + wander_x * (1.0 - fill);
            let hy = inside_y * (1.0 - fill) + wander_y * (1.0 - fill);
            let transit = 1.0 - smoothstep(0.88, 1.0, p);
            let wind = spin * 0.55 * smoothstep(0.0, 0.15, p) * (1.0 - smoothstep(0.62, 0.99, p));
            (
                [bhx, bhy, rad, 1.0],
                [hx, hy, transit, 0.0],
                [0.0, 0.0, wind, 0.0],
                [1.0, 0.0, life, 0.0],
            )
        };

        Self {
            viewport: u.viewport,
            window_rect: u.window_rect,
            timing: u.timing,
            style_a: u.style_a,
            style_b: u.style_b,
            style_c: u.style_c,
            domain: u.origin,
            step: [dt, prev_smoke, grid_w as f32, grid_h as f32],
            dirty: [dirty_origin[0], dirty_origin[1], shift[0], shift[1]],
            body,
            head,
            motion,
            flow,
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

struct SmokeFluidState {
    w: u32,
    h: u32,
    vel: [FieldTex; 2],
    dye: [FieldTex; 2],
    age: [FieldTex; 2],
    pred_dye: FieldTex,
    pred_age: FieldTex,
    pressure: [FieldTex; 2],
    div: FieldTex,
    ubuf: wgpu::Buffer,
    vel_bg: [wgpu::BindGroup; 2],
    div_bg: wgpu::BindGroup,
    pres_bg: [wgpu::BindGroup; 2],
    proj_bg: [wgpu::BindGroup; 2],
    advect_bg: [wgpu::BindGroup; 2],
    dye_bg: [wgpu::BindGroup; 2],
    comp_bg: [wgpu::BindGroup; 2],
    window_id: u64,
    dye_idx: usize,
    prev_smoke: f32,
    prev_domain_xy: [f32; 2],
    last_seed: f32,
    last_elapsed: f32,
    needs_clear: bool,
}

impl SmokeFluidState {
    #[allow(clippy::too_many_arguments)]
    fn new(
        device: &wgpu::Device,
        renderer: &SmokeFluidRenderer,
        domain_xy: [f32; 2],
        domain_w: f32,
        domain_h: f32,
        seed: f32,
        window_id: u64,
        window_view: &wgpu::TextureView,
    ) -> Self {
        let (w, h) = choose_grid(domain_w, domain_h, renderer.quality.grid_max);
        let vel = [
            FieldTex::new(device, "smoke_vel_0", w, h),
            FieldTex::new(device, "smoke_vel_1", w, h),
        ];
        let dye = [
            FieldTex::new(device, "smoke_dye_0", w, h),
            FieldTex::new(device, "smoke_dye_1", w, h),
        ];
        let age = [
            FieldTex::new(device, "smoke_age_0", w, h),
            FieldTex::new(device, "smoke_age_1", w, h),
        ];
        let pred_dye = FieldTex::new(device, "smoke_pred_dye", w, h);
        let pred_age = FieldTex::new(device, "smoke_pred_age", w, h);
        let pressure = [
            FieldTex::new(device, "smoke_pres_0", w, h),
            FieldTex::new(device, "smoke_pres_1", w, h),
        ];
        let div = FieldTex::new(device, "smoke_div", w, h);

        let ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("smoke_uniforms"),
            contents: bytemuck::bytes_of(&SmokeUniforms::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let make_vel_bg = |slot: usize| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("smoke_vel_bg"),
                layout: &renderer.vel_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&vel[0].view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&dye[slot].view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&age[slot].view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&renderer.noise_view) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&renderer.clamp_sampler) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(&renderer.noise_sampler) },
                ],
            })
        };
        let vel_bg = [make_vel_bg(0), make_vel_bg(1)];

        let div_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("smoke_div_bg"),
            layout: &renderer.div_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&vel[1].view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&renderer.clamp_sampler) },
            ],
        });

        let make_pres_bg = |slot: usize| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("smoke_pres_bg"),
                layout: &renderer.pres_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&pressure[slot].view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&div.view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&renderer.clamp_sampler) },
                ],
            })
        };
        let pres_bg = [make_pres_bg(0), make_pres_bg(1)];

        let make_proj_bg = |slot: usize| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("smoke_proj_bg"),
                layout: &renderer.proj_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&vel[1].view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&pressure[slot].view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&renderer.clamp_sampler) },
                ],
            })
        };
        let proj_bg = [make_proj_bg(0), make_proj_bg(1)];

        let make_advect_bg = |slot: usize| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("smoke_advect_bg"),
                layout: &renderer.advect_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&vel[0].view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&dye[slot].view) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&age[slot].view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&renderer.clamp_sampler) },
                ],
            })
        };
        let advect_bg = [make_advect_bg(0), make_advect_bg(1)];

        let dye_bg = build_dye_bgs(
            device,
            &renderer.dye_bgl,
            &renderer.noise_view,
            &renderer.clamp_sampler,
            &renderer.noise_sampler,
            &ubuf,
            &vel[0].view,
            &dye,
            &age,
            &pred_dye.view,
            &pred_age.view,
            window_view,
        );
        let comp_bg = build_comp_bgs(
            device,
            &renderer.comp_bgl,
            &renderer.noise_view,
            &renderer.clamp_sampler,
            &renderer.noise_sampler,
            &ubuf,
            &vel[0].view,
            &dye,
            &age,
            window_view,
        );

        Self {
            w,
            h,
            vel,
            dye,
            age,
            pred_dye,
            pred_age,
            pressure,
            div,
            ubuf,
            vel_bg,
            div_bg,
            pres_bg,
            proj_bg,
            advect_bg,
            dye_bg,
            comp_bg,
            window_id,
            dye_idx: 0,
            prev_smoke: 0.0,
            prev_domain_xy: domain_xy,
            last_seed: seed,
            last_elapsed: 0.0,
            needs_clear: true,
        }
    }

    fn matches(&self, domain_w: f32, domain_h: f32, seed: f32, elapsed: f32, grid_max: u32) -> bool {
        let (w, h) = choose_grid(domain_w, domain_h, grid_max);
        self.w == w
            && self.h == h
            && (self.last_seed - seed).abs() < 1e-4
            && elapsed + 1e-5 >= self.last_elapsed
    }
}

#[allow(clippy::too_many_arguments)]
fn build_dye_bgs(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    noise_view: &wgpu::TextureView,
    clamp_sampler: &wgpu::Sampler,
    noise_sampler: &wgpu::Sampler,
    ubuf: &wgpu::Buffer,
    vel0: &wgpu::TextureView,
    dye: &[FieldTex; 2],
    age: &[FieldTex; 2],
    pred_dye: &wgpu::TextureView,
    pred_age: &wgpu::TextureView,
    window_view: &wgpu::TextureView,
) -> [wgpu::BindGroup; 2] {
    let make = |slot: usize| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("smoke_dye_bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(vel0) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&dye[slot].view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&age[slot].view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(pred_dye) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(pred_age) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(window_view) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(noise_view) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::Sampler(clamp_sampler) },
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::Sampler(noise_sampler) },
            ],
        })
    };
    [make(0), make(1)]
}

#[allow(clippy::too_many_arguments)]
fn build_comp_bgs(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    noise_view: &wgpu::TextureView,
    clamp_sampler: &wgpu::Sampler,
    noise_sampler: &wgpu::Sampler,
    ubuf: &wgpu::Buffer,
    vel0: &wgpu::TextureView,
    dye: &[FieldTex; 2],
    age: &[FieldTex; 2],
    window_view: &wgpu::TextureView,
) -> [wgpu::BindGroup; 2] {
    let make = |slot: usize| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("smoke_comp_bg"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(window_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&dye[slot].view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(vel0) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&age[slot].view) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(noise_view) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(clamp_sampler) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(noise_sampler) },
            ],
        })
    };
    [make(0), make(1)]
}

fn choose_grid(domain_w: f32, domain_h: f32, grid_max: u32) -> (u32, u32) {
    let gm = grid_max.max(48) as f32;
    let dw = domain_w.max(64.0);
    let dh = domain_h.max(64.0);
    if dw >= dh {
        let w = gm as u32;
        let h = ((gm * dh / dw).round() as u32).clamp(24, gm as u32);
        (w, h)
    } else {
        let h = gm as u32;
        let w = ((gm * dw / dh).round() as u32).clamp(24, gm as u32);
        (w, h)
    }
}

fn build_noise_3d(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let n = NOISE_SIZE;
    let mut data = vec![0u8; (n * n * n) as usize];
    // xorshift32 sequence matching Hyprimate `SmokeMaterial.cpp`.
    let mut state: u32 = 0x6D2B_79F5;
    for slot in &mut data {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        *slot = (state >> 24) as u8;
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
    quality: SmokeQuality,
    noise_view: wgpu::TextureView,
    clamp_sampler: wgpu::Sampler,
    noise_sampler: wgpu::Sampler,
    vel_bgl: wgpu::BindGroupLayout,
    vel_pipe: wgpu::RenderPipeline,
    div_bgl: wgpu::BindGroupLayout,
    div_pipe: wgpu::RenderPipeline,
    pres_bgl: wgpu::BindGroupLayout,
    pres_pipe: wgpu::RenderPipeline,
    proj_bgl: wgpu::BindGroupLayout,
    proj_pipe: wgpu::RenderPipeline,
    advect_bgl: wgpu::BindGroupLayout,
    advect_pipe: wgpu::RenderPipeline,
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
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        overlay_format: wgpu::TextureFormat,
        quality: SmokeQuality,
    ) -> Self {
        let noise_view = build_noise_3d(device, queue);
        // Clamp-to-edge sampler for ALL 2D fluid fields and window snapshots so edges never wrap.
        let clamp_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("smoke_clamp_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        // Periodic repeat sampler reserved strictly for the 3D tileable noise volume.
        let noise_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("smoke_noise_sampler"),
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
                sampler_entry(6),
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

        let advect_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("smoke_advect_bgl"),
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
                tex2d_entry(1),
                tex2d_entry(2),
                tex2d_entry(3),
                sampler_entry(4),
            ],
        });
        let advect_pipe = build_fullscreen_pipe(
            device,
            "smoke_advect",
            SMOKE_ADVECT_WGSL,
            &advect_bgl,
            &[Some(float_target()), Some(float_target())],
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
                tex2d_entry(5),
                tex2d_entry(6),
                tex3d_entry(7),
                sampler_entry(8),
                sampler_entry(9),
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
                sampler_entry(7),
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
            quality,
            noise_view,
            clamp_sampler,
            noise_sampler,
            vel_bgl,
            vel_pipe,
            div_bgl,
            div_pipe,
            pres_bgl,
            pres_pipe,
            proj_bgl,
            proj_pipe,
            advect_bgl,
            advect_pipe,
            dye_bgl,
            dye_pipe,
            comp_bgl,
            comp_pipe,
            states: HashMap::new(),
        }
    }

    pub fn quality(&self) -> SmokeQuality {
        self.quality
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
    pub window_id: u64,
    pub dt_sec: f32,
    pub dirty_origin: [f32; 2],
    pub base_uniforms: EffectUniforms,
    pub window_view: &'a wgpu::TextureView,
}

impl SmokeFluidRenderer {
    pub fn step(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        input: SmokeStepInput<'_>,
    ) -> PreparedSmokeDraw {
        let SmokeStepInput {
            anim_id,
            window_id,
            dt_sec,
            dirty_origin,
            base_uniforms,
            window_view,
        } = input;
        let domain_xy = [base_uniforms.origin[0], base_uniforms.origin[1]];
        let domain_w = base_uniforms.origin[2].max(64.0);
        let domain_h = base_uniforms.origin[3].max(64.0);
        let seed = base_uniforms.timing[3];
        let elapsed = base_uniforms.timing[1];
        let cur_smoke = base_uniforms.style_b[1];
        let grid_max = self.quality.grid_max;
        let jacobi_iters = self.quality.jacobi_iters;

        let needs_new = self
            .states
            .get(&anim_id)
            .map(|s| !s.matches(domain_w, domain_h, seed, elapsed, grid_max))
            .unwrap_or(true);
        if needs_new {
            let st = SmokeFluidState::new(
                device,
                self,
                domain_xy,
                domain_w,
                domain_h,
                seed,
                window_id,
                window_view,
            );
            self.states.insert(anim_id, st);
        }

        let state = self.states.get_mut(&anim_id).expect("smoke state inserted");
        if state.window_id != window_id {
            state.dye_bg = build_dye_bgs(
                device,
                &self.dye_bgl,
                &self.noise_view,
                &self.clamp_sampler,
                &self.noise_sampler,
                &state.ubuf,
                &state.vel[0].view,
                &state.dye,
                &state.age,
                &state.pred_dye.view,
                &state.pred_age.view,
                window_view,
            );
            state.comp_bg = build_comp_bgs(
                device,
                &self.comp_bgl,
                &self.noise_view,
                &self.clamp_sampler,
                &self.noise_sampler,
                &state.ubuf,
                &state.vel[0].view,
                &state.dye,
                &state.age,
                window_view,
            );
            state.window_id = window_id;
        }

        // Reproject previous frame's fluid field when the window/domain translates during drags.
        let shift = if state.needs_clear {
            [0.0, 0.0]
        } else {
            [
                ((domain_xy[0] - state.prev_domain_xy[0]) / domain_w).clamp(-0.5, 0.5),
                ((domain_xy[1] - state.prev_domain_xy[1]) / domain_h).clamp(-0.5, 0.5),
            ]
        };
        state.prev_domain_xy = domain_xy;
        state.last_elapsed = elapsed;

        let prev_smoke = if state.needs_clear { 0.0 } else { state.prev_smoke };
        let su = SmokeUniforms::from_effect(
            base_uniforms,
            dt_sec,
            prev_smoke,
            state.w,
            state.h,
            dirty_origin,
            shift,
        );
        queue.write_buffer(&state.ubuf, 0, bytemuck::bytes_of(&su));

        let read_dye = state.dye_idx;
        let write_dye = 1 - read_dye;

        if state.needs_clear {
            for target in [
                &state.vel[0].view,
                &state.dye[read_dye].view,
                &state.age[read_dye].view,
                &state.pressure[0].view,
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

        // 1. Velocity advection + boiling body circulation + curl turbulence + clamped vorticity.
        run_fs_pass(encoder, "smoke_vel_pass", &state.vel[1].view, &self.vel_pipe, &state.vel_bg[read_dye]);

        // 2. Divergence.
        run_fs_pass(encoder, "smoke_div_pass", &state.div.view, &self.div_pipe, &state.div_bg);

        // 3. Even-count Jacobi pressure solve so warm-start stays aligned across frames.
        let mut p_idx = 0usize;
        for _ in 0..jacobi_iters {
            let p_dst = 1 - p_idx;
            run_fs_pass(
                encoder,
                "smoke_pres_pass",
                &state.pressure[p_dst].view,
                &self.pres_pipe,
                &state.pres_bg[p_idx],
            );
            p_idx = p_dst;
        }

        // 4. Incompressible projection -> vel[0].
        run_fs_pass(encoder, "smoke_proj_pass", &state.vel[0].view, &self.proj_pipe, &state.proj_bg[p_idx]);

        // 5. Semi-Lagrangian prediction pass for true MacCormack advection.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("smoke_advect_pass"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: &state.pred_dye.view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: &state.pred_age.view,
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
            pass.set_pipeline(&self.advect_pipe);
            pass.set_bind_group(0, &state.advect_bg[read_dye], &[]);
            pass.draw(0..3, 0..1);
        }

        // 6. Clamped MacCormack dye + age advection seeded from the window snapshot.
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("smoke_dye_pass"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: &state.dye[write_dye].view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: &state.age[write_dye].view,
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
            pass.set_bind_group(0, &state.dye_bg[read_dye], &[]);
            pass.draw(0..3, 0..1);
        }
        state.dye_idx = write_dye;
        state.prev_smoke = cur_smoke;

        PreparedSmokeDraw {
            bind_group: state.comp_bg[write_dye].clone(),
        }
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
