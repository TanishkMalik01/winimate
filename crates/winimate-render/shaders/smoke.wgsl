struct Uniforms {
    viewport: vec4<f32>,
    window_rect: vec4<f32>,
    timing: vec4<f32>,
    style_a: vec4<f32>,
    style_b: vec4<f32>,
    style_c: vec4<f32>,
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
    @location(1) params: vec4<f32>,
};

fn to_clip(px: vec2<f32>, z: f32) -> vec4<f32> {
    let ndc_x = (px.x * u.viewport.z) * 2.0 - 1.0;
    let ndc_y = 1.0 - (px.y * u.viewport.w) * 2.0;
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

@vertex
fn vs_mesh(in: MeshIn) -> MeshOut {
    var out: MeshOut;
    out.clip_pos = to_clip(in.pos.xy, in.pos.z);
    out.uv = in.uv;
    out.params = in.params;
    return out;
}

@fragment
fn fs_mesh(in: MeshOut) -> @location(0) vec4<f32> {
    let dissolve = in.params.y;
    let seed = in.params.w;
    let n = vnoise(in.uv * 7.0 + vec2<f32>(seed, u.timing.y * 0.8));
    let mask = 1.0 - smoothstep(dissolve - 0.22, dissolve + 0.12, n * 0.65 + (1.0 - in.uv.y) * 0.35);
    let base = textureSample(win_tex, win_samp, in.uv);
    let haze = mix(base.rgb, vec3<f32>(0.78, 0.80, 0.82), dissolve * 0.55);
    let alpha = base.a * in.params.x * mask;
    if (alpha < 0.01) {
        discard;
    }
    return vec4<f32>(haze * alpha, alpha);
}

struct PartIn {
    @location(0) pos_size: vec4<f32>,
    @location(1) vel_rot: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) extra: vec4<f32>,
};

struct PartOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) seed: f32,
};

@vertex
fn vs_particle(@builtin(vertex_index) vid: u32, in: PartIn) -> PartOut {
    var corners = array<vec2<f32>, 4>(
        vec2<f32>(-0.5, -0.5),
        vec2<f32>(0.5, -0.5),
        vec2<f32>(-0.5, 0.5),
        vec2<f32>(0.5, 0.5),
    );
    let c = corners[vid];
    let ang = in.vel_rot.z;
    let ca = cos(ang);
    let sa = sin(ang);
    let rot_c = vec2<f32>(c.x * ca - c.y * sa, c.x * sa + c.y * ca);
    let px = in.pos_size.xy + rot_c * in.pos_size.zw;
    var out: PartOut;
    out.clip_pos = to_clip(px, 0.4);
    out.local_uv = c * 2.0;
    out.color = in.color;
    out.seed = in.extra.y;
    return out;
}

@fragment
fn fs_particle(in: PartOut) -> @location(0) vec4<f32> {
    let d = length(in.local_uv);
    if (d > 1.0) {
        discard;
    }
    let wisp = vnoise(in.local_uv * 2.4 + vec2<f32>(in.seed * 10.0, u.timing.y * 0.5));
    let falloff = pow(1.0 - d, 1.8) * (0.65 + 0.5 * wisp);
    return in.color * falloff;
}
