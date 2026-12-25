use glam::Vec2;

use crate::config::SwarmConfig;
use crate::effect::{
    EffectFrameData, EffectUniforms, MeshVertex, ParticleInstance, Phase, ShaderKind, WindowEffect,
    WindowRect,
};
use crate::effects::{build_grid_indices, smoothstep};
use crate::rng::Rng;

struct Agent {
    home_uv: Vec2,
    pos: Vec2,
    vel: Vec2,
    target: Vec2,
    delay: f32,
    size: f32,
    jitter: f32,
}

/// Steering/boids swarm assembling or dispersing fractured window tiles with procedural sprites.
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
    wander: f32,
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
        let count = cfg.count.clamp(24, 600) as usize;
        let cols = ((count as f32 * (rect.w / rect.h.max(1.0))).sqrt().ceil() as usize).max(4);
        let rows = ((count as f32 / cols as f32).ceil() as usize).max(4);

        let mut agents = Vec::with_capacity(count);
        for i in 0..count {
            let gx = i % cols;
            let gy = (i / cols).min(rows - 1);
            let u = (gx as f32 + 0.5) / cols as f32;
            let v = (gy as f32 + 0.5) / rows as f32;
            let home = Vec2::new(rect.x + u * rect.w, rect.y + v * rect.h);

            let angle = rng.range(0.0, std::f32::consts::TAU);
            let dist = rect.w.max(rect.h) * rng.range(0.55, 1.05);
            let away = home + Vec2::new(angle.cos(), angle.sin()) * dist;

            let (start, target) = if closing { (home, away) } else { (away, home) };
            let delay = rng.range(0.0, cfg.stagger.clamp(0.0, 0.9) * duration);
            let tile_w = (rect.w / cols as f32).max(10.0) * rng.range(0.95, 1.25);

            agents.push(Agent {
                home_uv: Vec2::new(u, v),
                pos: start,
                vel: (target - start).normalize_or_zero() * cfg.speed * 0.2,
                target,
                delay,
                size: tile_w,
                jitter: rng.range(0.0, std::f32::consts::TAU),
            });
        }

        let mut effect = Self {
            phase,
            rect,
            duration: duration.max(0.15),
            elapsed: 0.0,
            seed_f: rng.range(0.0, 50.0),
            sprite_id: cfg.sprite.id(),
            speed: cfg.speed.clamp(300.0, 6000.0),
            cohesion: cfg.cohesion.clamp(0.0, 1.0),
            separation: cfg.separation.clamp(0.0, 1.0),
            wander: cfg.wander.clamp(0.0, 1.0),
            agents,
            vertices: Vec::with_capacity(4),
            indices: build_grid_indices(1, 1),
            particles: Vec::with_capacity(count),
        };
        effect.rebuild(0.0);
        effect
    }

    fn rebuild(&mut self, progress: f32) {
        self.vertices.clear();
        let closing = self.phase.is_closing();
        // Faint underlying window body fades out quickly on close or fills in near end of open.
        let body_alpha = if closing {
            1.0 - smoothstep(0.0, 0.45, progress)
        } else {
            smoothstep(0.55, 1.0, progress)
        };
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            self.vertices.push(MeshVertex {
                pos: [
                    self.rect.x + u * self.rect.w,
                    self.rect.y + v * self.rect.h,
                    0.0,
                ],
                _pad0: 0.0,
                uv: [u, v],
                normal_xy: [0.0, 0.0],
                params: [body_alpha, progress, 0.0, self.seed_f],
            });
        }

        self.particles.clear();
        for agent in &self.agents {
            let local_t = ((self.elapsed - agent.delay) / (self.duration - agent.delay).max(0.05))
                .clamp(0.0, 1.0);
            let alpha = if closing {
                1.0 - smoothstep(0.65, 1.0, local_t)
            } else {
                smoothstep(0.0, 0.25, local_t) * (1.0 - smoothstep(0.85, 1.0, local_t))
            };
            let rot = agent.vel.y.atan2(agent.vel.x);
            self.particles.push(ParticleInstance {
                pos_size: [agent.pos.x, agent.pos.y, agent.size, agent.size],
                vel_rot: [agent.vel.x, agent.vel.y, rot, self.sprite_id],
                color: [alpha, alpha, alpha, alpha],
                extra: [agent.home_uv.x, agent.home_uv.y, local_t, agent.jitter],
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

    fn step(&mut self, dt_sec: f32) -> bool {
        let dt = dt_sec.clamp(0.0, 0.05);
        self.elapsed += dt;
        let p = self.progress();

        let count = self.agents.len().max(1);
        let center: Vec2 = self
            .agents
            .iter()
            .fold(Vec2::ZERO, |acc, a| acc + a.pos)
            / count as f32;

        let closing = self.phase.is_closing();
        for agent in &mut self.agents {
            if self.elapsed < agent.delay {
                continue;
            }
            let to_target = agent.target - agent.pos;
            let dist = to_target.length().max(0.001);
            let seek = (to_target / dist) * self.speed;
            let to_center = (center - agent.pos).normalize_or_zero() * (self.cohesion * 240.0);
            let away_center =
                (agent.pos - center).normalize_or_zero() * (self.separation * 160.0);
            let wob_ang = self.elapsed * 9.0 + agent.jitter;
            let wander = Vec2::new(wob_ang.cos(), wob_ang.sin()) * (self.wander * 420.0);

            let steer = (seek + to_center + away_center + wander) - agent.vel;
            agent.vel += steer * (dt * 7.5).min(1.0);
            let spd = agent.vel.length();
            if spd > self.speed {
                agent.vel = (agent.vel / spd) * self.speed;
            }
            agent.pos += agent.vel * dt;

            if !closing && dist < 12.0 {
                agent.pos = agent.pos.lerp(agent.target, 0.45);
            }
        }

        self.rebuild(p);
        self.elapsed < self.duration
    }

    fn progress(&self) -> f32 {
        (self.elapsed / self.duration).clamp(0.0, 1.0)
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
                style_b: [0.0; 4],
                style_c: [0.0; 4],
            },
            vertices: &self.vertices,
            indices: &self.indices,
            particles: &self.particles,
        }
    }
}
