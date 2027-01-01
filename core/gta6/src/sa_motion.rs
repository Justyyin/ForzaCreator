//! Movements from a model file (.glb, .gltf, .fbx) for the people of San Andreas and MTA.

use crate::{garment::{Joint, finger, joint}, motion::{self, Motion}};
use anyhow::{Context, Result, ensure};
use sixng_core::{drawable::Bone, meta7a::joaat, pedskel::PedSkeleton};
use std::{collections::HashMap, path::Path};
use torqsmith_formats::{
    geometry::Geometry,
    glam::{Mat4, Quat, Vec3},
    gtasa::{dff::{Dff, Frame}, ifp::{self, Clip, Key, Track}},
};

/// The bones of a person, as its .dff has them
#[derive(Clone)]
pub struct Body {
    frames: Vec<Frame>,
    /// Number of the bone for each frame that is one
    ids: Vec<Option<i32>>,
}

/// A name as it is compared: small letters, without the maker's word in front
fn plain(name: &str) -> String {
    let n: String = name.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect();
    n.trim_start_matches("bip01").to_owned()
}

fn skel(j: Joint, side: usize) -> String {
    let s = ["", "L_", "R_"][side.min(2)];
    match j {
        Joint::Hips => "SKEL_Pelvis".into(),
        Joint::Spine => "SKEL_Spine0".into(),
        Joint::Neck => "SKEL_Neck_1".into(),
        Joint::Head => "SKEL_Head".into(),
        Joint::Clavicle => format!("SKEL_{s}Clavicle"),
        Joint::Arm => format!("SKEL_{s}UpperArm"),
        Joint::Forearm => format!("SKEL_{s}Forearm"),
        Joint::Hand => format!("SKEL_{s}Hand"),
        Joint::Thigh => format!("SKEL_{s}Thigh"),
        Joint::Calf => format!("SKEL_{s}Calf"),
        Joint::Foot => format!("SKEL_{s}Foot"),
        Joint::Toe => format!("SKEL_{s}Toe0"),
    }
}

impl Body {
    pub fn of(dff: &Dff) -> Result<Self> {
        Self::new(dff.frames.clone())
    }

    fn new(frames: Vec<Frame>) -> Result<Self> {
        let ids: Vec<Option<i32>> = frames.iter().map(|f| ifp::BONES.iter().find(|b| plain(b.1) == plain(&f.name) || (b.0 == 0 && plain(&f.name) == "root")).map(|b| b.0)).collect();
        for (id, name) in [(0, "Normal"), (1, "Pelvis"), (22, "R UpperArm"), (32, "L UpperArm"), (41, "L Thigh"), (51, "R Thigh")] {
            ensure!(ids.contains(&Some(id)), "this is no person of San Andreas: the bone {name} is missing");
        }
        Ok(Self { frames, ids })
    }

    fn skeleton(&self) -> PedSkeleton {
        let bones: Vec<Bone> = self.frames.iter().enumerate().map(|(i, f)| {
            let (_, r, t) = f.local.to_scale_rotation_translation();
            let name = match self.ids[i] {
                Some(0) => "SKEL_ROOT".into(),
                Some(3) => "SKEL_Spine3".into(),
                Some(35) => "SKEL_L_Finger11".into(),
                Some(36) => "SKEL_L_Finger12".into(),
                Some(25) => "SKEL_R_Finger11".into(),
                Some(26) => "SKEL_R_Finger12".into(),
                Some(id) if id < 200 && !(6..=8).contains(&id) => joint(f.name.trim()).map_or_else(|| f.name.clone(), |(j, s)| skel(j, s)),
                _ => f.name.clone(),
            };
            Bone { index: i as u16, name, parent: f.parent.map(|p| p as u16), next_sibling: None, flags: 0, hash16: 0, rotation: r.to_array(), translation: t.to_array(), scale: [1.0; 3], bind_matrix: None, pivot: None, parent_hash: None }
        }).collect();
        let by_hash = bones.iter().enumerate().map(|(i, b)| (joaat(&b.name), i)).collect();
        PedSkeleton { source: String::new(), bones, by_hash }
    }

    /// The file's animation for this body. `place`: the root is written as its place, else as the way from where it stands.
    fn clip(&self, m: &Motion, own: &HashMap<String, String>, name: &str, place: bool) -> Result<Clip> {
        ensure!(!name.is_empty() && name.len() < 24 && name.is_ascii(), "the name of an animation has 1 to 23 letters");
        let skeleton = self.skeleton();
        let mut names = own.clone();
        let mut spine = Vec::new();
        for n in &m.nodes {
            if names.contains_key(&n.name) {
                continue;
            }
            match (finger(&n.name), joint(&n.name)) {
                (Some(f), _) => { names.insert(n.name.clone(), f); }
                (_, Some((Joint::Spine, _))) => spine.push(n.name.clone()),
                (_, Some((j, s))) => { names.insert(n.name.clone(), skel(j, s)); }
                _ => {}
            }
        }
        // two bones of the back here, often three or more in the file
        if let [first, rest @ ..] = spine.as_slice() {
            names.insert(first.clone(), "SKEL_Spine0".into());
            if let Some(last) = rest.last() {
                names.insert(last.clone(), "SKEL_Spine3".into());
            }
        }
        let out = motion::retarget(m, &names, &skeleton)?;
        let mut tracks: Vec<Track> = Vec::new();
        for (i, b) in skeleton.bones.iter().enumerate() {
            let (Some(id), Some(n)) = (self.ids[i], out.get(&joaat(&b.name))) else { continue };
            let Some((times, turns)) = &n.r else { continue };
            let rest = Vec3::from(b.translation);
            let mut keys: Vec<Key> = Vec::with_capacity(times.len());
            for (k, (time, r)) in times.iter().zip(turns).enumerate() {
                let at = n.t.as_ref().map_or(Vec3::ZERO, |t| Vec3::new(t.1[k][0], t.1[k][1], t.1[k][2]) - if place { Vec3::ZERO } else { rest });
                let mut turn = Quat::from_array(*r);
                if keys.last().is_some_and(|k| k.turn.dot(turn) < 0.0) {
                    turn = -turn;
                }
                keys.push(Key { time: *time, turn, at });
            }
            let (_, bone) = ifp::BONES.iter().find(|b| b.0 == id).context("unknown bone")?;
            tracks.push(Track { bone: (*bone).into(), id, moves: id == 0, keys });
        }
        tracks.sort_by_key(|t| t.id);
        Ok(Clip { name: name.into(), tracks })
    }

    /// Whether the root of these animations is written as its place in the body; `None` when that cannot be told
    pub fn written_as_place(&self, clips: &[Clip]) -> Option<bool> {
        let i = self.ids.iter().position(|i| *i == Some(0))?;
        let rest = self.frames[i].local.w_axis.z;
        let mut z: Vec<f32> = clips.iter().flat_map(|c| &c.tracks).filter(|t| t.id == 0 && t.moves).filter_map(|t| t.keys.first()).map(|k| k.at.z).collect();
        if z.len() < 3 || rest.abs() < 0.2 {
            return None;
        }
        z.sort_by(f32::total_cmp);
        let middle = z[z.len() / 2];
        Some((middle - rest).abs() < middle.abs())
    }

    /// Where the bones are at a time, as sticks to look at
    pub fn sticks(&self, clip: Option<&Clip>, time: f32, place: bool) -> Geometry {
        let mut world: Vec<Mat4> = Vec::with_capacity(self.frames.len());
        for (i, f) in self.frames.iter().enumerate() {
            let mut local = f.local;
            // by number, or by name when the number says nothing
            let track = clip.and_then(|c| c.tracks.iter().find(|t| if t.id >= 0 { Some(t.id) == self.ids[i] } else { plain(&t.bone) == plain(&f.name) }));
            if let Some(k) = track.and_then(|t| t.at(time).map(|k| (k, t.moves))) {
                let rest = local.w_axis.truncate();
                let at = match (k.1, place) { (false, _) => rest, (true, true) => k.0.at, (true, false) => rest + k.0.at };
                local = Mat4::from_rotation_translation(k.0.turn.normalize(), at);
            }
            let above = f.parent.filter(|p| *p < i).map_or(Mat4::IDENTITY, |p| world[p]);
            world.push(above * local);
        }
        let mut out = Geometry::default();
        for (i, f) in self.frames.iter().enumerate() {
            let (Some(id), Some(p)) = (self.ids[i], f.parent.filter(|p| *p < i && self.ids[*p].is_some_and(|i| i > 0))) else { continue };
            if (6..=8).contains(&id) || id > 200 {
                continue;
            }
            let wide = match id { 2..=3 => 0.13, 4..=5 => 0.06, 41..=43 | 51..=53 => 0.065, 25..=26 | 35..=36 => 0.02, _ => 0.045 };
            stick(&mut out, world[p].w_axis.truncate(), world[i].w_axis.truncate(), wide);
            if id == 5 {
                let at = world[i].w_axis.truncate();
                let up = world[i].transform_vector3(world[i].inverse().transform_vector3(at - world[p].w_axis.truncate())).normalize_or(Vec3::Z);
                stick(&mut out, at, at + up * 0.2, 0.1);
            }
        }
        out
    }
}

/// A box from one place to another. Places are turned for the stage: y is up there.
fn stick(g: &mut Geometry, a: Vec3, b: Vec3, wide: f32) {
    let turn = |v: Vec3| Vec3::new(v.x, v.z, -v.y);
    let (a, b) = (turn(a), turn(b));
    let Some(along) = (b - a).try_normalize() else { return };
    let side = along.any_orthonormal_vector() * wide;
    let other = along.cross(side.normalize()) * wide;
    let corners = [-side - other, side - other, side + other, -side + other];
    let all: Vec<Vec3> = corners.iter().map(|c| a + *c).chain(corners.iter().map(|c| b + *c)).collect();
    for f in [[0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7], [3, 2, 1, 0], [4, 5, 6, 7]] {
        let base = g.positions.len() as u32;
        let n = (all[f[1]] - all[f[0]]).cross(all[f[2]] - all[f[0]]).normalize_or(Vec3::Y);
        for k in f {
            g.positions.push(all[k]);
            g.normals.push(n);
        }
        g.indices.extend([0, 1, 2, 0, 2, 3].map(|k| base + k));
    }
}

/// Animations in a model file with their seconds
pub fn animations(file: &Path) -> Result<Vec<(String, f32)>> {
    Ok(motion::read(file, None)?.animations)
}

/// Reads an animation of a model file for a body. `names` tells bones that were not recognised: the file's, then the game's.
pub fn convert(file: &Path, animation: Option<&str>, body: &Body, names: &HashMap<String, String>, name: &str, place: bool) -> Result<Clip> {
    body.clip(&motion::read(file, animation)?, names, name, place)
}

#[cfg(any(test, feature = "samples"))]
pub mod samples {
    use super::*;

    /// A person with the bones of San Andreas and some turned axes, as the game has them
    pub fn body() -> Body {
        let mut frames = vec![Frame { name: "ped".into(), parent: None, local: Mat4::IDENTITY }];
        let mut world = vec![Mat4::IDENTITY];
        for (name, parent, at) in [
            ("Normal", 0, [0.0, 0.0, 0.0]), ("Pelvis", 1, [0.0, 0.0, 0.0]), (" Spine", 2, [0.0, 0.0, 0.1]), (" Spine1", 3, [0.0, 0.0, 0.3]), (" Neck", 4, [0.0, 0.0, 0.5]), (" Head", 5, [0.0, 0.0, 0.6]),
            ("Bip01 L Clavicle", 4, [-0.03, 0.0, 0.45]), (" L UpperArm", 7, [-0.18, 0.0, 0.45]), (" L ForeArm", 8, [-0.45, 0.0, 0.45]), (" L Hand", 9, [-0.7, 0.0, 0.45]),
            ("Bip01 R Clavicle", 4, [0.03, 0.0, 0.45]), (" R UpperArm", 11, [0.18, 0.0, 0.45]), (" R ForeArm", 12, [0.45, 0.0, 0.45]), (" R Hand", 13, [0.7, 0.0, 0.45]),
            (" L Thigh", 2, [-0.1, 0.0, -0.05]), (" L Calf", 15, [-0.1, 0.0, -0.5]), (" L Foot", 16, [-0.1, 0.0, -0.95]), (" R Thigh", 2, [0.1, 0.0, -0.05]), (" R Calf", 18, [0.1, 0.0, -0.5]), (" R Foot", 19, [0.1, 0.0, -0.95]),
        ] {
            let i = world.len() as f32;
            let w = Mat4::from_rotation_translation(Quat::from_rotation_x(i * 0.7) * Quat::from_rotation_z(i * 1.1), Vec3::from(at));
            frames.push(Frame { name: name.into(), parent: Some(parent), local: world[parent].inverse() * w });
            world.push(w);
        }
        Body::new(frames).unwrap()
    }

    /// A wave of the right arm with other axes and names, twice as tall
    pub fn wave() -> Clip {
        tests_motion(&body())
    }

    fn tests_motion(b: &Body) -> Clip {
        b.clip(&motion_of(b), &HashMap::new(), "wave", false).unwrap()
    }

    pub(super) fn motion_of(b: &Body) -> Motion {
        let names = ["Hips", "-", "-", "Spine", "Spine2", "Neck", "Head", "LeftShoulder", "LeftArm", "LeftForeArm", "LeftHand", "RightShoulder", "RightArm", "RightForeArm", "RightHand", "LeftUpLeg", "LeftLeg", "LeftFoot", "RightUpLeg", "RightLeg", "RightFoot"];
        let mut world: Vec<Mat4> = Vec::new();
        for f in &b.frames {
            world.push(f.parent.map_or(Mat4::IDENTITY, |p| world[p]) * f.local);
        }
        // no turned axes in the file, twice the size
        let at: Vec<Vec3> = world.iter().map(|w| w.w_axis.truncate() * 2.0).collect();
        let mut nodes = Vec::new();
        for i in 2..b.frames.len() {
            let parent = b.frames[i].parent.unwrap();
            let above = if parent < 2 { Vec3::ZERO } else { at[parent] };
            let name = if i == 2 { "mixamorig:Hips".to_owned() } else { format!("mixamorig:{}", names[i]) };
            let up = names[i] == "RightForeArm";
            let rk = up.then(|| (vec![0.0, 0.5, 1.0], [0.0f32, 1.5, 0.0].map(|a| Quat::from_rotation_y(-a).to_array()).to_vec()));
            let tk = (i == 2).then(|| (vec![0.0, 1.0], vec![[0.0, 0.0, 0.0, 0.0], [0.0, 2.0, 0.0, 0.0]]));
            nodes.push(motion::Node { name, parent: (parent >= 2).then(|| parent - 2), t: (at[i] - above).to_array(), r: [0.0, 0.0, 0.0, 1.0], s: [1.0; 3], tk, rk });
        }
        Motion { nodes, animations: vec![("wave".into(), 1.0)], name: "wave".into(), seconds: 1.0, fbx: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn places(b: &Body, c: Option<&Clip>, t: f32) -> HashMap<i32, Vec3> {
        let mut world: Vec<Mat4> = Vec::new();
        for (i, f) in b.frames.iter().enumerate() {
            let mut l = f.local;
            if let Some(k) = c.and_then(|c| c.tracks.iter().find(|t| Some(t.id) == b.ids[i])).and_then(|tr| tr.at(t)) {
                l = Mat4::from_rotation_translation(k.turn.normalize(), l.w_axis.truncate() + k.at);
            }
            world.push(f.parent.map_or(Mat4::IDENTITY, |p| world[p]) * l);
        }
        b.ids.iter().zip(world).filter_map(|(i, w)| Some(((*i)?, w.w_axis.truncate()))).collect()
    }

    #[test]
    fn a_movement_comes_over_to_other_bones() {
        let b = samples::body();
        let c = samples::wave();
        let (rest, start, middle, end) = (places(&b, None, 0.0), places(&b, Some(&c), 0.0), places(&b, Some(&c), 0.5), places(&b, Some(&c), 1.0));
        for (id, at) in &rest {
            assert!(at.distance(start[id]) < 2e-3, "{id}: {at} {}", start[id]);
        }
        // the lower arm points up now, the other one is where it was
        let arm = (middle[&24] - middle[&23]).normalize();
        assert!(arm.z > 0.9, "{arm}");
        assert!((middle[&34] - middle[&33]).normalize().x < -0.99);
        // two meters of someone twice as tall are one meter
        assert!((end[&1] - rest[&1]).distance(Vec3::Y) < 5e-3, "{}", end[&1] - rest[&1]);
        // and through the file of the game
        let p = ifp::Package { name: "own".into(), clips: vec![c] };
        let back = ifp::Package::read(&p.write().unwrap()).unwrap();
        assert!(places(&b, Some(&back.clips[0]), 0.5)[&24].distance(middle[&24]) < 5e-3);
        assert!(!b.sticks(Some(&back.clips[0]), 0.3, false).positions.is_empty());
    }
}
