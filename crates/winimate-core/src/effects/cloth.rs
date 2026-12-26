use std::f32::consts::PI;

use glam::Vec3;

use crate::config::ClothConfig;
use crate::effect::{
    EffectFrameData, EffectUniforms, MeshVertex, Phase, ShaderKind, WindowEffect, WindowRect,
};
use crate::effects::{build_grid_indices, smoothstep};
use crate::rng::Rng;

const COLS: usize = 26;
const ROWS: usize = 22;

#[derive(Clone, Copy)]
struct ClothNode {
    pos: Vec3,  // normalized sheet coordinates (x in ~[-0.5, 0.5], y in [-1, 0], z depth)
    prev: Vec3,
    rest: Vec3,
    start: Vec3,
    u: f32,
    v: f32,
    inv_mass: f32,
}

/// 3D hanging sheet cloth transition matching Hyprimate's Apache-2.0
/// `ClothTransitionStep.cpp` (curtain fold gathering on Open, quintic rod travel on Close,
/// column/row wind gust flutter, perspective projection, and light/shadow ramp shading).
pub struct ClothEffect {
    phase: Phase,
    rect: WindowRect,
    duration: f32,
    elapsed: f32,
    phase_a: f32,
    phase_b: f32,
    freq_a: f32,
    gust_columns: [f32; COLS + 1],
    strength: f32,
    flutter: f32,
    shading: f32,
    shine: f32,
    gravity: f32,
    travel_y: f32,
    moving: bool,
    settle_time: f32,
    nodes: Vec<ClothNode>,
    rest_dx: f32,
    rest_dy: f32,
    rest_diag: f32,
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

        let phase_a = rng.range(0.0, std::f32::consts::TAU);
        let phase_b = rng.range(0.0, std::f32::consts::TAU);
        let freq_a = rng.range(9.0, 13.0);

        // Sinusoidal gathered curtain header from Hyprimate's `curtain_grid()`.
        let mut header = [(0.0f32, 0.0f32); COLS + 1];
        for i in 1..=COLS {
            let angle = 1.1 * (10.0 * PI * (i as f32 - 0.5) / COLS as f32).sin();
            header[i] = (
                header[i - 1].0 + angle.cos() / COLS as f32,
                header[i - 1].1 + angle.sin() / COLS as f32,
            );
        }
        let header_end_x = header[COLS].0;

        let mut nodes = Vec::with_capacity((COLS + 1) * (ROWS + 1));
        for j in 0..=ROWS {
            let v = j as f32 / ROWS as f32;
            let row_inv_mass = if j == 0 {
                0.0
            } else {
                // Heavier bottom hem softens sudden whipping near the rod.
                0.65 + 0.35 * smoothstep(0.0, 0.5, v)
            };
            for (i, fold) in header.iter().enumerate() {
                let u = i as f32 / COLS as f32;
                let rest = Vec3::new(u - 0.5, -v, 0.0);
                let curtain = Vec3::new(
                    fold.0 - header_end_x * 0.5,
                    -v,
                    fold.1 * smoothstep(0.0, 0.18, v) * 0.85,
                );
                let start = if closing || phase.is_moving() { rest } else { curtain };
                nodes.push(ClothNode {
                    pos: start,
                    prev: start,
                    rest,
                    start,
                    u,
                    v,
                    inv_mass: row_inv_mass,
                });
            }
        }

        let mut gust_columns = [0.0f32; COLS + 1];
        for (col, slot) in gust_columns.iter_mut().enumerate() {
            *slot = (8.0 * PI * col as f32 / COLS as f32 + phase_a).sin();
        }

        let rest_dx = 1.0 / COLS as f32;
        let rest_dy = 1.0 / ROWS as f32;
        let rest_diag = (rest_dx * rest_dx + rest_dy * rest_dy).sqrt();

        let mut effect = Self {
            phase,
            rect,
            duration: duration.max(0.15),
            elapsed: 0.0,
            phase_a,
            phase_b,
            freq_a,
            gust_columns,
            strength: cfg.strength.clamp(0.0, 1.5),
            flutter: cfg.flutter.clamp(0.0, 1.0),
            shading: cfg.shading.clamp(0.0, 1.0),
            shine: cfg.shine.clamp(0.0, 1.0),
            gravity: cfg.gravity.clamp(0.0, 3.0),
            // Quintic travel down past the window height so it glides off smoothly.
            travel_y: -2.4,
            moving: phase.is_moving(),
            settle_time: 0.0,
            nodes,
            rest_dx,
            rest_dy,
            rest_diag,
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
        let inv_a = self.nodes[a].inv_mass;
        let inv_b = self.nodes[b].inv_mass;
        let sum = inv_a + inv_b;
        if sum <= 0.0 {
            return;
        }
        let delta = self.nodes[b].pos - self.nodes[a].pos;
        let dist = delta.length().max(1e-5);
        let correction = delta * (((dist - rest) / dist) * stiffness / sum);
        self.nodes[a].pos += correction * inv_a;
        self.nodes[b].pos -= correction * inv_b;
    }

    fn rebuild_vertices(&mut self, progress: f32) {
        self.vertices.clear();
        let closing = self.phase.is_closing();
        let moving = self.phase.is_moving();
        let alpha = if moving {
            if self.moving {
                1.0
            } else {
                1.0 - smoothstep(0.18, 0.48, self.settle_time)
            }
        } else if closing {
            1.0 - smoothstep(0.68, 1.0, progress)
        } else {
            smoothstep(0.0, 0.22, progress)
        };
        let w = self.rect.w;
        let h = self.rect.h;
        let d = (w * h).sqrt();
        let focal = 3.0 * d;
        let light = Vec3::new(-0.35, -0.55, 0.76).normalize();

        for j in 0..=ROWS {
            for i in 0..=COLS {
                let node = self.nodes[Self::idx(i, j)];
                let left = self.nodes[Self::idx(i.saturating_sub(1), j)].pos;
                let right = self.nodes[Self::idx((i + 1).min(COLS), j)].pos;
                let up = self.nodes[Self::idx(i, j.saturating_sub(1))].pos;
                let down = self.nodes[Self::idx(i, (j + 1).min(ROWS))].pos;

                let tx = right - left;
                let ty = down - up;
                let raw_n = tx.cross(ty);
                // Match Hyprimate `cloth.vert` aspect-scaled normal + ramp shade_coord.
                let scaled_n = Vec3::new(raw_n.x * h * d, raw_n.y * w * d, raw_n.z * w * h);
                let len_n = scaled_n.length();
                let (n, shade_coord) = if len_n >= 1e-8 && self.shading > 0.0 {
                    let nn = scaled_n / len_n;
                    let diff = nn.dot(light) - light.z;
                    let response = if diff >= 0.0 {
                        diff / (1.0 - light.z)
                    } else {
                        diff / (1.0 + light.z)
                    };
                    let shade = (response * 1.8 * self.shading).clamp(-1.0, 1.0);
                    let coord = if shade > 0.0 { shade * self.shine } else { shade };
                    (nn, coord)
                } else {
                    (Vec3::Z, 0.0)
                };

                // Perspective projection matching `ClothTransitionStep::outside`.
                let proj = focal / (focal - node.pos.z * d).max(0.25 * focal);
                let sx = self.rect.x + w * 0.5 + node.pos.x * w * proj;
                let sy = self.rect.y + h * 0.5 + (-node.pos.y * h - h * 0.5) * proj;

                self.vertices.push(MeshVertex {
                    pos: [sx, sy, node.pos.z.clamp(-2.0, 2.0) * 0.3],
                    _pad0: 0.0,
                    uv: [node.u, node.v],
                    normal_xy: [n.x, n.y],
                    params: [alpha, shade_coord, n.z, self.phase_a],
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

    fn on_move(&mut self, new_rect: WindowRect, _dt_sec: f32) {
        let dx = (new_rect.x - self.rect.x) / self.rect.w.max(1.0);
        let dy = -(new_rect.y - self.rect.y) / self.rect.h.max(1.0);
        // Shift hanging nodes opposite the window drag so fabric trails realistically behind the rod.
        for j in 1..=ROWS {
            for i in 0..=COLS {
                let k = Self::idx(i, j);
                self.nodes[k].pos.x = (self.nodes[k].pos.x - dx).clamp(-1.6, 1.6);
                self.nodes[k].pos.y = (self.nodes[k].pos.y - dy).clamp(-2.2, 0.8);
                self.nodes[k].prev.x -= dx;
                self.nodes[k].prev.y -= dy;
            }
        }
        self.rect = new_rect;
        self.moving = true;
        self.settle_time = 0.0;
    }

    fn end_move(&mut self) {
        self.moving = false;
        self.settle_time = 0.0;
    }

    fn step(&mut self, dt_sec: f32) -> bool {
        let dt = dt_sec.clamp(0.0, 0.033);
        self.elapsed += dt;
        let p = self.progress();
        let closing = self.phase.is_closing();
        let moving = self.phase.is_moving();
        if moving && !self.moving {
            self.settle_time += dt;
        }
        let substeps = 2;
        let sdt = dt / substeps as f32;

        for step_i in 0..substeps {
            let t = self.elapsed - dt + sdt * (step_i as f32 + 1.0);
            let sp = (t / self.duration).clamp(0.0, 1.0);
            let spread = if closing {
                0.0
            } else {
                smoothstep(0.0, 0.72, sp)
            };
            // Quintic ease-out rod travel matching Hyprimate `ClothTransitionStep.cpp`.
            let rod_dist = sp * sp * sp * (10.0 + sp * (-15.0 + 6.0 * sp));
            let damping = if moving {
                if self.moving { 0.962 } else { 0.89 }
            } else if closing {
                0.974
            } else {
                0.968 - 0.065 * smoothstep(0.70, 0.96, sp)
            };
            let settle_k = if moving {
                if self.moving { 0.015 } else { 0.14 + smoothstep(0.0, 0.4, self.settle_time) * 0.35 }
            } else if closing {
                0.0
            } else {
                smoothstep(0.78, 1.0, sp) * 0.42
            };
            let grav = Vec3::new(0.0, -3.4 * self.gravity, 0.0);

            for j in 0..=ROWS {
                let v = j as f32 / ROWS as f32;
                let row_mask = 0.25 + 1.15 * v;
                let row_gust = if self.flutter > 0.0 {
                    (self.freq_a * 1.15 * t + 2.4 * v + self.phase_b).sin()
                } else {
                    0.0
                };
                for i in 0..=COLS {
                    let k = Self::idx(i, j);
                    let node = self.nodes[k];
                    if j == 0 {
                        let target = if moving {
                            node.rest
                        } else if closing {
                            Vec3::new(node.start.x, node.start.y + self.travel_y * rod_dist, 0.0)
                        } else {
                            node.start.lerp(node.rest, spread)
                        };
                        self.nodes[k].prev = self.nodes[k].pos;
                        self.nodes[k].pos = target;
                        continue;
                    }

                    let left = self.nodes[Self::idx(i.saturating_sub(1), j)].pos;
                    let right = self.nodes[Self::idx((i + 1).min(COLS), j)].pos;
                    let up = self.nodes[Self::idx(i, j.saturating_sub(1))].pos;
                    let down = self.nodes[Self::idx(i, (j + 1).min(ROWS))].pos;
                    let raw_n = (right - left).cross(down - up);
                    let normal = if raw_n.length_squared() > 1e-8 {
                        raw_n.normalize()
                    } else {
                        Vec3::Z
                    };

                    let u = i as f32 / COLS as f32;
                    let ripple = (self.freq_a * 2.1 * t - 9.5 * u + 5.2 * v + self.phase_a).sin();
                    let gust_amp = self.flutter * (0.55 + 0.9 * self.strength) * row_mask;
                    let gust_wave = (self.gust_columns[i] * row_gust * 0.72 + ripple * 0.55) * gust_amp;
                    let side_sway = (self.freq_a * 0.85 * t + 3.5 * v + self.phase_b).cos() * gust_amp * 2.4;
                    let lift = (gust_wave.abs() * 1.4).min(4.0);
                    let force = grav
                        + Vec3::new(side_sway, lift, 0.0)
                        + normal * (gust_wave * 24.0 * normal.z.abs().max(0.35));

                    let vel = (node.pos - node.prev) * damping;
                    let mut next = node.pos + vel + force * (sdt * sdt);
                    if settle_k > 0.0 {
                        next = next.lerp(node.rest, settle_k);
                    }
                    // Keep Z bounded so dramatic bills never clip behind the camera.
                    next.z = next.z.clamp(-0.85, 0.85);
                    self.nodes[k].prev = node.pos;
                    self.nodes[k].pos = next;
                }
            }

            // Distance + shear + softer bending constraint relaxation so ripples propagate richly.
            for _ in 0..5 {
                for j in 0..=ROWS {
                    for i in 0..=COLS {
                        let k = Self::idx(i, j);
                        if i < COLS {
                            self.solve_pair(k, Self::idx(i + 1, j), self.rest_dx, 0.90);
                        }
                        if j < ROWS {
                            self.solve_pair(k, Self::idx(i, j + 1), self.rest_dy, 0.90);
                        }
                        if i < COLS && j < ROWS {
                            self.solve_pair(k, Self::idx(i + 1, j + 1), self.rest_diag, 0.36);
                            self.solve_pair(Self::idx(i + 1, j), Self::idx(i, j + 1), self.rest_diag, 0.36);
                        }
                        if i + 2 <= COLS {
                            self.solve_pair(k, Self::idx(i + 2, j), self.rest_dx * 2.0, 0.08);
                        }
                        if j + 2 <= ROWS {
                            self.solve_pair(k, Self::idx(i, j + 2), self.rest_dy * 2.0, 0.08);
                        }
                    }
                }
            }
        }

        self.rebuild_vertices(p);
        if moving {
            self.moving || self.settle_time < 0.48
        } else {
            self.elapsed < self.duration
        }
    }

    fn progress(&self) -> f32 {
        (self.elapsed / self.duration).clamp(0.0, 1.0)
    }

    fn bounds(&self) -> WindowRect {
        let mut min_x = self.rect.x;
        let mut min_y = self.rect.y;
        let mut max_x = self.rect.x + self.rect.w;
        let mut max_y = self.rect.y + self.rect.h;
        for v in &self.vertices {
            min_x = min_x.min(v.pos[0]);
            min_y = min_y.min(v.pos[1]);
            max_x = max_x.max(v.pos[0]);
            max_y = max_y.max(v.pos[1]);
        }
        WindowRect::new(min_x, min_y, (max_x - min_x).max(1.0), (max_y - min_y).max(1.0), self.rect.dpi_scale)
            .expanded(48.0, 48.0, 48.0)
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
                    self.phase_a,
                ],
                style_a: [self.strength, self.flutter, self.shading, self.shine],
                style_b: [self.gravity, 0.0, 0.0, 0.0],
                style_c: [0.0; 4],
                origin: [0.0; 4],
            },
            vertices: &self.vertices,
            indices: &self.indices,
            particles: &[],
        }
    }
}
