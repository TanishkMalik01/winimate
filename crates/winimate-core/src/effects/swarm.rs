use glam::Vec2;

use crate::config::SwarmConfig;
use crate::effect::{
    EffectFrameData, EffectUniforms, MeshVertex, ParticleInstance, Phase, ShaderKind, WindowEffect,
    WindowRect,
};
use crate::effects::smoothstep;
use crate::rng::Rng;

struct Agent {
    home_uv: Vec2,
    uv_half: Vec2,
    pos: Vec2,
    vel: Vec2,
    target: Vec2,
    delay: f32,
    piece_size: Vec2,
    sprite_size: f32,
    jitter: f32,
    speed_scale: f32,
    rot: f32,
}

/// Fractured window pieces carried by steering creatures with original procedural silhouettes,
/// inspired by Hyprimate's Apache-2.0 `wasm-swarm` piece/sprite architecture.
pub struct SwarmEffect {
    phase: Phase,
    rect: WindowRect,
    duration: f32,
    elapsed: f32,
    seed_f: f32,
    sprite_id: f32,
    speed: f32,
    cohesion: f32,
    separation: f32,
    agility: f32,
    settling: f32,
    wander: f32,
    variation: f32,
    moving: bool,
    settle_time: f32,
    agents: Vec<Agent>,
    vertices: Vec<MeshVertex>,
    indices: Vec<u32>,
    particles: Vec<ParticleInstance>,
}

impl SwarmEffect {
    pub fn new(phase: Phase, rect: WindowRect, cfg: &SwarmConfig, seed: u64) -> Self {
        let mut rng = Rng::new(seed ^ 0x57AA_9011);
        let closing = phase.is_closing();
        let duration = if closing {
            cfg.close_duration_ms
        } else {
            cfg.open_duration_ms
        } as f32
            / 1000.0;
        let variation = cfg.variation.clamp(0.0, 1.0);
        let count = cfg.count.clamp(12, 400) as usize;
        let cols = ((count as f32 * (rect.w / rect.h.max(1.0))).sqrt().ceil() as usize).max(3);
        let rows = ((count as f32 / cols as f32).ceil() as usize).max(3);
        let total = cols * rows;
        let cell_w = rect.w / cols as f32;
        let cell_h = rect.h / rows as f32;
        let max_delay = cfg.stagger.clamp(0.0, 0.85) * duration * 0.65;

        let mut agents = Vec::with_capacity(total);
        let mut indices = Vec::with_capacity(total * 6);
        for gy in 0..rows {
            for gx in 0..cols {
                let u = (gx as f32 + 0.5) / cols as f32;
                let v = (gy as f32 + 0.5) / rows as f32;
                let home = Vec2::new(rect.x + u * rect.w, rect.y + v * rect.h);

                let angle = rng.range(0.0, std::f32::consts::TAU);
                let dist = rect.w.max(rect.h) * rng.range(0.32, 0.65);
                let away = home + Vec2::new(angle.cos(), angle.sin()) * dist;
                let (start, target) = if closing || phase.is_moving() {
                    (home, if phase.is_moving() { home } else { away })
                } else {
                    (away, home)
                };

                // Slight edge-first stagger wave + per-creature randomness.
                let edge_bias = ((u - 0.5).abs() + (v - 0.5).abs()).clamp(0.0, 1.0);
                let delay = if phase.is_moving() {
                    0.0
                } else {
                    (edge_bias * 0.45 + rng.next_f32() * 0.55) * max_delay
                };
                let speed_scale = 1.0 + rng.range(-0.35, 0.35) * variation;
                let sprite_size = (cell_w.max(cell_h) * 0.72).clamp(16.0, 40.0) * rect.dpi_scale;

                let base_v = (agents.len() * 4) as u32;
                indices.extend_from_slice(&[base_v, base_v + 2, base_v + 1, base_v + 1, base_v + 2, base_v + 3]);

                let dir = (target - start).normalize_or_zero();
                agents.push(Agent {
                    home_uv: Vec2::new(u, v),
                    uv_half: Vec2::new(0.5 / cols as f32, 0.5 / rows as f32),
                    pos: start,
                    vel: dir * (cfg.speed * 0.18 * speed_scale),
                    target,
                    delay,
                    piece_size: Vec2::new(cell_w * 1.03, cell_h * 1.03),
                    sprite_size,
                    jitter: rng.range(0.0, std::f32::consts::TAU),
                    speed_scale,
                    rot: dir.y.atan2(dir.x),
                });
            }
        }

        let mut effect = Self {
            phase,
            rect,
            duration: duration.max(0.15),
            elapsed: 0.0,
            seed_f: rng.range(0.0, 50.0),
            sprite_id: cfg.sprite.id(),
            speed: cfg.speed.clamp(100.0, 6000.0),
            cohesion: cfg.cohesion.clamp(0.0, 1.0),
            separation: cfg.separation.clamp(0.0, 1.0),
            agility: cfg.agility.clamp(0.0, 1.0),
            settling: cfg.settling.clamp(0.0, 1.0),
            wander: cfg.wander.clamp(0.0, 1.0),
            variation,
            moving: phase.is_moving(),
            settle_time: 0.0,
            vertices: Vec::with_capacity(agents.len() * 4),
            indices,
            agents,
            particles: Vec::with_capacity(total),
        };
        effect.rebuild();
        effect
    }

    fn rebuild(&mut self) {
        self.vertices.clear();
        self.particles.clear();
        let closing = self.phase.is_closing();
        let moving = self.phase.is_moving();

        for agent in &self.agents {
            let local_t = if moving {
                if self.moving {
                    0.5
                } else {
                    (0.5 + self.settle_time * 1.4).clamp(0.0, 1.0)
                }
            } else {
                ((self.elapsed - agent.delay) / (self.duration - agent.delay).max(0.05))
                    .clamp(0.0, 1.0)
            };
            let piece_alpha = if moving {
                if self.moving {
                    1.0
                } else {
                    1.0 - smoothstep(0.65, 1.0, local_t)
                }
            } else if closing {
                1.0 - smoothstep(0.68, 1.0, local_t)
            } else {
                smoothstep(0.0, 0.25, local_t)
            };
            let sprite_alpha = if moving {
                let dist = (agent.target - agent.pos).length();
                smoothstep(6.0, 48.0, dist) * if self.moving { 1.0 } else { 1.0 - smoothstep(0.6, 1.0, local_t) }
            } else if closing {
                smoothstep(0.0, 0.14, local_t) * (1.0 - smoothstep(0.75, 1.0, local_t))
            } else {
                smoothstep(0.0, 0.18, local_t) * (1.0 - smoothstep(0.80, 1.0, local_t))
            };
            // Pieces flatten cleanly back to 0° rotation as they arrive home on Open or drop.
            let settled_mix = if moving {
                ((agent.target - agent.pos).length() / 80.0).clamp(0.0, 1.0)
            } else if closing {
                smoothstep(0.0, 0.35, local_t)
            } else {
                1.0 - smoothstep(0.62, 1.0, local_t)
            };
            let piece_ang = agent.rot.sin().atan2(agent.rot.cos()) * settled_mix * 0.45;
            let ca = piece_ang.cos();
            let sa = piece_ang.sin();
            let hx = agent.piece_size.x * 0.5;
            let hy = agent.piece_size.y * 0.5;

            for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let lx = sx * hx;
                let ly = sy * hy;
                let rx = lx * ca - ly * sa;
                let ry = lx * sa + ly * ca;
                let u = (agent.home_uv.x + sx * agent.uv_half.x).clamp(0.0, 1.0);
                let v = (agent.home_uv.y + sy * agent.uv_half.y).clamp(0.0, 1.0);
                self.vertices.push(MeshVertex {
                    pos: [agent.pos.x + rx, agent.pos.y + ry, settled_mix * 0.2],
                    _pad0: 0.0,
                    uv: [u, v],
                    normal_xy: [0.0, 0.0],
                    params: [piece_alpha, local_t, settled_mix, self.seed_f],
                });
            }

            let anim_phase = self.elapsed * (10.0 + 6.0 * self.agility) + agent.jitter;
            self.particles.push(ParticleInstance {
                pos_size: [agent.pos.x, agent.pos.y, agent.sprite_size, agent.sprite_size],
                vel_rot: [agent.vel.x, agent.vel.y, agent.rot, self.sprite_id],
                color: [sprite_alpha, sprite_alpha, sprite_alpha, sprite_alpha],
                extra: [agent.home_uv.x, agent.home_uv.y, local_t, anim_phase],
            });
        }
    }
}

impl WindowEffect for SwarmEffect {
    fn style(&self) -> crate::config::EffectStyle {
        crate::config::EffectStyle::Swarm
    }

    fn phase(&self) -> Phase {
        self.phase
    }

    fn on_move(&mut self, new_rect: WindowRect, _dt_sec: f32) {
        self.rect = new_rect;
        for agent in &mut self.agents {
            agent.target = Vec2::new(
                new_rect.x + agent.home_uv.x * new_rect.w,
                new_rect.y + agent.home_uv.y * new_rect.h,
            );
        }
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
        let closing = self.phase.is_closing();
        let moving = self.phase.is_moving();
        if moving && !self.moving {
            self.settle_time += dt;
        }

        let count = self.agents.len().max(1);
        let center: Vec2 = self
            .agents
            .iter()
            .fold(Vec2::ZERO, |acc, a| acc + a.pos)
            / count as f32;

        let turn_rate = 4.0 + 10.0 * self.agility;
        for agent in &mut self.agents {
            let local_t = if moving {
                0.5
            } else {
                ((self.elapsed - agent.delay) / (self.duration - agent.delay).max(0.05))
                    .clamp(0.0, 1.0)
            };
            if !moving && self.elapsed < agent.delay {
                continue;
            }
            let max_spd = self.speed * agent.speed_scale * if moving { 0.85 } else { 1.0 };
            let to_target = agent.target - agent.pos;
            let dist = to_target.length().max(0.001);
            let arrive = if closing {
                1.0
            } else {
                let slow_radius = if moving {
                    85.0 + 120.0 * self.settling
                } else {
                    60.0 + 140.0 * self.settling
                };
                (dist / slow_radius).clamp(0.06, 1.0)
            };
            let seek = (to_target / dist) * (max_spd * arrive);
            let to_center = (center - agent.pos).normalize_or_zero() * (self.cohesion * 240.0);
            let away_center = (agent.pos - center).normalize_or_zero() * (self.separation * 160.0);
            let wob_ang = self.elapsed * (6.5 + 5.0 * self.agility) + agent.jitter;
            let wander_fade = if closing {
                1.0
            } else if moving {
                (dist / 90.0).clamp(0.0, 1.0)
            } else {
                1.0 - smoothstep(0.6, 1.0, local_t)
            };
            let wander = Vec2::new(wob_ang.cos(), wob_ang.sin()) * (self.wander * 480.0 * wander_fade);

            let steer = (seek + to_center + away_center + wander) - agent.vel;
            agent.vel += steer * (dt * turn_rate).min(1.0);
            let spd = agent.vel.length();
            if spd > max_spd {
                agent.vel = (agent.vel / spd) * max_spd;
            }
            agent.pos += agent.vel * dt;
            if spd > 12.0 {
                let desired_rot = agent.vel.y.atan2(agent.vel.x);
                let mut diff = desired_rot - agent.rot;
                while diff > std::f32::consts::PI {
                    diff -= std::f32::consts::TAU;
                }
                while diff < -std::f32::consts::PI {
                    diff += std::f32::consts::TAU;
                }
                agent.rot += diff * (dt * 12.0).min(1.0);
            }
            if !closing && !moving && (dist < 10.0 || local_t > 0.9) {
                let snap = smoothstep(0.82, 1.0, local_t).max(if dist < 10.0 { 0.4 } else { 0.0 });
                agent.pos = agent.pos.lerp(agent.target, snap);
            } else if moving && !self.moving && self.settle_time > 0.25 {
                agent.pos = agent.pos.lerp(agent.target, 0.35);
            }
        }

        self.rebuild();
        if moving {
            self.moving || self.settle_time < 0.42
        } else {
            self.elapsed < self.duration
        }
    }

    fn progress(&self) -> f32 {
        (self.elapsed / self.duration).clamp(0.0, 1.0)
    }

    fn bounds(&self) -> WindowRect {
        let mut r = self.rect;
        for a in &self.agents {
            let pad = a.piece_size.x.max(a.piece_size.y).max(a.sprite_size) * 0.8 + 16.0;
            r = r.union(WindowRect::new(a.pos.x - pad, a.pos.y - pad, pad * 2.0, pad * 2.0, self.rect.dpi_scale));
        }
        r
    }

    fn frame_data(&self, viewport_w: f32, viewport_h: f32) -> EffectFrameData<'_> {
        let vw = viewport_w.max(1.0);
        let vh = viewport_h.max(1.0);
        EffectFrameData {
            shader: ShaderKind::Swarm,
            uniforms: EffectUniforms {
                viewport: [vw, vh, 1.0 / vw, 1.0 / vh],
                window_rect: [self.rect.x, self.rect.y, self.rect.w, self.rect.h],
                timing: [
                    self.progress(),
                    self.elapsed,
                    if self.phase.is_closing() { 1.0 } else { 0.0 },
                    self.seed_f,
                ],
                style_a: [self.sprite_id, self.cohesion, self.separation, self.wander],
                style_b: [self.agility, self.settling, self.variation, 0.0],
                style_c: [0.0; 4],
                origin: [0.0; 4],
            },
            vertices: &self.vertices,
            indices: &self.indices,
            particles: &self.particles,
        }
    }
}
