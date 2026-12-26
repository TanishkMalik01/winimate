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
@group(0) @binding(4) var clamp_samp: sampler;

struct FsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

struct AdvectOut {
    @location(0) pred_dye: vec4<f32>,
    @location(1) pred_age: vec4<f32>,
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

fn rect_distance(rel: vec2<f32>, halfsize: vec2<f32>) -> f32 {
    let q = abs(rel) - halfsize;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0);
}

fn body_distance(rel: vec2<f32>) -> f32 {
    let p = rel - u.head.xy;
    let half_s = max(u.body.xy, vec2<f32>(2.0));
    let r = min(u.body.z, min(half_s.x, half_s.y));
    return rect_distance(p, half_s - vec2<f32>(r)) - r;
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
    let scale = max(2.0 * min(u.body.x, u.body.y), 48.0);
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

@fragment
fn fs_main(in: FsOut) -> AdvectOut {
    let dt = clamp(u.step.x, 0.001, 0.04);
    let uv = in.uv;
    let shift = u.dirty.zw;
    let world = u.domain.xy + uv * u.domain.zw;
    let win_center = u.window_rect.xy + u.window_rect.zw * 0.5;
    let rel = world - win_center;

    let v = textureSampleLevel(u_vel, clamp_samp, uv, 0.0).xy + gather_drift(rel);
    let dom = max(u.domain.zw, vec2<f32>(1.0));
    let src = uv + shift - dt * v / dom;
    let inbounds = step(vec2<f32>(0.0), src) * step(src, vec2<f32>(1.0));
    let mask = inbounds.x * inbounds.y;
    let csrc = clamp(src, vec2<f32>(0.0), vec2<f32>(1.0));

    var out: AdvectOut;
    out.pred_dye = textureSampleLevel(u_dye, clamp_samp, csrc, 0.0) * mask;
    out.pred_age = textureSampleLevel(u_age, clamp_samp, csrc, 0.0) * mask;
    return out;
}
