struct SmokeUniforms {
    viewport: vec4<f32>,    // [vw, vh, 1/vw, 1/vh]
    window_rect: vec4<f32>, // [wx, wy, ww, wh]
    timing: vec4<f32>,      // [progress, elapsed, closing, seed]
    style_a: vec4<f32>,     // [strength, turbulence, trail, density]
    style_b: vec4<f32>,     // [variation, smoke_amt, presence, fade]
    style_c: vec4<f32>,     // [origin_u, origin_v, order_mode, res_ratio]
    domain: vec4<f32>,      // [dx, dy, dw, dh]
    step: vec4<f32>,        // [dt, prev_smoke, grid_w, grid_h]
    dirty: vec4<f32>,       // [dirty_ox, dirty_oy, 0, 0]
};

@group(0) @binding(0) var<uniform> u: SmokeUniforms;
@group(0) @binding(1) var u_vel: texture_2d<f32>;
@group(0) @binding(2) var u_dye: texture_2d<f32>;
@group(0) @binding(3) var u_age: texture_2d<f32>;
@group(0) @binding(4) var u_noise: texture_3d<f32>;
@group(0) @binding(5) var lin_samp: sampler;

struct FsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> FsOut {
    let x = f32((vid << 1u) & 2u);
    let y = f32(vid & 2u);
    var out: FsOut;
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

fn noise3(p: vec3<f32>) -> f32 {
    return textureSampleLevel(u_noise, lin_samp, (p + vec3<f32>(0.5)) / 32.0, 0.0).r;
}

fn curl_noise(p: vec3<f32>) -> vec2<f32> {
    let e = 0.07;
    let dx = noise3(p + vec3<f32>(e, 0.0, 0.0)) - noise3(p - vec3<f32>(e, 0.0, 0.0));
    let dy = noise3(p + vec3<f32>(0.0, e, 0.0)) - noise3(p - vec3<f32>(0.0, e, 0.0));
    return vec2<f32>(dy, -dx) / (2.0 * e);
}

fn vorticity(uv: vec2<f32>, texel: vec2<f32>) -> f32 {
    let r = textureSampleLevel(u_vel, lin_samp, uv + vec2<f32>(texel.x, 0.0), 0.0).y;
    let l = textureSampleLevel(u_vel, lin_samp, uv - vec2<f32>(texel.x, 0.0), 0.0).y;
    let t = textureSampleLevel(u_vel, lin_samp, uv + vec2<f32>(0.0, texel.y), 0.0).x;
    let b = textureSampleLevel(u_vel, lin_samp, uv - vec2<f32>(0.0, texel.y), 0.0).x;
    return 0.5 * ((r - l) - (t - b));
}

@fragment
fn fs_main(in: FsOut) -> @location(0) vec4<f32> {
    let dt = clamp(u.step.x, 0.001, 0.04);
    let elapsed = u.timing.y;
    let closing = u.timing.z > 0.5;
    let seed = u.timing.w;
    let strength = u.style_a.x;
    let turbulence = u.style_a.y;
    let density_cfg = u.style_a.w;
    let smoke_amt = u.style_b.y;
    let texel = vec2<f32>(1.0) / max(u.step.zw, vec2<f32>(1.0));
    let uv = in.uv;

    // Semi-Lagrangian velocity backtrace.
    let v_here = textureSampleLevel(u_vel, lin_samp, uv, 0.0).xy;
    let prev_uv = clamp(uv - dt * v_here / max(u.domain.zw, vec2<f32>(1.0)), vec2<f32>(0.0), vec2<f32>(1.0));
    var v = textureSampleLevel(u_vel, lin_samp, prev_uv, 0.0).xy;

    let world = u.domain.xy + uv * u.domain.zw;
    let win_center = u.window_rect.xy + u.window_rect.zw * 0.5;
    let rel = world - win_center;
    let extent = max(min(u.window_rect.z, u.window_rect.w), 64.0);
    let d_norm = length(rel) / extent;
    let dye = textureSampleLevel(u_dye, lin_samp, prev_uv, 0.0).a;
    let age = textureSampleLevel(u_age, lin_samp, prev_uv, 0.0).r / max(dye, 0.02);

    // Broad slow rolling folds + fine curling eddies + shredding tendrils (Hyprimate velocity.frag).
    let broad = curl_noise(vec3<f32>(world / extent * 1.45, elapsed * 0.35 + seed * 13.0));
    let fine = curl_noise(vec3<f32>(world / extent * 4.4 + vec2<f32>(19.0, 5.0), elapsed * 1.15 + seed * 7.0));
    var tendril = vec2<f32>(0.0);
    if (dye > 0.01) {
        tendril = curl_noise(vec3<f32>(world / extent * 8.6 + vec2<f32>(41.0, 13.0), elapsed * 1.85 + seed * 3.0));
    }

    let stir = (0.35 + 1.35 * turbulence) * (0.45 + 0.9 * strength) * extent;
    v = v + dt * stir * (broad * 0.72 + fine * 0.55 + tendril * 0.25 * clamp(dye, 0.0, 1.0));

    // Closing disperses smoke upward & slightly outward; Moving sheds a trailing wake opposite drag; Opening gathers inward.
    let moving = u.timing.z > 1.5;
    let radial = rel / max(length(rel), 1.0);
    let swirl = vec2<f32>(-radial.y, radial.x);
    if (moving) {
        let drag_vel = u.style_c.xy * 1800.0;
        let near = 1.0 - smoothstep(0.2, 1.4, d_norm);
        v = v - dt * drag_vel * (1.3 * near * (0.4 + 0.6 * strength));
        v.y = v.y - dt * extent * 0.25 * (0.35 + 0.65 * smoke_amt);
    } else if (closing) {
        let lift = extent * (0.42 + 0.85 * min(density_cfg, 1.6)) * (0.35 + 0.85 * smoke_amt);
        v.y = v.y - dt * lift;
        v = v + dt * extent * 0.55 * strength * (radial * 0.55 + swirl * (noise3(vec3<f32>(uv * 3.0, seed * 11.0)) * 2.0 - 1.0) * 0.65) * smoothstep(0.0, 0.8, 1.0 - d_norm * 0.6);
    } else {
        let pull = (1.0 - u.timing.x) * extent * (1.2 + 0.8 * strength);
        v = v + dt * pull * (-radial * 0.85 + swirl * 0.45) * smoothstep(0.05, 0.9, d_norm);
        v.y = v.y - dt * extent * 0.16 * (1.0 - u.timing.x);
    }

    // Vorticity confinement restores crisp rolling curls removed by numerical diffusion.
    let omega = vorticity(prev_uv, texel);
    let grad = vec2<f32>(
        abs(vorticity(prev_uv + vec2<f32>(texel.x, 0.0), texel)) - abs(vorticity(prev_uv - vec2<f32>(texel.x, 0.0), texel)),
        abs(vorticity(prev_uv + vec2<f32>(0.0, texel.y), texel)) - abs(vorticity(prev_uv - vec2<f32>(0.0, texel.y), texel))
    );
    let g_len = length(grad) + 1e-4;
    let n_grad = grad / g_len;
    v = v + dt * 15.0 * (0.4 + turbulence) * (1.0 + 0.35 * clamp(age, 0.0, 1.5)) * vec2<f32>(n_grad.y, -n_grad.x) * omega;

    // Gentle air drag + soft edge damping so fluid doesn't bounce off the domain boundary.
    v = v * exp(-dt * (0.65 + 0.35 * clamp(age, 0.0, 1.5)));
    let max_v = extent * 2.6;
    let sp = length(v);
    if (sp > max_v) {
        v = v * (max_v / sp);
    }
    let border = smoothstep(vec2<f32>(0.0), 4.0 * texel, uv) * smoothstep(vec2<f32>(0.0), 4.0 * texel, vec2<f32>(1.0) - uv);
    return vec4<f32>(v * border.x * border.y, 0.0, 1.0);
}
