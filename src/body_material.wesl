// The forward fragment of what a body shows beside its skin and its fur: hair,
// cloth, eyes, whatever else it wears, and all of it in one mesh from far off.
// Bevy 0.20.1's own (bevy_pbr `src/render/pbr.wesl`) line for line, with one
// step before the lighting: the share of the sky's light that gets to where
// the body stands (`crate::daylight`). Like `skin_material.wesl` this file
// carries only the forward arm of `pbr.wesl`; the prepass, deferred and shadow
// shaders stay `StandardMaterial`'s.

import bevy_pbr::{
    render::{
        mesh_functions::get_tag,
        pbr_types,
        pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
        pbr_fragment::pbr_input_from_standard_material,
        forward_io::{VertexOutput, FragmentOutput},
    },
    decal::clustered::apply_decals,
};

@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

@if(MATERIAL_OIT_ENABLED)
import bevy_core_pipeline::oit::draw::oit_draw;

// The share of the sky's light that gets to the body, out of the top byte of
// its tag: how much is missing. The same in every shader of a body, held
// together by a test.
fn daylight(tag: u32) -> f32 {
    return 1.0 - f32(tag >> 24u) / 255.0;
}

@fragment
fn fragment(
    vertex_output: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var in = vertex_output;

    // If we're in the crossfade section of a visibility range, conditionally
    // discard the fragment according to the visibility pattern.
    @if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);

    // generate a PbrInput struct from the StandardMaterial bindings
    var pbr_input = pbr_input_from_standard_material(in, is_front);

    // A triangle smaller than a pixel is shaded beside itself, where the colour
    // between its corners can fall below nothing, and tone mapping makes that a
    // black pixel (symbios-avatar #604).
    pbr_input.material.base_color = max(pbr_input.material.base_color, vec4(0.0));

    // alpha discard
    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color
    );

    // clustered decals
    apply_decals(&pbr_input);

    let day = daylight(get_tag(in.instance_index));
    pbr_input.diffuse_occlusion *= day;
    pbr_input.specular_occlusion *= day;

    // in forward mode, we calculate the lit color immediately, and then apply some post-lighting effects here.
    var out: FragmentOutput;
    if (pbr_input.material.flags & pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u {
        out.color = apply_pbr_lighting(pbr_input);
    } else {
        out.color = pbr_input.material.base_color;
    }

    // apply in-shader post processing (fog, alpha-premultiply, and also tonemapping, debanding if the camera is non-hdr)
    // note this does not include fullscreen postprocessing effects like bloom.
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);

    @if(MATERIAL_OIT_ENABLED) {
        let alpha_mode = pbr_input.material.flags & pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_RESERVED_BITS;
        if alpha_mode == pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_BLEND {
            // The fragments will only be drawn during the oit resolve pass.
            oit_draw(in.position, vec4(out.color.rgb * out.color.a, out.color.a));
            discard;
        }
        // Both `Premultiplied` and `Add` colors are premultiplied in `premultiply_alpha()`
        if alpha_mode == pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_PREMULTIPLIED
            || alpha_mode == pbr_types::STANDARD_MATERIAL_FLAGS_ALPHA_MODE_ADD {
            // The fragments will only be drawn during the oit resolve pass.
            oit_draw(in.position, out.color);
            discard;
        }
    }

    return out;
}
