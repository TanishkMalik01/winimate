use winimate_core::{create_effect, Config, EffectStyle, Phase, WindowRect};

fn run_effect(style: EffectStyle, phase: Phase) {
    let cfg = Config::default();
    let rect = WindowRect::new(100.0, 80.0, 800.0, 600.0, 1.25);
    let mut fx = create_effect(style, phase, rect, &cfg, 42);
    let mut steps = 0usize;
    let mut still_active = true;
    while still_active && steps < 600 {
        still_active = fx.step(1.0 / 60.0);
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
        }
        steps += 1;
    }
    assert!(!still_active, "{style:?} {phase:?} did not finish within 600 ticks");
}

#[test]
fn all_phase1_effects_finish_with_finite_geometry() {
    for style in EffectStyle::ALL {
        for phase in [Phase::Open, Phase::Close, Phase::Minimize, Phase::Restore] {
            run_effect(style, phase);
        }
    }
}

#[test]
fn burn_randomization_varies_by_seed() {
    let cfg = Config::default();
    let rect = WindowRect::new(0.0, 0.0, 640.0, 480.0, 1.0);
    let mut a = create_effect(EffectStyle::Burn, Phase::Close, rect, &cfg, 1);
    let mut b = create_effect(EffectStyle::Burn, Phase::Close, rect, &cfg, 999);
    a.step(0.1);
    b.step(0.1);
    let fa = a.frame_data(1920.0, 1080.0);
    let fb = b.frame_data(1920.0, 1080.0);
    assert_ne!(fa.uniforms.style_a[2], fb.uniforms.style_a[2]);
    assert_ne!(fa.uniforms.style_b[0], fb.uniforms.style_b[0]);
}
