//! The skin's material: Bevy's own, with specular occlusion from the baked
//! occlusion (#64) and the same occlusion on direct light (#66).
//!
//! The engine bakes ambient occlusion into the red channel of the skin's ORM
//! map, and [`spawn`](crate::spawn) binds that image as the
//! `occlusion_texture` it is. In Bevy 0.20.1 that texture darkens ambient and
//! diffuse environment light and nothing else (`bevy_pbr`
//! `render/pbr_fragment.wesl` 516-535): specular occlusion comes only from
//! SSAO (lines 537-546), which WebGL2 does not have, and which no camera in
//! the consuming application asks for. So the inside of a mouth, a nostril
//! and every crease kept a full-strength highlight, and a night lamp in front
//! of a face lit sparkles in all of them. And direct light takes shadow maps
//! alone, which at a body's scale cannot resolve an eye socket or the
//! underside of a chin, so in sunlight the occlusion barely showed.
//!
//! # What it does
//!
//! [`SkinMaterial`] is a [`StandardMaterial`] whose forward fragment is
//! Bevy's own (`render/pbr.wesl`) line for line, with two steps added between
//! the decals and the lighting: a specular occlusion `so` worked out from the
//! occlusion Bevy has already sampled, applied through both inputs Bevy's
//! lighting reads specular from; and that occlusion laid on direct light.
//!
//! **F0, for the lamps.** A lamp's highlight reads F0 and nothing that could
//! carry an occlusion, so the shader scales the material's reflectance by
//! `sqrt(so)`, and the dielectric `F0 = 0.16 * reflectance^2` (`bevy_pbr`
//! `render/pbr_functions.wesl` 277-280) scales by `so` itself. Below an F0 of
//! 2% Bevy also lowers the Fresnel term's grazing value
//! `f90 = saturate(dot(F0, 50 * 0.33))` with it (`render/pbr_lighting.wesl`
//! 319-323), which Filament calls pre-baked specular occlusion, so a deep
//! cavity loses its grazing sheen as well as its head-on highlight.
//!
//! **`specular_occlusion`, for the environment.** That input scales the
//! environment's reflection and nothing else (`pbr_functions.wesl` 743), and
//! the environment reads F0 too, out of proportion: its weight is
//! `(F0 * F_ab.x + F_ab.y)` times the pre-baked `saturate(49.5 * F0)`
//! (`light_probe/environment_map.wesl` 327, 368-369). Lowered F0 alone would
//! keep about 97% of the reflection at a glance on a crease at `so` 0.8, where
//! `F_ab.y` dominates, and leave 15% head-on in a cavity at `so` 0.3, where the
//! pre-baked factor multiplies in (at perceptual roughness 0.5, with Bevy's
//! polynomial `F_ab`, `render/pbr_lighting.wesl` 527-539). So the shader
//! forms that weight before and after lowering F0, exactly as Bevy does, and
//! sets `specular_occlusion` to the factor that brings it to `so` times what it
//! was: the environment is occluded exactly as Bevy's own SSAO path occludes
//! it, and a lamp by about `so`.
//!
//! **The formula is the one Bevy's own SSAO path uses** (Lagarde and de
//! Rousiers 2014, "Moving Frostbite to Physically Based Rendering", at
//! `pbr_fragment.wesl` 545), fed the baked occlusion instead of SSAO's. On a
//! rough surface it is the occlusion itself; on a glossy one it spares a
//! surface seen head-on and occludes one seen at a glance more. At skin's
//! roughness the difference is a few hundredths, so in practice a texel the
//! engine baked at an occlusion of 0.3 keeps about 30% of its reflections. The
//! shader names the source of every number in it.
//!
//! **The occlusion on direct light (#66).** The shader scales the base colour
//! by `direct = mix(1, ao, DIRECT_OCCLUSION)` and divides `diffuse_occlusion`
//! by the same factor. On a dielectric with no transmission the base colour
//! reaches Bevy's lighting only as the diffuse colour
//! (`render/pbr_functions.wesl` 367-380, 400), so the sun's and every lamp's
//! diffuse light darkens by `direct`, while the irradiance volume, the
//! environment's diffuse and the ambient light (lines 710, 741, 755), each the
//! diffuse colour times `diffuse_occlusion`, keep exactly the occlusion they
//! had. No light direction goes into it. `DIRECT_OCCLUSION` is 1, the whole
//! occlusion, chosen on the engine's skin matrix: up close it deepens the eye
//! sockets, the lip band and an open mouth's interior without a dirty look;
//! at the game's camera it moves a light face by 2.5 to 4.3 luma levels on
//! average, a few pixels at the eyes, the nose and the mouth by up to 28 - more
//! than the engine's whole texturing milestone moved it, and still hard to see
//! at 20 px. A metal, whose base colour is its F0 and not a diffuse colour, and
//! an unlit material take none of it.
//!
//! **Where the occlusion is not exactly Bevy's.** Bevy's ambient light
//! multiplies its whole term, specular share included, by
//! `diffuse_occlusion` and reads F0 for that share (`render/pbr_ambient.wesl`
//! 26). The direct-light step divides that occlusion by `direct`, so at a
//! `DIRECT_OCCLUSION` of 1 a skin texel's ambient specular takes `so` alone,
//! as a lamp's highlight does, where it took about `ao * so`; it is the
//! smallest term either way, and the consuming application's world sets its
//! ambient light to nothing. The environment's diffuse carries a
//! multiple-scattering specular share (`light_probe/environment_map.wesl`
//! 379-383), about 3% of it on the darkest skin, which the division lifts by
//! about 1% in an armpit. And under SSAO, which is native only and asked for
//! by no camera here, `ao` already holds SSAO's share, so lamps would be
//! occluded by SSAO too, in their highlights through F0 and in their diffuse
//! light through the base colour, which Bevy itself never does; the
//! environment takes it once, because the shader sets `specular_occlusion`
//! rather than multiplying Bevy's.
//!
//! **An animal's painted hair.** On a skin with long hair ([`crate::fur`]) the
//! vertex colours' alpha says how shaggy it is there, and the shader darkens
//! the coat between its painted locks by as much as standing fur is darker
//! there, so the two change over without a step in the shade. Every other
//! skin's alpha is one, which leaves it as it was.
//!
//! # What it costs
//!
//! **No binding and no texture unit.** The extension binds nothing; the
//! occlusion it reads is the value Bevy's own fragment already sampled from
//! the ORM image through the `StandardMaterial`'s occlusion binding, so the
//! material's bind group layout is a `StandardMaterial`'s exactly, and on
//! WebGL2 the skin still takes the 10 of 16 texture units a plain
//! `StandardMaterial` takes (measured in symbios-avatar #500). The shader adds
//! one `pow`, one `sqrt`, one division, one more evaluation of Bevy's `F_AB`
//! (its polynomial, or a sample of the view's DFG table where the view binds
//! one, which the lighting samples anyway) and a few dozen arithmetic
//! operations per fragment.
//!
//! **No bindless draw on native.** Bevy draws a `StandardMaterial` bindless
//! where the GPU allows, and an `ExtendedMaterial` only if its extension is
//! bindless too (`bevy_render` `combined_bind_group.rs` 18-26); this one is not,
//! so each body's skin draws with a bind group of its own. A body's skin
//! already has a material of its own, its atlas being its own. The web builds
//! never draw bindless.
//!
//! **The prepass and the shadows stay `StandardMaterial`'s.** Only the
//! forward fragment is replaced: a depth or shadow pass reads no specular. A
//! camera that renders opaque meshes deferred would draw the skin through
//! `StandardMaterial`'s deferred shaders and without this occlusion; nothing
//! here asks for deferred.
//!
//! # Where it applies
//!
//! [`crate::AvatarPlugin`] registers the material and its shader, and
//! [`spawn_avatar`](crate::spawn_avatar) draws a body's skin with it wherever
//! the world holds [`Assets<SkinMaterial>`] - the same signature as ever, so
//! no caller changes. Where the world does not (a caller drawing bodies
//! without the plugin, a test with no asset server), the skin is drawn with
//! the plain [`StandardMaterial`] it always was. Hair, cloth and eyes are
//! always plain `StandardMaterial`s.
//!
//! # What it leaves out
//!
//! **Filament's horizon term** (`horizon = min(1 + dot(r, n), 1)`, squared,
//! Filament's "Specular occlusion" section) is not applied. It answers a
//! different defect - a normal map tilting a reflection below the geometric
//! surface - not the cavity sparkle this material exists for; Filament applies
//! it to image-based light only, which in Bevy means `specular_occlusion`,
//! which this material sets to the cavity's term alone; and it would be one
//! more variable on the lighting matrix the cavity term is judged on. It can be
//! added if a shot shows a normal-mapped leak at a silhouette.

use bevy::asset::embedded_asset;
use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;

/// Where the skin's fragment shader is served from: the crate's own copy,
/// embedded in the binary by [`crate::AvatarPlugin`].
///
/// **Embedded, not an asset path.** A library cannot rely on its consumer's
/// `assets` folder holding a file of its own, and a shader that fails to load
/// draws nothing at all. `embedded://` is Bevy's source for exactly this, and
/// the path is the one `embedded_asset!` derives from this file's place in
/// `src` (`bevy_asset` `io/embedded/mod.rs`, `_embedded_asset_path`), which a
/// test holds it to.
const SHADER: &str = "embedded://bevy_symbios_avatar/skin_material.wesl";

/// The material a body's skin is drawn with, where the app has registered it.
///
/// A [`StandardMaterial`] that takes specular occlusion, and occlusion on
/// direct light, from its own occlusion texture; see the
/// [module documentation](self).
pub type SkinMaterial = ExtendedMaterial<StandardMaterial, SkinExtension>;

/// The skin's half of a [`SkinMaterial`]: a shader and nothing else.
///
/// It binds nothing - no uniform, no texture - because everything the shader
/// reads is already in the base material's bindings. Its pipeline key is
/// empty, so every body's skin shares one pipeline per mesh layout.
#[derive(Asset, AsBindGroup, TypePath, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SkinExtension {}

impl MaterialExtension for SkinExtension {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

/// Embeds the shader and registers [`SkinMaterial`], where the app can take
/// them.
///
/// **Both need an asset server; drawing needs the render app as well.**
/// `embedded_asset!` writes into the registry `AssetPlugin` inserts, and
/// `MaterialPlugin` starts by registering an asset type - so an app built
/// without `AssetPlugin`, or that adds it after [`crate::AvatarPlugin`], gets
/// neither, and its bodies draw their skin with the plain material (see the
/// module documentation). One consumer's tests build exactly such an app to
/// check a resource's order. `MaterialPlugin` sets up its drawing only if the
/// render app already exists when it is built (`bevy_pbr` `material.rs` 460),
/// so an app that added `RenderPlugin` after [`crate::AvatarPlugin`] would
/// give the skin this material and never draw it: the plugin goes after
/// `DefaultPlugins`, as every consumer adds it. With an asset server and no
/// render app at all, `MaterialPlugin` registers the asset, its component and
/// two `PostUpdate` systems that only mark entities, and the skin takes the
/// material with nothing to draw it - which is what a headless test of the
/// spawn path wants.
///
/// An app that registers the material itself before [`crate::AvatarPlugin`]
/// keeps its own registration. One that registers it after panics, because
/// Bevy refuses a second `MaterialPlugin` of one type as a duplicate plugin
/// (`bevy_app` `app.rs` 529-530).
pub(crate) fn register(app: &mut App) {
    let world = app.world();
    if !world.contains_resource::<AssetServer>()
        || !world.contains_resource::<EmbeddedAssetRegistry>()
    {
        return;
    }
    embedded_asset!(app, "skin_material.wesl");
    if !app.is_plugin_added::<MaterialPlugin<SkinMaterial>>() {
        app.add_plugins(MaterialPlugin::<SkinMaterial>::default());
    }
}

/// The command that gives a skin mesh its material, deciding where it runs.
///
/// **A command, because only the world knows.** [`spawn_avatar`](crate::spawn_avatar)
/// holds a `Commands` and the stores its caller handed it, and none of those
/// can say whether the app registered [`SkinMaterial`]; asking for the store
/// in the signature would have broken every caller. Queued right behind the
/// mesh's own spawn, so the mesh has its material in the same command flush
/// it appears in, exactly as when the material rode in its spawn bundle.
///
/// Where the world holds [`Assets<SkinMaterial>`], `base` becomes the base of
/// a [`SkinMaterial`]. Where it does not, `base` is added to the world's
/// [`Assets<StandardMaterial>`] - the store every caller passes
/// `spawn_avatar` - and drawn as it always was.
pub(crate) fn install(base: StandardMaterial) -> impl FnOnce(EntityWorldMut) + Send + 'static {
    move |mut entity: EntityWorldMut| {
        let drawn = entity.world_scope(|world| {
            if let Some(mut skins) = world.get_resource_mut::<Assets<SkinMaterial>>() {
                return Some(Drawn::Skin(skins.add(SkinMaterial {
                    base,
                    extension: SkinExtension {},
                })));
            }
            world
                .get_resource_mut::<Assets<StandardMaterial>>()
                .map(|mut plain| Drawn::Plain(plain.add(base)))
        });
        match drawn {
            Some(Drawn::Skin(material)) => {
                entity.insert(MeshMaterial3d(material));
            }
            Some(Drawn::Plain(material)) => {
                entity.insert(MeshMaterial3d(material));
            }
            None => warn!("a body's skin has no material store to be drawn from"),
        }
    }
}

/// Which material a skin mesh ended up with.
enum Drawn {
    Skin(Handle<SkinMaterial>),
    Plain(Handle<StandardMaterial>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shader_path_is_the_one_embedded_asset_derives() {
        // `SHADER` is written out by hand and `embedded_asset!` computes its
        // own from this file's place under `src`. A mismatch is not an error
        // anywhere: the material asks for a path nobody serves, Bevy logs a
        // load failure once, and the skin draws nothing.
        let derived = bevy::asset::embedded_path!("skin_material.wesl");
        let derived = format!("embedded://{}", derived.display());
        assert_eq!(SHADER, derived);
    }

    #[test]
    fn the_extension_carries_nothing_to_bind() {
        // The whole of the texture-unit argument: a `SkinMaterial`'s layout
        // is a `StandardMaterial`'s and no more (bevy_render
        // `combined_bind_group.rs` appends the extension's entries to the
        // base's), so on WebGL2 the skin takes the units a plain material
        // takes. The layout itself needs a `RenderDevice`, which needs a GPU,
        // so what runs here is the nearest check without one: the `AsBindGroup`
        // derive makes an entry per annotated field, and a struct with no
        // field at all fails the first assertion as soon as one is added for
        // a uniform or a texture. It does not see a binding declared by an
        // attribute on the struct itself; neither does the second assertion,
        // which holds the extension non-bindless as the module documentation
        // says. Count any binding against WebGL2's sixteen units before it
        // lands (#64, engine #500).
        assert_eq!(size_of::<SkinExtension>(), 0);
        assert!(SkinExtension::bindless_slot_count().is_none());
    }

    /// A consumer's headless app, as symbios-overlands builds its own for the
    /// avatar paths (`src/player/rigged/beast_tests.rs`): `MinimalPlugins`,
    /// `AssetPlugin` and the plugin, the stores `spawn_avatar` writes, and no
    /// render app at all.
    fn headless() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            bevy::transform::TransformPlugin,
            crate::AvatarPlugin,
        ));
        app.init_asset::<Mesh>();
        app.init_asset::<StandardMaterial>();
        app.init_asset::<Image>();
        app.init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>();
        app
    }

    #[test]
    fn a_headless_app_with_the_plugin_draws_skin_with_the_skin_material() {
        // The plugin registers `MaterialPlugin` in an app with no render
        // app, and that has to be harmless: it adds an asset, a component and
        // two PostUpdate systems keyed on `AssetChanged`, which must run on
        // a world that never renders. Several frames, so those systems run
        // over the body's entities after they exist.
        let mut app = headless();
        let root = app
            .world_mut()
            .spawn(crate::SpawnAvatar::from(symbios_avatar::AvatarRecord::new(
                "Headless",
                symbios_avatar::Archetype::default(),
            )))
            .id();
        for _ in 0..4 {
            app.update();
        }
        let skin = app
            .world()
            .get::<crate::AvatarBody>(root)
            .expect("the body was built")
            .avatar
            .drawn(0.0)
            .iter()
            .filter(|mesh| mesh.kind == symbios_avatar::MeshKind::Skin)
            .count();
        assert!(skin > 0, "a body drew no skin");
        let mut drawn = app.world_mut().query::<&MeshMaterial3d<SkinMaterial>>();
        assert_eq!(drawn.iter(app.world()).count(), skin);
        assert_eq!(app.world().resource::<Assets<SkinMaterial>>().len(), skin);
    }

    #[test]
    fn the_plugin_embeds_the_skin_shader() {
        // Read back from the registry `embedded_asset!` wrote it into, at the
        // path `SHADER` names (less its source), and compared byte for byte
        // with the file in the tree.
        let app = headless();
        let path = SHADER
            .strip_prefix("embedded://")
            .expect("an embedded path");
        let served = app
            .world()
            .resource::<EmbeddedAssetRegistry>()
            .remove_asset(std::path::Path::new(path))
            .expect("the plugin embedded no skin shader");
        assert_eq!(served.value(), include_bytes!("skin_material.wesl"));
    }

    #[test]
    fn the_plugin_builds_without_an_asset_server_and_registers_nothing() {
        // symbios-overlands builds exactly this app to pin a resource's
        // registration order (`src/player/mod.rs`, the hair switch test): the
        // plugin alone. `MaterialPlugin` and `embedded_asset!` both panic
        // without `AssetPlugin`, so the plugin leaves them out, and a body
        // drawn here would take the plain material.
        let app = {
            let mut app = App::new();
            app.add_plugins(crate::AvatarPlugin);
            app
        };
        assert!(!app.world().contains_resource::<Assets<SkinMaterial>>());
        assert!(!app.is_plugin_added::<MaterialPlugin<SkinMaterial>>());
    }
}
