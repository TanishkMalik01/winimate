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
    @location(1) alpha: f32,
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
    out.alpha = in.params.x;
    return out;
}

@fragment
fn fs_mesh(in: MeshOut) -> @location(0) vec4<f32> {
    let base = textureSample(win_tex, win_samp, in.uv);
    let alpha = base.a * in.alpha;
    if (alpha < 0.01) {
        discard;
    }
    return vec4<f32>(base.rgb * alpha, alpha);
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
    @location(1) sample_uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) sprite_id: f32,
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
    out.clip_pos = to_clip(px, 0.5);
    out.local_uv = c * 2.0;
    out.sample_uv = clamp(in.extra.xy + c * 0.08, vec2<f32>(0.0), vec2<f32>(1.0));
    out.color = in.color;
    out.sprite_id = in.vel_rot.w;
    return out;
}

// Original procedural silhouettes (0 = Beetle, 1 = Moth, 2 = Swift).
fn sprite_mask(p: vec2<f32>, sprite_id: f32) -> f32 {
    if (sprite_id < 0.5) {
        // Rounded geometric beetle shell + small head.
        let body = length(vec2<f32>(p.x * 0.9, p.y * 1.35)) - 0.68;
        let head = length(vec2<f32>(p.x - 0.62, p.y * 1.2)) - 0.28;
        return 1.0 - smoothstep(-0.06, 0.06, min(body, head));
    } else if (sprite_id < 1.5) {
        // Symmetrical moth wings with subtle flutter.
        let wing_y = abs(p.y) - 0.14 - 0.65 * clamp(0.45 - abs(p.x + 0.1), 0.0, 0.6);
        let span = max(abs(p.x) - 0.65, wing_y);
        let body = length(vec2<f32>(p.x * 0.75, p.y * 2.2)) - 0.55;
        return 1.0 - smoothstep(-0.06, 0.06, min(span, body));
    }
    // Swept chevron swift silhouette.
    let wing = abs(p.y) - max(0.0, 0.85 - (p.x + 0.35) * 0.95);
    let tail = -p.x - 0.65 + abs(p.y) * 0.35;
    let d = max(wing, tail);
    return 1.0 - smoothstep(-0.06, 0.06, d);
}

@fragment
fn fs_particle(in: PartOut) -> @location(0) vec4<f32> {
    let m = sprite_mask(in.local_uv, in.sprite_id);
    if (m < 0.02) {
        discard;
    }
    let tile = textureSample(win_tex, win_samp, in.sample_uv);
    let rgb = mix(tile.rgb, vec3<f32>(0.15, 0.14, 0.13), 0.28);
    let a = m * in.color.a * max(tile.a, 0.65);
    return vec4<f32>(rgb * a, a);
}
