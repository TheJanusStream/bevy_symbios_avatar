//! The fur an animal wears where the camera is near: layers over its painted
//! skin, made when they are first wanted.
//!
//! An animal is whole without this. Its skin is painted with the coat it
//! wears, and from a few metres on that is all there is to see. Up close the
//! engine's [`Pelt`] says how the hair stands, and
//! this module makes meshes of it: a coarse net of the skin's own vertices
//! again and again, each a little further out along the hair, in **one**
//! skinned mesh that [`FurMaterial`] cuts to single hairs. Bevy moves it with the body's joints
//! like any other of its meshes.
//!
//! # By distance
//!
//! [`FurLod`] has the numbers: many layers close by, fewer in two steps further
//! off, none beyond. Each step carries an abrupt [`VisibilityRange`] as the
//! hair's tiers do ([`crate::HairLod`]), and no dither shader is compiled,
//! which WebGL2 cannot take. The far steps are cheap and matter most: hair
//! standing off an animal's outline, and the shade between its locks, are seen
//! from much further than any single hair. Where the last one ends the painted
//! skin takes the shade over: see `shade_locks`.
//!
//! **A step's mesh is made when a camera comes near it**, not with the body: it
//! is up to a few megabytes, and most animals in a world are never seen that
//! close. [`wear_fur`] makes one piece a frame at most, begins a step of a
//! walker before the layers show, and lets them go again a few further on.
//!
//! **A crowd shares** [`FurLod::budget`] layers: first the thinnest coat for as
//! many as can have one, the nearest first, then better ones for the nearest.
//! In a browser a layer costs its vertices and hardly its pixels, so the
//! budget is what a crowd costs, however large it is on the screen.
//!
//! # On a body without a pelt
//!
//! Nothing: no component, no mesh, no draw, no other picture.

#![expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bytes, texels and layers: small numbers, none below nought"
)]

use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::VisibilityRange;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::NotShadowCaster;
use bevy::mesh::skinning::SkinnedMesh;
use bevy::mesh::{
    Indices, MeshVertexAttribute, PrimitiveTopology, VertexAttributeValues, VertexFormat,
};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use symbios_avatar::animal::{self, Pelt, pelt};
use symbios_avatar::rig::skin::Influence;
use symbios_avatar::{MeshKind, PolyMesh};

use crate::fur_material::{self, FurMaterial};
use crate::spawn::AvatarBody;

/// Where fur is worn and how much of it: one value for the app, as
/// [`HairLod`](crate::HairLod) is. Change it and every animal follows.
///
/// Distances are the camera's from the body's root, in metres. They were
/// chosen by looking, on a 1080-line camera with Bevy's own 45 degrees: a lens
/// that shows the same animal larger wants them longer.
#[derive(Resource, Debug, Clone, PartialEq)]
pub struct FurLod {
    /// The steps, nearest first. None at all, or steps of no layers, and every
    /// animal goes in its painted skin.
    pub steps: Vec<FurStep>,
    /// How many layers all animals together wear at one time. What a crowd
    /// round the camera may cost at the most.
    pub budget: usize,
}

/// One step of [`FurLod`]: nearer than `until` an animal wears `layers`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FurStep {
    /// Where the step ends, in metres from the camera.
    pub until: f32,
    /// How many layers it has.
    pub layers: usize,
}

impl Default for FurLod {
    fn default() -> Self {
        let step = |until, layers| FurStep { until, layers };
        Self {
            steps: vec![step(4.0, 12), step(8.0, 6), step(16.0, 3)],
            budget: 48,
        }
    }
}

/// How far before its range begins a step's mesh is made, in metres: a stride,
/// so that it is there when it is first seen.
const AHEAD: f32 = 1.0;

/// How far outside its range a step's mesh is kept, in metres.
const KEPT: f32 = 3.0;

/// How much nearer than a body that wears its fur another has to be to be
/// served before it: two at one distance would take turns.
const RIVAL: f32 = 0.85;

/// On a mesh of fur: which of [`FurLod::steps`] it is.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FurTier(pub usize);

impl FurLod {
    /// The step an animal `off` metres away wears: past the last if none.
    fn step(&self, off: f32) -> usize {
        self.steps
            .iter()
            .position(|step| off < step.until)
            .unwrap_or(self.steps.len())
    }

    /// The step each animal gets out of the budget, given how far off they are,
    /// who is served first in front.
    ///
    /// First the cheapest coat for as many as can have one, and then a better
    /// one for the first: between bare skin and three layers lies more than
    /// between three and twelve, so one bare animal in a furred pack is seen
    /// at once.
    fn share(&self, offs: impl Iterator<Item = f32>) -> Vec<usize> {
        let layers = |step: usize| self.steps.get(step).map_or(0, |step| step.layers);
        let mut left = self.budget;
        let mut shares: Vec<(usize, usize)> = offs
            .map(|off| {
                let own = self.step(off);
                let least = (own..self.steps.len())
                    .rev()
                    .find(|&step| layers(step) > 0 && layers(step) <= left)
                    .unwrap_or(self.steps.len());
                left -= layers(least);
                (own, least)
            })
            .collect();
        for (own, step) in &mut shares {
            left += layers(*step);
            *step = (*own..*step)
                .find(|&step| layers(step) <= left)
                .unwrap_or(*step);
            left -= layers(*step);
        }
        shares.into_iter().map(|(_, step)| step).collect()
    }

    /// Where a step begins.
    fn from(&self, step: usize) -> f32 {
        step.checked_sub(1)
            .map_or(0.0, |finer| self.steps[finer].until)
    }

    /// The range a step draws over, where the next finer one there is to see
    /// is `finer`: from the end of that one, or from the camera on.
    #[must_use]
    pub fn range(&self, step: usize, finer: Option<usize>) -> VisibilityRange {
        let from = finer.map_or(0.0, |finer| self.steps[finer].until);
        VisibilityRange::abrupt(from, self.steps[step].until.max(from))
    }
}

/// On the root of an animal that has a pelt: what its fur is made with, and
/// the layers it has on at the moment.
#[derive(Component, Debug, Clone)]
pub struct FurCoat {
    material: Handle<FurMaterial>,
    skin: SkinnedMesh,
    /// What its layers are made of, from when some are first wanted until none
    /// are worn.
    fur: Option<Arc<Fur>>,
    /// Its mesh for each step, where it has one.
    worn: Vec<Option<Entity>>,
    /// The finest step the budget leaves it.
    finest: usize,
}

impl FurCoat {
    /// The same coat on another body of the same make, which has none of its layers
    /// on yet.
    pub(crate) fn on(&self, skin: SkinnedMesh) -> Self {
        Self {
            material: self.material.clone(),
            skin,
            fur: self.fur.clone(),
            worn: Vec::new(),
            finest: usize::MAX,
        }
    }
}

/// The picture of single hairs, one for the whole app: made at its start.
const HAIRS: Handle<Image> = bevy::asset::uuid_handle!("0c5f6b0e-3a52-4f0b-9b57-6d2f9c1e7a45");

/// Makes the picture of hairs, where there is a store of pictures and none yet:
/// two milliseconds that would else fall into the frame of the first animal.
pub(crate) fn lay_hairs(images: Option<ResMut<Assets<Image>>>) {
    if let Some(mut images) = images
        && !images.contains(&HAIRS)
        && let Err(error) = images.insert(&HAIRS, hairs_image())
    {
        warn!("the picture of hairs did not upload, so no fur is drawn: {error}");
    }
}

/// The command that gives a body with a pelt its [`FurCoat`], where the world
/// has the store fur is drawn from: [`skin_material`](crate::skin_material)
/// says why it is one.
pub(crate) fn dress(
    sheet: Handle<Image>,
    skin: SkinnedMesh,
) -> impl FnOnce(EntityWorldMut) + Send + 'static {
    move |mut root: EntityWorldMut| {
        let material = root.world_scope(|world| {
            let mut furs = world.get_resource_mut::<Assets<FurMaterial>>()?;
            Some(furs.add(fur_material::of(sheet, HAIRS)))
        });
        if let Some(material) = material {
            root.insert(FurCoat {
                material,
                skin,
                fur: None,
                worn: Vec::new(),
                finest: usize::MAX,
            });
        }
    }
}

/// Puts layers on the animals a camera is near and takes them off the others.
///
/// The nearest of the cameras that draw a world counts, asleep or awake: one
/// that is woken for a single frame has no time to have fur made.
pub fn wear_fur(
    mut commands: Commands,
    lod: Res<FurLod>,
    mut meshes: ResMut<Assets<Mesh>>,
    cameras: Query<&GlobalTransform, With<Camera3d>>,
    mut coats: Query<(Entity, &mut FurCoat, &AvatarBody, &GlobalTransform)>,
    mut layers: Query<(&mut VisibilityRange, &mut Visibility), With<FurTier>>,
) {
    let eyes: Vec<Vec3> = cameras.iter().map(GlobalTransform::translation).collect();
    let mut near: Vec<(f32, f32, Entity)> = coats
        .iter_mut()
        // Where a body of this very frame stands is not worked out yet: it
        // says nought, and would push in front of whoever is near that.
        .filter(|(_, coat, ..)| !coat.is_added())
        .map(|(entity, coat, _, at)| {
            let off = eyes
                .iter()
                .map(|eye| eye.distance(at.translation()))
                .fold(f32::INFINITY, f32::min);
            // Who has what it wants keeps it against one hardly nearer.
            let served = coat.finest <= lod.step(off);
            (off * if served { RIVAL } else { 1.0 }, off, entity)
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));

    let afresh = lod.is_changed();
    let shares = lod.share(near.iter().map(|&(_, off, _)| off));
    let mut made = false;
    for ((_, off, entity), finest) in near.into_iter().zip(shares) {
        let Ok((root, mut coat, body, _)) = coats.get_mut(entity) else {
            continue;
        };
        let coat = coat.bypass_change_detection();
        if afresh {
            for old in coat.worn.drain(..).flatten() {
                undress(&mut commands, old);
            }
        }
        coat.worn.resize(lod.steps.len(), None);
        coat.finest = finest;

        for step in 0..lod.steps.len() {
            let FurStep {
                until,
                layers: count,
            } = lod.steps[step];
            // One the budget put in a finer one's place is wanted nearer too.
            let from = if step <= coat.finest {
                0.0
            } else {
                lod.from(step)
            };
            let outside = (off - until).max(from - off);
            if let Some(old) = coat.worn[step]
                && (outside > KEPT || !layers.contains(old))
            {
                undress(&mut commands, old);
                coat.worn[step] = None;
            }
            let wanted = step >= coat.finest && outside < AHEAD && count > 0;
            if made || coat.worn[step].is_some() || !wanted {
                continue;
            }
            made = true;
            let Some(fur) = &coat.fur else {
                // That is a frame's work by itself.
                let fur = fur_of(body);
                // An elephant or a pig has a pelt of no length: it takes its coat
                // off, and with it its share of the budget.
                if fur.as_ref().is_none_or(Fur::is_bare)
                    && let Ok(mut bare) = commands.get_entity(root)
                {
                    bare.try_remove::<FurCoat>();
                }
                coat.fur = fur.map(Arc::new);
                continue;
            };
            let mesh = meshes.add(fur.mesh(count));
            let worn = commands.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(coat.material.clone()),
                Transform::default(),
                coat.skin.clone(),
                NotShadowCaster,
                FurTier(step),
                lod.range(step, None),
                Visibility::default(),
                ChildOf(root),
            ));
            coat.worn[step] = Some(worn.id());
        }
        if coat.worn.iter().all(Option::is_none) && lod.step(off - AHEAD) == lod.steps.len() {
            coat.fur = None;
        }

        // Each draws from where the finer one beside it ends.
        let mut finer = None;
        for step in 0..lod.steps.len() {
            let Some((mut range, mut seen)) =
                coat.worn[step].and_then(|own| layers.get_mut(own).ok())
            else {
                continue;
            };
            // Written only when they move: a changed range has Bevy write its
            // whole table of them anew.
            let shown = step >= coat.finest;
            seen.set_if_neq(if shown {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
            if shown {
                range.set_if_neq(lod.range(step, finer));
                finer = Some(step);
            }
        }
    }
}

fn undress(commands: &mut Commands, layers: Entity) {
    // It may be gone already, with the body it was on.
    if let Ok(mut old) = commands.get_entity(layers) {
        old.try_despawn();
    }
}

fn fur_of(body: &AvatarBody) -> Option<Fur> {
    let pelt = body.avatar.pelt.as_ref()?;
    let skin = body
        .avatar
        .meshes
        .iter()
        .find(|mesh| mesh.kind == MeshKind::Skin)?;
    Some(Fur::of(&skin.mesh, pelt))
}

/// The highest a vertex can say it lies in the hair, where a hair's tip is one:
/// its colour is a byte, and past this nothing is kept anyway.
pub const HIGHEST: f32 = 1.25;

/// The colour of a fur's vertex as four bytes: Bevy's own attribute, in a
/// quarter of its room. A mesh is drawn by an attribute's number and the
/// format it came in.
///
/// Room is what a layer costs in a browser. wgpu asks WebGL for every buffer
/// as one that changes often, Chromium keeps such a one in the computer's
/// memory and not on the card, and each frame fetches every vertex and index
/// of every layer from there.
const HEIGHT: MeshVertexAttribute = MeshVertexAttribute {
    format: VertexFormat::Unorm8x4,
    ..Mesh::ATTRIBUTE_COLOR
};

/// The same for which way it faces: hair is no mirror.
const FACES: MeshVertexAttribute = MeshVertexAttribute {
    format: VertexFormat::Snorm8x4,
    ..Mesh::ATTRIBUTE_NORMAL
};

/// The same for its place on the sheet, which the engine keeps no finer.
const SHEET: MeshVertexAttribute = MeshVertexAttribute {
    format: VertexFormat::Unorm16x2,
    ..Mesh::ATTRIBUTE_UV_0
};

/// The same for the joints that hold it, of which a body has at most 256.
const JOINTS: MeshVertexAttribute = MeshVertexAttribute {
    format: VertexFormat::Uint8x4,
    ..Mesh::ATTRIBUTE_JOINT_INDEX
};

/// The same for how much each joint holds.
const HOLDS: MeshVertexAttribute = MeshVertexAttribute {
    format: VertexFormat::Unorm16x4,
    ..Mesh::ATTRIBUTE_JOINT_WEIGHT
};

/// How much each joint holds, in [`HOLDS`]'s steps, which add up to the whole.
///
/// To the step: a bone's place in the world is in its matrix, so shares that are
/// one step short of a whole draw a vertex a 65,535th of the way to the middle of
/// the world, which 2,400 m from there is nearly four centimetres.
fn holds(hold: &[Influence; 4]) -> [u16; 4] {
    let mut steps = hold.map(|own| (own.weight * 65535.0).round() as i32);
    let left = 65535 - steps.iter().sum::<i32>();
    if let Some(most) = steps.iter_mut().max() {
        *most += left;
    }
    steps.map(|own| own.clamp(0, 65535) as u16)
}

/// An animal's fur taken apart, so that any number of layers is quickly made.
///
/// **Of three layers the engine makes** ([`Pelt::shells`]). A layer's place in
/// the hair is a share `s` between nought and one, and where the engine puts a
/// vertex of it is a polynomial in `s` of the second degree: straight out with
/// `s`, and along the skin with the square of its height. So three layers say
/// where every other lies, and nothing of the engine's rule is written out
/// again here; a test holds the layers to the engine's own.
#[derive(Debug, Clone, Default)]
pub struct Fur {
    /// Where a vertex lies, and how high in the hair: what is there at `s`
    /// nought, what grows with `s` and what with its square.
    lies: Vec<[[f32; 4]; 3]>,
    normals: Vec<[i8; 4]>,
    uvs: Vec<[u16; 2]>,
    strands: Vec<[f32; 2]>,
    joints: Vec<[u8; 4]>,
    holds: Vec<[u16; 4]>,
    /// One layer's triangles.
    corners: Vec<u32>,
}

impl Fur {
    /// The fur `pelt` over `skin`, the mesh it belongs to.
    ///
    /// None of it ([`Self::is_bare`]) on a body with more than 256 joints, which
    /// is more than Bevy moves a mesh by in a browser. The engine keeps under that,
    /// and one that does not must not take the app down with it.
    #[must_use]
    pub fn of(skin: &PolyMesh, pelt: &Pelt) -> Self {
        let few = |hold: &[Influence; 4]| hold.iter().all(|own| u8::try_from(own.joint).is_ok());
        if !skin.skin.iter().all(few) {
            return Self::default();
        }
        let shells = pelt.shells(skin, 3, animal::UNDER);
        let count = shells.positions.len() / 3;
        let at = |vertex: usize| shells.positions[vertex].extend(shells.high[vertex]);
        let lies = (0..count)
            .map(|vertex| {
                // Through the layers at a third, two thirds and one.
                let [a, b, c] = [0, 1, 2].map(|layer| at(vertex + layer * count));
                let square = (a - 2.0 * b + c) * 4.5;
                let grows = (b - a) * 3.0 - square;
                [c - grows - square, grows, square].map(|own| own.to_array())
            })
            .collect();
        Self {
            lies,
            normals: shells.normals[..count]
                .iter()
                .map(|normal| (*normal * 127.0).round().extend(0.0).to_array())
                .map(|normal| normal.map(|own| own as i8))
                .collect(),
            uvs: shells.uvs[..count]
                .iter()
                .map(|at| at.to_array().map(|own| (own * 65535.0).round() as u16))
                .collect(),
            strands: shells.strand[..count].iter().map(Vec2::to_array).collect(),
            joints: shells.skin[..count]
                .iter()
                .map(|hold| hold.map(|own| own.joint as u8))
                .collect(),
            holds: shells.skin[..count].iter().map(holds).collect(),
            corners: shells.indices[..shells.indices.len() / 3].to_vec(),
        }
    }

    /// Whether there is no hair on it that is long enough to see.
    #[must_use]
    pub fn is_bare(&self) -> bool {
        self.corners.is_empty()
    }

    /// `count` layers of it: one mesh, skinned as the skin is.
    ///
    /// **The outermost layer comes first**, where the engine has it last. Seen
    /// from outside it lies nearest, and what it covers is then never lit: in
    /// the other order each layer would be lit and painted over by the next.
    ///
    /// A vertex's colour says how high in the hair it lies, in its red
    /// ([`HIGHEST`]), and in its green how high the hair counts as at the least.
    /// That is nothing but on the lowest layer, the fur's floor, which is so
    /// kept whole: what is seen between two locks is dark fur and not the
    /// painted skin, which is lit as if it stood free. Where the hair gets too
    /// short the engine lifts a vertex past that, and the floor thins out too.
    #[must_use]
    pub fn mesh(&self, count: usize) -> Mesh {
        let own = self.lies.len();
        let byte = |high: f32| (high / HIGHEST * 255.0 + 0.5) as u8;
        let mut positions = Vec::with_capacity(own * count);
        let mut heights = Vec::with_capacity(own * count);
        for layer in (1..=count).rev() {
            let s = layer as f32 / count as f32;
            let high = animal::UNDER + (1.0 - animal::UNDER) * s + 0.15;
            let floor = if layer == 1 { byte(high) } else { 0 };
            for [still, grows, square] in &self.lies {
                let at = |k: usize| still[k] + s * (grows[k] + s * square[k]);
                positions.push([at(0), at(1), at(2)]);
                heights.push([byte(at(3)), floor, 0, 255]);
            }
        }
        // The renderer's alone: nobody reads a layer back, and a browser
        // never gives memory back it once had.
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(
            FACES,
            VertexAttributeValues::Snorm8x4(self.normals.repeat(count)),
        )
        .with_inserted_attribute(
            SHEET,
            VertexAttributeValues::Unorm16x2(self.uvs.repeat(count)),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, self.strands.repeat(count))
        .with_inserted_attribute(HEIGHT, VertexAttributeValues::Unorm8x4(heights))
        .with_inserted_attribute(
            JOINTS,
            VertexAttributeValues::Uint8x4(self.joints.repeat(count)),
        )
        .with_inserted_attribute(
            HOLDS,
            VertexAttributeValues::Unorm16x4(self.holds.repeat(count)),
        )
        .with_inserted_indices(self.indices(count))
    }

    /// The triangles of `count` layers, in two bytes a corner where that can
    /// name every vertex.
    fn indices(&self, count: usize) -> Indices {
        let own = self.lies.len();
        let all = (0..count).flat_map(|layer| {
            let first = (layer * own) as u32;
            self.corners.iter().map(move |corner| corner + first)
        });
        // The last number is never a vertex's: WebGL2 begins a strip anew there.
        if own * count < usize::from(u16::MAX) {
            Indices::U16(all.map(|corner| corner as u16).collect())
        } else {
            Indices::U32(all.collect())
        }
    }
}

/// How long the hair is, in metres, where the painted skin begins to show the
/// shade between its locks, and where it shows all of it: about where the
/// engine's layers begin to stand.
const SHAG: [f32; 2] = [0.0035, 0.0075];

/// Tells an animal's skin where it has long hair, in the alpha of its vertices'
/// colours: one where it is bare, a half where it is shaggy.
///
/// The painted skin is smooth under its paint, and beside an animal in fur one
/// in its skin looks shorn. [`skin_material`](crate::skin_material) shades it
/// where this says so as the fur is shaded there, by the same alpha of the
/// sheet, so the coat stays as dark and as rough where the layers end. Every
/// other body's vertices have an alpha of one.
pub(crate) fn shade_locks(mesh: &mut Mesh, pelt: &Pelt) {
    let white = || vec![[1.0; 4]; pelt.long.len()];
    let mut colours = match mesh.remove_attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(own)) if own.len() == pelt.long.len() => own,
        _ => white(),
    };
    let [from, to] = SHAG;
    for (colour, long) in colours.iter_mut().zip(&pelt.long) {
        let shag = ((long - from) / (to - from)).clamp(0.0, 1.0);
        colour[3] = 1.0 - 0.5 * shag;
    }
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
}

/// The engine's picture of single hairs, as a texture that repeats and has
/// every smaller size of itself.
///
/// **A smaller size keeps how many hairs reach how high.** Averaged as a colour
/// is, a picture of tall and short hairs becomes one of middling ones, which
/// no upper layer keeps: fur would go bald with distance, or solid nearer the
/// root. So the averages only say which texel is higher than which, and the
/// heights handed out in that order are the ones of the full picture.
#[must_use]
pub fn hairs_image() -> Image {
    let tile = pelt::tile();
    let side = pelt::TEXELS;
    let mut heights: Vec<u8> = tile.iter().map(|texel| texel[0]).collect();
    heights.sort_unstable();
    let mut level: Vec<[f32; 4]> = tile.iter().map(|texel| texel.map(f32::from)).collect();
    let mut bytes = tile.as_flattened().to_vec();
    let mut across = side;
    while across > 1 {
        level = halved(&level, across);
        across /= 2;
        let mut order: Vec<usize> = (0..level.len()).collect();
        order.sort_by(|&a, &b| level[a][0].total_cmp(&level[b][0]));
        let mut smaller: Vec<[u8; 4]> = level
            .iter()
            .map(|texel| texel.map(|value| value.round() as u8))
            .collect();
        for (rank, &texel) in order.iter().enumerate() {
            smaller[texel][0] = heights[(2 * rank + 1) * heights.len() / (2 * order.len())];
        }
        bytes.extend(smaller.as_flattened());
    }
    let mut image = Image::new_uninit(
        Extent3d {
            width: side as u32,
            height: side as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    );
    image.texture_descriptor.mip_level_count = side.ilog2() + 1;
    image.data = Some(bytes);
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..default()
    });
    image
}

/// The next smaller size of a square picture: each texel the middle of four.
fn halved(level: &[[f32; 4]], across: usize) -> Vec<[f32; 4]> {
    let half = across / 2;
    (0..half * half)
        .map(|at| {
            let first = (at / half) * 2 * across + (at % half) * 2;
            let four = [first, first + 1, first + across, first + across + 1].map(|k| level[k]);
            std::array::from_fn(|k| (four[0][k] + four[1][k] + four[2][k] + four[3][k]) * 0.25)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SkinMaterial;
    use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
    use symbios_avatar::animal::species::GREY_WOLF;
    use symbios_avatar::{AnimalParams, Archetype, Avatar, AvatarConfig, AvatarRecord};

    fn wolf() -> Avatar {
        let config = AvatarConfig {
            atlas: 64,
            ..AvatarConfig::default()
        };
        animal::build(&GREY_WOLF, &GREY_WOLF.coats[0], &config).expect("a wolf")
    }

    /// A headless app with the plugin and one camera at nought.
    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            TransformPlugin,
            crate::AvatarPlugin,
        ));
        app.init_asset::<Mesh>();
        app.init_asset::<StandardMaterial>();
        app.init_asset::<Image>();
        app.init_asset::<SkinnedMeshInverseBindposes>();
        app.world_mut()
            .spawn((Camera3d::default(), Transform::default()));
        app
    }

    fn stand(app: &mut App, avatar: Avatar, off: f32) -> Entity {
        let root = app
            .world_mut()
            .spawn(Transform::from_xyz(off, 0.0, 0.0))
            .id();
        let mut own = Some(avatar);
        app.world_mut()
            .run_system_cached_with(put, (root, own.take()))
            .expect("it stands");
        root
    }

    fn put(
        In((root, avatar)): In<(Entity, Option<Avatar>)>,
        mut commands: Commands,
        mut meshes: ResMut<Assets<Mesh>>,
        mut materials: ResMut<Assets<StandardMaterial>>,
        mut images: ResMut<Assets<Image>>,
        mut bindposes: ResMut<Assets<SkinnedMeshInverseBindposes>>,
    ) {
        crate::spawn_avatar(
            &mut commands,
            root,
            avatar.expect("a body"),
            0.0,
            &mut meshes,
            &mut materials,
            &mut images,
            &mut bindposes,
        );
    }

    /// The steps `root` has on, and whether each may be drawn.
    fn worn(app: &mut App, root: Entity) -> Vec<(usize, bool)> {
        let mut steps: Vec<_> = app
            .world_mut()
            .query::<(&FurTier, &ChildOf, &Visibility, Has<NotShadowCaster>)>()
            .iter(app.world())
            .filter(|(_, of, ..)| of.parent() == root)
            .map(|(tier, _, seen, quiet)| {
                assert!(quiet, "a layer casts a shadow");
                (tier.0, *seen != Visibility::Hidden)
            })
            .collect();
        steps.sort_unstable();
        steps
    }

    /// Which steps of `root` a camera `off` metres away draws.
    fn drawn(app: &mut App, root: Entity, off: f32) -> Vec<usize> {
        app.world_mut()
            .query::<(&FurTier, &ChildOf, &Visibility, &VisibilityRange)>()
            .iter(app.world())
            .filter(|(_, of, seen, range)| {
                assert!(range.is_abrupt(), "WebGL2 takes no margin");
                of.parent() == root && **seen != Visibility::Hidden && range.is_visible_at_all(off)
            })
            .map(|(tier, ..)| tier.0)
            .collect()
    }

    fn step(app: &mut App, root: Entity, off: f32) {
        app.world_mut()
            .get_mut::<Transform>(root)
            .expect("a root")
            .translation
            .x = off;
        // One piece a frame at most, and a transform is a frame late.
        frames(app, 5);
    }

    fn frames(app: &mut App, count: usize) {
        for _ in 0..count {
            app.update();
        }
    }

    #[test]
    fn an_animal_wears_its_fur_where_a_camera_is_near_and_nowhere_else() {
        let mut app = app();
        let root = stand(&mut app, wolf(), 40.0);
        frames(&mut app, 4);
        assert!(app.world().get::<FurCoat>(root).is_some());
        assert_eq!(worn(&mut app, root), []);
        // Inward and out again, a stride at a time: one step draws, the one
        // for the distance, and there are never more than two.
        for off in [
            15.0, 12.0, 8.5, 7.5, 5.5, 4.5, 3.5, 1.0, 3.5, 4.5, 7.5, 8.5, 15.0,
        ] {
            step(&mut app, root, off);
            let own = FurLod::default().step(off);
            assert_eq!(drawn(&mut app, root, off), [own], "at {off} m");
            assert!(worn(&mut app, root).len() <= 3);
        }
        step(&mut app, root, 20.0);
        assert_eq!(worn(&mut app, root), []);
        let coat = app.world().get::<FurCoat>(root).expect("a coat");
        assert!(coat.fur.is_none(), "it holds on to what it does not wear");
    }

    #[test]
    fn a_camera_that_goes_to_sleep_keeps_what_it_looks_at_furred() {
        let mut app = app();
        let root = stand(&mut app, wolf(), 2.0);
        frames(&mut app, 6);
        for mut camera in app
            .world_mut()
            .query::<&mut Camera>()
            .iter_mut(app.world_mut())
        {
            camera.is_active = false;
        }
        frames(&mut app, 3);
        assert_eq!(drawn(&mut app, root, 2.0), [0]);
    }

    #[test]
    fn a_body_that_is_suddenly_near_is_furred_in_a_moment() {
        let mut app = app();
        let root = stand(&mut app, wolf(), 2.0);
        frames(&mut app, 6);
        assert_eq!(drawn(&mut app, root, 2.0), [0]);
    }

    #[test]
    fn a_crowd_shares_the_budget_and_two_as_near_do_not_take_turns() {
        let mut app = app();
        app.insert_resource(FurLod {
            budget: 9,
            ..FurLod::default()
        });
        let first = stand(&mut app, wolf(), 6.0);
        frames(&mut app, 5);
        assert_eq!(drawn(&mut app, first, 6.0), [1]);
        let second = stand(&mut app, wolf(), -5.9);
        frames(&mut app, 8);
        // Both have a coat, and the better one stays with who had it, though
        // the other is a little nearer.
        assert_eq!(drawn(&mut app, first, 6.0), [1]);
        assert_eq!(drawn(&mut app, second, 5.9), [2]);
        // A third is worth the first one's better coat, a fourth goes bare.
        let third = stand(&mut app, wolf(), 7.0);
        let fourth = stand(&mut app, wolf(), 7.5);
        frames(&mut app, 8);
        for (root, off) in [(first, 6.0), (second, 5.9), (third, 7.0)] {
            assert_eq!(drawn(&mut app, root, off), [2]);
        }
        assert_eq!(drawn(&mut app, fourth, 7.5), [0; 0]);
        // With a little to spare the nearest has it, and it goes over to one
        // who comes clearly nearer still.
        app.insert_resource(FurLod {
            budget: 15,
            ..FurLod::default()
        });
        frames(&mut app, 12);
        assert_eq!(drawn(&mut app, second, 5.9), [1]);
        step(&mut app, first, 4.5);
        assert_eq!(drawn(&mut app, first, 4.5), [1]);
        assert_eq!(drawn(&mut app, second, 5.9), [2]);
    }

    /// Far from the middle of the world a vertex whose joints hold a step too
    /// little stands well off its body.
    #[test]
    fn what_holds_a_hair_adds_up_to_the_whole() {
        let wolf = wolf();
        let pelt = wolf.pelt.as_ref().expect("a pelt");
        let fur = Fur::of(&wolf.meshes[0].mesh, pelt);
        assert!(!fur.holds.is_empty());
        for hold in &fur.holds {
            let whole: u32 = hold.iter().map(|&own| u32::from(own)).sum();
            assert_eq!(whole, 65535, "{hold:?}");
        }
    }

    #[test]
    fn the_most_heads_and_tails_there_are_still_fit_a_layers_small_numbers() {
        let config = AvatarConfig {
            atlas: 8,
            ..AvatarConfig::default()
        };
        let many = animal::Animal {
            heads: animal::HEADS,
            tails: animal::TAILS_MOST,
            ..animal::Animal::of(&GREY_WOLF, &GREY_WOLF.coats[0])
        };
        let many = many.build(&config).expect("it builds");
        let (skin, pelt) = (&many.meshes[0].mesh, many.pelt.as_ref().expect("a pelt"));
        let fur = Fur::of(skin, pelt);
        // Its joints are bytes, and a crowd of layers goes back to wide indices.
        assert!(many.rig.len() <= 256);
        assert!(matches!(fur.mesh(3).indices(), Some(Indices::U16(_))));
        let mesh = fur.mesh(24);
        let last = mesh.indices().expect("indices").iter().max();
        assert_eq!(last, Some(mesh.count_vertices() - 1));
    }

    /// A bare animal has a pelt of no length, and beside a camera it wears nothing
    /// and leaves its share to others.
    #[test]
    fn a_bare_skin_wears_no_layers() {
        for name in ["elephant", "rhinoceros", "hippopotamus", "pig"] {
            let own = AnimalParams::of(animal::species::named(name).expect("a species"));
            let record = AvatarRecord::new(name, Archetype::Animal(own));
            let config = AvatarConfig {
                atlas: 64,
                ..AvatarConfig::default()
            };
            let bare = Avatar::build_with(&record, &config).expect("it builds");
            let mut app = app();
            let root = stand(&mut app, bare, 2.0);
            frames(&mut app, 6);
            assert!(app.world().get::<FurCoat>(root).is_none(), "{name}");
            let mut layers = app.world_mut().query::<&FurTier>();
            assert_eq!(layers.iter(app.world()).count(), 0, "{name}");
        }
    }

    /// A body with more joints than a layer can name has no fur, and nobody
    /// panics over it. No engine makes one on purpose.
    #[test]
    fn a_body_with_too_many_joints_goes_without() {
        let mut wolf = wolf();
        let skin = &mut wolf.meshes[0].mesh;
        let pelt = wolf.pelt.as_ref().expect("a pelt");
        assert!(!Fur::of(skin, pelt).is_bare());
        skin.skin[0][0].joint = 256;
        assert!(Fur::of(skin, pelt).is_bare());
        let mut app = app();
        let root = stand(&mut app, wolf, 2.0);
        frames(&mut app, 6);
        assert!(app.world().get::<FurCoat>(root).is_none());
    }

    #[test]
    fn everyone_gets_a_coat_before_anyone_gets_a_good_one() {
        let lod = FurLod {
            budget: 24,
            ..FurLod::default()
        };
        let share = |offs: &[f32]| lod.share(offs.iter().copied());
        assert!(share(&[]).is_empty());
        assert_eq!(share(&[1.0]), [0]);
        assert_eq!(share(&[1.0, 2.0]), [0, 0]);
        // Fifteen are left beside three thin coats: a full one, and a half.
        assert_eq!(share(&[1.0, 2.0, 3.0]), [0, 1, 1]);
        assert_eq!(share(&[1.0, 2.0, 3.0, 9.0, 20.0]), [0, 1, 2, 2, 3]);
        // Eight thin ones are the whole budget, and the ninth has none.
        assert_eq!(share(&[1.0; 9]), [2, 2, 2, 2, 2, 2, 2, 2, 3]);
        for count in 0..12 {
            let worn: usize = share(&vec![1.0; count])
                .iter()
                .filter_map(|&step| lod.steps.get(step))
                .map(|step| step.layers)
                .sum();
            assert!(worn <= lod.budget, "{count} wear {worn}");
        }
    }

    #[test]
    fn a_changed_resource_changes_what_is_worn() {
        let mut app = app();
        let root = stand(&mut app, wolf(), 2.0);
        frames(&mut app, 6);
        app.world_mut().resource_mut::<FurLod>().steps.clear();
        frames(&mut app, 3);
        assert_eq!(worn(&mut app, root), []);
    }

    #[test]
    fn long_hair_is_told_to_the_skin_and_bare_skin_is_left_alone() {
        let wolf = wolf();
        let pelt = wolf.pelt.as_ref().expect("a pelt");
        let mut mesh = crate::mesh_of(&wolf.meshes[0]);
        shade_locks(&mut mesh, pelt);
        let Some(VertexAttributeValues::Float32x4(colours)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("colours");
        };
        assert_eq!(colours.len(), mesh.count_vertices());
        for (colour, &long) in colours.iter().zip(&pelt.long) {
            assert!((0.5..=1.0).contains(&colour[3]));
            assert_eq!(colour[3] < 1.0, long > SHAG[0]);
        }
    }

    #[test]
    fn a_body_without_a_pelt_is_as_it_was() {
        let mut app = app();
        let record = AvatarRecord::new("Bare", Archetype::default());
        let person = Avatar::build(&record).expect("a person");
        assert!(person.pelt.is_none());
        let images = person.cloth.as_ref().map_or(0, |_| 3) + 4;
        let root = stand(&mut app, person, 1.0);
        frames(&mut app, 4);
        assert!(app.world().get::<FurCoat>(root).is_none());
        assert_eq!(worn(&mut app, root), []);
        assert_eq!(app.world().resource::<Assets<FurMaterial>>().len(), 0);
        let stored = app.world().resource::<Assets<Image>>();
        // The picture of hairs is every app's, from its start.
        assert!(stored.len() <= images + 3, "{} pictures", stored.len());
        for (_, skin) in app.world().resource::<Assets<SkinMaterial>>().iter() {
            for map in [&skin.base.base_color_texture, &skin.base.normal_map_texture] {
                let image = stored.get(map.as_ref().expect("a map")).expect("kept");
                assert_eq!(image.texture_descriptor.mip_level_count, 1);
            }
        }
        assert_eq!(app.world().resource::<Assets<SkinMaterial>>().len(), 1);
    }

    #[test]
    fn the_layers_are_the_engines_with_the_outermost_first() {
        let wolf = wolf();
        let (skin, pelt) = (&wolf.meshes[0].mesh, wolf.pelt.as_ref().expect("a pelt"));
        let count = 7;
        let shells = pelt.shells(skin, count, animal::UNDER);
        let mesh = Fur::of(skin, pelt).mesh(count);
        let own = shells.high.len() / count;
        assert_eq!(mesh.count_vertices(), own * count);
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("places");
        };
        let Some(VertexAttributeValues::Unorm8x4(heights)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("the height is four bytes");
        };
        for at in 0..own * count {
            let (layer, vertex) = (at / own, at % own);
            let theirs = (count - 1 - layer) * own + vertex;
            let off = Vec3::from(positions[at]).distance(shells.positions[theirs]);
            assert!(
                off < 1e-5,
                "a vertex lies {off} m from where the engine has it"
            );
            let told = f32::from(heights[at][0]) / 255.0 * HIGHEST;
            let high = shells.high[theirs].min(HIGHEST);
            assert!((told - high).abs() < 0.003, "{told} for {high}");
            assert_eq!(heights[at][1] > 0, layer == count - 1);
        }
        let indices: Vec<usize> = mesh.indices().expect("indices").iter().collect();
        assert_eq!(indices.len(), shells.indices.len());
        assert!(indices.is_sorted_by_key(|corner| corner / own));

        let Some(VertexAttributeValues::Unorm16x4(holds)) =
            mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
        else {
            panic!("the holds are shorts");
        };
        for hold in holds {
            let sum: u32 = hold.iter().map(|&share| u32::from(share)).sum();
            assert!(sum.abs_diff(65535) <= 2, "a vertex is held by {sum}");
        }
    }

    /// Each size of a picture, a texel four bytes.
    fn levels(image: &Image) -> Vec<Vec<[u8; 4]>> {
        let mut rest = image.data.as_deref().expect("pixels");
        (0..image.texture_descriptor.mip_level_count)
            .map(|level| {
                let side = |full: u32| (full >> level).max(1) as usize;
                let (own, after) = rest.split_at(side(image.width()) * side(image.height()) * 4);
                rest = after;
                own.as_chunks().0.to_vec()
            })
            .collect()
    }

    #[test]
    fn a_smaller_picture_of_hairs_has_as_many_that_reach_as_high() {
        let levels = levels(&hairs_image());
        assert_eq!(levels.len(), 9);
        let share = |level: &[[u8; 4]], over: u8| {
            level.iter().filter(|texel| texel[0] > over).count() as f32 / level.len() as f32
        };
        // Down to sixteen texels a side; the last few are too few to count by.
        for level in &levels[1..5] {
            for over in [60, 100, 140, 180, 220] {
                let (own, full) = (share(level, over), share(&levels[0], over));
                assert!((own - full).abs() < 0.02, "{own} of {full} over {over}");
            }
        }
    }

    #[test]
    fn an_animals_sheet_goes_up_with_every_size_the_engine_paints() {
        let mut app = app();
        let wolf = wolf();
        let count = wolf.skin.mip_level_count;
        assert!(count > 1, "the engine paints its smaller sizes");
        let bytes = wolf.skin.albedo.len();
        stand(&mut app, wolf, 40.0);
        frames(&mut app, 1);
        let stored = app.world().resource::<Assets<Image>>();
        let skins = app.world().resource::<Assets<SkinMaterial>>();
        let (_, skin) = skins.iter().next().expect("a skin");
        let base = &skin.base;
        for map in [
            &base.base_color_texture,
            &base.normal_map_texture,
            &base.metallic_roughness_texture,
        ] {
            let image = stored.get(map.as_ref().expect("a map")).expect("kept");
            assert_eq!(image.texture_descriptor.mip_level_count, count);
            assert_eq!(image.data.as_ref().map(Vec::len), Some(bytes));
        }
    }

    #[test]
    fn the_hairs_are_there_before_the_first_animal() {
        let mut app = app();
        frames(&mut app, 1);
        assert!(app.world().resource::<Assets<Image>>().contains(&HAIRS));
    }
}
