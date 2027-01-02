// Fur (`crate::fur_material`): one of the layers that stand on an animal's
// painted skin, cut to the hairs that reach so far and lit by Bevy's own
// lighting. Every Bevy line number below is bevy_pbr 0.20.1's.
//
// The layers are one ordinary skinned mesh (`crate::fur`), so there is no
// vertex part here. What the vertices bring: `uv`, where on the animal's
// painted sheet; `uv_b`, where on the one small picture of hairs that repeats
// over every fur there is; the red of `color`, how high in the hair; and its
// green, how high the hair counts as at the least, which keeps the lowest
// layer whole.
//
// The prepass and any shadow pass draw through here too: a texel left out by
// one pass and filled by the other would be a hole with the sky in it.

import bevy_pbr::render::pbr_bindings;

@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io as prepass_io,
    render::{
        mesh_bindings::mesh,
        pbr_functions::{prepare_world_normal, winding_corrected_front_facing},
        pbr_prepass_functions,
    },
};
@else
import bevy_pbr::{
    render::{
        forward_io::{VertexOutput, FragmentOutput},
        mesh_functions::get_tag,
        pbr_fragment::pbr_input_from_vertex_output,
        pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    },
    decal::clustered::apply_decals,
};

@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var hairs: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var hairs_sampler: sampler;

// What the red of a vertex's colour is worth: `crate::fur::HIGHEST`, held to
// it by a test. Past the longest reach there is (1.2), where nothing is kept.
const HIGHEST: f32 = 1.25;

// The rule the layers are cut by, `symbios_avatar::animal::pelt::reach`, held
// to it by a test: how far up the hair stands where the sheet's alpha is
// `lock` and the picture of hairs has `hair` in its red.
const REACH: vec3<f32> = vec3<f32>(0.12, 0.72, 0.36);

struct Hair {
    // The sheet's colour here, linear.
    colour: vec3<f32>,
    // How light this hair is among its neighbours.
    shade: f32,
    // How high in the hair this layer lies.
    high: f32,
    // How far over the hair this texel of the lowest layer lies: how deep the
    // gap between two locks is here.
    gap: f32,
}

// The share of the sky's light that gets to the body, out of the top byte of
// its tag: how much is missing (`crate::daylight`). The same in every shader of
// a body, held together by a test.
@if(!PREPASS_PIPELINE)
fn daylight(tag: u32) -> f32 {
    return 1.0 - f32(tag >> 24u) / 255.0;
}

// Leaves the pass where no hair reaches this layer. Plain samples, without the
// view's mip bias, so that every pass takes the same texel. Both are taken
// before anything is left out: a sample needs its neighbours.
fn cut(uv: vec2<f32>, strand: vec2<f32>, place: vec2<f32>) -> Hair {
    let sheet = textureSample(pbr_bindings::base_color_texture, pbr_bindings::base_color_sampler, uv);
    let hair = textureSample(hairs, hairs_sampler, strand);
    let high = place.x * HIGHEST;
    let reach = dot(REACH, vec3(1.0, sheet.a, hair.r));
    if max(reach, place.y * HIGHEST) <= high {
        discard;
    }
    return Hair(sheet.rgb, hair.g, high, max(high - reach, 0.0));
}

@if(PREPASS_PIPELINE && PREPASS_FRAGMENT)
@fragment
fn fragment(
    in: prepass_io::VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> prepass_io::FragmentOutput {
    @if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);
    cut(in.uv, in.uv_b, in.color.rg);
    var out: prepass_io::FragmentOutput;
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.frag_depth = in.unclipped_depth;
    @if(NORMAL_PREPASS) {
        let front = winding_corrected_front_facing(mesh[in.instance_index].flags, is_front);
        out.normal = vec4(prepare_world_normal(in.world_normal, false, front) * 0.5 + 0.5, 1.0);
    }
    @if(MOTION_VECTOR_PREPASS)
    out.motion_vector = pbr_prepass_functions::calculate_motion_vector(in.world_position, in.previous_world_position);
    return out;
}

@if(PREPASS_PIPELINE && !PREPASS_FRAGMENT)
@fragment
fn fragment(in: prepass_io::VertexOutput) {
    @if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);
    cut(in.uv, in.uv_b, in.color.rg);
}

@if(!PREPASS_PIPELINE)
@fragment
fn fragment(
    in: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    @if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);
    let hair = cut(in.uv, in.uv_b, in.color.rg);
    let up = min(hair.high, 1.0);

    // The input `pbr_input_from_standard_material` makes, less the dozen
    // textures fur has none of: this runs once for every layer that is seen.
    var pbr_input = pbr_input_from_vertex_output(in, is_front, false);
    pbr_input.material.flags = pbr_bindings::material.flags;
    pbr_input.material.alpha_cutoff = pbr_bindings::material.alpha_cutoff;
    pbr_input.material.perceptual_roughness = pbr_bindings::material.perceptual_roughness;
    pbr_input.material.reflectance = pbr_bindings::material.reflectance;
    pbr_input.material.metallic = 0.0;

    // Dark toward the roots and darker in a gap, and each hair its own shade.
    // The engine's drawing tool traces shadows from hair to hair and does with
    // less; no shadow map sees them. On the whole the layers are as light as
    // the painted skin, or an animal would change colour where they end.
    let depth = saturate((up - UNDER) / (1.0 - UNDER));
    let own = mix(ROOT, TIP, depth) * max(1.0 - 2.0 * hair.gap, 0.35) * (0.75 + 0.50 * hair.shade);

    // Hair is no wall: its tips let light through at the edge of the body,
    // and its sides face the viewer where the skin under it no longer does.
    // The one is a share of whatever light there is, laid on the colour, so
    // nothing glows at night. The other bends the normal toward the eye.
    let edge = 1.0 - saturate(dot(pbr_input.N, pbr_input.V));
    let through = 1.0 + RIM * edge * edge * edge * up;
    pbr_input.N = normalize(pbr_input.N + pbr_input.V * SIDES);
    pbr_input.material.base_color = vec4(hair.colour * own * through, 1.0);

    // Less of the sky is seen from down between the hairs. On the whole it is
    // as much as the painted skin sees: at dusk there is no other light, and
    // the furry parts of an animal would be a dark coat on a pale one.
    let open = 0.70 + 0.45 * depth;
    pbr_input.diffuse_occlusion = vec3(open);
    pbr_input.specular_occlusion = min(open * open, 1.0);
    let day = daylight(get_tag(in.instance_index));
    pbr_input.diffuse_occlusion *= day;
    pbr_input.specular_occlusion *= day;

    apply_decals(&pbr_input);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}

// How high in the hair the painted skin lies: `symbios_avatar::animal::UNDER`.
const UNDER: f32 = 0.45;

// How light a hair is at the skin and at its tip, how much lighter a tip is at
// the edge of the body, and how far a layer's normal is turned to the viewer:
// chosen by looking.
const ROOT: f32 = 0.45;
const TIP: f32 = 1.25;
const RIM: f32 = 0.35;
const SIDES: f32 = 0.20;
