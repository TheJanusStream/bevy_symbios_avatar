// The skin's forward fragment (#64, #66): Bevy 0.20.1's own
// (bevy_pbr `src/render/pbr.wesl`) line for line, with specular occlusion
// from the baked occlusion, the same occlusion on direct light, and the share
// of the sky's light that gets to where the body stands (`crate::daylight`),
// laid on between the decals and the lighting.
// Every Bevy line number below is bevy_pbr 0.20.1's.
// Everything a `StandardMaterial` draws - textures, alpha masks, decals,
// unlit, fog and tone mapping, OIT, the draw distance's dither - draws as
// it did. The prepass, deferred and shadow shaders stay
// `StandardMaterial`'s (`crate::skin_material`), so this file carries only
// the forward arm of `pbr.wesl`: its `PREPASS_PIPELINE`,
// `MESHLET_MESH_MATERIAL_PASS` and `FORWARD_DECAL` arms belong to pipelines
// that never draw with a material's forward fragment.

import bevy_pbr::{
    render::{
        mesh_functions::get_tag,
        pbr_types,
        pbr_functions::{
            alpha_discard, apply_pbr_lighting, calculate_F0_dielectric,
            main_pass_post_lighting_processing,
        },
        pbr_fragment::pbr_input_from_standard_material,
        pbr_lighting::{F_AB, perceptualRoughnessToRoughness},
        forward_io::{VertexOutput, FragmentOutput},
    },
    decal::clustered::apply_decals,
};

@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

@if(MATERIAL_OIT_ENABLED)
import bevy_core_pipeline::oit::draw::oit_draw;

// How much of the baked occlusion direct light takes (#66): 0 leaves it to
// shadow maps alone, as Bevy does; 1 darkens it by the whole occlusion, as
// indirect light already is. Chosen by render on the engine's skin matrix
// (symbios-avatar `scripts/skin-matrix.py`, label `68-direct` against
// `64-final`): the whole occlusion deepens the eye sockets, the lip band and
// an open mouth without a dirty look under any of its lights, and the face's
// occlusion outside the mouth is mild enough that less would show nothing.
const DIRECT_OCCLUSION: f32 = 1.0;

// An animal's painted coat, where its hair is long (`crate::fur`): as light at
// its locks and as dark between them as the layers that stand on it near a
// camera are, by the same numbers as `fur_material.wesl`, held together by a
// test. `lock` is the sheet's alpha, how far up the hair reaches.
const REACH: vec3<f32> = vec3<f32>(0.12, 0.72, 0.36);
const UNDER: f32 = 0.45;
const ROOT: f32 = 0.45;
const TIP: f32 = 1.25;
// How high the tallest hair in a lock stands on the picture of hairs, and how
// much of all this is seen on the whole: measured beside three layers.
const HAIR: f32 = 0.62;

fn lock_shade(lock: f32) -> f32 {
    let reach = dot(REACH, vec3(1.0, lock, HAIR));
    return mix(ROOT, TIP, saturate((reach - UNDER) / (1.0 - UNDER)))
        * max(1.0 - 2.0 * max(UNDER + 0.1 - reach, 0.0), 0.35);
}

// The share of the sky's light that gets to the body, out of the top byte of
// its tag: how much is missing (`crate::daylight`). The same in every shader of
// a body, held together by a test.
fn daylight(tag: u32) -> f32 {
    return 1.0 - f32(tag >> 24u) / 255.0;
}

// How buried a texel is, as specular sees it: Lagarde and de Rousiers 2014,
// "Moving Frostbite to Physically Based Rendering", the line Bevy's own
// SSAO path computes (bevy_pbr `render/pbr_fragment.wesl`
// 545), with the baked occlusion in place of SSAO's. It is 0 where `ao`
// is 0 and 1 where `ao` is 1. Between, the exponent `exp2(-16 r - 1)`
// decides: near 0 for a rough lobe, which makes the whole thing `ao`
// itself; up to 0.46 for the glossiest (Bevy clamps `r` to 0.089^2,
// `render/pbr_lighting.wesl` 546-552), which spares a surface seen
// head-on and occludes one seen at a glance more than `ao` does. Skin's
// perceptual roughness of about 0.5 is `r` 0.25, an exponent of 0.03: at
// `ao` 0.3 seen head-on `so` is 0.31, so on skin `so` is `ao` within a
// few hundredths. `n_dot_v` is the clamped cosine Bevy's lighting uses
// (`render/pbr_functions.wesl` 349), of the normal-mapped normal; Bevy's
// SSAO line reads the normal before its map (`render/pbr_fragment.wesl`
// 106), a difference of hundredths at skin's roughness.
fn specular_occlusion(n_dot_v: f32, ao: f32, roughness: f32) -> f32 {
    return saturate(pow(n_dot_v + ao, exp2(-16.0 * roughness - 1.0)) - 1.0 + ao);
}

// The weight the environment's reflection is drawn with, formed exactly as
// Bevy forms it (bevy_pbr `light_probe/environment_map.wesl`): the single
// scattering term `(F0 * F_ab.x + F_ab.y)` of `compute_multiscatter`
// (line 327), times the pre-baked occlusion that extinguishes an F0 under
// 2% (lines 368-369), mixed between dielectric and metal (line 378).
// `apply_pbr_lighting` hands it the dielectric F0 from the reflectance and
// the metal's from the base colour (`render/pbr_functions.wesl` 399-400).
fn environment_weight(
    F0_dielectric: vec3<f32>,
    F0_metallic: vec3<f32>,
    metallic: f32,
    F_ab: vec2<f32>,
) -> vec3<f32> {
    let F0_surface = mix(F0_dielectric, F0_metallic, metallic);
    let prebaked = saturate(dot(F0_surface, vec3(50.0 * 0.33)));
    let dielectric = (F0_dielectric * F_ab.x + F_ab.y) * prebaked;
    let metal = (F0_metallic * F_ab.x + F_ab.y) * prebaked;
    return mix(dielectric, metal, metallic);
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

    // An animal's vertices say in their alpha where its hair is long: one is
    // bare, a half is shaggy. Every other body's is one all over, and is left
    // as it is. Here, because an opaque material's alpha is gone after this.
    @if(VERTEX_COLORS)
    if in.color.a < 1.0 {
        let lock = pbr_input.material.base_color.a / in.color.a;
        let shade = mix(1.0, lock_shade(lock), 2.0 - 2.0 * in.color.a);
        pbr_input.material.base_color = vec4(pbr_input.material.base_color.rgb * shade, 1.0);
    }

    // alpha discard
    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color
    );

    // clustered decals
    apply_decals(&pbr_input);

    // Specular occlusion from the baked occlusion (#64): the environment's
    // reflection kept at exactly `so` of what it was, and every lamp's
    // highlight at about `so`, through the two inputs Bevy's lighting reads.
    //
    // `ao` is the occlusion texture's red channel, which
    // `pbr_input_from_standard_material` has already sampled into
    // `diffuse_occlusion` (`render/pbr_fragment.wesl` 516-535): the ORM
    // image `crate::spawn` binds, sampled once, through the material's own
    // binding. All three channels hold it; with SSAO on (native only, and
    // asked for by no camera here) Bevy has replaced them with the minimum
    // of it and SSAO's albedo-tinted multibounce (lines 537-541), and the
    // smallest channel is the one nearest a single occlusion.
    //
    // `roughness` is Bevy's own remap of the perceptual roughness after the
    // ORM's green has been multiplied in (lines 337-369), the value the
    // lighting will use (`render/pbr_functions.wesl` 336).
    let occlusion = pbr_input.diffuse_occlusion;
    let ao = min(occlusion.r, min(occlusion.g, occlusion.b));
    let n_dot_v = max(dot(pbr_input.N, pbr_input.V), 0.0001);
    let roughness = perceptualRoughnessToRoughness(pbr_input.material.perceptual_roughness);
    let so = specular_occlusion(n_dot_v, ao, roughness);

    // A lamp's highlight reads F0 and nothing that could carry `so`, so F0
    // is lowered. A dielectric's F0 is `0.16 * reflectance^2`
    // (`render/pbr_functions.wesl` 277-280), so scaling the reflectance by
    // `sqrt(so)` scales F0 by `so`. Under an F0 of 2% Bevy lowers the
    // Fresnel term's grazing value with it (`render/pbr_lighting.wesl`
    // 319-323), Filament's "pre-baked specular occlusion", so a deep cavity
    // loses its sheen at a glance as well as its highlight head-on.
    //
    // The environment reads F0 too, but not in proportion: lowered F0 alone
    // would leave most of a crease's sheen at a glance, where `F_ab.y`
    // dominates, and take more than `so` from a cavity head-on, where the
    // pre-baked factor multiplies in. So `specular_occlusion`, which scales
    // the environment's reflection and nothing else
    // (`render/pbr_functions.wesl` 743), is set to the factor that brings
    // the environment's weight to exactly `so` times what it was before F0
    // was lowered: the environment is occluded as Bevy's own SSAO path
    // occludes it (`render/pbr_fragment.wesl` 545-548), with `F_ab` as the
    // lighting reads it (`render/pbr_functions.wesl` 381). Set rather than
    // multiplied, because under SSAO `ao` already holds SSAO's share. The
    // weights are grey for a dielectric, so their mean is the ratio; where
    // the lowered weight is nothing, so is the reflection.
    let reflectance = pbr_input.material.reflectance;
    let lowered = reflectance * sqrt(so);
    let F_ab = F_AB(pbr_input.material.perceptual_roughness, n_dot_v);
    let metallic = pbr_input.material.metallic;
    let F0_metallic = pbr_input.material.base_color.rgb;
    let before = environment_weight(calculate_F0_dielectric(reflectance), F0_metallic, metallic, F_ab);
    let after = environment_weight(calculate_F0_dielectric(lowered), F0_metallic, metallic, F_ab);
    let kept = dot(after, vec3(1.0 / 3.0));
    let wanted = so * dot(before, vec3(1.0 / 3.0));
    pbr_input.specular_occlusion = select(0.0, wanted / max(kept, 1e-6), kept > 1e-6);
    pbr_input.material.reflectance = lowered;

    // The baked occlusion on direct light too (#66). Bevy darkens the sun's
    // and every lamp's light by shadow maps alone (`render/pbr_functions.wesl`
    // 492, 553, 619, 662), and at a body's scale those cannot resolve an eye
    // socket, the underside of a chin or an armpit, least of all on WebGL2's
    // single cascade, so in sunlight the occlusion the engine bakes barely
    // showed. No light direction goes into it: a texel's diffuse light is
    // scaled by `direct` whichever way it comes. Its specular already takes
    // `so` above.
    //
    // The lever is the base colour. On a dielectric with no transmission it
    // reaches the lighting as the diffuse colour and nowhere else (lines
    // 367-380 and 400: F0 comes from the reflectance, and the transmissive
    // colours are zero), so scaling it scales every diffuse term, direct and
    // indirect. Dividing `diffuse_occlusion` by the same factor gives each
    // indirect term back the occlusion it had: the irradiance volume's
    // (line 710), the environment's diffuse (741) and the ambient light's
    // (755) are each the diffuse colour times `diffuse_occlusion`. Two shares
    // inside them are not the diffuse colour's. The environment's diffuse
    // carries its multiple-scattering specular
    // (`light_probe/environment_map.wesl` 379-383), about 3% of it on the
    // darkest skin, so an armpit's environment light rises by about 1%. The
    // ambient light's specular share takes `ao / direct` where it took `ao`,
    // which at a `DIRECT_OCCLUSION` of 1 is `so` alone instead of `ao * so`.
    //
    // A metal's base colour is its F0, not a diffuse colour, so scaling it
    // would darken its reflections rather than its diffuse light: a metal
    // takes none of this; skin is a dielectric. An unlit material draws its base
    // colour as it is (below), so it takes none either. A lightmap would
    // darken with the diffuse colour (line 698), and no skinned body has one.
    let lit = (pbr_input.material.flags & pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT) == 0u;
    let direct = select(1.0, mix(1.0, ao, DIRECT_OCCLUSION * (1.0 - metallic)), lit);
    pbr_input.material.base_color = vec4(
        pbr_input.material.base_color.rgb * direct,
        pbr_input.material.base_color.a,
    );
    pbr_input.diffuse_occlusion = occlusion / max(direct, 1e-4);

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
