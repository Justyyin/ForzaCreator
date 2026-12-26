//! Writes a normalized rim as a wheel modelbin on the skeleton, materials and morphs of the stock rim it replaces.

use super::{
    BADGE2, BADGE3, CENTER_CAP, DETAIL, DETAIL2, HUB, INNER, LIP, LUG, PAINTABLE, Part, RIM, RIM2, RIM3, VALVE_CAP, VALVE_STEM, ZONES,
    fit::STOCK_LIP, stored_positions,
};
use crate::{
    Result,
    builder::{self, Game, Object, Options, Wheel},
    bundle::{OwnedBlob, OwnedBundle, tag},
    codec, err,
    geometry::{Geometry, smooth_normals, tangents},
    mesh::{Mesh, Skeleton, bucket},
    model,
};
use glam::{Vec2, Vec3, Vec4};
use std::collections::HashMap;

/// One material slot, ready to be written.
#[derive(Debug, Clone, Default)]
pub struct RimMesh {
    pub zone: String,
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub uvs: Vec<Vec2>,
    pub flakes: Vec<Vec2>,
    /// Ambient occlusion: front in the left half, back in the right one
    pub atlas: Vec<Vec2>,
    pub indices: Vec<u32>,
}

const PER_METRE: f32 = 1.0 / (2.0 * STOCK_LIP);

/// Joins the parts of each slot and gives them the texture coordinates of the stock rims.
pub fn meshes(parts: &[Part], keep_uvs: bool, atlas_radius: f32) -> Vec<RimMesh> {
    let mut list: Vec<RimMesh> = Vec::new();
    for part in parts {
        let mesh = match list.iter_mut().position(|m| m.zone == part.zone) {
            Some(i) => &mut list[i],
            None => {
                list.push(RimMesh { zone: part.zone.clone(), ..RimMesh::default() });
                list.last_mut().expect("just pushed")
            }
        };
        let offset = mesh.positions.len() as u32;
        let count = part.positions.len();
        match part.normals.as_ref().filter(|n| n.len() == count) {
            Some(normals) => mesh.normals.extend(normals),
            None => mesh.normals.extend(smooth_normals(&part.positions, &part.indices, crate::geometry::CREASE_ANGLE)),
        }
        let own = part.uvs.as_ref().filter(|uv| (keep_uvs || part.exact_uvs) && uv.len() == count && has_area(uv));
        let along_axis = |p: &Vec3| Vec2::new(0.5 - p.z * PER_METRE, 0.5 + p.y * PER_METRE);
        match own {
            Some(uvs) => mesh.uvs.extend(uvs),
            None => mesh.uvs.extend(part.positions.iter().map(along_axis)),
        }
        mesh.positions.extend(&part.positions);
        let valid = |t: &&[u32; 3]| {
            t.iter().all(|i| (*i as usize) < count) && t[0] != t[1] && t[1] != t[2] && t[0] != t[2]
        };
        mesh.indices.extend(part.indices.as_chunks::<3>().0.iter().filter(valid).flatten().map(|i| i + offset));
    }
    list.retain(|m| m.indices.len() >= 3);
    for mesh in &mut list {
        // The sparkles of the paint start somewhere else on every part.
        let hash = mesh.zone.bytes().fold(2_166_136_261u32, |h, b| (h ^ u32::from(b)).wrapping_mul(16_777_619));
        let part = |v: u32| 1.0 + (v & 0xFFFF) as f32 / 65535.0 * 14.0;
        let (offset, scale) = (Vec2::new(part(hash), part(hash >> 16)), PER_METRE * 3.3);
        mesh.flakes = mesh.positions.iter().map(|p| offset + Vec2::new(-p.z, p.y) * scale).collect();
        assign_atlas(mesh, atlas_radius.max(1e-4));
    }
    list
}

fn has_area(uvs: &[Vec2]) -> bool {
    let (low, high) = uvs.iter().fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    uvs.iter().all(|p| p.is_finite()) && (high - low).min_element() > 1e-4
}

fn assign_atlas(mesh: &mut RimMesh, radius: f32) {
    let count = mesh.positions.len();
    let place = |p: Vec3, front: bool| {
        let (a, b) = (0.5 - p.z / (2.0 * radius), 0.5 + p.y / (2.0 * radius));
        Vec2::new(if front { 0.0 } else { 0.5 } + 0.5 * a, 0.25 + 0.5 * b)
    };
    mesh.atlas = vec![Vec2::ZERO; count];
    let mut side: Vec<Option<bool>> = vec![None; count];
    // A vertex on both sides exists twice.
    let mut copies: HashMap<u32, u32> = HashMap::new();
    for t in 0..mesh.indices.len() / 3 {
        let corners: [u32; 3] = std::array::from_fn(|k| mesh.indices[t * 3 + k]);
        let p = corners.map(|i| mesh.positions[i as usize]);
        let face = (p[1] - p[0]).cross(p[2] - p[0]);
        // The winding can be either way; the normals know the outside.
        let outside: Vec3 = corners.iter().map(|i| mesh.normals[*i as usize]).sum();
        let front = face.x * if face.dot(outside) < 0.0 { -1.0 } else { 1.0 } <= 0.0;
        for (k, v) in corners.into_iter().enumerate() {
            let i = v as usize;
            mesh.indices[t * 3 + k] = match side[i] {
                None => {
                    side[i] = Some(front);
                    mesh.atlas[i] = place(mesh.positions[i], front);
                    v
                }
                Some(known) if known == front => v,
                Some(_) => *copies.entry(v).or_insert_with(|| {
                    mesh.positions.push(mesh.positions[i]);
                    mesh.normals.push(mesh.normals[i]);
                    mesh.uvs.push(mesh.uvs[i]);
                    mesh.flakes.push(mesh.flakes[i]);
                    mesh.atlas.push(place(mesh.positions[i], front));
                    mesh.positions.len() as u32 - 1
                }),
            };
        }
    }
}

/// Material of a slot with another one than the stock rim has.
pub type Overrides = HashMap<String, OwnedBlob>;

/// Materials of a rim by the name of their slot.
pub fn materials(rim: &OwnedBundle) -> Vec<(String, OwnedBlob)> {
    let mut list: Vec<(String, OwnedBlob)> = Vec::new();
    for blob in rim.blobs.iter().filter(|b| b.tag == tag::MATERIAL_INSTANCE) {
        if let Some(name) = blob.name().filter(|n| !n.is_empty())
            && !list.iter().any(|m| m.0.eq_ignore_ascii_case(&name))
        {
            list.push((name, blob.clone()));
        }
    }
    list
}

fn similar(zone: &str) -> &'static [&'static str] {
    match zone {
        RIM => &[INNER, LIP, RIM2],
        RIM2 => &[RIM, INNER],
        RIM3 | INNER => &[RIM, RIM2],
        LIP => &[RIM, INNER],
        LUG => &[DETAIL, RIM],
        VALVE_STEM => &[VALVE_CAP, DETAIL],
        VALVE_CAP => &[VALVE_STEM, DETAIL],
        DETAIL => &[DETAIL2, LUG],
        DETAIL2 => &[DETAIL, LUG],
        HUB => &[DETAIL, RIM],
        CENTER_CAP => &[BADGE2, DETAIL],
        BADGE2 => &[CENTER_CAP, DETAIL],
        BADGE3 => &[BADGE2, CENTER_CAP],
        _ => &[],
    }
}

/// A slot the stock rim does not have gets the material of the closest one.
fn material(zone: &str, stock: &[(String, OwnedBlob)], own: &Overrides) -> Option<OwnedBlob> {
    let find = |name: &str| stock.iter().find(|m| m.0.eq_ignore_ascii_case(name)).map(|m| &m.1);
    let blob = own.get(zone).or_else(|| find(zone)).or_else(|| similar(zone).iter().find_map(|s| own.get(*s).or_else(|| find(s))));
    let any = || stock.iter().find(|m| !m.0.to_lowercase().starts_with("blur")).map(|m| &m.1);
    let mut blob = blob.or_else(any)?.clone();
    // The game and its paint shop know the slot by this name, whichever rim the material came from.
    blob.set_name(zone);
    Some(blob)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    Stock,
    Paint,
    Chrome,
    Steel,
    Black,
}

/// Name and explanation of the finishes
pub const FINISHES: [(Finish, &str, &str); 5] = [
    (Finish::Stock, "Like the stock rim", "Each zone keeps the material the stock rim has in that slot."),
    (Finish::Paint, "In-game paint", "The zones take the player's paint, two-tone, pattern and flake paints included."),
    (Finish::Chrome, "Chrome", "Polished chrome that does not change with the paint."),
    (Finish::Steel, "Steel", "Brushed steel hardware."),
    (Finish::Black, "Black", "A dark matte finish."),
];

/// Path of the library file a material is based on.
pub fn resource_path(material: &OwnedBlob) -> Option<String> {
    let inner = OwnedBundle::parse(&material.data).ok()?;
    let resource = inner.first(tag::MATERIAL_RESOURCE)?;
    Some(codec::read(&resource.data, |c, s: &mut String| c.string7(s)).ok()?.0)
}

/// A material with this finish, if the rim has one.
pub fn finish_in(rim: &OwnedBundle, finish: Finish) -> Option<OwnedBlob> {
    let ends: &[&str] = match finish {
        Finish::Stock => return None,
        Finish::Paint => &["\\wheelpaint.materialbin"],
        Finish::Chrome => &["\\metal\\chrome.materialbin"],
        Finish::Steel => &["\\metal\\steel_ch1.materialbin", "\\metal\\steel.materialbin"],
        Finish::Black => &["\\specialcase\\blackframe.materialbin"],
    };
    let fits = |b: &&OwnedBlob| {
        let path = resource_path(b).unwrap_or_default().replace('/', "\\").to_lowercase();
        b.tag == tag::MATERIAL_INSTANCE && ends.iter().any(|e| path.ends_with(e))
    };
    rim.blobs.iter().find(fits).cloned()
}

/// Slots a finish for the body or for the hardware covers
pub fn finish_zones(body: bool) -> Vec<&'static str> {
    if body { ZONES[..PAINTABLE].iter().map(|z| z.0).collect() } else { vec![LUG, DETAIL, DETAIL2, VALVE_STEM] }
}

pub struct Choices {
    pub keep_uvs: bool,
    pub lods: Vec<u8>,
    pub motion_blur: bool,
    pub materials: Overrides,
    /// Slots drawn with cut-out transparency
    pub cut_out: Vec<String>,
}

pub struct Built {
    pub bundle: OwnedBundle,
    pub meshes: Vec<RimMesh>,
    pub notes: Vec<String>,
}

pub fn build(parts: &[Part], stock: &OwnedBundle, choices: &Choices) -> Result<Built> {
    let largest = parts.iter().flat_map(|p| &p.positions).map(|p| p.y.hypot(p.z)).fold(0.0, f32::max);
    let radius = STOCK_LIP.max(largest * 1.002);
    let meshes = meshes(parts, choices.keep_uvs, radius);
    if meshes.is_empty() {
        return err("The rim has no triangles to write");
    }
    let known = materials(stock);
    let wheel = |radius| Wheel { min_x: 0.0, max_x: 1.0, center: Vec2::ZERO, radius, canonical: radius };
    let mut lods = choices.lods.clone();
    lods.retain(|l| *l <= 5);
    if lods.is_empty() {
        lods.push(0);
    }
    let mut objects = Vec::new();
    for mesh in &meshes {
        let Some(material) = material(&mesh.zone, &known, &choices.materials) else {
            return err("The target rim has no materials to use");
        };
        let count = mesh.positions.len();
        let own = |uvs: &[Vec2]| tangents(&mesh.positions, &mesh.normals, uvs, &mesh.indices);
        let sets = vec![own(&mesh.uvs), own(&mesh.flakes), own(&mesh.atlas)];
        let geometry = Geometry {
            bone: None,
            name: "wheel".into(),
            material: mesh.zone.clone(),
            positions: mesh.positions.clone(),
            normals: mesh.normals.clone(),
            uvs: vec![mesh.uvs.clone(), mesh.flakes.clone(), mesh.atlas.clone(), mesh.uvs.clone(), vec![Vec2::Y; count]],
            tangents: sets[0].clone(),
            tangent_sets: sets,
            colors: Some(vec![Vec4::ONE; count]),
            indices: mesh.indices.clone(),
        };
        let cut_out = choices.cut_out.contains(&mesh.zone);
        objects.push(Object {
            material: Some(material),
            bucket: bucket::SHADOW | bucket::NOT_SHADOW | if cut_out { bucket::ALPHA_TO_COVERAGE } else { bucket::OPAQUE },
            lods: lods.clone(),
            bone: 0,
            shadow: false,
            morph_damage: false,
            wheel: Some(wheel(radius)),
            ..Object::new(geometry)
        });
    }
    let mut notes = Vec::new();
    if choices.motion_blur {
        let blur = blur_discs(stock, &known, wheel(STOCK_LIP))?;
        if blur.is_empty() {
            notes.push("The target rim has no motion blur discs, so none were added.".into());
        }
        objects.extend(blur);
    }
    let skeleton = stock.first(tag::SKELETON).map(Skeleton::read).transpose()?;
    let options = Options { shadows: false, skeleton, wheel: Some(wheel(radius)), ..Options::new(Game::Fh6) };
    Ok(Built { bundle: builder::build(&objects, &options)?, meshes, notes })
}

/// The discs the game shows at speed sit at the stock lip and fit every rim.
fn blur_discs(stock: &OwnedBundle, known: &[(String, OwnedBlob)], wheel: Wheel) -> Result<Vec<Object>> {
    let model = model::parse(&stock.write()?)?;
    let raw: Vec<&OwnedBlob> = stock.blobs.iter().filter(|b| b.tag == tag::MESH).collect();
    let mut discs = Vec::new();
    for mesh in model.meshes.iter().filter(|m| m.name.to_lowercase().starts_with("blur")) {
        let Some((name, material)) = known.iter().find(|m| m.0.eq_ignore_ascii_case(&mesh.material_name)) else { continue };
        let count = mesh.positions.len();
        let up = |uv: &Vec<Vec2>| uv.iter().map(|p| Vec2::new(p.x, 1.0 - p.y)).collect::<Vec<_>>();
        let first = mesh.uvs.first().filter(|uv| uv.len() == count).map(up).unwrap_or(vec![Vec2::ZERO; count]);
        let uvs: Vec<_> = (0..5).map(|c| mesh.uvs.get(c).filter(|uv| uv.len() == count).map_or_else(|| first.clone(), up)).collect();
        let positions = stored_positions(&model, mesh);
        let along = tangents(&positions, &mesh.normals, &first, &mesh.indices);
        let geometry = Geometry {
            bone: None,
            name: mesh.name.split('_').next().unwrap_or("Blur").into(),
            material: name.clone(),
            positions,
            normals: mesh.normals.clone(),
            uvs,
            tangent_sets: vec![along.clone(); 3],
            tangents: along,
            colors: Some(vec![Vec4::ONE; count]),
            indices: mesh.indices.clone(),
        };
        let lod = (0..=5).find(|l| mesh.in_lod(*l)).unwrap_or(5);
        discs.push(Object {
            material: Some(material.clone()),
            bucket: Mesh::read(raw[mesh.number])?.bucket,
            lods: vec![lod],
            bone: 0,
            shadow: false,
            morph_damage: false,
            wheel: Some(wheel),
            ..Object::new(geometry)
        });
    }
    Ok(discs)
}
