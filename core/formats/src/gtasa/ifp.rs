//! Animations of San Andreas and MTA (`.ifp`, ANP3): read, change and write. Written after the description on the GTAMods wiki.

use crate::{Result, err};
use glam::{Quat, Vec3};

#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    /// Seconds
    pub time: f32,
    /// As the file has it
    pub turn: Quat,
    /// Only of bones that move, mostly the root
    pub at: Vec3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub bone: String,
    pub id: i32,
    pub moves: bool,
    pub keys: Vec<Key>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub name: String,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Package {
    pub name: String,
    pub clips: Vec<Clip>,
}

/// Times are whole sixtieths of a second.
const STEP: f32 = 60.0;
const LONGEST: f32 = i16::MAX as f32 / STEP;

/// Bones of a person: number and name
pub const BONES: [(i32, &str); 32] = [
    (0, "Normal"), (1, "Pelvis"), (2, "Spine"), (3, "Spine1"), (4, "Neck"), (5, "Head"), (6, "Bip01 L Brow"), (7, "Bip01 R Brow"), (8, "Jaw"), (21, "Bip01 R Clavicle"), (22, "R UpperArm"), (23, "R ForeArm"), (24, "R Hand"),
    (25, "R Finger"), (26, "R Finger01"), (31, "Bip01 L Clavicle"), (32, "L UpperArm"), (33, "L ForeArm"), (34, "L Hand"), (35, "L Finger"), (36, "L Finger01"), (41, "L Thigh"), (42, "L Calf"), (43, "L Foot"), (44, "L Toe0"),
    (51, "R Thigh"), (52, "R Calf"), (53, "R Foot"), (54, "R Toe0"), (201, "Belly"), (301, "R breast"), (302, "L breast"),
];

impl Package {
    pub fn read(d: &[u8]) -> Result<Self> {
        if d.get(..4) != Some(b"ANP3") {
            return err(if d.get(..4) == Some(b"ANPK") { "This is an .ifp of GTA III or Vice City. Only those of San Andreas are read" } else { "This is no .ifp of San Andreas" });
        }
        let mut p = 8;
        let mut take = |n: usize| -> Result<&[u8]> {
            let part = d.get(p..p + n).ok_or_else(|| crate::Error("The .ifp ends too early".into()))?;
            p += n;
            Ok(part)
        };
        let text = |b: &[u8]| super::latin(b.split(|c| *c == 0).next().unwrap_or(&[]));
        let int = |b: &[u8]| i32::from_le_bytes(b.try_into().expect("four bytes"));
        let count = |v: i32, most: usize| -> Result<usize> { usize::try_from(v).ok().filter(|n| *n <= most).ok_or_else(|| crate::Error("The .ifp is damaged".into())) };
        let name = text(take(24)?);
        let mut clips = Vec::new();
        for _ in 0..count(int(take(4)?), 20_000)? {
            let name = text(take(24)?);
            let bones = count(int(take(4)?), 2_000)?;
            take(8)?;
            let mut tracks = Vec::new();
            for _ in 0..bones {
                let bone = text(take(24)?);
                let moves = match int(take(4)?) { 3 => false, 4 => true, n => return err(format!("{name}: a kind of frame that is not known ({n})")) };
                let frames = count(int(take(4)?), 100_000)?;
                let id = int(take(4)?);
                let size = if moves { 16 } else { 10 };
                let keys = take(frames * size)?.chunks_exact(size).map(|k| {
                    let v = |i: usize| f32::from(i16::from_le_bytes([k[i * 2], k[i * 2 + 1]]));
                    Key { turn: Quat::from_xyzw(v(0), v(1), v(2), v(3)) / 4096.0, time: v(4) / STEP, at: if moves { Vec3::new(v(5), v(6), v(7)) / 1024.0 } else { Vec3::ZERO } }
                }).collect();
                tracks.push(Track { bone, id, moves, keys });
            }
            clips.push(Clip { name, tracks });
        }
        Ok(Self { name, clips })
    }

    pub fn write(&self) -> Result<Vec<u8>> {
        let text = |t: &str| -> Result<[u8; 24]> {
            if t.len() > 23 || !t.is_ascii() || t.is_empty() { return err(format!("\"{t}\": a name has up to 23 letters")); }
            let mut out = [0; 24];
            out[..t.len()].copy_from_slice(t.as_bytes());
            Ok(out)
        };
        let short = |v: f32, by: f32| ((v * by).round().clamp(-32768.0, 32767.0) as i16).to_le_bytes();
        let mut out = b"ANP3\0\0\0\0".to_vec();
        out.extend(text(&self.name)?);
        out.extend((self.clips.len() as i32).to_le_bytes());
        for c in &self.clips {
            if c.seconds() > LONGEST {
                return err(format!("{}: an animation can be {LONGEST:.0} seconds long", c.name));
            }
            out.extend(text(&c.name)?);
            let size: usize = c.tracks.iter().map(|t| t.keys.len() * if t.moves { 16 } else { 10 }).sum();
            for v in [c.tracks.len() as i32, size as i32, 1] {
                out.extend(v.to_le_bytes());
            }
            for t in &c.tracks {
                out.extend(text(&t.bone)?);
                for v in [if t.moves { 4 } else { 3 }, t.keys.len() as i32, t.id] {
                    out.extend(v.to_le_bytes());
                }
                for k in &t.keys {
                    k.turn.to_array().iter().for_each(|v| out.extend(short(*v, 4096.0)));
                    out.extend(short(k.time, STEP));
                    if t.moves {
                        k.at.to_array().iter().for_each(|v| out.extend(short(*v, 1024.0)));
                    }
                }
            }
        }
        let size = (out.len() - 8) as u32;
        out[4..8].copy_from_slice(&size.to_le_bytes());
        Ok(out)
    }
}

impl Clip {
    pub fn seconds(&self) -> f32 {
        self.tracks.iter().filter_map(|t| t.keys.last()).map(|k| k.time).fold(0.0, f32::max)
    }
    /// 2 is twice as fast
    pub fn faster(&mut self, by: f32) {
        self.tracks.iter_mut().flat_map(|t| &mut t.keys).for_each(|k| k.time /= by.max(0.01));
    }
    pub fn backwards(&mut self) {
        let end = self.seconds();
        for t in &mut self.tracks {
            t.keys.reverse();
            t.keys.iter_mut().for_each(|k| k.time = end - k.time);
        }
    }
    /// Keeps what lies between two times. Poses at both ends are made from those around them.
    pub fn cut(&mut self, from: f32, to: f32) {
        for t in &mut self.tracks {
            let (Some(a), Some(b)) = (t.at(from), t.at(to)) else { continue };
            let mut keys = vec![a];
            keys.extend(t.keys.iter().filter(|k| k.time > from + 0.5 / STEP && k.time < to - 0.5 / STEP).cloned());
            keys.push(b);
            keys.iter_mut().for_each(|k| k.time -= from);
            t.keys = keys;
        }
    }
    /// The end goes over into the start within some seconds, so that it can go round and round.
    pub fn round(&mut self, over: f32) {
        let end = self.seconds();
        for t in &mut self.tracks {
            let Some(first) = t.keys.first().cloned() else { continue };
            let start = end - over.clamp(1.0 / STEP, end.max(1.0 / STEP));
            for k in t.keys.iter_mut().filter(|k| k.time > start) {
                let s = ((k.time - start) / (end - start)).clamp(0.0, 1.0);
                k.turn = near(k.turn, first.turn).slerp(first.turn, s);
                k.at = k.at.lerp(first.at, s);
            }
        }
    }
    /// The person stays where it is; up and down stays.
    pub fn in_place(&mut self) {
        for t in self.tracks.iter_mut().filter(|t| t.moves) {
            let Some(first) = t.keys.first().map(|k| k.at) else { continue };
            t.keys.iter_mut().for_each(|k| (k.at.x, k.at.y) = (first.x, first.y));
        }
    }
}

/// The same turn on the side of another one
fn near(q: Quat, other: Quat) -> Quat {
    if q.dot(other) < 0.0 { -q } else { q }
}

impl Track {
    /// The pose at a time
    pub fn at(&self, time: f32) -> Option<Key> {
        let after = self.keys.iter().position(|k| k.time >= time);
        Some(match after {
            None => Key { time, ..self.keys.last()?.clone() },
            Some(0) => Key { time, ..self.keys[0].clone() },
            Some(n) => {
                let (a, b) = (&self.keys[n - 1], &self.keys[n]);
                let s = ((time - a.time) / (b.time - a.time).max(1e-6)).clamp(0.0, 1.0);
                Key { time, turn: near(a.turn, b.turn).slerp(b.turn, s), at: a.at.lerp(b.at, s) }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip() -> Clip {
        let key = |f: i16| Key { time: f32::from(f) / 60.0, turn: Quat::from_rotation_x(f32::from(f) * 0.01), at: Vec3::new(f32::from(f), 0.0, 1.0) / 64.0 };
        Clip { name: "walk".into(), tracks: vec![
            Track { bone: "Normal".into(), id: 0, moves: true, keys: (0..=60).step_by(10).map(key).collect() },
            Track { bone: "Head".into(), id: 5, moves: false, keys: [0, 60].map(|f| Key { at: Vec3::ZERO, ..key(f) }).to_vec() },
        ] }
    }

    #[test]
    fn animations_are_written_read_and_changed() {
        let p = Package { name: "own".into(), clips: vec![clip()] };
        let d = p.write().unwrap();
        let back = Package::read(&d).unwrap();
        assert_eq!(back.write().unwrap(), d, "byte for byte");
        assert!((back.clips[0].seconds() - 1.0).abs() < 1e-4 && (back.clips[0].tracks[0].keys[3].turn - p.clips[0].tracks[0].keys[3].turn).length() < 1e-3);
        let mut c = clip();
        c.faster(2.0);
        assert!((c.seconds() - 0.5).abs() < 1e-5);
        let mut c = clip();
        c.cut(0.25, 0.75);
        assert!((c.seconds() - 0.5).abs() < 1e-5 && c.tracks[1].keys.len() == 2 && (c.tracks[0].keys[0].at.x - 15.0 / 64.0).abs() < 1e-4);
        c.round(0.2);
        assert!((c.tracks[0].keys.last().unwrap().turn - c.tracks[0].keys[0].turn).length() < 1e-3);
        let mut c = clip();
        c.backwards();
        assert!(c.tracks[0].keys[0].time.abs() < 1e-6 && c.tracks[0].keys[0].at.x > 0.9);
        c.in_place();
        assert!(c.tracks[0].keys.iter().all(|k| k.at.x == c.tracks[0].keys[0].at.x));
        assert!(Package::read(&d[..60]).is_err() && Package::read(b"ANPK....").is_err());
        let long = Package { clips: vec![Clip { name: "x".repeat(30), tracks: vec![] }], ..p };
        assert!(long.write().is_err());
    }
}
