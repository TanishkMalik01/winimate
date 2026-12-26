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
    body: vec4<f32>,
    head: vec4<f32>,
    motion: vec4<f32>,
    flow: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: SmokeUniforms;
@group(0) @binding(1) var u_vel: texture_2d<f32>;
@group(0) @binding(2) var u_dye: texture_2d<f32>;
@group(0) @binding(3) var u_age: texture_2d<f32>;
@group(0) @binding(4) var u_pred_dye: texture_2d<f32>;
@group(0) @binding(5) var u_pred_age: texture_2d<f32>;
@group(0) @binding(6) var u_window: texture_2d<f32>;
@group(0) @binding(7) var u_noise: texture_3d<f32>;
@group(0) @binding(8) var clamp_samp: sampler;
@group(0) @binding(9) var noise_samp: sampler;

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
    return textureSampleLevel(u_noise, noise_samp, (p + vec3<f32>(0.5)) / 32.0, 0.0).r;
}

fn rect_distance(rel: vec2<f32>, halfsize: vec2<f32>) -> f32 {
    let q = abs(rel) - halfsize;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0);
}

fn body_scale() -> f32 {
    return max(2.0 * min(u.body.x, u.body.y), 48.0);
}

fn body_distance(rel: vec2<f32>) -> f32 {
    let q = rel - u.head.xy;
    let half_s = max(u.body.xy, vec2<f32>(2.0));
    let r = min(u.body.z, min(half_s.x, half_s.y));
    return rect_distance(q, max(half_s - vec2<f32>(r), vec2<f32>(1.0))) - r;
}

fn body_mask(rel: vec2<f32>, t: f32, seed: f32, grow: f32) -> f32 {
    let q = rel - u.head.xy;
    let half_s = max(u.body.xy, vec2<f32>(2.0));
    let scale = body_scale();
    let shortest = min(half_s.x, half_s.y);
    let rounding = mix(0.45 * shortest, max(u.body.z, 0.2 * shortest), u.body.w);
    let sd = rect_distance(q, max(half_s - vec2<f32>(rounding), vec2<f32>(1.0))) - rounding;
    let broad = noise3(vec3<f32>(q / scale * 1.9, t * 0.4 + seed * 5.0)) - 0.5;
    let fine = noise3(vec3<f32>(q / scale * 5.3 + vec2<f32>(3.0), t * 0.9 + seed * 3.0)) - 0.5;
    let d = sd + (broad * 0.7 + fine * 0.3) * scale - grow * scale;
    return 1.0 - smoothstep(-0.16 * scale, 0.02 * scale, d);
}

fn gather_drift(rel: vec2<f32>) -> vec2<f32> {
    let attract = u.head.w;
    let cohesion = u.flow.x;
    if (attract <= 0.0 && cohesion <= 0.0) {
        return vec2<f32>(0.0);
    }
    let from_head = rel - u.head.xy;
    let dist = length(from_head);
    let to_head = -from_head / max(dist, 1.0);
    let scale = body_scale();
    let sd = body_distance(rel);
    let outside = smoothstep(0.1 * scale, 0.6 * scale, sd);
    let extent = max(min(u.window_rect.z, u.window_rect.w), 48.0);
    let reach = 1.0 - smoothstep(1.2 * extent, 2.8 * extent, dist);
    var drift = attract * reach * (
        to_head * outside * scale * 1.8 * min(dist / scale, 2.0)
        + u.motion.xy * 0.7 * smoothstep(0.0, 0.3 * scale, sd)
    );
    drift = drift + cohesion * outside * to_head * scale * (1.2 + 1.5 * min(sd / scale, 1.5));
    return drift;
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

fn opening_material(rel: vec2<f32>, luv: vec2<f32>, dye_a: f32, smoke_amt: f32, seed: f32, origin: vec2<f32>, extent: f32) -> f32 {
    if (smoke_amt <= 0.0) {
        return 1.0;
    }
    let progress = 1.0 - smoke_amt;
    let farthest = max(origin, vec2<f32>(1.0) - origin);
    let reach = clamp(length(luv - origin) / max(length(farthest), 0.1), 0.0, 1.0);
    let grain = 0.68 * noise3(vec3<f32>(luv * 4.0, seed * 31.0))
              + 0.32 * noise3(vec3<f32>(luv * 13.0, seed * 31.0 + 7.0));
    let arrival = 0.50 * reach * reach + 0.12 * grain;
    let body = 1.0 - smoothstep(-0.06, 0.07, body_distance(rel) / extent + 0.1 * (grain - 0.5));
    let contact = smoothstep(0.025, 0.30, dye_a) * body;
    return smoothstep(arrival, arrival + 0.31, progress) * mix(contact, 1.0, smoothstep(0.70, 1.0, progress));
}

fn material_at(luv: vec2<f32>, spread: f32) -> vec4<f32> {
    let aspect = u.window_rect.z / max(u.window_rect.w, 1.0);
    let r = spread * vec2<f32>(1.0, aspect);
    let c = clamp(luv, vec2<f32>(0.0), vec2<f32>(1.0));
    let s0 = textureSampleLevel(u_window, clamp_samp, c, 0.0);
    let s1 = textureSampleLevel(u_window, clamp_samp, clamp(c + vec2<f32>(r.x, r.y * 0.3), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let s2 = textureSampleLevel(u_window, clamp_samp, clamp(c - vec2<f32>(r.x, r.y * 0.3), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let s3 = textureSampleLevel(u_window, clamp_samp, clamp(c + vec2<f32>(-r.x * 0.3, r.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let s4 = textureSampleLevel(u_window, clamp_samp, clamp(c - vec2<f32>(-r.x * 0.3, r.y), vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    return s0 * 0.36 + (s1 + s2 + s3 + s4) * 0.16;
}

@fragment
fn fs_main(in: FsOut) -> DyeOut {
    let dt = clamp(u.step.x, 0.001, 0.04);
    let prev_smoke = u.step.y;
    let grid = max(u.step.zw, vec2<f32>(1.0));
    let texel = vec2<f32>(1.0) / grid;
    let elapsed = u.timing.y;
    let moving = u.timing.z > 1.5;
    let opening = !moving && u.timing.z < 0.5;
    let seed = u.timing.w;
    let trail = u.style_a.z;
    let density_cfg = u.style_a.w;
    let variation = u.style_b.x;
    let smoke_amt = u.style_b.y;
    let presence = u.style_b.z;
    let origin = u.style_c.xy;
    let order = u.style_c.z;
    let mass = u.body.w;
    let transit = u.head.z;
    let dispersal = u.motion.w;
    let cohesion = u.flow.x;
    let settle = u.flow.y;
    let lifetime = max(u.flow.z, 0.1);

    let uv = in.uv;
    let dom = max(u.domain.zw, vec2<f32>(1.0));
    let world = u.domain.xy + uv * dom;
    let win_center = u.window_rect.xy + u.window_rect.zw * 0.5;
    let rel = world - win_center;
    let half_win = max(u.window_rect.zw * 0.5, vec2<f32>(1.0));
    let extent = max(min(u.window_rect.z, u.window_rect.w), 48.0);
    let scale = body_scale();
    let shift = u.dirty.zw;

    // True MacCormack correction using the separate advect prediction pass (`u_pred_dye` / `u_pred_age`).
    let v = textureSampleLevel(u_vel, clamp_samp, uv, 0.0).xy + gather_drift(rel);
    let disp = dt * v / dom;
    let p_prev = uv + shift;
    let src = p_prev - disp;
    let predicted = textureSampleLevel(u_pred_dye, clamp_samp, uv, 0.0);
    let cur_prev = textureSampleLevel(u_dye, clamp_samp, clamp(p_prev, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let rev_pred = textureSampleLevel(u_pred_dye, clamp_samp, clamp(uv + disp, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    var dye = predicted + 0.5 * (cur_prev - rev_pred);

    let last = vec2<i32>(i32(grid.x) - 1, i32(grid.y) - 1);
    let base = vec2<i32>(floor(clamp(src, vec2<f32>(0.0), vec2<f32>(1.0)) * grid - vec2<f32>(0.5)));
    let a = textureLoad(u_dye, clamp(base, vec2<i32>(0), last), 0);
    let b = textureLoad(u_dye, clamp(base + vec2<i32>(1, 0), vec2<i32>(0), last), 0);
    let c = textureLoad(u_dye, clamp(base + vec2<i32>(0, 1), vec2<i32>(0), last), 0);
    let d = textureLoad(u_dye, clamp(base + vec2<i32>(1, 1), vec2<i32>(0), last), 0);
    dye = clamp(dye, min(min(a, b), min(c, d)), max(max(a, b), max(c, d)));

    let pred_age = textureSampleLevel(u_pred_age, clamp_samp, uv, 0.0).r;
    let prev_age = textureSampleLevel(u_age, clamp_samp, clamp(p_prev, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).r;
    let rev_age = textureSampleLevel(u_pred_age, clamp_samp, clamp(uv + disp, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).r;
    var age_mass = pred_age + 0.5 * (prev_age - rev_age);
    let aa = textureLoad(u_age, clamp(base, vec2<i32>(0), last), 0).r;
    let ab = textureLoad(u_age, clamp(base + vec2<i32>(1, 0), vec2<i32>(0), last), 0).r;
    let ac = textureLoad(u_age, clamp(base + vec2<i32>(0, 1), vec2<i32>(0), last), 0).r;
    let ad = textureLoad(u_age, clamp(base + vec2<i32>(1, 1), vec2<i32>(0), last), 0).r;
    age_mass = clamp(age_mass, min(min(aa, ab), min(ac, ad)), max(max(aa, ab), max(ac, ad)));

    let inbounds = step(vec2<f32>(0.0), src) * step(src, vec2<f32>(1.0));
    let mask = inbounds.x * inbounds.y;
    dye = max(dye * mask, vec4<f32>(0.0));
    var age = clamp(age_mass * mask / max(dye.a, 0.0005), 0.0, 1.6 * lifetime);

    // Organic ragged boiling material outline (no hard rectangular box edges!).
    let wuv = rel / (2.0 * half_win) + vec2<f32>(0.5);
    let q = rel - u.head.xy;
    let buv = q / max(2.0 * u.body.xy, vec2<f32>(2.0)) + vec2<f32>(0.5);
    let luv = mix(buv, wuv, transit);
    let sd = body_distance(rel);
    let fray_n = 0.65 * noise3(vec3<f32>(luv * 4.3, seed * 17.0))
               + 0.35 * noise3(vec3<f32>(luv * 11.0 + vec2<f32>(5.0), seed * 23.0)) - 0.5;
    let mat_d = mix(sd, rect_distance(rel, half_win), transit) + fray_n * 0.5 * scale * (1.0 - transit);
    let cell = dom.x * texel.x;
    let inside = 1.0 - smoothstep(-cell, cell, mat_d);
    let body = body_mask(rel, elapsed, seed, 0.06 + 0.14 * smoke_amt);
    let core = body_mask(rel, elapsed, seed, 0.0);
    let formed = select(0.0, opening_material(rel, wuv, dye.a, smoke_amt, seed, origin, extent), opening);
    let phase = select(conversion_phase(luv, smoke_amt, seed, origin, order), 1.0 - formed, opening);
    let massed = max(mass, transit);

    age = min(age + dt * (1.0 - body) * (1.0 - transit), 1.6 * lifetime);
    let life = age / lifetime;
    let patches = noise3(vec3<f32>(world / extent * 3.4, elapsed * 0.6 + seed * 9.0));
    let ageing = ((0.8 + 7.5 * life * life) * (1.0 + 0.4 * smoothstep(0.2, 0.7, life) * (patches - 0.4))
                + 4.0 * (1.0 - smoothstep(0.04, 0.5, dye.a)) * smoothstep(0.3, 0.8, life)
                + 16.0 * smoothstep(0.85, 1.1, life)) / lifetime;
    let wake_decay = mix(ageing, mix(2.4, 0.55, trail) * (1.0 + 0.5 * mass), transit);
    var decay = mix(wake_decay, 0.25, body * (1.0 - dispersal)) + 2.4 * dispersal * (0.1 + 2.6 * patches * patches);
    let bound = smoothstep(0.60, 1.0, formed);
    decay = decay + select(10.0 * (1.0 - phase), 4.0 * bound, opening) * inside * (0.25 + cohesion + 0.3 * settle);
    let full = (0.58 + 0.58 * massed) * (0.62 + 0.52 * density_cfg);
    decay = decay + 2.5 * transit * max(dye.a - 1.3 * full, 0.0);
    let edge_d = min(uv, vec2<f32>(1.0) - uv);
    let ragged = noise3(vec3<f32>(world / extent * 2.6, elapsed * 0.3 + seed * 3.0));
    decay = decay + 9.0 * (1.0 - smoothstep(0.015, 0.04 + 0.06 * ragged, min(edge_d.x, edge_d.y)));
    dye = dye * exp(-dt * decay);
    let carried = dye.a;

    // Seed newly unravelled material on Close or moving drags.
    let drift = (vec2<f32>(
        noise3(vec3<f32>(luv * 3.0, elapsed * 0.4 + 3.0)),
        noise3(vec3<f32>(luv * 3.0 + vec2<f32>(9.0), elapsed * 0.4))
    ) - vec2<f32>(0.5)) * 0.05;
    if (!opening && !moving) {
        let prev_phase = conversion_phase(luv, prev_smoke, seed, origin, order);
        dye = dye + material_at(luv, 0.014) * max(phase - prev_phase, 0.0) * inside * 1.75 * (1.0 - 0.35 * massed);
    }

    // Sustain the swirling smoke body with seeded billowing folds.
    let feed = mix(core, body_mask(rel, elapsed, seed, -0.14), mass);
    var sustain = feed * mix(phase, 1.0, transit * smoke_amt) * presence * (1.0 - dispersal);
    if (opening) {
        sustain = max(feed, 0.65 * body) * (1.0 - bound * inside) * presence * (1.0 - smoothstep(0.87, 1.0, 1.0 - smoke_amt));
    } else if (moving) {
        sustain = max(feed, 0.5 * body) * smoke_amt * presence;
    }
    let folded = q / scale;
    let folds = 0.65 * noise3(vec3<f32>(folded * 1.8, elapsed * 0.3 + seed * 21.0))
              + 0.35 * noise3(vec3<f32>(folded * 4.4 + vec2<f32>(7.0), elapsed * 0.7 + seed * 13.0)) - 0.5;
    let clumping = max(1.0 + (0.6 * variation + 1.0 * transit) * folds, 0.15);
    let deficit = max(full * clumping * sustain - dye.a, 0.0);
    let recharge = select(dt * 5.5, dt * 8.5 + 2.7 * max(prev_smoke - smoke_amt, 0.0), opening);
    let sample_uv = mix(luv + drift * phase, clamp(buv, vec2<f32>(0.0), vec2<f32>(1.0)), transit);
    dye = dye + material_at(sample_uv, 0.03 + 0.07 * transit) * deficit * (1.0 - exp(-recharge));

    // Shed irregular clumps from rear/flanks during drag or head transit.
    let spd = length(u.motion.xy);
    if (massed > 0.0 && spd > 20.0) {
        let heading = u.motion.xy / max(spd, 1e-3);
        let rear = dot(q / max(u.body.xy, vec2<f32>(1.0)), -heading);
        let band = smoothstep(-0.12 * scale, 0.02 * scale, sd)
                 * (1.0 - smoothstep(0.05 * scale, 0.32 * scale, sd))
                 * smoothstep(-0.2, 0.6, rear);
        let puffs = smoothstep(0.5 - 0.1 * variation, 0.8, noise3(vec3<f32>(q / scale * 3.2, elapsed * 2.3 + seed * 7.0)));
        let shed = band * puffs * massed * mix(phase, 1.0, transit) * presence * smoothstep(40.0, 520.0, spd);
        dye = dye + material_at(clamp(buv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.05) * shed * trail * dt * 9.0 * clamp(1.0 - dye.a / max(full, 0.05), 0.0, 1.0);
    }

    let border = smoothstep(vec2<f32>(0.0), 6.0 * texel, uv) * smoothstep(vec2<f32>(0.0), 6.0 * texel, vec2<f32>(1.0) - uv);
    let final_dye = min(dye * (border.x * border.y), vec4<f32>(3.0));
    let out_age = age * carried / max(dye.a, 0.0005) * final_dye.a;

    var out: DyeOut;
    out.dye = final_dye;
    out.age = vec4<f32>(out_age, 0.0, 0.0, 1.0);
    return out;
}
