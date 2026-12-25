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
    @location(1) alpha: f32,
    @location(2) shade_coord: f32,
};

fn to_clip(px: vec2<f32>, z: f32) -> vec4<f32> {
    let local = px - u.origin.xy;
    let ndc_x = (local.x * u.viewport.z) * 2.0 - 1.0;
    let ndc_y = 1.0 - (local.y * u.viewport.w) * 2.0;
    return vec4<f32>(ndc_x, ndc_y, clamp(0.5 - z * 0.25, 0.0, 1.0), 1.0);
}

// Hyprimate `wasm-cloth-resize/cloth.frag` premultiplied light/shadow ramp.
fn cloth_ramp(texel: f32) -> vec4<f32> {
    let shade = (texel - 128.0) / 127.0;
    let light = floor(max(shade, 0.0) * 114.75 + 0.5) / 255.0;
    let shadow = floor(max(-shade, 0.0) * 153.0 + 0.5) / 255.0;
    return vec4<f32>(light, light, light, light + shadow);
}

@vertex
fn vs_mesh(in: MeshIn) -> MeshOut {
    var out: MeshOut;
    out.clip_pos = to_clip(in.pos.xy, in.pos.z);
    out.uv = in.uv;
    out.alpha = in.params.x;
    out.shade_coord = in.params.y;
    return out;
}

@fragment
fn fs_mesh(in: MeshOut) -> @location(0) vec4<f32> {
    let texel = 128.0 + clamp(in.shade_coord, -1.0, 1.0) * 127.0;
    let lower = floor(texel);
    let shade = mix(cloth_ramp(lower), cloth_ramp(lower + 1.0), fract(texel));
    let base = textureSampleLevel(win_tex, win_samp, clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let wc = base * in.alpha;
    return vec4<f32>(shade.rgb * wc.a + wc.rgb * (1.0 - shade.a), wc.a);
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
