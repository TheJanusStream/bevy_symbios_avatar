//! The material of what a body shows beside its skin and its fur - hair, cloth,
//! eyes, whatever else it wears - and of all of it in one light mesh from far
//! off.
//!
//! [`BodyMaterial`] is a [`StandardMaterial`] whose forward fragment is Bevy's own
//! (`bevy_pbr` `render/pbr.wesl`) line for line, with one step before the
//! lighting: what comes from the sky is taken by the share of it that gets to
//! where the body stands ([`crate::daylight`]). The skin and the fur have that
//! step in shaders of their own ([`crate::skin_material`],
//! [`crate::fur_material`]), and a body whose clothes did not would stand in a
//! dim room in shining ones. And no colour is less than nothing: the smallest
//! triangles of a mesh far off came out as single black pixels
//! (symbios-avatar #604).
//!
//! **No binding and no texture unit**: the extension binds nothing, so the layout
//! is a [`StandardMaterial`]'s. On native it costs the bindless draw, as it does
//! the skin.
//!
//! **Where it applies.** [`crate::AvatarPlugin`] registers it and its shader, and
//! [`spawn_avatar`](crate::spawn_avatar) draws with it wherever the world holds
//! [`Assets<BodyMaterial>`]. Where it does not - a caller without the plugin, a
//! test with no asset server - everything is drawn with the plain
//! [`StandardMaterial`] it is made from.

use bevy::asset::embedded_asset;
use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::asset::uuid::Uuid;
use bevy::ecs::world::EntityWorldMut;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;

/// Served from the crate's own copy, as the skin's is; a test holds the path to
/// what `embedded_asset!` makes of it.
const SHADER: &str = "embedded://bevy_symbios_avatar/body_material.wesl";

/// The material everything of a body but its skin and its fur is drawn with,
/// where the app has registered it; see the [module documentation](self).
pub type BodyMaterial = ExtendedMaterial<StandardMaterial, BodyExtension>;

/// A [`BodyMaterial`]'s own half: a shader and nothing else.
#[derive(Asset, AsBindGroup, TypePath, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BodyExtension {}

impl MaterialExtension for BodyExtension {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

/// Embeds the shader and registers [`BodyMaterial`] where the app can take them:
/// the same rules as the skin's material, see
/// [`skin_material`](crate::skin_material).
pub(crate) fn register(app: &mut App) {
    let world = app.world();
    if !world.contains_resource::<AssetServer>()
        || !world.contains_resource::<EmbeddedAssetRegistry>()
    {
        return;
    }
    embedded_asset!(app, "body_material.wesl");
    if !app.is_plugin_added::<MaterialPlugin<BodyMaterial>>() {
        app.add_plugins(MaterialPlugin::<BodyMaterial>::default());
    }
}

/// The command that gives a mesh its material: `base` with the extension `E` where
/// the world has a store for that, and `base` itself where it does not.
///
/// **A command, because only the world knows.** [`spawn_avatar`](crate::spawn_avatar)
/// holds a `Commands` and the stores its caller handed it, and none of those can
/// say what the app registered; asking for the stores in the signature would have
/// broken every caller. Queued right behind the mesh's own spawn, so the mesh has
/// its material in the same command flush it appears in, exactly as if the
/// material had been in its spawn bundle.
///
/// With `shared` there is one of it for all: the first to ask lays it into the
/// store under that name, and everybody after draws with the same.
pub(crate) fn install<E>(
    base: StandardMaterial,
    shared: Option<Uuid>,
) -> impl FnOnce(EntityWorldMut) + Send + 'static
where
    E: MaterialExtension + Default,
{
    move |mut entity: EntityWorldMut| {
        let drawn = entity.world_scope(|world| {
            if let Some(mut own) = world.get_resource_mut::<Assets<Extended<E>>>() {
                let material = move || ExtendedMaterial {
                    base,
                    extension: E::default(),
                };
                return Some(Drawn::Own(laid(&mut own, material, shared)));
            }
            world
                .get_resource_mut::<Assets<StandardMaterial>>()
                .map(|mut plain| Drawn::Plain(laid(&mut plain, move || base, shared)))
        });
        match drawn {
            Some(Drawn::Own(material)) => {
                entity.insert(MeshMaterial3d::<Extended<E>>(material));
            }
            Some(Drawn::Plain(material)) => {
                entity.insert(MeshMaterial3d(material));
            }
            None => warn!("a part of a body has no material store to be drawn from"),
        }
    }
}

type Extended<E> = ExtendedMaterial<StandardMaterial, E>;

/// Which material a mesh ended up with.
enum Drawn<E: MaterialExtension> {
    Own(Handle<Extended<E>>),
    Plain(Handle<StandardMaterial>),
}

/// `material` in `store`, under the name all share it by if it has one.
fn laid<M: Asset>(
    store: &mut Assets<M>,
    material: impl FnOnce() -> M,
    shared: Option<Uuid>,
) -> Handle<M> {
    let Some(name) = shared else {
        return store.add(material());
    };
    let handle = Handle::from(name);
    if !store.contains(&handle)
        && let Err(error) = store.insert(&handle, material())
    {
        warn!("what every body shares did not get into the store: {error}");
    }
    handle
}

/// The command that draws a mesh with the material of another, `near`, which has
/// its own by then: a body's far hair with the near one's.
pub(crate) fn share(near: Entity) -> impl FnOnce(EntityWorldMut) + Send + 'static {
    move |mut entity: EntityWorldMut| {
        let (own, plain) = entity.world_scope(|world| {
            (
                world.get::<MeshMaterial3d<BodyMaterial>>(near).cloned(),
                world.get::<MeshMaterial3d<StandardMaterial>>(near).cloned(),
            )
        });
        if let Some(own) = own {
            entity.insert(own);
        } else if let Some(plain) = plain {
            entity.insert(plain);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = include_str!("body_material.wesl");

    #[test]
    fn the_shader_path_is_the_one_embedded_asset_derives() {
        // As the skin's: a mismatch is an error nowhere, and draws nothing.
        let derived = bevy::asset::embedded_path!("body_material.wesl");
        assert_eq!(SHADER, format!("embedded://{}", derived.display()));
    }

    #[test]
    fn the_extension_carries_nothing_to_bind() {
        // As the skin's: every binding would count against WebGL2's sixteen.
        assert_eq!(size_of::<BodyExtension>(), 0);
        assert!(BodyExtension::bindless_slot_count().is_none());
    }

    #[test]
    fn the_plugin_embeds_the_shader_and_registers_the_material() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), crate::AvatarPlugin));
        let path = SHADER
            .strip_prefix("embedded://")
            .expect("an embedded path");
        let served = app
            .world()
            .resource::<EmbeddedAssetRegistry>()
            .remove_asset(std::path::Path::new(path))
            .expect("the plugin embedded no body shader");
        assert_eq!(served.value(), SOURCE.as_bytes());
        assert!(app.world().contains_resource::<Assets<BodyMaterial>>());
    }
}
