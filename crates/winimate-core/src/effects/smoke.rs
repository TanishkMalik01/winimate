use crate::config::SmokeConfig;
use crate::effect::{
    EffectFrameData, EffectUniforms, MeshVertex, Phase, ShaderKind, WindowEffect, WindowRect,
};
use crate::effects::{build_grid_indices, smoothstep};
use crate::rng::Rng;

const CLOSE_RESIDUAL_SECONDS: f32 = 0.55;
const MOVE_RESIDUAL_SECONDS: f32 = 0.65;

/// Transition and drag/move state matching Hyprimate's Apache-2.0 `Smoke.cpp`
/// that drives the multi-pass GPU Eulerian fluid simulation inside `winimate-render`.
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
    moving: bool,
    move_vel: [f32; 2],
    move_smoke: f32,
    vertices: Vec<MeshVertex>,
    indices: Vec<u32>,
}

impl SmokeEffect {
    pub fn new(phase: Phase, rect: WindowRect, cfg: &SmokeConfig, seed: u64) -> Self {
        let mut rng = Rng::new(seed ^ 0x5A0C_E123);
        let closing = phase.is_closing();
        let moving = phase.is_moving();
        let duration = if closing {
            cfg.close_duration_ms
        } else {
            cfg.open_duration_ms
        } as f32
            / 1000.0;

        let domain = Self::domain_for(rect, [0.0, 0.0]);
        let variation = cfg.variation.clamp(0.0, 1.0);
        let seed_f = rng.range(0.0, 1.0) * variation;
        let ox = 0.5 + rng.range(-0.28, 0.28) * variation;
        let oy = 0.5 + rng.range(-0.22, 0.22) * variation;

        let mut effect = Self {
            phase,
            rect,
            domain,
            duration: duration.max(0.15),
            elapsed: 0.0,
            residual: if closing {
                CLOSE_RESIDUAL_SECONDS
            } else if moving {
                MOVE_RESIDUAL_SECONDS
            } else {
                0.2
            },
            seed: seed_f,
            origin_uv: [ox, oy],
            strength: cfg.strength.clamp(0.0, 1.5),
            turbulence: cfg.turbulence.clamp(0.0, 1.0),
            trail: cfg.trail.clamp(0.0, 1.0),
            density: cfg.density.clamp(0.25, 2.0),
            variation,
            moving,
            move_vel: [0.0, 0.0],
            move_smoke: if moving { 0.35 } else { 0.0 },
            vertices: Vec::with_capacity(4),
            indices: build_grid_indices(1, 1),
        };
        effect.rebuild_quad();
        effect
    }

    fn domain_for(rect: WindowRect, vel: [f32; 2]) -> WindowRect {
        let min_d = rect.w.min(rect.h);
        let pad_x = (min_d * 0.28).clamp(72.0, 140.0);
        let pad_top = (min_d * 0.40).clamp(96.0, 190.0);
        let pad_bottom = (min_d * 0.22).clamp(56.0, 110.0);
        // Shift domain slightly toward trailing wake during drags.
        let wake_x = (-vel[0] * 0.05).clamp(-96.0, 96.0);
        let wake_y = (-vel[1] * 0.05).clamp(-96.0, 96.0);
        let mut d = rect.expanded(pad_x, pad_top, pad_bottom);
        d.x += wake_x;
        d.y += wake_y;
        d
    }

    fn rebuild_quad(&mut self) {
        self.vertices.clear();
        let d = self.domain;
        let s = self.seed;
        self.vertices.extend_from_slice(&[
            MeshVertex { pos: [d.x, d.y, 0.0], _pad0: 0.0, uv: [0.0, 0.0], normal_xy: [0.0, 0.0], params: [0.0, 0.0, 0.0, s] },
            MeshVertex { pos: [d.x + d.w, d.y, 0.0], _pad0: 0.0, uv: [1.0, 0.0], normal_xy: [0.0, 0.0], params: [1.0, 0.0, 0.0, s] },
            MeshVertex { pos: [d.x, d.y + d.h, 0.0], _pad0: 0.0, uv: [0.0, 1.0], normal_xy: [0.0, 0.0], params: [0.0, 1.0, 0.0, s] },
            MeshVertex { pos: [d.x + d.w, d.y + d.h, 0.0], _pad0: 0.0, uv: [1.0, 1.0], normal_xy: [0.0, 0.0], params: [1.0, 1.0, 0.0, s] },
        ]);
    }
}

impl WindowEffect for SmokeEffect {
    fn style(&self) -> crate::config::EffectStyle {
        crate::config::EffectStyle::Smoke
    }

    fn phase(&self) -> Phase {
        self.phase
    }

    fn on_move(&mut self, new_rect: WindowRect, dt_sec: f32) {
        let dt = dt_sec.max(0.004);
        let vx = ((new_rect.x - self.rect.x) / dt).clamp(-3200.0, 3200.0);
        let vy = ((new_rect.y - self.rect.y) / dt).clamp(-3200.0, 3200.0);
        self.move_vel[0] += (vx - self.move_vel[0]) * 0.45;
        self.move_vel[1] += (vy - self.move_vel[1]) * 0.45;
        self.rect = new_rect;
        self.domain = Self::domain_for(new_rect, self.move_vel);
        self.rebuild_quad();
        self.moving = true;
        self.residual = MOVE_RESIDUAL_SECONDS;
    }

    fn end_move(&mut self) {
        self.moving = false;
    }

    fn step(&mut self, dt_sec: f32) -> bool {
        let dt = dt_sec.clamp(0.0, 0.05);
        self.elapsed += dt;

        if self.phase.is_moving() {
            let speed = (self.move_vel[0].hypot(self.move_vel[1]) * self.strength).clamp(0.0, 3000.0);
            let target_smoke = if self.moving {
                smoothstep(30.0, 420.0, speed).max(0.28)
            } else {
                0.0
            };
            let tau = if target_smoke > self.move_smoke { 0.08 } else { 0.24 };
            self.move_smoke += (target_smoke - self.move_smoke) * (1.0 - (-dt / tau).exp());
            let damp = (-dt * 5.0).exp();
            self.move_vel[0] *= damp;
            self.move_vel[1] *= damp;
            if !self.moving && self.move_smoke < 0.02 {
                self.residual = (self.residual - dt).max(0.0);
            }
            self.domain = Self::domain_for(self.rect, self.move_vel);
            self.rebuild_quad();
            return self.moving || self.residual > 0.0;
        }

        if self.elapsed >= self.duration {
            self.residual = (self.residual - dt).max(0.0);
        }
        self.elapsed < self.duration || self.residual > 0.0
    }

    fn progress(&self) -> f32 {
        if self.phase.is_moving() {
            self.move_smoke.clamp(0.0, 1.0)
        } else {
            (self.elapsed / self.duration).clamp(0.0, 1.0)
        }
    }

    fn bounds(&self) -> WindowRect {
        self.domain
    }

    fn frame_data(&self, viewport_w: f32, viewport_h: f32) -> EffectFrameData<'_> {
        let vw = viewport_w.max(1.0);
        let vh = viewport_h.max(1.0);
        let p = self.progress();
        let closing = self.phase.is_closing();
        let moving = self.phase.is_moving();
        let residual_max = if closing {
            CLOSE_RESIDUAL_SECONDS
        } else if moving {
            MOVE_RESIDUAL_SECONDS
        } else {
            0.2
        };
        let res_ratio = (self.residual / residual_max).clamp(0.0, 1.0);

        let smoke_amt = if moving {
            self.move_smoke.clamp(0.0, 1.0)
        } else if closing {
            smoothstep(0.0, 0.62, p)
        } else {
            1.0 - ((p - 0.32) / 0.68).clamp(0.0, 1.0)
        };
        let fade = if moving {
            smoothstep(0.0, 0.45, res_ratio)
        } else if self.elapsed < self.duration {
            1.0
        } else {
            smoothstep(0.0, 0.55, res_ratio)
        };
        let presence = if moving {
            if self.moving { 1.0 } else { 0.0 }
        } else if closing {
            1.0 - smoothstep(0.55, 1.0, p)
        } else {
            smoothstep(0.0, 0.38, p)
        };
        let mode = if moving { 2.0 } else if closing { 1.0 } else { 0.0 };
        let order = if closing { 1.0 } else { -1.0 };
        let (c0, c1) = if moving {
            ((self.move_vel[0] / 2000.0).clamp(-1.5, 1.5), (self.move_vel[1] / 2000.0).clamp(-1.5, 1.5))
        } else {
            (self.origin_uv[0], self.origin_uv[1])
        };

        EffectFrameData {
            shader: ShaderKind::Smoke,
            uniforms: EffectUniforms {
                viewport: [vw, vh, 1.0 / vw, 1.0 / vh],
                window_rect: [self.rect.x, self.rect.y, self.rect.w, self.rect.h],
                timing: [p, self.elapsed, mode, self.seed],
                style_a: [self.strength, self.turbulence, self.trail, self.density],
                style_b: [self.variation, smoke_amt, presence, fade],
                style_c: [c0, c1, order, res_ratio],
                origin: [self.domain.x, self.domain.y, self.domain.w, self.domain.h],
            },
            vertices: &self.vertices,
            indices: &self.indices,
            particles: &[],
        }
    }
}
