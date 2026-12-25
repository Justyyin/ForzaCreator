//! Turns wheel models into replacements for the stock rims of FH6. Ported from the Wheel Maker of ForzaTech Studio EXT.

pub mod ao;
pub mod build;
pub mod decal;
pub mod fit;
pub mod library;

use crate::{Result, geometry::Geometry, model::Model};
use fit::{Fit, STOCK_LIP};
use glam::{Mat4, Vec2, Vec3};

pub const RIM: &str = "rim";
pub const RIM2: &str = "rim2";
pub const RIM3: &str = "rim3";
pub const INNER: &str = "inner_rim";
pub const LIP: &str = "lip";
pub const LUG: &str = "lug";
pub const VALVE_STEM: &str = "valve_stem";
pub const VALVE_CAP: &str = "valve_cap";
pub const DETAIL: &str = "detail";
pub const DETAIL2: &str = "detail2";
pub const HUB: &str = "hub";
pub const CENTER_CAP: &str = "center_cap";
pub const BADGE2: &str = "wheel_badge2";
pub const BADGE3: &str = "wheel_badge3";
/// Patches for pictures; the user does not assign these.
pub const LOGO: &str = "logo";
pub const ENGRAVING: &str = "engraving";

/// Material slots of the game with their names. The first five take the player's paint.
pub const ZONES: [(&str, &str); 14] = [
    (RIM, "Rim face"),
    (RIM2, "Rim face 2"),
    (RIM3, "Rim face 3"),
    (INNER, "Inner barrel"),
    (LIP, "Lip"),
    (LUG, "Lug nuts"),
    (VALVE_STEM, "Valve stem"),
    (VALVE_CAP, "Valve cap"),
    (DETAIL, "Detail"),
    (DETAIL2, "Detail 2"),
    (HUB, "Hub"),
    (CENTER_CAP, "Center cap"),
    (BADGE2, "Badge 2"),
    (BADGE3, "Badge 3"),
];
pub const PAINTABLE: usize = 5;

pub fn is_paintable(zone: &str) -> bool {
    ZONES[..PAINTABLE].iter().any(|z| z.0 == zone)
}
pub fn is_patch(zone: &str) -> bool {
    zone == LOGO || zone == ENGRAVING
}

const KEYWORDS: [(&str, &[&str]); 11] = [
    (VALVE_CAP, &["valvecap", "valve_cap", "stemcap"]),
    (VALVE_STEM, &["valve", "stem", "tpms"]),
    (LUG, &["lug", "bolt", "nut", "screw", "rivet", "stud", "fastener"]),
    (CENTER_CAP, &["center", "centre", "cap", "badge", "emblem", "logo"]),
    (HUB, &["hub", "bore"]),
    (INNER, &["inner", "barrel", "back", "inside", "dish"]),
    (LIP, &["lip", "flange", "outer", "ring", "rimlip"]),
    (DETAIL, &["detail", "accent", "trim", "plate", "insert", "decal", "label"]),
    (RIM3, &["rim3", "spoke3", "third"]),
    (RIM2, &["rim2", "spoke2", "second"]),
    (RIM, &["rim", "face", "spoke", "disc", "disk", "wheel", "star", "body"]),
];

/// The slot that fits the name of a part or of its material.
pub fn guess_zone(names: [&str; 2]) -> &'static str {
    for name in names.map(str::to_lowercase) {
        if let Some(zone) = ZONES.iter().find(|z| z.0 == name) {
            return zone.0;
        }
        if let Some(found) = KEYWORDS.iter().find(|(_, words)| words.iter().any(|w| name.contains(w))) {
            return found.0;
        }
    }
    RIM
}

/// One object of a rim and the slot it belongs to.
#[derive(Debug, Clone, Default)]
pub struct Part {
    pub name: String,
    pub zone: String,
    pub positions: Vec<Vec3>,
    pub normals: Option<Vec<Vec3>>,
    /// V points up
    pub uvs: Option<Vec<Vec2>>,
    pub indices: Vec<u32>,
    /// The texture coordinates are meant exactly, as on a logo.
    pub exact_uvs: bool,
}

/// Parts of an imported model.
pub fn from_model(objects: Vec<Geometry>) -> Vec<Part> {
    let parts = objects.into_iter().filter(|g| g.indices.len() >= 3).map(|g| {
        let count = g.positions.len();
        Part {
            zone: guess_zone([&g.name, &g.material]).into(),
            name: g.name,
            normals: Some(g.normals).filter(|n| n.len() == count && n.iter().any(|n| n.length_squared() > 1e-8)),
            uvs: g.uvs.into_iter().next().filter(|uv| uv.len() == count),
            positions: g.positions,
            indices: g.indices,
            exact_uvs: false,
        }
    });
    parts.collect()
}

/// Positions as stored, without the bone.
pub(crate) fn stored_positions(model: &Model, mesh: &crate::model::Mesh) -> Vec<Vec3> {
    let bone = model.bones.iter().find(|b| b.name == mesh.bone_name).map_or(Mat4::IDENTITY, |b| b.world.inverse());
    mesh.positions.iter().map(|p| bone.transform_point3(*p)).collect()
}

/// Parts of a rim of the game, for changing it.
pub fn from_stock(model: &Model) -> Vec<Part> {
    let wanted = model.meshes.iter().filter(|m| m.in_lod(0) && !m.shadow && !m.name.to_lowercase().starts_with("blur"));
    let parts = wanted.map(|m| Part {
        name: m.material_name.clone(),
        zone: guess_zone([&m.material_name, &m.name]).into(),
        positions: stored_positions(model, m),
        normals: Some(m.normals.clone()),
        uvs: m.uvs.first().map(|uv| uv.iter().map(|p| Vec2::new(p.x, 1.0 - p.y)).collect()),
        indices: m.indices.clone(),
        exact_uvs: false,
    });
    parts.collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Info,
    Warning,
    Error,
}

pub const MAX_VERTICES: usize = 1_000_000;

/// Hints about a model before it is converted.
pub fn advice(source: &[Part], fit: &Fit, vertices: usize, has_target: bool) -> Vec<(Level, String)> {
    use Level::{Error, Info, Warning};
    let mut list = Vec::new();
    let mut add = |on: bool, level, text: String| {
        if on {
            list.push((level, text));
        }
    };
    add(!has_target, Warning, "Pick the stock rim this wheel replaces. The converted rim is written under that name, on its materials and skeleton.".into());
    let over = vertices > MAX_VERTICES;
    add(over, Error, format!("{vertices} vertices is over the limit of {MAX_VERTICES}. Reduce the model (for example with a decimate modifier) and load it again."));
    add(!over && vertices > 300_000, Warning, format!("{vertices} vertices is heavy. Every wheel of every car in view draws this rim, so frame rates drop in busy scenes."));
    add(fit.max_radius > STOCK_LIP * 1.02, Info, "Some parts (bolts, faces) stick out past the lip. They are kept, and the wheel is stored with extra room around the lip.".into());
    add(fit.width_to_diameter < 0.12, Warning, "The wheel is very flat for its diameter. Check that the model is only the rim, and that the spin axis in the preview is the one you expect.".into());
    add(fit.width_to_diameter > 1.1, Warning, "The wheel is very deep for its diameter. If the model includes a tire or part of the car, remove it, or set the axis by hand.".into());
    add(fit.guessed, Info, "The spin axis and the face side were found automatically. Look at the preview; if the face looks inward, use Flip face.".into());
    let normals = source.iter().filter(|p| p.normals.is_none()).count();
    add(normals > 0, Info, format!("{normals} part(s) have no normals; smooth normals are calculated."));
    let uvs = source.iter().filter(|p| p.uvs.is_none()).count();
    add(uvs > 0, Info, format!("{uvs} part(s) have no UV map; the stock projection along the axis is used, which suits paint and engraving."));
    add(!source.iter().any(|p| is_paintable(&p.zone)), Warning, "No part is in a paintable zone, so the player cannot repaint this rim in the game.".into());
    add(source.len() == 1, Info, "The model is one single mesh. Turn on Auto-split, or separate the parts in your 3D tool, to give lugs, the center cap and the lip their own finish.".into());
    list
}

/// Reads OBJ, FBX or GLB.
pub fn load(path: &std::path::Path) -> Result<Vec<Part>> {
    let parts = from_model(crate::import::load(path)?);
    if parts.is_empty() { crate::err("The file has no triangles") } else { Ok(parts) }
}

/// Picture of the face, `size` x `size` pixels, RGBA. The front of a normalized rim lies at X = 0.
pub fn preview(parts: &[Part], size: u32) -> Vec<u8> {
    let n = size as usize;
    let (mut depth, mut picture) = (vec![f32::INFINITY; n * n], vec![0u8; n * n * 4]);
    let radius = parts.iter().flat_map(|p| &p.positions).map(|p| p.y.hypot(p.z)).fold(STOCK_LIP, f32::max) * 1.06;
    // A little from the side, so the depth can be seen
    let (sin, cos) = 0.42f32.sin_cos();
    let turn = |p: Vec3| Vec3::new(p.x * cos + p.z * sin, p.y, p.z * cos - p.x * sin);
    let light = Vec3::new(-0.75, 0.55, 0.36).normalize();
    for part in parts {
        let shade = if is_paintable(&part.zone) { 0.86 } else { 0.62 };
        let smooth = part.normals.as_ref().filter(|n| n.len() == part.positions.len());
        for t in part.indices.as_chunks::<3>().0 {
            let t = t.map(|i| i as usize);
            if t.iter().any(|i| *i >= part.positions.len()) {
                continue;
            }
            // Width runs from 0 to 1; a real wheel is about 0.6 times as wide as its lip radius times two.
            let p = t.map(|i| turn(part.positions[i] * Vec3::new(STOCK_LIP * 1.1, 1.0, 1.0)));
            let flat = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
            let at = p.map(|p| Vec2::new(0.5 - p.z / (2.0 * radius), 0.5 - p.y / (2.0 * radius)) * size as f32);
            let area = (at[1] - at[0]).perp_dot(at[2] - at[0]);
            if area.abs() < 1e-9 {
                continue;
            }
            let low = at[0].min(at[1]).min(at[2]).floor().max(Vec2::ZERO);
            let high = at[0].max(at[1]).max(at[2]).ceil().min(Vec2::splat(size as f32 - 1.0));
            for y in low.y as usize..=high.y.max(0.0) as usize {
                for x in low.x as usize..=high.x.max(0.0) as usize {
                    let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = (at[1] - q).perp_dot(at[2] - q) / area;
                    let w1 = (at[2] - q).perp_dot(at[0] - q) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 || x >= n || y >= n {
                        continue;
                    }
                    let z = p[0].x * w0 + p[1].x * w1 + p[2].x * w2;
                    let i = y * n + x;
                    if z >= depth[i] {
                        continue;
                    }
                    depth[i] = z;
                    let normal = smooth.map_or(flat, |s| turn(s[t[0]] * w0 + s[t[1]] * w1 + s[t[2]] * w2).normalize_or(flat));
                    let normal = if normal.x > 0.0 { -normal } else { normal };
                    let lit = 0.2 + 0.72 * normal.dot(light).max(0.0) + 0.5 * normal.dot(light).max(0.0).powi(24);
                    let v = (shade * lit * 255.0).clamp(0.0, 255.0) as u8;
                    picture[i * 4..i * 4 + 4].copy_from_slice(&[v, v, v, 255]);
                }
            }
        }
    }
    picture
}
