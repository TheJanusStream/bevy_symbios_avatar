//! Fur's material: the layers that stand on an animal's painted skin, cut to
//! single hairs.
//!
//! The engine builds an animal with a [`Pelt`](symbios_avatar::animal::Pelt):
//! how long the hair is at every point of the skin and which way it lies.
//! [`crate::fur`] makes ordinary skinned meshes of it, a few layers in one
//! draw, and [`FurMaterial`] draws them.
//!
//! # What it does
//!
//! It leaves out every texel of a layer that no hair reaches. Two pictures say
//! how far a hair reaches: the alpha of the animal's painted sheet, which has
//! the locks as they lie along the skin, and one small picture of single hairs
//! for all the fur there is, repeated every ten centimetres. The rule is the
//! engine's own ([`reach`](symbios_avatar::animal::pelt::reach)) and is written
//! out again in `fur_material.wesl`, held to it by a test. What is kept is lit
//! by Bevy's own lighting, with the shadows and the fog of everything else, and
//! four cheap things that make it hair and not a wall: it is dark at the roots
//! and sees little sky there, each hair has its own shade, its tips let light
//! through along the edge of the body, and its normals lean toward the viewer.
//!
//! **Only fragments, no vertex shader.** The layers are baked where they lie
//! and Bevy's own skinning moves them, which is why this is an extension of
//! [`StandardMaterial`] with a fragment part, as
//! [`skin_material`](crate::skin_material) is. The same file is its prepass:
//! a camera with a depth prepass has to leave out the same texels, or every
//! gap between two hairs shows what is behind the animal.
//!
//! # What it costs
//!
//! **One texture more than a `StandardMaterial`**: 11 of WebGL2's 16 units
//! where the skin takes 10 (see there). It samples two, the sheet and the
//! hairs; the rest are bound because the base material's layout has them.
//!
//! **Masked, neither blended nor by coverage.** Layers that blend would have to
//! be sorted. Alpha to coverage would soften the tips where a camera has MSAA,
//! but Bevy's prepass writes whole pixels of depth for it (`bevy_pbr`
//! `prepass/mod.rs` 690, `alpha_to_coverage_enabled: false`), so with a depth
//! prepass the samples it leaves out show the sky.
//!
//! **No shadow of its own.** [`crate::fur`] marks every layer a
//! [`NotShadowCaster`](bevy::light::NotShadowCaster): the skin under them casts
//! the body's shadow. They take shadows as everything does.

use bevy::asset::embedded_asset;
use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;

/// Where the shader is served from: embedded, for the reasons
/// [`skin_material`](crate::skin_material) gives.
const SHADER: &str = "embedded://bevy_symbios_avatar/fur_material.wesl";

/// The material an animal's standing fur is drawn with; see the
/// [module documentation](self).
pub type FurMaterial = ExtendedMaterial<StandardMaterial, FurExtension>;

/// Fur's half of a [`FurMaterial`]: a shader, and the picture of single hairs.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
pub struct FurExtension {
    /// The engine's picture of hairs ([`crate::fur::hairs_image`]): the same
    /// one for every body.
    #[texture(100)]
    #[sampler(101)]
    pub hairs: Handle<Image>,
}

impl MaterialExtension for FurExtension {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn prepass_fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

/// The material of one body's fur, whose painted sheet is `sheet`.
pub(crate) fn of(sheet: Handle<Image>, hairs: Handle<Image>) -> FurMaterial {
    FurMaterial {
        base: StandardMaterial {
            base_color_texture: Some(sheet),
            perceptual_roughness: ROUGHNESS,
            // The figure of a person's hair (`crate::spawn`), for the same
            // reason: under an F0 of 2% Bevy takes the pale veil off a
            // surface seen at a glance, and layers are seen at little else.
            reflectance: 0.25,
            // What tells Bevy the material leaves texels out, in the prepass
            // too. The shader never reads the figure.
            alpha_mode: AlphaMode::Mask(0.5),
            ..default()
        },
        extension: FurExtension { hairs },
    }
}

/// What the engine paints on hair-covered skin (`animal::paint`).
const ROUGHNESS: f32 = 0.84;

/// Embeds the shader and registers [`FurMaterial`] where the app can take
/// them: the same rules as the skin's material, see
/// [`skin_material`](crate::skin_material). Where it is not registered an
/// animal is drawn in its painted skin alone.
pub(crate) fn register(app: &mut App) {
    let world = app.world();
    if !world.contains_resource::<AssetServer>()
        || !world.contains_resource::<EmbeddedAssetRegistry>()
    {
        return;
    }
    embedded_asset!(app, "fur_material.wesl");
    if !app.is_plugin_added::<MaterialPlugin<FurMaterial>>() {
        app.add_plugins(MaterialPlugin::<FurMaterial>::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use symbios_avatar::animal::pelt::reach;

    const SOURCE: &str = include_str!("fur_material.wesl");

    /// The numbers the shader writes after `name`, up to the end of its line.
    fn numbers(name: &str) -> Vec<f32> {
        let line = SOURCE
            .lines()
            .find_map(|line| line.strip_prefix(&format!("const {name}: ")))
            .unwrap_or_else(|| panic!("the shader has no {name}"));
        line.split_once('=')
            .expect("a value")
            .1
            .split(|c: char| !(c.is_ascii_digit() || c == '.'))
            // `vec3<f32>` leaves its own digits behind.
            .filter(|word| word.contains('.'))
            .map(|word| word.parse().expect("a number"))
            .collect()
    }

    #[test]
    fn the_shader_path_is_the_one_embedded_asset_derives() {
        // As the skin's: a mismatch is an error nowhere, and draws nothing.
        let derived = bevy::asset::embedded_path!("fur_material.wesl");
        assert_eq!(SHADER, format!("embedded://{}", derived.display()));
    }

    #[test]
    fn the_shader_cuts_by_the_engines_rule() {
        let [none, lock, hair] = numbers("REACH")[..] else {
            panic!("three numbers");
        };
        for (a, b) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (0.4, 0.7)] {
            let ours = none + lock * a + hair * b;
            assert!((ours - reach(a, b)).abs() < 1e-6, "at {a} {b}: {ours}");
        }
        assert_eq!(numbers("HIGHEST"), [crate::fur::HIGHEST]);
        assert!(reach(1.0, 1.0) < crate::fur::HIGHEST);
        assert_eq!(numbers("UNDER"), [symbios_avatar::animal::UNDER]);
    }

    #[test]
    fn the_skin_is_as_dark_between_its_locks_as_the_fur_is() {
        let skin = include_str!("skin_material.wesl");
        for name in ["REACH", "UNDER", "ROOT", "TIP"] {
            let line = SOURCE
                .lines()
                .find(|line| line.starts_with(&format!("const {name}: ")))
                .expect("a constant of the fur's");
            assert!(skin.contains(line), "the skin has another {name}");
        }
    }

    #[test]
    fn fur_is_cut_in_the_prepass_as_in_the_picture() {
        let same = |a: ShaderRef, b: ShaderRef| match (a, b) {
            (ShaderRef::Path(a), ShaderRef::Path(b)) => a == b,
            _ => false,
        };
        assert!(same(
            FurExtension::fragment_shader(),
            FurExtension::prepass_fragment_shader()
        ));
        let fur = of(Handle::default(), Handle::default());
        assert!(matches!(fur.base.alpha_mode, AlphaMode::Mask(_)));
        // Every arm of the file asks the same question.
        assert_eq!(
            SOURCE.matches("cut(in.uv, in.uv_b, in.color.rg)").count(),
            3
        );
    }
}
