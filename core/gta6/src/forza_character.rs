//! Own people for Forza Horizon 6: a humanoid model (glTF, OBJ, a garment of Forza or FiveM) in the place of an outfit or
//! of a driver of the game.
//!
//! 1. The bones of the source are told by their names, and every vertex goes with them to where the game's skeleton has
//!    that bone at rest. A model without bones gets a simple set of them by its shape.
//! 2. Each vertex follows up to four bones of the game.
//! 3. The mesh takes the place of all meshes in a file of the game. Skeleton, vertex layout, visibility groups and every
//!    field whose meaning is not known stay those of that file.
//!
//! Axes: a [`Figure`] has glTF's (y up, looks to +z, its left is +x). Forza's people look to -z, their left is +x too.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, bail, ensure};
use torqsmith_formats::builder::{box_meta, half, id_meta};
use torqsmith_formats::bundle::{OwnedBlob, OwnedBundle, tag};
use torqsmith_formats::codec::Guid;
use torqsmith_formats::glam::{Mat3, Mat4, Quat, Vec2, Vec3, Vec4};
use torqsmith_formats::mesh::{Bone as NativeBone, Buffer, Mesh, ModelInfo, Skeleton};
use torqsmith_formats::params::{Parameters, Value};
use torqsmith_formats::texture::Image;
use torqsmith_formats::{rim::decal, texture_write, zip_write};

use crate::garment::{Joint, finger, joint};
use crate::garment_source;

// ---------------------------------------------------------------- the source

/// All triangles of one look
#[derive(Clone)]
pub struct Group {
    pub name: String,
    pub pos: Vec<Vec3>,
    pub nrm: Vec<Vec3>,
    /// V points down, as in glTF
    pub uv: Vec<Vec2>,
    pub idx: Vec<u32>,
    pub skin: Vec<Vec<(u16, f32)>>,
    pub picture: Arc<Image>,
}

#[derive(Clone)]
pub struct Bone {
    pub name: String,
    pub parent: Option<usize>,
    pub at: Vec3,
}

/// A model that was read, with its bones
#[derive(Clone)]
pub struct Figure {
    pub groups: Vec<Group>,
    pub bones: Vec<Bone>,
    pub notes: Vec<String>,
    /// It had no bones, and those here are guessed
    pub guessed: bool,
}

impl Figure {
    pub fn triangles(&self) -> usize {
        self.groups.iter().map(|g| g.idx.len() / 3).sum()
    }
}

fn linear(v: u8) -> f32 {
    let v = v as f32 / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}
fn srgb(v: f32) -> u8 {
    let v = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (v * 255.0).round().clamp(0.0, 255.0) as u8
}

/// The picture of a part under its color, in a size textures of the game have.
fn paint(picture: Option<&garment_source::Picture>, color: [u8; 3]) -> Image {
    let Some(p) = picture.map(|p| p.largest()) else {
        return Image { width: 8, height: 8, rgba: [color[0], color[1], color[2], 255].repeat(64) };
    };
    let tables: [[u8; 256]; 3] = std::array::from_fn(|k| std::array::from_fn(|v| if color[k] == 255 { v as u8 } else { srgb(linear(v as u8) * linear(color[k])) }));
    let rgba: Vec<u8> = p.rgb.iter().flat_map(|c| [tables[0][c[0] as usize], tables[1][c[1] as usize], tables[2][c[2] as usize], 255]).collect();
    let (w, h) = (p.w as u32, p.h as u32);
    let size = |v: u32| v.next_power_of_two().clamp(8, 2048);
    let (nw, nh) = (size(w), size(h));
    if (nw, nh) == (w, h) {
        return Image { width: w, height: h, rgba };
    }
    let from = image::RgbaImage::from_raw(w, h, rgba).expect("as many pixels as said");
    Image { width: nw, height: nh, rgba: image::imageops::resize(&from, nw, nh, image::imageops::FilterType::Triangle).into_raw() }
}

/// Reads a model. `turn` quarter turns bring its face to +z, if it does not look there.
pub fn read(path: &Path, turn: u32) -> Result<Figure> {
    let s = garment_source::read(path)?;
    let q = Quat::from_rotation_y(turn as f32 * std::f32::consts::FRAC_PI_2);
    let v3 = |v: [f32; 3]| q * Vec3::from(v);
    let mut notes = Vec::new();
    let mut bones: Vec<Bone> = s.bones.iter().map(|b| Bone { name: b.name.clone(), parent: b.parent, at: v3(b.at) }).collect();
    let rigged = s.parts.iter().filter(|p| !p.behind).any(|p| !p.skin.is_empty()) && !bones.is_empty();
    if !rigged {
        bones.clear();
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut made: HashMap<(String, usize, [u8; 3]), usize> = HashMap::new();
    for p in s.parts.iter().filter(|p| !p.behind && !p.pos.is_empty()) {
        ensure!(p.pos.iter().flatten().all(|v| v.is_finite()), "the mesh {} has places that are no numbers", p.name);
        let key = (p.material.clone(), p.picture.as_ref().map_or(0, |r| std::rc::Rc::as_ptr(r) as usize), p.colour);
        let g = *made.entry(key).or_insert_with(|| {
            let name = if p.material.is_empty() { &p.name } else { &p.material };
            groups.push(Group { name: name.clone(), pos: Vec::new(), nrm: Vec::new(), uv: Vec::new(), idx: Vec::new(), skin: Vec::new(), picture: Arc::new(paint(p.picture.as_deref(), p.colour)) });
            groups.len() - 1
        });
        let g = &mut groups[g];
        let first = g.pos.len() as u32;
        g.pos.extend(p.pos.iter().map(|v| v3(*v)));
        g.nrm.extend(p.nrm.iter().map(|v| v3(*v).normalize_or(Vec3::Y)));
        let plain = p.uv.len() != p.pos.len();
        g.uv.extend((0..p.pos.len()).map(|i| if plain { Vec2::ZERO } else { Vec2::from(p.uv[i]) }));
        g.idx.extend(p.idx.iter().map(|i| i + first));
        if rigged && p.skin.is_empty() {
            // a hat, a weapon, glasses: it goes with the bone that is nearest
            let middle = p.pos.iter().map(|v| v3(*v)).sum::<Vec3>() / p.pos.len() as f32;
            let known = |b: &Bone| joint(&b.name).is_some();
            let near = (0..bones.len()).filter(|&i| known(&bones[i])).min_by(|&a, &b| bones[a].at.distance(middle).total_cmp(&bones[b].at.distance(middle))).unwrap_or(0);
            notes.push(format!("{} hung on no bone. It goes with {} now.", p.name, bones[near].name));
            g.skin.extend(vec![vec![(near as u16, 1.0)]; p.pos.len()]);
        } else if rigged {
            g.skin.extend(p.skin.iter().cloned());
        }
    }
    ensure!(!groups.is_empty(), "there is no mesh in this model");
    let mut out = Figure { groups, bones, notes, guessed: !rigged };
    if !rigged {
        guess_bones(&mut out)?;
    }
    Ok(out)
}

/// Bones for a model without any, by the shares a body has. It has to stand with its arms away from the body.
fn guess_bones(f: &mut Figure) -> Result<()> {
    let all: Vec<Vec3> = f.groups.iter().flat_map(|g| g.pos.iter().copied()).collect();
    let (lo, hi) = all.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
    let h = hi.y - lo.y;
    ensure!(h > 1e-4 && h > (hi.z - lo.z) && h * 1.6 > (hi.x - lo.x), "this does not look like a standing person. Bones could not be guessed: give the model a skeleton first");
    let mut depth: Vec<f32> = all.iter().filter(|p| p.y > lo.y + 0.5 * h && p.y < lo.y + 0.8 * h).map(|p| p.z).collect();
    depth.sort_by(f32::total_cmp);
    let middle = Vec3::new((lo.x + hi.x) / 2.0, lo.y, depth.get(depth.len() / 2).copied().unwrap_or((lo.z + hi.z) / 2.0));
    let at = |x: f32, y: f32, z: f32| middle + Vec3::new(x, y, z) * h;
    let mut bones: Vec<Bone> = Vec::new();
    // how thick the body is round a bone, and where the bone ends
    let mut ends: Vec<(Vec3, f32)> = Vec::new();
    let mut add = |name: String, from: Vec3, to: Vec3, thick: f32, parent: Option<usize>| {
        bones.push(Bone { name, parent, at: from });
        ends.push((to, thick * h));
        bones.len() - 1
    };
    let hips = add("Hips".into(), at(0.0, 0.51, 0.0), at(0.0, 0.58, 0.0), 0.09, None);
    let spine = add("Spine".into(), at(0.0, 0.58, 0.0), at(0.0, 0.66, 0.0), 0.085, Some(hips));
    let spine = add("Spine1".into(), at(0.0, 0.66, 0.0), at(0.0, 0.75, 0.0), 0.085, Some(spine));
    let chest = add("Spine2".into(), at(0.0, 0.75, 0.0), at(0.0, 0.815, 0.0), 0.08, Some(spine));
    let neck = add("Neck".into(), at(0.0, 0.815, 0.0), at(0.0, 0.87, 0.0), 0.03, Some(chest));
    add("Head".into(), at(0.0, 0.87, 0.0), at(0.0, 0.97, 0.0), 0.06, Some(neck));
    for (sign, side) in [(1.0f32, "Left"), (-1.0, "Right")] {
        let far = all.iter().map(|p| (p.x - middle.x) * sign).fold(f32::MIN, f32::max);
        ensure!(far > 0.17 * h, "the arms lie at the body. Bones can only be guessed when the arms are stretched out");
        let tips: Vec<Vec3> = all.iter().copied().filter(|p| (p.x - middle.x) * sign > far - 0.02 * h).collect();
        let tip = tips.iter().sum::<Vec3>() / tips.len() as f32;
        let arm = at(sign * 0.11, 0.765, 0.0);
        let along = |t: f32| arm.lerp(tip, t);
        let s = add(format!("{side}Shoulder"), at(sign * 0.03, 0.77, 0.0), arm, 0.03, Some(chest));
        let a = add(format!("{side}Arm"), arm, along(0.42), 0.03, Some(s));
        let a = add(format!("{side}ForeArm"), along(0.42), along(0.77), 0.025, Some(a));
        add(format!("{side}Hand"), along(0.77), tip, 0.02, Some(a));
        let t = add(format!("{side}UpLeg"), at(sign * 0.05, 0.5, 0.0), at(sign * 0.055, 0.28, 0.0), 0.045, Some(hips));
        let t = add(format!("{side}Leg"), at(sign * 0.055, 0.28, 0.0), at(sign * 0.06, 0.055, 0.0), 0.035, Some(t));
        let t = add(format!("{side}Foot"), at(sign * 0.06, 0.055, 0.0), at(sign * 0.06, 0.025, 0.06), 0.02, Some(t));
        add(format!("{side}ToeBase"), at(sign * 0.06, 0.025, 0.06), at(sign * 0.06, 0.02, 0.09), 0.02, Some(t));
    }
    for g in &mut f.groups {
        g.skin = g.pos.iter().map(|p| {
            let x = p.x - middle.x;
            let mut near: Vec<(u16, f32)> = bones.iter().zip(&ends).enumerate().filter(|(_, (b, _))| match b.name.as_bytes()[0] {
                b'L' => x > -0.01 * h,
                b'R' => x < 0.01 * h,
                _ => true,
            }).map(|(i, (b, (end, thick)))| {
                let way = *end - b.at;
                let t = ((*p - b.at).dot(way) / way.length_squared().max(1e-12)).clamp(0.0, 1.0);
                (i as u16, (p.distance(b.at + way * t) - thick).max(0.0))
            }).collect();
            near.sort_by(|a, b| a.1.total_cmp(&b.1));
            near.truncate(4);
            let least = near[0].1;
            near.iter_mut().for_each(|n| n.1 = (-(n.1 - least) / (0.02 * h)).exp());
            near
        }).collect();
    }
    f.bones = bones;
    f.notes.push("This model has no bones. Simple ones were made by its shape; the hands stay stiff. Look at all poses before you use it.".into());
    Ok(())
}

// ---------------------------------------------------------------- bones

/// What a body needs
pub const NEEDED: [&str; 14] = ["Hips", "Head", "LeftArm", "LeftForeArm", "LeftHand", "RightArm", "RightForeArm", "RightHand", "LeftUpLeg", "LeftLeg", "LeftFoot", "RightUpLeg", "RightLeg", "RightFoot"];

/// For every bone of the source the bone of the game that its name says
pub fn told(bones: &[Bone], native: &HashSet<&str>, own: &BTreeMap<String, String>) -> Vec<Option<String>> {
    let depth = |mut i: usize| {
        let mut n = 0;
        while let (Some(p), true) = (bones[i].parent, n < 999) {
            (i, n) = (p, n + 1);
        }
        n
    };
    let short = |b: &Bone| b.name.rsplit([':', '|']).next().unwrap_or("").to_owned();
    let mut rows: HashMap<Joint, Vec<(usize, usize)>> = HashMap::new();
    let mut out: Vec<Option<String>> = bones.iter().enumerate().map(|(i, b)| {
        if let Some(o) = own.iter().find(|o| *o.1 == b.name) {
            return Some(o.0.clone());
        }
        if native.contains(short(b).as_str()) {
            return Some(short(b));
        }
        if let Some(f) = finger(&b.name) {
            // SKEL_L_Finger12: the side, which finger, which joint
            let d = f.as_bytes();
            let side = if d[5] == b'L' { "Left" } else { "Right" };
            let (which, at) = ((d[d.len() - 2] - b'0') as usize, d[d.len() - 1] - b'0');
            let name = ["Thumb", "Index", "Middle", "Ring", "Pinky"].get(which)?;
            return Some(match (which, at) { (0, n) => format!("{side}{name}{}", n + 1), (_, 0) => format!("{side}{name}Meta"), (_, n) => format!("{side}{name}{n}") });
        }
        let (j, side) = joint(&b.name)?;
        let side = ["", "Left", "Right"][side];
        Some(match j {
            Joint::Spine | Joint::Neck => {
                rows.entry(j).or_default().push((depth(i), i));
                return None;
            }
            Joint::Hips => "Hips".into(),
            Joint::Head => "Head".into(),
            Joint::Clavicle => format!("{side}Shoulder"),
            Joint::Arm => format!("{side}Arm"),
            Joint::Forearm => format!("{side}ForeArm"),
            Joint::Hand => format!("{side}Hand"),
            Joint::Thigh => format!("{side}UpLeg"),
            Joint::Calf => format!("{side}Leg"),
            Joint::Foot => format!("{side}Foot"),
            Joint::Toe => format!("{side}ToeBase"),
        })
    }).collect();
    for (j, mut row) in rows {
        row.sort_unstable();
        let names: &[&str] = if j == Joint::Spine { &["Spine", "Spine1", "Spine2"] } else { &["Neck", "Neck1"] };
        let n = row.len();
        for (k, (_, i)) in row.into_iter().enumerate() {
            let at = if j == Joint::Spine { k * 3 / n.max(3) } else { k.min(1) };
            out[i] = Some(names[at].into());
        }
    }
    out.into_iter().map(|n| n.filter(|n| native.contains(n.as_str()))).collect()
}

/// Bones of a body that were not found, so the user can name them
pub fn missing(told: &[Option<String>]) -> Vec<&'static str> {
    NEEDED.into_iter().filter(|n| !told.iter().flatten().any(|t| t == n)).collect()
}

/// Where the bones of a skeleton are at rest
pub fn rest(s: &Skeleton) -> Vec<Mat4> {
    let mut out: Vec<Mat4> = Vec::with_capacity(s.bones.len());
    for b in &s.bones {
        let parent = usize::try_from(b.parent).ok().and_then(|p| out.get(p).copied());
        out.push(parent.unwrap_or(Mat4::IDENTITY) * b.matrix);
    }
    out
}

/// A skeleton with the names and about the measures of the game's, for looking at a model when no game is there.
pub fn plain_skeleton() -> Skeleton {
    let mut s = Skeleton { bones: Vec::new(), trailing: vec![0; 4] };
    let mut places: Vec<Vec3> = Vec::new();
    let mut add = |name: String, parent: i16, at: Vec3| {
        let from = usize::try_from(parent).map_or(Vec3::ZERO, |p| places[p]);
        s.bones.push(NativeBone { name, parent, matrix: Mat4::from_translation(at - from), ..NativeBone::default() });
        places.push(at);
        places.len() as i16 - 1
    };
    let v = Vec3::new;
    let root = add("Root".into(), -1, Vec3::ZERO);
    let hips = add("Hips".into(), root, v(0.0, 0.94, 0.0));
    let a = add("Spine".into(), hips, v(0.0, 1.05, 0.0));
    let a = add("Spine1".into(), a, v(0.0, 1.19, 0.0));
    let chest = add("Spine2".into(), a, v(0.0, 1.33, 0.0));
    let a = add("Neck".into(), chest, v(0.0, 1.47, 0.0));
    add("Head".into(), a, v(0.0, 1.57, 0.0));
    for (k, side) in [(1.0, "Left"), (-1.0, "Right")] {
        let a = add(format!("{side}Shoulder"), chest, v(0.04 * k, 1.42, 0.0));
        let a = add(format!("{side}Arm"), a, v(0.17 * k, 1.42, 0.0));
        let a = add(format!("{side}ForeArm"), a, v(0.45 * k, 1.42, 0.0));
        let hand = add(format!("{side}Hand"), a, v(0.7 * k, 1.42, 0.0));
        for (i, name) in ["Index", "Middle", "Ring", "Pinky"].iter().enumerate() {
            let z = -0.03 + 0.02 * i as f32;
            (1..4).fold(hand, |a, n| add(format!("{side}{name}{n}"), a, v((0.76 + 0.03 * n as f32) * k, 1.42, z)));
        }
        (1..4).fold(hand, |a, n| add(format!("{side}Thumb{n}"), a, v((0.7 + 0.03 * n as f32) * k, 1.41, -0.03 - 0.015 * n as f32)));
        let a = add(format!("{side}UpLeg"), hips, v(0.09 * k, 0.9, 0.0));
        let a = add(format!("{side}Leg"), a, v(0.1 * k, 0.5, 0.0));
        let a = add(format!("{side}Foot"), a, v(0.1 * k, 0.09, 0.0));
        add(format!("{side}ToeBase"), a, v(0.1 * k, 0.03, -0.13));
    }
    s
}

/// A figure on a skeleton of the game, in its axes
#[derive(Clone)]
pub struct Fitted {
    pub groups: Vec<Group>,
    /// How much larger it became
    pub scale: f32,
}

/// Which bone comes after one, for the direction it points to
fn after(name: &str) -> Vec<String> {
    let side = ["Left", "Right"].into_iter().find(|s| name.starts_with(s)).unwrap_or("");
    let own = &name[side.len()..];
    let next: &[&str] = match own {
        "Hips" => &["Spine", "Spine1", "Spine2", "Neck", "Head"],
        "Spine" => &["Spine1", "Spine2", "Neck", "Head"],
        "Spine1" => &["Spine2", "Neck", "Head"],
        "Spine2" => &["Neck", "Head"],
        "Neck" => &["Neck1", "Head"],
        "Neck1" => &["Head"],
        "Shoulder" => &["Arm"],
        "Arm" => &["ForeArm"],
        "ForeArm" => &["Hand"],
        "Hand" => &["Middle1", "Index1"],
        "UpLeg" => &["Leg"],
        "Leg" => &["Foot"],
        "Foot" => &["ToeBase"],
        _ => {
            let (finger, n) = own.split_at(own.len().saturating_sub(1));
            return match n { "1" => vec![format!("{side}{finger}2")], "2" => vec![format!("{side}{finger}3")], _ => Vec::new() };
        }
    };
    next.iter().map(|n| format!("{side}{n}")).collect()
}

/// Puts a figure on the skeleton of the game. `own` are bones the user named: the game's, then the model's.
pub fn fit(f: &Figure, skeleton: &Skeleton, own: &BTreeMap<String, String>) -> Result<Fitted> {
    let native: HashMap<&str, usize> = skeleton.bones.iter().enumerate().map(|(i, b)| (b.name.as_str(), i)).collect();
    let told = told(&f.bones, &native.keys().copied().collect(), own);
    let lost = missing(&told);
    ensure!(lost.is_empty(), "these bones were not found in the model: {}", lost.join(", "));
    let place: Vec<Vec3> = rest(skeleton).iter().map(|m| m.w_axis.truncate()).collect();
    // the first bone of each name carries everything that hangs on it
    let mut first: HashMap<&str, usize> = HashMap::new();
    let mut order: Vec<usize> = (0..f.bones.len()).collect();
    let depth = |mut i: usize| { let mut n = 0; while let (Some(p), true) = (f.bones[i].parent, n < 999) { (i, n) = (p, n + 1); } n };
    order.sort_by_key(|&i| depth(i));
    for &i in &order {
        if let Some(t) = &told[i] {
            first.entry(t).or_insert(i);
        }
    }
    let anchor: Vec<usize> = (0..f.bones.len()).map(|i| {
        let (mut at, mut n) = (Some(i), 0);
        while let (Some(b), true) = (at, n < 999) {
            if let Some(t) = &told[b] {
                return first[t.as_str()];
            }
            (at, n) = (f.bones[b].parent, n + 1);
        }
        first["Hips"]
    }).collect();
    let bone = |name: &str| f.bones[first[name]].at;

    // the axes of the body in the model, whatever way it was made
    let up = (bone("Head") - bone("Hips")).try_normalize().context("head and hips are at the same place")?;
    let left = bone("LeftUpLeg") - bone("RightUpLeg");
    let left = (left - up * up.dot(left)).try_normalize().context("left and right leg are at the same place")?;
    let front = left.cross(up);
    let turn = |v: Vec3| Vec3::new(v.dot(left), v.dot(up), -v.dot(front));
    let there = |name: &str| place[native[name]];
    ensure!(there("LeftUpLeg").x > there("RightUpLeg").x && there("Head").y > there("Hips").y, "the skeleton of this file has other axes than expected");
    let at: Vec<Vec3> = f.bones.iter().map(|b| turn(b.at)).collect();
    let scale = (there("Head").y - there("Hips").y) / (at[first["Head"]].y - at[first["Hips"]].y);
    ensure!(scale.is_finite() && scale > 0.0, "the size of the body could not be measured");

    // how each bone turns and stretches what hangs on it
    let mut way: HashMap<usize, Mat3> = HashMap::new();
    for &i in &order {
        let Some(name) = told[i].as_deref().filter(|n| first[n] == i) else { continue };
        let next = after(name).into_iter().find(|n| first.contains_key(n.as_str()));
        let m = next.and_then(|n| {
            let (a, b) = (at[first[n.as_str()]] - at[i], there(&n) - there(name));
            let (da, db) = (a.try_normalize()?, b.try_normalize()?);
            let longer = b.length() / a.length() - scale;
            let stretch = Mat3::from_diagonal(Vec3::splat(scale)) + Mat3::from_cols(da * da.x, da * da.y, da * da.z) * longer;
            Some(Mat3::from_quat(Quat::from_rotation_arc(da, db)) * stretch)
        });
        // without a next one it goes on as the bone before it
        let before = || {
            let ends = name.ends_with("ToeBase") || name.ends_with("Hand") || name.ends_with('3');
            let p = f.bones[i].parent.map(|p| anchor[p]).filter(|_| ends)?;
            let q = Quat::from_mat3(&Mat3::from_cols(way.get(&p)?.x_axis.normalize(), way[&p].y_axis.normalize(), way[&p].z_axis.normalize()));
            q.is_finite().then(|| Mat3::from_quat(q.normalize()) * Mat3::from_diagonal(Vec3::splat(scale)))
        };
        let m = m.or_else(before).unwrap_or(Mat3::from_diagonal(Vec3::splat(scale)));
        way.insert(i, m);
    }
    let normals: HashMap<usize, Mat3> = way.iter().map(|(k, m)| (*k, m.inverse().transpose())).collect();
    let to = |a: usize| native[told[a].as_deref().expect("an anchor has a name")];

    let mut groups = Vec::new();
    for g in &f.groups {
        let mut out = Group { pos: Vec::new(), nrm: Vec::new(), skin: Vec::new(), ..g.clone() };
        for (v, hangs) in g.skin.iter().enumerate() {
            let (p, n) = (turn(g.pos[v]), turn(g.nrm[v]));
            let mut shares: BTreeMap<usize, f32> = BTreeMap::new();
            for (b, w) in hangs {
                ensure!((*b as usize) < anchor.len() && w.is_finite() && *w >= 0.0, "the weights of {} are damaged", g.name);
                *shares.entry(anchor[*b as usize]).or_default() += w;
            }
            let mut shares: Vec<(usize, f32)> = shares.into_iter().collect();
            shares.sort_by(|a, b| b.1.total_cmp(&a.1));
            shares.truncate(4);
            let sum: f32 = shares.iter().map(|s| s.1).sum();
            if sum <= 1e-6 {
                shares = vec![(first["Hips"], 1.0)];
            } else {
                shares.iter_mut().for_each(|s| s.1 /= sum);
            }
            let (mut np, mut nn) = (Vec3::ZERO, Vec3::ZERO);
            for &(a, w) in &shares {
                np += (way[&a] * (p - at[a]) + place[to(a)]) * w;
                nn += normals[&a] * n * w;
            }
            ensure!(np.is_finite(), "a vertex of {} has no place", g.name);
            out.pos.push(np);
            out.nrm.push(nn.normalize_or(Vec3::Y));
            out.skin.push(shares.into_iter().map(|(a, w)| (to(a) as u16, w)).collect());
        }
        // left and right changed sides, so the triangles turn round
        out.idx.chunks_exact_mut(3).for_each(|t| t.swap(1, 2));
        groups.push(out);
    }
    Ok(Fitted { groups, scale })
}

impl Fitted {
    /// The same with fewer triangles, for drivers far away and for models that are too heavy
    pub fn lighter(&self, most: usize) -> Self {
        let all: usize = self.groups.iter().map(|g| g.idx.len() / 3).sum();
        let mut out = self.clone();
        if all <= most {
            return out;
        }
        for g in &mut out.groups {
            let target = ((g.idx.len() / 3 * most / all).max(12)) * 3;
            let pos: Vec<[f32; 3]> = g.pos.iter().map(|p| p.to_array()).collect();
            let mut less = meshopt::simplify_decoder(&g.idx, &pos, target, 0.05, meshopt::SimplifyOptions::None, None);
            if less.len() > target * 3 / 2 {
                less = meshopt::simplify_decoder(&g.idx, &pos, target, 1.0, meshopt::SimplifyOptions::Permissive, None);
            }
            if less.is_empty() {
                continue;
            }
            let mut new: HashMap<u32, u32> = HashMap::new();
            let mut kept = Vec::new();
            g.idx = less.iter().map(|i| *new.entry(*i).or_insert_with(|| { kept.push(*i as usize); kept.len() as u32 - 1 })).collect();
            g.pos = kept.iter().map(|&i| g.pos[i]).collect();
            g.nrm = kept.iter().map(|&i| g.nrm[i]).collect();
            g.uv = kept.iter().map(|&i| g.uv[i]).collect();
            g.skin = kept.iter().map(|&i| g.skin[i].clone()).collect();
        }
        out
    }

    pub fn triangles(&self) -> usize {
        self.groups.iter().map(|g| g.idx.len() / 3).sum()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pose {
    Rest,
    Standing,
    Driving,
    ArmsBent,
}
pub const POSES: [(Pose, &str); 4] = [(Pose::Rest, "At rest"), (Pose::Standing, "Standing"), (Pose::Driving, "Driving"), (Pose::ArmsBent, "Arms bent")];

/// Places and normals of a fitted figure in a pose, to see how it bends
pub fn posed(f: &Fitted, s: &Skeleton, pose: Pose) -> Vec<(Vec<Vec3>, Vec<Vec3>)> {
    let v = Vec3::new;
    // where the bones of a side point to; x is away from the body
    let list: &[(&str, &str, Vec3)] = match pose {
        Pose::Rest => &[],
        Pose::Standing => &[("Arm", "ForeArm", v(0.22, -1.0, 0.03)), ("ForeArm", "Hand", v(0.1, -1.0, -0.2))],
        Pose::Driving => &[("UpLeg", "Leg", v(0.16, 0.12, -1.0)), ("Leg", "Foot", v(0.0, -0.75, -0.66)), ("Arm", "ForeArm", v(0.2, -0.75, -0.6)), ("ForeArm", "Hand", v(-0.15, 0.2, -1.0))],
        Pose::ArmsBent => &[("Arm", "ForeArm", v(1.0, 0.0, 0.0)), ("ForeArm", "Hand", v(0.05, 1.0, 0.0)), ("UpLeg", "Leg", v(0.1, -0.5, -1.0)), ("Leg", "Foot", v(0.0, -1.0, 0.5))],
    };
    let place: Vec<Vec3> = rest(s).iter().map(|m| m.w_axis.truncate()).collect();
    let find = |name: &str| s.bones.iter().position(|b| b.name == name);
    let mut moved: Vec<(Quat, Vec3)> = Vec::new();
    for (i, b) in s.bones.iter().enumerate() {
        let (mut q, t) = usize::try_from(b.parent).ok().and_then(|p| Some((*moved.get(p)?, place[p]))).map_or((Quat::IDENTITY, place[i]), |((q, t), from)| (q, t + q * (place[i] - from)));
        for (sign, side) in [(1.0, "Left"), (-1.0, "Right")] {
            let Some((_, next, way)) = b.name.strip_prefix(side).and_then(|n| list.iter().find(|l| l.0 == n)) else { continue };
            if let Some(now) = find(&format!("{side}{next}")).and_then(|n| (q * (place[n] - place[i])).try_normalize()) {
                q = Quat::from_rotation_arc(now, v(way.x * sign, way.y, way.z).normalize()) * q;
            }
        }
        moved.push((q, t));
    }
    f.groups.iter().map(|g| {
        g.pos.iter().zip(&g.nrm).zip(&g.skin).map(|((p, n), skin)| {
            skin.iter().fold((Vec3::ZERO, Vec3::ZERO), |(a, b), (i, w)| {
                let (i, (q, t)) = (*i as usize, moved[*i as usize]);
                (a + (q * (*p - place[i]) + t) * *w, b + q * *n * *w)
            })
        }).unzip()
    }).collect()
}

// ---------------------------------------------------------------- the files of the game

/// Color and bumps of the material that is used for cloth
const COLOR: u32 = 3_996_430_475;
const BUMPS: [u32; 3] = [394_476_311, 4_146_393_571, 1_916_698_186];
const FLAT: &str = "Game:\\Media\\_library\\texturespg\\characters\\swatches\\1_FlatTextures_NormalBC7_e92289aa-771d-443f-b012-de74ae1eb1c6.swatchbin";

/// The skeleton of a modelbin
pub fn skeleton(modelbin: &[u8]) -> Result<Skeleton> {
    let b = OwnedBundle::parse(modelbin)?;
    Ok(Skeleton::read(b.first(tag::SKELETON).context("this file has no skeleton")?)?)
}

fn material(donor: &[u8], id: usize, picture: &str) -> Result<OwnedBlob> {
    let mut m = OwnedBundle::parse(donor)?.first(tag::MATERIAL_INSTANCE).context("the file for the material has none")?.clone();
    m.set_meta(tag::META_ID, (id as i32).to_le_bytes().to_vec());
    m.set_name(&format!("own_{id}"));
    let mut inner = OwnedBundle::parse(&m.data)?;
    let mut colored = false;
    for b in inner.blobs.iter_mut().filter(|b| [tag::MATERIAL_PARAMETERS, tag::DEFAULT_PARAMETERS].contains(&b.tag)) {
        let mut list = Parameters::read(b)?;
        for p in &mut list.list {
            if let Value::Texture { path, hash } = &mut p.value {
                let new = if p.hash == COLOR { picture } else if BUMPS.contains(&p.hash) { FLAT } else { continue };
                colored |= p.hash == COLOR;
                (*path, *hash) = (new.into(), decal::path_hash(new));
            }
        }
        list.write(b)?;
    }
    ensure!(colored, "the material of the game has no place for a picture any more. The game was changed by an update");
    m.data = inner.write()?;
    Ok(m)
}

/// Lists which levels and cameras show a mesh
type Shown = (u16, u8, u8, i16);

/// Writes a figure into a modelbin of the game. `groups` chooses when it is seen; empty: as the meshes of the file.
fn write_model(template: &[u8], skeleton: Option<&OwnedBlob>, groups: &[Shown], f: &Fitted, materials: Vec<OwnedBlob>) -> Result<Vec<u8>> {
    let old = OwnedBundle::parse(template)?;
    let all = |t: u32| old.blobs.iter().filter(move |b| b.tag == t);
    let first_mesh = all(tag::MESH).next().context("this file of the game has no mesh")?;
    let base = Mesh::read(first_mesh)?;
    ensure!(first_mesh.version >= (1, 11), "this file is not from Forza Horizon 6");
    let zero = |t: u32| all(t).find(|b| b.id() == Some(0)).with_context(|| format!("this file is built in another way ({t:08X})"));
    let (layout, positions, skin) = (zero(tag::VERTEX_LAYOUT)?, zero(tag::VERTEX_BUFFER)?, zero(tag::SKIN)?);
    let mut attributes = None;
    for b in all(tag::VERTEX_BUFFER) {
        if Buffer::read(b)?.stride == 40 {
            attributes = Some(b);
            break;
        }
    }
    let attributes = attributes.context("the vertices of this file are packed in another way. Choose another character")?;
    ensure!(Buffer::read(positions)?.stride == 8 && Buffer::read(skin)?.stride == 16 && base.streams.len() >= 2, "the vertices of this file are packed in another way. Choose another character");
    let indices = old.first(tag::INDEX_BUFFER).context("this file has no triangles")?;
    let model = old.first(tag::MODEL).context("this file has no summary")?;
    let bones = skeleton.or(old.first(tag::SKELETON)).context("this file has no skeleton")?;

    let mut shown: Vec<Shown> = groups.to_vec();
    if shown.is_empty() {
        for b in all(tag::MESH) {
            let m = Mesh::read(b)?;
            let key = (m.lods, m.min_lod, m.max_lod, m.bone);
            if !shown.contains(&key) {
                shown.push(key);
            }
        }
    }

    let (lo, hi) = f.groups.iter().flat_map(|g| &g.pos).fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
    let (size, middle) = (((hi - lo) / 2.0).max(Vec3::splat(1e-6)), (hi + lo) / 2.0);
    let count: usize = f.groups.iter().map(|g| g.pos.len()).sum();
    let wide = count > 65535;
    let snorm = |v: f32| ((v * 32767.0).round().clamp(-32767.0, 32767.0) as i16).to_le_bytes();
    let (mut pos, mut att, mut hung, mut idx) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut meshes = Vec::new();
    let (mut first, mut start) = (0u32, 0i32);
    for (i, g) in f.groups.iter().enumerate() {
        ensure!(g.idx.iter().all(|i| (*i as usize) < g.pos.len()), "a triangle of {} goes past its vertices", g.name);
        let (ulo, uhi) = g.uv.iter().fold((Vec2::MAX, Vec2::MIN), |(a, b), u| (a.min(*u), b.max(*u)));
        let (from, wideness) = if ulo.min_element() < -1e-5 || uhi.max_element() > 1.00001 { (ulo, (uhi - ulo).max(Vec2::splat(1e-6))) } else { (Vec2::ZERO, Vec2::ONE) };
        let along = tangents(g);
        for (v, p) in g.pos.iter().enumerate() {
            let (q, n, u) = ((*p - middle) / size, g.nrm[v], ((g.uv[v] - from) / wideness).clamp(Vec2::ZERO, Vec2::ONE));
            [q.x, q.y, q.z, n.x].into_iter().for_each(|v| pos.extend(snorm(v)));
            [n.y, n.z].into_iter().for_each(|v| att.extend(snorm(v)));
            let u = [u.x, u.y].map(|v| ((v * 65535.0).round() as u16).to_le_bytes());
            (0..5).for_each(|_| att.extend(u.iter().flatten()));
            let t = along[v];
            let ten = |v: f32| ((v * 0.5 + 0.5).clamp(0.0, 1.0) * 1023.0).round() as u32;
            let t = ten(t.x) | ten(t.y) << 10 | ten(t.z) << 20 | if t.w >= 0.0 { 3 << 30 } else { 0 };
            (0..4).for_each(|_| att.extend(t.to_le_bytes()));
            for k in 0..4 {
                let (b, w) = g.skin[v].get(k).copied().unwrap_or((0, 0.0));
                hung.extend(half(w));
                hung.extend(half(b as f32));
            }
        }
        for t in &g.idx {
            if wide { idx.extend((t + first).to_le_bytes()) } else { idx.extend(((t + first) as u16).to_le_bytes()) }
        }
        let n = g.pos.len() as u32;
        let mut m = base.clone();
        // the drawn material is the second of each four
        m.materials = vec![vec![-1, i as i16, -1, -1]];
        (m.layout, m.base_vertex, m.index_buffer_offset, m.first_index) = (0, 0, 0, start);
        (m.index_count, m.triangle_count, m.vertex_count) = (g.idx.len() as i32, g.idx.len() as i32 / 3, n);
        // the game keeps this list twice
        m.referenced_vertices = (first..first + n).chain(first..first + n).collect();
        (m.skin_buffer, m.skinning_elements, m.wide_indices) = (0, 4, wide);
        m.streams.truncate(2);
        (m.streams[0].buffer, m.streams[0].offset) = (0, 0);
        (m.streams[1].buffer, m.streams[1].offset, m.streams[1].stride) = (1, 0, 40);
        (m.scale, m.translate) = (size.extend(0.0), middle.extend(0.0));
        m.uv_transforms = [Vec4::new(from.x, wideness.x, from.y, wideness.y); 5];
        let (a, b) = g.pos.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
        for key in &shown {
            (m.lods, m.min_lod, m.max_lod, m.bone) = *key;
            let mut blob = first_mesh.clone();
            blob.set_name(&format!("own_mesh_{i}"));
            blob.set_meta(tag::META_BOX, box_meta(a, b).data);
            m.write(&mut blob)?;
            meshes.push((*key, blob));
        }
        first += n;
        start += g.idx.len() as i32;
    }
    meshes.sort_by_key(|m| shown.iter().position(|s| *s == m.0));

    let fill = |blob: &OwnedBlob, data: Vec<u8>, id: Option<u32>, width: Option<(u16, i32)>| -> Result<OwnedBlob> {
        let (mut blob, mut b) = (blob.clone(), Buffer::read(blob)?);
        b.data = data;
        if let Some((stride, format)) = width {
            b.stride = stride;
            // only if the file says what its numbers are
            if [42, 57].contains(&b.format) {
                b.format = format;
            }
        }
        b.write(&mut blob)?;
        if let Some(id) = id {
            blob.set_meta(tag::META_ID, id_meta(id as i32).data);
        }
        Ok(blob)
    };
    let mut info = ModelInfo::read(model)?;
    (info.meshes, info.materials, info.buffers, info.layouts) = (meshes.len() as u16, materials.len() as u16, 4, 1);
    let mut model = model.clone();
    model.set_meta(tag::META_BOX, box_meta(lo, hi).data);
    info.write(&mut model)?;
    let mut blobs = vec![bones.clone()];
    blobs.extend(materials);
    blobs.extend(meshes.into_iter().map(|m| m.1));
    blobs.push(fill(indices, idx, None, Some(if wide { (4, 42) } else { (2, 57) }))?);
    blobs.push(layout.clone());
    blobs.push(fill(positions, pos, None, None)?);
    blobs.push(fill(attributes, att, Some(1), None)?);
    blobs.push(fill(skin, hung, None, None)?);
    blobs.push(model);
    Ok(OwnedBundle { version: old.version, blobs }.write()?)
}

/// The way the picture runs over the shape
fn tangents(g: &Group) -> Vec<Vec4> {
    let (mut a, mut b) = (vec![Vec3::ZERO; g.pos.len()], vec![Vec3::ZERO; g.pos.len()]);
    for t in g.idx.chunks_exact(3) {
        let [i, j, k] = [t[0] as usize, t[1] as usize, t[2] as usize];
        let (e, f, u, w) = (g.pos[j] - g.pos[i], g.pos[k] - g.pos[i], g.uv[j] - g.uv[i], g.uv[k] - g.uv[i]);
        let d = u.x * w.y - w.x * u.y;
        if d.abs() > 1e-12 {
            let (s, r) = ((e * w.y - f * u.y) / d, (f * u.x - e * w.x) / d);
            for v in [i, j, k] {
                a[v] += s;
                b[v] += r;
            }
        }
    }
    (0..g.pos.len()).map(|v| {
        let n = g.nrm[v];
        let t = (a[v] - n * n.dot(a[v])).try_normalize().unwrap_or_else(|| torqsmith_formats::geometry::any_perpendicular(n));
        t.extend(if n.cross(t).dot(b[v]) < 0.0 { -1.0 } else { 1.0 })
    }).collect()
}

/// The three files of a character: shown in menus, at the wheel, and driven by the computer
pub const ENDS: [&str; 3] = ["", "_Driver", "_AI"];

/// Files of the game for one of the three: all entries of its archive, the file whose vertices are taken, and the one
/// the material is from
pub struct Native<'a> {
    /// `Outfit_Race_F_Driver`
    pub stem: &'a str,
    /// Its folder in the game, such as `Media\Cinematic_Assets\...\Outfit`
    pub folder: &'a str,
    pub entries: &'a [(String, Vec<u8>)],
    /// Another outfit whose vertices are packed as needed; drivers need it
    pub vertices: Option<&'a [u8]>,
    pub material: &'a [u8],
    /// Of a driver only what belongs to the body is taken: `Male_Body`
    pub body: Option<&'a str>,
}

/// Makes the archive of a character with the figure in it.
pub fn archive(n: &Native, f: &Figure, own: &BTreeMap<String, String>, most: usize) -> Result<Vec<u8>> {
    let picture = |i: usize| format!("own_{i}_diff.swatchbin");
    let materials = || -> Result<Vec<OwnedBlob>> { (0..f.groups.len()).map(|i| material(n.material, i, &format!("Game:\\{}\\{}\\{}", n.folder, n.stem, picture(i)))).collect() };
    let is_model = |name: &str| name.to_lowercase().ends_with(".modelbin");
    let main = format!("{}.modelbin", n.stem);
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    let mut whole: Option<Vec<u8>> = None;
    for (name, data) in n.entries {
        if !is_model(name) {
            out.push((name.clone(), data.clone()));
            continue;
        }
        if let (Some(body), Some(vertices)) = (n.body, n.vertices) {
            let old = OwnedBundle::parse(data)?;
            let bones = old.first(tag::SKELETON).context("this file has no skeleton")?;
            let skeleton = Skeleton::read(bones)?;
            let mut groups: Vec<Shown> = Vec::new();
            for b in old.blobs.iter().filter(|b| b.tag == tag::MESH) {
                let m = Mesh::read(b)?;
                let key = (m.lods, m.min_lod, m.max_lod, m.bone);
                let mine = usize::try_from(m.bone).ok().and_then(|i| skeleton.bones.get(i)).is_some_and(|b| b.name.starts_with(body));
                if mine && !groups.contains(&key) {
                    groups.push(key);
                }
            }
            ensure!(!groups.is_empty(), "{name} has no body that could be replaced");
            let fitted = fit(f, &skeleton, own)?.lighter(most);
            out.push((name.clone(), write_model(vertices, Some(bones), &groups, &fitted, materials()?)?));
        } else {
            // the simpler file of an outfit becomes the same as the main one
            if whole.is_none() {
                let native = &n.entries.iter().find(|e| e.0.eq_ignore_ascii_case(&main)).with_context(|| format!("{main} is missing in this archive"))?.1;
                whole = Some(write_model(native, None, &[], &fit(f, &skeleton(native)?, own)?.lighter(most), materials()?)?);
            }
            out.extend(whole.clone().map(|d| (name.clone(), d)));
        }
    }
    ensure!(out.iter().any(|e| is_model(&e.0)), "there is no model in this archive");
    for (i, g) in f.groups.iter().enumerate() {
        out.push((picture(i), texture_write::swatchbin(&texture_write::encode(&g.picture, 99, true)?, Guid::random())?));
    }
    Ok(zip_write::aligned(&out)?)
}

// ---------------------------------------------------------------- who can be replaced

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Outfit,
    Driver,
}

/// Somebody of the game whose place can be taken
#[derive(Clone, PartialEq, Debug)]
pub struct Target {
    pub kind: Kind,
    /// `Outfit_Race_F`
    pub stem: String,
    pub id: String,
    /// female, male or neutral
    pub skeleton: &'static str,
    pub label: String,
}

pub const OUTFITS: &str = "Cinematic_Assets/Characters/Garments/Outfit";
pub const DRIVERS: &str = "Cinematic_Assets/Characters/Head";
pub const LIST: &str = "CharacterCustomisation/CustomisationAssets.xml";
/// Its vertices are packed in the way that is written here, and the other one has a plain material
pub const VERTICES: &str = "Outfit_Dinosaur_F";
pub const MATERIAL: &str = "Outfit_Chickensuit_F";

impl Target {
    pub fn folder(&self) -> &'static str {
        if self.kind == Kind::Outfit { OUTFITS } else { DRIVERS }
    }
    pub fn body(&self) -> Option<&'static str> {
        (self.kind == Kind::Driver).then_some(if self.skeleton == "female" { "Female_Body" } else { "Male_Body" })
    }
}

/// The value of an attribute of a tag
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(i) = rest.find(name) {
        let (before, after) = (rest[..i].chars().next_back(), &rest[i + name.len()..]);
        if before.is_none_or(char::is_whitespace) && let Some(v) = after.trim_start().strip_prefix('=').map(str::trim_start) {
            let quote = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            return v[1..].split(quote).next();
        }
        rest = after;
    }
    None
}

/// The ranges of all elements of a name within a text. They do not lie in each other.
fn elements(text: &str, name: &str) -> Vec<std::ops::Range<usize>> {
    let (open, close) = (format!("<{name}"), format!("</{name}>"));
    let (mut out, mut at) = (Vec::new(), 0);
    while let Some(i) = text[at..].find(&open).map(|i| i + at) {
        at = i + open.len();
        if text[at..].starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.')) {
            continue;
        }
        let Some(end) = text[at..].find('>').map(|e| e + at + 1) else { break };
        let end = if text[..end].ends_with("/>") { end } else { text[end..].find(&close).map_or(text.len(), |e| e + end + close.len()) };
        out.push(i..end);
        at = end;
    }
    out
}

/// The entry of a character for one skeleton
fn variant(text: &str, id: &str, skeleton: &str) -> Option<std::ops::Range<usize>> {
    let head = |r: &std::ops::Range<usize>, t: &str| t[r.clone()].split('>').next().unwrap_or("").to_owned();
    let asset = elements(text, "Asset").into_iter().find(|r| attribute(&head(r, text), "id") == Some(id))?;
    let inner = &text[asset.clone()];
    let v = elements(inner, "variant").into_iter().find(|r| attribute(&head(r, inner), "skeleton") == Some(skeleton))?;
    Some(asset.start + v.start..asset.start + v.end)
}

/// Everybody who can be replaced, from the list of the game and the names of its archives
pub fn targets(list: &str, outfits: &[String], drivers: &[String]) -> Vec<Target> {
    let mut out = Vec::new();
    for (kind, files) in [(Kind::Outfit, outfits), (Kind::Driver, drivers)] {
        let there: HashSet<String> = files.iter().map(|f| f.to_lowercase()).collect();
        for file in files {
            let Some(stem) = file.len().checked_sub(4).filter(|n| file.is_char_boundary(*n) && file[*n..].eq_ignore_ascii_case(".zip")).map(|n| &file[..n]) else { continue };
            let Some((skeleton, title, id)) = [("_F", "female", "Female"), ("_M", "male", "Male"), ("_N", "neutral", "Neutral")].into_iter().find_map(|(e, s, t)| Some((s, t, stem.strip_suffix(e)?))) else { continue };
            let start = if kind == Kind::Outfit { "Outfit_" } else { "Driver_" };
            let Some(name) = id.strip_prefix(start) else { continue };
            let complete = ENDS.iter().all(|e| there.contains(&format!("{stem}{e}.zip").to_lowercase()));
            let Some(v) = variant(list, id, skeleton).filter(|_| complete) else { continue };
            // the list has to send the game to exactly these files
            let tag = list[v].split('>').next().unwrap_or("").to_lowercase();
            let sent = |field: &str, e: &str| attribute(&tag, field).is_some_and(|p| p.replace('/', "\\").ends_with(&format!("{stem}{e}\\{stem}{e}.modelbin").to_lowercase()));
            if kind == Kind::Outfit && !(sent("foreground", "") && sent("player", "_Driver") && sent("nonplayer", "_AI")) {
                continue;
            }
            let words = name.split('_').filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
            out.push(Target { kind, stem: stem.into(), id: id.into(), skeleton, label: format!("{words} ({title})") });
        }
    }
    out.sort_by(|a, b| (a.kind != Kind::Outfit, &a.label).cmp(&(b.kind != Kind::Outfit, &b.label)));
    out
}

/// What a driver would otherwise wear over the new body
const WORN: &str = "BodyType,Hair,FacialHair,UpperBodyLayer1,UpperBodyLayer2,LowerBody,Feet,Hat,LeftWrist,Hands,Outfit,Wristband,Socks,ProstheticArms,ProstheticArms_left,ProstheticArms_right,ProstheticLegs,ProstheticLegs_left,ProstheticLegs_right,HearingAids_left,HearingAids_right,Accessories_Neck,Accessories_Hand_Right,Accessories_Hand_Left,Accessories_Wrist_Right,Backpack";

/// The list of the game in which a driver wears nothing but himself. All else stays as it is.
pub fn bare(list: &str, id: &str, skeleton: &str) -> Result<String> {
    let at = variant(list, id, skeleton).with_context(|| format!("{id} is not in the list of the game"))?;
    let old = &list[at.clone()];
    let end = old.find('>').context("the list of the game is damaged")?;
    let (head, tail) = old.split_at(end);
    let head = match attribute(head, "cullslots") {
        Some(v) => {
            let from = v.as_ptr() as usize - head.as_ptr() as usize;
            format!("{}{WORN}{}", &head[..from], &head[from + v.len()..])
        }
        None => match head.strip_suffix('/') {
            Some(h) => format!("{} cullslots=\"{WORN}\"/", h.trim_end()),
            None => format!("{head} cullslots=\"{WORN}\""),
        },
    };
    let mut new = head + tail;
    for r in elements(&new, "ExposedMaterials").into_iter().rev() {
        new.replace_range(r, "<ExposedMaterials/>");
    }
    Ok(format!("{}{new}{}", &list[..at.start], &list[at.end..]))
}

/// Picks the model out of a ZIP or tells why a file cannot be used
pub fn readable(path: &Path) -> Result<()> {
    let end = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ["glb", "gltf", "obj", "zip", "ydd"].contains(&end.as_str()) { Ok(()) } else { bail!("Choose a .glb, .gltf, .obj or .zip. Other files: open them in Blender and export them as glTF (.glb)") }
}

/// A person and a file of the game, made up for tests
#[cfg(any(test, feature = "samples"))]
pub mod samples {
    use super::*;
    use torqsmith_formats::mesh::{Layout, Stream};
    use torqsmith_formats::params::Parameter;

    /// A person of boxes as glTF, in millimetres or metres and with the names of a program
    pub fn person(names: &dyn Fn(&str) -> String, rigged: bool, arms: f32, scale: f32) -> Vec<u8> {
        let s = plain_skeleton();
        let place: Vec<Vec3> = rest(&s).iter().map(|m| m.w_axis.truncate()).collect();
        // glTF looks to +z; `arms` lets them hang
        let at = |i: usize| {
            let p = Vec3::new(place[i].x, place[i].y, -place[i].z);
            let name = &s.bones[i].name;
            let arm = ["Arm", "Hand", "Index", "Middle", "Ring", "Pinky", "Thumb"].iter().any(|w| name.contains(w));
            let p = if arm {
                let k = p.x.signum();
                let joint = Vec3::new(0.17 * k, 1.42, 0.0);
                joint + Quat::from_rotation_z(-arms * k) * (p - joint)
            } else { p };
            p * scale
        };
        let (mut pos, mut nrm, mut uv, mut joints, mut weights, mut idx) = (vec![], vec![], vec![], vec![], vec![], Vec::<u32>::new());
        for (i, b) in s.bones.iter().enumerate().skip(1) {
            let end = s.bones.iter().position(|c| c.parent == i as i16).map_or(at(i) + if b.name == "Head" { Vec3::Y * 0.2 * scale } else if b.name.contains("Toe") { Vec3::Z * 0.07 * scale } else { Vec3::ZERO }, at);
            if end == at(i) { continue; }
            let thick = if b.name.contains("Spine") || b.name == "Hips" { 0.12 } else if b.name.contains("Leg") || b.name == "Head" { 0.06 } else { 0.02 } * scale;
            let way = (end - at(i)).normalize();
            let side = torqsmith_formats::geometry::any_perpendicular(way);
            let other = way.cross(side);
            let first = pos.len() as u32;
            for (o, t) in [(at(i), 0.0f32), (end, 1.0)] {
                for (a, c) in [(1.0f32, 1.0f32), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
                    pos.push(o + (side * a + other * c) * thick);
                    nrm.push((side * a + other * c).normalize());
                    uv.push([a * 0.5 + 0.5 + t, c * 0.5 + 0.5]);
                    joints.push([i as u16, 0, 0, 0]);
                    weights.push([1.0f32, 0.0, 0.0, 0.0]);
                }
            }
            for k in 0..4u32 {
                let n = (k + 1) % 4;
                idx.extend([first + k, first + n, first + k + 4, first + n, first + n + 4, first + k + 4]);
            }
        }
        let mut bin: Vec<u8> = Vec::new();
        let mut views = Vec::new();
        let mut view = |d: Vec<u8>| { views.push(serde_json::json!({ "buffer": 0, "byteOffset": bin.len(), "byteLength": d.len() })); bin.extend(d); bin.resize(bin.len().next_multiple_of(4), 0); };
        view(pos.iter().flat_map(|p| p.to_array()).flat_map(f32::to_le_bytes).collect());
        view(nrm.iter().flat_map(|p| p.to_array()).flat_map(f32::to_le_bytes).collect());
        view(uv.iter().flatten().flat_map(|v| v.to_le_bytes()).collect());
        view(joints.iter().flatten().flat_map(|v| v.to_le_bytes()).collect());
        view(weights.iter().flatten().flat_map(|v| v.to_le_bytes()).collect());
        view(idx.iter().flat_map(|v| v.to_le_bytes()).collect());
        view((0..s.bones.len()).flat_map(|i| Mat4::from_translation(-at(i)).to_cols_array()).flat_map(f32::to_le_bytes).collect());
        let (lo, hi) = pos.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
        let n = pos.len();
        let mut nodes: Vec<serde_json::Value> = s.bones.iter().enumerate().map(|(i, b)| {
            let from = usize::try_from(b.parent).map_or(Vec3::ZERO, at);
            let children: Vec<usize> = (0..s.bones.len()).filter(|c| s.bones[*c].parent == i as i16).collect();
            let mut node = serde_json::json!({ "name": names(&b.name), "translation": (at(i) - from).to_array() });
            if !children.is_empty() { node["children"] = children.into(); }
            node
        }).collect();
        let mut attributes = serde_json::json!({ "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 });
        let mut body = serde_json::json!({ "name": "body", "mesh": 0 });
        if rigged {
            (attributes["JOINTS_0"], attributes["WEIGHTS_0"]) = (3.into(), 4.into());
            body["skin"] = 0.into();
        } else {
            nodes.clear();
        }
        nodes.push(body);
        let accessor = |view: usize, kind: u32, of: &str, count: usize| serde_json::json!({ "bufferView": view, "componentType": kind, "type": of, "count": count });
        let mut first = accessor(0, 5126, "VEC3", n);
        (first["min"], first["max"]) = (lo.to_array().to_vec().into(), hi.to_array().to_vec().into());
        let roots: Vec<usize> = if rigged { vec![0, nodes.len() - 1] } else { vec![0] };
        let mut json = serde_json::json!({
            "asset": { "version": "2.0" }, "scene": 0, "scenes": [{ "nodes": roots }], "nodes": nodes,
            "meshes": [{ "primitives": [{ "attributes": attributes, "indices": 5, "material": 0 }] }],
            "materials": [{ "name": "cloth", "pbrMetallicRoughness": { "baseColorFactor": [0.5, 0.1, 0.1, 1.0] } }],
            "buffers": [{ "byteLength": bin.len() }], "bufferViews": views,
            "accessors": [first, accessor(1, 5126, "VEC3", n), accessor(2, 5126, "VEC2", n), accessor(3, 5123, "VEC4", n), accessor(4, 5126, "VEC4", n), accessor(5, 5125, "SCALAR", idx.len()), accessor(6, 5126, "MAT4", s.bones.len())],
        });
        if rigged {
            json["skins"] = serde_json::json!([{ "joints": (0..s.bones.len()).collect::<Vec<_>>(), "inverseBindMatrices": 6 }]);
        }
        let mut text = serde_json::to_vec(&json).unwrap();
        text.resize(text.len().next_multiple_of(4), b' ');
        let mut out = b"glTF".to_vec();
        for v in [2, 28 + text.len() as u32 + bin.len() as u32, text.len() as u32, 0x4E4F_534A] { out.extend(v.to_le_bytes()); }
        out.extend(text);
        for v in [bin.len() as u32, 0x004E_4942] { out.extend(v.to_le_bytes()); }
        out.extend(bin);
        out
    }

    fn blob(tag: u32, version: (u8, u8), id: Option<i32>, data: Vec<u8>) -> OwnedBlob {
        OwnedBlob { tag, version, metadata: id.map(id_meta).into_iter().collect(), data }
    }

    /// A character as the game has it: two levels, and a second vertex buffer that is not the wanted one
    pub fn native(body: &str) -> Vec<u8> {
        let mut s = plain_skeleton();
        s.bones.push(NativeBone { name: body.into(), parent: 0, ..NativeBone::default() });
        let hung = s.bones.len() as i16 - 1;
        let mut b = OwnedBundle { version: (1, 1), blobs: vec![blob(tag::SKELETON, (1, 0), None, vec![])] };
        s.write(&mut b.blobs[0]).unwrap();
        let mut list = blob(tag::MATERIAL_PARAMETERS, (2, 0), None, vec![]);
        let texture = |hash| Parameter { version: (2, 0), hash, value: Value::Texture { path: "old".into(), hash: 1 }, ..Parameter::default() };
        Parameters { list: [COLOR, BUMPS[0], BUMPS[1], BUMPS[2], 7].map(texture).to_vec(), trailing: vec![0; 12] }.write(&mut list).unwrap();
        b.blobs.push(blob(tag::MATERIAL_INSTANCE, (1, 0), Some(0), OwnedBundle { version: (1, 1), blobs: vec![list] }.write().unwrap()));
        for (lods, level) in [(3u16, 0u8), (4, 1)] {
            let m = Mesh { lods, min_lod: level, max_lod: level, bone: hung, streams: vec![Stream { buffer: 0, stride: 8, ..Stream::default() }, Stream { buffer: 2, slot: 1, stride: 40, ..Stream::default() }], skin_buffer: 0, skinning_elements: 4, source_mesh: 99, ..Mesh::default() };
            let mut x = blob(tag::MESH, (1, 12), None, vec![]);
            m.write(&mut x).unwrap();
            b.blobs.push(x);
        }
        let buffer = |t, id, stride, format| { let mut x = blob(t, (1, 0), Some(id), vec![]); Buffer { stride, elements: 1, format, data: vec![0; stride as usize * 3] }.write(&mut x).unwrap(); x };
        b.blobs.push(buffer(tag::INDEX_BUFFER, 0, 2, 57));
        let mut x = blob(tag::VERTEX_LAYOUT, (1, 1), Some(0), vec![]);
        Layout { names: vec!["POSITION".into()], ..Layout::default() }.write(&mut x).unwrap();
        b.blobs.push(x);
        b.blobs.extend([buffer(tag::VERTEX_BUFFER, 0, 8, 13), buffer(tag::VERTEX_BUFFER, 1, 12, 13), buffer(tag::VERTEX_BUFFER, 2, 40, 13), buffer(tag::SKIN, 0, 16, 10)]);
        let mut x = blob(tag::MODEL, (1, 3), None, vec![]);
        ModelInfo { trailing: vec![0, 1], ..ModelInfo::default() }.write(&mut x).unwrap();
        b.blobs.push(x);
        b.write().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::samples::{native, person};

    fn file(name: &str, data: &[u8]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("torqsmith-person-{}-{name}", std::process::id()));
        std::fs::write(&p, data).unwrap();
        p
    }

    #[test]
    fn people_of_all_programs_come_onto_the_skeleton() {
        let unreal = |n: &str| {
            let side = if n.starts_with("Left") { "_l" } else if n.starts_with("Right") { "_r" } else { "" };
            let own = n.trim_start_matches("Left").trim_start_matches("Right");
            let name = match own { "Hips" => "pelvis", "Spine" => "spine_01", "Spine1" => "spine_02", "Spine2" => "spine_03", "Neck" => "neck_01", "Head" => "head", "Shoulder" => "clavicle", "Arm" => "upperarm", "ForeArm" => "lowerarm", "Hand" => "hand", "UpLeg" => "thigh", "Leg" => "calf", "Foot" => "foot", "ToeBase" => "ball", "Root" => "root", f => return format!("{}_0{}{side}", f[..f.len() - 1].to_lowercase(), &f[f.len() - 1..]) };
            format!("{name}{side}")
        };
        let s = plain_skeleton();
        let place: Vec<Vec3> = rest(&s).iter().map(|m| m.w_axis.truncate()).collect();
        let ways: [(&str, &dyn Fn(&str) -> String, f32, f32); 3] = [("mixamo", &|n| format!("mixamorig:{n}"), 0.0, 100.0), ("unreal", &unreal, 0.8, 1.0), ("own", &|n| n.to_owned(), 0.4, 0.5)];
        for (name, names, arms, scale) in ways {
            let p = file(&format!("{name}.glb"), &person(names, true, arms, scale));
            let f = read(&p, 0).unwrap();
            std::fs::remove_file(p).unwrap();
            assert!(!f.guessed && f.groups.len() == 1 && f.triangles() > 100);
            let all: HashSet<&str> = s.bones.iter().map(|b| b.name.as_str()).collect();
            assert!(missing(&told(&f.bones, &all, &BTreeMap::new())).is_empty(), "{name}");
            let fitted = fit(&f, &s, &BTreeMap::new()).unwrap();
            let g = &fitted.groups[0];
            assert!((fitted.scale * scale - 1.0).abs() < 0.01, "{name}: {}", fitted.scale);
            // the hands are where the game has them, whatever pose the arms were in
            for bone in ["LeftForeArm", "RightForeArm", "LeftLeg", "RightHand", "Spine1"] {
                let i = s.bones.iter().position(|b| b.name == bone).unwrap();
                let mine: Vec<Vec3> = g.skin.iter().zip(&g.pos).filter(|(k, _)| k[0].0 as usize == i).map(|(_, p)| *p).collect();
                let near = mine.iter().map(|p| p.distance(place[i])).fold(f32::MAX, f32::min);
                assert!(!mine.is_empty() && near < 0.2, "{name} {bone} {near}");
            }
            // the triangles still look out
            let out = g.idx.chunks_exact(3).filter(|t| { let [a, b, c] = [0, 1, 2].map(|k| t[k] as usize); (g.pos[b] - g.pos[a]).cross(g.pos[c] - g.pos[a]).dot(g.nrm[a] + g.nrm[b] + g.nrm[c]) < 0.0 }).count();
            assert!(out == 0 || out == g.idx.len() / 3, "{name}: {out} of {}", g.idx.len() / 3);
            for (pose, _) in POSES {
                let p = &posed(&fitted, &s, pose)[0].0;
                assert!(p.iter().all(|p| p.is_finite() && p.length() < 4.0));
                let low = p.iter().map(|p| p.y).fold(f32::MAX, f32::min);
                assert!(pose != Pose::Driving || low > 0.3, "{name}: the legs are up");
            }
        }
    }

    #[test]
    fn a_model_without_bones_gets_some() {
        let p = file("plain.glb", &person(&|n| n.to_owned(), false, 0.6, 3.0));
        let f = read(&p, 0).unwrap();
        std::fs::remove_file(p).unwrap();
        assert!(f.guessed && f.groups[0].skin.len() == f.groups[0].pos.len());
        let s = plain_skeleton();
        let fitted = fit(&f, &s, &BTreeMap::new()).unwrap();
        // the arms that hung are level now
        let far = fitted.groups[0].pos.iter().max_by(|a, b| a.x.total_cmp(&b.x)).unwrap();
        assert!(far.x > 0.6 && (far.y - 1.42).abs() < 0.15, "{far}");
        let p = file("arms.glb", &person(&|n| n.to_owned(), false, 1.57, 1.0));
        let e = read(&p, 0).err().map(|e| e.to_string());
        std::fs::remove_file(p).unwrap();
        assert!(e.is_none_or(|e| e.contains("arms")));
    }

    #[test]
    fn bones_can_be_named_by_hand() {
        let p = file("hand.glb", &person(&|n| if n == "LeftHand" { "xyz".into() } else { n.into() }, true, 0.0, 1.0));
        let f = read(&p, 0).unwrap();
        std::fs::remove_file(p).unwrap();
        let e = fit(&f, &plain_skeleton(), &BTreeMap::new()).err().unwrap().to_string();
        assert!(e.contains("LeftHand") && !e.contains("RightHand"), "{e}");
        fit(&f, &plain_skeleton(), &BTreeMap::from([("LeftHand".into(), "xyz".into())])).unwrap();
    }

    #[test]
    fn files_of_the_game_are_written() {
        let p = file("write.glb", &person(&|n| format!("mixamorig:{n}"), true, 0.3, 1.0));
        let f = read(&p, 0).unwrap();
        std::fs::remove_file(p).unwrap();
        let (outfit, head) = (native("Body"), native("Male_Body_01"));
        let none = BTreeMap::new();
        let check = |zip: Vec<u8>, models: &[&str], stem: &str, bones: &[u8]| {
            let p = file("made.zip", &zip);
            let a = torqsmith_formats::zip::Archive::open(&p).unwrap();
            for name in models {
                let data = a.extract(a.entries.iter().find(|e| e.name == *name).unwrap()).unwrap();
                let b = OwnedBundle::parse(&data).unwrap();
                assert_eq!(b.first(tag::SKELETON).unwrap().data, bones, "the skeleton stays");
                let meshes: Vec<Mesh> = b.blobs.iter().filter(|b| b.tag == tag::MESH).map(|b| Mesh::read(b).unwrap()).collect();
                assert_eq!(meshes.iter().map(|m| (m.lods, m.min_lod, m.source_mesh)).collect::<Vec<_>>(), [(3, 0, 99), (4, 1, 99)]);
                let m = &meshes[0];
                let bytes = |t: u32, id: u32| Buffer::read(b.blobs.iter().find(|b| b.tag == t && b.id() == Some(id)).unwrap()).unwrap();
                let (pos, att, skin, idx) = (bytes(tag::VERTEX_BUFFER, 0), bytes(tag::VERTEX_BUFFER, 1), bytes(tag::SKIN, 0), bytes(tag::INDEX_BUFFER, 0));
                assert!(pos.count() == m.vertex_count as usize && att.count() == pos.count() && skin.count() == pos.count() && att.stride == 40);
                assert!(m.referenced_vertices.len() == 2 * pos.count() && idx.count() == m.index_count as usize && !m.wide_indices && idx.stride == 2);
                assert!(idx.data.chunks_exact(2).all(|i| (u16::from_le_bytes([i[0], i[1]]) as usize) < pos.count()));
                // all weights of a vertex are one together
                assert!(skin.data.chunks_exact(16).all(|v| v[1] == 0x3C && v[0] == 0), "each box hangs on one bone");
                let inner = OwnedBundle::parse(&b.first(tag::MATERIAL_INSTANCE).unwrap().data).unwrap();
                let paths: Vec<String> = Parameters::read(&inner.blobs[0]).unwrap().list.into_iter().filter_map(|p| if let Value::Texture { path, hash } = p.value { assert!(path == "old" || hash == decal::path_hash(&path)); Some(path) } else { None }).collect();
                assert!(paths[0] == format!("Game:\\Media\\X\\{stem}\\own_0_diff.swatchbin") && paths[1..4].iter().all(|p| p == FLAT) && paths[4] == "old");
                torqsmith_formats::model::parse(&data).unwrap();
            }
            assert!(a.entries.iter().any(|e| e.name == "own_0_diff.swatchbin") && a.entries.iter().any(|e| e.name == "notes.txt"));
            std::fs::remove_file(p).unwrap();
        };
        let bones = |d: &[u8]| OwnedBundle::parse(d).unwrap().first(tag::SKELETON).unwrap().data.clone();
        let entries = [("A_F.modelbin".to_owned(), outfit.clone()), ("A_F_LQ.modelbin".into(), vec![1]), ("notes.txt".into(), vec![1, 2])];
        let n = Native { stem: "A_F", folder: "Media\\X", entries: &entries, vertices: None, material: &outfit, body: None };
        check(archive(&n, &f, &none, 1_000_000).unwrap(), &["A_F.modelbin", "A_F_LQ.modelbin"], "A_F", &bones(&outfit));
        let entries = [("D_M.modelbin".to_owned(), head.clone()), ("notes.txt".into(), vec![1, 2])];
        let n = Native { stem: "D_M", folder: "Media\\X", entries: &entries, vertices: Some(&outfit), material: &outfit, body: Some("Male_Body") };
        check(archive(&n, &f, &none, 1_000_000).unwrap(), &["D_M.modelbin"], "D_M", &bones(&head));
        let n = Native { body: Some("Female_Body"), ..n };
        assert!(archive(&n, &f, &none, 1_000_000).is_err(), "no body of that kind");
    }

    #[test]
    fn the_list_of_the_game() {
        let sent = |s: &str| format!("foreground=\"g:\\{s}\\{s}.modelbin\" player=\"g:\\{s}_Driver\\{s}_Driver.modelbin\" nonplayer=\"g:\\{s}_AI\\{s}_AI.modelbin\"");
        let list = format!("<Assets>\r\n<Asset id=\"Outfit_Race_Suit\"><Variants><variant skeleton=\"female\" {}/><variant skeleton=\"male\" foreground=\"other\"/></Variants></Asset>\r\n<Asset x=\"1\" id=\"Driver_Angelo\"><Variants><variant skeleton=\"male\" cullslots=\"Hat\"><ExposedMaterials><a/></ExposedMaterials></variant><variant skeleton=\"female\"/></Variants></Asset>\r\n<Asset id=\"Driver_Zara\"><Variants><variant skeleton=\"female\" cullslots=\"Hat\"></variant></Variants></Asset></Assets>", sent("Outfit_Race_Suit_F"));
        let three = |s: &str| ENDS.map(|e| format!("{s}{e}.zip")).to_vec();
        let mut outfits = three("Outfit_Race_Suit_F");
        outfits.extend(three("Outfit_Race_Suit_M"));
        let mut drivers = three("Driver_Angelo_M");
        drivers.push("Driver_Zara_F.zip".into());
        let t = targets(&list, &outfits, &drivers);
        assert_eq!(t.iter().map(|t| (t.label.as_str(), t.kind)).collect::<Vec<_>>(), [("Race Suit (Female)", Kind::Outfit), ("Angelo (Male)", Kind::Driver)]);
        let new = bare(&list, "Driver_Angelo", "male").unwrap();
        assert!(new.contains(&format!("skeleton=\"male\" cullslots=\"{WORN}\"><ExposedMaterials/></variant>")) && new.contains("id=\"Driver_Zara\"><Variants><variant skeleton=\"female\" cullslots=\"Hat\">"));
        assert_eq!(bare(&new, "Driver_Angelo", "male").unwrap(), new, "twice is the same");
        assert!(bare(&list, "Driver_Angelo", "female").unwrap().contains(&format!("skeleton=\"female\" cullslots=\"{WORN}\"/>")) && bare(&list, "Driver_X", "male").is_err());
    }
}
