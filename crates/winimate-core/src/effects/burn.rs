use std::f32::consts::PI;

use glam::{Vec2, Vec3};

use crate::config::{BurnClosingStyle, BurnConfig, BurnDebrisDirection};
use crate::effect::{
    EffectFrameData, EffectUniforms, MeshVertex, ParticleInstance, Phase, ShaderKind, WindowEffect,
    WindowRect,
};
use crate::effects::{build_grid_indices, smoothstep};
use crate::rng::Rng;

const COLS: usize = 64;
const ROWS: usize = 48;
const FRONT_WIDTH: f32 = 0.055;

#[derive(Clone, Copy)]
enum DebrisKind {
    Flake = 0,
    Ember = 1,
    Smoke = 2,
}

struct Debris {
    kind: DebrisKind,
    pos: Vec2,
    vel: Vec2,
    rot: f32,
    spin: f32,
    size: Vec2,
    uv: Vec2,
    life: f32,
    max_life: f32,
    heat: f32,
    tone: f32,
}

/// Multi-harmonic burn arrival field matching Hyprimate's Apache-2.0 `wasm-burn/burn.frag`.
pub(crate) fn burn_arrival(u: f32, v: f32, seed_phase: f32, variation: f32) -> f32 {
    let px = 2.0 * u - 1.0;
    let py = 2.0 * v - 1.0;
    let r = px.abs().max(py.abs());
    let var = variation.clamp(0.0, 1.0);
    if r <= 0.0 || var <= 0.0 {
        return r.clamp(0.0, 1.0);
    }
    let angle = py.atan2(px);
    let phi = (1.0_f32 + 5.0_f32.sqrt()) * 0.5;
    let b1 = seed_phase * phi;
    let b2 = seed_phase * std::f32::consts::E + 1.1;
    let a = angle
        + 0.24 * var * (3.0 * angle + seed_phase).sin()
        + 0.12 * var * (5.0 * angle - 1.3 * seed_phase).cos();
    let grain = 0.5
        + 0.18 * (3.0 * a + seed_phase).sin()
        + 0.14 * (7.0 * a - seed_phase).sin()
        + 0.10 * (13.0 * a + 2.0 * seed_phase).sin()
        + 0.06 * (19.0 * a + 1.7 * seed_phase).cos()
        + 0.02 * (37.0 * a - seed_phase).sin();
    let dir = (0.5 + 0.5 * (0.78 * (angle - b1).cos() + 0.22 * (2.0 * angle - b2).cos()))
        .clamp(0.0, 1.0);
    let len_p = (px * px + py * py).sqrt();
    let base_r = r + (len_p * 0.707_106_77 - r) * (0.72 * var);
    let wrap = smoothstep(0.10, 0.68, dir);
    let pwr = 1.0 + (1.92 + (0.42 - 1.92) * smoothstep(0.08, 0.88, dir) - 1.0) * var;
    let edge_cap = 1.0 + ((0.48 + 0.48 * wrap) * (1.0 - 0.24 * grain) - 1.0) * var;
    let site = 0.5 + 0.5 * (5.0 * a + seed_phase + 0.8 * (3.0 * a - b2).sin()).cos();
    let site2 = site * site;
    let site4 = site2 * site2;
    let step_v = base_r.max(1e-6).powf(pwr);
    let wave = (step_v + 0.018 * var * (std::f32::consts::TAU * step_v).sin() * (9.0 * a + b2).sin())
        .clamp(0.0, 1.0);
    let core = (wave * edge_cap
        + (1.0 - edge_cap)
            * base_r.max(1e-6).powf(3.0)
            * 0.42
            * smoothstep(0.24, 0.88, dir + 0.28 * site))
    .clamp(0.0, 1.0);
    let corner = px.abs().min(py.abs()) / r;
    let corner_boost = smoothstep(0.70, 1.0, r) * (corner * corner * corner) * var;
    let site_boost = 0.92 * smoothstep(0.72, 1.0, r) * site4 * smoothstep(0.18, 0.85, dir) * var;
    let weight = corner_boost.max(site_boost).clamp(0.0, 1.0);
    core + (core.max(r) - core) * weight
}

/// Faithful port of Hyprimate's Apache-2.0 `wasm-burn` sheet curl, char/ash front,
/// torn window-textured flakes, glowing embers, and dark smoke puffs.
pub struct BurnEffect {
    phase: Phase,
    rect: WindowRect,
    duration: f32,
    elapsed: f32,
    seed_phase: f32,
    closing_style: BurnClosingStyle,
    debris_direction: BurnDebrisDirection,
    variation: f32,
    ember_density: f32,
    fragment_density: f32,
    wind_strength: f32,
    gravity_strength: f32,
    wind_sign: f32,
    moving: bool,
    settle_time: f32,
    move_vel: Vec2,
    rng: Rng,
    vertices: Vec<MeshVertex>,
    indices: Vec<u32>,
    debris: Vec<Debris>,
    particles: Vec<ParticleInstance>,
    ember_acc: f32,
    flake_acc: f32,
    smoke_acc: f32,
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
        let seed_phase = rng.range(0.0, 25.0);
        let wind_sign = if rng.next_f32() < 0.5 { -1.0 } else { 1.0 };

        let mut effect = Self {
            phase,
            rect,
            duration: duration.max(0.15),
            elapsed: 0.0,
            seed_phase,
            closing_style: cfg.closing_style,
            debris_direction: cfg.debris_direction,
            variation: cfg.variation.clamp(0.0, 1.0),
            ember_density: cfg.ember_density.clamp(0.0, 1.0),
            fragment_density: cfg.fragment_density.clamp(0.0, 1.0),
            wind_strength: cfg.wind_strength.clamp(0.0, 1000.0),
            gravity_strength: cfg.gravity_strength.clamp(0.0, 1800.0),
            wind_sign,
            moving: phase.is_moving(),
            settle_time: 0.0,
            move_vel: Vec2::ZERO,
            rng,
            vertices: Vec::with_capacity((COLS + 1) * (ROWS + 1)),
            indices: build_grid_indices(COLS, ROWS),
            debris: Vec::with_capacity(512),
            particles: Vec::with_capacity(512),
            ember_acc: 0.0,
            flake_acc: 0.0,
            smoke_acc: 0.0,
        };
        effect.rebuild_geometry(0.0);
        effect
    }

    fn threshold(&self, progress: f32) -> f32 {
        if self.phase.is_moving() {
            1.15
        } else if self.phase.is_closing() {
            progress * 1.12
        } else {
            (1.0 - progress) * 1.12
        }
    }

    fn curl_strength(&self) -> f32 {
        match self.closing_style {
            BurnClosingStyle::Curl => 1.0,
            BurnClosingStyle::Consume => 0.0,
        }
    }

    fn sheet_point(&self, u: f32, v: f32, threshold: f32, curl: f32) -> Vec3 {
        let mut p = Vec3::new(self.rect.x + u * self.rect.w, self.rect.y + v * self.rect.h, 0.0);
        if !self.phase.is_closing() || curl <= 0.0 || threshold <= 0.0 || threshold >= 1.0 {
            return p;
        }
        let d = threshold - burn_arrival(u, v, self.seed_phase, self.variation);
        let t = (d / FRONT_WIDTH).clamp(0.0, 1.0);
        if t >= 1.0 {
            return p;
        }
        let radial = Vec2::new(u - 0.5, v - 0.5);
        let dir = if radial.length() > 1e-4 {
            radial.normalize()
        } else {
            Vec2::X
        };
        let a = dir.y.atan2(dir.x);
        let roll = (1.0 - t) * PI * curl * (0.78 + 0.17 * (a * 11.0 + self.seed_phase).sin());
        let radius = self.rect.w.min(self.rect.h) * FRONT_WIDTH / PI;
        p.x += dir.x * (roll.sin() - roll) * radius;
        p.y += dir.y * (roll.sin() - roll) * radius;
        p.z = (1.0 - roll.cos()) * radius;
        p
    }

    fn rebuild_geometry(&mut self, progress: f32) {
        self.vertices.clear();
        let threshold = self.threshold(progress);
        let curl = self.curl_strength();
        let eye = self.rect.w.max(self.rect.h) * 3.0;
        let cx = self.rect.x + self.rect.w * 0.5;
        let cy = self.rect.y + self.rect.h * 0.5;
        let eps = 0.0025;

        for gy in 0..=ROWS {
            let v = gy as f32 / ROWS as f32;
            for gx in 0..=COLS {
                let u = gx as f32 / COLS as f32;
                let arrival = burn_arrival(u, v, self.seed_phase, self.variation);
                let mut p = self.sheet_point(u, v, threshold, curl);
                let mut n = Vec3::Z;
                if self.phase.is_closing()
                    && curl > 0.0
                    && threshold > 0.0
                    && threshold < 1.0
                    && (threshold - arrival).abs() < FRONT_WIDTH * 1.15
                {
                    let dx = self.sheet_point((u + eps).min(1.0), v, threshold, curl)
                        - self.sheet_point((u - eps).max(0.0), v, threshold, curl);
                    let dy = self.sheet_point(u, (v + eps).min(1.0), threshold, curl)
                        - self.sheet_point(u, (v - eps).max(0.0), threshold, curl);
                    let cross = dx.cross(dy);
                    if cross.length_squared() > 1e-6 {
                        n = cross.normalize();
                    }
                }
                let persp = eye / (eye - p.z).max(eye * 0.25);
                p.x = cx + (p.x - cx) * persp;
                p.y = cy + (p.y - cy) * persp;

                self.vertices.push(MeshVertex {
                    pos: [p.x, p.y, p.z / self.rect.w.max(self.rect.h)],
                    _pad0: 0.0,
                    uv: [u, v],
                    normal_xy: [n.x, n.y],
                    params: [arrival, threshold, n.z, self.seed_phase],
                });
            }
        }

        self.particles.clear();
        for d in &self.debris {
            let age = (d.life / d.max_life).clamp(0.0, 1.0);
            let opacity = match d.kind {
                DebrisKind::Flake => 1.0 - smoothstep(0.62, 1.0, age),
                DebrisKind::Ember => (1.0 - age) * (1.0 - age),
                DebrisKind::Smoke => smoothstep(0.0, 0.22, age) * (1.0 - smoothstep(0.42, 1.0, age)),
            };
            self.particles.push(ParticleInstance {
                pos_size: [d.pos.x, d.pos.y, d.size.x, d.size.y],
                vel_rot: [d.vel.x, d.vel.y, d.rot, d.kind as u8 as f32],
                color: [d.heat, opacity, d.tone, age],
                extra: [d.uv.x, d.uv.y, age, self.seed_phase],
            });
        }
    }

    fn sample_front_uv(&mut self, threshold: f32) -> Option<Vec2> {
        let mut best = Vec2::new(self.rng.next_f32(), self.rng.next_f32());
        let mut best_err = (burn_arrival(best.x, best.y, self.seed_phase, self.variation) - threshold).abs();
        for _ in 0..8 {
            let u = self.rng.next_f32();
            let v = self.rng.next_f32();
            let err = (burn_arrival(u, v, self.seed_phase, self.variation) - threshold).abs();
            if err < best_err {
                best = Vec2::new(u, v);
                best_err = err;
            }
        }
        (best_err < 0.085).then_some(best)
    }

    fn initial_velocity(&mut self, kind: DebrisKind) -> Vec2 {
        let wind = self.wind_strength * self.wind_sign * self.rng.range(0.4, 1.2);
        match (kind, self.debris_direction) {
            (DebrisKind::Smoke, _) => Vec2::new(wind * 0.6 + self.rng.range(-40.0, 40.0), -self.rng.range(55.0, 140.0)),
            (_, BurnDebrisDirection::Fall) => Vec2::new(self.rng.range(-45.0, 45.0) + wind * 0.25, self.rng.range(40.0, 145.0)),
            (_, BurnDebrisDirection::Rise) => Vec2::new(self.rng.range(-45.0, 45.0) + wind * 0.3, -self.rng.range(90.0, 230.0)),
            (_, BurnDebrisDirection::Wind) => Vec2::new(wind * 1.45 + self.rng.range(-25.0, 25.0), self.rng.range(-65.0, 40.0)),
            (DebrisKind::Ember, BurnDebrisDirection::Natural) => Vec2::new(wind * 0.8 + self.rng.range(-55.0, 55.0), -self.rng.range(85.0, 220.0)),
            (DebrisKind::Flake, BurnDebrisDirection::Natural) => Vec2::new(wind * 0.65 + self.rng.range(-55.0, 55.0), self.rng.range(-30.0, 95.0)),
        }
    }

    fn spawn_debris(&mut self, dt: f32, progress: f32) {
        if !self.phase.is_closing() || progress > 0.94 {
            return;
        }
        let threshold = self.threshold(progress);
        let scale = self.rect.dpi_scale;

        if self.ember_density > 0.01 {
            self.ember_acc += 130.0 * self.ember_density * dt;
            while self.ember_acc >= 1.0 && self.debris.len() < 460 {
                self.ember_acc -= 1.0;
                let Some(uv) = self.sample_front_uv(threshold) else {
                    continue;
                };
                let vel = self.initial_velocity(DebrisKind::Ember);
                let s = self.rng.range(3.5, 8.5) * scale;
                self.debris.push(Debris {
                    kind: DebrisKind::Ember,
                    pos: Vec2::new(self.rect.x + uv.x * self.rect.w, self.rect.y + uv.y * self.rect.h),
                    vel,
                    rot: self.rng.range(0.0, std::f32::consts::TAU),
                    spin: self.rng.range(-4.0, 4.0),
                    size: Vec2::splat(s),
                    uv,
                    life: 0.0,
                    max_life: self.rng.range(0.32, 0.78),
                    heat: self.rng.range(0.75, 1.25),
                    tone: self.rng.range(0.2, 0.9),
                });
            }
        }

        if self.fragment_density > 0.01 {
            self.flake_acc += 62.0 * self.fragment_density * dt;
            while self.flake_acc >= 1.0 && self.debris.len() < 480 {
                self.flake_acc -= 1.0;
                let Some(uv) = self.sample_front_uv(threshold) else {
                    continue;
                };
                let vel = self.initial_velocity(DebrisKind::Flake);
                let w = self.rng.range(16.0, 38.0) * scale;
                let h = w * self.rng.range(0.62, 1.28);
                self.debris.push(Debris {
                    kind: DebrisKind::Flake,
                    pos: Vec2::new(self.rect.x + uv.x * self.rect.w, self.rect.y + uv.y * self.rect.h),
                    vel,
                    rot: self.rng.range(-0.6, 0.6),
                    spin: self.rng.range(-3.6, 3.6),
                    size: Vec2::new(w, h),
                    uv,
                    life: 0.0,
                    max_life: self.rng.range(0.45, 0.95),
                    heat: self.rng.range(0.45, 0.95),
                    tone: self.rng.range(0.15, 0.75),
                });
            }
        }

        self.smoke_acc += 36.0 * (0.4 + 0.6 * self.ember_density) * dt;
        while self.smoke_acc >= 1.0 && self.debris.len() < 512 {
            self.smoke_acc -= 1.0;
            let Some(uv) = self.sample_front_uv(threshold) else {
                continue;
            };
            let vel = self.initial_velocity(DebrisKind::Smoke);
            let s = self.rng.range(28.0, 62.0) * scale;
            self.debris.push(Debris {
                kind: DebrisKind::Smoke,
                pos: Vec2::new(self.rect.x + uv.x * self.rect.w, self.rect.y + uv.y * self.rect.h),
                vel,
                rot: self.rng.range(0.0, std::f32::consts::TAU),
                spin: self.rng.range(-1.2, 1.2),
                size: Vec2::splat(s),
                uv,
                life: 0.0,
                max_life: self.rng.range(0.42, 0.85),
                heat: 0.0,
                tone: self.rng.range(0.12, 0.28),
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

    fn on_move(&mut self, new_rect: WindowRect, dt_sec: f32) {
        let dt = dt_sec.max(0.004);
        let vx = ((new_rect.x - self.rect.x) / dt).clamp(-3000.0, 3000.0);
        let vy = ((new_rect.y - self.rect.y) / dt).clamp(-3000.0, 3000.0);
        self.move_vel = self.move_vel.lerp(Vec2::new(vx, vy), 0.45);
        self.rect = new_rect;
        self.moving = true;
        self.settle_time = 0.0;
    }

    fn end_move(&mut self) {
        self.moving = false;
        self.settle_time = 0.0;
    }

    fn step(&mut self, dt_sec: f32) -> bool {
        let dt = dt_sec.clamp(0.0, 0.05);
        self.elapsed += dt;
        let moving = self.phase.is_moving();
        if moving && !self.moving {
            self.settle_time += dt;
        }
        let progress = self.progress();
        if moving && self.moving {
            let speed = self.move_vel.length();
            if speed > 30.0 {
                let scale = self.rect.dpi_scale;
                self.ember_acc += (40.0 + speed * 0.09) * (0.4 + 0.6 * self.ember_density) * dt;
                while self.ember_acc >= 1.0 && self.debris.len() < 460 {
                    self.ember_acc -= 1.0;
                    let edge_u = self.rng.next_f32();
                    let edge_v = if self.rng.next_f32() < 0.5 { 0.0 } else { 1.0 };
                    let (u, v) = if self.rng.next_f32() < 0.5 { (edge_u, edge_v) } else { (edge_v, edge_u) };
                    let vel = -self.move_vel * 0.25 + Vec2::new(self.rng.range(-60.0, 60.0), -self.rng.range(60.0, 180.0));
                    self.debris.push(Debris {
                        kind: DebrisKind::Ember,
                        pos: Vec2::new(self.rect.x + u * self.rect.w, self.rect.y + v * self.rect.h),
                        vel,
                        rot: 0.0,
                        spin: 0.0,
                        size: Vec2::splat(self.rng.range(3.5, 8.5) * scale),
                        uv: Vec2::new(u, v),
                        life: 0.0,
                        max_life: self.rng.range(0.28, 0.62),
                        heat: self.rng.range(0.8, 1.25),
                        tone: self.rng.range(0.2, 0.9),
                    });
                }
                self.smoke_acc += (18.0 + speed * 0.04) * dt;
                while self.smoke_acc >= 1.0 && self.debris.len() < 512 {
                    self.smoke_acc -= 1.0;
                    let u = self.rng.next_f32();
                    let v = self.rng.next_f32();
                    let vel = -self.move_vel * 0.18 + Vec2::new(self.rng.range(-30.0, 30.0), -self.rng.range(45.0, 120.0));
                    self.debris.push(Debris {
                        kind: DebrisKind::Smoke,
                        pos: Vec2::new(self.rect.x + u * self.rect.w, self.rect.y + v * self.rect.h),
                        vel,
                        rot: self.rng.range(0.0, std::f32::consts::TAU),
                        spin: self.rng.range(-1.0, 1.0),
                        size: Vec2::splat(self.rng.range(26.0, 54.0) * scale),
                        uv: Vec2::new(u, v),
                        life: 0.0,
                        max_life: self.rng.range(0.38, 0.72),
                        heat: 0.0,
                        tone: self.rng.range(0.14, 0.30),
                    });
                }
            }
            self.move_vel *= (-dt * 4.5).exp();
        } else {
            self.spawn_debris(dt, progress);
        }

        for d in &mut self.debris {
            d.life += dt;
            let age = (d.life / d.max_life).clamp(0.0, 1.0);
            let grav = match (d.kind, self.debris_direction) {
                (DebrisKind::Smoke, _) => -110.0,
                (_, BurnDebrisDirection::Rise) => -180.0,
                (_, BurnDebrisDirection::Fall) => self.gravity_strength * 1.1,
                (_, BurnDebrisDirection::Wind) => self.gravity_strength * 0.25,
                (DebrisKind::Ember, BurnDebrisDirection::Natural) => -115.0 + self.gravity_strength * age * 0.45,
                (DebrisKind::Flake, BurnDebrisDirection::Natural) => self.gravity_strength * (0.28 + 0.55 * age),
            };
            let wind = self.wind_strength * self.wind_sign * match self.debris_direction {
                BurnDebrisDirection::Wind => 1.3,
                _ => 0.5,
            };
            let flutter = (self.elapsed * 7.5 + d.tone * 20.0).sin() * 90.0;
            d.vel.x += (wind + flutter) * dt;
            d.vel.y += grav * dt;
            d.vel *= 1.0 - (1.1 * dt).min(0.35);
            d.pos += d.vel * dt;
            d.rot += d.spin * dt;
            if matches!(d.kind, DebrisKind::Smoke) {
                d.size *= 1.0 + dt * 0.85;
            }
        }
        self.debris.retain(|d| d.life < d.max_life);
        self.rebuild_geometry(progress);
        if moving {
            self.moving || !self.debris.is_empty()
        } else {
            self.elapsed < self.duration || !self.debris.is_empty()
        }
    }

    fn progress(&self) -> f32 {
        (self.elapsed / self.duration).clamp(0.0, 1.0)
    }

    fn bounds(&self) -> WindowRect {
        let mut r = self.rect.expanded(120.0, 180.0, 140.0);
        for d in &self.debris {
            let pad = d.size.x.max(d.size.y) * 0.75 + 16.0;
            let dr = WindowRect::new(d.pos.x - pad, d.pos.y - pad, pad * 2.0, pad * 2.0, self.rect.dpi_scale);
            r = r.union(dr);
        }
        r
    }

    fn frame_data(&self, viewport_w: f32, viewport_h: f32) -> EffectFrameData<'_> {
        let vw = viewport_w.max(1.0);
        let vh = viewport_h.max(1.0);
        let p = self.progress();
        let threshold = self.threshold(p);
        let heat = if self.phase.is_closing() {
            (1.0 - smoothstep(0.88, 1.0, p)) * 1.15
        } else {
            (1.0 - smoothstep(0.75, 1.0, p)) * 0.85
        };
        EffectFrameData {
            shader: ShaderKind::Burn,
            uniforms: EffectUniforms {
                viewport: [vw, vh, 1.0 / vw, 1.0 / vh],
                window_rect: [self.rect.x, self.rect.y, self.rect.w, self.rect.h],
                timing: [
                    p,
                    self.elapsed,
                    if self.phase.is_moving() {
                        2.0
                    } else if self.phase.is_closing() {
                        1.0
                    } else {
                        0.0
                    },
                    self.seed_phase,
                ],
                style_a: [
                    self.variation,
                    self.ember_density,
                    self.seed_phase,
                    self.curl_strength(),
                ],
                style_b: [
                    threshold,
                    heat,
                    self.fragment_density,
                    if matches!(self.closing_style, BurnClosingStyle::Consume) {
                        1.0
                    } else {
                        0.0
                    },
                ],
                style_c: [self.wind_strength, self.gravity_strength, 0.35, FRONT_WIDTH],
                origin: [0.0; 4],
            },
            vertices: &self.vertices,
            indices: &self.indices,
            particles: &self.particles,
        }
    }
}
