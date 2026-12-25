//! Logos and engravings: thin patches on the surface of a rim with their own picture.

use super::{Part, fit::STOCK_LIP, is_patch};
use crate::{
    Result,
    bundle::{OwnedBlob, OwnedBundle, tag},
    params::{Parameter, Parameters, Value},
    texture::Image,
};
use glam::{Vec2, Vec3, Vec4};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relief {
    None,
    RaisedEdge,
    Bubbles,
}

/// Picture on the face of a rim. Places are in units of the lip radius, seen from the front.
#[derive(Clone)]
pub struct Decal {
    pub picture: Option<std::sync::Arc<Image>>,
    pub name: String,
    pub center: Vec2,
    pub size: f32,
    pub rotation: f32,
    pub gap_mm: f32,
    /// Slot whose surface carries it; the best one if empty
    pub zone: String,
    pub relief: Relief,
    pub gloss: f32,
    pub light: f32,
}

impl Decal {
    pub fn logo() -> Self {
        let center = Vec2::new(0.0, 0.6);
        let (name, zone) = (String::new(), String::new());
        Self { picture: None, name, center, size: 0.3, rotation: 0.0, gap_mm: 0.25, zone, relief: Relief::None, gloss: 0.5, light: 1.0 }
    }
    pub fn engraving() -> Self {
        Self { center: Vec2::new(0.0, 0.55), size: 0.25, gap_mm: 0.15, relief: Relief::RaisedEdge, ..Self::logo() }
    }
}

type Corner = (Vec3, Vec3, Vec2);

/// Cuts a polygon at one side of the picture.
fn cut(polygon: Vec<Corner>, axis: usize, low: bool) -> Vec<Corner> {
    let inside = |c: &Corner| if low { c.2[axis] } else { 1.0 - c.2[axis] };
    let mut out = Vec::new();
    for (i, a) in polygon.iter().enumerate() {
        let b = &polygon[(i + 1) % polygon.len()];
        let (da, db) = (inside(a), inside(b));
        if da >= 0.0 {
            out.push(*a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            let t = da / (da - db);
            out.push((a.0.lerp(b.0, t), a.1.lerp(b.1, t).normalize_or(a.1), a.2.lerp(b.2, t)));
        }
    }
    out
}

/// The part of the surface under the picture, a little above it. `None` when there is no surface.
pub fn patch(parts: &[Part], decal: &Decal, name: &str) -> Option<Part> {
    let picture = decal.picture.as_ref()?;
    if decal.zone.is_empty() {
        let mut zones: Vec<&str> = parts.iter().map(|p| p.zone.as_str()).filter(|z| !is_patch(z)).collect();
        zones.sort_unstable();
        zones.dedup();
        let each = zones.into_iter().filter_map(|z| patch(parts, &Decal { zone: z.into(), ..decal.clone() }, name));
        return each.max_by_key(|p| p.indices.len());
    }
    let width = decal.size.max(0.02) * 2.0 * STOCK_LIP;
    let height = width * picture.height as f32 / picture.width as f32;
    let turn = Vec2::from_angle(-decal.rotation.to_radians());
    // A real lip has about 23 cm.
    let gap = decal.gap_mm / 1000.0 * STOCK_LIP / 0.23;
    let local = |p: Vec3| {
        // From the front, positive Z lies on the left.
        let from_middle = Vec2::new(-p.z, p.y) - decal.center * STOCK_LIP;
        turn.rotate(from_middle) / Vec2::new(width, height) + 0.5
    };
    let mut out = Part {
        name: name.into(),
        zone: name.into(),
        normals: Some(Vec::new()),
        uvs: Some(Vec::new()),
        exact_uvs: true,
        ..Part::default()
    };
    for part in parts.iter().filter(|p| p.zone == decal.zone) {
        let normals = part.normals.as_ref().filter(|n| n.len() == part.positions.len());
        for t in part.indices.as_chunks::<3>().0 {
            let t = t.map(|i| i as usize);
            let p = t.map(|i| part.positions[i]);
            let Some(mut face) = (p[1] - p[0]).cross(p[2] - p[0]).try_normalize() else { continue };
            let outside = normals.map(|n| t.iter().map(|i| n[*i]).sum::<Vec3>());
            if outside.map_or(face.x > 0.0, |o| face.dot(o) < 0.0) {
                face = -face;
            }
            // Only what looks out from the face
            if face.x > -0.25 {
                continue;
            }
            let mut polygon: Vec<Corner> =
                (0..3).map(|k| (p[k], normals.map_or(face, |n| n[t[k]].normalize_or(face)), local(p[k]))).collect();
            for (axis, low) in [(0, true), (0, false), (1, true), (1, false)] {
                polygon = cut(polygon, axis, low);
            }
            if polygon.len() < 3 {
                continue;
            }
            let first = out.positions.len() as u32;
            for (p, n, uv) in &polygon {
                let n = if n.x > 0.0 { -*n } else { *n };
                out.positions.push(*p + n * gap);
                out.normals.get_or_insert_default().push(n);
                out.uvs.get_or_insert_default().push(*uv);
            }
            out.indices.extend((1..polygon.len() as u32 - 1).flat_map(|k| [first, first + k, first + k + 1]));
        }
    }
    (!out.indices.is_empty()).then_some(out)
}

// ---------------------------------------------------------------- pictures

/// The transparency if there is any, else the brightness.
pub fn heights(picture: &Image) -> Vec<f32> {
    let pixels = picture.rgba.as_chunks::<4>().0;
    let alpha = pixels.iter().any(|p| p[3] < 250);
    let bright = |p: &[u8; 4]| (f32::from(p[0]) * 0.299 + f32::from(p[1]) * 0.587 + f32::from(p[2]) * 0.114) / 255.0;
    pixels.iter().map(|p| if alpha { f32::from(p[3]) / 255.0 } else { bright(p) }).collect()
}

pub fn normal_map(heights: &[f32], width: u32, height: u32, strength: f32) -> Image {
    let (w, h) = (width as usize, height as usize);
    let mut rgba = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let at = |x: usize, y: usize| heights[y.min(h - 1) * w + x.min(w - 1)];
            let across = at(x.saturating_sub(1), y) - at(x + 1, y);
            let down = at(x, y.saturating_sub(1)) - at(x, y + 1);
            let n = Vec3::new(across * strength, down * strength, 1.0).normalize();
            rgba.extend((n * 0.5 + 0.5).to_array().map(|v| (v * 255.0).round() as u8));
            rgba.push(255);
        }
    }
    Image { width, height, rgba }
}

/// Raised edge of a sticker, or bubbles under it.
pub fn relief(picture: &Image, kind: Relief) -> Vec<f32> {
    let (w, h) = (picture.width as i32, picture.height as i32);
    const FAR: f32 = 1e9;
    let mut distance: Vec<f32> = picture.rgba.as_chunks::<4>().0.iter().map(|p| if p[3] > 127 { FAR } else { 0.0 }).collect();
    // Distance to the edge, from the top left and then from the bottom right
    for sign in [1, -1] {
        for k in 0..w * h {
            let i = if sign == 1 { k } else { w * h - 1 - k };
            let (x, y) = (i % w, i / w);
            for (dx, dy, step) in [(-1, 0, 1.0), (0, -1, 1.0), (-1, -1, 1.414), (1, -1, 1.414)] {
                let (nx, ny) = (x + dx * sign, y + dy * sign);
                if (0..w).contains(&nx) && (0..h).contains(&ny) {
                    let near = distance[(ny * w + nx) as usize] + step;
                    distance[i as usize] = distance[i as usize].min(near);
                }
            }
        }
    }
    let edge = (w.min(h) as f32 * 0.03).max(2.0);
    let shape = |d: f32| match kind {
        Relief::RaisedEdge if d < FAR => (d / edge).min(1.0),
        Relief::Bubbles if d < FAR => (d / (edge * 6.0)).min(1.0).sqrt(),
        _ => 0.0,
    };
    distance.into_iter().map(shape).collect()
}

// ---------------------------------------------------------------- materials

pub const NORMAL: u32 = 0xF9E8_078D;
pub const COLOR_ALPHA: u32 = 0x85E9_37A9;
pub const ALPHA: u32 = 0x698C_A64F;
pub const ROUGHNESS_SHIFT: u32 = 0x4E28_2123;
pub const COLOR_TINT: u32 = 0x53A9_46B6;
pub const FLAT_NORMAL: &str = r"Game:\Media\cars\_library\textures\_fmnext\plastic\swatches\smooth_normal_n96555s.swatchbin";

/// Place of a file of the rim in the game.
pub fn game_path(rim: &str, entry: &str) -> String {
    format!("Game:\\Media\\cars\\_library\\scene\\wheels\\{rim}\\{}", entry.replace('/', "\\"))
}

/// A copy of the material with other textures and numbers. Numbers only replace ones that exist.
pub fn with_values(material: &OwnedBlob, textures: &[(u32, String)], floats: &[(u32, f32)], colors: &[(u32, Vec4)]) -> Result<OwnedBlob> {
    let mut material = material.clone();
    let mut inner = OwnedBundle::parse(&material.data)?;
    if inner.first(tag::MATERIAL_PARAMETERS).is_none() {
        inner.blobs.push(Parameters::empty_blob());
    }
    let blob = inner.first_mut(tag::MATERIAL_PARAMETERS).expect("just added");
    let mut parameters = Parameters::read(blob)?;
    let version = parameters.list.iter().find(|p| matches!(p.value, Value::Texture { .. })).map_or((2, 0), |p| p.version);
    for (hash, path) in textures {
        let value = Value::Texture { hash: path_hash(path), path: path.clone() };
        match parameters.list.iter_mut().find(|p| p.hash == *hash) {
            Some(p) => p.value = value,
            None => parameters.list.push(Parameter { version, hash: *hash, value, ..Parameter::default() }),
        }
    }
    for p in &mut parameters.list {
        match &mut p.value {
            Value::Float(v) => *v = floats.iter().find(|f| f.0 == p.hash).map_or(*v, |f| f.1),
            Value::Color(v) => *v = colors.iter().find(|c| c.0 == p.hash).map_or(*v, |c| c.1),
            _ => {}
        }
    }
    parameters.write(blob)?;
    material.data = inner.write()?;
    Ok(material)
}

/// The game finds textures by the CRC of their lower-case path.
pub fn path_hash(path: &str) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(path.to_lowercase().as_bytes());
    crc.sum()
}
