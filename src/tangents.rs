//! Tangents for what is drawn with a relief: mikktspace's sums without its
//! search (#69).
//!
//! A relief is lit in a frame of its own at every vertex, and the tangent is one
//! axis of it. Bevy's `Mesh::generate_tangents` runs mikktspace, which first has
//! to find out, for any mesh at all, which faces belong together. A body is
//! turned into Bevy's meshes on the main thread, in the frame it appears, and
//! that search was nearly all of it.
//!
//! What a body needs of it is short:
//!
//! 1. **Vertices at one place are one.** Two with the same position, normal and
//!    UV share a tangent, however often they are written down.
//! 2. **Each face adds its own**, laid into the vertex's tangent plane and
//!    weighted by the face's angle there, to the vertices it touches.
//! 3. **Mirrored faces are kept apart.** Where the atlas turns over at a seam,
//!    the faces left and right of it have opposite handedness; a vertex takes
//!    the sum of those that agree with the last face that names it, which is
//!    the one whose answer Bevy keeps.
//!
//! That is mikktspace's own arithmetic, taken over from symbios-overlands, which
//! makes the tangents of its own parts so (#2067 there). What is left out is
//! mikktspace's rule that two fans of faces meeting in nothing but a point stay
//! apart. The tests below hold the two against each other.

use bevy::math::Vec3;
use bevy::mesh::{Indices, Mesh, PrimitiveTopology, VertexAttributeValues};
use bevy::platform::collections::HashMap;
use bevy::platform::hash::FixedHasher;

/// Give `mesh` its tangents. A mesh without the positions, normals and UVs they
/// are made of, or not made of triangles, is left as it is: it is drawn without
/// a normal map, as Bevy draws any mesh without them.
///
/// Call it once, last: every pass that moves a vertex or a UV makes it stale.
pub(crate) fn generate(mesh: &mut Mesh) {
    let Some(tangents) = of(mesh) else {
        return;
    };
    mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
}

/// The tangents [`generate`] writes, or `None` for a mesh it leaves alone.
fn of(mesh: &Mesh) -> Option<Vec<[f32; 4]>> {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return None;
    }
    let floats3 = |id| match mesh.attribute(id) {
        Some(VertexAttributeValues::Float32x3(values)) => Some(values.as_slice()),
        _ => None,
    };
    let positions = floats3(Mesh::ATTRIBUTE_POSITION)?;
    let normals = floats3(Mesh::ATTRIBUTE_NORMAL)?;
    let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
        return None;
    };
    if normals.len() != positions.len() || uvs.len() != positions.len() {
        return None;
    }
    let faces: Vec<[usize; 3]> = match mesh.indices() {
        Some(Indices::U32(at)) => at
            .as_chunks::<3>()
            .0
            .iter()
            .map(|face| face.map(|i| i as usize))
            .collect(),
        Some(Indices::U16(at)) => at
            .as_chunks::<3>()
            .0
            .iter()
            .map(|face| face.map(usize::from))
            .collect(),
        None => (0..positions.len() / 3)
            .map(|f| [3 * f, 3 * f + 1, 3 * f + 2])
            .collect(),
    };
    Some(sum(positions, normals, uvs, &faces))
}

/// What the faces of one handedness have added up to at a place.
type Sides = [[f32; 3]; 2];

fn sum(
    positions: &[[f32; 3]],
    normals: &[[f32; 3]],
    uvs: &[[f32; 2]],
    faces: &[[usize; 3]],
) -> Vec<[f32; 4]> {
    let place = places(positions, normals, uvs);
    let mut sums: Vec<Sides> = vec![[[0.0; 3]; 2]; positions.len()];
    // The handedness of the last face to name each vertex, and that face's own
    // tangent: what is left where the faces round a point cancel out.
    let mut last: Vec<Option<(bool, [f32; 3])>> = vec![None; positions.len()];
    for face in faces {
        let v = face.map(|i| positions[i]);
        let (s, t, preserving) = face_frame(v, face.map(|i| uvs[i]));
        // A face with no area, or whose UVs have none, points nowhere.
        if dot(s, s) <= 0.0 || dot(t, t) <= 0.0 {
            continue;
        }
        let s = signed(s, preserving);
        for corner in 0..3 {
            let at = face[corner];
            let n = normals[at];
            let mine = normalised(off_normal(s, n));
            let edge = |to: usize| normalised(off_normal(sub(v[to], v[corner]), n));
            let (next, prev) = (edge((corner + 1) % 3), edge((corner + 2) % 3));
            let angle = dot(next, prev).clamp(-1.0, 1.0).acos();
            let side = &mut sums[place[at]][usize::from(preserving)];
            *side = add(*side, scale(angle, mine));
            last[at] = Some((preserving, mine));
        }
    }
    (0..positions.len())
        .map(|at| {
            let (preserving, mine) = last[at].unwrap_or((false, [0.0; 3]));
            let total = sums[place[at]][usize::from(preserving)];
            let [x, y, z] = [total, mine]
                .into_iter()
                .find(|&a| dot(a, a) > 1e-12)
                .map_or_else(|| across(normals[at]), normalised);
            // Bevy flips mikktspace's sign to its own handedness.
            [x, y, z, if preserving { -1.0 } else { 1.0 }]
        })
        .collect()
}

/// For every vertex, the first one at its place: with the same position, normal
/// and UV.
fn places(positions: &[[f32; 3]], normals: &[[f32; 3]], uvs: &[[f32; 2]]) -> Vec<usize> {
    let mut first: HashMap<[u32; 8], usize> =
        HashMap::with_capacity_and_hasher(positions.len(), FixedHasher);
    positions
        .iter()
        .zip(normals)
        .zip(uvs)
        .enumerate()
        .map(|(at, (([px, py, pz], [nx, ny, nz]), [u, v]))| {
            // `+ 0.0` makes -0.0 and 0.0, which are the same place, one key.
            let key = [px, py, pz, nx, ny, nz, u, v].map(|c| (c + 0.0).to_bits());
            *first.entry(key).or_insert(at)
        })
        .collect()
}

/// Some direction across the normal `n`: for a vertex no face gives one to.
fn across(n: [f32; 3]) -> [f32; 3] {
    let n = Vec3::from(n).normalize_or(Vec3::Y);
    n.any_orthonormal_vector().to_array()
}

/// A face's tangent and bitangent as mikktspace first works them out (its
/// eqs. 18 and 19), turned by the face's orientation in UV space - before
/// they are normalised - and that orientation.
fn face_frame(v: [[f32; 3]; 3], tx: [[f32; 2]; 3]) -> ([f32; 3], [f32; 3], bool) {
    // Spelled out rather than `map`ped: the hot loop is twice as fast with
    // nothing left behind a closure the optimiser declines to inline.
    let d_tx = [
        [tx[1][0] - tx[0][0], tx[1][1] - tx[0][1]],
        [tx[2][0] - tx[0][0], tx[2][1] - tx[0][1]],
    ];
    let d_v = [sub(v[1], v[0]), sub(v[2], v[0])];
    let preserving = d_tx[0][0] * d_tx[1][1] - d_tx[0][1] * d_tx[1][0] > 0.0;
    let s = sub(scale(d_tx[1][1], d_v[0]), scale(d_tx[0][1], d_v[1]));
    let t = add(scale(-d_tx[1][0], d_v[0]), scale(d_tx[0][0], d_v[1]));
    (s, t, preserving)
}

/// `a` normalised, then turned by `preserving` as mikktspace turns a face's
/// frame (a multiplication by -1, for its NaNs' sake).
fn signed(a: [f32; 3], preserving: bool) -> [f32; 3] {
    scale(if preserving { 1.0 } else { -1.0 }, normalised(a))
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(k: f32, a: [f32; 3]) -> [f32; 3] {
    [k * a[0], k * a[1], k * a[2]]
}

/// `a` less its part along the unit `n`.
fn off_normal(a: [f32; 3], n: [f32; 3]) -> [f32; 3] {
    sub(a, scale(dot(n, a), n))
}

/// `a` at unit length, or as it is where every component is zero or
/// subnormal.
fn normalised(a: [f32; 3]) -> [f32; 3] {
    let not_zero = |c: f32| c.abs() > f32::MIN_POSITIVE;
    if not_zero(a[0]) || not_zero(a[1]) || not_zero(a[2]) {
        scale(dot(a, a).sqrt().recip(), a)
    } else {
        a
    }
}

#[cfg(test)]
mod tests {
    use bevy::math::Vec4;
    use bevy::mesh::PlaneMeshBuilder;
    use symbios_avatar::plan::{Blended, Lineage};
    use symbios_avatar::{
        Archetype, Avatar, AvatarConfig, AvatarRecord, Family, MeshKind, QuadrupedParams,
        WingedFamily, WingedParams,
    };

    use super::*;

    fn beast(family: Family) -> AvatarRecord {
        let mut params = QuadrupedParams::default();
        params.set_lineage(Lineage::pure(family));
        AvatarRecord::new("Beast", Archetype::Quadruped(params))
    }

    fn winged(family: WingedFamily) -> AvatarRecord {
        let mut params = WingedParams::default();
        params.set_lineage(Lineage::pure(family));
        AvatarRecord::new("Winged", Archetype::Winged(params))
    }

    fn person(seed: i64) -> AvatarRecord {
        let mut record = AvatarRecord::new("Person", Archetype::default());
        record.reroll(seed);
        record
    }

    fn tangents(mesh: &Mesh) -> Vec<Vec4> {
        match mesh.attribute(Mesh::ATTRIBUTE_TANGENT) {
            Some(VertexAttributeValues::Float32x4(values)) => {
                values.iter().copied().map(Vec4::from).collect()
            }
            _ => panic!("no tangents"),
        }
    }

    /// The two methods agree on all but a sliver of what is drawn of a body with
    /// a relief, the skin and the cloth of people, beasts and winged bodies, and
    /// every tangent lies across its normal, which mikktspace does not promise.
    ///
    /// What is left are corners on a fold of the atlas, where the faces on one
    /// side are mirrored and one tangent cannot serve both: the last face to name
    /// it decides, and mikktspace lets one without an area do so. And points
    /// where two fans of faces meet, on hems and wing tips, which it keeps apart.
    #[test]
    fn every_body_takes_mikktspaces_tangents() {
        let small = AvatarConfig {
            atlas: 64,
            ..AvatarConfig::default()
        };
        let people = [1, 5, 8, 11].map(person);
        let beasts = [Family::Dog, Family::Cat, Family::Horse].map(beast);
        let birds = [WingedFamily::Bat, WingedFamily::Glider, WingedFamily::Bird].map(winged);
        for (at, record) in people.into_iter().chain(beasts).chain(birds).enumerate() {
            let avatar = Avatar::build_with(&record, &small).expect("a body builds");
            for drawn in &avatar.meshes {
                if !matches!(drawn.kind, MeshKind::Skin | MeshKind::Cloth) {
                    continue;
                }
                let name = format!("body {at}'s {:?}", drawn.kind);
                let mesh = crate::mesh_of(drawn);
                let mut slow = mesh.clone();
                slow.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
                slow.generate_tangents().expect("a mesh with UVs");
                let (ours, theirs) = (tangents(&mesh), tangents(&slow));
                for (tangent, normal) in ours.iter().zip(&drawn.mesh.normals) {
                    let along = tangent.truncate();
                    assert!(
                        (along.length() - 1.0).abs() < 1e-3
                            && along.dot(normal.normalize()).abs() < 0.05,
                        "{name} has the tangent {tangent} on the normal {normal}"
                    );
                }

                let (mut corners, mut same, mut mirrored) = (0, 0, 0);
                for face in drawn.mesh.triangulated() {
                    let [a, b, c] = face.map(|at| drawn.mesh.uvs[at as usize]);
                    // Only where a corner is drawn does its tangent count.
                    if (b - a).perp_dot(c - a).abs() < 1e-10 {
                        continue;
                    }
                    for at in face {
                        let (mine, other) = (ours[at as usize], theirs[at as usize]);
                        corners += 1;
                        if mine.w * other.w < 0.0 {
                            mirrored += 1;
                        } else if mine.truncate().angle_between(other.truncate())
                            < 1f32.to_radians()
                        {
                            same += 1;
                        }
                    }
                }
                assert!(corners > 10_000, "{name} draws {corners} corners");
                assert!(same * 100 > corners * 97, "{name}: {same} of {corners}");
                assert!(
                    mirrored * 100 < corners,
                    "{name}: {mirrored} of {corners} are lit the other way round"
                );
            }
        }
    }

    /// A mesh this module cannot read keeps what it has: no tangents.
    #[test]
    fn a_mesh_without_uvs_is_left_alone() {
        let mut mesh: Mesh = PlaneMeshBuilder::default().into();
        mesh.remove_attribute(Mesh::ATTRIBUTE_UV_0);
        generate(&mut mesh);
        assert!(!mesh.contains_attribute(Mesh::ATTRIBUTE_TANGENT));
    }
}
