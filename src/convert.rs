//! Turning the engine's geometry into Bevy's.
//!
//! Two conversions, and both of them are places where the two instruments could
//! silently disagree, so both are spelled out rather than left to a reader to
//! infer.
//!
//! The engine's [`PolyMesh`] is a polygon soup with per-vertex attributes: faces
//! are rings of any length, and it carries positions, UVs, normals, bone
//! influences and sRGB colours. A Bevy [`Mesh`] is a triangle list with
//! parallel attribute arrays. The conversion is therefore mechanical except for
//! two decisions.
//!
//! **Colour space.** The engine authors colour in **sRGB** — every one of them,
//! the atlas and the vertex colours alike. `symbios_avatar::texture::skin` says
//! so in as many words for the melanin ramp, the hair ramp and `dress::dye` are
//! picked by eye in the same space, and the engine's own software renderer
//! decodes vertex colours with `to_linear` before it lights them.
//!
//! Bevy wants linear on both channels, and gets there two different ways:
//! `Rgba8UnormSrgb` decodes the atlas on sample, and `ATTRIBUTE_COLOR` is taken
//! as linear already — so the atlas is handed over raw and the vertex colours
//! have to be decoded here, by `linear_of`.
//!
//! Getting this wrong does not produce an obvious error, and this crate has
//! paid for it once already, on the word of a doc comment that called the
//! vertex colours linear: every vertex-coloured thing on the body
//! — the iris, the hair, the garment — drew two to four times too bright in
//! the midtones here and correctly in the software renderer. It was the eyes
//! that showed it, because a mid-blue iris undecoded is a pale grey-blue bead;
//! skin never showed it at all, because skin comes through the atlas, which
//! both instruments always decoded. A body that is slightly the wrong colour
//! in one renderer is exactly the kind of difference that gets blamed on
//! lighting — and was.
//!
//! **Normals.** A mesh that carries explicit normals gets them, and one that
//! does not has them derived. The engine is deliberate about which is which:
//! after a UV seam split, neighbouring copies of a vertex are no longer joined,
//! so deriving normals would crease the surface along every seam. Seam normals
//! reading as a skinning defect is one of the two false diagnoses this crate
//! exists to prevent, so it is not a detail to get casually right.

use bevy::asset::RenderAssetUsages;
use bevy::color::{LinearRgba, Srgba};
use bevy::image::{Image, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::{Indices, Mesh, PrimitiveTopology, VertexAttributeValues};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use symbios_avatar::{AvatarMesh, MeshKind, PolyMesh};

/// Converts one of the engine's meshes into a Bevy mesh.
///
/// The result is a triangle list carrying whatever the source had: positions
/// always, then normals, UVs, colours and skin influences where they exist.
///
/// Skin influences become the pair of attributes Bevy's skinning shader wants,
/// `ATTRIBUTE_JOINT_INDEX` and `ATTRIBUTE_JOINT_WEIGHT`. Both are emitted
/// whenever the mesh is skinned at all, because Bevy needs them together — a
/// mesh with one and not the other fails at draw time, a long way from where
/// the mistake was made.
#[must_use]
pub fn mesh_of(source: &AvatarMesh) -> Mesh {
    // Only the skin and the cloth are drawn with a relief. Tangents on anything
    // else are not just wasted: Bevy turns a back face's normal round to the
    // viewer in one of two places, the normal map's code or, on a mesh WITHOUT
    // tangents, the vertex normal's. A sheet with tangents and no normal map
    // was turned by neither, and the back of every wing, feather and hair card
    // was lit as if the light stood behind it.
    converted(
        &source.mesh,
        matches!(source.kind, MeshKind::Skin | MeshKind::Cloth),
    )
}

/// The conversion itself, for a bare mesh with no kind attached.
///
/// It carries tangents wherever it carries texture coordinates, so draw it with
/// a normal map or, if it is to be seen from both sides, take them off.
#[must_use]
pub fn polymesh_to_bevy(source: &PolyMesh) -> Mesh {
    converted(source, true)
}

fn converted(source: &PolyMesh, relief: bool) -> Mesh {
    let vertices = source.positions.len();
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        // Kept on the CPU as well as uploaded: this crate is here to be
        // compared against another renderer, and a mesh that has been thrown
        // away cannot be measured.
        RenderAssetUsages::default(),
    );

    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        source
            .positions
            .iter()
            .map(|p| [p.x, p.y, p.z])
            .collect::<Vec<_>>(),
    );

    // Explicit where the engine kept them, derived where it did not. See the
    // module note: deriving across a seam split creases the surface.
    if source.normals.len() == vertices {
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            source
                .normals
                .iter()
                .map(|n| [n.x, n.y, n.z])
                .collect::<Vec<_>>(),
        );
    }

    if source.uvs.len() == vertices {
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_UV_0,
            source.uvs.iter().map(|uv| [uv.x, uv.y]).collect::<Vec<_>>(),
        );
    }

    if source.colours.len() == vertices {
        // Decoded, not copied: see the module note on colour space. Alpha is 1:
        // nothing on a body is see-through, and what cuts a hair card down to
        // its lock is the strand mask's alpha on the material (#47), never a
        // vertex's.
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_COLOR,
            source
                .colours
                .iter()
                .map(|c| linear_of(*c))
                .collect::<Vec<_>>(),
        );
    }

    if source.skin.len() == vertices {
        let mut indices = Vec::with_capacity(vertices);
        let mut weights = Vec::with_capacity(vertices);
        for influences in &source.skin {
            let mut index = [0u16; 4];
            let mut weight = [0f32; 4];
            for (slot, influence) in influences.iter().enumerate().take(4) {
                index[slot] = influence.joint;
                weight[slot] = influence.weight;
            }
            indices.push(index);
            weights.push(weight);
        }
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_JOINT_INDEX,
            VertexAttributeValues::Uint16x4(indices),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights);
    }

    mesh.insert_indices(Indices::U32(
        source.triangulated().into_iter().flatten().collect(),
    ));

    if source.normals.len() != vertices {
        mesh.compute_normals();
    }

    // A normal-mapped material needs tangents, and Bevy will not invent them
    // at draw time. A mesh whose UVs defeat mikktspace keeps its smooth normals
    // and says so, rather than shipping a broken frame.
    if relief && source.uvs.len() == vertices {
        match mesh.generate_tangents() {
            Ok(()) => repair_tangents(&mut mesh),
            Err(error) => bevy::log::warn!("skin tangents could not be generated: {error}"),
        }
    }
    mesh
}

/// Replaces tangents that cannot carry a normal map.
///
/// The lids are built after the atlas is packed and sample a single texel, so
/// their triangles span no UV area — and mikktspace, unlike the engine
/// renderer's `tangent_frame`, has no fallback for a frame divided by nothing:
/// the shipped body came back with four tangents the shader could not light,
/// and each drew as a flat grey shard on a cheek.
///
/// Any unit vector perpendicular to the vertex normal is a correct repair,
/// not merely a safe one: a triangle with no UV area samples one texel
/// forever, the engine's normal map is flat wherever nothing was painted, and
/// a flat sample leaves the smooth normal untouched whatever frame carries it.
fn repair_tangents(mesh: &mut Mesh) {
    let normals: Vec<bevy::math::Vec3> = match mesh.attribute(Mesh::ATTRIBUTE_NORMAL) {
        Some(VertexAttributeValues::Float32x3(normals)) => normals
            .iter()
            .map(|normal| bevy::math::Vec3::from_array(*normal).normalize_or_zero())
            .collect(),
        _ => return,
    };
    let Some(VertexAttributeValues::Float32x4(tangents)) =
        mesh.attribute_mut(Mesh::ATTRIBUTE_TANGENT)
    else {
        return;
    };
    for (slot, tangent) in tangents.iter_mut().enumerate() {
        let along = bevy::math::Vec3::new(tangent[0], tangent[1], tangent[2]);
        let normal = normals.get(slot).copied().unwrap_or(bevy::math::Vec3::Y);
        let broken = !along.is_finite()
            || along.length_squared() < 0.25
            || along.normalize_or_zero().dot(normal).abs() > 0.99;
        if broken {
            let fixed = normal.any_orthonormal_vector();
            *tangent = [fixed.x, fixed.y, fixed.z, 1.0];
        }
    }
}

/// One of the engine's sRGB colours, as the linear RGBA Bevy's vertex colours
/// want.
///
/// Through Bevy's own `Srgba`-to-`LinearRgba` conversion rather than a transfer
/// function written out here: the curve has a linear toe below 0.04045 that a bare
/// `powf(2.2)` misses, and the one place it could disagree with the GPU's
/// decode of the atlas beside it is a hand-rolled copy of it.
#[must_use]
fn linear_of(colour: symbios_avatar::Vec3) -> [f32; 4] {
    let linear = LinearRgba::from(Srgba::new(colour.x, colour.y, colour.z, 1.0));
    [linear.red, linear.green, linear.blue, linear.alpha]
}

/// Uploads a painted skin atlas's albedo as a texture.
///
/// One of three: [`normal_image`] and [`orm_image`] carry the maps the engine
/// paints beside it, and both renderers consume all three — the two instruments
/// are looking at the same picture.
///
/// `Rgba8UnormSrgb`, because the engine's albedo is sRGB-encoded and a texture
/// declared linear renders a body noticeably pale.
#[must_use]
pub fn atlas_image(map: &symbios_avatar::TextureMap) -> Image {
    image_of(&map.albedo, map, TextureFormat::Rgba8UnormSrgb)
}

/// Uploads the painted skin's tangent-space normal map as a texture.
///
/// `Rgba8Unorm`, never sRGB: a normal map is data, and running its bytes
/// through a colour transfer curve skews every slope toward the surface —
/// relief that quietly weakens is far harder to notice than relief that is
/// missing.
#[must_use]
pub fn normal_image(map: &symbios_avatar::TextureMap) -> Image {
    image_of(&map.normal, map, TextureFormat::Rgba8Unorm)
}

/// Uploads the painted skin's ORM map as a texture.
///
/// One image serves two material slots: Bevy reads G and B for
/// `metallic_roughness_texture` and R for `occlusion_texture`, which is
/// exactly the layout the engine bakes. Linear, like every data map.
#[must_use]
pub fn orm_image(map: &symbios_avatar::TextureMap) -> Image {
    image_of(&map.roughness, map, TextureFormat::Rgba8Unorm)
}

/// What a map gives off by itself, if it gives off anything (#68).
///
/// sRGB, as the engine writes it: a colour, not a quantity.
#[must_use]
pub fn glow_image(map: &symbios_avatar::TextureMap) -> Option<Image> {
    let glow = map.emissive.as_ref()?;
    Some(image_of(glow, map, TextureFormat::Rgba8UnormSrgb))
}

/// Uploads the engine's strand mask, the image every hair card is cut out of
/// (#47).
///
/// One for the whole app rather than one per body: the engine paints a single
/// mask for every avatar a process builds, and says so by handing out a
/// `&'static` one.
///
/// `Rgba8UnormSrgb`, because it is a base colour: its RGB is white, which is
/// white under either encoding, and its alpha - the lock - is linear under both.
#[must_use]
pub fn strand_mask_image(mask: &symbios_avatar::StrandMask) -> Image {
    let format = TextureFormat::Rgba8UnormSrgb;
    let side = (mask.side, mask.side);
    if let Some(image) = chain_of(&mask.rgba, side, mask.mip_level_count, format) {
        return image;
    }
    Image::new(
        Extent3d {
            width: mask.side,
            height: mask.side,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        mask.rgba.clone(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    )
}

/// Uploads an outfit's cloth atlas — albedo, relief and finish — each with the
/// mip chain the engine painted (#50).
///
/// The skin's three uploads, in the same formats and for the same reasons,
/// with one difference: the cloth atlas carries a woven or printed tile at the
/// pitch of a texel, and without its mips it shimmers from any distance a
/// chase camera keeps. The chain is the engine's own
/// (`symbios_avatar::dress::cloth::paint`), filtered per map, so nothing here
/// averages a normal as if it were a colour. Sampled linearly across levels,
/// clamped at the atlas's edge like the skin's.
///
/// A map that carries no chain — or one shorter than it claims — uploads its
/// base level alone rather than a texture whose levels lie.
#[must_use]
pub fn cloth_images(map: &symbios_avatar::TextureMap) -> [Image; 3] {
    [
        chained(&map.albedo, map, TextureFormat::Rgba8UnormSrgb),
        chained(&map.normal, map, TextureFormat::Rgba8Unorm),
        chained(&map.roughness, map, TextureFormat::Rgba8Unorm),
    ]
}

/// One of the map's pixel buffers as a texture carrying every mip level the
/// map holds.
fn chained(pixels: &[u8], map: &symbios_avatar::TextureMap, format: TextureFormat) -> Image {
    chain_of(pixels, (map.width, map.height), map.mip_level_count, format)
        .unwrap_or_else(|| image_of(pixels, map, format))
}

/// A picture with the `levels` of it that lie one after another in `pixels`,
/// or nothing if there is the one level, or fewer than are claimed.
fn chain_of(
    pixels: &[u8],
    (width, height): (u32, u32),
    levels: u32,
    format: TextureFormat,
) -> Option<Image> {
    let length: usize = (0..levels)
        .map(|level| {
            let side = |extent: u32| (extent >> level).max(1) as usize;
            side(width) * side(height) * 4
        })
        .sum();
    if levels <= 1 || pixels.len() < length {
        return None;
    }
    let mut image = Image::new_uninit(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        format,
        RenderAssetUsages::default(),
    );
    image.texture_descriptor.mip_level_count = levels;
    image.data = Some(pixels[..length].to_vec());
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        ..Default::default()
    });
    Some(image)
}

/// One of the map's pixel buffers, as a single-level texture.
fn image_of(pixels: &[u8], map: &symbios_avatar::TextureMap, format: TextureFormat) -> Image {
    let level = (map.width * map.height * 4) as usize;
    // Only the base level: the map may carry mips laid out contiguously after
    // it, and handing the whole buffer to a single-level texture is a size
    // mismatch rather than a free upgrade.
    let base = pixels.get(..level).unwrap_or(pixels).to_vec();
    Image::new(
        Extent3d {
            width: map.width,
            height: map.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        base,
        format,
        RenderAssetUsages::default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::math::Vec3;
    use bevy::mesh::MeshVertexAttribute;
    use symbios_avatar::{Archetype, Avatar, AvatarRecord};

    fn avatar() -> Avatar {
        Avatar::build(&AvatarRecord::new("Converted", Archetype::default()))
            .expect("a biped builds")
    }

    fn count(mesh: &Mesh, attribute: MeshVertexAttribute) -> Option<usize> {
        mesh.attribute(attribute).map(VertexAttributeValues::len)
    }

    #[test]
    fn the_strand_mask_uploads_as_the_engine_painted_it() {
        // #47. Every byte, square, as a colour texture: a hair material samples
        // it as its base colour.
        // The cards' mask, and a person's, which carries its mip levels.
        for mask in [symbios_avatar::strand_mask(), avatar().strand_mask()] {
            let image = strand_mask_image(mask);
            assert_eq!((image.width(), image.height()), (mask.side, mask.side));
            let described = &image.texture_descriptor;
            assert_eq!(described.format, TextureFormat::Rgba8UnormSrgb);
            assert_eq!(described.mip_level_count, mask.mip_level_count);
            assert_eq!(image.data.as_deref(), Some(mask.rgba.as_slice()));
        }
        assert!(avatar().strand_mask().mip_level_count > 1);
    }

    #[test]
    fn every_mesh_an_avatar_draws_converts() {
        // The conformance half of this crate: whatever the engine hands over
        // has to be drawable. If it returns something that cannot be converted,
        // this is where that shows — the same role the software renderer plays
        // for the engine's build path.
        let avatar = avatar();
        for drawn in avatar.drawn(0.0) {
            let mesh = mesh_of(&drawn);
            let vertices = drawn.mesh.vertex_count();
            assert_eq!(
                count(&mesh, Mesh::ATTRIBUTE_POSITION),
                Some(vertices),
                "{:?} lost vertices",
                drawn.kind
            );
            assert_eq!(
                count(&mesh, Mesh::ATTRIBUTE_NORMAL),
                Some(vertices),
                "{:?} has no normals",
                drawn.kind
            );
            assert_eq!(
                mesh.indices().map(Indices::len),
                Some(drawn.mesh.triangulated().len() * 3),
                "{:?} lost triangles",
                drawn.kind
            );
        }
    }

    #[test]
    fn a_skinned_mesh_carries_both_joint_attributes() {
        // Bevy needs the pair. A mesh with indices and no weights builds no
        // pipeline, and it fails at draw time rather than here.
        let avatar = avatar();
        let body = avatar
            .drawn(0.0)
            .into_iter()
            .find(|mesh| mesh.kind == MeshKind::Skin)
            .expect("a body has skin");
        let mesh = mesh_of(&body);
        let vertices = body.mesh.vertex_count();
        assert_eq!(count(&mesh, Mesh::ATTRIBUTE_JOINT_INDEX), Some(vertices));
        assert_eq!(count(&mesh, Mesh::ATTRIBUTE_JOINT_WEIGHT), Some(vertices));
    }

    #[test]
    fn the_skin_carries_tangents_and_all_three_maps_upload() {
        // A normal-mapped material without ATTRIBUTE_TANGENT fails at draw
        // time, a long way from the conversion that forgot it; and a data map
        // uploaded sRGB skews every slope toward the surface — relief that
        // quietly weakens, which no test of "is the texture there" can see.
        let avatar = avatar();
        let body = avatar
            .drawn(0.0)
            .into_iter()
            .find(|mesh| mesh.kind == MeshKind::Skin)
            .expect("a body has skin");
        let mesh = mesh_of(&body);
        assert_eq!(
            count(&mesh, Mesh::ATTRIBUTE_TANGENT),
            Some(body.mesh.vertex_count()),
            "the skin mesh must carry tangents for its normal map"
        );

        let level = (avatar.skin.width * avatar.skin.height * 4) as usize;
        for (name, image, format) in [
            (
                "albedo",
                atlas_image(&avatar.skin),
                TextureFormat::Rgba8UnormSrgb,
            ),
            (
                "normal",
                normal_image(&avatar.skin),
                TextureFormat::Rgba8Unorm,
            ),
            ("orm", orm_image(&avatar.skin), TextureFormat::Rgba8Unorm),
        ] {
            assert_eq!(image.texture_descriptor.format, format, "{name} format");
            assert_eq!(
                image.data.as_ref().map(Vec::len),
                Some(level),
                "{name} carries exactly the base level"
            );
        }
    }

    #[test]
    fn every_tangent_can_carry_a_normal_map() {
        // The lids are built after the atlas is packed and sample one texel,
        // so their triangles span no UV area — and mikktspace, unlike the
        // engine renderer's tangent_frame, has no honest fallback for that:
        // it hands the shader a frame that collapses fragment lighting into
        // flat grey shards at the lids (#23). Every tangent must be finite,
        // unit-ish, and off the normal's own axis.
        let avatar = avatar();
        let body = avatar
            .drawn(0.0)
            .into_iter()
            .find(|mesh| mesh.kind == MeshKind::Skin)
            .expect("a body has skin");
        let mesh = mesh_of(&body);
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("skin carries normals");
        };
        let Some(VertexAttributeValues::Float32x4(tangents)) =
            mesh.attribute(Mesh::ATTRIBUTE_TANGENT)
        else {
            panic!("skin carries tangents");
        };

        let mut broken = 0;
        for (tangent, normal) in tangents.iter().zip(normals) {
            let t = Vec3::new(tangent[0], tangent[1], tangent[2]);
            let n = Vec3::from_array(*normal).normalize_or_zero();
            if !t.is_finite()
                || t.length_squared() < 0.25
                || t.normalize_or_zero().dot(n).abs() > 0.99
            {
                broken += 1;
            }
        }
        assert_eq!(
            broken,
            0,
            "{broken} of {} tangents cannot carry a normal map",
            tangents.len()
        );
    }

    #[test]
    fn every_joint_index_names_a_joint_of_the_rig() {
        // An index past the end of the palette is not a visible defect. It is a
        // vertex skinned to whatever happens to follow it.
        let avatar = avatar();
        let joints = avatar.rig.len();
        for drawn in avatar.drawn(0.0) {
            for influences in &drawn.mesh.skin {
                for influence in influences {
                    assert!(
                        (influence.joint as usize) < joints,
                        "{:?} names joint {} of {joints}",
                        drawn.kind,
                        influence.joint
                    );
                }
            }
        }
    }

    #[test]
    fn hair_keeps_its_per_lock_colour_through_the_conversion() {
        // The engine merges every lock into one draw and distinguishes them on
        // the vertices. Dropping the colours would cost nothing measurable and
        // turn the hair into a helmet — a defect this crate would then be
        // blamed for.
        //
        // **The gradient has to be ASKED FOR now, and the test failing is what
        // said so** (symbios-avatar #202/#209). A record carries a root colour
        // and a tip colour per region, and the default record sets both to the
        // same melanin stop — so a default head of hair really is one colour,
        // and this test was passing on a distinctness the shell era got from a
        // per-lock shade that no longer exists. Asserting a gradient survives
        // conversion means writing one into the record first; asserting it on
        // whatever the default happens to carry is asserting the default.
        let mut record = AvatarRecord::new("Converted", Archetype::default());
        record.hair.scalp.roots = [0.05, 0.03, 0.02];
        record.hair.scalp.tips = [0.72, 0.55, 0.28];
        record.sanitize();
        let avatar = Avatar::build(&record).expect("a biped builds");
        let hair = avatar
            .drawn(0.0)
            .into_iter()
            .find(|mesh| mesh.kind == MeshKind::Hair)
            .expect("a biped has hair");
        let mesh = mesh_of(&hair);
        let Some(VertexAttributeValues::Float32x4(colours)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("hair converted without its colours");
        };
        let mut distinct: Vec<[u32; 3]> = colours
            .iter()
            .map(|c| [c[0].to_bits(), c[1].to_bits(), c[2].to_bits()])
            .collect();
        distinct.sort_unstable();
        distinct.dedup();
        assert!(
            distinct.len() > 8,
            "every lock came out the same colour ({} distinct)",
            distinct.len()
        );
    }

    #[test]
    fn vertex_colours_are_decoded_from_srgb_rather_than_copied() {
        // #14. The engine authors colour in sRGB and Bevy
        // wants ATTRIBUTE_COLOR linear, so a copy is 2-4x too bright in the
        // midtones — which is what made a mid-blue iris read as a pale bead
        // here and as a dark eye in the software renderer.
        //
        // Asserted against the transfer function's own arithmetic rather than
        // against a remembered pixel: the toe below 0.04045 is linear and the
        // shoulder is a 2.4 power, and a hand-rolled 2.2 gamma passes a test
        // written from a screenshot while still disagreeing with the GPU's
        // decode of the atlas beside it.
        let avatar = avatar();
        let hair = avatar
            .drawn(0.0)
            .into_iter()
            .find(|mesh| mesh.kind == MeshKind::Hair)
            .expect("a biped has hair");
        let mesh = mesh_of(&hair);
        let Some(VertexAttributeValues::Float32x4(converted)) =
            mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("hair converted without its colours");
        };
        assert_eq!(converted.len(), hair.mesh.colours.len());

        let expected = |channel: f32| {
            if channel <= 0.040_45 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        let mut darkened = 0;
        for (source, drawn) in hair.mesh.colours.iter().zip(converted) {
            for (authored, linear) in [source.x, source.y, source.z].into_iter().zip(drawn) {
                assert!(
                    (linear - expected(authored)).abs() < 1e-5,
                    "{authored} decoded to {linear}, not {}",
                    expected(authored)
                );
                if authored > 0.05 && *linear < authored * 0.9 {
                    darkened += 1;
                }
            }
        }
        assert!(
            darkened > 0,
            "nothing was decoded at all: every channel came through unchanged"
        );
    }

    #[test]
    fn the_atlas_uploads_at_the_size_it_was_painted() {
        let avatar = avatar();
        let image = atlas_image(&avatar.skin);
        assert_eq!(image.width(), avatar.skin.width);
        assert_eq!(image.height(), avatar.skin.height);
        assert_eq!(
            image.texture_descriptor.format,
            TextureFormat::Rgba8UnormSrgb
        );
        assert_eq!(
            image.data.as_ref().map(Vec::len),
            Some((avatar.skin.width * avatar.skin.height * 4) as usize),
            "the atlas uploaded a different number of texels than it has"
        );
    }

    #[test]
    fn a_cloth_atlas_uploads_with_its_mip_chain() {
        // #50: the cloth atlas carries a woven tile at the pitch of a texel,
        // and a single level of it shimmers from a chase camera's distance.
        let mut record = symbios_avatar::AvatarRecord::default();
        record.outfit.top.texture =
            symbios_avatar::SurfaceConfig::named("Fabric").map(symbios_avatar::GarmentTexture::new);
        record.sanitize();
        let avatar = symbios_avatar::Avatar::build_with(
            &record,
            &symbios_avatar::AvatarConfig {
                atlas: 128,
                ..Default::default()
            },
        )
        .expect("a default body builds");
        let map = avatar
            .cloth
            .as_ref()
            .expect("a textured outfit paints a cloth atlas");
        assert!(map.mip_level_count > 1);
        let [albedo, normal, orm] = cloth_images(map);
        for (name, image, format) in [
            ("albedo", &albedo, TextureFormat::Rgba8UnormSrgb),
            ("normal", &normal, TextureFormat::Rgba8Unorm),
            ("orm", &orm, TextureFormat::Rgba8Unorm),
        ] {
            assert_eq!(
                image.texture_descriptor.mip_level_count, map.mip_level_count,
                "{name}"
            );
            assert_eq!(image.texture_descriptor.format, format, "{name}");
            let bytes = image.data.as_ref().map_or(0, Vec::len);
            let chain: usize = (0..map.mip_level_count)
                .map(|level| {
                    let side = |full: u32| (full >> level).max(1) as usize;
                    side(map.width) * side(map.height) * 4
                })
                .sum();
            assert_eq!(bytes, chain, "{name} carries every level");
        }
    }
}
