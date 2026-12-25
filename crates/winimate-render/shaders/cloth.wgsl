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
    @location(1) normal: vec3<f32>,
    @location(2) alpha: f32,
};

fn to_clip(px: vec2<f32>, z: f32) -> vec4<f32> {
    let ndc_x = (px.x * u.viewport.z) * 2.0 - 1.0;
    let ndc_y = 1.0 - (px.y * u.viewport.w) * 2.0;
    return vec4<f32>(ndc_x, ndc_y, clamp(0.5 - z * 0.25, 0.0, 1.0), 1.0);
}

@vertex
fn vs_mesh(in: MeshIn) -> MeshOut {
    var out: MeshOut;
    out.clip_pos = to_clip(in.pos.xy, in.pos.z);
    out.uv = in.uv;
    out.normal = normalize(vec3<f32>(in.normal_xy.x, in.normal_xy.y, max(in.params.z, 0.05)));
    out.alpha = in.params.x;
    return out;
}

@fragment
fn fs_mesh(in: MeshOut) -> @location(0) vec4<f32> {
    let base = textureSample(win_tex, win_samp, in.uv);
    let light_dir = normalize(vec3<f32>(-0.35, -0.5, 0.78));
    let n = normalize(in.normal);
    let diff = clamp(dot(n, light_dir), 0.0, 1.0);
    let shade = mix(1.0, 0.58 + 0.52 * diff, u.style_a.z);
    let half_v = normalize(light_dir + vec3<f32>(0.0, 0.0, 1.0));
    let spec = pow(clamp(dot(n, half_v), 0.0, 1.0), 22.0) * u.style_a.w * 0.45;
    let rgb = base.rgb * shade + vec3<f32>(spec);
    let alpha = base.a * in.alpha;
    return vec4<f32>(rgb * alpha, alpha);
}

struct PartIn {
    @location(0) pos_size: vec4<f32>,
    @location(1) vel_rot: vec4<f32>,
    @location(2) color: vec4<f32>,
    @location(3) extra: vec4<f32>,
};

@vertex
fn vs_particle(@builtin(vertex_index) vid: u32, _in: PartIn) -> @builtin(position) vec4<f32> {
    return vec4<f32>(2.0, 2.0, 0.0, 1.0);
}

@fragment
fn fs_particle() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}
