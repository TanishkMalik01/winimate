use glam::Vec2;

use crate::config::BurnConfig;
use crate::effect::{
    EffectFrameData, EffectUniforms, MeshVertex, ParticleInstance, Phase, ShaderKind, WindowEffect,
    WindowRect,
};
use crate::effects::{build_grid_indices, smoothstep};
use crate::rng::Rng;

const COLS: usize = 28;
const ROWS: usize = 20;

struct Ember {
    pos: Vec2,
    vel: Vec2,
    life: f32,
    max_life: f32,
    size: f32,
    seed: f32,
}

/// Asymmetric, randomized fire spread with curling edge mesh and rising ember particles.
pub struct BurnEffect {
    phase: Phase,
    rect: WindowRect,
    duration: f32,
    elapsed: f32,
    seed_f: f32,
    variation: f32,
    ember_density: f32,
    wind_strength: f32,
    gravity_strength: f32,
    origin_uv: Vec2,
    side_bias: f32,
    rng: Rng,
    vertices: Vec<MeshVertex>,
    indices: Vec<u32>,
    embers: Vec<Ember>,
    particles: Vec<ParticleInstance>,
    spawn_acc: f32,
}

impl BurnEffect {
    pub fn new(phase: Phase, rect: WindowRect, cfg: &BurnConfig, seed: u64) -> Self {
        let mut rng = Rng::new(seed ^ 0xB041_F12E);
        let closing = phase.is_closing();
        let duration = if closing {
            cfg.close_duration_ms
        } else {
            cfg.open_duration_ms
        } as f32
            / 1000.0;

        let variation = cfg.variation.clamp(0.0, 1.0);
        // Pick an asymmetric edge ignition point so one side consumes faster than the other.
        let origin_x = rng.range(0.05, 0.95);
        let origin_y = if closing {
            rng.range(0.65, 1.0)
        } else {
            rng.range(0.0, 1.0)
        };
        let side_bias = rng.range(-1.0, 1.0) * variation;
        let seed_f = rng.range(0.0, 50.0);

        let mut effect = Self {
            phase,
            rect,
            duration: duration.max(0.15),
            elapsed: 0.0,
            seed_f,
            variation,
            ember_density: cfg.ember_density.clamp(0.0, 2.0),
            wind_strength: cfg.wind_strength.clamp(0.0, 800.0),
            gravity_strength: cfg.gravity_strength.clamp(0.0, 1200.0),
            origin_uv: Vec2::new(origin_x, origin_y),
            side_bias,
            rng,
            vertices: Vec::with_capacity((COLS + 1) * (ROWS + 1)),
            indices: build_grid_indices(COLS, ROWS),
            embers: Vec::with_capacity(512),
            particles: Vec::with_capacity(512),
            spawn_acc: 0.0,
        };
        effect.rebuild_geometry(0.0);
        effect
    }

    fn burn_field(&self, u: f32, v: f32) -> f32 {
        let d = Vec2::new(u - self.origin_uv.x, (v - self.origin_uv.y) * 1.15).length();
        let max_d = 1.45;
        let base = d / max_d;
        // Side-to-side asymmetric spread + gentle multi-frequency wave.
        let tilt = (u - 0.5) * self.side_bias * 0.42;
        let wave = ((u * 9.0 + self.seed_f).sin() * (v * 7.0 - self.seed_f * 0.5).cos())
            * 0.08
            * (0.35 + self.variation);
        let ripple = ((u * 21.0 - v * 15.0 + self.seed_f * 1.7).sin()) * 0.03 * self.variation;
        (base + tilt + wave + ripple).clamp(0.0, 1.0)
    }

    fn rebuild_geometry(&mut self, progress: f32) {
        self.vertices.clear();
        let closing = self.phase.is_closing();
        let threshold = if closing {
            progress * 1.18 - 0.06
        } else {
            (1.0 - progress) * 1.18 - 0.06
        };

        for gy in 0..=ROWS {
            let v = gy as f32 / ROWS as f32;
            for gx in 0..=COLS {
                let u = gx as f32 / COLS as f32;
                let field = self.burn_field(u, v);
                // Distance past the active burn front (>0 means burned away, near 0 is glowing rim).
                let delta = threshold - field;
                let curl_band = smoothstep(-0.14, 0.03, delta);
                let lift = curl_band * 18.0 * (0.5 + 0.5 * self.variation);
                let sway = ((u * 12.0 + self.elapsed * 5.0 + self.seed_f).sin()) * curl_band * 5.0;

                let x = self.rect.x + u * self.rect.w + sway;
                let y = self.rect.y + v * self.rect.h - lift * (if closing { 1.0 } else { 0.4 });
                let z = curl_band * 0.25;

                // Keep field normalized inside params for the WGSL fragment shader.
                self.vertices.push(MeshVertex {
                    pos: [x, y, z],
                    _pad0: 0.0,
                    uv: [u, v],
                    normal_xy: [0.0, curl_band * 0.3],
                    params: [field, threshold, curl_band, self.seed_f],
                });
            }
        }

        self.particles.clear();
        for ember in &self.embers {
            let t = (ember.life / ember.max_life).clamp(0.0, 1.0);
            let fade = (1.0 - t) * (1.0 - t);
            // Hot core -> orange -> deep ember ash (premultiplied RGBA).
            let r = (1.0 * (1.0 - t * 0.25)) * fade;
            let g = (0.72 * (1.0 - t).powf(1.4) + 0.08) * fade;
            let b = (0.22 * (1.0 - t).powf(2.6)) * fade;
            let a = fade;
            self.particles.push(ParticleInstance {
                pos_size: [ember.pos.x, ember.pos.y, ember.size, ember.size],
                vel_rot: [ember.vel.x, ember.vel.y, ember.seed, 0.0],
                color: [r, g, b, a],
                extra: [t, ember.seed, 0.0, 0.0],
            });
        }
    }

    fn spawn_embers(&mut self, dt: f32, progress: f32) {
        if self.ember_density <= 0.01 || progress > 0.96 {
            return;
        }
        let closing = self.phase.is_closing();
        let threshold = if closing {
            progress * 1.18 - 0.06
        } else {
            (1.0 - progress) * 1.18 - 0.06
        };
        let target_rate = 180.0 * self.ember_density * (1.0 - progress * 0.35);
        self.spawn_acc += target_rate * dt;

        while self.spawn_acc >= 1.0 && self.embers.len() < 480 {
            self.spawn_acc -= 1.0;
            // Sample a few points to land embers close to the moving fire rim.
            let mut best_u = self.rng.next_f32();
            let mut best_v = self.rng.next_f32();
            let mut best_err = (self.burn_field(best_u, best_v) - threshold).abs();
            for _ in 0..4 {
                let u = self.rng.next_f32();
                let v = self.rng.next_f32();
                let err = (self.burn_field(u, v) - threshold).abs();
                if err < best_err {
                    best_u = u;
                    best_v = v;
                    best_err = err;
                }
            }
            if best_err > 0.16 {
                continue;
            }
            let pos = Vec2::new(
                self.rect.x + best_u * self.rect.w,
                self.rect.y + best_v * self.rect.h,
            );
            let wind = self.wind_strength * self.rng.range(0.3, 1.1) * self.side_bias.signum();
            let vel = Vec2::new(
                wind + self.rng.range(-65.0, 65.0),
                -self.rng.range(70.0, 240.0),
            );
            self.embers.push(Ember {
                pos,
                vel,
                life: 0.0,
                max_life: self.rng.range(0.28, 0.72),
                size: self.rng.range(3.0, 9.0) * self.rect.dpi_scale,
                seed: self.rng.range(0.0, std::f32::consts::TAU),
            });
        }
    }
}

impl WindowEffect for BurnEffect {
    fn style(&self) -> crate::config::EffectStyle {
        crate::config::EffectStyle::Burn
    }

    fn phase(&self) -> Phase {
        self.phase
    }

    fn step(&mut self, dt_sec: f32) -> bool {
        let dt = dt_sec.clamp(0.0, 0.05);
        self.elapsed += dt;
        let progress = self.progress();

        self.spawn_embers(dt, progress);

        for ember in &mut self.embers {
            ember.life += dt;
            // Buoyant rise with gentle horizontal turbulence and slight ash gravity late in life.
            let age = (ember.life / ember.max_life).clamp(0.0, 1.0);
            let turb = (ember.seed + self.elapsed * 9.0).sin() * 140.0;
            ember.vel.x += (turb + self.wind_strength * 0.6) * dt;
            ember.vel.y += (-120.0 + self.gravity_strength * age * 0.55) * dt;
            ember.vel *= 1.0 - (1.2 * dt).min(0.4);
            ember.pos += ember.vel * dt;
        }
        self.embers.retain(|e| e.life < e.max_life);

        self.rebuild_geometry(progress);
        self.elapsed < self.duration || !self.embers.is_empty()
    }

    fn progress(&self) -> f32 {
        (self.elapsed / self.duration).clamp(0.0, 1.0)
    }

    fn frame_data(&self, viewport_w: f32, viewport_h: f32) -> EffectFrameData<'_> {
        let vw = viewport_w.max(1.0);
        let vh = viewport_h.max(1.0);
        EffectFrameData {
            shader: ShaderKind::Burn,
            uniforms: EffectUniforms {
                viewport: [vw, vh, 1.0 / vw, 1.0 / vh],
                window_rect: [self.rect.x, self.rect.y, self.rect.w, self.rect.h],
                timing: [
                    self.progress(),
                    self.elapsed,
                    if self.phase.is_closing() { 1.0 } else { 0.0 },
                    self.seed_f,
                ],
                style_a: [
                    self.variation,
                    self.ember_density,
                    self.origin_uv.x,
                    self.origin_uv.y,
                ],
                style_b: [self.side_bias, self.wind_strength, self.gravity_strength, 0.0],
                style_c: [0.0; 4],
            },
            vertices: &self.vertices,
            indices: &self.indices,
            particles: &self.particles,
        }
    }
}
