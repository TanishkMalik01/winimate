use bytemuck::{Pod, Zeroable};

use crate::config::{Config, EffectStyle};
use crate::effects;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Open,
    Close,
    Minimize,
    Restore,
    Move,
}

impl Phase {
    pub fn is_closing(self) -> bool {
        matches!(self, Phase::Close | Phase::Minimize)
    }

    pub fn is_moving(self) -> bool {
        matches!(self, Phase::Move)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShaderKind {
    Burn,
    Cloth,
    Smoke,
    Swarm,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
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

    pub fn expanded(self, pad_x: f32, pad_top: f32, pad_bottom: f32) -> Self {
        Self {
            x: self.x - pad_x,
            y: self.y - pad_top,
            w: (self.w + pad_x * 2.0).max(1.0),
            h: (self.h + pad_top + pad_bottom).max(1.0),
            dpi_scale: self.dpi_scale,
        }
    }

    pub fn union(self, other: Self) -> Self {
        let min_x = self.x.min(other.x);
        let min_y = self.y.min(other.y);
        let max_x = (self.x + self.w).max(other.x + other.w);
        let max_y = (self.y + self.h).max(other.y + other.h);
        Self {
            x: min_x,
            y: min_y,
            w: (max_x - min_x).max(1.0),
            h: (max_y - min_y).max(1.0),
            dpi_scale: self.dpi_scale.max(other.dpi_scale),
        }
    }

    pub fn clamp_to(self, bounds: Self) -> Self {
        let bx0 = bounds.x;
        let by0 = bounds.y;
        let bx1 = bounds.x + bounds.w;
        let by1 = bounds.y + bounds.h;
        let x0 = self.x.clamp(bx0, bx1);
        let y0 = self.y.clamp(by0, by1);
        let x1 = (self.x + self.w).clamp(x0, bx1);
        let y1 = (self.y + self.h).clamp(y0, by1);
        Self {
            x: x0,
            y: y0,
            w: (x1 - x0).max(1.0),
            h: (y1 - y0).max(1.0),
            dpi_scale: self.dpi_scale,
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
    pub params: [f32; 4], // effect-specific payload
}

/// Per-instance data for particle / debris / creature quads (64 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct ParticleInstance {
    pub pos_size: [f32; 4], // [x, y, size_x, size_y] in overlay space
    pub vel_rot: [f32; 4],  // [vx, vy, rotation_rad, kind_or_sprite_id]
    pub color: [f32; 4],    // premultiplied RGBA or material params
    pub extra: [f32; 4],    // [uv_x, uv_y, uv_w/age, uv_h/seed]
}

/// Shared uniform block uploaded per active animation draw call (112 bytes, 16-byte aligned).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct EffectUniforms {
    pub viewport: [f32; 4],    // [w, h, 1/w, 1/h]
    pub window_rect: [f32; 4], // [x, y, w, h]
    pub timing: [f32; 4],      // [progress, elapsed_sec, mode(0=open,1=close,2=move), seed]
    pub style_a: [f32; 4],
    pub style_b: [f32; 4],
    pub style_c: [f32; 4],
    pub origin: [f32; 4],      // [dirty_origin_x, dirty_origin_y, dt_sec, 0]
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
    /// Bounding rectangle in desktop pixels including particles, wake, and drape spread.
    fn bounds(&self) -> WindowRect;
    fn frame_data(&self, viewport_w: f32, viewport_h: f32) -> EffectFrameData<'_>;
    /// Updates target geometry while dragging a window live.
    fn on_move(&mut self, _new_rect: WindowRect, _dt_sec: f32) {}
    /// Signals that the user stopped dragging so the effect can settle cleanly.
    fn end_move(&mut self) {}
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
