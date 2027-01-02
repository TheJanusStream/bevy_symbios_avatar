//! How much of the sky's light gets to a body.
//!
//! An application lights everything by one whole sky, and of what stands between
//! only the sun knows: it throws shadows, the sky does not. Under a roof that
//! makes a body far too bright, more so the darker the application draws the
//! room round it. Only the application knows its roofs, so it says what is left
//! there: a [`BodyDaylight`] on the body's root. Every mesh the body is drawn
//! with then takes the light that comes from all round - the ambient light and
//! the environment's, diffuse and mirrored - by that share. The sun has its
//! shadows, and a lamp lights a body in the dark as it does anywhere.
//!
//! **It travels in the meshes' [`MeshTag`]**, in the top byte: how much is
//! missing, in 255 steps, so that a body nothing is said of has all of it. A tag
//! is a number of the single mesh: bodies that share their materials
//! ([`copy_avatar`](crate::copy_avatar)) still stand in a light of their own,
//! and a change costs no material and no draw. The other three bytes are the
//! application's and stay as they are.

use bevy::mesh::MeshTag;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::prelude::*;

/// On a body's root: the share of the sky's light that gets to where it stands.
///
/// 1, as without it, is the open; 0 is a cellar. See the
/// [module documentation](self).
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct BodyDaylight(pub f32);

impl Default for BodyDaylight {
    fn default() -> Self {
        Self(1.0)
    }
}

/// Where in a mesh's tag it stands.
const SHIFT: u32 = 24;
const STEPS: f32 = 255.0;

impl BodyDaylight {
    /// `tag` with this in its top byte.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a whole number from 0 to 255 by then"
    )]
    fn in_tag(self, tag: u32) -> u32 {
        let missing = (1.0 - self.0.clamp(0.0, 1.0)) * STEPS;
        (tag & !(0xff << SHIFT)) | ((missing.round() as u32) << SHIFT)
    }
}

/// Keeps the meshes of every body that has a [`BodyDaylight`] on it, those that
/// come later - a coat put on as a camera nears - as well.
pub fn light_bodies(
    mut commands: Commands,
    bodies: Query<(&BodyDaylight, &Children)>,
    mut meshes: Query<Option<&mut MeshTag>, (With<Mesh3d>, With<SkinnedMesh>)>,
) {
    for (daylight, children) in &bodies {
        for &child in children {
            let Ok(tag) = meshes.get_mut(child) else {
                continue;
            };
            let Some(mut tag) = tag else {
                let value = daylight.in_tag(0);
                if value != 0 {
                    commands.entity(child).try_insert(MeshTag::new(value));
                }
                continue;
            };
            let value = daylight.in_tag(tag.value);
            if tag.value != value {
                *tag = MeshTag::new(value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_takes_its_light_to_every_mesh_it_has_and_gets() {
        let mut app = App::new();
        app.add_systems(Update, light_bodies);
        let world = app.world_mut();
        let body = world.spawn(BodyDaylight(0.4)).id();
        let drawn = |world: &mut World, tag: Option<u32>| {
            let mesh = world
                .spawn((Mesh3d::default(), SkinnedMesh::default(), ChildOf(body)))
                .id();
            if let Some(tag) = tag {
                world.entity_mut(mesh).insert(MeshTag::new(tag));
            }
            mesh
        };
        let skin = drawn(world, None);
        // The application's own word on a mesh is left to it.
        let hat = drawn(world, Some(0x0012_3456));
        // A joint is a child as well, and no mesh.
        let joint = world.spawn(ChildOf(body)).id();
        app.update();
        let tag = |app: &App, mesh| app.world().get::<MeshTag>(mesh).map(|tag| tag.value);
        assert_eq!(tag(&app, skin), Some(153 << 24));
        assert_eq!(tag(&app, hat), Some(153 << 24 | 0x0012_3456));
        assert_eq!(tag(&app, joint), None);

        let coat = drawn(app.world_mut(), None);
        app.world_mut().entity_mut(body).insert(BodyDaylight(0.0));
        app.update();
        assert_eq!(tag(&app, coat), Some(0xff00_0000));
        assert_eq!(tag(&app, hat), Some(0xff12_3456));

        // In the open again nothing is left of it.
        app.world_mut().entity_mut(body).insert(BodyDaylight(1.0));
        app.update();
        assert_eq!(tag(&app, skin), Some(0));
        assert_eq!(tag(&app, hat), Some(0x0012_3456));
    }

    #[test]
    fn a_body_in_the_open_gets_no_tag_and_a_still_one_no_change() {
        let mut app = App::new();
        app.add_systems(Update, light_bodies);
        let body = app.world_mut().spawn(BodyDaylight::default()).id();
        let skin = app
            .world_mut()
            .spawn((Mesh3d::default(), SkinnedMesh::default(), ChildOf(body)))
            .id();
        app.update();
        assert!(app.world().get::<MeshTag>(skin).is_none());

        // A changed tag has Bevy send the mesh to the graphics card anew.
        app.world_mut().entity_mut(body).insert(BodyDaylight(0.5));
        app.update();
        app.world_mut().clear_trackers();
        app.update();
        let skin = app.world().entity(skin);
        assert!(!skin.get_ref::<MeshTag>().expect("a tag").is_changed());
    }

    /// Every shader of a body reads it, and by the same numbers.
    #[test]
    fn every_shader_of_a_body_takes_its_light() {
        let shaders = [
            ("body", include_str!("body_material.wesl")),
            ("skin", include_str!("skin_material.wesl")),
            ("fur", include_str!("fur_material.wesl")),
        ];
        for (name, source) in shaders {
            for line in [
                "fn daylight(tag: u32) -> f32 {",
                &format!("return 1.0 - f32(tag >> {SHIFT}u) / {STEPS:.1};"),
                "let day = daylight(get_tag(in.instance_index));",
            ] {
                assert!(source.contains(line), "{name} has no `{line}`");
            }
        }
    }
}
