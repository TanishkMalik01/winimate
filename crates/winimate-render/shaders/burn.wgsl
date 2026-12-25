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
    @location(1) normal: vec3<f32>,
    @location(2) params: vec4<f32>,
};

fn to_clip(px: vec2<f32>, z: f32) -> vec4<f32> {
    let local = px - u.origin.xy;
    let ndc_x = (local.x * u.viewport.z) * 2.0 - 1.0;
    let ndc_y = 1.0 - (local.y * u.viewport.w) * 2.0;
    return vec4<f32>(ndc_x, ndc_y, clamp(0.5 - z * 0.25, 0.0, 1.0), 1.0);
}

fn burn_hash(cell: vec2<f32>) -> f32 {
    var p = fract(vec3<f32>(cell.x, cell.y, cell.x) * vec3<f32>(0.1031, 0.1030, 0.0973));
    p = p + dot(p, p.yzx + 33.33);
    return fract((p.x + p.y) * p.z);
}

fn burn_grain(point: vec2<f32>) -> f32 {
    let cell = floor(point);
    var f = fract(point);
    f = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(burn_hash(cell), burn_hash(cell + vec2<f32>(1.0, 0.0)), f.x),
        mix(burn_hash(cell + vec2<f32>(0.0, 1.0)), burn_hash(cell + vec2<f32>(1.0, 1.0)), f.x),
        f.y
    );
}

fn burn_fbm(point_in: vec2<f32>) -> f32 {
    var pt = point_in;
    let turn = mat2x2<f32>(vec2<f32>(0.8, 0.6), vec2<f32>(-0.6, 0.8));
    let broad = burn_grain(pt);
    pt = turn * pt * 2.03 + vec2<f32>(17.3, 9.1);
    let middle = burn_grain(pt);
    pt = turn * pt * 2.07 + vec2<f32>(4.7, 21.2);
    return broad * 0.57 + middle * 0.29 + burn_grain(pt) * 0.14;
}

fn burn_warp(uv: vec2<f32>, heat: f32) -> vec2<f32> {
    let offset = vec2<f32>(
        burn_grain(uv * 28.0),
        burn_grain(uv * 28.0 + vec2<f32>(23.7, 8.3))
    ) - vec2<f32>(0.5);
    return clamp(uv + offset * (0.003 * heat), vec2<f32>(0.001), vec2<f32>(0.999));
}

fn char_palette(amount: f32, heat: f32) -> vec3<f32> {
    let coal = mix(vec3<f32>(0.12, 0.061, 0.031), vec3<f32>(0.019, 0.017, 0.015), clamp(amount, 0.0, 1.0));
    return coal + vec3<f32>(1.0, 0.19, 0.012) * heat + vec3<f32>(0.55, 0.35, 0.055) * (heat * heat);
}

fn burn_char(content: vec3<f32>, distance: f32, width: f32, uv: vec2<f32>, heat: f32) -> vec3<f32> {
    let mottle = burn_fbm(uv * 23.0);
    let fibers = uv * vec2<f32>(9.0, 112.0) + vec2<f32>(mottle * 3.5, mottle * 2.0);
    let fiber = burn_grain(fibers);
    let amount = 1.0 - smoothstep(0.0, width * 2.6, distance);
    let glow = exp(-abs(distance) / max(width * 0.20, 0.0001)) * heat * (0.45 + 0.8 * mottle);
    let ink = dot(content, vec3<f32>(0.2126, 0.7152, 0.0722));
    var carbon = char_palette(amount, glow) + vec3<f32>(ink * (0.34 + 0.13 * mottle));
    carbon = carbon * (0.76 + 0.30 * mottle + 0.10 * fiber);
    let ash = smoothstep(0.57, 0.78, mottle) * (0.35 + 0.65 * fiber) * (1.0 - clamp(glow, 0.0, 1.0));
    carbon = mix(carbon, vec3<f32>(0.20 + ink * 0.45), ash * 0.72);
    let crease = 1.0 - smoothstep(0.015, 0.075, abs(fiber - 0.48));
    carbon = carbon * (1.0 - crease * 0.15);
    return mix(content, carbon, amount) + vec3<f32>(0.22, 0.033, 0.002) * crease * glow;
}

@vertex
fn vs_mesh(in: MeshIn) -> MeshOut {
    var out: MeshOut;
    out.clip_pos = to_clip(in.pos.xy, in.pos.z);
    out.uv = in.uv;
    out.normal = normalize(vec3<f32>(in.normal_xy.x, in.normal_xy.y, in.params.z + 0.0001));
    out.params = in.params;
    return out;
}

@fragment
fn fs_mesh(in: MeshOut) -> @location(0) vec4<f32> {
    let arrival = in.params.x;
    let threshold = u.style_b.x;
    let heat = u.style_b.y;
    let moving = u.timing.z > 1.5;
    let closing = !moving && u.timing.z > 0.5;
    let width = max(u.style_c.w, 0.01);
    let scorch_opacity = u.style_c.z;

    if (moving) {
        discard;
    }

    let distance = threshold - arrival;
    if (threshold <= 0.0 && closing) {
        discard;
    }

    // Soot veil & opening glowing rim behind the advancing front.
    if (threshold < 1.0 && distance < 0.0) {
        let fade = 4.0 * threshold * (1.0 - threshold);
        let edge = smoothstep(0.0, width, -distance);
        let soot = 0.45 + 0.55 * burn_fbm(in.uv * 23.0);
        let soot_a = clamp(scorch_opacity * fade * edge * soot, 0.0, 1.0);
        var veil = vec4<f32>(vec3<f32>(0.025, 0.012, 0.006) * soot_a, soot_a);
        if (!closing && -distance < width * 2.6) {
            let d = -distance;
            let rim = 1.0 - smoothstep(width * 0.25, width * 2.6, d);
            let mottle = burn_grain(in.uv * vec2<f32>(250.0, 170.0));
            let glow = exp(-d / (width * 0.20)) * (0.55 + 0.45 * mottle);
            let alpha = clamp(0.85 * rim * (0.55 + 0.35 * mottle), 0.0, 1.0);
            let rgb = clamp(vec3<f32>(0.035, 0.017, 0.009) + vec3<f32>(1.0, 0.20, 0.015) * glow, vec3<f32>(0.0), vec3<f32>(1.0));
            veil = vec4<f32>(rgb * alpha, alpha) + veil * (1.0 - alpha);
        }
        if (veil.a < 0.002) {
            discard;
        }
        return veil;
    }

    let heated = select(0.0, heat * (1.0 - smoothstep(width * 0.15, width * 1.2, distance)), closing && threshold < 1.0);
    let sample_uv = select(in.uv, burn_warp(in.uv, heated), heated > 0.0);
    let texel = textureSampleLevel(win_tex, win_samp, sample_uv, 0.0);
    var content = texel.rgb;
    let n = normalize(in.normal);
    let lighting = 0.55 + 0.45 * max(0.0, dot(n, normalize(vec3<f32>(-0.35, -0.45, 1.0))));

    if (closing && threshold < 1.0 && distance < width * 2.6) {
        content = burn_char(content, distance, width, in.uv, heat);
        if (n.z < 0.0) {
            content = mix(char_palette(0.8, heat * 0.15), content, 0.16);
        }
        content = content * mix(1.0, lighting, 1.0 - smoothstep(0.0, width * 2.6, distance));
        // Brittle edge breakup rather than a soft opacity wipe.
        let brittle = burn_grain(in.uv * 170.0);
        if (distance < width * 0.22 && brittle > 0.72 + 0.28 * (distance / (width * 0.22))) {
            discard;
        }
    }

    if (texel.a < 0.002) {
        discard;
    }
    let out_a = clamp(texel.a, 0.0, 1.0);
    return vec4<f32>(clamp(content, vec3<f32>(0.0), vec3<f32>(1.0)) * out_a, out_a);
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
    @location(2) props: vec4<f32>,   // [heat, opacity, tone, age]
    @location(3) kind: f32,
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
    out.clip_pos = to_clip(px, 0.65);
    out.local_uv = c * 2.0;
    out.sample_uv = clamp(in.extra.xy + c * 0.06, vec2<f32>(0.001), vec2<f32>(0.999));
    out.props = in.color;
    out.kind = in.vel_rot.w;
    return out;
}

@fragment
fn fs_particle(in: PartOut) -> @location(0) vec4<f32> {
    let heat = in.props.x;
    let opacity = in.props.y;
    let age = in.props.w;

    if (in.kind < 0.5) {
        // Detached torn window-textured flake with receding oxidized edge.
        let p = in.local_uv;
        let fiber = burn_grain(in.sample_uv * 157.0);
        let footprint = max(max(abs(p.x), abs(p.y)), abs(p.x * 0.68 + p.y * 0.76 + 0.15));
        let exposed = 0.98 - 0.55 * age - (footprint + 0.22 * (fiber - 0.5));
        let coverage = smoothstep(-0.055, 0.035, exposed);
        if (coverage <= 0.005) {
            discard;
        }
        let texel = textureSampleLevel(win_tex, win_samp, in.sample_uv, 0.0);
        let col = clamp(burn_char(texel.rgb, 0.055 * clamp(exposed, 0.0, 0.8), 0.055, in.sample_uv, heat), vec3<f32>(0.0), vec3<f32>(1.0));
        let a = clamp(coverage * opacity * max(texel.a, 0.85), 0.0, 1.0);
        return vec4<f32>(col * a, a);
    } else if (in.kind < 1.5) {
        // Glowing ember dot.
        let r = length(in.local_uv);
        if (r > 1.0) {
            discard;
        }
        let cov = 1.0 - smoothstep(0.25, 1.0, r);
        let rgb = clamp(char_palette(1.0, heat * 1.75), vec3<f32>(0.0), vec3<f32>(1.0));
        let a = clamp(cov * opacity, 0.0, 1.0);
        return vec4<f32>(rgb * a, a);
    }
    // Dark wispy burn smoke puff.
    let r = length(in.local_uv);
    if (r > 1.0) {
        discard;
    }
    let wisp = 0.55 + 0.45 * burn_grain(in.local_uv * 2.6 + vec2<f32>(in.props.z * 9.0, u.timing.y * 0.7));
    let cov = (1.0 - smoothstep(0.2, 1.0, r)) * wisp;
    let rgb = vec3<f32>(0.15 + in.props.z * 0.16, 0.13 + in.props.z * 0.12, 0.12 + in.props.z * 0.10);
    let a = cov * opacity * 0.28;
    return vec4<f32>(rgb * a, a);
}
