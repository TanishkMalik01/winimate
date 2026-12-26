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
@group(0) @binding(4) var u_noise: texture_3d<f32>;
@group(0) @binding(5) var clamp_samp: sampler;
@group(0) @binding(6) var noise_samp: sampler;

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
    return textureSampleLevel(u_noise, noise_samp, (p + vec3<f32>(0.5)) / 32.0, 0.0).r;
}

fn curl_noise(p: vec3<f32>) -> vec2<f32> {
    let e = 0.07;
    let dx = noise3(p + vec3<f32>(e, 0.0, 0.0)) - noise3(p - vec3<f32>(e, 0.0, 0.0));
    let dy = noise3(p + vec3<f32>(0.0, e, 0.0)) - noise3(p - vec3<f32>(0.0, e, 0.0));
    return vec2<f32>(dy, -dx) / (2.0 * e);
}

fn rect_distance_out(rel: vec2<f32>, halfsize: vec2<f32>) -> vec3<f32> {
    let q = abs(rel) - halfsize;
    var outward: vec2<f32>;
    if (max(q.x, q.y) > 0.0) {
        let m = max(q, vec2<f32>(0.0));
        let len = max(length(m), 1e-4);
        outward = (m / len) * sign(rel);
    } else if (q.x > q.y) {
        outward = vec2<f32>(select(-1.0, 1.0, rel.x >= 0.0), 0.0);
    } else {
        outward = vec2<f32>(0.0, select(-1.0, 1.0, rel.y >= 0.0));
    }
    let sd = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0);
    return vec3<f32>(sd, outward.x, outward.y);
}

fn body_scale() -> f32 {
    return max(2.0 * min(u.body.x, u.body.y), 48.0);
}

fn body_mask(rel: vec2<f32>, t: f32, seed: f32, grow: f32) -> f32 {
    let q = rel - u.head.xy;
    let half_s = max(u.body.xy, vec2<f32>(2.0));
    let scale = body_scale();
    let shortest = min(half_s.x, half_s.y);
    let rounding = mix(0.45 * shortest, max(u.body.z, 0.2 * shortest), u.body.w);
    let sd = rect_distance_out(q, max(half_s - vec2<f32>(rounding), vec2<f32>(1.0))).x - rounding;
    let broad = noise3(vec3<f32>(q / scale * 1.9, t * 0.4 + seed * 5.0)) - 0.5;
    let fine = noise3(vec3<f32>(q / scale * 5.3 + vec2<f32>(3.0), t * 0.9 + seed * 3.0)) - 0.5;
    let d = sd + (broad * 0.7 + fine * 0.3) * scale - grow * scale;
    return 1.0 - smoothstep(-0.16 * scale, 0.02 * scale, d);
}

fn vorticity(uv: vec2<f32>, texel: vec2<f32>) -> f32 {
    let r = textureSampleLevel(u_vel, clamp_samp, uv + vec2<f32>(texel.x, 0.0), 0.0).y;
    let l = textureSampleLevel(u_vel, clamp_samp, uv - vec2<f32>(texel.x, 0.0), 0.0).y;
    let t = textureSampleLevel(u_vel, clamp_samp, uv + vec2<f32>(0.0, texel.y), 0.0).x;
    let b = textureSampleLevel(u_vel, clamp_samp, uv - vec2<f32>(0.0, texel.y), 0.0).x;
    return 0.5 * ((r - l) - (t - b));
}

@fragment
fn fs_main(in: FsOut) -> @location(0) vec4<f32> {
    let dt = clamp(u.step.x, 0.001, 0.04);
    let elapsed = u.timing.y;
    let moving = u.timing.z > 1.5;
    let seed = u.timing.w;
    let strength = u.style_a.x;
    let turbulence = u.style_a.y;
    let density_cfg = u.style_a.w;
    let smoke_amt = u.style_b.y;
    let texel = vec2<f32>(1.0) / max(u.step.zw, vec2<f32>(1.0));
    let dom = max(u.domain.zw, vec2<f32>(1.0));
    let uv = in.uv;
    let shift = u.dirty.zw;

    // Reproject previous world-anchored velocity before semi-Lagrangian backtrace.
    let p = uv + shift;
    let p_in = step(vec2<f32>(0.0), p) * step(p, vec2<f32>(1.0));
    let cp = clamp(p, vec2<f32>(0.0), vec2<f32>(1.0));
    let v_here = textureSampleLevel(u_vel, clamp_samp, cp, 0.0).xy;
    let prev_uv = clamp(p - dt * v_here / dom, vec2<f32>(0.0), vec2<f32>(1.0));
    var v = textureSampleLevel(u_vel, clamp_samp, prev_uv, 0.0).xy * (p_in.x * p_in.y);

    let world = u.domain.xy + uv * dom;
    let win_center = u.window_rect.xy + u.window_rect.zw * 0.5;
    let rel = world - win_center;
    let extent = max(min(u.window_rect.z, u.window_rect.w), 48.0);
    let scale = body_scale();
    let half_s = max(u.body.xy, vec2<f32>(2.0));
    let rad = min(u.body.z, min(half_s.x, half_s.y));
    let rdo = rect_distance_out(rel - u.head.xy, max(half_s - vec2<f32>(rad), vec2<f32>(1.0)));
    let sd = rdo.x - rad;
    let outward = rdo.yz;
    let mass = u.body.w;
    let transit = u.head.z;
    let attract = u.head.w;
    let head_vel = u.motion.xy;
    let wind = u.motion.z;
    let dispersal = u.motion.w;
    let cohesion = u.flow.x;
    let settle = u.flow.y;
    let lifetime = max(u.flow.z, 0.1);

    let massed = max(mass, transit);
    let density = textureSampleLevel(u_dye, clamp_samp, cp, 0.0).a * (p_in.x * p_in.y);
    let age_raw = textureSampleLevel(u_age, clamp_samp, cp, 0.0).r * (p_in.x * p_in.y);
    let life = clamp(age_raw / max(density, 0.002) / lifetime, 0.0, 1.5);
    let speed = length(head_vel);
    let moving_amt = smoothstep(30.0, 700.0, speed);
    let heading = select(vec2<f32>(0.0), head_vel / max(speed, 1e-3), speed > 0.001);

    // Core circulation inside the rounded boiling body mass (Hyprimate velocity.frag).
    let body = body_mask(rel, elapsed, seed, 0.06 + 0.14 * smoke_amt);
    let interior = body_mask(rel, elapsed, seed, -0.1) * massed * (1.0 - dispersal);
    let q = rel - u.head.xy;
    let rear = clamp(dot(q / max(half_s, vec2<f32>(1.0)), -heading), 0.0, 1.0);
    let follow = body * (1.0 - 0.9 * moving_amt * rear * (1.0 - interior)) * (1.0 - dispersal);
    let circ = curl_noise(vec3<f32>(q / scale * 1.7, elapsed * 0.55 + seed * 4.0))
             * scale * (0.45 + 0.85 * turbulence) * massed;
    let core_vel = select(head_vel, head_vel * 0.35, moving);
    v = mix(v, core_vel + circ, 1.0 - exp(-dt * (5.0 * follow + 14.0 * interior)));

    // Loose smoke outside the body curls independently as it ages.
    let loose = (1.0 - body) * (1.0 - transit) * smoothstep(0.004, 0.06, density);
    let rolling = smoothstep(0.06, 0.4, life);
    let shredding = smoothstep(0.35, 0.85, life);

    // Cohesion & protective shell pull loose smoke around the head along curling paths.
    let outside = smoothstep(0.0, 0.06 * scale, sd);
    let inward = -outward;
    let handed = noise3(vec3<f32>(rel / extent * 0.9, seed * 9.0 + elapsed * 0.15)) * 2.0 - 1.0;
    let swirl = vec2<f32>(-inward.y, inward.x) * handed;
    let pull = cohesion * outside * scale * (2.6 + 2.6 * min(sd / scale, 1.5));
    let shell = massed * outside * (1.0 - smoothstep(0.2 * scale, 0.55 * scale, sd))
              * (1.0 - 0.85 * rear) * (1.0 - dispersal) * (1.0 - 0.8 * settle);
    v = v + dt * (pull * (inward + 0.45 * swirl) + shell * scale * 4.2 * (inward + 0.6 * swirl));
    v = v * exp(-dt * 3.5 * cohesion * (1.0 - outside));

    // Closing attraction pulls unravelled window material toward the swirling head.
    let from_head = rel - u.head.xy;
    let head_dist = length(from_head);
    if (attract > 0.0) {
        let to_head = -from_head / max(head_dist, 1.0);
        let reach = outside * (1.0 - smoothstep(1.2 * extent, 2.6 * extent, head_dist));
        let target_v = head_vel * 0.8 + to_head * scale * 2.8 * min(head_dist / scale, 1.6);
        v = mix(v, target_v, 1.0 - exp(-dt * 5.0 * attract * reach * min(density * 4.0, 1.0)));
    }

    // Swirl wind current wraps tendrils gracefully around the moving/forming head.
    if (abs(wind) > 0.001) {
        let core = 0.7 * scale;
        let profile = 2.0 * head_dist * core / (head_dist * head_dist + core * core);
        let radial = from_head / max(head_dist, 1.0);
        let gust = 1.0 + 0.6 * (1.0 + u.style_b.x) * (noise3(vec3<f32>(world / extent * 1.3, elapsed * 0.45 + seed * 17.0)) - 0.5);
        v = v + dt * wind * scale * 4.5 * profile * gust * (vec2<f32>(-radial.y, radial.x) - 0.3 * radial + vec2<f32>(0.0, -0.15));
    }

    // Broad slow folds + small fast eddies anchored to screen space.
    let broad = curl_noise(vec3<f32>(world / extent * 1.4, elapsed * 0.3 + seed * 13.0));
    let fine = curl_noise(vec3<f32>(world / extent * 4.6 + vec2<f32>(19.0), elapsed * 1.1 + seed * 7.0));
    let vicinity = 1.0 - smoothstep(0.3 * scale, 1.6 * scale, sd);
    let stir = turbulence * (0.55 + 0.6 * strength) * extent * (0.65 + 0.75 * moving_amt * vicinity + 1.8 * dispersal);
    v = v + dt * stir * (broad * 0.78 + fine * 0.52) * (0.35 + 0.65 * min(density * 2.0, 1.0));

    // Only compute fine tendril curl where smoke actually exists.
    if (density > 0.01) {
        let tendrils = curl_noise(vec3<f32>(world / extent * 8.2 + vec2<f32>(41.0), elapsed * 1.7 + seed * 3.0));
        v = v + dt * turbulence * extent * 2.6 * (0.4 + 0.6 * rolling) * tendrils * min(density * 2.5, 1.0) * (1.0 - 0.5 * body);
    }

    // Buoyancy lift + gentle outward dispersal on Close fadeout.
    v.y = v.y - dt * extent * min(density_cfg, 1.5) * (0.18 + 0.95 * dispersal + 0.30 * loose * rolling);
    if (dispersal > 0.001) {
        let radial = from_head / max(head_dist, 1.0);
        v = v + dt * dispersal * (1.0 - attract) * extent * 0.55 * radial * (1.0 - 0.5 * outside);
    }

    // Safe, clamped vorticity confinement (normalized by extent so high pixel/s speeds never explode).
    let inv_e = 1.0 / extent;
    let omega = clamp(vorticity(cp, texel) * inv_e, -8.0, 8.0);
    let o_r = abs(clamp(vorticity(cp + vec2<f32>(texel.x, 0.0), texel) * inv_e, -8.0, 8.0));
    let o_l = abs(clamp(vorticity(cp - vec2<f32>(texel.x, 0.0), texel) * inv_e, -8.0, 8.0));
    let o_t = abs(clamp(vorticity(cp + vec2<f32>(0.0, texel.y), texel) * inv_e, -8.0, 8.0));
    let o_b = abs(clamp(vorticity(cp - vec2<f32>(0.0, texel.y), texel) * inv_e, -8.0, 8.0));
    let grad = vec2<f32>(o_r - o_l, o_t - o_b);
    let n_grad = grad / (length(grad) + 1e-4);
    v = v + dt * (2.8 + 4.2 * turbulence) * (1.0 + 0.45 * loose * rolling + 0.25 * shredding) * extent * vec2<f32>(n_grad.y, -n_grad.x) * omega;

    // Air drag + speed cap keeps motion silky with zero jitter/spikes.
    let air = 0.65 + 3.2 * moving_amt * vicinity * (1.0 - body) * (1.0 - dispersal);
    v = v * exp(-dt * mix(air, 0.55 + 0.85 * life, loose));
    let max_v = extent * 2.1;
    let sp = length(v);
    if (sp > max_v) {
        v = v * (max_v / sp);
    }
    let border = smoothstep(vec2<f32>(0.0), 4.0 * texel, uv) * smoothstep(vec2<f32>(0.0), 4.0 * texel, vec2<f32>(1.0) - uv);
    return vec4<f32>(v * border.x * border.y, 0.0, 1.0);
}
