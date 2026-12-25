struct Uniforms {
    viewport: vec4<f32>,
    window_rect: vec4<f32>,
    timing: vec4<f32>,
    style_a: vec4<f32>,
    style_b: vec4<f32>,
    style_c: vec4<f32>,
    origin: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var win_tex: texture_2d<f32>;
@group(0) @binding(2) var win_samp: sampler;

struct MeshIn {
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) normal_xy: vec2<f32>,
    @location(3) params: vec4<f32>,
};

struct MeshOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) world_px: vec2<f32>,
};

fn to_clip(px: vec2<f32>, z: f32) -> vec4<f32> {
    let local = px - u.origin.xy;
    let ndc_x = (local.x * u.viewport.z) * 2.0 - 1.0;
    let ndc_y = 1.0 - (local.y * u.viewport.w) * 2.0;
    return vec4<f32>(ndc_x, ndc_y, clamp(0.5 - z * 0.25, 0.0, 1.0), 1.0);
}

fn hash21(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    p3 = p3 + dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash21(i), hash21(i + vec2<f32>(1.0, 0.0)), s.x),
        mix(hash21(i + vec2<f32>(0.0, 1.0)), hash21(i + vec2<f32>(1.0, 1.0)), s.x),
        s.y
    );
}

// Fallback single-pass smoke shader used only if Rgba16Float fluid targets are unsupported.
@vertex
fn vs_mesh(in: MeshIn) -> MeshOut {
    var out: MeshOut;
    out.clip_pos = to_clip(in.pos.xy, in.pos.z);
    out.uv = in.uv;
    out.world_px = in.pos.xy;
    return out;
}

@fragment
fn fs_mesh(in: MeshOut) -> @location(0) vec4<f32> {
    let wuv = (in.world_px - u.window_rect.xy) / max(u.window_rect.zw, vec2<f32>(1.0));
    let smoke_amt = u.style_b.y;
    let fade = u.style_b.w;
    let n = vnoise(wuv * 6.0 + vec2<f32>(u.timing.w * 10.0, u.timing.y * 1.1));
    let inside = step(0.0, wuv.x) * step(wuv.x, 1.0) * step(0.0, wuv.y) * step(wuv.y, 1.0);
    let base = textureSampleLevel(win_tex, win_samp, clamp(wuv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0) * inside;
    let mask = 1.0 - smoothstep(smoke_amt - 0.25, smoke_amt + 0.15, n * 0.65 + (1.0 - wuv.y) * 0.35);
    let haze = mix(base.rgb, vec3<f32>(0.72, 0.74, 0.76), smoke_amt * 0.55);
    let a = base.a * mask * fade;
    if (a < 0.01) {
        discard;
    }
    return vec4<f32>(haze * a, a);
}

struct PartIn {
    @location(0) pos_size: vec4<f32>,
    @location(1) vel_rot: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) extra: vec4<f32>,
};

@vertex
fn vs_particle(@builtin(vertex_index) _vid: u32, _in: PartIn) -> @builtin(position) vec4<f32> {
    return vec4<f32>(2.0, 2.0, 0.0, 1.0);
}

@fragment
fn fs_particle() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}
