use crate::config::SmokeConfig;
use crate::effect::{
    EffectFrameData, EffectUniforms, MeshVertex, Phase, ShaderKind, WindowEffect, WindowRect,
};
use crate::effects::{build_grid_indices, smoothstep};
use crate::rng::Rng;

const CLOSE_RESIDUAL_SECONDS: f32 = 0.55;

/// Transition state matching Hyprimate's Apache-2.0 `Smoke.cpp` that drives
/// the multi-pass GPU Eulerian fluid simulation inside `winimate-render`.
pub struct SmokeEffect {
    phase: Phase,
    rect: WindowRect,
    domain: WindowRect,
    duration: f32,
    elapsed: f32,
    residual: f32,
    seed: f32,
    origin_uv: [f32; 2],
    strength: f32,
    turbulence: f32,
    trail: f32,
    density: f32,
    variation: f32,
    vertices: Vec<MeshVertex>,
    indices: Vec<u32>,
}

impl SmokeEffect {
    pub fn new(phase: Phase, rect: WindowRect, cfg: &SmokeConfig, seed: u64) -> Self {
        let mut rng = Rng::new(seed ^ 0x5A0C_E123);
        let closing = phase.is_closing();
        let duration = if closing {
            cfg.close_duration_ms
        } else {
            cfg.open_duration_ms
        } as f32
            / 1000.0;

        let pad_x = (rect.w.min(rect.h) * 0.42).clamp(110.0, 240.0);
        let pad_top = (rect.w.min(rect.h) * 0.58).clamp(150.0, 320.0);
        let pad_bottom = (rect.w.min(rect.h) * 0.36).clamp(90.0, 200.0);
        let domain = rect.expanded(pad_x, pad_top, pad_bottom);

        let variation = cfg.variation.clamp(0.0, 1.0);
        let seed_f = rng.range(0.0, 1.0) * variation;
        let ox = 0.5 + (rng.range(-0.28, 0.28)) * variation;
        let oy = 0.5 + (rng.range(-0.22, 0.22)) * variation;

        let vertices = vec![
            MeshVertex {
                pos: [domain.x, domain.y, 0.0],
                _pad0: 0.0,
                uv: [0.0, 0.0],
                normal_xy: [0.0, 0.0],
                params: [0.0, 0.0, 0.0, seed_f],
            },
            MeshVertex {
                pos: [domain.x + domain.w, domain.y, 0.0],
                _pad0: 0.0,
                uv: [1.0, 0.0],
                normal_xy: [0.0, 0.0],
                params: [1.0, 0.0, 0.0, seed_f],
            },
            MeshVertex {
                pos: [domain.x, domain.y + domain.h, 0.0],
                _pad0: 0.0,
                uv: [0.0, 1.0],
                normal_xy: [0.0, 0.0],
                params: [0.0, 1.0, 0.0, seed_f],
            },
            MeshVertex {
                pos: [domain.x + domain.w, domain.y + domain.h, 0.0],
                _pad0: 0.0,
                uv: [1.0, 1.0],
                normal_xy: [0.0, 0.0],
                params: [1.0, 1.0, 0.0, seed_f],
            },
        ];

        Self {
            phase,
            rect,
            domain,
            duration: duration.max(0.15),
            elapsed: 0.0,
            residual: if closing { CLOSE_RESIDUAL_SECONDS } else { 0.2 },
            seed: seed_f,
            origin_uv: [ox, oy],
            strength: cfg.strength.clamp(0.0, 1.5),
            turbulence: cfg.turbulence.clamp(0.0, 1.0),
            trail: cfg.trail.clamp(0.0, 1.0),
            density: cfg.density.clamp(0.25, 2.0),
            variation,
            vertices,
            indices: build_grid_indices(1, 1),
        }
    }
}

impl WindowEffect for SmokeEffect {
    fn style(&self) -> crate::config::EffectStyle {
        crate::config::EffectStyle::Smoke
    }

    fn phase(&self) -> Phase {
        self.phase
    }

    fn step(&mut self, dt_sec: f32) -> bool {
        let dt = dt_sec.clamp(0.0, 0.05);
        self.elapsed += dt;
        if self.elapsed >= self.duration {
            self.residual = (self.residual - dt).max(0.0);
        }
        self.elapsed < self.duration || self.residual > 0.0
    }

    fn progress(&self) -> f32 {
        (self.elapsed / self.duration).clamp(0.0, 1.0)
    }

    fn bounds(&self) -> WindowRect {
        self.domain
    }

    fn frame_data(&self, viewport_w: f32, viewport_h: f32) -> EffectFrameData<'_> {
        let vw = viewport_w.max(1.0);
        let vh = viewport_h.max(1.0);
        let p = self.progress();
        let closing = self.phase.is_closing();
        let residual_max = if closing { CLOSE_RESIDUAL_SECONDS } else { 0.2 };
        let res_ratio = (self.residual / residual_max).clamp(0.0, 1.0);

        // `smoke`: 0 = crisp solid window, 1 = fully converted into fluid smoke.
        let smoke_amt = if closing {
            smoothstep(0.0, 0.85, p)
        } else {
            1.0 - smoothstep(0.0, 0.92, p)
        };
        let fade = if self.elapsed < self.duration {
            1.0
        } else {
            smoothstep(0.0, 0.55, res_ratio)
        };
        let presence = if closing {
            if self.elapsed < self.duration {
                1.0
            } else {
                0.0
            }
        } else {
            1.0
        };
        // Window center offset to fluid-domain UV bounds passed inside style_c/origin.
        let order = if closing { 1.0 } else { -1.0 };

        EffectFrameData {
            shader: ShaderKind::Smoke,
            uniforms: EffectUniforms {
                viewport: [vw, vh, 1.0 / vw, 1.0 / vh],
                window_rect: [self.rect.x, self.rect.y, self.rect.w, self.rect.h],
                timing: [p, self.elapsed, if closing { 1.0 } else { 0.0 }, self.seed],
                style_a: [self.strength, self.turbulence, self.trail, self.density],
                style_b: [self.variation, smoke_amt, presence, fade],
                style_c: [self.origin_uv[0], self.origin_uv[1], order, res_ratio],
                origin: [self.domain.x, self.domain.y, self.domain.w, self.domain.h],
            },
            vertices: &self.vertices,
            indices: &self.indices,
            particles: &[],
        }
    }
}
