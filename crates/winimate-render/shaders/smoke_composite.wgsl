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
@group(0) @binding(1) var u_window: texture_2d<f32>;
@group(0) @binding(2) var u_dye: texture_2d<f32>;
@group(0) @binding(3) var u_vel: texture_2d<f32>;
@group(0) @binding(4) var u_age: texture_2d<f32>;
@group(0) @binding(5) var u_noise: texture_3d<f32>;
@group(0) @binding(6) var clamp_samp: sampler;
@group(0) @binding(7) var noise_samp: sampler;

struct VertOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) guv: vec2<f32>,
    @location(1) world_px: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VertOut {
    var corners = array<vec2<f32>, 4>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 1.0),
    );
    let c = corners[vid];
    let world_px = u.domain.xy + c * u.domain.zw;
    let local = world_px - u.dirty.xy;
    let ndc_x = (local.x * u.viewport.z) * 2.0 - 1.0;
    let ndc_y = 1.0 - (local.y * u.viewport.w) * 2.0;
    var out: VertOut;
    out.clip_pos = vec4<f32>(ndc_x, ndc_y, 0.5, 1.0);
    out.guv = c;
    out.world_px = world_px;
    return out;
}

fn noise3(p: vec3<f32>) -> f32 {
    return textureSampleLevel(u_noise, noise_samp, (p + vec3<f32>(0.5)) / 32.0, 0.0).r;
}

fn dye_at(uv: vec2<f32>) -> f32 {
    return textureSampleLevel(u_dye, clamp_samp, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).a;
}

fn rect_distance(rel: vec2<f32>, halfsize: vec2<f32>) -> f32 {
    let q = abs(rel) - halfsize;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0);
}

fn body_distance(rel: vec2<f32>) -> f32 {
    let q = rel - u.head.xy;
    let half_s = max(u.body.xy, vec2<f32>(2.0));
    let r = min(u.body.z, min(half_s.x, half_s.y));
    return rect_distance(q, max(half_s - vec2<f32>(r), vec2<f32>(1.0))) - r;
}

fn body_uv(rel: vec2<f32>) -> vec2<f32> {
    return (rel - u.head.xy) / max(2.0 * u.body.xy, vec2<f32>(2.0)) + vec2<f32>(0.5);
}

fn conversion_phase(luv: vec2<f32>, s: f32, seed: f32, origin: vec2<f32>, order: f32) -> f32 {
    let c = clamp(luv, vec2<f32>(0.0), vec2<f32>(1.0)) - vec2<f32>(0.5);
    let edge = smoothstep(0.2, 0.98, 2.0 * max(abs(c.x), abs(c.y)));
    let broad = 0.62 * noise3(vec3<f32>(luv * 2.6, seed * 31.0))
              + 0.38 * noise3(vec3<f32>(luv * 7.3, seed * 31.0 + 7.0));
    var threshold = 0.7 - 0.36 * edge;
    let reach = clamp(length(clamp(luv, vec2<f32>(0.0), vec2<f32>(1.0)) - origin) / 1.1, 0.0, 1.0);
    threshold = mix(threshold, 0.3 + 0.55 * reach, max(order, 0.0));
    threshold = clamp(threshold + 0.5 * (broad - 0.5), 0.25, 0.9);
    if (s <= 0.0) {
        return 0.0;
    }
    return smoothstep(threshold - 0.25, threshold + 0.07, s);
}

fn opening_material(rel: vec2<f32>, luv: vec2<f32>, dye_a: f32, smoke_amt: f32, seed: f32, origin: vec2<f32>, extent: f32) -> f32 {
    if (smoke_amt <= 0.0) {
        return 1.0;
    }
    let progress = 1.0 - smoke_amt;
    let farthest = max(origin, vec2<f32>(1.0) - origin);
    let reach = clamp(length(luv - origin) / max(length(farthest), 0.1), 0.0, 1.0);
    let grain = 0.68 * noise3(vec3<f32>(luv * 4.0, seed * 31.0))
              + 0.32 * noise3(vec3<f32>(luv * 13.0, seed * 31.0 + 7.0));
    let arrival = 0.50 * reach * reach + 0.12 * grain;
    let body = 1.0 - smoothstep(-0.06, 0.07, body_distance(rel) / extent + 0.1 * (grain - 0.5));
    let contact = smoothstep(0.025, 0.30, dye_a) * body;
    return smoothstep(arrival, arrival + 0.31, progress) * mix(contact, 1.0, smoothstep(0.70, 1.0, progress));
}

@fragment
fn fs_main(in: VertOut) -> @location(0) vec4<f32> {
    let elapsed = u.timing.y;
    let moving = u.timing.z > 1.5;
    let closing = !moving && u.timing.z > 0.5;
    let seed = u.timing.w;
    let density_cfg = u.style_a.w;
    let smoke_amt = u.style_b.y;
    let presence = u.style_b.z;
    let fade = u.style_b.w;
    let origin = u.style_c.xy;
    let order = u.style_c.z;
    let lifetime = max(u.flow.z, 0.1);

    let guv = in.guv;
    let texel = vec2<f32>(1.0) / max(u.step.zw, vec2<f32>(1.0));
    let win_size = max(u.window_rect.zw, vec2<f32>(1.0));
    let wuv = (in.world_px - u.window_rect.xy) / win_size;
    let within = wuv.x >= 0.0 && wuv.x <= 1.0 && wuv.y >= 0.0 && wuv.y <= 1.0;
    let rel = in.world_px - (u.window_rect.xy + win_size * 0.5);
    let extent = max(min(win_size.x, win_size.y), 48.0);

    // Sample dye first and early-exit on empty transparent pixels outside the window.
    let dye = textureSampleLevel(u_dye, clamp_samp, guv, 0.0);
    if (dye.a <= 0.002 && !within) {
        return vec4<f32>(0.0);
    }

    // Solid unraveling window layer (Close).
    var solid = vec4<f32>(0.0);
    if (within && closing) {
        let phase = conversion_phase(wuv, smoke_amt, seed, origin, order);
        let grain = noise3(vec3<f32>(wuv * vec2<f32>(win_size.x / extent, win_size.y / extent) * 9.0, seed * 23.0));
        let flow_v = vec2<f32>(
            noise3(vec3<f32>(wuv * 4.0, elapsed * 0.5 + 2.0)),
            noise3(vec3<f32>(wuv * 4.0 + vec2<f32>(5.0), elapsed * 0.5))
        ) - vec2<f32>(0.5);
        let boil = vec2<f32>(
            noise3(vec3<f32>(wuv * 3.1, elapsed * 0.9 + 7.0)),
            noise3(vec3<f32>(wuv * 3.1 + vec2<f32>(11.0), elapsed * 0.9))
        ) - vec2<f32>(0.5);
        let tuv = wuv + ((flow_v * 0.09) * phase + boil * 0.06 * u.body.w) * phase * (extent / win_size);
        let fray = 1.0 - smoothstep(0.1 + 0.55 * grain, 0.3 + 0.6 * grain, phase);
        let edge_ok = step(0.0, tuv.x) * step(tuv.x, 1.0) * step(0.0, tuv.y) * step(tuv.y, 1.0);
        let texel_win = textureSampleLevel(u_window, clamp_samp, clamp(tuv, vec2<f32>(0.0005), vec2<f32>(0.9995)), 0.0);
        let a = clamp(texel_win.a * edge_ok * fray, 0.0, 1.0);
        solid = vec4<f32>(clamp(texel_win.rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * a, a);
    }

    // Lit, self-shadowed billowing smoke composite matching Hyprimate `smoke.frag`.
    var smoke = vec4<f32>(0.0);
    var fluid = vec2<f32>(0.0);
    if (dye.a > 0.002) {
        fluid = textureSampleLevel(u_vel, clamp_samp, guv, 0.0).xy;
        let tap = 1.5 * texel;
        let grad = vec2<f32>(
            dye_at(guv + vec2<f32>(tap.x, 0.0)) - dye_at(guv - vec2<f32>(tap.x, 0.0)),
            dye_at(guv + vec2<f32>(0.0, tap.y)) - dye_at(guv - vec2<f32>(0.0, tap.y))
        );
        let normal = normalize(vec3<f32>(-grad * 2.2, 0.5));
        let light = normalize(vec3<f32>(-0.38, -0.72, 0.58));
        let diffuse = max(dot(normal, light), 0.0);
        var occ = 0.0;
        let ldir = normalize(vec2<f32>(-0.38, -0.72));
        for (var i = 1; i <= 4; i = i + 1) {
            occ = occ + dye_at(guv + ldir * texel * f32(i * i) * 2.2);
        }
        let thickness = 0.5 + 0.75 * density_cfg;
        let shadow = exp(-occ * 0.48 * thickness);

        let q0 = in.world_px / extent * 10.0;
        let q1 = (in.world_px - fluid * 0.05) / extent * 10.0;
        var fibres = noise3(vec3<f32>(q0, elapsed * 0.35 + seed * 5.0))
                   + noise3(vec3<f32>(q1, elapsed * 0.35 + seed * 5.0));
        fibres = smoothstep(0.22, 0.78, fibres * 0.5);
        let thin = 1.0 - smoothstep(0.15, 1.3, dye.a);
        let aged = smoothstep(0.3, 0.9, textureSampleLevel(u_age, clamp_samp, guv, 0.0).r / max(dye.a, 0.001) / lifetime);
        var density = dye.a * mix(1.0, 0.2 + 1.6 * fibres, min(0.3 + 0.55 * thin + 0.3 * aged, 1.0));

        // Feather raggedly near fluid domain borders so no straight rectangle cut shows.
        let edge_px = min(guv, vec2<f32>(1.0) - guv) * u.domain.zw;
        let band = max(0.10 * min(u.domain.z, u.domain.w), 40.0);
        let ragged = noise3(vec3<f32>(in.world_px / extent * 2.3 + vec2<f32>(31.0), elapsed * 0.3 + seed * 3.0)) * 0.7
                   + noise3(vec3<f32>(in.world_px / extent * 6.1 + vec2<f32>(47.0), elapsed * 0.5 + seed * 7.0)) * 0.3;
        let reach = band * (0.15 + 1.15 * ragged);
        let faded = smoothstep(reach - 0.3 * band, reach + 0.3 * band, min(edge_px.x, edge_px.y));
        density = density * faded * faded;

        var colour = dye.rgb / max(dye.a, 0.001);
        let luma = dot(colour, vec3<f32>(0.299, 0.587, 0.114));
        colour = mix(vec3<f32>(luma), colour, 0.85);
        colour = clamp(colour * (0.45 + 0.45 * shadow + 0.40 * diffuse * shadow), vec3<f32>(0.0), vec3<f32>(1.0));
        let alpha = clamp((1.0 - exp(-density * 2.3 * thickness)) * fade, 0.0, 1.0);
        smoke = vec4<f32>(colour * alpha, alpha);
    }

    if (moving) {
        if (within && presence > 0.5) {
            let rim_d = min(min(wuv.x, 1.0 - wuv.x), min(wuv.y, 1.0 - wuv.y));
            let rim_veil = (1.0 - smoothstep(0.0, 0.22, rim_d)) * smoke_amt * 0.5;
            let content = textureSampleLevel(u_window, clamp_samp, clamp(wuv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
            let va = clamp(content.a * rim_veil, 0.0, 1.0);
            let veil = vec4<f32>(clamp(content.rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * va, va);
            return smoke + veil * (1.0 - smoke.a);
        }
        return smoke;
    }

    if (!closing) {
        if (!within) {
            return smoke;
        }
        if (smoke_amt <= 0.0) {
            let c = textureSampleLevel(u_window, clamp_samp, clamp(wuv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
            let ca = clamp(c.a, 0.0, 1.0);
            return vec4<f32>(clamp(c.rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * ca, ca);
        }
        let formed = opening_material(rel, wuv, dye.a, smoke_amt, seed, origin, extent);
        if (formed <= 0.0) {
            return smoke;
        }
        // Soft blurred window material condenses smoothly out of the flowing smoke head.
        let loose = 1.0 - formed;
        let offset = clamp(body_uv(rel) - wuv, vec2<f32>(-0.14), vec2<f32>(0.14)) * 0.55
                   - clamp(fluid / extent, vec2<f32>(-2.0), vec2<f32>(2.0)) * 0.025;
        let uv_c = clamp(wuv + offset * loose, vec2<f32>(0.0), vec2<f32>(1.0));
        var content = textureSampleLevel(u_window, clamp_samp, uv_c, 0.0);
        if (loose > 0.02) {
            let spread = (0.045 * loose * extent) / win_size;
            let across = textureSampleLevel(u_window, clamp_samp, clamp(uv_c + spread, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0)
                       + textureSampleLevel(u_window, clamp_samp, clamp(uv_c - spread, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0);
            content = mix(content, 0.5 * across, loose * 0.75);
        }
        let ca = clamp(content.a, 0.0, 1.0);
        let solid_c = vec4<f32>(clamp(content.rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * ca, ca);
        return mix(smoke, solid_c, formed);
    }

    return smoke + solid * (1.0 - smoke.a);
}
