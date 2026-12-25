use glam::Vec2;

use crate::config::SmokeConfig;
use crate::effect::{
    EffectFrameData, EffectUniforms, MeshVertex, ParticleInstance, Phase, ShaderKind, WindowEffect,
    WindowRect,
};
use crate::effects::{build_grid_indices, smoothstep};
use crate::rng::Rng;

const COLS: usize = 24;
const ROWS: usize = 18;

struct Wisp {
    pos: Vec2,
    vel: Vec2,
    life: f32,
    max_life: f32,
    size: f32,
    rot: f32,
    tone: f32,
}

/// Curl-advected window dissolve with buoyant billowing smoke wisps.
pub struct SmokeEffect {
    phase: Phase,
    rect: WindowRect,
    duration: f32,
    elapsed: f32,
    seed_f: f32,
    strength: f32,
    turbulence: f32,
    density: f32,
    rng: Rng,
    vertices: Vec<MeshVertex>,
    indices: Vec<u32>,
    wisps: Vec<Wisp>,
    particles: Vec<ParticleInstance>,
    spawn_acc: f32,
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

        let mut effect = Self {
            phase,
            rect,
            duration: duration.max(0.15),
            elapsed: 0.0,
            seed_f: rng.range(0.0, 50.0),
            strength: cfg.strength.clamp(0.0, 2.0),
            turbulence: cfg.turbulence.clamp(0.0, 2.0),
            density: cfg.density.clamp(0.1, 2.0),
            rng,
            vertices: Vec::with_capacity((COLS + 1) * (ROWS + 1)),
            indices: build_grid_indices(COLS, ROWS),
            wisps: Vec::with_capacity(260),
            particles: Vec::with_capacity(260),
            spawn_acc: 0.0,
        };
        effect.rebuild(0.0);
        effect
    }

    fn curl_offset(&self, u: f32, v: f32, amt: f32) -> Vec2 {
        let t = self.elapsed * 2.2 + self.seed_f;
        let dx = (v * 7.5 + t).sin() * 0.65 + (u * 13.0 - t * 1.4).cos() * 0.35;
        let dy = (u * 6.5 - t * 0.9).cos() * 0.65 - (v * 11.0 + t).sin() * 0.35;
        let rise = -amt * 48.0 * self.strength;
        Vec2::new(
            dx * 34.0 * amt * self.turbulence,
            dy * 24.0 * amt * self.turbulence + rise,
        )
    }

    fn rebuild(&mut self, progress: f32) {
        self.vertices.clear();
        let closing = self.phase.is_closing();
        let dissolve = if closing { progress } else { 1.0 - progress };

        for gy in 0..=ROWS {
            let v = gy as f32 / ROWS as f32;
            for gx in 0..=COLS {
                let u = gx as f32 / COLS as f32;
                let amt = dissolve * dissolve * (0.4 + 0.6 * (1.0 - v));
                let offset = self.curl_offset(u, v, amt);
                let alpha = (1.0 - smoothstep(0.08, 0.95, dissolve)).clamp(0.0, 1.0);
                self.vertices.push(MeshVertex {
                    pos: [
                        self.rect.x + u * self.rect.w + offset.x,
                        self.rect.y + v * self.rect.h + offset.y,
                        0.0,
                    ],
                    _pad0: 0.0,
                    uv: [u, v],
                    normal_xy: [offset.x * 0.01, offset.y * 0.01],
                    params: [alpha, dissolve, 0.0, self.seed_f],
                });
            }
        }

        self.particles.clear();
        for wisp in &self.wisps {
            let t = (wisp.life / wisp.max_life).clamp(0.0, 1.0);
            let env = smoothstep(0.0, 0.22, t) * (1.0 - smoothstep(0.45, 1.0, t));
            let a = (env * 0.42 * self.density).clamp(0.0, 0.65);
            let lum = wisp.tone;
            self.particles.push(ParticleInstance {
                pos_size: [
                    wisp.pos.x,
                    wisp.pos.y,
                    wisp.size * (0.85 + t * 1.15),
                    wisp.size * (0.85 + t * 1.15),
                ],
                vel_rot: [wisp.vel.x, wisp.vel.y, wisp.rot + t * 0.8, 0.0],
                color: [lum * a, lum * a, (lum * 1.04).min(1.0) * a, a],
                extra: [t, wisp.tone, 0.0, 0.0],
            });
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
        let p = self.progress();

        if p < 0.88 {
            let rate = 110.0 * self.density * (1.0 - p * 0.55);
            self.spawn_acc += rate * dt;
            while self.spawn_acc >= 1.0 && self.wisps.len() < 240 {
                self.spawn_acc -= 1.0;
                let u = self.rng.next_f32();
                let v = self.rng.next_f32();
                let base_size = (self.rect.w.min(self.rect.h) * self.rng.range(0.09, 0.22))
                    .clamp(36.0, 180.0);
                self.wisps.push(Wisp {
                    pos: Vec2::new(self.rect.x + u * self.rect.w, self.rect.y + v * self.rect.h),
                    vel: Vec2::new(
                        self.rng.range(-48.0, 48.0) * self.turbulence,
                        -self.rng.range(45.0, 155.0) * self.strength,
                    ),
                    life: 0.0,
                    max_life: self.rng.range(0.45, 0.95),
                    size: base_size,
                    rot: self.rng.range(0.0, std::f32::consts::TAU),
                    tone: self.rng.range(0.70, 0.90),
                });
            }
        }

        for wisp in &mut self.wisps {
            wisp.life += dt;
            let swirl = (wisp.pos.y * 0.015 + self.elapsed * 3.0 + self.seed_f).sin()
                * 85.0
                * self.turbulence;
            wisp.vel.x += swirl * dt;
            wisp.vel *= 1.0 - (0.9 * dt).min(0.35);
            wisp.pos += wisp.vel * dt;
        }
        self.wisps.retain(|w| w.life < w.max_life);

        self.rebuild(p);
        self.elapsed < self.duration || !self.wisps.is_empty()
    }

    fn progress(&self) -> f32 {
        (self.elapsed / self.duration).clamp(0.0, 1.0)
    }

    fn frame_data(&self, viewport_w: f32, viewport_h: f32) -> EffectFrameData<'_> {
        let vw = viewport_w.max(1.0);
        let vh = viewport_h.max(1.0);
        EffectFrameData {
            shader: ShaderKind::Smoke,
            uniforms: EffectUniforms {
                viewport: [vw, vh, 1.0 / vw, 1.0 / vh],
                window_rect: [self.rect.x, self.rect.y, self.rect.w, self.rect.h],
                timing: [
                    self.progress(),
                    self.elapsed,
                    if self.phase.is_closing() { 1.0 } else { 0.0 },
                    self.seed_f,
                ],
                style_a: [self.strength, self.turbulence, self.density, 0.0],
                style_b: [0.0; 4],
                style_c: [0.0; 4],
            },
            vertices: &self.vertices,
            indices: &self.indices,
            particles: &self.particles,
        }
    }
}
