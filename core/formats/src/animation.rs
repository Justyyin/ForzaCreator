//! Animations: clips and skeletons from clipd, skeld and gr2 files, and the pose they give a car.

mod bsi;
mod granny;
mod oodle;
mod oodle0;

use crate::{Result, bundle, err, model};
use glam::{Mat3, Mat4, Quat, Vec3};
use std::{collections::HashMap, sync::OnceLock};

/// A value over time: a B-spline of any degree. Without control points nothing changes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Curve {
    pub degree: usize,
    /// Values per control point
    pub width: usize,
    pub knots: Vec<f32>,
    pub controls: Vec<f32>,
}

#[derive(Debug, Clone, Default)]
pub struct Track {
    pub name: String,
    pub hash: u64,
    pub position: Curve,
    /// Quaternions x, y, z, w
    pub rotation: Curve,
    /// Scale of the axes, or a matrix with 9 values
    pub scale: Curve,
}

#[derive(Debug, Clone, Default)]
pub struct Clip {
    pub name: String,
    pub duration: f32,
    /// The tracks hold the difference to the resting pose, not places.
    pub additive: bool,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone)]
pub struct Bone {
    pub name: String,
    pub hash: u64,
    pub parent: Option<usize>,
    pub position: Vec3,
    pub rotation: Quat,
    /// Scale and shear
    pub shape: Mat3,
}

#[derive(Debug, Clone, Default)]
pub struct Skeleton {
    pub name: String,
    pub bones: Vec<Bone>,
}

/// What an animation file contains
#[derive(Debug, Clone, Default)]
pub struct Content {
    pub clips: Vec<Clip>,
    pub skeletons: Vec<Skeleton>,
    pub notes: Vec<String>,
}

pub const EXTENSIONS: [&str; 5] = ["clipd", "skeld", "gr2", "gsf", "modelbin"];

/// Reads a clipd, skeld or gr2 file, or the skeleton of a modelbin.
pub fn read(data: &[u8], name: &str) -> Result<Content> {
    let name = name.rsplit_once('.').map_or(name, |n| n.0);
    let mut content = match data.first_chunk::<4>().map(|b| u32::from_le_bytes(*b)) {
        Some(bsi::MAGIC) => bsi::read(data, name)?,
        Some(bundle::BUNDLE_TAG) => bsi::read_bundle(data, name)?,
        _ if granny::is_granny(data) => granny::read(data)?,
        _ => return err("This is not an animation file. Supported: clipd, skeld, gr2 and modelbin"),
    };
    if content.clips.is_empty() && content.skeletons.is_empty() {
        let reason = content.notes.first().map(|n| format!(": {n}")).unwrap_or_default();
        return err(format!("The file contains no animation and no skeleton{reason}"));
    }
    for clip in &mut content.clips {
        if clip.name.is_empty() {
            clip.name = name.into();
        }
    }
    Ok(content)
}

/// Hash the games use for the names of bones (FNV-1a, 64 bit)
pub fn name_hash(name: &str) -> u64 {
    name.bytes().fold(0xCBF2_9CE4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3))
}

/// Name of a clip or bone, if it is known
fn known_name(hash: u64) -> Option<&'static str> {
    static NAMES: OnceLock<HashMap<u64, &str>> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        let lines = include_str!("data/animation_names.txt").lines().filter(|l| !l.starts_with('#'));
        lines.filter_map(|l| l.split_once(' ')).filter_map(|(h, n)| Some((u64::from_str_radix(h, 16).ok()?, n))).collect()
    });
    names.get(&hash).copied()
}

impl Curve {
    pub fn is_still(&self) -> bool {
        self.width == 0 || self.controls.len() < self.width
    }

    /// Value at a time into `out`. Only call it for curves that are not still.
    pub fn at(&self, time: f32, out: &mut [f32]) {
        let width = self.width.min(out.len());
        let points = self.controls.len() / self.width;
        let control = |i: isize| {
            let start = i.clamp(0, points as isize - 1) as usize * self.width;
            &self.controls[start..start + width]
        };
        let Some((&first, &last)) = self.knots.first().zip(self.knots.last()) else {
            out[..width].copy_from_slice(control(0));
            return;
        };
        let time = time.clamp(first, last);
        let after = self.knots.partition_point(|k| *k <= time);
        if self.degree == 0 {
            out[..width].copy_from_slice(control(after as isize - 1));
            return;
        }
        let degree = self.degree.min(3);
        let end = after.clamp(1, self.knots.len().max(2) - 1) as isize;
        let knot = |i: isize| self.knots[i.clamp(0, self.knots.len() as isize - 1) as usize];
        // De Boor's algorithm
        let mut values = [[0.0f32; 9]; 4];
        for (i, value) in values.iter_mut().enumerate().take(degree + 1) {
            value[..width].copy_from_slice(control(end - degree as isize + i as isize));
        }
        for span in (1..=degree as isize).rev() {
            for i in 0..span {
                let (low, high) = (knot(end - span + i), knot(end + i));
                let part = if high - low > 1e-10 { (time - low) / (high - low) } else { 0.0 };
                let i = i as usize;
                for k in 0..width {
                    values[i][k] += (values[i + 1][k] - values[i][k]) * part;
                }
            }
        }
        out[..width].copy_from_slice(&values[0][..width]);
    }

    /// Quaternions of both signs mean the same turn. Neighbors get the same sign, so nothing spins the long way round.
    fn align(&mut self) {
        for i in 1..self.controls.len() / 4 {
            let (before, here) = self.controls.split_at_mut(i * 4);
            let dot: f32 = before[i * 4 - 4..].iter().zip(&*here).map(|(a, b)| a * b).sum();
            if dot < 0.0 {
                here[..4].iter_mut().for_each(|v| *v = -*v);
            }
        }
    }
}

impl Bone {
    fn new(name: String, hash: u64, parent: Option<usize>, local: Mat4) -> Self {
        let (_, rotation, position) = local.to_scale_rotation_translation();
        let rotation = if rotation.is_finite() { rotation.normalize() } else { Quat::IDENTITY };
        Self { name, hash, parent, position, rotation, shape: Mat3::from_quat(rotation.inverse()) * Mat3::from_mat4(local) }
    }
    fn local(&self) -> Mat4 {
        place(self.position, self.rotation, self.shape)
    }
}

fn place(position: Vec3, rotation: Quat, shape: Mat3) -> Mat4 {
    let mut matrix = Mat4::from_mat3(Mat3::from_quat(rotation) * shape);
    matrix.w_axis = position.extend(1.0);
    matrix
}

impl Skeleton {
    pub fn of_model(name: &str, bones: &[model::Bone]) -> Self {
        let list = bones.iter().enumerate().map(|(i, bone)| {
            let parent = usize::try_from(bone.parent).ok().filter(|p| *p < i);
            let local = parent.map_or(bone.world, |p| bones[p].world.inverse() * bone.world);
            Bone::new(bone.name.clone(), name_hash(&bone.name), parent, if local.is_finite() { local } else { bone.world })
        });
        Self { name: name.into(), bones: list.collect() }
    }
}

/// Names are written differently in models and animations: "boneDoorLF", "door_LF".
fn simple(name: &str) -> String {
    let name: String = name.chars().filter(|c| *c != '_').flat_map(char::to_lowercase).collect();
    match name.strip_prefix("bone") {
        Some(rest) if !rest.is_empty() => rest.into(),
        _ => name,
    }
}

/// A clip on the bones it moves
pub struct Rig {
    pub bones: Vec<Bone>,
    /// Bone of every track of the clip
    pub tracks: Vec<Option<usize>>,
    by_name: HashMap<String, usize>,
    /// The root stays in the middle, as animation files expect it.
    still_root: bool,
    /// Bones at the start of the clip, inverted
    start: Vec<Mat4>,
}

impl Rig {
    /// `linked` is a skeleton that belongs to the animation, `own` the one of the car.
    pub fn new(clip: &Clip, linked: Option<&Skeleton>, own: &Skeleton) -> Self {
        let mut bones = linked.unwrap_or(own).bones.clone();
        // Skeletons of animations only know hashes; the car knows the names.
        for bone in &mut bones {
            if let Some(same) = own.bones.iter().find(|b| b.hash == bone.hash) {
                bone.name.clone_from(&same.name);
            }
        }
        let mut by_name: HashMap<String, usize> = HashMap::new();
        let mut by_hash: HashMap<u64, usize> = HashMap::new();
        for (i, bone) in bones.iter().enumerate() {
            by_name.entry(simple(&bone.name)).or_insert(i);
            by_hash.entry(bone.hash).or_insert(i);
        }
        let find = |names: &HashMap<String, usize>, hashes: &HashMap<u64, usize>, track: &Track| {
            names.get(&simple(&track.name)).or_else(|| hashes.get(&track.hash)).copied()
        };
        if linked.is_some() {
            // Bones that only the car has hang on the closest bone that both know.
            let names: HashMap<String, usize> = own.bones.iter().enumerate().map(|(i, b)| (simple(&b.name), i)).collect();
            let hashes: HashMap<u64, usize> = own.bones.iter().enumerate().map(|(i, b)| (b.hash, i)).collect();
            let missing = clip.tracks.iter().filter(|t| find(&by_name, &by_hash, t).is_none());
            let mut missing: Vec<usize> = missing.filter_map(|t| find(&names, &hashes, t)).collect();
            missing.sort_unstable();
            missing.dedup();
            for i in missing {
                let mut parent = own.bones[i].parent;
                let known = loop {
                    let Some(p) = parent else { break None };
                    if let Some(found) = by_name.get(&simple(&own.bones[p].name)) {
                        break Some(*found);
                    }
                    parent = own.bones[p].parent;
                };
                by_name.insert(simple(&own.bones[i].name), bones.len());
                by_hash.insert(own.bones[i].hash, bones.len());
                bones.push(Bone { parent: known, ..own.bones[i].clone() });
            }
        }
        let tracks = clip.tracks.iter().map(|t| find(&by_name, &by_hash, t)).collect();
        let mut rig = Self { bones, tracks, by_name, still_root: linked.is_some(), start: Vec::new() };
        // Differences are meant for the resting car: such clips may start with an open hood.
        let still = Clip::default();
        rig.start = rig.pose(if clip.additive { &still } else { clip }, 0.0, None).into_iter().map(|m| m.inverse()).collect();
        rig
    }

    pub fn find(&self, bone: &str) -> Option<usize> {
        self.by_name.get(&simple(bone)).copied()
    }

    /// Bones in the space of the car. With `only`, a single track moves.
    pub fn pose(&self, clip: &Clip, time: f32, only: Option<usize>) -> Vec<Mat4> {
        let mut local: Vec<Option<Mat4>> = vec![None; self.bones.len()];
        for (i, (track, bone)) in clip.tracks.iter().zip(&self.tracks).enumerate() {
            let Some(bone) = bone.filter(|_| only.is_none_or(|o| o == i)) else { continue };
            if track.position.is_still() && track.rotation.is_still() && track.scale.is_still() {
                continue;
            }
            let rest = &self.bones[bone];
            let (mut position, mut rotation, mut shape) = (rest.position, rest.rotation, rest.shape);
            let mut v = [0.0; 9];
            if !track.position.is_still() {
                track.position.at(time, &mut v);
                position = if clip.additive { rest.position } else { Vec3::ZERO } + Vec3::new(v[0], v[1], v[2]);
            }
            if !track.rotation.is_still() {
                track.rotation.at(time, &mut v);
                rotation = Quat::from_xyzw(v[0], v[1], v[2], v[3]);
                rotation = if rotation.length_squared() > 1e-12 { rotation.normalize() } else { Quat::IDENTITY };
                if clip.additive {
                    rotation = rest.rotation * rotation;
                }
            }
            if !track.scale.is_still() && !clip.additive {
                track.scale.at(time, &mut v);
                // Rows of a matrix for row vectors are columns here.
                shape = match track.scale.width {
                    9 => Mat3::from_cols_array(&v),
                    1 => Mat3::from_diagonal(Vec3::splat(v[0])),
                    _ => Mat3::from_diagonal(Vec3::new(v[0], v[1], v[2])),
                };
            }
            local[bone] = Some(place(position, rotation, shape));
        }
        let mut world: Vec<Mat4> = Vec::with_capacity(self.bones.len());
        for (i, bone) in self.bones.iter().enumerate() {
            let parent = bone.parent.filter(|p| *p < i);
            let local = local[i].unwrap_or_else(|| {
                if parent.is_none() && self.still_root { Mat4::IDENTITY } else { bone.local() }
            });
            world.push(parent.map_or(local, |p| world[p] * local));
        }
        world
    }

    /// How far every bone has moved since the start of the clip
    pub fn motion(&self, pose: &[Mat4]) -> Vec<Mat4> {
        let moves = pose.iter().zip(&self.start).map(|(now, start)| *now * *start);
        moves.map(|m| if m.is_finite() { m } else { Mat4::IDENTITY }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bone(name: &str, parent: i16, at: Vec3) -> model::Bone {
        model::Bone { name: name.into(), parent, world: Mat4::from_translation(at) }
    }

    #[test]
    fn curves_pass_their_ends() {
        for degree in 0..=3 {
            let curve = Curve { degree, width: 1, knots: vec![0.0, 1.0, 2.0, 3.0], controls: vec![1.0, 2.0, 5.0, 4.0] };
            let at = |t: f32| {
                let mut v = [0.0];
                curve.at(t, &mut v);
                v[0]
            };
            assert_eq!((at(-1.0), at(0.0)), (1.0, 1.0));
            assert!((at(3.0) - 4.0).abs() < 1e-6 && (at(9.0) - 4.0).abs() < 1e-6, "degree {degree}");
            assert!((1.0..=5.0).contains(&at(1.5)));
        }
        let straight = Curve { degree: 1, width: 1, knots: vec![0.0, 1.0, 2.0], controls: vec![0.0, 2.0, 3.0] };
        let mut v = [0.0];
        straight.at(1.5, &mut v);
        assert_eq!(v[0], 2.5);
    }

    #[test]
    fn a_door_turns_around_its_hinge() {
        let own = Skeleton::of_model("car", &[bone("<root>", -1, Vec3::ZERO), bone("door_LF", 0, Vec3::new(1.0, 0.5, 1.0))]);
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let rotation = Curve { degree: 1, width: 4, knots: vec![0.0, 2.0], controls: vec![0.0, 0.0, 0.0, 1.0, 0.0, half, 0.0, half] };
        let track = Track { name: "boneDoorLF".into(), rotation, ..Track::default() };
        let clip = Clip { name: "open".into(), duration: 2.0, additive: false, tracks: vec![track, Track { name: "nothing".into(), ..Track::default() }] };
        let rig = Rig::new(&clip, None, &own);
        assert_eq!(rig.tracks, [Some(1), None]);
        let door = rig.find("DoorLF").unwrap();
        let start = rig.motion(&rig.pose(&clip, 0.0, None))[door];
        assert!(start.abs_diff_eq(Mat4::IDENTITY, 1e-6));
        let open = rig.motion(&rig.pose(&clip, 2.0, None))[door];
        let hinge = Vec3::new(1.0, 0.5, 1.0);
        assert!(open.transform_point3(hinge).abs_diff_eq(hinge, 1e-5));
        assert!(open.transform_point3(hinge - Vec3::Z).abs_diff_eq(hinge - Vec3::X, 1e-5));
        // A filter for another track keeps the door closed.
        assert!(rig.motion(&rig.pose(&clip, 2.0, Some(1)))[door].abs_diff_eq(Mat4::IDENTITY, 1e-6));
        // With a skeleton that does not know the door, it hangs on the bones both have.
        let linked = Skeleton { name: "s".into(), bones: vec![own.bones[0].clone()] };
        let rig = Rig::new(&clip, Some(&linked), &own);
        assert_eq!((rig.bones.len(), rig.tracks[0]), (2, Some(1)));
    }

    #[test]
    fn clips_of_differences_start_from_the_resting_car() {
        let hinge = Vec3::new(0.0, 0.7, 0.7);
        let own = Skeleton::of_model("car", &[bone("root", -1, Vec3::ZERO), bone("boneHood", 0, hinge)]);
        let half = std::f32::consts::FRAC_1_SQRT_2;
        // The clip closes the hood: it is open at the start, and its place is no difference at all.
        let rotation = Curve { degree: 1, width: 4, knots: vec![0.0, 1.0], controls: vec![-half, 0.0, 0.0, half, 0.0, 0.0, 0.0, 1.0] };
        let position = Curve { degree: 1, width: 3, knots: vec![0.0, 1.0], controls: vec![0.0; 6] };
        let track = Track { name: "boneHood".into(), position, rotation, ..Track::default() };
        let clip = Clip { name: "close".into(), duration: 1.0, additive: true, tracks: vec![track] };
        let rig = Rig::new(&clip, None, &own);
        let at = |time| rig.motion(&rig.pose(&clip, time, None))[1];
        assert!(at(1.0).abs_diff_eq(Mat4::IDENTITY, 1e-5));
        assert!(at(0.0).transform_point3(hinge).abs_diff_eq(hinge, 1e-5));
        assert!(at(0.0).transform_point3(hinge + Vec3::Z).abs_diff_eq(hinge + Vec3::Y, 1e-5));
    }

    #[test]
    fn names_are_found_by_hash() {
        assert_eq!(known_name(name_hash("anchor_brake")), Some("anchor_brake"));
        assert_eq!(known_name(0x426B_4366_8313_948B), Some("<root>"));
        assert!(read(b"nothing at all", "x.clipd").is_err());
    }
}
