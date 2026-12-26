//! Changing the animations of a car: doors, hood, wing and suspension in `carclips_*.clipd`.
//! Everything that is not changed keeps its bytes. After the Forza Mod Tool by JXRDN and Draff.

use crate::{Error, Result, err};
use forzacreator_acl::{Samples, Transform};
use glam::{EulerRot, Quat, Vec3};

const MAGIC: [u8; 4] = [0xCC, 0x14, 0xA4, 0xB1];
const HEADER: usize = 12;
const ANIMATION: u64 = 0xEAA0_9FC7_E4E9_009E;
const DATA: u64 = 0xCBE9_77A8_5A54_EB5E;

/// Suspension animations that hide the ride height and track width of the database
pub const SUSPENSION: [(&str, &str); 6] = [
    ("d214e3d7", "suspension front left"),
    ("b627e3e3", "suspension rear left"),
    ("14022d08", "suspension front right"),
    ("98e22cf4", "suspension rear right"),
    ("d1f59988", "steering front left"),
    ("4f6d5098", "steering front right"),
];
const PARTS: [&str; 14] = [
    "doorlf", "doorrf", "doorlr", "doorrr", "hood", "trunk", "wing", "spoiler", "deck", "boot", "headlightl", "headlightr", "roof", "targa",
];

#[derive(Debug, Clone, PartialEq)]
struct Node {
    kind: [u8; 8],
    data: Vec<u8>,
}

/// One animation of the file
#[derive(Debug, Clone, PartialEq)]
pub struct Channel {
    key: Node,
    curve: Node,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Clips {
    header: Vec<u8>,
    /// Objects in front of the one with the animations
    before: Vec<Node>,
    kind: [u8; 8],
    /// Size and number of the animations
    count: Node,
    channels: Vec<Channel>,
    trailer: Vec<u8>,
    size: usize,
}

/// Four bytes of the 32 bit FNV-1a hash, as the file has them
pub fn id_of(name: &str) -> String {
    let hash = name.to_lowercase().bytes().fold(0x811C_9DC5u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193));
    hex(&hash.to_le_bytes())
}

fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn label(id: &str) -> String {
    match id {
        "5a0ce0f3" => return "speedometer".into(),
        "776a27c9" => return "tachometer".into(),
        _ => {}
    }
    if let Some(known) = SUSPENSION.iter().find(|s| s.0 == id) {
        return known.1.into();
    }
    let names = PARTS.iter().flat_map(|p| [format!("{p}_open"), format!("{p}_close")]);
    names.into_iter().find(|n| id_of(n) == id).unwrap_or_else(|| id.into())
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(*data.get(at..)?.first_chunk()?))
}

fn node(data: &[u8], at: usize) -> Option<(Node, usize)> {
    let end = at.checked_add(HEADER)?.checked_add(u32_at(data, at)? as usize)?;
    let kind = *data.get(at + 4..)?.first_chunk()?;
    Some((Node { kind, data: data.get(at + HEADER..end)?.to_vec() }, end))
}

fn nodes(data: &[u8]) -> Option<Vec<Node>> {
    let (mut list, mut at) = (Vec::new(), 0);
    while at < data.len() {
        let (node, end) = node(data, at)?;
        list.push(node);
        at = end;
    }
    Some(list)
}

impl Node {
    fn write(&self, out: &mut Vec<u8>) {
        out.extend((self.data.len() as u32).to_le_bytes());
        out.extend(self.kind);
        out.extend(&self.data);
    }
}

impl Channel {
    pub fn id(&self) -> String {
        hex(&self.key.data)
    }
    pub fn size(&self) -> usize {
        self.curve.data.len()
    }
}

impl Clips {
    pub fn parse(data: &[u8]) -> Result<Self> {
        if !data.starts_with(&MAGIC) {
            return err("This is not a clipd file");
        }
        // The length of the header is in the file; other versions are searched for.
        let known = u32_at(data, 5).map(|n| n as usize + 9).filter(|n| (8..data.len()).contains(n));
        let found = known.into_iter().chain(8..64.min(data.len())).find_map(|start| Self::parse_at(data, start));
        found.ok_or_else(|| Error("The animations of this file have an unknown layout".into()))
    }

    fn parse_at(data: &[u8], start: usize) -> Option<Self> {
        let (mut roots, mut at) = (Vec::new(), start);
        while at + HEADER <= data.len() && !data[at..].starts_with(&MAGIC) && u32_at(data, at)? != 0 {
            let Some((node, end)) = node(data, at) else { break };
            roots.push(node);
            at = end;
        }
        let rest = &data[at..];
        let used = rest.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
        let clean = rest[..used].strip_prefix(&MAGIC).unwrap_or(&rest[..used]).iter().all(|b| *b == 0);
        let last = roots.pop().filter(|_| clean)?;
        let mut inner = nodes(&last.data)?.into_iter();
        let count = inner.next().filter(|c| c.data.len() >= 8)?;
        let inner: Vec<Node> = inner.collect();
        let channels: Vec<Channel> =
            inner.as_chunks::<2>().0.iter().map(|[key, curve]| Channel { key: key.clone(), curve: curve.clone() }).collect();
        let whole = inner.len() % 2 == 0 && channels.iter().all(|c| c.key.data.len() == 4);
        (whole && u32_at(&count.data, 4)? as usize == channels.len()).then(|| Self {
            header: data[..start].to_vec(),
            before: roots,
            kind: last.kind,
            count,
            channels,
            trailer: rest[..used].to_vec(),
            size: data.len(),
        })
    }

    pub fn write(&self) -> Vec<u8> {
        let mut inner = Vec::new();
        let mut count = self.count.clone();
        let channels: usize = self.channels.iter().map(|c| HEADER * 2 + c.key.data.len() + c.curve.data.len()).sum();
        let length = HEADER + count.data.len() + channels;
        // The game compares this size; with a wrong one the car does not appear.
        count.data[..4].copy_from_slice(&(length as u32).wrapping_sub(16).to_le_bytes());
        count.data[4..8].copy_from_slice(&(self.channels.len() as u32).to_le_bytes());
        count.write(&mut inner);
        for channel in &self.channels {
            channel.key.write(&mut inner);
            channel.curve.write(&mut inner);
        }
        let mut out = self.header.clone();
        self.before.iter().for_each(|n| n.write(&mut out));
        Node { kind: self.kind, data: inner }.write(&mut out);
        out.extend(&self.trailer);
        let size = if out.len() > self.size { out.len().next_power_of_two().max(0x1000) } else { self.size };
        out.resize(size, 0);
        out
    }

    pub fn channels(&self) -> &[Channel] {
        &self.channels
    }
    pub fn find(&self, id: &str) -> Option<&Channel> {
        self.channels.iter().find(|c| c.id() == id)
    }

    /// Gives a channel the animation of another one.
    pub fn swap(&mut self, id: &str, donor: &Channel) -> Result<()> {
        let Some(channel) = self.channels.iter_mut().find(|c| c.id() == id) else { return err("The car does not have this animation") };
        let mut data = donor.curve.data.clone();
        // The animation names its channel once more near its end.
        if donor.key.data != channel.key.data
            && let Some(at) = data.windows(4).rposition(|w| w == donor.key.data)
        {
            data[at..at + 4].copy_from_slice(&channel.key.data);
        }
        channel.curve = Node { kind: donor.curve.kind, data };
        Ok(())
    }

    /// Front or rear doors of another car. Rear doors use the front ones if the other car has only these.
    pub fn swap_doors(&mut self, donor: &Clips, rear: bool) -> Result<usize> {
        let sides = if rear { ["doorlr", "doorrr"] } else { ["doorlf", "doorrf"] };
        let mut done = 0;
        for (side, front) in sides.into_iter().zip(["doorlf", "doorrf"]) {
            for way in ["open", "close"] {
                let id = id_of(&format!("{side}_{way}"));
                let from = donor.find(&id).or_else(|| donor.find(&id_of(&format!("{front}_{way}"))));
                if let Some(from) = from.filter(|_| self.find(&id).is_some()) {
                    self.swap(&id, from)?;
                    done += 1;
                }
            }
        }
        if done == 0 { err("One of the cars does not have these door animations") } else { Ok(done) }
    }

    /// Adds animations the file does not have. Returns their number.
    pub fn add(&mut self, donor: &Clips, ids: &[String]) -> usize {
        let before = self.channels.len();
        for id in ids {
            if self.find(id).is_none()
                && let Some(channel) = donor.find(id)
            {
                self.channels.push(channel.clone());
            }
        }
        self.channels.len() - before
    }

    pub fn remove(&mut self, ids: &[String]) -> Result<usize> {
        let kept: Vec<Channel> = self.channels.iter().filter(|c| !ids.contains(&c.id())).cloned().collect();
        if kept.is_empty() {
            return err("At least one animation has to stay");
        }
        let removed = self.channels.len() - kept.len();
        self.channels = kept;
        Ok(removed)
    }

    /// Moves and turns one bone of an animation, by one amount at the start and another at the end.
    pub fn shift(&mut self, id: &str, track: usize, shift: &Shift) -> Result<()> {
        let Some(channel) = self.channels.iter_mut().find(|c| c.id() == id) else { return err("The car does not have this animation") };
        let motion = Motion::read(channel)?;
        let samples = &motion.samples;
        if track >= samples.tracks || samples.count < 2 {
            return err("The animation is too short to change its ends");
        }
        let last = (samples.count - 1) as f32;
        let mut rows = samples.rows.clone();
        for (i, row) in rows.iter_mut().skip(track).step_by(samples.tracks).enumerate() {
            let part = i as f32 / last;
            let place = Vec3::from(row.translation) + shift.position[0].lerp(shift.position[1], part);
            let [from, to] = shift.rotation.map(turn);
            row.translation = place.to_array();
            row.rotation = (from.slerp(to, part) * Quat::from_array(row.rotation)).normalize().to_array();
        }
        let packed = forzacreator_acl::write(samples.tracks, last / motion.duration, &rows);
        if packed.is_empty() {
            return err("The animation cannot be packed");
        }
        let again = forzacreator_acl::read(&packed).map_err(Error)?;
        let near = |a: &Transform, b: &Transform| {
            let turned = Quat::from_array(a.rotation).normalize().dot(Quat::from_array(b.rotation).normalize()).abs();
            Vec3::from(a.translation).distance(b.translation.into()) < 0.005 && turned > 0.999
        };
        if (again.tracks, again.count) != (samples.tracks, samples.count) || !rows.iter().zip(&again.rows).all(|(a, b)| near(a, b)) {
            return err("The packed animation differs too much from the wanted one, so nothing was changed");
        }
        channel.curve.data = motion.with(&packed);
        Ok(())
    }
}

/// Meters and degrees at the start and at the end
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shift {
    pub position: [Vec3; 2],
    pub rotation: [Vec3; 2],
}

fn turn(degrees: Vec3) -> Quat {
    let r = degrees.map(f32::to_radians);
    Quat::from_euler(EulerRot::YXZ, r.y, r.x, r.z)
}

/// The packed animation inside a channel, with everything around it
#[derive(Debug, Clone)]
pub struct Motion {
    outer: Vec<Vec<u8>>,
    middle: Vec<Vec<u8>>,
    inner: Vec<Vec<u8>>,
    pub samples: Samples,
    pub bones: Vec<u64>,
    pub duration: f32,
}

fn fields(data: &[u8]) -> Option<Vec<Vec<u8>>> {
    let (mut list, mut at) = (Vec::new(), 0);
    while at < data.len() {
        let size = u32_at(data, at)? as usize;
        list.push(data.get(at + 4..(at + 4).checked_add(size)?)?.to_vec());
        at += 4 + size;
    }
    Some(list)
}

fn object(data: &[u8], kind: u64) -> Option<Vec<Vec<u8>>> {
    let (node, end) = node(data, 0)?;
    (end == data.len() && node.kind == kind.to_le_bytes()).then(|| fields(&node.data))?
}

fn join(fields: &[Vec<u8>]) -> Vec<u8> {
    fields.iter().flat_map(|f| [&(f.len() as u32).to_le_bytes()[..], f].concat()).collect()
}

fn wrap(kind: u64, fields: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    Node { kind: kind.to_le_bytes(), data: join(fields) }.write(&mut out);
    out
}

impl Motion {
    pub fn read(channel: &Channel) -> Result<Self> {
        let unknown = || Error("This animation has a layout whose ends cannot be changed".into());
        let outer = fields(&channel.curve.data).filter(|o| !o.is_empty()).ok_or_else(unknown)?;
        let middle = object(&outer[0], ANIMATION).filter(|m| !m.is_empty()).ok_or_else(unknown)?;
        let inner = object(&middle[0], DATA).filter(|i| i.len() >= 13).ok_or_else(unknown)?;
        let packed = inner[0].get(4..).filter(|p| u32_at(&inner[0], 0) == Some(p.len() as u32)).ok_or_else(unknown)?;
        let samples = forzacreator_acl::read(packed).map_err(Error)?;
        let bones: Vec<u64> = inner[6].get(4..).unwrap_or_default().as_chunks().0.iter().map(|b| u64::from_le_bytes(*b)).collect();
        let duration = u32_at(&inner[10], 0).map_or(0.0, f32::from_bits);
        if bones.len() != samples.tracks || !duration.is_finite() || duration <= 0.0 {
            return Err(unknown());
        }
        Ok(Self { outer, middle, inner, samples, bones, duration })
    }

    fn with(mut self, packed: &[u8]) -> Vec<u8> {
        self.inner[0] = [&(packed.len() as u32).to_le_bytes()[..], packed].concat();
        self.middle[0] = wrap(DATA, &self.inner);
        self.outer[0] = wrap(ANIMATION, &self.middle);
        join(&self.outer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(name: &str, height: f32) -> Channel {
        let row = |i: usize, t: usize| Transform { translation: [t as f32, height * i as f32, 0.0], rotation: [0.0, 0.0, 0.0, 1.0], scale: [1.0; 3] };
        let rows: Vec<Transform> = (0..11).flat_map(|i| (0..2).map(move |t| row(i, t))).collect();
        let packed = forzacreator_acl::write(2, 10.0, &rows);
        let bones = [&2u32.to_le_bytes()[..], &7u64.to_le_bytes(), &9u64.to_le_bytes()].concat();
        let mut inner = vec![Vec::new(); 13];
        inner[0] = [&(packed.len() as u32).to_le_bytes()[..], &packed].concat();
        (inner[6], inner[10]) = (bones, 1f32.to_le_bytes().to_vec());
        let id: Vec<u8> = (0..4).map(|i| u8::from_str_radix(&id_of(name)[i * 2..i * 2 + 2], 16).unwrap()).collect();
        let curve = join(&[wrap(ANIMATION, &[wrap(DATA, &inner)]), id.clone()]);
        Channel { key: Node { kind: [1; 8], data: id }, curve: Node { kind: [2; 8], data: curve } }
    }
    fn file(names: &[(&str, f32)]) -> Vec<u8> {
        let clips = Clips {
            header: [&MAGIC[..], &[1], &0u32.to_le_bytes()].concat(),
            before: vec![Node { kind: [5; 8], data: vec![1, 2, 3] }],
            kind: [3; 8],
            count: Node { kind: [4; 8], data: vec![0; 8] },
            channels: names.iter().map(|n| channel(n.0, n.1)).collect(),
            trailer: MAGIC.to_vec(),
            size: 0,
        };
        clips.write()
    }

    #[test]
    fn animations_move_between_cars() {
        let data = file(&[("doorlf_open", 0.1), ("doorrf_open", 0.1), ("doorlr_open", 0.1), ("hood_open", 0.1)]);
        let mut car = Clips::parse(&data).unwrap();
        assert_eq!(car.write(), data, "nothing changes on its own");
        assert_eq!(label(&car.channels()[3].id()), "hood_open");
        let donor = Clips::parse(&file(&[("doorlf_open", 0.3), ("doorrf_open", 0.3), ("wing_open", 0.3)])).unwrap();
        assert_eq!(car.swap_doors(&donor, false).unwrap(), 2);
        // The other car has no rear doors.
        assert_eq!(car.swap_doors(&donor, true).unwrap(), 1);
        assert_eq!(car.add(&donor, &[id_of("wing_open"), id_of("hood_open")]), 1);
        assert_eq!(car.remove(&[id_of("hood_open")]).unwrap(), 1);
        let again = Clips::parse(&car.write()).unwrap();
        let rear = again.find(&id_of("doorlr_open")).unwrap();
        assert!(rear.curve.data.ends_with(&rear.key.data), "the channel is named by its own id");
        assert_eq!(Motion::read(rear).unwrap().samples.rows[20].translation[1], 3.0);
        assert!(again.channels.len() == 4 && again.find(&id_of("wing_open")).is_some());
        let all: Vec<String> = again.channels().iter().map(Channel::id).collect();
        assert!(car.remove(&all).is_err());
        for cut in 0..data.len().min(300) {
            let _ = Clips::parse(&data[..cut]);
        }
    }

    #[test]
    fn ends_are_moved_and_turned() {
        let mut car = Clips::parse(&file(&[("doorlf_open", 0.1), ("hood_open", 0.1)])).unwrap();
        let other = car.channels()[1].clone();
        let shift = Shift { position: [Vec3::ZERO, Vec3::new(0.0, 0.0, 0.5)], rotation: [Vec3::ZERO, Vec3::new(0.0, 90.0, 0.0)] };
        car.shift(&id_of("doorlf_open"), 1, &shift).unwrap();
        let again = Clips::parse(&car.write()).unwrap();
        let motion = Motion::read(&again.channels()[0]).unwrap();
        let end = motion.samples.rows[21];
        assert!(Vec3::from(end.translation).distance(Vec3::new(1.0, 1.0, 0.5)) < 0.005, "{end:?}");
        assert!(Quat::from_array(end.rotation).dot(Quat::from_rotation_y(90f32.to_radians())).abs() > 0.999);
        assert!(motion.samples.rows[1].translation[2].abs() < 0.005);
        assert_eq!(motion.samples.rows[20].translation, [0.0, 1.0, 0.0], "the other bone stays");
        assert_eq!(again.channels()[1], other);
        assert!(car.shift(&id_of("doorlf_open"), 5, &shift).is_err());
    }
}
