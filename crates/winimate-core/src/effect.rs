use bytemuck::{Pod, Zeroable};

use crate::config::{Config, EffectStyle};
use crate::effects;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Open,
    Close,
    Minimize,
    Restore,
}

impl Phase {
    pub fn is_closing(self) -> bool {
        matches!(self, Phase::Close | Phase::Minimize)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShaderKind {
    Burn,
    Cloth,
    Smoke,
    Swarm,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct WindowRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub dpi_scale: f32,
}

impl WindowRect {
    pub fn new(x: f32, y: f32, w: f32, h: f32, dpi_scale: f32) -> Self {
        Self {
            x,
            y,
            w: w.max(1.0),
            h: h.max(1.0),
            dpi_scale: dpi_scale.max(0.5),
        }
    }
}

/// Vertex layout shared by all mesh-based window effects (48 bytes, 16-byte aligned).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct MeshVertex {
    pub pos: [f32; 3],
    pub _pad0: f32,
    pub uv: [f32; 2],
    pub normal_xy: [f32; 2],
    pub params: [f32; 4], // [alpha_or_mask, heat_or_shade, normal_z_or_rim, seed]
}

/// Per-instance data for additive/premultiplied particle quads (64 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct ParticleInstance {
    pub pos_size: [f32; 4], // [x, y, size_x, size_y] in overlay pixel coords
    pub vel_rot: [f32; 4],  // [vx, vy, rotation_rad, sprite_id]
    pub color: [f32; 4],    // premultiplied RGBA
    pub extra: [f32; 4],    // [uv_x, uv_y, uv_w, uv_h] or effect-specific payload
}

/// Shared uniform block uploaded per active animation draw call (96 bytes, 16-byte aligned).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct EffectUniforms {
    pub viewport: [f32; 4],    // [w, h, 1/w, 1/h]
    pub window_rect: [f32; 4], // [x, y, w, h]
    pub timing: [f32; 4],      // [progress, elapsed_sec, closing(0|1), seed]
    pub style_a: [f32; 4],
    pub style_b: [f32; 4],
    pub style_c: [f32; 4],
}

pub struct EffectFrameData<'a> {
    pub shader: ShaderKind,
    pub uniforms: EffectUniforms,
    pub vertices: &'a [MeshVertex],
    pub indices: &'a [u32],
    pub particles: &'a [ParticleInstance],
}

pub trait WindowEffect: Send {
    fn style(&self) -> EffectStyle;
    fn phase(&self) -> Phase;
    /// Advances simulation by `dt_sec`. Returns `true` while the animation should keep rendering.
    fn step(&mut self, dt_sec: f32) -> bool;
    fn progress(&self) -> f32;
    fn frame_data(&self, viewport_w: f32, viewport_h: f32) -> EffectFrameData<'_>;
}

pub fn create_effect(
    style: EffectStyle,
    phase: Phase,
    rect: WindowRect,
    config: &Config,
    seed: u64,
) -> Box<dyn WindowEffect> {
    match style {
        EffectStyle::Burn => Box::new(effects::burn::BurnEffect::new(phase, rect, &config.burn, seed)),
        EffectStyle::Cloth => Box::new(effects::cloth::ClothEffect::new(phase, rect, &config.cloth, seed)),
        EffectStyle::Smoke => Box::new(effects::smoke::SmokeEffect::new(phase, rect, &config.smoke, seed)),
        EffectStyle::Swarm => Box::new(effects::swarm::SwarmEffect::new(phase, rect, &config.swarm, seed)),
    }
}
