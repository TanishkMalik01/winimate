use winimate_core::{
    create_effect, BurnClosingStyle, BurnDebrisDirection, Config, EffectStyle, Phase, WindowRect,
};

fn run_effect(style: EffectStyle, phase: Phase, cfg: &Config) {
    let rect = WindowRect::new(100.0, 80.0, 800.0, 600.0, 1.25);
    let mut fx = create_effect(style, phase, rect, cfg, 42);
    let mut steps = 0usize;
    let mut still_active = true;
    while still_active && steps < 600 {
        still_active = fx.step(1.0 / 60.0);
        let b = fx.bounds();
        assert!(b.x.is_finite() && b.y.is_finite() && b.w > 0.0 && b.h > 0.0);
        let frame = fx.frame_data(1920.0, 1080.0);
        assert!(!frame.vertices.is_empty(), "{style:?} {phase:?} produced no vertices");
        assert!(!frame.indices.is_empty(), "{style:?} {phase:?} produced no indices");
        assert_eq!(frame.indices.len() % 3, 0);
        for v in frame.vertices {
            assert!(v.pos.iter().all(|f| f.is_finite()), "non-finite vertex pos in {style:?}");
            assert!(v.uv.iter().all(|f| f.is_finite()), "non-finite uv in {style:?}");
            assert!(v.params.iter().all(|f| f.is_finite()), "non-finite params in {style:?}");
        }
        for &idx in frame.indices {
            assert!((idx as usize) < frame.vertices.len(), "index out of bounds in {style:?}");
        }
        for p in frame.particles {
            assert!(p.pos_size.iter().all(|f| f.is_finite()));
            assert!(p.color.iter().all(|f| f.is_finite()));
            assert!(p.extra.iter().all(|f| f.is_finite()));
        }
        steps += 1;
    }
    assert!(!still_active, "{style:?} {phase:?} did not finish within 600 ticks");
}

#[test]
fn all_effects_finish_with_finite_geometry() {
    let cfg = Config::default();
    for style in EffectStyle::ALL {
        for phase in [Phase::Open, Phase::Close, Phase::Minimize, Phase::Restore] {
            run_effect(style, phase, &cfg);
        }
    }
}

#[test]
fn burn_styles_and_directions_emit_debris() {
    for closing_style in BurnClosingStyle::ALL {
        for debris_direction in BurnDebrisDirection::ALL {
            let mut cfg = Config {
                show_experimental: true,
                ..Config::default()
            };
            cfg.burn.closing_style = closing_style;
            cfg.burn.debris_direction = debris_direction;
            run_effect(EffectStyle::Burn, Phase::Close, &cfg);
        }
    }

    let mut cfg = Config {
        show_experimental: true,
        ..Config::default()
    };
    cfg.burn.fragment_density = 1.0;
    cfg.burn.ember_density = 1.0;
    let rect = WindowRect::new(0.0, 0.0, 640.0, 480.0, 1.0);
    let mut a = create_effect(EffectStyle::Burn, Phase::Close, rect, &cfg, 1);
    let mut b = create_effect(EffectStyle::Burn, Phase::Close, rect, &cfg, 999);
    for _ in 0..18 {
        a.step(1.0 / 60.0);
        b.step(1.0 / 60.0);
    }
    let fa = a.frame_data(1920.0, 1080.0);
    let fb = b.frame_data(1920.0, 1080.0);
    assert_ne!(fa.uniforms.style_a[2], fb.uniforms.style_a[2]);
    assert!(!fa.particles.is_empty(), "expected burn debris particles");
}

#[test]
fn cloth_close_travels_downward_and_swarm_carries_pieces() {
    let cfg = Config::default();
    let rect = WindowRect::new(100.0, 100.0, 600.0, 400.0, 1.0);
    let mut cloth = create_effect(EffectStyle::Cloth, Phase::Close, rect, &cfg, 7);
    let start_y = cloth.frame_data(1920.0, 1080.0).vertices[0].pos[1];
    for _ in 0..40 {
        cloth.step(1.0 / 60.0);
    }
    let mid_y = cloth.frame_data(1920.0, 1080.0).vertices[0].pos[1];
    assert!(mid_y > start_y + 100.0, "cloth top rod should glide downward during close");

    let mut swarm = create_effect(EffectStyle::Swarm, Phase::Close, rect, &cfg, 7);
    swarm.step(0.1);
    let sf = swarm.frame_data(1920.0, 1080.0);
    assert_eq!(sf.vertices.len(), sf.particles.len() * 4, "each swarm agent should carry one window piece quad");
}

#[test]
fn window_rect_union_and_clamp() {
    let screen = WindowRect::new(0.0, 0.0, 1920.0, 1080.0, 1.0);
    let a = WindowRect::new(-50.0, 100.0, 300.0, 200.0, 1.0);
    let b = WindowRect::new(500.0, 900.0, 300.0, 300.0, 1.0);
    let u = a.union(b).clamp_to(screen);
    assert_eq!(u.x, 0.0);
    assert_eq!(u.y, 100.0);
    assert_eq!(u.w, 800.0);
    assert_eq!(u.h, 980.0);
}

#[test]
fn drag_effects_move_and_settle_cleanly() {
    let cfg = Config {
        show_experimental: true,
        ..Config::default()
    };
    for style in EffectStyle::ALL {
        let mut rect = WindowRect::new(200.0, 180.0, 600.0, 400.0, 1.0);
        let mut fx = create_effect(style, Phase::Move, rect, &cfg, 19);
        for i in 0..20 {
            rect.x += 12.0;
            rect.y += if i < 10 { 4.0 } else { -4.0 };
            fx.on_move(rect, 1.0 / 60.0);
            assert!(fx.step(1.0 / 60.0), "{style:?} ended prematurely during drag");
            let f = fx.frame_data(1920.0, 1080.0);
            assert!(f.vertices.iter().all(|v| v.pos.iter().all(|x| x.is_finite())));
        }
        fx.end_move();
        let mut settled = false;
        for _ in 0..300 {
            if !fx.step(1.0 / 60.0) {
                settled = true;
                break;
            }
        }
        assert!(settled, "{style:?} did not settle after end_move()");
    }
}
