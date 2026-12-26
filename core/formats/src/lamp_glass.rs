//! Colors of the glass over headlights and taillights, and of the lamps behind it.
//! One material often covers several lamps, so a mesh is divided where its pieces get different colors.

use crate::{
    Error, Result,
    bundle::{OwnedBlob, OwnedBundle, tag},
    err,
    mesh::{Buffer, Mesh, ModelInfo},
    model,
    params::{Parameter, Parameters, Value},
    scene::{Scene, file_name},
};
use glam::{Vec3, Vec4};
use std::collections::{BTreeMap, HashMap};

/// Names of the colors in materials for glass, the first one is added where none is
const GLASS: [u32; 3] = [0x1925_D9BF, 0x1F30_F777, 0x36CA_5A12];
/// Color a lamp shines in
const LAMP: u32 = 0x1D6A_A640;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Lamp {
    Headlight,
    Daytime,
    Fog,
    FrontIndicator,
    Side,
    Tail,
    Brake,
    Reverse,
    RearIndicator,
    Plate,
}

pub const LAMPS: [(Lamp, &str); 10] = [
    (Lamp::Headlight, "Headlights"),
    (Lamp::Daytime, "Daytime running lights"),
    (Lamp::Fog, "Fog lights"),
    (Lamp::FrontIndicator, "Front indicators"),
    (Lamp::Side, "Side markers and mirrors"),
    (Lamp::Tail, "Taillights"),
    (Lamp::Brake, "Brake lights"),
    (Lamp::Reverse, "Reverse lights"),
    (Lamp::RearIndicator, "Rear indicators"),
    (Lamp::Plate, "Plate light"),
];

/// A connected piece of glass, or of a lamp
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub model: usize,
    /// Place in the list of meshes of the model
    pub mesh: usize,
    /// Numbers of the triangles
    pub triangles: Vec<usize>,
    pub lamp: Lamp,
    /// Glass, as opposed to the lamp behind it
    pub glass: bool,
    /// As stored: linear, white is clear
    pub color: Vec3,
    /// Box on the car
    pub min: Vec3,
    pub max: Vec3,
}

/// Triangles that hang together. Corners at the same place count as one.
pub fn pieces(mesh: &model::Mesh) -> Vec<Vec<usize>> {
    fn root(parent: &mut [usize], mut x: usize) -> usize {
        while parent[x] != x {
            parent[x] = parent[parent[x]];
            x = parent[x];
        }
        x
    }
    let mut known: HashMap<[i64; 3], usize> = HashMap::new();
    let corner: Vec<usize> = mesh.positions.iter().map(|p| {
        let next = known.len();
        *known.entry(p.to_array().map(|v| (f64::from(v) * 1e4).round() as i64)).or_insert(next)
    }).collect();
    let mut parent: Vec<usize> = (0..known.len()).collect();
    let triangles = || mesh.indices.as_chunks::<3>().0.iter().map(|t| t.map(|i| corner[i as usize]));
    for t in triangles() {
        let a = root(&mut parent, t[0]);
        for other in &t[1..] {
            let b = root(&mut parent, *other);
            parent[b] = a;
        }
    }
    let mut found: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut order: Vec<usize> = Vec::new();
    for (i, t) in triangles().enumerate() {
        let r = root(&mut parent, t[0]);
        if !found.contains_key(&r) {
            order.push(r);
        }
        found.entry(r).or_default().push(i);
    }
    order.into_iter().filter_map(|r| found.remove(&r)).collect()
}

/// Puts pieces together that touch or nearly do: a lens is often made of many loose surfaces.
fn joined(mesh: &model::Mesh) -> Vec<Vec<usize>> {
    const GAP: Vec3 = Vec3::splat(0.015);
    type Part = (Vec<usize>, Vec3, Vec3);
    let mut done: Vec<Part> = Vec::new();
    for triangles in pieces(mesh) {
        let corners: Vec<Vec3> = triangles.iter().flat_map(|t| &mesh.indices[t * 3..t * 3 + 3]).map(|i| mesh.positions[*i as usize]).collect();
        let (min, max) = model::bounds(&corners);
        let mut new: Part = (triangles, min, max);
        // The box grows with every piece it takes in, so it looks again.
        while let Some(i) = done.iter().position(|d| (d.1 - GAP).cmple(new.2).all() && (d.2 + GAP).cmpge(new.1).all()) {
            let old = done.swap_remove(i);
            new.0.extend(old.0);
            (new.1, new.2) = (new.1.min(old.1), new.2.max(old.2));
        }
        done.push(new);
    }
    done.into_iter().map(|mut d| {
        d.0.sort_unstable();
        d.0
    }).collect()
}

/// What a lamp is for, by the words in its name
fn by_name(text: &str, rear: bool) -> Option<Lamp> {
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    Some(if has(&["platelight", "licenseplate"]) {
        Lamp::Plate
    } else if has(&["reverse", "backup"]) {
        Lamp::Reverse
    } else if has(&["indicator", "turnsignal", "blinker"]) {
        if rear { Lamp::RearIndicator } else { Lamp::FrontIndicator }
    } else if has(&["brake", "chmsl"]) {
        Lamp::Brake
    } else if has(&["drl", "daytime"]) {
        Lamp::Daytime
    } else if has(&["fog"]) {
        Lamp::Fog
    } else if has(&["sidemarker"]) {
        Lamp::Side
    } else if has(&["tail"]) {
        Lamp::Tail
    } else if has(&["headlight", "headlamp"]) {
        Lamp::Headlight
    } else {
        return None;
    })
}

fn color(material: &crate::material::Material, names: &[u32]) -> Option<Vec3> {
    material.parameters.iter().find_map(|p| match &p.value {
        crate::material::Value::Vector(v) if names.contains(&p.hash) => Some(v.truncate()),
        _ => None,
    })
}

/// All pieces of glass over lamps, and the lamps, with what they are for
pub fn find(scene: &Scene) -> Vec<Piece> {
    let all = scene.instances.iter().filter(|i| i.wheel.is_none()).flat_map(|i| scene.models[i.model].model.meshes.iter().filter(|m| !m.shadow).map(|m| (m, i.transform)));
    let Some((low, high)) = crate::scene::placed_bounds(all) else { return Vec::new() };
    let mut found: Vec<Piece> = Vec::new();
    // Corners of lamps with a telling name, to know what the glass in front of them is for
    let mut lamps: Vec<(Lamp, Vec<Vec3>)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for instance in scene.instances.iter().filter(|i| i.wheel.is_none()) {
        if !seen.insert(instance.model) {
            continue;
        }
        let source = &scene.models[instance.model];
        let path = file_name(&source.path).to_lowercase();
        for (k, mesh) in source.model.meshes.iter().enumerate().filter(|(_, m)| !m.shadow) {
            let Some(material) = mesh.material.and_then(|m| source.model.materials.get(m)) else { continue };
            let base = material.base.as_deref().unwrap_or("").to_lowercase().replace('/', "\\");
            let leaf = file_name(&base);
            let is_lamp = base.contains("\\lamp\\");
            if !is_lamp && !(leaf.starts_with("glass") && !["window", "windshield"].iter().any(|w| leaf.contains(w))) {
                continue;
            }
            // A lamp has one color; only glass is divided.
            let parts = if is_lamp { vec![(0..mesh.indices.len() / 3).collect()] } else { joined(mesh) };
            for triangles in parts {
                let corners: Vec<Vec3> = triangles.iter().flat_map(|t: &usize| &mesh.indices[t * 3..t * 3 + 3]).map(|i| instance.transform.transform_point3(mesh.positions[*i as usize])).collect();
                let (min, max) = model::bounds(&corners);
                let middle = (min + max) / 2.0;
                let along = (middle.z - low.z) / (high.z - low.z).max(1e-3);
                let outside = middle.x.abs() > low.x.abs().max(high.x.abs()) * 0.6;
                let single = scene.instances.len() == 1;
                let rear = along < 0.5;
                // The rest of the car has glass over gauges and bulbs in the roof.
                if !single && (0.28..0.72).contains(&along) && !outside {
                    continue;
                }
                let own = by_name(&format!("{path} {} {}", mesh.name, material.name).to_lowercase(), rear);
                let place = match own {
                    Some(lamp) => lamp,
                    None if !single && (0.28..0.72).contains(&along) => Lamp::Side,
                    None if rear => Lamp::Tail,
                    None => Lamp::Headlight,
                };
                if is_lamp {
                    lamps.push((place, corners));
                }
                let color = color(material, if is_lamp { &[LAMP] } else { &GLASS }).unwrap_or(Vec3::ONE);
                found.push(Piece { model: instance.model, mesh: k, triangles, lamp: place, glass: !is_lamp, color, min, max });
            }
        }
    }
    for piece in found.iter_mut().filter(|p| p.glass && matches!(p.lamp, Lamp::Headlight | Lamp::Tail)) {
        // How much of each lamp lies right behind this piece. Most corners win.
        let size = Vec3::new(0.01, 0.01, 0.12);
        let inside = |c: &Vec3| c.cmpge(piece.min - size).all() && c.cmple(piece.max + size).all();
        let mut counts: BTreeMap<Lamp, usize> = BTreeMap::new();
        for (lamp, corners) in &lamps {
            *counts.entry(*lamp).or_default() += corners.iter().filter(|c| inside(c)).count();
        }
        if let Some((lamp, _)) = counts.into_iter().filter(|c| c.1 > 0).max_by_key(|c| c.1) {
            piece.lamp = lamp;
        }
    }
    found
}

/// How much glass of a color hides, for the picture
pub fn opacity(color: Vec3) -> f32 {
    let (dark, clear) = (color.max_element().clamp(0.0, 1.0).powf(1.0 / 2.2), color.min_element().clamp(0.0, 1.0).powf(1.0 / 2.2));
    (0.12 + (1.0 - clear) * 0.33 + (1.0 - dark) * 0.45).min(0.9)
}

/// New colors for the triangles of one mesh, by its number in the file
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub mesh: usize,
    pub glass: bool,
    pub parts: Vec<(Vec<usize>, Vec3)>,
}

fn with_color(material: &OwnedBlob, glass: bool, color: Vec3) -> Result<OwnedBlob> {
    let mut material = material.clone();
    let mut inner = OwnedBundle::parse(&material.data)?;
    if inner.first(tag::MATERIAL_PARAMETERS).is_none() {
        inner.blobs.push(Parameters::empty_blob());
    }
    let blob = inner.first_mut(tag::MATERIAL_PARAMETERS).expect("just added");
    let mut parameters = Parameters::read(blob)?;
    let names: &[u32] = if glass { &GLASS } else { &[LAMP] };
    let version = parameters.list.iter().find(|p| matches!(p.value, Value::Vector(_) | Value::Color(_))).or(parameters.list.first()).map_or((2, 0), |p| p.version);
    let old = parameters.list.iter_mut().find(|p| names.contains(&p.hash));
    match old {
        Some(Parameter { value: Value::Vector(v) | Value::Color(v), .. }) => *v = color.extend(v.w),
        Some(p) => return err(format!("The color of the material is stored as {}, which cannot be changed", p.value.type_name())),
        None => parameters.list.push(Parameter { version, hash: names[0], value: Value::Vector(color.extend(1.0)), ..Parameter::default() }),
    }
    parameters.write(blob)?;
    material.data = inner.write()?;
    Ok(material)
}

struct Group {
    color: Option<Vec3>,
    triangles: Vec<usize>,
}

fn same(a: Option<Vec3>, b: Option<Vec3>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => a.abs_diff_eq(b, 1e-6),
        (a, b) => a.is_none() && b.is_none(),
    }
}

/// Bytes a mesh uses of the index buffer
fn range(mesh: &Mesh) -> Option<std::ops::Range<usize>> {
    let width = if mesh.wide_indices { 4 } else { 2 };
    let start = usize::try_from(i64::from(mesh.index_buffer_offset) + i64::from(mesh.first_index) * width as i64).ok()?;
    Some(start..start + usize::try_from(mesh.index_count).ok()? * width)
}

/// Writes the colors. Pieces with a color of their own become meshes of their own.
pub fn paint(bundle: &mut OwnedBundle, changes: &[Change]) -> Result<()> {
    let places: Vec<usize> = (0..bundle.blobs.len()).filter(|i| bundle.blobs[*i].tag == tag::MESH).collect();
    let all: Vec<Mesh> = places.iter().map(|i| Mesh::read(&bundle.blobs[*i])).collect::<Result<_>>()?;
    // Every mesh in groups of one color; `None` keeps what it has.
    let mut groups: Vec<Vec<Group>> = Vec::new();
    let mut glass = vec![true; all.len()];
    for (number, mesh) in all.iter().enumerate() {
        let count = mesh.index_count.max(0) as usize / 3;
        let mut color: Vec<Option<Vec3>> = vec![None; count];
        for change in changes.iter().filter(|c| c.mesh == number) {
            glass[number] = change.glass;
            for (triangles, new) in &change.parts {
                for t in triangles {
                    *color.get_mut(*t).ok_or_else(|| Error("The file was changed by another program. Open it again.".into()))? = Some(*new);
                }
            }
        }
        let mut own: Vec<Group> = Vec::new();
        for (t, c) in color.into_iter().enumerate() {
            match own.iter_mut().find(|g| same(g.color, c)) {
                Some(g) => g.triangles.push(t),
                None => own.push(Group { color: c, triangles: vec![t] }),
            }
        }
        groups.push(own);
    }
    if changes.iter().any(|c| c.mesh >= all.len()) {
        return err("The file has fewer meshes than expected");
    }

    // A material keeps its name for the color most of its triangles have, or for the parts that do not change.
    let mut materials: BTreeMap<i16, Vec<(Option<Vec3>, usize)>> = BTreeMap::new();
    for (mesh, own) in all.iter().zip(&groups) {
        let list = materials.entry(mesh.material()).or_default();
        for group in own {
            match list.iter_mut().find(|l| same(l.0, group.color)) {
                Some(l) => l.1 += group.triangles.len(),
                None => list.push((group.color, group.triangles.len())),
            }
        }
    }
    let mut next = bundle.blobs.iter().filter(|b| b.tag == tag::MATERIAL_INSTANCE).filter_map(|b| b.id()).max().unwrap_or(0) + 1;
    let mut new_ids: Vec<(i16, Vec3, i16)> = Vec::new();
    let mut added = 0;
    for (id, list) in materials.iter().filter(|m| m.1.iter().any(|c| c.0.is_some())) {
        let keeps = if list.iter().any(|c| c.0.is_none()) { None } else { list.iter().max_by_key(|c| c.1).and_then(|c| c.0) };
        let place = bundle.blobs.iter().position(|b| b.tag == tag::MATERIAL_INSTANCE && b.id().unwrap_or(1) as i16 == *id);
        let place = place.ok_or_else(|| Error("The material of the glass is missing in the file".into()))?;
        let old = bundle.blobs[place].clone();
        let kind = all.iter().zip(&groups).zip(&glass).find(|((m, g), _)| m.material() == *id && g.iter().any(|g| g.color.is_some())).is_none_or(|(_, glass)| *glass);
        for color in list.iter().filter_map(|c| c.0) {
            let mut blob = with_color(&old, kind, color)?;
            if same(Some(color), keeps) {
                bundle.blobs[place] = blob;
                continue;
            }
            let number = i16::try_from(next).map_err(|_| Error("The file has too many materials".into()))?;
            blob.set_meta(tag::META_ID, next.to_le_bytes().to_vec());
            let [r, g, b] = color.clamp(Vec3::ZERO, Vec3::ONE).powf(1.0 / 2.2).to_array().map(|v| (v * 255.0).round() as u8);
            blob.set_name(&format!("{}_{r:02x}{g:02x}{b:02x}", old.name().unwrap_or_else(|| "glass".into())));
            let last = bundle.blobs.iter().rposition(|b| b.tag == tag::MATERIAL_INSTANCE).unwrap_or(place);
            bundle.blobs.insert(last + 1, blob);
            new_ids.push((*id, color, number));
            (next, added) = (next + 1, added + 1);
        }
    }

    // The new materials have moved the meshes.
    let places: Vec<usize> = (0..bundle.blobs.len()).filter(|i| bundle.blobs[*i].tag == tag::MESH).collect();
    let store = bundle.blobs.iter().position(|b| b.tag == tag::INDEX_BUFFER).ok_or_else(|| Error("No index buffer".into()))?;
    let mut indices = Buffer::read(&bundle.blobs[store])?;
    let mut more = 0;
    let id_of = |mesh: &Mesh, color: Option<Vec3>| new_ids.iter().find(|n| n.0 == mesh.material() && same(Some(n.1), color)).map(|n| n.2);
    // From the end, so the places before stay right
    for (number, mesh) in all.iter().enumerate().rev() {
        let own = &groups[number];
        if own.iter().all(|g| g.color.is_none()) {
            continue;
        }
        let bytes = range(mesh).filter(|r| r.end <= indices.data.len()).ok_or_else(|| Error("The index buffer is too short".into()))?;
        if own.len() > 1 {
            // Another order of whole triangles changes nothing for meshes that use the same part of the buffer.
            let partly = |o: &Mesh| range(o).is_some_and(|r| r != bytes && r.start < bytes.end && bytes.start < r.end);
            if all.iter().any(partly) {
                return err("Other meshes use some of the same triangles, so the glass cannot be divided");
            }
            let size = if mesh.wide_indices { 12 } else { 6 };
            let old = indices.data[bytes.clone()].to_vec();
            let sorted = own.iter().flat_map(|g| &g.triangles).flat_map(|t| &old[t * size..(t + 1) * size]);
            let sorted: Vec<u8> = sorted.copied().collect();
            indices.data[bytes].copy_from_slice(&sorted);
        }
        let original = bundle.blobs[places[number]].clone();
        let mut first = mesh.first_index;
        for (i, group) in own.iter().enumerate() {
            let mut part = mesh.clone();
            part.first_index = first;
            part.index_count = group.triangles.len() as i32 * 3;
            part.triangle_count = group.triangles.len() as i32;
            first += part.index_count;
            if let Some(id) = id_of(mesh, group.color) {
                part.set_material(id);
            }
            let mut blob = original.clone();
            part.write(&mut blob)?;
            if i == 0 {
                bundle.blobs[places[number]] = blob;
            } else {
                blob.set_name(&format!("{}_{i}", original.name().unwrap_or_default()));
                bundle.blobs.insert(places[number] + i, blob);
                more += 1;
            }
        }
    }
    let store = bundle.blobs.iter().position(|b| b.tag == tag::INDEX_BUFFER).expect("was there");
    indices.write(&mut bundle.blobs[store])?;
    if let Some(blob) = bundle.first_mut(tag::MODEL) {
        let mut info = ModelInfo::read(blob)?;
        info.meshes += more;
        info.materials += added;
        info.write(blob)?;
    }
    Ok(())
}

/// Linear color as the files have it, from one of the screen
pub fn linear(color: Vec3) -> Vec3 {
    color.clamp(Vec3::ZERO, Vec3::ONE).powf(2.2)
}

/// The color as it is shown on the screen
pub fn shown(color: Vec3) -> Vec3 {
    Vec4::from((color.clamp(Vec3::ZERO, Vec3::ONE).powf(1.0 / 2.2), 1.0)).truncate()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{builder::{self, Game, Object, Options}, geometry::Geometry};

    /// Two panes next to each other in one mesh, and a body with the same material
    fn file() -> Vec<u8> {
        let pane = |x: f32, first: u32| {
            let positions = [(0.0, 0.0), (0.2, 0.0), (0.2, 0.1), (0.0, 0.1)].map(|(a, b)| Vec3::new(x + a, b, 2.0));
            (positions, [0, 1, 2, 0, 2, 3].map(|i| i + first))
        };
        let (a, b) = (pane(-0.5, 0), pane(0.5, 4));
        let glass = Geometry {
            name: "lens".into(),
            material: "gls_clear".into(),
            positions: [a.0, b.0].concat(),
            normals: vec![Vec3::Z; 8],
            uvs: vec![vec![glam::Vec2::ZERO; 8]],
            indices: [a.1, b.1].concat(),
            ..Geometry::default()
        };
        let other = Geometry { name: "other".into(), ..glass.clone() };
        builder::build(&[Object::new(glass), Object::new(other)], &Options::new(Game::Fh6)).unwrap().write().unwrap()
    }

    fn colors(m: &model::Model) -> Vec<(String, usize, Option<Vec3>)> {
        m.meshes.iter().filter(|m| m.in_lod(0) && !m.shadow).map(|x| (x.name.clone(), x.indices.len() / 3, color(&m.materials[x.material.unwrap()], &GLASS))).collect()
    }

    #[test]
    fn pieces_get_colors_of_their_own() {
        let bytes = file();
        let before = model::parse(&bytes).unwrap();
        let mesh = before.meshes.iter().position(|m| m.name.contains("lens") && m.in_lod(0)).unwrap();
        let found = pieces(&before.meshes[mesh]);
        assert_eq!(found.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2]);
        let red = Vec3::new(0.5, 0.0, 0.0);
        let right = before.meshes[mesh].positions[before.meshes[mesh].indices[found[1][0] * 3] as usize].x;

        let mut bundle = OwnedBundle::parse(&bytes).unwrap();
        paint(&mut bundle, &[Change { mesh: before.meshes[mesh].number, glass: true, parts: vec![(found[1].clone(), red)] }]).unwrap();
        let after = model::parse(&bundle.write().unwrap()).unwrap();
        assert_eq!((after.meshes.len(), after.materials.len()), (before.meshes.len() + 1, before.materials.len() + 1));
        let painted: Vec<_> = colors(&after).into_iter().filter(|c| c.2 == Some(red)).collect();
        assert_eq!((painted.len(), painted[0].1), (1, 2));
        let new = after.meshes.iter().find(|m| m.name == painted[0].0 && m.indices.len() == 6 && m.positions.iter().all(|p| (p.x - right).abs() < 0.21));
        assert!(new.is_some());
        let triangles = |m: &model::Model| m.meshes.iter().map(|m| m.indices.len()).sum::<usize>();
        assert_eq!(triangles(&after), triangles(&before));
        let info = ModelInfo::read(bundle.first(tag::MODEL).unwrap()).unwrap();
        assert_eq!((info.meshes as usize, info.materials as usize), (after.meshes.len(), after.materials.len()));

        // The same color for everything only changes the material.
        let mut bundle = OwnedBundle::parse(&bytes).unwrap();
        let whole = |m: &model::Mesh| Change { mesh: m.number, glass: true, parts: vec![((0..m.indices.len() / 3).collect(), red)] };
        paint(&mut bundle, &before.meshes.iter().filter(|m| !m.shadow).map(whole).collect::<Vec<_>>()).unwrap();
        let after = model::parse(&bundle.write().unwrap()).unwrap();
        assert_eq!((after.meshes.len(), after.materials.len()), (before.meshes.len(), before.materials.len()));
        assert!(colors(&after).iter().all(|c| c.2 == Some(red)));
    }

    #[test]
    fn dark_glass_hides_more() {
        assert!(opacity(Vec3::ONE) < 0.13 && opacity(Vec3::splat(0.01)) > 0.7);
        assert!(shown(linear(Vec3::new(0.2, 0.5, 1.0))).abs_diff_eq(Vec3::new(0.2, 0.5, 1.0), 1e-5));
    }
}
