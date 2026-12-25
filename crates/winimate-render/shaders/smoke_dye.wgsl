struct SmokeUniforms {
    viewport: vec4<f32>,
    window_rect: vec4<f32>,
    timing: vec4<f32>,
    style_a: vec4<f32>,
    style_b: vec4<f32>,
    style_c: vec4<f32>,
    domain: vec4<f32>,
    step: vec4<f32>,
    dirty: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: SmokeUniforms;
@group(0) @binding(1) var u_vel: texture_2d<f32>;
@group(0) @binding(2) var u_dye: texture_2d<f32>;
@group(0) @binding(3) var u_age: texture_2d<f32>;
@group(0) @binding(4) var u_window: texture_2d<f32>;
@group(0) @binding(5) var u_noise: texture_3d<f32>;
@group(0) @binding(6) var lin_samp: sampler;

struct FsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

struct DyeOut {
    @location(0) dye: vec4<f32>,
    @location(1) age: vec4<f32>,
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

fn conversion_phase(luv: vec2<f32>, s: f32, seed: f32, origin: vec2<f32>, order: f32) -> f32 {
    let c = clamp(luv, vec2<f32>(0.0), vec2<f32>(1.0)) - vec2<f32>(0.5);
    let edge = smoothstep(0.2, 0.98, 2.0 * max(abs(c.x), abs(c.y)));
    let broad = 0.62 * noise3(vec3<f32>(luv * 2.6, seed * 31.0))
              + 0.38 * noise3(vec3<f32>(luv * 7.3, seed * 31.0 + 7.0));
    var threshold = 0.7 - 0.36 * edge;
    let reach = clamp(length(clamp(luv, vec2<f32>(0.0), vec2<f32>(1.0)) - origin) / 1.1, 0.0, 1.0);
    threshold = mix(threshold, 0.3 + 0.55 * reach, max(order, 0.0));
    threshold = clamp(threshold + 0.5 * (broad - 0.5), 0.25, 0.9);
    if (s <= 0.0) {
        return 0.0;
    }
    return smoothstep(threshold - 0.25, threshold + 0.07, s);
}

fn material_at(luv: vec2<f32>, spread: f32) -> vec4<f32> {
    let aspect = u.window_rect.z / max(u.window_rect.w, 1.0);
    let r = spread * vec2<f32>(1.0, aspect);
    let c = clamp(luv, vec2<f32>(0.0), vec2<f32>(1.0));
    let s0 = textureSampleLevel(u_window, lin_samp, c, 0.0);
    let s1 = textureSampleLevel(u_window, lin_samp, clamp(c + vec2<f32>(r.x, r.y * 0.3), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let s2 = textureSampleLevel(u_window, lin_samp, clamp(c - vec2<f32>(r.x, r.y * 0.3), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let s3 = textureSampleLevel(u_window, lin_samp, clamp(c + vec2<f32>(-r.x * 0.3, r.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let s4 = textureSampleLevel(u_window, lin_samp, clamp(c - vec2<f32>(-r.x * 0.3, r.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    return s0 * 0.36 + (s1 + s2 + s3 + s4) * 0.16;
}

@fragment
fn fs_main(in: FsOut) -> DyeOut {
    let dt = clamp(u.step.x, 0.001, 0.04);
    let prev_smoke = u.step.y;
    let texel = vec2<f32>(1.0) / max(u.step.zw, vec2<f32>(1.0));
    let elapsed = u.timing.y;
    let closing = u.timing.z > 0.5;
    let seed = u.timing.w;
    let trail = u.style_a.z;
    let density_cfg = u.style_a.w;
    let variation = u.style_b.x;
    let smoke_amt = u.style_b.y;
    let presence = u.style_b.z;
    let origin = u.style_c.xy;
    let order = u.style_c.z;

    let uv = in.uv;
    let v = textureSampleLevel(u_vel, lin_samp, uv, 0.0).xy;
    let disp = dt * v / max(u.domain.zw, vec2<f32>(1.0));
    let src = clamp(uv - disp, vec2<f32>(0.0), vec2<f32>(1.0));

    // MacCormack-style anti-diffusion blend.
    let fwd = textureSampleLevel(u_dye, lin_samp, src, 0.0);
    let bwd = textureSampleLevel(u_dye, lin_samp, clamp(uv + disp, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let here = textureSampleLevel(u_dye, lin_samp, uv, 0.0);
    var dye = clamp(fwd + 0.5 * (here - bwd), vec4<f32>(0.0), vec4<f32>(3.0));
    // Clamp gently against neighborhood range to eliminate ringing.
    let lo = min(min(here, fwd), textureSampleLevel(u_dye, lin_samp, src + vec2<f32>(texel.x, 0.0), 0.0));
    let hi = max(max(here, fwd), textureSampleLevel(u_dye, lin_samp, src + vec2<f32>(0.0, texel.y), 0.0));
    dye = mix(fwd, clamp(dye, lo, hi), 0.55);

    let inbounds = step(vec2<f32>(0.0), uv - disp) * step(uv - disp, vec2<f32>(1.0));
    dye = dye * (inbounds.x * inbounds.y);
    let lifetime = 0.55 + 0.65 * trail;
    var age = textureSampleLevel(u_age, lin_samp, src, 0.0).r * inbounds.x * inbounds.y / max(dye.a, 0.001);
    age = clamp(age + dt * 0.85, 0.0, 1.6 * lifetime);

    // Aging decay slows when trail is high and accelerates once nothing feeds the plume.
    let life = age / lifetime;
    let decay = mix(2.1, 0.65, trail) * (0.55 + 1.35 * life * life) + select(0.0, 1.5, presence <= 0.0);
    dye = dye * exp(-dt * decay);
    let carried = dye.a;

    // Seed smoke directly from the unraveling / forming window colors (`material_at`).
    let world = u.domain.xy + uv * u.domain.zw;
    let wuv = (world - u.window_rect.xy) / max(u.window_rect.zw, vec2<f32>(1.0));
    let inside = step(0.0, wuv.x) * step(wuv.x, 1.0) * step(0.0, wuv.y) * step(wuv.y, 1.0);
    let full = (0.7 + 0.55 * density_cfg);
    let folds = 0.65 * noise3(vec3<f32>(wuv * 2.4, elapsed * 0.4 + seed * 21.0))
              + 0.35 * noise3(vec3<f32>(wuv * 5.8 + vec2<f32>(7.0, 3.0), elapsed * 0.8 + seed * 13.0)) - 0.5;
    let clumping = max(1.0 + (0.65 + 0.45 * variation) * folds, 0.2);

    if (inside > 0.5) {
        let moving = u.timing.z > 1.5;
        if (moving) {
            let rim_d = min(min(wuv.x, 1.0 - wuv.x), min(wuv.y, 1.0 - wuv.y));
            let rim = 1.0 - smoothstep(0.0, 0.30, rim_d);
            let mat = material_at(wuv, 0.025);
            let feed = presence * smoke_amt * (0.4 + 0.9 * rim);
            let deficit = max(full * clumping * feed - dye.a, 0.0);
            dye = dye + mat * (deficit * (1.0 - exp(-dt * 11.0)));
        } else if (closing) {
            let phase = conversion_phase(wuv, smoke_amt, seed, origin, order);
            let prev_phase = conversion_phase(wuv, prev_smoke, seed, origin, order);
            let delta = max(phase - prev_phase, 0.0);
            let drift = (vec2<f32>(
                noise3(vec3<f32>(wuv * 3.0, elapsed * 0.4 + 3.0)),
                noise3(vec3<f32>(wuv * 3.0 + vec2<f32>(9.0), elapsed * 0.4))
            ) - vec2<f32>(0.5)) * 0.04;
            let mat = material_at(wuv + drift * phase, 0.015);
            dye = dye + mat * (delta * 2.1 * full * clumping);
            // Keep the active unraveling rim fed so dense billows peel off cleanly.
            let rim = smoothstep(0.05, 0.45, phase) * (1.0 - smoothstep(0.65, 1.0, phase)) * presence;
            let deficit = max(full * clumping * rim - dye.a, 0.0);
            dye = dye + mat * (deficit * (1.0 - exp(-dt * 7.5)));
        } else {
            // Opening: seed rich window-colored cloud early, then condense into crisp window.
            let seed_env = smoothstep(0.0, 0.15, smoke_amt) * (1.0 - smoothstep(0.0, 0.35, u.timing.x));
            let mat = material_at(wuv, 0.035);
            let deficit = max(full * clumping * (0.3 + 0.7 * smoke_amt) - dye.a, 0.0);
            dye = dye + mat * (deficit * (1.0 - exp(-dt * (5.5 + 14.0 * seed_env))));
            // Fade dye slightly inside the already-solidified interior.
            let progress = 1.0 - smoke_amt;
            let farthest = max(origin, vec2<f32>(1.0) - origin);
            let reach = clamp(length(wuv - origin) / max(length(farthest), 0.1), 0.0, 1.0);
            let formed = smoothstep(0.45 * reach * reach, 0.45 * reach * reach + 0.35, progress);
            dye = dye * exp(-dt * 4.5 * smoothstep(0.65, 1.0, formed));
        }
    }

    let border = smoothstep(vec2<f32>(0.0), 6.0 * texel, uv) * smoothstep(vec2<f32>(0.0), 6.0 * texel, vec2<f32>(1.0) - uv);
    let final_dye = min(dye * (border.x * border.y), vec4<f32>(3.0));
    let out_age = age * carried / max(dye.a, 0.001) * final_dye.a;

    var out: DyeOut;
    out.dye = final_dye;
    out.age = vec4<f32>(out_age, 0.0, 0.0, 1.0);
    return out;
}
