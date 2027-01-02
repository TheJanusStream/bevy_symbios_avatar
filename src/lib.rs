//! Drawing a [`symbios_avatar::Avatar`] in Bevy.
//!
//! The engine builds parametric 3D avatars from atproto records; this crate
//! draws them. Nothing here decides what a body looks like. Every shape,
//! weight, chart and colour comes from [`symbios_avatar::Avatar::build`], and
//! every number that decides how a body *moves* comes from
//! [`symbios_avatar::anim`] — this crate converts, uploads and applies.
//!
//! Where it has to make a choice the engine did not — how a material is
//! parameterised, which colour space a buffer is in — the choice is written
//! down beside it, in [`spawn`] for materials, [`convert`] for buffers and
//! [`skin_material`] for the one shader of its own, because a difference
//! between the two renderers that is really a difference in those choices is
//! exactly the false diagnosis this crate is meant to prevent.
//!
//! # Why it exists
//!
//! This crate is a **second instrument**. The engine ships with a software
//! renderer, and every quality judgement made about a body so far has been made
//! through it. Twice that instrument has produced a false diagnosis on its own:
//! a blink that looked broken because lids and globes were drawn in one colour,
//! and UV seam normals that read as a skinning defect and sent a day's work
//! after the wrong culprit. A defect that appears in one renderer and not the
//! other is a defect in the renderer; one that appears in both is a defect in
//! the body. There is no way to tell those apart with one instrument.
//!
//! It is also the only place the shipping tier is real. The budget the engine is
//! judged against — one to three skinned draws, thirty thousand triangles, a
//! WebGL2 feature set — is a number in a document until something uploads the
//! meshes to a GPU and a frame comes back.
//!
//! # Drawing a body
//!
//! ```no_run
//! use bevy::prelude::*;
//! use bevy_symbios_avatar::{AvatarPlugin, SpawnAvatar};
//! use symbios_avatar::{Archetype, AvatarRecord};
//!
//! App::new()
//!     .add_plugins((DefaultPlugins, AvatarPlugin))
//!     .add_systems(Startup, |mut commands: Commands| {
//!         commands.spawn(SpawnAvatar::from(AvatarRecord::new(
//!             "Someone",
//!             Archetype::default(),
//!         )));
//!     })
//!     .run();
//! ```
//!
//! A [`SpawnAvatar`] becomes a root entity, one entity per joint of the rig
//! hanging off it in the rig's own hierarchy, and one entity per drawn mesh —
//! which is also the shape the draw budget is stated in. Write an [`AvatarPose`]
//! on the root and the joints follow; [`AvatarJoints`] indexes the joint
//! entities, and [`AvatarBody`] keeps the whole built [`symbios_avatar::Avatar`]
//! for anything that wants to ask what it cost. [`spawn`] has the details.
//!
//! Bring your own camera and lights: this crate draws a body and holds no
//! opinion about the scene it stands in.
//!
//! # Moving a body
//!
//! Two ways, and which one is right depends on what is asking.
//!
//! **From its own chassis**, which is what an application wants: a room of
//! avatars, each carried by something different, each doing something
//! different. Put an [`AvatarDriver`] and a [`Drive`] on a body, write the
//! [`Drive`] each frame from whatever moves it, and [`AvatarPlugin`] does the
//! rest — no resource, no GUI, no clip library. [`driver`] has the details.
//! The feet stand on the level floor at the body's root unless the [`Drive`]
//! carries the real ground under them, sampled into a [`GroundPatch`] (#56).
//!
//! ```no_run
//! use bevy::prelude::*;
//! use bevy_symbios_avatar::{AvatarDriver, AvatarPlugin, Drive, SpawnAvatar};
//! use symbios_avatar::{Archetype, AvatarRecord};
//!
//! App::new()
//!     .add_plugins((DefaultPlugins, AvatarPlugin))
//!     .add_systems(Startup, |mut commands: Commands| {
//!         commands.spawn((
//!             SpawnAvatar::from(AvatarRecord::new("Someone", Archetype::default())),
//!             AvatarDriver::seeded(7),
//!             Drive::travelling(Vec3::ZERO, Vec3::Z * 1.4),
//!         ));
//!     })
//!     .run();
//! ```
//!
//! **From one control surface**, which is what a viewer wants: one subject, and
//! the question is always "what is it doing now". [`AnimatorPlugin`] adds an
//! [`Animator`] resource — every switch a walk can be judged through, and no
//! motion of its own. It steers the same [`AvatarDriver`], and what it adds is
//! a ground its sliders tilt under the feet, and the one thing a component
//! cannot hold: the layers a baked clip, a gesture, a gaze and a face ride on.
//!
//! **The two never fight, and the rule is one line: a body carrying a [`Drive`]
//! belongs to whatever writes it.** An application's chassis writes one every
//! frame and [`drive_avatar_bodies`] runs it; the window steers the bodies with
//! a driver and no `Drive`, and adopts any body that has neither. So both
//! plugins can be added at once and each body has exactly one author.
//!
//! ```no_run
//! use bevy::prelude::*;
//! use bevy_symbios_avatar::{Animator, AnimatorPlugin, AvatarPlugin, SpawnAvatar};
//! use symbios_avatar::{Archetype, AvatarRecord};
//!
//! App::new()
//!     .add_plugins((DefaultPlugins, AvatarPlugin, AnimatorPlugin))
//!     .add_systems(
//!         Startup,
//!         |mut commands: Commands, mut animator: ResMut<Animator>| {
//!             animator.walking = true;
//!             commands.spawn(SpawnAvatar::from(AvatarRecord::new(
//!                 "Someone",
//!                 Archetype::default(),
//!             )));
//!         },
//!     )
//!     .run();
//! ```
//!
//! The driving half needs no GUI and is always compiled; only the window that
//! steers it is behind the `editor` feature. [`animator`] has the rest.
//!
//! # Editing a record
//!
//! The `editor` module adds a control for every axis a
//! [`symbios_avatar::AvatarRecord`] can hold, so a body can be watched while an
//! axis moves rather than judged from four fixed angles after the fact. That
//! reads like a contradiction of the viewer's own rule — a body, a light and a
//! camera, nothing else, because every feature that is not a body is another
//! thing that could be blamed for what is on the screen — and it would be, but
//! for two things it owes that rule and pays.
//!
//! It edits the **record and only the record**, so nothing tuned through it is a
//! body no one else can rebuild. And it **never appears in a judgement image**:
//! the panel hides on a key and does not draw at all under the viewer's
//! `--shot`, so what is photographed is the same body, light and camera it
//! always was.
//!
//! # Features
//!
//! - **`editor`** (default) — the record editor's panel and the motion
//!   window, and with them the only dependencies this crate has beyond Bevy and
//!   the engine, `bevy_egui` and `serde_json`. `default-features = false`
//!   removes all three and leaves the drawing and the driving untouched.
//! - **`builtin-clips`** (off) — the engine's baked CC0 clip set, embedded in
//!   the binary, which is what [`Clips::builtin`] returns. Off by default
//!   because the artifact is 200 KiB and a consumer that only draws bodies
//!   should not pay for motion it never plays — least of all a wasm one. A
//!   consumer that fetches `clips.bin` at run time inserts its own [`Clips`]
//!   resource instead.
//!
//! Both windows draw in `bevy_egui`'s `EguiPrimaryContextPass`, so an app that
//! wants them adds `EguiPlugin` alongside these plugins. `examples/viewer.rs` is
//! the worked example of all of it.

// docs.rs builds with `--cfg docsrs` on nightly, which is what puts the
// "available on crate feature `editor`" badges on the gated items. Inert
// everywhere else.
#![cfg_attr(docsrs, feature(doc_cfg))]

pub mod animator;
pub mod body_material;
pub mod convert;
pub mod daylight;
pub mod driver;
#[cfg(feature = "editor")]
pub mod editor;
pub mod fur;
pub mod fur_material;
pub mod ground;
pub mod skin_material;
pub mod spawn;
pub mod strips;
mod tangents;

pub use animator::{
    Animator, AnimatorPlugin, Beat, Clips, Flying, GaitKind, adopt_bodies, floor_tilt,
    ground_normal, steer,
};
pub use body_material::{BodyExtension, BodyMaterial};
pub use convert::{atlas_image, mesh_of, normal_image, orm_image, polymesh_to_bevy};
pub use daylight::{BodyDaylight, light_bodies};
pub use driver::{AvatarDriver, Drive, Drove, drive_avatar_bodies};
#[cfg(feature = "editor")]
pub use editor::{EditedAvatar, RecordEditor, RecordEditorPlugin};
pub use fur::{FurCoat, FurLod, FurStep, FurTier};
pub use fur_material::{FurExtension, FurMaterial};
pub use ground::GroundPatch;
pub use skin_material::{SkinExtension, SkinMaterial};
pub use spawn::{
    AvatarBody, AvatarClosure, AvatarJoints, AvatarPose, BODY_SWITCH, BodyLod, BodyReach, BodyTier,
    HAIR_MARGIN, HAIR_SWITCH, HairLod, HairTier, SpawnAvatar, copy_avatar, spawn_avatar,
};

use bevy::prelude::*;

/// The order a frame does things to a body in.
///
/// Three phases, and the ordering between them is a correctness requirement
/// rather than tidiness. A body can be **destroyed and rebuilt** mid-frame —
/// that is what a re-roll is, and what every step of a slider in the record
/// editor is — and anything that decided what to do with a body before that
/// happened is holding an entity that no longer exists. Queuing a component
/// onto one is not a subtle failure: Bevy panics on applying the command.
///
/// Chained in [`Update`], which puts a command flush between each pair, so a
/// system in a later set never sees a body an earlier set removed.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AvatarSystems {
    /// Bodies come into existence and go out of it.
    Build,
    /// What each body should be doing is decided.
    Animate,
    /// The decision is written onto the entities.
    Apply,
}

/// Builds and draws avatars.
///
/// Everything [`AvatarDrawPlugin`] does, and the system that turns a
/// [`SpawnAvatar`] request into geometry. **Add it after `DefaultPlugins`**, as that
/// one says.
#[derive(Debug, Default, Clone, Copy)]
pub struct AvatarPlugin;

impl Plugin for AvatarPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(AvatarDrawPlugin).add_systems(
            Update,
            spawn::build_requested_avatars.in_set(AvatarSystems::Build),
        );
    }
}

/// Draws avatars somebody else has built, and answers no [`SpawnAvatar`].
///
/// For an application that has its bodies built elsewhere, as a page has them built in
/// a worker, and hands each to [`spawn_avatar`]. Its program is then linked without
/// what only builds: most of the engine, and the figure, the wardrobe and the hide it
/// carries, 2.2 MB that do not pack.
///
/// It declares the [`AvatarSystems`] order every other plugin in this crate hangs
/// off. Bring your own camera and lights: this crate draws a body and holds no
/// opinion about the scene it stands in.
///
/// It also registers [`SkinMaterial`], the skin's material, and [`BodyMaterial`],
/// that of all else a body wears, and embeds their
/// shaders (#64). **Add it after `DefaultPlugins`.** Both need `AssetPlugin`
/// to have been added first, as `DefaultPlugins` and `MinimalPlugins` plus
/// `AssetPlugin` both do; without it the plugin still builds, and bodies draw
/// their skin with a plain `StandardMaterial` as they did before. Drawing the
/// material needs the render app to exist first as well: an app that adds
/// `RenderPlugin` after this plugin gives the skin a material nothing draws
/// (see [`skin_material`]).
///
/// [`FurMaterial`], what an animal's standing fur is drawn with, is registered
/// under the same terms, and [`FurLod`] says how near an animal wears it.
#[derive(Debug, Default, Clone, Copy)]
pub struct AvatarDrawPlugin;

impl Plugin for AvatarDrawPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            Update,
            (
                AvatarSystems::Build,
                AvatarSystems::Animate,
                AvatarSystems::Apply,
            )
                .chain(),
        )
        .add_systems(
            Update,
            (spawn::apply_avatar_poses, spawn::stir_avatars)
                .chain()
                .in_set(AvatarSystems::Apply),
        )
        // Where hair changes tier (#48): one resource for the app, carried onto
        // every tiered body when it changes and onto every body as it arrives.
        .init_resource::<spawn::HairLod>()
        .init_resource::<spawn::BodyLod>()
        .add_systems(
            Update,
            spawn::retune_hair_tiers.in_set(AvatarSystems::Apply),
        )
        // The per-body driver, which is not a plugin of its own: it needs no
        // resource, no GUI and no clip library, so a consumer that draws bodies
        // at all should have it. What opts a body in is carrying a
        // [`Drive`] — see [`driver`].
        .add_systems(
            Update,
            driver::drive_avatar_bodies.in_set(AvatarSystems::Animate),
        );
        // The skin's material and its shader (#64), where the app has an
        // asset server to take them.
        skin_material::register(app);
        // And that of everything else a body wears, the same way.
        body_material::register(app);
        // What a body's place leaves of the sky's light, on all it is drawn with.
        app.add_systems(Update, daylight::light_bodies.after(AvatarSystems::Apply));
        // An animal's standing fur, the same way: its material, how near it is
        // worn, and what puts it on. An app without the material has animals
        // in their painted skin alone, and nothing to do for them.
        fur_material::register(app);
        let furred = resource_exists::<Assets<FurMaterial>>;
        app.init_resource::<fur::FurLod>()
            .add_systems(Startup, fur::lay_hairs.run_if(furred))
            .add_systems(
                Update,
                fur::wear_fur.in_set(AvatarSystems::Apply).run_if(furred),
            );
    }
}
