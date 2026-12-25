use std::mem::size_of;

use naga::valid::{Capabilities, ValidationFlags, Validator};
use winimate_core::{EffectUniforms, MeshVertex, ParticleInstance};
use winimate_render::ShaderSources;

#[test]
fn all_wgsl_shaders_parse_and_validate() {
    for (kind, src) in ShaderSources::all() {
        let module = naga::front::wgsl::parse_str(src)
            .unwrap_or_else(|e| panic!("WGSL parse failed for {kind:?}:\n{}", e.emit_to_string(src)));
        Validator::new(ValidationFlags::all(), Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("WGSL validation failed for {kind:?}: {e:?}"));
    }
}

#[test]
fn gpu_structs_match_expected_wgsl_alignment() {
    assert_eq!(size_of::<MeshVertex>(), 48);
    assert_eq!(size_of::<ParticleInstance>(), 64);
    assert_eq!(size_of::<EffectUniforms>(), 96);
    assert_eq!(size_of::<EffectUniforms>() % 16, 0);
}
