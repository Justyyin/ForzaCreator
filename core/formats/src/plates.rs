//! Own license plates: a new plate with its own picture in the place of the one a car has, or the plates of all cars.

use crate::{
    Result,
    builder::{self, Game, Object, Options},
    bundle::{OwnedBundle, tag},
    codec::Guid,
    err,
    geometry::{self, Geometry},
    mesh::{Mesh, Skeleton},
    model,
    rim::decal,
    texture::{Image, Texture},
    texture_write,
};
use glam::{Mat4, Vec2, Vec3};

const PLASTIC: &str = r"Game:\Media\cars\_library\materials\_fmnext\plastic\plastic.materialbin";

/// Whether a file of a car is a plate, and not its light
pub fn is_plate(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path).to_lowercase();
    name.starts_with("plate") && name.ends_with(".modelbin") && !name.contains("light")
}

/// Where a plate is on the car
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub middle: Vec3,
    /// Away from the car, and to the right as it is read
    pub out: Vec3,
    pub right: Vec3,
    /// Width and height in meters
    pub size: Vec2,
    bone: i16,
    /// Triangles in the order of the game go around this way
    turn: f32,
}

/// Finds the plate in its model. `None` if it was emptied, as some mods do.
pub fn place(file: &[u8]) -> Result<Option<Place>> {
    let (shown, bundle) = (model::parse(file)?, OwnedBundle::parse(file)?);
    // The plate itself is the widest part; of its levels of detail the first is the finest.
    let wide = |m: &&model::Mesh| m.max.x - m.min.x;
    let Some(mesh) = shown.meshes.iter().filter(|m| !m.shadow && m.indices.len() > 6).filter(|m| !m.name.to_lowercase().contains("bracket")).max_by(|a, b| wide(a).total_cmp(&wide(b)).then(b.number.cmp(&a.number))) else { return Ok(None) };
    let size = mesh.max - mesh.min;
    if size.x < 0.1 || size.y < 0.05 {
        return Ok(None);
    }
    let side = Vec3::Z * (mesh.min.z + mesh.max.z).signum();
    let (mut out, mut turn) = (Vec3::ZERO, 0.0);
    for t in mesh.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
        let (face, normal) = ((b - a).cross(c - a), t.iter().map(|i| mesh.normals.get(*i as usize).copied().unwrap_or(side)).sum::<Vec3>());
        out += normal.normalize_or_zero() * face.length() * if normal.dot(side) > 0.5 { 1.0 } else { 0.0 };
        turn += face.dot(normal);
    }
    let out = out.normalize_or(side);
    let right = out.cross(Vec3::Y).normalize_or(Vec3::X);
    let up = right.cross(out).normalize_or(Vec3::Y);
    let along = |axis: Vec3| mesh.positions.iter().map(|p| p.dot(axis)).fold((f32::MAX, f32::MIN), |s, v| (s.0.min(v), s.1.max(v)));
    let [(x0, x1), (y0, y1), (_, front)] = [right, up, out].map(along);
    let bones: Vec<Mesh> = bundle.blobs.iter().filter(|b| b.tag == tag::MESH).filter_map(|b| Mesh::read(b).ok()).collect();
    Ok(Some(Place { middle: right * (x0 + x1) / 2.0 + up * (y0 + y1) / 2.0 + out * front, out, right, size: Vec2::new(x1 - x0, y1 - y0), bone: bones.get(mesh.number).map_or(1, |m| m.bone), turn: if turn < 0.0 { -1.0 } else { 1.0 } }))
}

/// A plate with round corners. Its middle is at zero, and it is read from the front along `out`.
pub fn slab(size: Vec2, round: f32, out: Vec3, right: Vec3, turn: f32, material: &str) -> Geometry {
    const THICK: f32 = 0.002;
    let up = right.cross(out).normalize_or(Vec3::Y);
    let half = size / 2.0;
    let round = round.clamp(0.0005, half.min_element());
    let corners = [(1.0, 1.0, 0.0), (-1.0, 1.0, 90.0), (-1.0, -1.0, 180.0), (1.0, -1.0, 270.0f32)];
    let edge: Vec<Vec2> = corners.iter().flat_map(|(x, y, from)| (0..=8).map(move |i| {
        let a = (from + i as f32 * 11.25).to_radians();
        Vec2::new(x * (half.x - round) + a.cos() * round, y * (half.y - round) + a.sin() * round)
    })).collect();
    let n = edge.len() as u32;
    let mut g = Geometry { name: "Plate".into(), material: material.into(), uvs: vec![Vec::new()], ..Geometry::default() };
    let at = |p: Vec2, depth: f32| right * p.x + up * p.y + out * depth;
    let mut point = |p: Vec3, normal: Vec3, uv: Vec2| {
        g.positions.push(p);
        g.normals.push(normal);
        g.uvs[0].push(uv);
    };
    // Front, back and the rim between them; only the front shows the whole picture.
    point(at(Vec2::ZERO, 0.0), out, Vec2::splat(0.5));
    edge.iter().for_each(|p| point(at(*p, 0.0), out, *p / size + 0.5));
    point(at(Vec2::ZERO, -THICK), -out, Vec2::splat(0.02));
    edge.iter().for_each(|p| point(at(*p, -THICK), -out, Vec2::splat(0.02)));
    for p in &edge {
        let normal = at(p.normalize_or_zero(), 0.0);
        point(at(*p, 0.0), normal, *p / size * 0.99 + 0.5);
        point(at(*p, -THICK), normal, *p / size * 0.99 + 0.5);
    }
    for i in 0..n {
        let next = (i + 1) % n;
        let (back, rim) = (n + 1, 2 * n + 2);
        for t in [[0, 1 + i, 1 + next], [back, back + 1 + next, back + 1 + i], [rim + 2 * i, rim + 2 * i + 1, rim + 2 * next], [rim + 2 * next, rim + 2 * i + 1, rim + 2 * next + 1]] {
            g.indices.extend(t);
        }
    }
    let [a, b, c] = [0, 1, 2].map(|i| g.positions[g.indices[i] as usize]);
    if (b - a).cross(c - a).dot(out) * turn < 0.0 {
        g.indices.as_chunks_mut::<3>().0.iter_mut().for_each(|t| t.swap(1, 2));
    }
    g.tangents = geometry::tangents(&g.positions, &g.normals, &g.uvs[0], &g.indices);
    g
}

/// Files for a car: its plates with the new picture. `models` are the plates of the car, `car` is its name in the game.
/// A width and height takes the place of the size the plate had.
pub fn dress(models: &[(String, Vec<u8>)], car: &str, picture: &Image, normal: &Image, size: Option<Vec2>, round: f32) -> Result<(Vec<(String, Vec<u8>)>, Vec<String>)> {
    let (mut files, mut notes) = (Vec::new(), Vec::new());
    let (color, bumps) = ("Textures/own_plate_diff.swatchbin", "Textures/own_plate_nrml.swatchbin");
    let path = |file: &str| format!("Game:\\Media\\cars\\{car}\\{}", file.replace('/', "\\"));
    let base = builder::library_material("own_plate", Some(PLASTIC))?;
    let material = decal::with_values(&base, &[(decal::COLOR_ALPHA, path(color)), (decal::NORMAL, path(bumps))], &[], &[])?;
    for (name, data) in models {
        let Some(place) = place(data)? else {
            notes.push(format!("{} is empty in this car, so it stays empty", crate::scene::file_name(name)));
            continue;
        };
        let mut plate = slab(size.unwrap_or(place.size), round, place.out, place.right, place.turn, "own_plate");
        plate.transform(Mat4::from_translation(place.middle));
        let old = OwnedBundle::parse(data)?;
        let skeleton = old.first(tag::SKELETON).map(Skeleton::read).transpose()?;
        let object = Object { material: Some(material.clone()), bone: place.bone, morph_damage: false, ..Object::new(plate) };
        files.push((name.clone(), builder::build(&[object], &Options { skeleton, ..Options::new(Game::Fh6) })?.write()?));
    }
    if files.is_empty() {
        return err("No plate with a shape was found in this car");
    }
    files.push((color.into(), texture_write::swatchbin(&texture_write::encode(picture, 99, true)?, Guid::random())?));
    files.push((bumps.into(), texture_write::swatchbin(&texture_write::encode(normal, 98, true)?, Guid::random())?));
    Ok((files, notes))
}

/// Which plates of the whole game get the picture
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Region {
    Europe,
    America,
    Japan,
}

pub const REGIONS: [(Region, &str); 3] = [(Region::Europe, "Europe and Britain"), (Region::America, "USA and Mexico"), (Region::Japan, "Japan")];

/// What a texture of the shared archive becomes: color, bumps, or empty because it holds single letters
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Becomes {
    Picture,
    Normal,
    Empty,
}

pub fn shared(path: &str, region: Region) -> Option<Becomes> {
    let name = path.rsplit(['/', '\\']).next()?.to_lowercase();
    let starts: &[&str] = match region {
        Region::Europe => &["plate_eu", "plate_uk"],
        Region::America => &["plate_us", "plate_mx"],
        Region::Japan => &["plate_jpn", "plate_jp_"],
    };
    if !name.ends_with(".swatchbin") || !starts.iter().any(|s| name.starts_with(s)) || name.contains("seal") || name.contains("screw") {
        return None;
    }
    if name.contains("atlas") {
        return (name.contains("diff") || name.contains("opac")).then_some(Becomes::Empty);
    }
    if name.contains("nrml") { Some(Becomes::Normal) } else { name.contains("diff").then_some(Becomes::Picture) }
}

/// The new form of a shared texture. It keeps number and format, so the materials of the game find it.
pub fn shared_texture(old: &[u8], becomes: Becomes, picture: &Image, normal: &Image) -> Result<Vec<u8>> {
    let old = Texture::parse(old)?;
    let empty = Image { width: 64, height: 64, rgba: vec![0; 64 * 64 * 4] };
    let new = match becomes {
        Becomes::Picture => picture,
        Becomes::Normal => normal,
        Becomes::Empty => &empty,
    };
    let format = if texture_write::FORMATS.iter().any(|f| f.0 == old.format || f.1 == old.format) { old.format } else if becomes == Becomes::Normal { 98 } else { 99 };
    let guid = old.details.as_ref().and_then(|d| Guid::parse(&d.guid)).unwrap_or_else(Guid::random);
    texture_write::swatchbin(&texture_write::encode(new, format, true)?, guid)
}

/// Settings for the bumps of a picture
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Depth {
    pub strength: f32,
    /// Soft edges: 0 is as sharp as the picture
    pub smooth: f32,
    pub inward: bool,
}

/// Makes a list of heights softer: a mean over squares, three times, looks like a round brush.
pub fn soften(heights: &mut Vec<f32>, width: usize, height: usize, radius: f32) {
    let r = radius.round() as usize;
    if r == 0 || width == 0 || height == 0 {
        return;
    }
    for _ in 0..3 {
        for (count, length, step, next) in [(height, width, 1, width), (width, height, width, 1)] {
            let mut out = vec![0.0; heights.len()];
            for line in 0..count {
                let at = |i: usize| heights[line * next + i.min(length - 1) * step];
                let mut sum: f32 = (0..=r).map(at).sum::<f32>() + at(0) * r as f32;
                for i in 0..length {
                    out[line * next + i * step] = sum / (2 * r + 1) as f32;
                    sum += at(i + r + 1) - at(i.saturating_sub(r));
                }
            }
            *heights = out;
        }
    }
}

/// Bumps from heights. In the white part of a mask the second settings count.
pub fn bumps(heights: &[f32], width: u32, height: u32, depth: Depth, other: Option<(&[f32], Depth)>) -> Image {
    let make = |d: Depth| {
        let mut h: Vec<f32> = heights.iter().map(|v| if d.inward { 1.0 - v } else { *v }).collect();
        let scale = width as f32 / 1000.0;
        soften(&mut h, width as usize, height as usize, d.smooth * scale);
        decal::normal_map(&h, width, height, d.strength * scale.max(0.1))
    };
    let mut out = make(depth);
    if let Some((mask, second)) = other {
        let second = make(second);
        for (i, share) in mask.iter().enumerate().take((width * height) as usize) {
            for c in 0..3 {
                let (a, b) = (f32::from(out.rgba[i * 4 + c]), f32::from(second.rgba[i * 4 + c]));
                out.rgba[i * 4 + c] = (a + (b - a) * share).round() as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> Image {
        Image { width: 64, height: 32, rgba: (0..64 * 32).flat_map(|i| [(i % 64 * 4) as u8, 40, 90, 255]).collect() }
    }

    #[test]
    fn a_plate_takes_the_place_of_the_old_one() {
        for z in [-2.2f32, 2.3] {
            let out = Vec3::new(0.0, 0.05, z.signum()).normalize();
            let right = out.cross(Vec3::Y).normalize();
            let mut old = slab(Vec2::new(0.33, 0.165), 0.01, out, right, 1.0, "plate_base");
            old.transform(Mat4::from_translation(Vec3::new(0.0, 0.4, z)));
            let data = builder::build(&[Object::new(old)], &Options::new(Game::Fh6)).unwrap().write().unwrap();
            let found = place(&data).unwrap().unwrap();
            assert!((found.size - Vec2::new(0.33, 0.165)).length() < 0.002 && found.out.dot(out) > 0.99 && found.middle.distance(Vec3::new(0.0, 0.4, z)) < 0.003, "{found:?}");
            // The right of a reader behind the car is the right of the car; in front it is the other way.
            assert_eq!(found.right.x.signum(), -z.signum());
            let (files, notes) = dress(&[("Scene/Exterior/plate/PlateEU_a.modelbin".into(), data)], "TST_Car_20", &picture(), &picture(), Some(Vec2::new(0.52, 0.11)), 0.006).unwrap();
            assert!(files.len() == 3 && notes.is_empty());
            let new = model::parse(&files[0].1).unwrap();
            let mesh = new.meshes.iter().find(|m| !m.shadow).unwrap();
            assert!((mesh.max.x - mesh.min.x - 0.52).abs() < 0.002);
            // The left edge of the picture is on the left of the reader.
            let left = (0..mesh.positions.len()).filter(|i| mesh.normals[*i].dot(out) > 0.9).min_by(|a, b| mesh.uvs[0][*a].x.total_cmp(&mesh.uvs[0][*b].x)).unwrap();
            assert!(mesh.positions[left].dot(right) < -0.2);
            assert_eq!(new.materials.len(), 1);
            Texture::parse(&files[1].1).unwrap().decode().unwrap();
        }
    }

    #[test]
    fn shared_plates_and_bumps() {
        use Becomes::{Empty, Normal, Picture};
        let of = |n, r| shared(&format!("plates/swatches/{n}.swatchbin"), r);
        assert_eq!(of("plate_eu1_base_diff_82ddf780", Region::Europe), Some(Picture));
        assert_eq!(of("plate_uk_front_nrml_f6ad73ba", Region::Europe), Some(Normal));
        assert_eq!(of("plate_mx1_atlas_opac_98045415", Region::America), Some(Empty));
        assert_eq!(of("plate_eu1_base_mask_5220040e", Region::Europe), None);
        assert_eq!(of("plate_eu1_base_diff_82ddf780", Region::Japan), None);
        let old = texture_write::swatchbin(&texture_write::encode(&picture(), 72, true).unwrap(), Guid::random()).unwrap();
        let new = Texture::parse(&shared_texture(&old, Picture, &picture(), &picture()).unwrap()).unwrap();
        let before = Texture::parse(&old).unwrap();
        assert_eq!((new.format, new.details.unwrap().guid), (before.format, before.details.unwrap().guid));
        assert!(is_plate("Scene/Exterior/plate/PlateJPN_White301_b.modelbin") && !is_plate("PlatelightUS_a.modelbin"));
        // A raised square: its left side leans to the left, and inward it is the other way.
        let heights: Vec<f32> = (0..64 * 64).map(|i| f32::from((16..48).contains(&(i % 64)) && (16..48).contains(&(i / 64)))).collect();
        let d = Depth { strength: 40.0, smooth: 0.0, inward: false };
        let at = |i: &Image| i.rgba[(32 * 64 + 15) * 4];
        let (up, down) = (at(&bumps(&heights, 64, 64, d, None)), at(&bumps(&heights, 64, 64, Depth { inward: true, ..d }, None)));
        assert!(up < 100 && down > 150, "{up} {down}");
        let mut soft = heights.clone();
        soften(&mut soft, 64, 64, 3.0);
        assert!((soft.iter().sum::<f32>() - heights.iter().sum::<f32>()).abs() < 1.0 && soft[32 * 64 + 15] > 0.2);
    }

    /// With a real plate in TORQSMITH_PLATE
    #[test]
    fn a_real_plate() {
        let Ok(path) = std::env::var("TORQSMITH_PLATE") else { return };
        let data = std::fs::read(&path).unwrap();
        let p = place(&data).unwrap().unwrap();
        println!("{p:?}");
        assert!((p.size - Vec2::new(0.33, 0.165)).length() < 0.005 && p.out.z < -0.99 && p.right.x > 0.99);
        let (files, _) = dress(&[("a/PlateJPN_a.modelbin".into(), data.clone())], "X", &picture(), &picture(), None, 0.01).unwrap();
        let (old, new) = (place(&data).unwrap().unwrap(), place(&files[0].1).unwrap().unwrap());
        assert!(old.middle.distance(new.middle) < 0.002 && old.turn == new.turn && old.bone == new.bone, "{old:?} {new:?}");
    }
}
