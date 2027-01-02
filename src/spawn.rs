//! Putting a built body into the world.
//!
//! An avatar becomes a small entity tree: a root, one entity per joint of the
//! rig hanging off it in the rig's own hierarchy, and one entity per drawn mesh
//! carrying a [`SkinnedMesh`] that points at every joint. That is the shape
//! Bevy's skinning wants, and it is also the shape the budget is stated in —
//! one draw per merged mesh.
//!
//! Two things about it are worth stating, because both are easy to get subtly
//! wrong and neither fails loudly.
//!
//! **A joint's transform is local, and the engine's [`Pose`] is too.** A
//! joint's rest offset is its position minus its parent's, its rotation comes
//! straight from `Pose::rotations`, and Bevy composes the hierarchy. That is
//! exactly what [`Pose::forward`] does, so the two agree by construction rather
//! than by a conversion someone has to keep in step.
//!
//! **The mesh entity's own transform is ignored.** Bevy replaces a skinned
//! mesh's model matrix with the skin matrix, so moving an avatar means moving
//! the joints — which is what happens anyway, since the joints hang off the
//! root. Setting a transform on the mesh entity and wondering why nothing moved
//! is the trap here.
//!
//! **A body's hair can have two tiers, and only one draws at a time** (#48).
//! Asked for with [`AvatarConfig::far_hair`], the engine builds a far tier beside
//! the near hair and hands it back outside [`Avatar::meshes`]. On a person it is
//! the same hair in fewer and simpler locks. An animal has none: a mane is drawn
//! as it is at every distance, and feathers are part of a bird's skin. Where there
//! is one, it becomes one more entity here, with the near hair's own material and
//! skin, and the two carry a [`VisibilityRange`] each so the camera's distance
//! picks which one draws: see [`HairLod`]. A body built without a far tier draws its hair at every distance,
//! exactly as before.
//!
//! **An animal with a pelt stands in its painted skin**, and what comes near a
//! camera is dressed in layers of standing fur besides: see [`crate::fur`]. A
//! bird has no pelt and no fur. Its feathers are sheets in the one mesh with its
//! body, painted on the skin's sheet, so the skin's own material draws them, and
//! on a bird it draws both sides: a covert is woven from above alone, and where a
//! wing opens it is seen from below. A bat's or a glider's wing is a sheet of
//! its own, drawn from both sides like everything a body wears. What has scales
//! has no pelt either: scales, crests, gills and feelers are in its skin, each of
//! them closed, so it is drawn from outside alone. A dragon's leather wings are
//! worn.

use std::sync::Arc;

use bevy::asset::uuid::Uuid;
use bevy::asset::uuid_handle;
use bevy::camera::visibility::VisibilityRange;
use bevy::light::NotShadowCaster;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use symbios_avatar::{Avatar, AvatarConfig, AvatarRecord, MeshKind, Pose, Stirring};

use crate::convert::{
    atlas_image, cloth_images, glow_image, mesh_of, normal_image, orm_image, strand_mask_image,
};
use crate::{BodyExtension, BodyMaterial, SkinExtension, body_material, fur};

/// A request to build and draw a body.
///
/// Spawn one of these and [`crate::AvatarPlugin`] replaces it with the body it
/// describes. Building is not cheap — it meshes, subdivides, binds, unwraps and
/// paints — so it happens once, in a system, rather than being asked for every
/// frame.
#[derive(Component, Clone, Debug)]
pub struct SpawnAvatar {
    /// The body to build.
    pub record: AvatarRecord,
    /// How to build it.
    ///
    /// [`From<AvatarRecord>`] asks for the engine's defaults plus the far hair
    /// tier ([`AvatarConfig::far_hair`]), which [`spawn_avatar`] draws beyond
    /// [`HairLod::switch`]. A config built by hand gets a far tier only if it
    /// asks for one.
    pub config: AvatarConfig,
    /// How shut the eyes start, `0` open and `1` closed.
    ///
    /// Recorded onto the root as [`AvatarClosure`]. It does not move geometry:
    /// a blink is a pose — the four lids are joints — so
    /// shutting the eyes means writing an [`AvatarPose`] — which is what
    /// [`crate::AnimatorPlugin`] does with its own closure control.
    pub closure: f32,
}

impl From<AvatarRecord> for SpawnAvatar {
    fn from(record: AvatarRecord) -> Self {
        Self {
            record,
            config: AvatarConfig {
                far_hair: true,
                ..AvatarConfig::default()
            },
            closure: 0.0,
        }
    }
}

/// Which of a body's two hair tiers an entity draws (#48).
///
/// On both hair entities of a body that was built with a far tier, and on
/// nothing else: a body without one has a single hair entity, no tier and no
/// [`VisibilityRange`], and draws its hair at every distance.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HairTier {
    /// The engine's own hair, up to [`HairLod::switch`].
    Near,
    /// [`Avatar::far_hair`], from [`HairLod::switch`] out.
    Far,
}

/// Where every body's hair changes tier (#48).
///
/// **The distance is the camera's from the body's root**, not from its head:
/// Bevy measures a [`VisibilityRange`] from the entity's origin, and a skinned
/// mesh's entity sits at the root. Both tiers measure from the same point, which
/// is what keeps them from drawing together or leaving a gap.
///
/// **One value for the app, read at spawn and kept current by
/// [`crate::AvatarPlugin`].** Change the resource and every tiered body in the
/// world takes the new ranges on the next frame; a body spawned without the
/// plugin keeps the defaults it was spawned with. Bevy stores one entry per
/// distinct range and every body's tiers share the same two, so a crowd costs
/// two entries - which matters on WebGL2, where the table is a fixed uniform of
/// 64.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct HairLod {
    /// The camera distance, in metres from a body's root, at which the far
    /// tier takes over.
    ///
    /// 12 m by default, where the engine judged its far tier (#350) - on a
    /// 1080-line, 60-degree camera, about 78 pixels a metre there. A lens with
    /// more pixels a metre shows the far tier larger at the same distance, and
    /// wants a longer switch to show it at the size it was judged at.
    pub switch: f32,
    /// How wide a band, centred on [`Self::switch`], the tiers crossfade over.
    ///
    /// `0` switches in one frame. Anything wider dithers one tier out as the
    /// other dithers in, and draws BOTH for as long as the camera is inside the
    /// band: one draw more a body, and a checker of skin wherever the near
    /// hair covers something the far tier does not.
    ///
    /// **Keep it 0 on WebGL2.** In Bevy 0.19.1 the dither shader a non-zero
    /// margin switches on reads the range table as a 64-entry uniform there,
    /// while the bind group layout declares room for one entry, so the mesh
    /// pipeline fails validation and the app quits on the first frame a band
    /// is drawn - measured in Chromium with this crate (#48). A zero margin
    /// is abrupt and never compiles that shader.
    pub margin: f32,
}

impl Default for HairLod {
    fn default() -> Self {
        Self {
            switch: HAIR_SWITCH,
            margin: HAIR_MARGIN,
        }
    }
}

/// [`HairLod::switch`]'s default, in metres.
pub const HAIR_SWITCH: f32 = 12.0;

/// [`HairLod::margin`]'s default, in metres.
pub const HAIR_MARGIN: f32 = 0.0;

impl HairLod {
    /// The range a tier draws over.
    ///
    /// A zero margin gives Bevy's abrupt ranges, which need no dither in the
    /// shader. A band does, and then the near tier's own start is not `0..0`:
    /// the shader divides by the width of the margin the camera is in, and a
    /// zero width there is an infinity cast to an integer, which a GPU is free
    /// to get wrong.
    #[must_use]
    pub fn range(&self, tier: HairTier) -> VisibilityRange {
        let switch = self.switch.max(0.0);
        let half = (self.margin.max(0.0) / 2.0).min(switch);
        let band = (switch - half)..(switch + half);
        let abrupt = half == 0.0;
        match tier {
            HairTier::Near => VisibilityRange {
                start_margin: if abrupt { 0.0..0.0 } else { -1.0..0.0 },
                end_margin: band,
                use_aabb: false,
            },
            HairTier::Far => VisibilityRange {
                start_margin: band,
                end_margin: f32::MAX..f32::MAX,
                use_aabb: false,
            },
        }
    }
}

/// Which of the two ways to draw a body an entity belongs to: from near by, with
/// everything on it, or from far away.
///
/// On every mesh of a body that was built with a light one
/// ([`symbios_avatar::AvatarConfig::far_body`]), and on nothing else: a body
/// without one is drawn as it is at every distance.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BodyTier {
    /// The body as the engine built it, up to [`BodyLod::switch`].
    Near,
    /// [`Avatar::far_body`], from [`BodyLod::switch`] out: one draw, and of one
    /// material that all of them share.
    Far,
}

/// Where a body that has a light one beside it changes to that.
///
/// One value for the app, read and kept current as [`HairLod`] is. Always from one
/// frame to the next: see [`HairLod::margin`] for what a band would cost.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct BodyLod {
    /// The camera's distance from the body's root, in metres. No nearer than
    /// [`FurLod`](crate::FurLod)'s last step ends, or an animal's fur stands on
    /// its light body.
    pub switch: f32,
}

impl Default for BodyLod {
    fn default() -> Self {
        Self {
            switch: BODY_SWITCH,
        }
    }
}

/// [`BodyLod::switch`]'s default, in metres.
pub const BODY_SWITCH: f32 = 20.0;

/// On the root of a body that is larger or smaller than a person: how many times as far
/// off as [`BodyLod::switch`] it changes to its light mesh. A giraffe is still a sight
/// where a hen is a speck.
///
/// Read when the body is drawn and whenever it changes; a body without one changes
/// where the app says. Fur keeps the bound [`BodyLod::switch`] has: with less than one
/// on a body with a pelt, that stands on the light mesh.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct BodyReach(pub f32);

/// The range an entity of a body is drawn over, by its hair's tier and its body's.
fn range_of(
    (hair, hairs): (Option<HairTier>, &HairLod),
    (body, bodies): (Option<BodyTier>, &BodyLod),
) -> VisibilityRange {
    let mut range = hair.map_or(
        VisibilityRange {
            start_margin: 0.0..0.0,
            end_margin: f32::MAX..f32::MAX,
            use_aabb: false,
        },
        |tier| hairs.range(tier),
    );
    let switch = bodies.switch.max(0.0);
    match body {
        None => {}
        Some(BodyTier::Near) => {
            let clip = |end: &mut std::ops::Range<f32>| {
                *end = end.start.min(switch)..end.end.min(switch);
            };
            clip(&mut range.start_margin);
            clip(&mut range.end_margin);
        }
        Some(BodyTier::Far) => range.start_margin = switch..switch,
    }
    range
}

/// A body that has been built and drawn, on the root of its entity tree.
///
/// The whole [`Avatar`] is kept, not just its geometry. This crate exists to be
/// compared against another renderer, and every comparison worth making — what
/// it costs, where its head is, how thick its arm came out — is a question for
/// the engine's own types rather than for a pile of Bevy handles.
/// Not `Debug`: an [`Avatar`] owns several megabytes of texture and the engine
/// withholds `Debug` on purpose.
///
/// Shared, because a herd is one body many times over ([`copy_avatar`]): what each
/// of it has of its own are its joints and its pose.
#[derive(Component, Clone)]
pub struct AvatarBody {
    /// The built body.
    pub avatar: Arc<Avatar>,
}

/// The joint entities of a body, in the rig's own order.
///
/// Indexable by joint, which is what every part of the engine that talks about
/// joints uses.
#[derive(Component, Debug, Default, Clone)]
pub struct AvatarJoints(pub Vec<Entity>);

/// The pose a body is holding.
///
/// Write a new one and the joints follow. Absent, the body stands in its rest
/// pose and nothing is written every frame.
#[derive(Component, Debug, Clone)]
pub struct AvatarPose(pub Pose);

/// How shut a body's eyes are, `0` open and `1` shut.
///
/// The record of what the lids are holding, and nothing more: the animator
/// writes it beside every pose it applies, so anything that wants to ask can.
/// It drives no geometry. A blink is a pose — the four
/// lids have joints, their shells are part of the skin's own draw, and
/// `Eyes::blink` writes the four rotations onto whatever pose the body is
/// already holding — so shutting the eyes means writing an [`AvatarPose`],
/// not this.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct AvatarClosure(pub f32);

/// Builds every body that has been asked for.
///
/// Runs in `Update` rather than at startup so a body can be asked for at any
/// time, which is what a viewer that re-rolls a seed needs.
pub fn build_requested_avatars(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut bindposes: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    requests: Query<(Entity, &SpawnAvatar)>,
) {
    for (entity, request) in &requests {
        commands.entity(entity).remove::<SpawnAvatar>();
        let Some(avatar) = Avatar::build_with(&request.record, &request.config) else {
            // A record that describes no body is a record, not a crash. The
            // engine returns None for exactly one reason — limbs that overlap
            // at a joint — and a viewer should say so rather than fall over.
            warn!("a record described a body that could not be built");
            continue;
        };
        spawn_avatar(
            &mut commands,
            entity,
            avatar,
            request.closure,
            &mut meshes,
            &mut images,
            &mut bindposes,
        );
    }
}

/// Draws a built body under `root`.
///
/// Separate from the system so a caller that already has an [`Avatar`] — one
/// built off the main thread, or one being compared against another — does not
/// have to go back through a record to draw it.
///
/// **The skin is drawn with a [`SkinMaterial`](crate::SkinMaterial) where the
/// world holds its store** (#64), everything else with a [`BodyMaterial`] where
/// it holds that one's - [`crate::AvatarPlugin`] registers both - and with a
/// plain [`StandardMaterial`] added to the world's store where it does not.
/// Only the world can say which, so a mesh's material goes in through a command
/// queued right behind the mesh (see [`crate::body_material`]); it lands in the
/// same command flush.
#[expect(
    clippy::too_many_lines,
    reason = "one mesh after another; splitting them would only hide them"
)]
pub fn spawn_avatar(
    commands: &mut Commands,
    root: Entity,
    avatar: Avatar,
    closure: f32,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    bindposes: &mut Assets<SkinnedMeshInverseBindposes>,
) {
    // Everything below hangs off `root`, and Bevy propagates both transforms
    // and visibility down a hierarchy — so a root that carries neither leaves
    // every mesh and joint under it warning about an inconsistent parent, and
    // the body does not draw. `if_new`, because a caller who placed the body
    // somewhere meant it.
    commands
        .entity(root)
        .insert_if_new((Transform::default(), Visibility::default()));

    let joints = spawn_joints(commands, root, &avatar);

    // The rest pose is the bind pose: every joint unrotated at the position the
    // rig was built with, so undoing it is a translation and nothing more.
    let inverse = bindposes.add(SkinnedMeshInverseBindposes::from(
        avatar
            .rig
            .joints
            .iter()
            .map(|joint| Mat4::from_translation(-joint.position))
            .collect::<Vec<_>>(),
    ));

    // An animal's painted hair and a bird's barbs are as fine as the sheet's
    // texels, so theirs comes in smaller sizes too, which go up as a cloth's do.
    // A person's skin comes in the one size.
    let [albedo, normal, orm] = if avatar.skin.mip_level_count > 1 {
        cloth_images(&avatar.skin)
    } else {
        let map = &avatar.skin;
        [atlas_image(map), normal_image(map), orm_image(map)]
    };
    let atlas = AtlasMaps {
        albedo: images.add(albedo),
        normal: images.add(normal),
        orm: images.add(orm),
        glow: glow_image(&avatar.skin).map(|glow| images.add(glow)),
    };
    // The cloth's own atlas, when the outfit wears a texture (#50): laid out
    // like the skin's, with its mip chain, and bound to the cloth's material
    // the way the skin atlas is bound to the skin's. An outfit in plain
    // colours paints none and draws from its vertex colours as it always did.
    let cloth = avatar.cloth.as_ref().map(|map| {
        let [albedo, normal, orm] = cloth_images(map).map(|image| images.add(image));
        AtlasMaps {
            albedo,
            normal,
            orm,
            glow: None,
        }
    });
    // What horns, wings and machines are made of (#68): a sheet of flat
    // swatches their texture coordinates point into. No colour and no relief
    // on it, so only its finish and its light are uploaded.
    let finish = avatar.finish.as_ref().map(|sheet| FinishMaps {
        orm: images.add(orm_image(sheet)),
        glow: glow_image(sheet).map(|glow| images.add(glow)),
    });
    // Uploaded by the first body with hair, and every body after it samples that
    // one. A bird has none and uploads nothing.
    let haired = avatar
        .meshes
        .iter()
        .any(|drawn| drawn.kind == MeshKind::Hair);
    if haired && !images.contains(&STRANDS) {
        let image = strand_mask_image(avatar.strand_mask());
        if let Err(error) = images.insert(&STRANDS, image) {
            warn!("the picture of single hairs did not upload, so hair draws without it: {error}");
        }
    }
    // The body's own meshes, then the eyes, rather than the one list
    // `Avatar::drawn` hands over. Kept as two lists because the globes are
    // built per call rather than merged, not because either half is going to be
    // handed back new geometry: since symbios-avatar#118 a blink is a pose.
    let eyes = avatar.eyes_at(closure);
    let skin = SkinnedMesh {
        inverse_bindposes: inverse,
        joints: joints.clone(),
    };
    let (lod, bodies) = (HairLod::default(), BodyLod::default());
    // Whether it has a light body to change to, and so every mesh an end.
    let body = avatar.far_body.is_some().then_some(BodyTier::Near);
    // Wings and no pelt: a bird, whose feathers are part of its skin.
    let feathered = avatar.rig.wings.is_some() && avatar.pelt.is_none();
    let mut hair = None;
    for drawn in avatar.meshes.iter().chain(&eyes) {
        let mut base = material_for(drawn.kind, &atlas, cloth.as_ref(), finish.as_ref());
        if drawn.kind == MeshKind::Skin {
            // A closed body is drawn from outside alone. A bird's is closed too,
            // but the feathers on it are sheets, and the small ones have no
            // underside of their own: with their backs dropped, an owl that beats
            // its wings has holes along the front of them, a tenth of what is
            // seen of it from behind.
            if feathered {
                base.double_sided = true;
                base.cull_mode = None;
            }
            // The skin's material is the world's to choose (#64): see above.
            let mut own = mesh_of(drawn);
            if let Some(pelt) = &avatar.pelt {
                fur::shade_locks(&mut own, pelt);
            }
            let mesh = commands
                .spawn((
                    Mesh3d(meshes.add(own)),
                    Transform::default(),
                    skin.clone(),
                    ChildOf(root),
                ))
                .id();
            // A warning rather than Bevy's default handler if the mesh is
            // gone by the time it runs, which only a hook or an observer
            // despawning it inside the same flush could make happen.
            commands.entity(mesh).queue_handled(
                body_material::install::<SkinExtension>(base, None),
                bevy::ecs::error::warn,
            );
            if let Some(near) = body {
                commands
                    .entity(mesh)
                    .insert((near, range_of((None, &lod), (Some(near), &bodies))));
            }
            continue;
        }
        let mesh = commands
            .spawn((
                Mesh3d(meshes.add(mesh_of(drawn))),
                // Ignored for a skinned mesh — see the module note — but a mesh
                // entity still needs one to have a place in the hierarchy.
                Transform::default(),
                skin.clone(),
                ChildOf(root),
            ))
            .id();
        commands.entity(mesh).queue_handled(
            body_material::install::<BodyExtension>(base, None),
            bevy::ecs::error::warn,
        );
        if drawn.kind == MeshKind::Hair {
            hair = Some(mesh);
        }
        if let Some(near) = body {
            commands
                .entity(mesh)
                .insert((near, range_of((None, &lod), (Some(near), &bodies))));
        }
        // Light goes through a veil, and Bevy's shadow pass would draw a
        // blended mesh's shadow as black as a wall's.
        if drawn.kind == MeshKind::Veil {
            commands.entity(mesh).insert(NotShadowCaster);
        }
    }
    // The fur that stands on an animal's skin. No layer of it is made here:
    // [`fur::wear_fur`] does that when a camera comes near.
    if avatar.pelt.is_some() {
        commands.entity(root).queue_handled(
            fur::dress(atlas.albedo.clone(), skin.clone()),
            bevy::ecs::error::warn,
        );
    }
    // The far tier (#48): one entity more, drawn with the near hair's own
    // material - the far solid takes the strand mask's solid row, so the cut
    // keeps it whole - and the same skin, so it poses with the body. Spawned
    // after every other mesh, so the body's own meshes keep their order.
    if let (Some(far), Some(near)) = (&avatar.far_hair, hair) {
        let over = |tier| range_of((Some(tier), &lod), (body, &bodies));
        commands
            .entity(near)
            .insert((HairTier::Near, over(HairTier::Near)));
        let mut far = commands.spawn((
            Mesh3d(meshes.add(mesh_of(far))),
            Transform::default(),
            skin.clone(),
            HairTier::Far,
            over(HairTier::Far),
            ChildOf(root),
        ));
        far.queue_handled(body_material::share(near), bevy::ecs::error::warn);
        if let Some(body) = body {
            far.insert(body);
        }
    }
    // And all of it in one light mesh, from farther off still.
    if let Some(far) = &avatar.far_body {
        let base = StandardMaterial {
            base_color_texture: None,
            perceptual_roughness: FAR_ROUGHNESS,
            ..material_for(MeshKind::Hair, &atlas, None, None)
        };
        commands
            .spawn((
                Mesh3d(meshes.add(mesh_of(far))),
                Transform::default(),
                skin,
                BodyTier::Far,
                range_of((None, &lod), (Some(BodyTier::Far), &bodies)),
                ChildOf(root),
            ))
            .queue_handled(
                body_material::install::<BodyExtension>(base, Some(FAR)),
                bevy::ecs::error::warn,
            );
    }
    commands.entity(root).insert(AvatarClosure(closure));

    commands.entity(root).insert((
        AvatarJoints(joints),
        AvatarBody {
            avatar: Arc::new(avatar),
        },
    ));
}

/// Draws the body that stands under `from` once more, under `onto`: a herd is a few
/// bodies built and many drawn.
///
/// The copy has joints of its own, at rest, and so moves by itself; its meshes, its
/// materials and the [`AvatarBody`] are the first one's, and stay when that goes.
/// Nothing happens where `from` has no body, or either is gone. `onto` is to be an
/// entity that carries none yet.
pub fn copy_avatar(commands: &mut Commands, from: Entity, onto: Entity) {
    commands.queue(move |world: &mut World| draw_copy(world, from, onto));
}

/// What of a drawn mesh its copy takes over.
type Drawn = (
    &'static ChildOf,
    &'static Mesh3d,
    &'static SkinnedMesh,
    Option<&'static MeshMaterial3d<StandardMaterial>>,
    Option<&'static MeshMaterial3d<crate::SkinMaterial>>,
    Option<&'static MeshMaterial3d<BodyMaterial>>,
    Option<&'static HairTier>,
    Option<&'static BodyTier>,
    Option<&'static VisibilityRange>,
    Has<NotShadowCaster>,
);

fn draw_copy(world: &mut World, from: Entity, onto: Entity) {
    let Some(body) = world.get::<AvatarBody>(from).cloned() else {
        return;
    };
    if world.get_entity(onto).is_err() {
        return;
    }
    let closure = world.get::<AvatarClosure>(from).copied();
    let coat = world.get::<fur::FurCoat>(from).cloned();
    // Looked up among the root's own children: of a crowd each body is asked once.
    let children: Vec<Entity> = world
        .get::<Children>(from)
        .map(|children| children.iter().collect())
        .unwrap_or_default();
    let mut drawn = world.query_filtered::<Drawn, Without<fur::FurTier>>();
    let parts: Vec<_> = children
        .into_iter()
        .filter_map(|child| drawn.get(world, child).ok())
        .map(
            |(_, mesh, skin, plain, own, other, hair, tier, range, dark)| {
                (
                    mesh.clone(),
                    skin.inverse_bindposes.clone(),
                    (plain.cloned(), own.cloned(), other.cloned()),
                    (hair.copied(), tier.copied(), range.cloned()),
                    dark,
                )
            },
        )
        .collect();

    let mut commands = world.commands();
    commands
        .entity(onto)
        .insert_if_new((Transform::default(), Visibility::default()));
    let joints = spawn_joints(&mut commands, onto, &body.avatar);
    let mut coated = coat;
    for (mesh, inverse_bindposes, (plain, own, other), (hair, tier, range), dark) in parts {
        let skin = SkinnedMesh {
            inverse_bindposes,
            joints: joints.clone(),
        };
        if let Some(coat) = coated.take() {
            commands.entity(onto).insert(coat.on(skin.clone()));
        }
        let mut part = commands.spawn((mesh, Transform::default(), skin, ChildOf(onto)));
        if let Some(plain) = plain {
            part.insert(plain);
        }
        if let Some(own) = own {
            part.insert(own);
        }
        if let Some(other) = other {
            part.insert(other);
        }
        if let Some(hair) = hair {
            part.insert(hair);
        }
        if let Some(tier) = tier {
            part.insert(tier);
        }
        if let Some(range) = range {
            part.insert(range);
        }
        if dark {
            part.insert(NotShadowCaster);
        }
    }
    commands.entity(onto).insert((
        AvatarJoints(joints),
        body,
        closure.unwrap_or(AvatarClosure(0.0)),
    ));
    world.flush();
}

/// Spawns one entity per joint, in the rig's hierarchy, at the rest pose.
fn spawn_joints(commands: &mut Commands, root: Entity, avatar: &Avatar) -> Vec<Entity> {
    let mut entities: Vec<Entity> = Vec::with_capacity(avatar.rig.len());
    for joint in &avatar.rig.joints {
        // A joint's transform is its offset from its parent, which is what
        // makes Bevy's composition agree with Pose::forward.
        let parent = joint.parent.map_or(root, |parent| entities[parent]);
        let offset = joint.parent.map_or(joint.position, |at| {
            joint.position - avatar.rig.joints[at].position
        });
        entities.push(
            commands
                .spawn((Transform::from_translation(offset), ChildOf(parent)))
                .id(),
        );
    }
    entities
}

/// An entity of a body that is drawn over a range, the body it hangs on and the range.
type Tiered = (
    Option<Ref<'static, HairTier>>,
    Option<Ref<'static, BodyTier>>,
    &'static ChildOf,
    &'static mut VisibilityRange,
);
type IsTiered = Or<(With<HairTier>, With<BodyTier>)>;

/// Keeps every tiered entity on the app's [`HairLod`] and [`BodyLod`].
///
/// Only writes a range that differs: every write marks the component changed,
/// and one changed range makes Bevy rebuild its whole table of them that frame.
pub fn retune_hair_tiers(
    lod: Res<HairLod>,
    bodies: Res<BodyLod>,
    reaches: Query<Ref<BodyReach>>,
    mut tiers: Query<Tiered, IsTiered>,
) {
    let fresh = lod.is_changed() || bodies.is_changed();
    for (hair, body, child_of, mut range) in &mut tiers {
        let added =
            hair.as_ref().is_some_and(Ref::is_added) || body.as_ref().is_some_and(Ref::is_added);
        let reach = reaches.get(child_of.parent()).ok();
        if !fresh && !added && !reach.as_ref().is_some_and(Ref::is_changed) {
            continue;
        }
        let bodies = BodyLod {
            switch: bodies.switch * reach.map_or(1.0, |reach| reach.0.max(0.0)),
        };
        let wanted = range_of(
            (hair.map(|tier| *tier), &lod),
            (body.map(|tier| *tier), &bodies),
        );
        if *range != wanted {
            *range = wanted;
        }
    }
}

/// Writes a body's pose onto its joints.
///
/// Only when the pose changed. A rig is a few dozen entities and writing them
/// every frame would work; not writing them is how a viewer stays honest about
/// what a still body costs.
pub fn apply_avatar_poses(
    bodies: Query<(&AvatarPose, &AvatarJoints, &AvatarBody), Changed<AvatarPose>>,
    mut transforms: Query<&mut Transform>,
) {
    for (pose, joints, body) in &bodies {
        let rig = &body.avatar.rig;
        for (index, &entity) in joints.0.iter().enumerate() {
            let Ok(mut transform) = transforms.get_mut(entity) else {
                continue;
            };
            let joint = rig.joints[index];
            let rest = joint.parent.map_or(joint.position, |at| {
                joint.position - rig.joints[at].position
            });
            transform.translation = match joint.parent {
                Some(_) => rest,
                // The root carries the pose's own offset, exactly as
                // Pose::forward applies it.
                None => rest + pose.0.translation,
            };
            transform.rotation = pose.0.rotations.get(index).copied().unwrap_or_default();
        }
    }
}

/// What [`stir_avatars`] reads of a body: the pose it was given, if any.
type Undriven = (
    Option<Ref<'static, AvatarPose>>,
    &'static AvatarJoints,
    &'static AvatarBody,
);

/// Turns what moves by itself (#68), a tail's sway, an antenna's quiver, a
/// ring of stones going round a head, and hangs the skirt or the cloak a body
/// wears and its long hair as its pose has them.
///
/// **For a body nobody drives, and nobody has to ask for it.** A body with an
/// [`AvatarDriver`](crate::AvatarDriver) has this from the engine's own driver,
/// wings that beat in a jump and tails that arrive late with it. One that holds
/// a pose somebody wrote - a portrait, a figure on a stand - has these joints
/// turned here, after [`apply_avatar_poses`] has written all the others. The
/// engine's rig lists them ([`symbios_avatar::rig::Rig::moving`],
/// [`symbios_avatar::rig::Rig::draped`]). A body that wears nothing of the kind
/// costs three length checks, and cloth and hair are hung anew only when the pose
/// changed.
pub fn stir_avatars(
    time: Res<Time>,
    bodies: Query<Undriven, Without<crate::AvatarDriver>>,
    mut transforms: Query<&mut Transform>,
) {
    for (posed, joints, body) in &bodies {
        let rig = &body.avatar.rig;
        let changed = posed.as_ref().is_some_and(DetectChanges::is_changed);
        let hangs = !(rig.drapes.is_empty() && rig.tresses.is_empty());
        if rig.moving.is_empty() && !(hangs && changed) {
            continue;
        }
        let mut pose = posed.map_or_else(|| Pose::rest(rig), |posed| posed.0.clone());
        rig.stir(&mut pose, &Stirring::at(time.elapsed_secs_wrapped()));
        let moving = rig.moving.iter().map(|moving| moving.joint);
        for index in moving.chain(rig.draped()) {
            // A pose written for the body that stood here before may be shorter.
            let (Some(&joint), Some(&turn)) = (joints.0.get(index), pose.rotations.get(index))
            else {
                continue;
            };
            if let Ok(mut transform) = transforms.get_mut(joint) {
                transform.rotation = turn;
            }
        }
    }
}

/// The engine's image of single hairs, which every hair material samples (#47,
/// #68): a person's hair, an animal's mane and the brush of its tail.
///
/// **A fixed handle, filled by the first body with hair.** The engine paints one
/// for every avatar a process builds, and uploading it per body would put the
/// same picture on the GPU again for every body in a scene.
const STRANDS: Handle<Image> = uuid_handle!("b1f6d0a7-2c95-4e13-8a40-3d7e92c5f168");

/// Skin's reflectance: an F0 of 2.8%, against the 4% of Bevy's default 0.5
/// (#64).
///
/// **Filament's value for skin.** Filament's PBR document gives skin an F0
/// of 2.8%, and its reflectance parameter maps to F0 the way Bevy's does,
/// `0.16 * reflectance^2` (`bevy_pbr` `render/pbr_functions.wesl` 277-280), so
/// 2.8% is 0.42 here. It is the figure the skin texturing research settled
/// on (claude-hub `reports/Baked light in humanoid avatar textures.md`, its
/// channel plan), adopted by the owner for engine milestone #24, step 5.
/// Bevy's default is a generic dielectric's 4%, 1.4 times the highlight.
///
/// **Not lower, because of where Bevy draws a line.** Under an F0 of 2% Bevy
/// treats the reflectance as pre-baked specular occlusion and lowers the
/// Fresnel term's grazing value with it (`render/pbr_lighting.wesl`
/// 319-323), which is how the hair's 0.25 in `material_for` quiets a lock's
/// edge. 0.42 keeps skin's own grazing sheen whole, and leaves the cavities
/// to the skin material's occlusion, which takes F0 below that line only
/// where the engine baked a texel more than about 28% occluded
/// ([`crate::skin_material`]). Uniform until a specular map fits WebGL2's
/// texture budget.
const SKIN_REFLECTANCE: f32 = 0.42;

/// The name of what every light body is drawn with ([`BodyTier::Far`]): one material
/// for all, so that a crowd of them is as few draws as Bevy can make of it.
const FAR: Uuid = Uuid::from_u128(0x6e0d3c52_9a47_4b1e_9f63_c81a52d07e94);

/// How rough that is: between cloth and a coat, which is what most of a body is.
const FAR_ROUGHNESS: f32 = 0.8;

/// How bright a full glow is, in the units Bevy adds to a lit pixel: a little
/// over white, so that it blooms where a camera blooms and still shows its
/// colour where none does (#68).
const GLOW: f32 = 2.0;

/// The textures one painted atlas uploads as: the skin's, and the cloth's when
/// an outfit wears a texture.
struct AtlasMaps {
    albedo: Handle<Image>,
    normal: Handle<Image>,
    orm: Handle<Image>,
    /// What shines by itself, on a skin that carries runes or embers.
    glow: Option<Handle<Image>>,
}

/// What a body's horns, wings and machines are made of
/// ([`Avatar::finish`](symbios_avatar::Avatar)).
struct FinishMaps {
    orm: Handle<Image>,
    glow: Option<Handle<Image>>,
}

/// How each kind of mesh is shaded.
///
/// Deliberately plain. The point of this crate is to see what the engine built,
/// and a material with opinions of its own is a second variable in every
/// comparison. Skin takes the painted atlas; everything else carries its colour
/// on its vertices, which is what lets a head of hair be one draw and still
/// have a shade per lock.
///
/// **What this returns for skin is the base of the skin's material**, not
/// necessarily the material it is drawn with (#64): [`spawn_avatar`] wraps it
/// in a [`SkinMaterial`](crate::SkinMaterial) where the app registered one,
/// which adds specular occlusion from the very occlusion texture bound here.
/// Every field below holds on both paths.
///
/// **Hair is drawn from both sides, and that is the engine's contract rather
/// than an opinion here** (#46). A lock is open where it is rooted and at some
/// of its ends, on a person's head and in a mane alike, and the engine's own
/// software renderer is two-sided by construction. Culled, a lock seen from
/// inside simply was not there: the inside of a hanging curtain, the far side
/// of the locks beside a face, the back of a beard's rim.
///
/// **And nothing asks for anisotropy**, though hair carries tangents and a
/// highlight along the strands is what anisotropy is for. Bevy 0.19 and 0.20 build the
/// anisotropy frame only under its `pbr_anisotropy_texture` feature. Without
/// it, a non-zero strength still switches the anisotropic lighting on, through
/// a zero tangent, and a head of hair renders blown-out white; with it, every
/// `StandardMaterial` in the consuming app binds one more texture, which is one
/// past WebGL2's sixteen for an app whose own materials already sit at the
/// ceiling.
///
/// **Hair is drawn through the engine's image of single hairs** (#47, #68),
/// light and dark along the lock, over the colour on its vertices. The image is
/// opaque and so is the material: a lock is as wide as its mesh, and nothing is
/// cut out of it.
///
/// **What a person wears that no body grows is drawn from both sides too**
/// (#68): a feather, a membrane and a petal are one sheet each. Its finish
/// comes off a sheet of swatches, and a [`MeshKind::Veil`] of it is blended,
/// so what stands behind a fairy's wing shows through it.
fn material_for(
    kind: MeshKind,
    atlas: &AtlasMaps,
    cloth: Option<&AtlasMaps>,
    finish: Option<&FinishMaps>,
) -> StandardMaterial {
    // Bevy's own values for everything decided here for one kind and not for
    // the others, and for everything not decided here at all.
    let plain = StandardMaterial::default();
    // The maps a kind is painted from, if it is painted at all: the skin from
    // its atlas, and the cloth from its own when the outfit wears a texture
    // (#50). Everything else carries its colour on its vertices.
    let maps = match kind {
        MeshKind::Skin => Some(atlas),
        MeshKind::Cloth => cloth,
        MeshKind::Hair | MeshKind::Eye | MeshKind::Extra | MeshKind::Veil => None,
    };
    let worn = matches!(kind, MeshKind::Extra | MeshKind::Veil);
    let finish = finish.filter(|_| worn);
    let (roughness, reflectance, metallic) = match (kind, maps) {
        // 1.0, not a taste: Bevy MULTIPLIES the factor into the roughness
        // texture, so anything less darkens every texel of the finish the
        // engine painted. The per-texel values live in the ORM map (#22).
        // The reflectance is skin's own, not Bevy's default: see
        // `SKIN_REFLECTANCE`. The metal factor is one because a chrome skin
        // paints metal into the map; every other skin paints none (#68).
        (MeshKind::Skin, _) => (1.0, SKIN_REFLECTANCE, 1.0),
        // **Roughness is the software renderer's own hair finish** (#46).
        // 0.35 had no provenance and put a plastic stripe on every flat lock.
        // On a sheet of nine heads each turned through five views, 0.35 read
        // as plastic and 0.7 as matte grey on black hair; with the reflectance
        // below, 0.50, 0.55 and 0.60 all read as hair. 0.52 is the engine
        // renderer's number inside that range, so the two instruments agree
        // by construction.
        //
        // **Reflectance is the half the double-sided material made
        // necessary.** Bevy's fill light reflects most at a grazing angle, and
        // a flat lock seen edge-on is nothing but a grazing angle: at the default
        // 0.5, every lock drawn from behind wore a blue-grey veil, which
        // turning the fill off removed and no roughness up to 0.7 did. Below
        // an F0 of 2% Bevy extinguishes that reflection (the pre-baked
        // specular occlusion in its ambient light); 0.25 is an F0 of 1%, which
        // halves it and quarters the highlight, and is where the veil left the
        // sheet.
        (MeshKind::Hair, _) => (0.52, 0.25, 0.0),
        // A textured outfit's finish is painted per texel, the skin's rule for
        // the same reason: both factors multiply their map, so both are one.
        // The metal factor is one too, which is what lets a garment made of
        // metal be metal — plain cloth paints no metal into the map.
        (MeshKind::Cloth, Some(_)) => (1.0, plain.reflectance, 1.0),
        // The engine's own plain-cloth finish, the figure its cloth atlas
        // paints an untextured garment with.
        (MeshKind::Cloth, None) => (
            symbios_avatar::dress::cloth::PLAIN_ROUGHNESS,
            plain.reflectance,
            0.0,
        ),
        // A globe is the one wet thing on a body, and a matte eye is the
        // single fastest way to make a face look dead.
        (MeshKind::Eye, _) => (0.08, plain.reflectance, 0.0),
        // Both factors multiply the sheet's swatch, so both are one.
        (MeshKind::Extra | MeshKind::Veil, _) if finish.is_some() => (1.0, plain.reflectance, 1.0),
        (MeshKind::Extra | MeshKind::Veil, _) => (0.5, plain.reflectance, 0.0),
    };
    // A hem, a cuff and a collar are open edges, and what shows through them is
    // the inside of the cloth.
    let sheets = worn || matches!(kind, MeshKind::Hair | MeshKind::Cloth);
    let glow = maps
        .and_then(|maps| maps.glow.clone())
        .or_else(|| finish.and_then(|finish| finish.glow.clone()));
    let orm = maps
        .map(|maps| maps.orm.clone())
        .or_else(|| finish.map(|finish| finish.orm.clone()));
    StandardMaterial {
        base_color: if kind == MeshKind::Veil {
            Color::WHITE.with_alpha(symbios_avatar::VEIL_COVER)
        } else {
            Color::WHITE
        },
        base_color_texture: match kind {
            MeshKind::Hair => Some(STRANDS),
            _ => maps.map(|maps| maps.albedo.clone()),
        },
        alpha_mode: match kind {
            MeshKind::Veil => AlphaMode::Blend,
            _ => plain.alpha_mode,
        },
        // Black without a map, and with one what the map says at its brightest.
        emissive: if glow.is_some() {
            LinearRgba::rgb(GLOW, GLOW, GLOW)
        } else {
            plain.emissive
        },
        emissive_texture: glow,
        normal_map_texture: maps.map(|maps| maps.normal.clone()),
        // The engine's relief points its green down the picture, and the
        // tangents Bevy means have their bitangent point up it: without
        // this every wrinkle, pore and fold is lit from below. Held by
        // `the_relief_is_lit_from_the_side_the_light_is_on`.
        flip_normal_map_y: true,
        // One image, two slots: G/B feed metallic-roughness, R feeds
        // occlusion — which is exactly the ORM layout the engine bakes.
        metallic_roughness_texture: orm,
        occlusion_texture: maps.map(|maps| maps.orm.clone()),
        perceptual_roughness: roughness,
        reflectance,
        metallic,
        // Both halves of drawing a sheet from behind: `double_sided` turns a
        // back face's normal round to the viewer, and `cull_mode` is what stops
        // the rasteriser discarding the face before that can matter.
        double_sided: sheets,
        cull_mode: if sheets { None } else { plain.cull_mode },
        ..plain
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;
    use symbios_avatar::{Archetype, MeshKind};

    /// A headless app with just enough of Bevy to build a body.
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            bevy::image::ImagePlugin::default(),
        ))
        .init_asset::<StandardMaterial>()
        .init_asset::<SkinnedMeshInverseBindposes>()
        .init_resource::<HairLod>()
        .init_resource::<BodyLod>()
        .add_systems(
            Update,
            (
                build_requested_avatars,
                apply_avatar_poses,
                retune_hair_tiers,
            )
                .chain(),
        );
        app
    }

    fn spawn(app: &mut App) -> Entity {
        let entity = app
            .world_mut()
            .spawn(SpawnAvatar::from(AvatarRecord::new(
                "Spawned",
                Archetype::default(),
            )))
            .id();
        app.update();
        entity
    }

    #[test]
    fn the_drawing_half_leaves_a_request_and_draws_a_body_built_elsewhere() {
        // An application whose bodies come from a worker adds this half alone,
        // and must neither build here nor miss what draws and moves a body.
        let record = AvatarRecord::new("Built elsewhere", Archetype::default());
        for (whole, builds) in [(false, false), (true, true)] {
            let mut app = App::new();
            app.add_plugins((
                MinimalPlugins,
                AssetPlugin::default(),
                bevy::transform::TransformPlugin,
            ))
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .init_asset::<Image>()
            .init_asset::<SkinnedMeshInverseBindposes>();
            if whole {
                app.add_plugins(crate::AvatarPlugin);
            } else {
                app.add_plugins(crate::AvatarDrawPlugin);
            }
            let asked = app
                .world_mut()
                .spawn(SpawnAvatar::from(record.clone()))
                .id();
            app.update();
            let world = app.world();
            assert_eq!(world.get::<AvatarBody>(asked).is_some(), builds);
            assert_eq!(world.get::<SpawnAvatar>(asked).is_some(), !builds);

            // And one that was built elsewhere is drawn, and turned as asked.
            let avatar = Avatar::build(&record).expect("a person builds");
            let mut pose = AvatarPose(Pose::rest(&avatar.rig));
            pose.0.rotations[0] = Quat::from_rotation_y(0.5);
            let mut built = Some(avatar);
            let root = app.world_mut().spawn_empty().id();
            app.world_mut()
                .run_system_once(
                    move |mut commands: Commands,
                          mut meshes: ResMut<Assets<Mesh>>,
                          mut images: ResMut<Assets<Image>>,
                          mut bindposes: ResMut<Assets<SkinnedMeshInverseBindposes>>| {
                        spawn_avatar(
                            &mut commands,
                            root,
                            built.take().expect("drawn once"),
                            0.0,
                            &mut meshes,
                            &mut images,
                            &mut bindposes,
                        );
                    },
                )
                .expect("the body is drawn");
            app.world_mut().entity_mut(root).insert(pose);
            app.update();
            let world = app.world();
            let joints = world.get::<AvatarJoints>(root).expect("its joints");
            let hips = world.get::<Transform>(joints.0[0]).expect("placed");
            assert!(hips.rotation.angle_between(Quat::from_rotation_y(0.5)) < 1e-4);
        }
    }

    #[test]
    fn a_record_becomes_a_body_with_a_joint_per_joint() {
        let mut app = app();
        let root = spawn(&mut app);
        let world = app.world();
        let body = world.get::<AvatarBody>(root).expect("the body was built");
        let joints = world.get::<AvatarJoints>(root).expect("and its joints");
        assert_eq!(joints.0.len(), body.avatar.rig.len());
        assert!(
            world.get::<SpawnAvatar>(root).is_none(),
            "the request outlived the body it asked for, so it will build again"
        );
    }

    /// How many of the app's meshes draw with the camera `distance` metres from
    /// every body's root: Bevy's own rule, a mesh with no range always and one
    /// with a range when [`VisibilityRange::is_visible_at_all`] says so.
    fn drawn_at(app: &mut App, distance: f32) -> (usize, usize) {
        let mut query = app
            .world_mut()
            .query::<(&SkinnedMesh, Option<&VisibilityRange>, Option<&HairTier>)>();
        let mut drawn = 0;
        let mut hair = 0;
        for (_, range, tier) in query.iter(app.world()) {
            if range.is_none_or(|range| range.is_visible_at_all(distance)) {
                drawn += 1;
                hair += usize::from(tier.is_some());
            }
        }
        (drawn, hair)
    }

    #[test]
    fn a_body_costs_one_draw_per_merged_mesh_at_any_distance() {
        // The budget is stated in draws, and this is the only place that number
        // is real rather than asserted. **Since #48 a body has one mesh entity
        // more than it draws**: the far hair tier, which stands in for the near
        // hair past `HairLod::switch` and never beside it (the owner's margin
        // is 0). #48's own text asked for "one extra draw and no more"; the
        // engine put the far tier outside `meshes` (#350) precisely so there is
        // no extra draw, and this holds it to that at distances either side of
        // the switch and a hair's breadth from it.
        let mut app = app();
        let root = spawn(&mut app);
        let budget = app
            .world()
            .get::<AvatarBody>(root)
            .expect("built")
            .avatar
            .budget
            .meshes;
        let mut query = app.world_mut().query::<(&Mesh3d, &SkinnedMesh)>();
        assert_eq!(
            query.iter(app.world()).count(),
            budget + 1,
            "a body is its meshes and one far tier"
        );
        for distance in [0.0, 1.5, 11.99, 12.0, 12.01, 40.0, 1.0e6] {
            let (drawn, hair) = drawn_at(&mut app, distance);
            assert_eq!(
                (drawn, hair),
                (budget, 1),
                "at {distance} m {drawn} meshes drew, {hair} of them hair"
            );
        }
    }

    #[test]
    fn a_crossfade_band_is_the_only_place_both_tiers_draw() {
        // The liveness of the test above: the same reading can see two hair
        // tiers draw, and does, only inside a margin somebody asked for. Set
        // through the resource, so it also holds the plugin's retune to its
        // word for a body that is already standing there.
        let mut app = app();
        let root = spawn(&mut app);
        let budget = app
            .world()
            .get::<AvatarBody>(root)
            .expect("built")
            .avatar
            .budget
            .meshes;
        app.insert_resource(HairLod {
            switch: 20.0,
            margin: 2.0,
        });
        app.update();
        assert_eq!(drawn_at(&mut app, 18.5), (budget, 1));
        assert_eq!(drawn_at(&mut app, 19.5), (budget + 1, 2), "inside the band");
        assert_eq!(drawn_at(&mut app, 20.5), (budget + 1, 2), "inside the band");
        assert_eq!(drawn_at(&mut app, 21.5), (budget, 1));
    }

    #[test]
    fn the_far_tier_is_the_engines_far_hair_on_the_near_hairs_material_and_skin() {
        // What #350 asked of a consumer: the same material handle - the far
        // solid takes the strand mask's solid row, so the one hair material
        // draws both - and the same joints and bindposes, so the far tier poses
        // with the body it stands in for. A far tier on its own skin would
        // stand still while the head turned.
        let mut app = app();
        let root = spawn(&mut app);
        let far_vertices = app
            .world()
            .get::<AvatarBody>(root)
            .expect("built")
            .avatar
            .far_hair
            .as_ref()
            .expect("SpawnAvatar::from asks for a far tier")
            .mesh
            .positions
            .len();
        let mut query = app.world_mut().query::<(
            &HairTier,
            &Mesh3d,
            &MeshMaterial3d<StandardMaterial>,
            &SkinnedMesh,
        )>();
        let tiers: Vec<_> = query
            .iter(app.world())
            .map(|(tier, mesh, material, skin)| {
                (*tier, mesh.0.clone(), material.0.clone(), skin.clone())
            })
            .collect();
        let [near, far] = [HairTier::Near, HairTier::Far].map(|want| {
            let found: Vec<_> = tiers.iter().filter(|(tier, ..)| *tier == want).collect();
            assert_eq!(found.len(), 1, "one {want:?} tier, found {}", found.len());
            found[0].clone()
        });
        assert_eq!(far.2, near.2, "the far tier has a material of its own");
        assert_eq!(far.3.inverse_bindposes, near.3.inverse_bindposes);
        assert_eq!(far.3.joints, near.3.joints);
        assert_ne!(far.1, near.1, "the far tier draws the near mesh");
        let meshes = app.world().resource::<Assets<Mesh>>();
        let drawn = meshes.get(&far.1).expect("the far mesh uploaded");
        assert_eq!(
            drawn.count_vertices(),
            far_vertices,
            "the far entity does not draw Avatar::far_hair"
        );
    }

    #[test]
    fn a_body_built_without_a_far_tier_draws_its_hair_everywhere_as_before() {
        // The control, and the promise to a consumer who builds its own config:
        // no far tier asked for, no tier, no range, one hair entity, drawn at
        // every distance - byte for byte the entity tree 0.9 spawned.
        let mut app = app();
        app.world_mut().spawn(SpawnAvatar {
            record: AvatarRecord::new("Untiered", Archetype::default()),
            config: AvatarConfig::default(),
            closure: 0.0,
        });
        app.update();
        let mut ranges = app.world_mut().query::<&VisibilityRange>();
        assert_eq!(ranges.iter(app.world()).count(), 0);
        let mut tiers = app.world_mut().query::<&HairTier>();
        assert_eq!(tiers.iter(app.world()).count(), 0);
        let mut body = app.world_mut().query::<&AvatarBody>();
        let budget = body
            .single(app.world())
            .expect("one body")
            .avatar
            .budget
            .meshes;
        let mut meshes = app.world_mut().query::<&Mesh3d>();
        assert_eq!(meshes.iter(app.world()).count(), budget);
    }

    #[test]
    fn retuning_writes_a_range_only_when_it_moves() {
        // Every write through a `Mut` stamps the component changed, and ONE
        // changed range makes Bevy clear and rebuild its whole table of them
        // that frame - for every body in the world. So a frame with nothing to
        // retune must stamp nothing. Read the tick, not is_changed, which is
        // relative to whichever system last looked.
        let mut app = app();
        spawn(&mut app);
        let ticks = |app: &mut App| -> Vec<u32> {
            let mut query = app.world_mut().query::<(&HairTier, Ref<VisibilityRange>)>();
            query
                .iter(app.world())
                .map(|(_, range)| range.last_changed().get())
                .collect()
        };
        let before = ticks(&mut app);
        assert_eq!(before.len(), 2, "two tiers");
        app.update();
        app.update();
        assert_eq!(ticks(&mut app), before, "an idle frame stamped a range");

        // The same value written again through the resource moves nothing.
        app.insert_resource(HairLod::default());
        app.update();
        assert_eq!(
            ticks(&mut app),
            before,
            "an unchanged resource stamped a range"
        );

        // Liveness: a real change is written, and lands where it should.
        app.insert_resource(HairLod {
            switch: 30.0,
            margin: 0.0,
        });
        app.update();
        assert_ne!(ticks(&mut app), before, "a moved switch was not written");
        let mut query = app.world_mut().query::<(&HairTier, &VisibilityRange)>();
        for (tier, range) in query.iter(app.world()) {
            let wanted = HairLod {
                switch: 30.0,
                margin: 0.0,
            }
            .range(*tier);
            assert!(
                *range == wanted,
                "{tier:?} ranges {:?}..{:?}, wanted {:?}..{:?}",
                range.start_margin,
                range.end_margin,
                wanted.start_margin,
                wanted.end_margin
            );
        }
    }

    #[test]
    fn a_zero_margin_is_abrupt_and_a_band_never_divides_by_zero() {
        // Bevy skips the dither shader for abrupt ranges, which is what keeps
        // the owner's pop from costing a pipeline variant. And inside a band
        // the shader divides by the width of whichever margin the camera is
        // in, so no margin a camera can stand inside may be empty: the near
        // tier's start is the one a default would leave at 0..0.
        let pop = HairLod::default();
        assert!(pop.margin <= 0.0, "the owner's margin is 0 (#48)");
        for tier in [HairTier::Near, HairTier::Far] {
            assert!(pop.range(tier).is_abrupt(), "{tier:?} dithers at margin 0");
        }
        let band = HairLod {
            switch: 12.0,
            margin: 2.0,
        };
        let near = band.range(HairTier::Near);
        assert!(near.start_margin.end > near.start_margin.start);
        assert!(near.end_margin.end > near.end_margin.start);
        let far = band.range(HairTier::Far);
        assert!(far.start_margin.end > far.start_margin.start);
        // The two meet: the near tier fades out over exactly the band the far
        // one fades in over, which is what makes Bevy's dither patterns
        // complementary rather than leaving a gap or a double.
        assert_eq!(near.end_margin, far.start_margin);
    }

    #[test]
    fn every_drawn_mesh_is_skinned_to_the_whole_rig() {
        // Bevy indexes the joint palette by the same numbers the engine wrote
        // into the vertices, so a mesh bound to a subset of the rig would draw
        // parts of a body attached to the wrong bones.
        let mut app = app();
        let root = spawn(&mut app);
        let joints = app
            .world()
            .get::<AvatarJoints>(root)
            .expect("joints")
            .0
            .len();
        let mut query = app.world_mut().query::<&SkinnedMesh>();
        let skins: Vec<usize> = query
            .iter(app.world())
            .map(|skin| skin.joints.len())
            .collect();
        assert!(!skins.is_empty(), "nothing was drawn");
        assert!(skins.iter().all(|count| *count == joints));
    }

    #[test]
    fn the_rest_pose_leaves_every_joint_where_the_rig_put_it() {
        // The one assertion that says the local-transform arithmetic is right.
        // Composed by Bevy, the joint entities have to land exactly where
        // Pose::forward puts them, or every bindpose is wrong by that error.
        let mut app = app();
        let root = spawn(&mut app);
        let rig = app
            .world()
            .get::<AvatarBody>(root)
            .expect("built")
            .avatar
            .rig
            .clone();
        let joints = app
            .world()
            .get::<AvatarJoints>(root)
            .expect("joints")
            .0
            .clone();

        let mut world_of = Vec::new();
        for &entity in &joints {
            let mut at = Vec3::ZERO;
            let mut walk = Some(entity);
            while let Some(current) = walk {
                if current == root {
                    break;
                }
                at += app
                    .world()
                    .get::<Transform>(current)
                    .expect("a transform")
                    .translation;
                walk = app.world().get::<ChildOf>(current).map(ChildOf::parent);
            }
            world_of.push(at);
        }

        let expected = Pose::rest(&rig).forward(&rig);
        for (index, at) in world_of.iter().enumerate() {
            assert!(
                at.distance(expected.positions[index]) < 1e-5,
                "joint {index} composed to {at:?}, not {:?}",
                expected.positions[index]
            );
        }
    }

    /// The painted images of a body's clothes, told from its skin's by size:
    /// the skin's atlas is a square and the cloth's is twice as wide as high.
    fn is_cloth(world: &World, material: &StandardMaterial) -> bool {
        let images = world.resource::<Assets<Image>>();
        material
            .base_color_texture
            .as_ref()
            .and_then(|texture| images.get(texture))
            .is_some_and(|image| image.width() != image.height())
    }

    /// Whether a material is painted from the skin's atlas: not the image of
    /// single hairs, and not the clothes' own.
    fn is_skin(world: &World, material: &StandardMaterial) -> bool {
        material
            .base_color_texture
            .as_ref()
            .is_some_and(|texture| *texture != STRANDS)
            && !is_cloth(world, material)
    }

    #[test]
    fn every_skin_mesh_takes_the_atlas_and_nothing_else_does() {
        // Everything that is not skin carries its colour on its vertices. A
        // garment sampling the skin atlas would be tinted by whatever part of a
        // body happens to sit at its UVs, which reads as a texturing bug in the
        // engine rather than in the drawing of it.
        //
        // Counted by kind rather than to a number: this test first asserted one
        // textured mesh and found two, because an avatar draws skin *twice* —
        // the body and the eyelids, which are skin and should be painted like
        // it. The engine was right and the expectation was wrong.
        let mut app = app();
        let root = spawn(&mut app);
        let expected = app
            .world()
            .get::<AvatarBody>(root)
            .expect("built")
            .avatar
            .drawn(0.0)
            .iter()
            .filter(|mesh| mesh.kind == MeshKind::Skin)
            .count();
        assert!(expected > 0, "a body drew no skin");

        let mut query = app
            .world_mut()
            .query::<(&MeshMaterial3d<StandardMaterial>,)>();
        let handles: Vec<_> = query.iter(app.world()).map(|(m,)| m.0.clone()).collect();
        let world = app.world();
        let materials = world.resource::<Assets<StandardMaterial>>();
        let count = |asks: fn(&World, &StandardMaterial) -> bool| {
            handles
                .iter()
                .filter_map(|handle| materials.get(handle))
                .filter(|material| asks(world, material))
                .count()
        };
        let textured = count(is_skin);
        assert_eq!(
            textured, expected,
            "{textured} meshes sampled the skin atlas, against {expected} that are skin"
        );
        // The clothes have an atlas of their own, on the one mesh they are.
        assert_eq!(count(is_cloth), 1, "the clothes are one painted mesh");
    }

    #[test]
    fn the_single_hairs_are_uploaded_once_for_every_body() {
        // #47. One image for the app, not one per body: the engine paints a
        // single one for every avatar a process builds. Counted as what a
        // second body adds, because Bevy's image plugin keeps images of its own
        // in the same store: three for its skin and three for its clothes.
        let mut app = app();
        spawn(&mut app);
        let one = app.world().resource::<Assets<Image>>().len();
        spawn(&mut app);
        let images = app.world().resource::<Assets<Image>>();
        assert_eq!(
            images.len() - one,
            6,
            "a second body uploaded {} images, not its skin's and clothes' six",
            images.len() - one
        );
        let drawn = images.get(&STRANDS).map(|image| image.data.clone());
        let mut bodies = app.world_mut().query::<&AvatarBody>();
        let body = bodies.iter(app.world()).next().expect("a body");
        assert_eq!(
            drawn,
            Some(Some(body.avatar.strand_mask().rgba.clone())),
            "the uploaded strands are not the ones the engine painted"
        );
    }

    #[test]
    fn shutting_the_eyes_turns_the_lid_joints_and_leaves_the_rest_of_the_rig_still() {
        // **This test used to read vertex positions**, because a blink was the
        // one thing a body did that a transform could not express and rebuilding
        // two meshes was the only way to see it. symbios-avatar#118 gave the
        // lids joints, so the contract this layer owes is the ordinary one: a
        // pose arrives, the joints it names turn, and nothing else does.
        //
        // Asserted on the joint entities rather than on the component, for the
        // reason the old version gave and which still holds: writing a pose and
        // having nothing happen is exactly the failure worth catching.
        let mut app = app();
        let root = spawn(&mut app);
        let body = app.world().get::<AvatarBody>(root).expect("built");
        let rig = body.avatar.rig.clone();
        let eyes = body
            .avatar
            .parts
            .eyes
            .as_ref()
            .expect("a biped has eyes")
            .clone();
        let lids: Vec<usize> = eyes.lids().map(|(_, joint)| joint).collect();
        assert_eq!(lids.len(), 4, "a pair of eyes has four lids");

        let mut pose = Pose::rest(&rig);
        eyes.blink(&mut pose, 1.0);
        app.world_mut().entity_mut(root).insert(AvatarPose(pose));
        app.update();

        let joints = app
            .world()
            .get::<AvatarJoints>(root)
            .expect("rigged")
            .0
            .clone();
        for (index, &entity) in joints.iter().enumerate() {
            let rotation = app
                .world()
                .get::<Transform>(entity)
                .expect("a joint entity")
                .rotation;
            let turned = rotation.angle_between(Quat::IDENTITY) > 1e-4;
            assert_eq!(
                turned,
                lids.contains(&index),
                "joint {index} turned: {turned}, and it {} a lid",
                if lids.contains(&index) {
                    "is"
                } else {
                    "is not"
                }
            );
        }
    }

    #[test]
    fn a_pose_moves_the_joints_it_names() {
        let mut app = app();
        let root = spawn(&mut app);
        let rig = app
            .world()
            .get::<AvatarBody>(root)
            .expect("built")
            .avatar
            .rig
            .clone();
        let shoulder = rig.in_zone(symbios_avatar::Zone::UpperLimb(
            symbios_avatar::Limb::ForeLeft,
        ))[0];
        let joints = app
            .world()
            .get::<AvatarJoints>(root)
            .expect("joints")
            .0
            .clone();

        let mut pose = Pose::rest(&rig);
        pose.rotations[shoulder] = Quat::from_rotation_z(0.5);
        app.world_mut().entity_mut(root).insert(AvatarPose(pose));
        app.update();

        let turned = app
            .world()
            .get::<Transform>(joints[shoulder])
            .expect("a transform")
            .rotation;
        assert!(
            turned.angle_between(Quat::IDENTITY) > 0.4,
            "the shoulder did not turn"
        );
    }

    #[test]
    fn a_hair_mesh_is_shaded_apart_from_a_skin_one() {
        // Merged geometry is grouped by material, so two kinds that shaded the
        // same would be one draw and the budget would be quietly wrong.
        let mut app = app();
        let root = spawn(&mut app);
        let kinds: Vec<MeshKind> = app
            .world()
            .get::<AvatarBody>(root)
            .expect("built")
            .avatar
            .drawn(0.0)
            .iter()
            .map(|mesh| mesh.kind)
            .collect();
        assert!(kinds.contains(&MeshKind::Hair) && kinds.contains(&MeshKind::Skin));
        let atlas = AtlasMaps {
            albedo: Handle::default(),
            normal: Handle::default(),
            orm: Handle::default(),
            glow: None,
        };
        let apart = material_for(MeshKind::Hair, &atlas, None, None).perceptual_roughness
            - material_for(MeshKind::Skin, &atlas, None, None).perceptual_roughness;
        assert!(
            apart.abs() > 0.1,
            "hair and skin shade {apart} apart, which is not apart"
        );
    }

    /// Every kind of mesh a body draws, for asking each the same question.
    const KINDS: [MeshKind; 6] = [
        MeshKind::Skin,
        MeshKind::Hair,
        MeshKind::Cloth,
        MeshKind::Eye,
        MeshKind::Extra,
        MeshKind::Veil,
    ];

    /// Maps that point at no image: no question below is about which image a
    /// material samples.
    fn unmapped() -> AtlasMaps {
        AtlasMaps {
            albedo: Handle::default(),
            normal: Handle::default(),
            orm: Handle::default(),
            glow: None,
        }
    }

    #[test]
    fn a_textured_outfit_draws_its_cloth_from_its_own_atlas() {
        // #50. With a cloth atlas the cloth is painted like the skin: its three
        // maps bound, and both factors at one because Bevy multiplies them
        // into the maps — the metal one too, which is what lets a garment
        // made of metal be metal. Without one it is the plain finish, drawn
        // from its vertex colours, exactly as before the atlas existed.
        let skin = unmapped();
        let cloth = AtlasMaps {
            albedo: Handle::Uuid(bevy::asset::uuid::Uuid::from_u128(1), default()),
            normal: Handle::Uuid(bevy::asset::uuid::Uuid::from_u128(2), default()),
            orm: Handle::Uuid(bevy::asset::uuid::Uuid::from_u128(3), default()),
            glow: None,
        };
        let woven = material_for(MeshKind::Cloth, &skin, Some(&cloth), None);
        assert_eq!(woven.base_color_texture, Some(cloth.albedo.clone()));
        assert_eq!(woven.normal_map_texture, Some(cloth.normal.clone()));
        assert_eq!(woven.metallic_roughness_texture, Some(cloth.orm.clone()));
        assert_eq!(woven.occlusion_texture, Some(cloth.orm.clone()));
        assert!((woven.perceptual_roughness - 1.0).abs() < f32::EPSILON);
        assert!((woven.metallic - 1.0).abs() < f32::EPSILON);

        let plain = material_for(MeshKind::Cloth, &skin, None, None);
        assert_eq!(plain.base_color_texture, None);
        assert_eq!(plain.normal_map_texture, None);
        assert!(
            (plain.perceptual_roughness - symbios_avatar::dress::cloth::PLAIN_ROUGHNESS).abs()
                < f32::EPSILON
        );
        assert!(plain.metallic.abs() < f32::EPSILON);

        // And a cloth atlas never leaks onto another kind.
        for kind in [MeshKind::Skin, MeshKind::Hair, MeshKind::Eye] {
            let material = material_for(kind, &skin, Some(&cloth), None);
            assert_ne!(
                material.base_color_texture,
                Some(cloth.albedo.clone()),
                "{kind:?}"
            );
        }
    }

    /// The material each kind of mesh of a body wearing `extras` drew with.
    fn worn(extras: Vec<symbios_avatar::Extra>) -> (App, Entity) {
        let mut app = app();
        let mut record = AvatarRecord::new("Worn", Archetype::default());
        record.extras = extras;
        record.sanitize();
        let root = app.world_mut().spawn(SpawnAvatar::from(record)).id();
        app.update();
        assert!(app.world().get::<AvatarBody>(root).is_some(), "built");
        (app, root)
    }

    /// What a body draws that is blended, and whether it casts a shadow.
    fn veils(app: &mut App) -> Vec<bool> {
        let mut drawn = app
            .world_mut()
            .query::<(&MeshMaterial3d<StandardMaterial>, Has<NotShadowCaster>)>();
        let world = app.world();
        let materials = world.resource::<Assets<StandardMaterial>>();
        drawn
            .iter(world)
            .filter(|(material, _)| {
                materials
                    .get(&material.0)
                    .is_some_and(|material| matches!(material.alpha_mode, AlphaMode::Blend))
            })
            .map(|(_, shadowless)| !shadowless)
            .collect()
    }

    #[test]
    fn a_sheet_with_no_relief_carries_no_tangents() {
        // Bevy turns a back face's normal round either where it reads a normal
        // map or, on a mesh without tangents, at the vertex. A mesh with
        // tangents and no normal map is turned at neither, and its back is lit
        // from in front: every wing was grey from behind.
        let (mut app, _) = worn(vec![
            symbios_avatar::Extra::new("wings", "dragon"),
            symbios_avatar::Extra::new("wings", "fairy"),
        ]);
        let world = app.world_mut();
        let mut drawn = world.query::<(&Mesh3d, &MeshMaterial3d<StandardMaterial>)>();
        let (meshes, materials) = (
            world.resource::<Assets<Mesh>>(),
            world.resource::<Assets<StandardMaterial>>(),
        );
        let mut sheets = 0;
        for (mesh, material) in drawn.iter(world) {
            let (Some(mesh), Some(material)) = (meshes.get(&mesh.0), materials.get(&material.0))
            else {
                continue;
            };
            if material.double_sided && material.normal_map_texture.is_none() {
                sheets += 1;
                assert!(!mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT));
            }
        }
        assert!(sheets >= 3, "hair, feathers and gauze: {sheets} seen");
    }

    #[test]
    fn horns_take_their_finish_from_the_sheet_and_wings_of_gauze_are_seen_through() {
        // #68. A person in nothing of the kind uploads no sheet and draws no
        // veil; horns read roughness and metal off the sheet, whose factors
        // are therefore one; a fairy's wings blend, and cast no black shadow.
        let maps = unmapped();
        let sheet = FinishMaps {
            orm: Handle::Uuid(bevy::asset::uuid::Uuid::from_u128(4), default()),
            glow: Some(Handle::Uuid(
                bevy::asset::uuid::Uuid::from_u128(5),
                default(),
            )),
        };
        for kind in [MeshKind::Extra, MeshKind::Veil] {
            let material = material_for(kind, &maps, None, Some(&sheet));
            assert_eq!(
                material.metallic_roughness_texture,
                Some(sheet.orm.clone()),
                "{kind:?}"
            );
            assert_eq!(material.emissive_texture, sheet.glow, "{kind:?}");
            assert!((material.perceptual_roughness - 1.0).abs() < f32::EPSILON);
            assert!((material.metallic - 1.0).abs() < f32::EPSILON);
            assert_eq!(material.base_color_texture, None, "{kind:?} is painted");
        }
        // And the sheet never leaks onto a body.
        for kind in [
            MeshKind::Skin,
            MeshKind::Hair,
            MeshKind::Cloth,
            MeshKind::Eye,
        ] {
            let material = material_for(kind, &maps, None, Some(&sheet));
            assert_ne!(
                material.metallic_roughness_texture,
                Some(sheet.orm.clone()),
                "{kind:?}"
            );
            assert_eq!(material.emissive_texture, None, "{kind:?}");
        }

        let (mut plain, _) = worn(Vec::new());
        assert!(veils(&mut plain).is_empty(), "a plain person wears a veil");
        let (mut fairy, _) = worn(vec![symbios_avatar::Extra::new("wings", "fairy")]);
        assert_eq!(veils(&mut fairy), [false], "a fairy's wings, and no shadow");
    }

    #[test]
    fn what_moves_by_itself_moves_with_nobody_driving_the_body() {
        // #68. The stones of a halo go round on a body that holds one pose.
        let (mut app, root) = worn(vec![symbios_avatar::Extra::new("halo", "stones")]);
        app.add_systems(Update, stir_avatars.after(apply_avatar_poses));
        let world = app.world();
        let body = &world.get::<AvatarBody>(root).expect("built").avatar;
        let moving: Vec<usize> = body.rig.moving.iter().map(|part| part.joint).collect();
        assert!(!moving.is_empty(), "nothing on a halo of stones moves");
        let joints = world.get::<AvatarJoints>(root).expect("joints").0.clone();
        let turns = |app: &App| -> Vec<Quat> {
            let turn = |at: &usize| {
                app.world()
                    .get::<Transform>(joints[*at])
                    .expect("a transform")
                    .rotation
            };
            moving.iter().map(turn).collect()
        };
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_millis(400),
        ));
        app.update();
        let before = turns(&app);
        app.update();
        assert!(
            before
                .iter()
                .zip(turns(&app))
                .any(|(a, b)| a.angle_between(b) > 1e-3),
            "0.4 s went by and nothing turned"
        );
    }

    #[test]
    fn a_skirt_goes_with_a_leg_nobody_drives() {
        let mut app = app();
        app.add_systems(Update, stir_avatars.after(apply_avatar_poses));
        let mut record = AvatarRecord::new("Skirted", Archetype::default());
        record.outfit.trousers.style = "longskirt".to_owned();
        record.outfit.trousers.length = 1.0;
        let root = app.world_mut().spawn(SpawnAvatar::from(record)).id();
        app.update();
        app.update();
        let world = app.world();
        let rig = world
            .get::<AvatarBody>(root)
            .expect("built")
            .avatar
            .rig
            .clone();
        let joints = world.get::<AvatarJoints>(root).expect("joints").0.clone();
        let panels: Vec<usize> = rig
            .drapes
            .iter()
            .flat_map(|drape| &drape.panels)
            .map(|panel| panel.joints[0])
            .collect();
        assert!(!panels.is_empty(), "a long skirt hangs from nothing");
        let furthest = |app: &App| {
            panels
                .iter()
                .map(|&at| {
                    let turn = app.world().get::<Transform>(joints[at]);
                    turn.expect("a transform")
                        .rotation
                        .angle_between(Quat::IDENTITY)
                })
                .fold(0.0, f32::max)
        };
        assert!(furthest(&app) < 0.1, "it hangs down while nobody moves");
        let mut pose = Pose::rest(&rig);
        // The left thigh, a third of the way up.
        pose.rotations[rig.drapes[0].legs[0][0]] = Quat::from_rotation_x(-0.6);
        app.world_mut().entity_mut(root).insert(AvatarPose(pose));
        app.update();
        assert!(
            furthest(&app) > 0.3,
            "a thigh came up and the skirt did not"
        );
    }

    #[test]
    fn long_hair_hangs_where_nobody_drives() {
        let mut app = app();
        app.add_systems(Update, stir_avatars.after(apply_avatar_poses));
        let mut record = AvatarRecord::new("Long-haired", Archetype::default());
        record.hair.scalp.style = symbios_avatar::hair::ScalpStyle::Long { weight: 0.5 };
        let root = app.world_mut().spawn(SpawnAvatar::from(record)).id();
        app.update();
        app.update();
        let world = app.world();
        let rig = world
            .get::<AvatarBody>(root)
            .expect("built")
            .avatar
            .rig
            .clone();
        let joints = world.get::<AvatarJoints>(root).expect("joints").0.clone();
        let strands: Vec<usize> = rig
            .tresses
            .iter()
            .flat_map(|tress| &tress.strands)
            .map(|strand| strand.joints[0])
            .collect();
        assert!(!strands.is_empty(), "long hair hangs from nothing");
        let mut pose = Pose::rest(&rig);
        // The head laid back: what hangs from it goes on hanging down.
        pose.rotations[rig.tresses[0].from] = Quat::from_rotation_x(-0.5);
        app.world_mut().entity_mut(root).insert(AvatarPose(pose));
        app.update();
        let furthest = strands
            .iter()
            .map(|&at| {
                let turn = app.world().get::<Transform>(joints[at]);
                turn.expect("a transform")
                    .rotation
                    .angle_between(Quat::IDENTITY)
            })
            .fold(0.0, f32::max);
        assert!(
            furthest > 0.2,
            "the hair went back with the head: {furthest}"
        );
    }

    #[test]
    fn a_dressed_body_uploads_three_more_images_than_a_bare_one() {
        let images = |dressed: bool| {
            let mut app = app();
            let mut record = AvatarRecord::new("Worn", Archetype::default());
            if !dressed {
                let worn = &mut record.outfit;
                for garment in [
                    &mut worn.top,
                    &mut worn.over,
                    &mut worn.trousers,
                    &mut worn.shoes,
                ] {
                    garment.style = symbios_avatar::dress::NONE.to_owned();
                }
            }
            record.sanitize();
            let root = app.world_mut().spawn(SpawnAvatar::from(record)).id();
            app.update();
            assert!(app.world().get::<AvatarBody>(root).is_some(), "built");
            app.world().resource::<Assets<Image>>().len()
        };
        assert_eq!(images(true), images(false) + 3);
    }

    /// An animal of the species called `name`, spawned as the game spawns one,
    /// and what each of its entities draws, by the engine's kind of it: the mesh
    /// as uploaded and its material. The skin first, then what the engine lists.
    fn stood(app: &mut App, name: &str) -> (Entity, Vec<(MeshKind, Mesh, StandardMaterial)>) {
        let species = symbios_avatar::animal::species::named(name).expect("a species");
        let own = Archetype::Animal(symbios_avatar::AnimalParams::of(species));
        // Where a plugin would put it, so that one without fur has none by itself.
        app.init_asset::<crate::fur_material::FurMaterial>();
        let request = SpawnAvatar::from(AvatarRecord::new(name, own));
        let root = app.world_mut().spawn(request).id();
        app.update();
        let world = app.world();
        let body = world.get::<AvatarBody>(root).expect("an animal builds");
        let drawn = body.avatar.drawn(0.0);
        let kinds: Vec<MeshKind> = drawn.iter().map(|drawn| drawn.kind).collect();
        let children = world.get::<Children>(root).expect("children");
        let meshes = world.resource::<Assets<Mesh>>();
        let materials = world.resource::<Assets<StandardMaterial>>();
        let shown: Vec<_> = children
            .iter()
            .filter_map(|child| {
                let mesh = meshes.get(&world.get::<Mesh3d>(child)?.0)?;
                let material = world.get::<MeshMaterial3d<StandardMaterial>>(child)?;
                Some((mesh.clone(), materials.get(&material.0)?.clone()))
            })
            .collect();
        assert_eq!(
            shown.len(),
            kinds.len(),
            "{name} draws what the engine lists"
        );
        let shown = kinds
            .into_iter()
            .zip(shown)
            .map(|(kind, (mesh, material))| (kind, mesh, material))
            .collect();
        (root, shown)
    }

    /// How many sizes the image of a material's slot came in.
    fn sizes(app: &App, slot: Option<&Handle<Image>>) -> u32 {
        let images = app.world().resource::<Assets<Image>>();
        let image = images.get(slot.expect("a map")).expect("uploaded");
        image.texture_descriptor.mip_level_count
    }

    /// A bird is its skin and its eyes. Its feathers are in the skin's mesh with
    /// tangents for the barbs, on a sheet in every size, and what glows on it
    /// does; and there is no fur on it and no image of hair for it.
    #[test]
    fn a_bird_is_drawn_as_one_skin_with_its_feathers_on() {
        for (name, glows) in [("raven", false), ("eagle owl", false), ("phoenix", true)] {
            let mut app = app();
            let (root, shown) = stood(&mut app, name);
            let kinds: Vec<_> = shown.iter().map(|(kind, ..)| *kind).collect();
            assert!(
                kinds[0] == MeshKind::Skin && kinds[1..].iter().all(|kind| *kind == MeshKind::Eye),
                "{name}: {kinds:?}"
            );
            let (_, mesh, material) = &shown[0];
            assert!(mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT), "{name}");
            for slot in [
                &material.base_color_texture,
                &material.normal_map_texture,
                &material.metallic_roughness_texture,
            ] {
                assert!(sizes(&app, slot.as_ref()) > 1, "{name}: one size");
            }
            assert_eq!(material.emissive_texture.is_some(), glows, "{name}");
            if glows {
                assert!(sizes(&app, material.emissive_texture.as_ref()) > 1);
            }
            let world = app.world();
            assert!(world.get::<fur::FurCoat>(root).is_none(), "{name} has fur");
            let images = world.resource::<Assets<Image>>();
            assert!(!images.contains(&STRANDS), "{name} has hair");
        }
    }

    /// A bird's small feathers have no underside, and an open wing shows them from
    /// below: its skin is drawn from both sides, and a closed one from outside.
    #[test]
    fn a_bird_s_skin_is_drawn_from_both_sides_and_no_other() {
        for (name, both) in [
            ("raven", true),
            ("eagle owl", true),
            ("penguin", true),
            ("wolf", false),
            ("griffin", false),
            ("fruit bat", false),
            ("dragon", false),
            ("axolotl", false),
            ("elephant", false),
        ] {
            let (_, shown) = stood(&mut app(), name);
            let (kind, _, material) = &shown[0];
            assert_eq!(*kind, MeshKind::Skin);
            assert_eq!(material.double_sided, both, "{name}");
            assert_eq!(material.cull_mode.is_none(), both, "{name}");
        }
    }

    /// A bat and a glider stand in fur as a beast does, and fly on a sheet of
    /// their own: seen from both sides, with the finish of skin, and without the
    /// tangents that would light its back from in front.
    #[test]
    fn what_flies_on_skin_has_fur_and_a_sheet_seen_from_both_sides() {
        for name in ["fruit bat", "mouse-eared bat", "sugar glider"] {
            let mut app = app();
            let (root, shown) = stood(&mut app, name);
            assert!(
                app.world().get::<fur::FurCoat>(root).is_some(),
                "{name} has no fur"
            );
            let sheets: Vec<_> = shown
                .iter()
                .filter(|(kind, ..)| *kind == MeshKind::Extra)
                .collect();
            assert!(!sheets.is_empty(), "{name} has no wings");
            for (_, mesh, material) in sheets {
                assert!(material.double_sided && material.cull_mode.is_none());
                assert!(material.metallic_roughness_texture.is_some(), "{name}");
                assert!(mesh.contains_attribute(Mesh::ATTRIBUTE_COLOR));
                assert!(!mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT));
            }
            assert!(sizes(&app, shown[0].2.base_color_texture.as_ref()) > 1);
        }
    }

    /// What a mammal is born with besides its fur: a trunk and a beaver's paddle are
    /// skin and drawn with it, from outside alone, and tusks, nose horns, quills and
    /// a sting come beside it from both sides, with a finish of their own.
    #[test]
    fn tusks_and_quills_come_beside_the_skin_and_a_trunk_is_in_it() {
        for (name, worn) in [
            ("beaver", true),
            ("hedgehog", true),
            ("elephant", true),
            ("mammoth", true),
            ("rhinoceros", true),
            ("manticore", true),
            ("sabre-toothed cat", true),
            ("hippopotamus", false),
            ("otter", false),
        ] {
            let mut app = app();
            let (_, shown) = stood(&mut app, name);
            let (kind, _, skin) = &shown[0];
            assert_eq!(*kind, MeshKind::Skin, "{name}");
            assert!(!skin.double_sided && skin.cull_mode.is_some(), "{name}");
            assert!(sizes(&app, skin.base_color_texture.as_ref()) > 1, "{name}");
            let beside: Vec<_> = shown
                .iter()
                .filter(|(kind, ..)| *kind == MeshKind::Extra)
                .collect();
            assert_eq!(!beside.is_empty(), worn, "{name}");
            for (_, mesh, material) in beside {
                assert!(material.double_sided && material.cull_mode.is_none());
                assert!(material.metallic_roughness_texture.is_some(), "{name}");
                assert!(mesh.contains_attribute(Mesh::ATTRIBUTE_COLOR));
            }
        }
    }

    /// Scales are the skin, with the relief and the shine of each and in every
    /// size, and there is no fur on them. Horns and leather wings come beside it
    /// with a finish of their own, the wings seen from both sides.
    #[test]
    fn what_has_scales_is_a_skin_with_its_wings_and_horns_beside_it() {
        for species in symbios_avatar::animal::species::scaled() {
            let name = species.name;
            let mut app = app();
            let (root, shown) = stood(&mut app, name);
            let (kind, mesh, material) = &shown[0];
            assert_eq!(*kind, MeshKind::Skin, "{name}");
            assert!(mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT), "{name}");
            for slot in [
                &material.base_color_texture,
                &material.normal_map_texture,
                &material.metallic_roughness_texture,
            ] {
                assert!(sizes(&app, slot.as_ref()) > 1, "{name}: one size");
            }
            assert!(
                app.world().get::<fur::FurCoat>(root).is_none(),
                "{name} has fur"
            );
            let worn: Vec<_> = shown
                .iter()
                .filter(|(kind, ..)| *kind == MeshKind::Extra)
                .collect();
            let born = ["wings", "horns", "antlers"];
            let born = species.born.iter().any(|own| born.contains(&own.kind));
            // A flying reptile's are the skin of its arms.
            let born =
                born || species.family == symbios_avatar::animal::species::Family::FlyingReptiles;
            assert_eq!(!worn.is_empty(), born, "{name}");
            for (_, mesh, material) in worn {
                assert!(material.double_sided && material.cull_mode.is_none());
                assert!(material.metallic_roughness_texture.is_some(), "{name}");
                assert!(mesh.contains_attribute(Mesh::ATTRIBUTE_COLOR));
                assert!(!mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT));
            }
        }
    }

    /// The eastern dragon's mane is of locks on a body without a pelt, and is drawn
    /// through the single hairs as every other.
    #[test]
    fn a_mane_on_scales_is_drawn_through_single_hairs() {
        let mut app = app();
        let (_, shown) = stood(&mut app, "eastern dragon");
        let (_, _, material) = shown
            .iter()
            .find(|(kind, ..)| *kind == MeshKind::Hair)
            .expect("a mane");
        assert_eq!(material.base_color_texture, Some(STRANDS));
        assert!(sizes(&app, material.base_color_texture.as_ref()) > 1);
        assert!(material.double_sided && material.cull_mode.is_none());
    }

    /// Every head of a hydra has its eyes, its teeth and its scales drawn: three
    /// times what one has.
    #[test]
    fn a_hydra_s_heads_are_all_drawn() {
        let hydra = symbios_avatar::animal::species::named("hydra").expect("a hydra");
        let of = |heads: u8| {
            let own = symbios_avatar::AnimalParams {
                heads,
                ..symbios_avatar::AnimalParams::of(hydra)
            };
            let record = AvatarRecord::new("Hydra", Archetype::Animal(own));
            let mut app = app();
            app.init_asset::<crate::fur_material::FurMaterial>();
            let root = app.world_mut().spawn(SpawnAvatar::from(record)).id();
            app.update();
            let world = app.world();
            let meshes = world.resource::<Assets<Mesh>>();
            let children = world.get::<Children>(root).expect("children");
            let drawn = children
                .iter()
                .filter_map(|child| meshes.get(&world.get::<Mesh3d>(child)?.0));
            let points: Vec<usize> = drawn.map(Mesh::count_vertices).collect();
            let [skin, eyes] = points[..] else {
                panic!("a skin and what goes with the eyes: {points:?}");
            };
            (skin, eyes)
        };
        let (one, three) = (of(1), of(3));
        assert_eq!(three.1, 3 * one.1, "eyes and teeth");
        assert!(three.0 > one.0 * 13 / 10, "{} of {}", three.0, one.0);
    }

    #[test]
    fn hair_and_everything_worn_draw_from_both_sides_and_no_body_does() {
        // #46. A lock is open at its root, and culled it vanishes from inside:
        // the inside of a curtain, the far side of a lock beside the face. Both
        // fields,
        // because each is half of it - `double_sided` turns a back face's
        // normal round to the viewer, and `cull_mode` is what stops the face
        // being thrown away first. A material with one and not the other draws
        // nothing new, or draws it lit from the wrong side.
        //
        // And the feathers, membranes and petals of #68, which are one sheet
        // each, and the clothes, whose hems and collars are open. Never a
        // closed body: its inside would only cost.
        let maps = unmapped();
        for kind in KINDS {
            let material = material_for(kind, &maps, None, None);
            let sheets = !matches!(kind, MeshKind::Skin | MeshKind::Eye);
            assert_eq!(material.double_sided, sheets, "{kind:?} double_sided");
            assert_eq!(
                material.cull_mode,
                (!sheets).then_some(bevy::render::render_resource::Face::Back),
                "{kind:?} cull_mode"
            );
        }
    }

    #[cfg(feature = "editor")]
    #[test]
    fn the_relief_is_lit_from_the_side_the_light_is_on() {
        // Two conventions meet here and neither is wrong: the relief the
        // engine paints points its green DOWN the picture, and the tangents
        // Bevy means carry a bitangent that points UP it. Unflipped, every
        // fold of a sleeve and every pore was lit from below, and it took a
        // person to notice, because a bump lit upside down is a dent.
        //
        // So: an upright picture on an upright square, a surface in it that
        // rises toward the bottom edge, and the normal the shader would light
        // by, worked out as `apply_normal_mapping` does. It has to lean UP.
        use bevy::mesh::VertexAttributeValues;
        use bevy_symbios_texture::normal::{BoundaryMode, height_to_normal};
        const SIDE: u32 = 8;
        let rising: Vec<f64> = (0..SIDE * SIDE)
            .map(|texel| f64::from(texel / SIDE) / f64::from(SIDE))
            .collect();
        let relief = height_to_normal(&rising, SIDE, SIDE, 256.0, BoundaryMode::Clamp);
        let middle = ((SIDE / 2 * SIDE + SIDE / 2) * 4) as usize;
        let part = |channel: usize| f32::from(relief[middle + channel]) / 127.5 - 1.0;

        let mut square = Mesh::from(Rectangle::new(1.0, 1.0));
        crate::tangents::generate(&mut square);
        let Some(VertexAttributeValues::Float32x4(tangents)) =
            square.attribute(Mesh::ATTRIBUTE_TANGENT)
        else {
            panic!("no tangents");
        };
        let along = Vec4::from_array(tangents[0]);
        let across = along.w * Vec3::Z.cross(along.truncate());
        let maps = unmapped();
        for kind in [MeshKind::Skin, MeshKind::Cloth] {
            let flips = material_for(kind, &maps, Some(&maps), None).flip_normal_map_y;
            let green = if flips { -part(1) } else { part(1) };
            let lit = part(0) * along.truncate() + green * across + part(2) * Vec3::Z;
            assert!(lit.y > 0.3, "{kind:?} is lit by {lit}");
        }
    }

    #[test]
    fn hair_samples_the_single_hairs_and_only_a_veil_is_seen_through() {
        // #47, #68. Skin samples its atlas, and nothing else here samples an image
        // of its own. The hairs' image has no hole in it, on a head or in a mane,
        // so an opaque material draws all there is; an engine that cuts locks out
        // of it again wants a mask here.
        let maps = unmapped();
        for kind in KINDS {
            let material = material_for(kind, &maps, None, None);
            let samples = material.base_color_texture.as_ref() == Some(&STRANDS);
            assert_eq!(samples, kind == MeshKind::Hair, "{kind:?}");
            let through = match material.alpha_mode {
                AlphaMode::Opaque => false,
                AlphaMode::Blend => true,
                other => panic!("{kind:?} is drawn as {other:?}"),
            };
            assert_eq!(through, kind == MeshKind::Veil, "{kind:?}");
        }
        let horse = symbios_avatar::animal::species::named("horse").expect("a horse");
        let horse = Archetype::Animal(symbios_avatar::AnimalParams::of(horse));
        for archetype in [Archetype::default(), horse] {
            let body = Avatar::build(&AvatarRecord::new("Hairy", archetype)).expect("builds");
            let texels = body.strand_mask().rgba.as_chunks::<4>().0;
            assert!(texels.iter().all(|texel| texel[3] == u8::MAX));
        }
    }

    /// The skin meshes a fresh body in `app` draws, counted from the engine's
    /// own list: the body and the eyelids, which are skin too.
    fn skin_meshes(app: &App, root: Entity) -> usize {
        app.world()
            .get::<AvatarBody>(root)
            .expect("built")
            .avatar
            .drawn(0.0)
            .iter()
            .filter(|mesh| mesh.kind == MeshKind::Skin)
            .count()
    }

    /// Every material a body is drawn with, both kinds of handle resolved:
    /// the plain ones, and the bases of the skin's.
    fn drawn_materials(app: &mut App) -> (Vec<StandardMaterial>, Vec<StandardMaterial>) {
        let mut plain = app.world_mut().query::<&MeshMaterial3d<StandardMaterial>>();
        let plain: Vec<_> = plain.iter(app.world()).map(|m| m.0.clone()).collect();
        let mut skins = app
            .world_mut()
            .query::<&MeshMaterial3d<crate::SkinMaterial>>();
        let skins: Vec<_> = skins.iter(app.world()).map(|m| m.0.clone()).collect();
        let world = app.world();
        let plain = plain
            .iter()
            .map(|handle| {
                world
                    .resource::<Assets<StandardMaterial>>()
                    .get(handle)
                    .expect("a plain material is in its store")
                    .clone()
            })
            .collect();
        let skins = skins
            .iter()
            .map(|handle| {
                world
                    .resource::<Assets<crate::SkinMaterial>>()
                    .get(handle)
                    .expect("a skin material is in its store")
                    .base
                    .clone()
            })
            .collect();
        (plain, skins)
    }

    #[test]
    fn the_skin_takes_the_skin_material_where_the_world_has_its_store() {
        // #64. Where the app registered `SkinMaterial`, every skin mesh is
        // drawn with one and no skin mesh with a plain material; every other
        // kind, whose store this world has not, with a plain material each. The
        // control below is the same body in a world without the store.
        let mut app = app();
        app.init_asset::<crate::SkinMaterial>();
        let root = spawn(&mut app);
        let skin = skin_meshes(&app, root);
        assert!(skin > 0, "a body drew no skin");
        let (plain, skins) = drawn_materials(&mut app);
        assert_eq!(skins.len(), skin, "skin meshes on the skin material");
        assert!(
            skins.iter().all(|m| is_skin(app.world(), m)),
            "a skin material's base does not sample the atlas"
        );
        assert!(
            !plain.iter().any(|m| is_skin(app.world(), m)),
            "a skin mesh kept a plain material"
        );
        let budget = app
            .world()
            .get::<AvatarBody>(root)
            .expect("built")
            .avatar
            .budget
            .meshes;
        assert_eq!(
            plain.len() + skins.len(),
            budget + 1,
            "every mesh and the far hair tier, one material each"
        );
        let mut both = app.world_mut().query_filtered::<(), (
            With<MeshMaterial3d<StandardMaterial>>,
            With<MeshMaterial3d<crate::SkinMaterial>>,
        )>();
        assert_eq!(
            both.iter(app.world()).count(),
            0,
            "a mesh with two materials"
        );
        // Hair, cloth and eyes as before: the hair still drawn through the single
        // hairs, and only it and the clothes from both sides.
        let hair = plain
            .iter()
            .filter(|m| m.base_color_texture.as_ref() == Some(&STRANDS))
            .count();
        assert_eq!(hair, 2, "the near and far hair share one plain material");
        assert!(plain.iter().all(|m| {
            let hair = m.base_color_texture.as_ref() == Some(&STRANDS);
            m.double_sided == (hair || is_cloth(app.world(), m))
        }));
    }

    /// Everything of a body that is no skin takes the body's material where the
    /// world has its store: the far hair the near one's, the light body the one all
    /// of them share, and a copy those of the first.
    #[test]
    fn what_is_no_skin_takes_the_body_material_where_the_world_has_its_store() {
        let mut app = app();
        app.init_asset::<crate::SkinMaterial>();
        app.init_asset::<BodyMaterial>();
        let mut roots = Vec::new();
        for name in ["One", "Other"] {
            let mut asked = SpawnAvatar::from(AvatarRecord::new(name, Archetype::default()));
            asked.config.atlas = 64;
            asked.config.far_body = Some(symbios_avatar::far::TRIANGLES);
            roots.push(app.world_mut().spawn(asked).id());
        }
        app.update();
        let copy = app.world_mut().spawn_empty().id();
        copy_avatar(&mut app.world_mut().commands(), roots[0], copy);
        app.world_mut().flush();

        let drawn = app.world_mut().query_filtered::<(
            &ChildOf,
            Option<&MeshMaterial3d<BodyMaterial>>,
            Has<MeshMaterial3d<crate::SkinMaterial>>,
            Has<MeshMaterial3d<StandardMaterial>>,
            Option<&HairTier>,
            Option<&BodyTier>,
        ), With<Mesh3d>>();
        let world = app.world();
        let of = |root| {
            let (mut hair, mut far, mut others, mut skins) = (Vec::new(), Vec::new(), 0, 0);
            for (_, own, skin, plain, lock, tier) in drawn
                .iter_manual(world)
                .filter(|one| one.0.parent() == root)
            {
                assert!(!plain, "a part of a body on a plain material");
                assert!(own.is_some() != skin, "one material to a mesh");
                let Some(own) = own else {
                    skins += 1;
                    continue;
                };
                let store = world.resource::<Assets<BodyMaterial>>();
                assert!(store.contains(&own.0), "a material that is in no store");
                if lock.is_some() {
                    hair.push(own.0.clone());
                } else if tier == Some(&BodyTier::Far) {
                    far.push(own.0.clone());
                } else {
                    others += 1;
                }
            }
            (hair, far, others, skins)
        };
        let [one, other, copied] = [roots[0], roots[1], copy].map(of);
        let (hair, far, others, skins) = &one;
        assert!(hair.len() == 2 && hair[0] == hair[1], "{hair:?}");
        assert!(far.len() == 1 && *others > 0 && *skins > 0);
        assert_eq!(far, &other.1, "one material for every light body");
        assert_ne!(hair[0], other.0[0], "each its own hair");
        assert_eq!(one, copied);
    }

    #[test]
    fn without_the_store_the_skin_is_drawn_as_it_always_was() {
        // The fallback (#64): a world with no `Assets<SkinMaterial>`, which is
        // every app built without the plugin, draws every mesh with a plain
        // material, the skin's included - the entity tree before #64.
        let mut app = app();
        let root = spawn(&mut app);
        let skin = skin_meshes(&app, root);
        assert!(
            !app.world()
                .contains_resource::<Assets<crate::SkinMaterial>>()
        );
        let (plain, skins) = drawn_materials(&mut app);
        assert!(skins.is_empty());
        let painted = plain.iter().filter(|m| is_skin(app.world(), m)).count();
        assert_eq!(painted, skin);
    }

    #[test]
    fn skin_reflects_at_0_42_on_both_paths_and_nothing_else_moved() {
        // #64: Filament's skin, an F0 of 2.8%, wherever the skin is drawn
        // from - the skin material's base or the plain fallback. The other
        // kinds keep the reflectances they had.
        for registered in [false, true] {
            let mut app = app();
            if registered {
                app.init_asset::<crate::SkinMaterial>();
            }
            spawn(&mut app);
            let (plain, skins) = drawn_materials(&mut app);
            let skin: Vec<_> = plain
                .iter()
                .chain(&skins)
                .filter(|m| is_skin(app.world(), m))
                .collect();
            assert!(!skin.is_empty(), "registered {registered}: no skin drawn");
            for material in skin {
                assert!(
                    (material.reflectance - 0.42).abs() < 1e-6,
                    "registered {registered}: skin reflects at {}",
                    material.reflectance
                );
            }
        }
        let maps = unmapped();
        let plain = StandardMaterial::default().reflectance;
        for (kind, wanted) in [
            (MeshKind::Skin, 0.42),
            (MeshKind::Hair, 0.25),
            (MeshKind::Cloth, plain),
            (MeshKind::Eye, plain),
        ] {
            let got = material_for(kind, &maps, None, None).reflectance;
            assert!((got - wanted).abs() < 1e-6, "{kind:?} reflects at {got}");
        }
        // The F0 the number is for, by Bevy's own map (bevy_pbr
        // `render/pbr_functions.wesl` 277-280).
        let f0 = 0.16 * SKIN_REFLECTANCE * SKIN_REFLECTANCE;
        assert!((f0 - 0.028).abs() < 0.0005, "skin's F0 is {f0}");
    }

    #[test]
    fn no_material_asks_for_anisotropy() {
        // #46, and both ways of turning it on are closed. Bevy 0.19 and 0.20 build the
        // anisotropy frame only when bevy_pbr carries its
        // pbr_anisotropy_texture feature, which this crate does not enable -
        // yet a non-zero strength still switches the anisotropic lighting on
        // without it, through a zero tangent, and on the #46 sheet every head
        // of hair came out blown-out white. Enabling the feature is the other
        // way, and it binds one more texture on every StandardMaterial in the
        // consuming app: overlands' terrain material already sits at WebGL2's
        // sixteen, where one texture more once panicked pipeline creation
        // (overlands #245).
        //
        // Asked the way Bevy asks it: the anisotropic lighting is keyed on a
        // strength above zero.
        let maps = unmapped();
        for kind in KINDS {
            let strength = material_for(kind, &maps, None, None).anisotropy_strength;
            assert!(
                strength <= 0.0,
                "{kind:?} asks for anisotropy at {strength}"
            );
        }
    }

    /// What is drawn under `root`: its mesh, its tiers and where they begin and end.
    fn parts(app: &mut App, root: Entity) -> Vec<(AssetId<Mesh>, Option<BodyTier>, [f32; 2])> {
        let world = app.world_mut();
        let mut drawn = world.query::<(
            &ChildOf,
            &Mesh3d,
            Option<&BodyTier>,
            Option<&VisibilityRange>,
        )>();
        drawn
            .iter(world)
            .filter(|(under, ..)| under.parent() == root)
            .map(|(_, mesh, tier, range)| {
                let over = range.map_or([0.0, f32::MAX], |range| {
                    [range.start_margin.start, range.end_margin.end]
                });
                (mesh.id(), tier.copied(), over)
            })
            .collect()
    }

    /// A body with a light one beside it is drawn whole up to the switch and as one
    /// mesh from there on, its far hair no farther than the rest of it; a changed
    /// switch moves all of it, and so does what a body's own size makes of it.
    #[test]
    fn a_light_body_takes_over_where_the_whole_one_ends() {
        let mut app = app();
        let mut asked = SpawnAvatar::from(AvatarRecord::new("Far", Archetype::default()));
        asked.config.atlas = 64;
        asked.config.far_body = Some(symbios_avatar::far::TRIANGLES);
        let root = app.world_mut().spawn(asked).id();
        app.update();
        for (switch, reach) in [(BODY_SWITCH, 1.0), (9.0, 1.0), (27.0, 3.0)] {
            app.world_mut().resource_mut::<BodyLod>().switch = switch / reach;
            app.world_mut().entity_mut(root).insert(BodyReach(reach));
            app.update();
            let drawn = parts(&mut app, root);
            let far: Vec<_> = drawn
                .iter()
                .filter(|own| own.1 == Some(BodyTier::Far))
                .collect();
            assert_eq!(far.len(), 1, "one light body");
            let [from, to] = far[0].2;
            assert!(
                (from - switch).abs() < 1e-4 && to >= f32::MAX,
                "{from} {to}"
            );
            assert!(drawn.len() > 3);
            for (_, tier, [from, to]) in &drawn {
                assert!(
                    tier.is_some(),
                    "a mesh with no end is drawn beside the light body"
                );
                assert!(*tier == Some(BodyTier::Far) || (from <= to && *to <= switch));
            }
        }
    }

    /// A copy is drawn from the first one's own meshes, on joints of its own.
    #[test]
    fn a_copy_shares_what_is_drawn_and_moves_by_itself() {
        let mut app = app();
        let first = spawn(&mut app);
        let second = app.world_mut().spawn_empty().id();
        copy_avatar(&mut app.world_mut().commands(), first, second);
        app.world_mut().flush();
        let of = |app: &mut App, root| {
            let mut own: Vec<_> = parts(app, root).into_iter().map(|own| own.0).collect();
            own.sort_unstable();
            own
        };
        assert_eq!(of(&mut app, first), of(&mut app, second));
        let world = app.world();
        let body = |at| world.get::<AvatarBody>(at).expect("a body");
        assert!(Arc::ptr_eq(&body(first).avatar, &body(second).avatar));
        let joints = |at| world.get::<AvatarJoints>(at).expect("joints").0.clone();
        let (own, other) = (joints(first), joints(second));
        assert_eq!(own.len(), other.len());
        assert!(own.iter().all(|joint| !other.contains(joint)));

        // One turns its head; the other does not.
        let mut pose = Pose::rest(&body(first).avatar.rig);
        pose.rotations[3] = Quat::from_rotation_y(0.7);
        app.world_mut().entity_mut(second).insert(AvatarPose(pose));
        app.update();
        let turned = |app: &App, joint| app.world().get::<Transform>(joint).unwrap().rotation;
        assert_eq!(turned(&app, own[3]), Quat::IDENTITY);
        assert_eq!(turned(&app, other[3]), Quat::from_rotation_y(0.7));

        // And it stays when the first one goes.
        app.world_mut().entity_mut(first).despawn();
        app.update();
        let left = parts(&mut app, second);
        let meshes = app.world().resource::<Assets<Mesh>>();
        assert!(!left.is_empty() && left.iter().all(|own| meshes.get(own.0).is_some()));
    }
}
