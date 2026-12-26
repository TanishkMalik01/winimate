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
@group(0) @binding(1) var u_pressure: texture_2d<f32>;
@group(0) @binding(2) var u_divergence: texture_2d<f32>;
@group(0) @binding(3) var lin_samp: sampler;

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

@fragment
fn fs_main(in: FsOut) -> @location(0) vec4<f32> {
    let texel = vec2<f32>(1.0) / max(u.step.zw, vec2<f32>(1.0));
    let r = textureSampleLevel(u_pressure, lin_samp, in.uv + vec2<f32>(texel.x, 0.0), 0.0).x;
    let l = textureSampleLevel(u_pressure, lin_samp, in.uv - vec2<f32>(texel.x, 0.0), 0.0).x;
    let t = textureSampleLevel(u_pressure, lin_samp, in.uv + vec2<f32>(0.0, texel.y), 0.0).x;
    let b = textureSampleLevel(u_pressure, lin_samp, in.uv - vec2<f32>(0.0, texel.y), 0.0).x;
    let div = textureSampleLevel(u_divergence, lin_samp, in.uv, 0.0).x;
    return vec4<f32>(0.25 * (r + l + t + b - div), 0.0, 0.0, 1.0);
}
