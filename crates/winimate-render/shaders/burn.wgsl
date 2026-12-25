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
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, s.x), mix(c, d, s.x), s.y);
}

fn fbm(p: vec2<f32>) -> f32 {
    var sum = 0.0;
    var amp = 0.5;
    var freq = 1.0;
    for (var i = 0; i < 4; i = i + 1) {
        sum = sum + vnoise(p * freq) * amp;
        freq = freq * 2.07;
        amp = amp * 0.5;
    }
    return sum;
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
    let base = textureSample(win_tex, win_samp, in.uv);
    let field = in.params.x;
    let threshold = in.params.y;
    let seed = in.params.w;
    let n = fbm(in.uv * 8.5 + vec2<f32>(seed, u.timing.y * 0.6)) - 0.5;
    let edge = threshold - (field + n * (0.14 + 0.14 * u.style_a.x));

    if (edge > 0.06) {
        discard;
    }

    // Char band right behind the glowing flame rim.
    let char_mask = smoothstep(-0.11, -0.015, edge);
    let flame_mask = smoothstep(-0.04, 0.02, edge) * (1.0 - smoothstep(0.02, 0.06, edge));
    let core_mask = smoothstep(0.0, 0.022, edge) * (1.0 - smoothstep(0.025, 0.055, edge));

    let charred = mix(base.rgb, vec3<f32>(0.06, 0.04, 0.03), char_mask * 0.92);
    let ember_col = mix(vec3<f32>(0.85, 0.28, 0.08), vec3<f32>(1.0, 0.78, 0.25), core_mask);
    let rgb = charred + ember_col * (flame_mask * 1.35);
    let alpha = base.a * (1.0 - smoothstep(0.035, 0.06, edge));
    return vec4<f32>(rgb * alpha, alpha);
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
    let px = in.pos_size.xy + c * in.pos_size.zw;
    var out: PartOut;
    out.clip_pos = to_clip(px, 0.6);
    out.local_uv = c * 2.0;
    out.color = in.color;
    return out;
}

@fragment
fn fs_particle(in: PartOut) -> @location(0) vec4<f32> {
    let d = length(in.local_uv);
    if (d > 1.0) {
        discard;
    }
    let glow = pow(1.0 - d, 2.2);
    return in.color * glow;
}
