use std::mem::size_of;

use naga::valid::{Capabilities, ValidationFlags, Validator};
use winimate_core::{EffectUniforms, MeshVertex, ParticleInstance};
use winimate_render::{
    ShaderSources, SmokeUniforms, SMOKE_ADVECT_WGSL, SMOKE_COMPOSITE_WGSL, SMOKE_DIVERGENCE_WGSL,
    SMOKE_DYE_WGSL, SMOKE_PRESSURE_WGSL, SMOKE_PROJECT_WGSL, SMOKE_VELOCITY_WGSL,
};

fn validate(name: &str, src: &str) {
    let module = naga::front::wgsl::parse_str(src)
        .unwrap_or_else(|e| panic!("WGSL parse failed for {name}:\n{}", e.emit_to_string(src)));
    Validator::new(ValidationFlags::all(), Capabilities::all())
        .validate(&module)
        .unwrap_or_else(|e| panic!("WGSL validation failed for {name}: {e:?}"));
}

#[test]
fn all_wgsl_shaders_parse_and_validate() {
    for (kind, src) in ShaderSources::all() {
        validate(&format!("{kind:?}"), src);
    }
    validate("smoke_velocity", SMOKE_VELOCITY_WGSL);
    validate("smoke_divergence", SMOKE_DIVERGENCE_WGSL);
    validate("smoke_pressure", SMOKE_PRESSURE_WGSL);
    validate("smoke_project", SMOKE_PROJECT_WGSL);
    validate("smoke_advect", SMOKE_ADVECT_WGSL);
    validate("smoke_dye", SMOKE_DYE_WGSL);
    validate("smoke_composite", SMOKE_COMPOSITE_WGSL);
}

#[test]
fn gpu_structs_match_expected_wgsl_alignment() {
    assert_eq!(size_of::<MeshVertex>(), 48);
    assert_eq!(size_of::<ParticleInstance>(), 64);
    assert_eq!(size_of::<EffectUniforms>(), 112);
    assert_eq!(size_of::<EffectUniforms>() % 16, 0);
    assert_eq!(size_of::<SmokeUniforms>(), 208);
    assert_eq!(size_of::<SmokeUniforms>() % 16, 0);
}
