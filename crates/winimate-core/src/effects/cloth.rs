use glam::Vec2;

use crate::config::ClothConfig;
use crate::effect::{
    EffectFrameData, EffectUniforms, MeshVertex, Phase, ShaderKind, WindowEffect, WindowRect,
};
use crate::effects::{build_grid_indices, smoothstep};
use crate::rng::Rng;

const COLS: usize = 22;
const ROWS: usize = 16;

#[derive(Clone, Copy)]
struct ClothNode {
    pos: Vec2,
    prev: Vec2,
    uv: Vec2,
    pinned: bool,
}

/// Verlet-integrated hanging cloth physics with wind flutter and matched open/close pacing.
pub struct ClothEffect {
    phase: Phase,
    rect: WindowRect,
    duration: f32,
    elapsed: f32,
    seed_f: f32,
    strength: f32,
    flutter: f32,
    shading: f32,
    shine: f32,
    gravity: f32,
    nodes: Vec<ClothNode>,
    rest_dx: f32,
    rest_dy: f32,
    vertices: Vec<MeshVertex>,
    indices: Vec<u32>,
}

impl ClothEffect {
    pub fn new(phase: Phase, rect: WindowRect, cfg: &ClothConfig, seed: u64) -> Self {
        let mut rng = Rng::new(seed ^ 0xC107_A991);
        let closing = phase.is_closing();
        let duration = if closing {
            cfg.close_duration_ms
        } else {
            cfg.open_duration_ms
        } as f32
            / 1000.0;

        let rest_dx = rect.w / COLS as f32;
        let rest_dy = rect.h / ROWS as f32;
        let mut nodes = Vec::with_capacity((COLS + 1) * (ROWS + 1));
        for gy in 0..=ROWS {
            let v = gy as f32 / ROWS as f32;
            for gx in 0..=COLS {
                let u = gx as f32 / COLS as f32;
                let target_x = rect.x + u * rect.w;
                let target_y = rect.y + v * rect.h;
                // On Open, start slightly gathered/bunched upward so it snaps open with cloth drag.
                let start_x = if closing {
                    target_x
                } else {
                    rect.x + rect.w * 0.5 + (u - 0.5) * rect.w * (0.45 + 0.55 * (1.0 - v))
                };
                let start_y = if closing {
                    target_y
                } else {
                    rect.y + v * rect.h * 0.28 - rng.range(0.0, 24.0) * v
                };
                let pos = Vec2::new(start_x, start_y);
                nodes.push(ClothNode {
                    pos,
                    prev: pos,
                    uv: Vec2::new(u, v),
                    pinned: gy == 0,
                });
            }
        }

        let mut effect = Self {
            phase,
            rect,
            duration: duration.max(0.15),
            elapsed: 0.0,
            seed_f: rng.range(0.0, 40.0),
            strength: cfg.strength.clamp(0.0, 1.5),
            flutter: cfg.flutter.clamp(0.0, 1.5),
            shading: cfg.shading.clamp(0.0, 1.0),
            shine: cfg.shine.clamp(0.0, 1.0),
            gravity: cfg.gravity.clamp(0.0, 3.0),
            nodes,
            rest_dx,
            rest_dy,
            vertices: Vec::with_capacity((COLS + 1) * (ROWS + 1)),
            indices: build_grid_indices(COLS, ROWS),
        };
        effect.rebuild_vertices(0.0);
        effect
    }

    #[inline]
    fn idx(x: usize, y: usize) -> usize {
        y * (COLS + 1) + x
    }

    fn solve_pair(&mut self, a: usize, b: usize, rest: f32, stiffness: f32) {
        let pa = self.nodes[a].pos;
        let pb = self.nodes[b].pos;
        let delta = pb - pa;
        let dist = delta.length().max(0.0001);
        let diff = (dist - rest) / dist * stiffness;
        let pin_a = self.nodes[a].pinned;
        let pin_b = self.nodes[b].pinned;
        if pin_a && pin_b {
            return;
        }
        if pin_a {
            self.nodes[b].pos -= delta * diff;
        } else if pin_b {
            self.nodes[a].pos += delta * diff;
        } else {
            self.nodes[a].pos += delta * (diff * 0.5);
            self.nodes[b].pos -= delta * (diff * 0.5);
        }
    }

    fn rebuild_vertices(&mut self, progress: f32) {
        self.vertices.clear();
        let closing = self.phase.is_closing();
        let alpha = if closing {
            1.0 - smoothstep(0.55, 1.0, progress)
        } else {
            smoothstep(0.0, 0.25, progress)
        };

        for gy in 0..=ROWS {
            for gx in 0..=COLS {
                let i = Self::idx(gx, gy);
                let node = self.nodes[i];
                let left = self.nodes[Self::idx(gx.saturating_sub(1), gy)].pos;
                let right = self.nodes[Self::idx((gx + 1).min(COLS), gy)].pos;
                let up = self.nodes[Self::idx(gx, gy.saturating_sub(1))].pos;
                let down = self.nodes[Self::idx(gx, (gy + 1).min(ROWS))].pos;

                let dx = (right.x - left.x) / (self.rest_dx * 2.0).max(1.0);
                let dy = (down.y - up.y) / (self.rest_dy * 2.0).max(1.0);
                let ripple = ((node.uv.x * 11.0 + self.elapsed * 9.0 + self.seed_f).sin()
                    * (node.uv.y * 5.0 + self.elapsed * 5.0).cos())
                    * self.flutter
                    * node.uv.y;
                // Approximate surface normal for silk-like fold lighting.
                let nx = (1.0 - dx).clamp(-1.0, 1.0) * 0.9 + ripple * 0.35;
                let ny = (1.0 - dy).clamp(-1.0, 1.0) * 0.9;
                let nz = (1.0 - (nx * nx + ny * ny).min(0.95)).sqrt();

                self.vertices.push(MeshVertex {
                    pos: [node.pos.x, node.pos.y, ripple * 0.08],
                    _pad0: 0.0,
                    uv: [node.uv.x, node.uv.y],
                    normal_xy: [nx, ny],
                    params: [alpha, ripple, nz, self.seed_f],
                });
            }
        }
    }
}

impl WindowEffect for ClothEffect {
    fn style(&self) -> crate::config::EffectStyle {
        crate::config::EffectStyle::Cloth
    }

    fn phase(&self) -> Phase {
        self.phase
    }

    fn step(&mut self, dt_sec: f32) -> bool {
        let dt = dt_sec.clamp(0.0, 0.05);
        self.elapsed += dt;
        let p = self.progress();
        let closing = self.phase.is_closing();
        let diag = (self.rest_dx * self.rest_dx + self.rest_dy * self.rest_dy).sqrt();

        // Release top pin partway through closing so the cloth drapes and falls cleanly off-screen.
        if closing && p > 0.32 {
            for gx in 0..=COLS {
                self.nodes[Self::idx(gx, 0)].pinned = false;
            }
        }

        let grav = if closing {
            Vec2::new(0.0, 1250.0 * self.gravity * (0.4 + p * 1.4))
        } else {
            Vec2::new(0.0, 420.0 * self.gravity * (1.0 - p))
        };

        let settle_k = if closing {
            0.0
        } else {
            smoothstep(0.05, 0.92, p) * 0.35
        };

        for node in &mut self.nodes {
            if node.pinned {
                if !closing {
                    node.pos = Vec2::new(
                        self.rect.x + node.uv.x * self.rect.w,
                        self.rect.y + node.uv.y * self.rect.h,
                    );
                    node.prev = node.pos;
                }
                continue;
            }
            let vel = (node.pos - node.prev) * 0.94;
            let wave = (node.uv.y * 8.0 - self.elapsed * 10.0 + self.seed_f).sin()
                * 480.0
                * self.flutter
                * self.strength;
            let wind = Vec2::new(
                wave + if closing {
                    (node.uv.x - 0.5) * -320.0 * self.strength * p
                } else {
                    0.0
                },
                0.0,
            );
            node.prev = node.pos;
            node.pos += vel + (grav + wind) * (dt * dt);

            if settle_k > 0.0 {
                let target = Vec2::new(
                    self.rect.x + node.uv.x * self.rect.w,
                    self.rect.y + node.uv.y * self.rect.h,
                );
                node.pos = node.pos.lerp(target, settle_k);
            }
        }

        // Constraint relaxation passes.
        for _ in 0..4 {
            for gy in 0..=ROWS {
                for gx in 0..=COLS {
                    let i = Self::idx(gx, gy);
                    if gx < COLS {
                        self.solve_pair(i, Self::idx(gx + 1, gy), self.rest_dx, 0.85);
                    }
                    if gy < ROWS {
                        self.solve_pair(i, Self::idx(gx, gy + 1), self.rest_dy, 0.85);
                    }
                    if gx < COLS && gy < ROWS {
                        self.solve_pair(i, Self::idx(gx + 1, gy + 1), diag, 0.35);
                    }
                }
            }
        }

        self.rebuild_vertices(p);
        self.elapsed < self.duration
    }

    fn progress(&self) -> f32 {
        (self.elapsed / self.duration).clamp(0.0, 1.0)
    }

    fn frame_data(&self, viewport_w: f32, viewport_h: f32) -> EffectFrameData<'_> {
        let vw = viewport_w.max(1.0);
        let vh = viewport_h.max(1.0);
        EffectFrameData {
            shader: ShaderKind::Cloth,
            uniforms: EffectUniforms {
                viewport: [vw, vh, 1.0 / vw, 1.0 / vh],
                window_rect: [self.rect.x, self.rect.y, self.rect.w, self.rect.h],
                timing: [
                    self.progress(),
                    self.elapsed,
                    if self.phase.is_closing() { 1.0 } else { 0.0 },
                    self.seed_f,
                ],
                style_a: [self.strength, self.flutter, self.shading, self.shine],
                style_b: [self.gravity, 0.0, 0.0, 0.0],
                style_c: [0.0; 4],
            },
            vertices: &self.vertices,
            indices: &self.indices,
            particles: &[],
        }
    }
}
