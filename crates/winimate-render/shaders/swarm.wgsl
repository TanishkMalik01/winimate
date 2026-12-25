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
    @location(2) flying: f32,
};

fn to_clip(px: vec2<f32>, z: f32) -> vec4<f32> {
    let local = px - u.origin.xy;
    let ndc_x = (local.x * u.viewport.z) * 2.0 - 1.0;
    let ndc_y = 1.0 - (local.y * u.viewport.w) * 2.0;
    return vec4<f32>(ndc_x, ndc_y, clamp(0.5 - z * 0.25, 0.0, 1.0), 1.0);
}

@vertex
fn vs_mesh(in: MeshIn) -> MeshOut {
    var out: MeshOut;
    out.clip_pos = to_clip(in.pos.xy, in.pos.z);
    out.uv = in.uv;
    out.alpha = in.params.x;
    out.flying = in.params.z;
    return out;
}

@fragment
fn fs_mesh(in: MeshOut) -> @location(0) vec4<f32> {
    let base = textureSampleLevel(win_tex, win_samp, clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
    let a = base.a * in.alpha;
    if (a < 0.01) {
        discard;
    }
    // Slight shadow tint while carried in flight, settling cleanly to original pixels.
    let rgb = base.rgb * mix(1.0, 0.94, in.flying * 0.6);
    return vec4<f32>(rgb * a, a);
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
    @location(2) sprite_id: f32,
    @location(3) anim_phase: f32,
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
    let rc = vec2<f32>(c.x * ca - c.y * sa, c.x * sa + c.y * ca);
    let px = in.pos_size.xy + rc * in.pos_size.zw;
    var out: PartOut;
    out.clip_pos = to_clip(px, 0.7);
    out.local_uv = c * 2.0;
    out.color = in.color;
    out.sprite_id = in.vel_rot.w;
    out.anim_phase = in.extra.w;
    return out;
}

// Original animated procedural silhouettes (0 = Beetle, 1 = Moth, 2 = Swift).
fn sprite_mask(p: vec2<f32>, sprite_id: f32, anim: f32) -> f32 {
    if (sprite_id < 0.5) {
        // Articulated beetle shell + head + oscillating legs.
        let body = length(vec2<f32>(p.x * 1.15, p.y * 1.75)) - 0.56;
        let head = length(vec2<f32>(p.x - 0.52, p.y * 1.45)) - 0.24;
        let step_w = sin(anim) * 0.16;
        let leg1 = max(abs(p.x - 0.20 - step_w) - 0.08, abs(abs(p.y) - 0.56) - 0.24);
        let leg2 = max(abs(p.x + 0.06 + step_w) - 0.08, abs(abs(p.y) - 0.62) - 0.24);
        let leg3 = max(abs(p.x + 0.34 - step_w) - 0.08, abs(abs(p.y) - 0.52) - 0.22);
        let d = min(min(body, head), min(leg1, min(leg2, leg3)));
        return 1.0 - smoothstep(-0.07, 0.06, d);
    } else if (sprite_id < 1.5) {
        // Flapping moth wings + body.
        let flap = 0.62 + 0.36 * sin(anim * 1.25);
        let py = abs(p.y) / max(flap, 0.28);
        let fore = length(vec2<f32>((p.x - 0.05) * 1.35, (py - 0.42) * 1.55)) - 0.44;
        let hind = length(vec2<f32>((p.x + 0.32) * 1.8, (py - 0.28) * 1.9)) - 0.32;
        let body = length(vec2<f32>(p.x * 1.05, p.y * 3.8)) - 0.55;
        return 1.0 - smoothstep(-0.07, 0.06, min(body, min(fore, hind)));
    }
    // Swept chevron swift with flapping wing sweep.
    let flap = 0.68 + 0.30 * sin(anim * 1.4);
    let wing_y = abs(p.y) / max(flap, 0.35);
    let wing = wing_y - max(0.0, 0.88 - (p.x + 0.32) * 1.05);
    let tail = -p.x - 0.68 + abs(p.y) * 0.45;
    let body = length(vec2<f32>(p.x * 1.1, p.y * 3.5)) - 0.58;
    return 1.0 - smoothstep(-0.06, 0.06, min(body, max(wing, tail)));
}

@fragment
fn fs_particle(in: PartOut) -> @location(0) vec4<f32> {
    let m = sprite_mask(in.local_uv, in.sprite_id, in.anim_phase);
    if (m < 0.02) {
        discard;
    }
    let shade = 0.10 + 0.08 * (1.0 - clamp(length(in.local_uv), 0.0, 1.0));
    let rgb = vec3<f32>(shade, shade * 0.96, shade * 0.94);
    let a = m * in.color.a * 0.92;
    return vec4<f32>(rgb * a, a);
}
