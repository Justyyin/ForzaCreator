//! gr2 files of older games: self-describing data in sections, also packed ones and those of consoles with swapped bytes.

use super::{Bone, Clip, Content, Curve, Skeleton, Track, name_hash, oodle, oodle0};
use crate::{Error, Result, err, reader::Reader};
use glam::{Mat3, Mat4, Quat, Vec3};
use std::{borrow::Cow, collections::HashMap};

const NARROW: [u8; 16] = [0x29, 0xDE, 0x6C, 0xC0, 0xBA, 0xA4, 0x53, 0x2B, 0x25, 0xF5, 0xB7, 0xA5, 0xF6, 0x66, 0xE2, 0xEE];
const WIDE: [u8; 16] = [0xE5, 0x9B, 0x49, 0x5E, 0x6F, 0x63, 0x1F, 0x14, 0x1E, 0x13, 0xEB, 0xA9, 0x90, 0xBE, 0xED, 0xC4];
const OLD: [u8; 16] = [0xB8, 0x67, 0xB0, 0xCA, 0xF8, 0x6D, 0xB1, 0x0F, 0x84, 0x72, 0x8C, 0x7E, 0x5E, 0x19, 0x00, 0x1E];
/// Files for the consoles with swapped bytes
const SWAPPED: [[u8; 16]; 2] = [
    [0x0E, 0x11, 0x95, 0xB5, 0x6A, 0xA5, 0xB5, 0x4B, 0xEB, 0x28, 0x28, 0x50, 0x25, 0x78, 0xB3, 0x04],
    [0x31, 0x95, 0xD4, 0xE3, 0x20, 0xDC, 0x4F, 0x62, 0xCC, 0x36, 0xD0, 0x3A, 0xB1, 0x82, 0xFF, 0x89],
];

/// Kinds of members
mod kind {
    pub const INLINE: u32 = 1;
    pub const REFERENCE: u32 = 2;
    pub const LIST: u32 = 3;
    pub const LIST_OF_REFERENCES: u32 = 4;
    pub const VARIANT: u32 = 5;
    pub const REMOVED: u32 = 6;
    pub const STRING: u32 = 8;
    pub const TRANSFORM: u32 = 9;
    pub const REAL32: u32 = 10;
    pub const EMPTY: u32 = 22;
}

type Place = (usize, usize);

struct File<'a> {
    sections: Vec<Cow<'a, [u8]>>,
    pointers: Vec<HashMap<usize, Place>>,
    pointer: usize,
    big: bool,
}

#[derive(Clone)]
struct Member {
    kind: u32,
    name: String,
    of: Option<Place>,
    width: usize,
}

/// Data with the list of its members
#[derive(Clone)]
struct Object<'a> {
    file: &'a File<'a>,
    members: Vec<Member>,
    at: Place,
}

pub fn is_granny(data: &[u8]) -> bool {
    data.first_chunk().is_some_and(|m| *m == NARROW || *m == WIDE || *m == OLD || swapped(m))
}

fn swapped(magic: &[u8; 16]) -> bool {
    let mut turned = *magic;
    turned.as_chunks_mut::<4>().0.iter_mut().for_each(|w| w.reverse());
    SWAPPED.iter().any(|s| s == magic || *s == turned)
}

pub fn read(data: &[u8]) -> Result<Content> {
    let magic = data.first_chunk::<16>().ok_or_else(|| Error("The file is too short".into()))?;
    let big = swapped(magic);
    let mut r = Reader::at(data, 20).big(big);
    let format = r.u32()?;
    // The older signatures do not tell the size of pointers for sure, so both are tried.
    let wide = |m: &[u8; 16]| *m == SWAPPED[1] || m.as_chunks::<4>().0.iter().zip(SWAPPED[1].as_chunks::<4>().0).all(|(a, b)| a.iter().eq(b.iter().rev()));
    let sizes = if *magic == WIDE || wide(magic) {
        vec![8]
    } else if big || format & 2 != 0 {
        vec![4, 8]
    } else {
        vec![8, 4]
    };
    // How packed data of consoles is turned around is not described for sure. Only the right order gives readable
    // names and lists, so all are tried.
    let orders: &[Order] = if big && is_packed(data)? { &[Order::Turned, Order::HeadTurned, Order::Plain] } else { &[Order::Plain] };
    let mut last = Ok(Content::default());
    for order in orders {
        for &pointer in &sizes {
            let new = content(data, pointer, big, *order);
            if new.as_ref().is_ok_and(|c| !c.clips.is_empty() || !c.skeletons.is_empty()) {
                return new;
            }
            if last.is_ok() {
                last = new;
            }
        }
    }
    if orders.len() > 1 {
        return err("The packed animation of this console could not be read in any known order");
    }
    last
}

/// Order of the bytes in packed data
#[derive(Clone, Copy, PartialEq)]
enum Order {
    Plain,
    /// Every four bytes are swapped.
    Turned,
    /// Only the settings at the start are swapped.
    HeadTurned,
}

impl Order {
    fn apply(self, data: &[u8]) -> Cow<'_, [u8]> {
        let count = match self {
            Self::Plain => return Cow::Borrowed(data),
            Self::Turned => data.len(),
            Self::HeadTurned => data.len().min(36),
        };
        let mut data = data.to_vec();
        if self == Self::Turned {
            data.resize(count.next_multiple_of(4), 0);
        }
        let count = count.next_multiple_of(4).min(data.len());
        data[..count].as_chunks_mut::<4>().0.iter_mut().for_each(|w| w.reverse());
        Cow::Owned(data)
    }
}

fn is_packed(data: &[u8]) -> Result<bool> {
    let mut r = Reader::at(data, 32 + 0x0C).big(true);
    let (sections, count) = (r.u32()? as usize, r.u32()?.min(64) as usize);
    let kind = |i: usize| Reader::at(data, (32 + i * 44).saturating_add(sections)).big(true).u32();
    Ok((0..count).any(|i| kind(i).is_ok_and(|k| k != 0)))
}

fn content(data: &[u8], pointer: usize, big: bool, order: Order) -> Result<Content> {
    const HEADER: usize = 32;
    let mut r = Reader::at(data, HEADER + 0x0C).big(big);
    let sections = r.u32()? as usize;
    let count = r.u32()? as usize;
    let mut place = || -> Result<Place> { Ok((r.u32()? as usize, r.u32()? as usize)) };
    let (types, root) = (place()?, place()?);
    if count == 0 || count > 64 {
        return err("The animation file is damaged");
    }
    let mut file = File { sections: Vec::new(), pointers: Vec::new(), pointer, big };
    let mut r = Reader::at(data, HEADER.saturating_add(sections)).big(big);
    for _ in 0..count {
        let v: Vec<u32> = (0..11).map(|_| r.u32()).collect::<Result<_>>()?;
        let (packed, start, size, full) = (v[0] & 3, v[1] as usize, v[2] as usize, v[3] as usize);
        let stored = if size == 0 { &[] } else { Reader::at(data, start).bytes(size)? };
        let stops = [v[5] as usize, v[6] as usize, full];
        file.sections.push(match packed {
            0 => Cow::Borrowed(stored),
            _ if size == 0 || size == full || full == 0 => Cow::Borrowed(stored),
            1 => Cow::Owned(oodle0::unpack(&order.apply(stored), stops)?),
            2 => Cow::Owned(oodle::unpack(&order.apply(stored), stops)?),
            _ => return err("The file is packed in a way that is not known"),
        });
        let mut pointers = HashMap::new();
        if v[8] > 0 {
            let mut list = Reader::new(Reader::at(data, v[7] as usize).bytes((v[8] as usize).saturating_mul(12))?).big(big);
            for _ in 0..v[8] {
                pointers.insert(list.u32()? as usize, (list.u32()? as usize, list.u32()? as usize));
            }
        }
        file.pointers.push(pointers);
    }

    let root = Object { members: file.members(types), file: &file, at: root };
    let mut content = Content::default();
    for skeleton in root.list("Skeletons") {
        let bones: Vec<Bone> = skeleton.list("Bones").iter().enumerate().map(|(i, b)| bone(b, i)).collect();
        if !bones.is_empty() {
            content.skeletons.push(Skeleton { name: skeleton.text("Name"), bones });
        }
    }
    for animation in root.list("Animations") {
        let duration = animation.number("Duration").unwrap_or(0.0);
        let step = animation.number("TimeStep").unwrap_or(0.0);
        let mut tracks = Vec::new();
        for track in animation.list("TrackGroups").iter().flat_map(|g| g.list("TransformTracks")) {
            let mut unknown = |name: &str, width: usize| {
                track.curve(name, width, step).unwrap_or_else(|format| {
                    let note = format!("Curves of the kind {format} are not known and stay still");
                    if !content.notes.contains(&note) {
                        content.notes.push(note);
                    }
                    Curve::default()
                })
            };
            let (position, mut rotation, scale) =
                (unknown("PositionCurve", 3), unknown("OrientationCurve", 4), unknown("ScaleShearCurve", 9));
            rotation.align();
            let name = track.text("Name");
            tracks.push(Track { hash: name_hash(&name), name, position, rotation, scale });
        }
        if !tracks.is_empty() {
            content.clips.push(Clip { name: animation.text("Name"), duration, additive: false, tracks });
        }
    }
    Ok(content)
}

fn bone(object: &Object, index: usize) -> Bone {
    let name = object.text("Name");
    let parent = object.find("ParentIndex").and_then(|(_, at)| object.reader(at).i32().ok());
    let parent = parent.and_then(|p| usize::try_from(p).ok()).filter(|p| *p < index);
    let local = object.find("LocalTransform").or_else(|| object.find("Transform")).filter(|m| m.0.kind == kind::TRANSFORM);
    let local = local.and_then(|(_, at)| transform(&mut object.reader(at)).ok()).unwrap_or(Mat4::IDENTITY);
    Bone::new(name.clone(), name_hash(&name), parent, local)
}

fn transform(r: &mut Reader) -> Result<Mat4> {
    let flags = r.u32()?;
    let (position, rotation) = (r.vec3()?, Quat::from_vec4(r.vec4()?));
    let shape = Mat3::from_cols(r.vec3()?, r.vec3()?, r.vec3()?);
    let on = |bit: u32| flags & bit != 0;
    let rotation = if on(2) && rotation.length_squared() > 1e-12 { rotation.normalize() } else { Quat::IDENTITY };
    let position = if on(1) { position } else { Vec3::ZERO };
    Ok(super::place(position, rotation, if on(4) { shape } else { Mat3::IDENTITY }))
}

impl File<'_> {
    fn section(&self, number: usize) -> &[u8] {
        self.sections.get(number).map_or(&[], |s| s)
    }

    fn follow(&self, (section, at): Place) -> Option<Place> {
        self.pointers.get(section)?.get(&at).copied()
    }

    fn text(&self, at: Place) -> String {
        let data = self.follow(at).and_then(|(section, at)| self.sections.get(section)?.get(at..)).unwrap_or_default();
        String::from_utf8_lossy(&data[..data.iter().position(|b| *b == 0).unwrap_or(0)]).into_owned()
    }

    fn members(&self, (section, at): Place) -> Vec<Member> {
        const MOST: usize = 256;
        // Kind, name, type of the content, width, three free numbers, one free pointer
        let size = if self.pointer == 8 { 44 } else { 32 };
        let mut members = Vec::new();
        let data = self.section(section);
        while members.len() < MOST {
            let start = at + members.len() * size;
            let mut r = Reader::at(data, start).big(self.big);
            let Ok(kind) = r.u32() else { break };
            if kind == 0 || r.remaining() + 4 < size {
                break;
            }
            let width = Reader::at(data, start + 4 + 2 * self.pointer).big(self.big).u32().unwrap_or(0) as usize;
            members.push(Member {
                kind,
                name: self.text((section, start + 4)),
                of: self.follow((section, start + 4 + self.pointer)),
                width: width.clamp(1, 1024),
            });
        }
        members
    }

    fn size(&self, member: &Member, depth: usize) -> usize {
        match member.kind {
            kind::INLINE => {
                let inner = member.of.filter(|_| depth < 8).map(|of| self.members(of)).unwrap_or_default();
                inner.iter().map(|m| self.size(m, depth + 1)).sum::<usize>().saturating_mul(member.width)
            }
            kind::REFERENCE | kind::STRING | kind::EMPTY => self.pointer,
            kind::LIST | kind::LIST_OF_REFERENCES => 4 + self.pointer,
            kind::VARIANT => 2 * self.pointer,
            kind::REMOVED => 0,
            kind::TRANSFORM => 68 * member.width,
            // Numbers with one and two bytes
            11..=14 => member.width,
            15..=18 | 21 => 2 * member.width,
            _ => 4 * member.width,
        }
    }
}

impl<'a> Object<'a> {
    fn data(&self) -> &'a [u8] {
        self.file.section(self.at.0)
    }
    fn reader(&self, at: usize) -> Reader<'a> {
        Reader::at(self.data(), at).big(self.file.big)
    }

    fn find(&self, name: &str) -> Option<(&Member, usize)> {
        let mut at = self.at.1;
        for member in &self.members {
            if member.name == name {
                return Some((member, at));
            }
            at += self.file.size(member, 0);
        }
        None
    }

    fn number(&self, name: &str) -> Option<f32> {
        self.find(name).and_then(|(_, at)| self.reader(at).f32().ok()).filter(|v| v.is_finite())
    }

    fn text(&self, name: &str) -> String {
        self.find(name).map(|(_, at)| self.file.text((self.at.0, at))).unwrap_or_default()
    }

    /// Number of elements and where they are
    fn elements(&self, name: &str) -> Option<(&Member, usize, Place)> {
        let (member, at) = self.find(name).filter(|m| matches!(m.0.kind, kind::LIST | kind::LIST_OF_REFERENCES))?;
        let count = self.reader(at).u32().ok()? as usize;
        let place = self.file.follow((self.at.0, at + 4))?;
        let room = self.file.sections.get(place.0)?.len().saturating_sub(place.1);
        (count > 0 && count <= room).then_some((member, count, place))
    }

    fn list(&self, name: &str) -> Vec<Object<'a>> {
        let Some((member, count, (section, at))) = self.elements(name) else { return Vec::new() };
        let members = member.of.map(|of| self.file.members(of)).unwrap_or_default();
        let new = |at: Place| Object { file: self.file, members: members.clone(), at };
        if member.kind == kind::LIST_OF_REFERENCES {
            let places = (0..count).filter_map(|i| self.file.follow((section, at + i * self.file.pointer)));
            return places.map(new).collect();
        }
        let size: usize = members.iter().map(|m| self.file.size(m, 0)).sum();
        if size == 0 || size.saturating_mul(count) > self.file.sections[section].len() {
            return Vec::new();
        }
        (0..count).map(|i| new((section, at + i * size))).collect()
    }

    /// Numbers of a list or of a member with several values, as they are stored
    fn values(&self, name: &str) -> Vec<f32> {
        let (kind, count, (section, at)) = match self.elements(name) {
            Some((member, count, place)) => {
                let of = member.of.map(|of| self.file.members(of)).unwrap_or_default();
                (of.first().map_or(kind::REAL32, |m| m.kind), count, place)
            }
            None => match self.find(name) {
                Some((m, at)) if !matches!(m.kind, kind::LIST | kind::LIST_OF_REFERENCES) => (m.kind, m.width, (self.at.0, at)),
                _ => return Vec::new(),
            },
        };
        let mut r = Reader::at(self.file.section(section), at).big(self.file.big);
        let next = |_| match kind {
            11..=14 => r.u8().map(f32::from),
            15..=18 => r.u16().map(f32::from),
            _ => r.f32(),
        };
        (0..count).map(next).collect::<Result<_>>().unwrap_or_default()
    }

    /// `width` is the number of values the curve gives. The error is the name of an unknown format.
    fn curve(&self, name: &str, width: usize, step: f32) -> std::result::Result<Curve, String> {
        let Some((member, mut at)) = self.find(name) else { return Ok(Curve::default()) };
        if member.kind == kind::INLINE {
            // The curve is a member of its own that contains the data.
            let inner = Object { file: self.file, members: member.of.map(|m| self.file.members(m)).unwrap_or_default(), at: (self.at.0, at) };
            match inner.find("CurveData") {
                Some((_, place)) => at = place,
                None => return Ok(Curve::default()),
            }
        }
        let follow = |offset: usize| self.file.follow((self.at.0, at + offset));
        let (Some(of), Some(data)) = (follow(0), follow(self.file.pointer)) else { return Ok(Curve::default()) };
        let data = Object { file: self.file, members: self.file.members(of), at: data };
        let header = data.members.iter().find_map(|m| m.name.strip_prefix("CurveDataHeader_"));
        let format = header.unwrap_or("without a name").to_owned();
        let degree = data.data().get(data.at.1 + 1).copied().unwrap_or(0).min(3).into();
        if format == "DaIdentity" {
            return Ok(Curve::default());
        }

        let controls = data.values("Controls");
        if format.contains("Constant") {
            return Ok(if controls.len() < width { Curve::default() } else { Curve { degree: 0, width, knots: Vec::new(), controls } });
        }
        if format == "DaKeyframes32f" {
            let knots = (0..controls.len() / width).map(|i| i as f32 * step).collect();
            return Ok(Curve { degree: 0, width, knots, controls });
        }
        if format == "DaK32fC32f" {
            return Ok(Curve { degree, width, knots: data.values("Knots"), controls });
        }

        let packed = data.values("KnotsControls");
        // Knots are whole numbers. Of their scale sometimes only the upper half is stored.
        let half = data.find("OneOverKnotScaleTrunc").and_then(|(_, at)| data.reader(at).u16().ok());
        let scale = half.map(|v| f32::from_bits(u32::from(v) << 16)).or_else(|| data.number("OneOverKnotScale")).unwrap_or(1.0);
        let split = |stored: usize| {
            let count = packed.len() / (stored + 1);
            let knots: Vec<f32> = packed[..count].iter().map(|k| if scale == 0.0 { 0.0 } else { k / scale }).collect();
            (knots, &packed[count..count + count * stored])
        };
        if format.starts_with("D4n") {
            let entries = data.find("ScaleOffsetTableEntries").and_then(|(_, at)| data.reader(at).u16().ok());
            let (knots, values) = split(3);
            let controls = quaternions(values, entries.unwrap_or(0), if format.contains("K8u") { 7 } else { 15 });
            return Ok(Curve { degree, width: 4, knots, controls });
        }
        let mut scales = [data.values("ControlScales"), data.values("ControlScale")].concat();
        let mut offsets = [data.values("ControlOffsets"), data.values("ControlOffset")].concat();
        if scales.is_empty() {
            // First all scales, then all offsets
            scales = data.values("ControlScaleOffsets");
            offsets = scales.split_off(scales.len() / 2);
        }
        if scales.is_empty() || scales.len() != offsets.len() {
            return Err(format);
        }
        // "I1" stores one value for all directions, "I3" the diagonal of the matrix.
        let shared = format.contains("I1");
        let (knots, values) = split(if shared { 1 } else { scales.len() });
        let stored = if shared { 1 } else { scales.len() };
        let controls: Vec<f32> = values
            .chunks_exact(stored)
            .flat_map(|v| scales.iter().zip(&offsets).enumerate().map(|(i, (s, o))| o + s * v[if shared { 0 } else { i }]))
            .collect();
        match (width, scales.len()) {
            (a, b) if a == b => Ok(Curve { degree, width, knots, controls }),
            (9, n @ (1 | 3)) => Ok(Curve { degree, width: n, knots, controls }),
            _ => Err(format),
        }
    }
}

/// Three parts of each quaternion are stored, the fourth follows from the length of 1.
fn quaternions(values: &[f32], entries: u16, bits: u32) -> Vec<f32> {
    const R: f32 = std::f32::consts::SQRT_2;
    const TABLE: [(f32, f32); 8] = [
        (R, -R / 2.0),
        (R / 2.0, -R / 4.0),
        (R / 4.0, -R * 3.0 / 8.0),
        (R / 4.0, -R / 8.0),
        (R / 4.0, R / 8.0),
        (R / 8.0, -R / 8.0),
        (R / 8.0, -R / 16.0),
        (R / 8.0, 0.0),
    ];
    let most = ((1u32 << bits) - 1) as f32;
    let parts: [(f32, f32); 4] = std::array::from_fn(|i| {
        let entry = usize::from(entries >> (4 * i) & 15);
        let (scale, offset) = TABLE[entry & 7];
        let sign = if entry & 8 != 0 { -1.0 } else { 1.0 };
        (sign * scale / most, sign * offset)
    });
    let top = 1u32 << bits;
    let convert = |v: &[f32; 3]| {
        let raw = v.map(|v| v as u32);
        let missing = ((raw[1] & top != 0) as usize) << 1 | (raw[2] & top != 0) as usize;
        let mut q = [0.0f32; 4];
        for (i, raw) in raw.iter().enumerate() {
            let part = (missing + i + 1) % 4;
            q[part] = parts[part].1 + parts[part].0 * (raw & (top - 1)) as f32;
        }
        let rest = (1.0 - q.iter().map(|v| v * v).sum::<f32>()).max(0.0).sqrt();
        q[missing] = if raw[0] & top != 0 { -rest } else { rest };
        q
    };
    values.as_chunks::<3>().0.iter().flat_map(convert).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes a file with one section and 64 bit pointers.
    #[derive(Default)]
    struct Writer {
        data: Vec<u8>,
        pointers: Vec<[u32; 3]>,
        big: bool,
    }
    impl Writer {
        fn text(&mut self, text: &str) -> usize {
            self.data.extend(text.bytes().chain([0]));
            self.data.len() - text.len() - 1
        }
        fn word(&self, v: u32) -> [u8; 4] {
            if self.big { v.to_be_bytes() } else { v.to_le_bytes() }
        }
        fn u32(&mut self, v: u32) {
            self.data.extend(self.word(v));
        }
        fn u16(&mut self, v: u16) {
            self.data.extend(if self.big { v.to_be_bytes() } else { v.to_le_bytes() });
        }
        fn pointer(&mut self, to: Option<usize>) {
            if let Some(to) = to {
                self.pointers.push([self.data.len() as u32, 0, to as u32]);
            }
            self.data.extend([0; 8]);
        }
        fn types(&mut self, members: &[(u32, &str, Option<usize>, u32)]) -> usize {
            let names: Vec<usize> = members.iter().map(|m| self.text(m.1)).collect();
            let start = self.data.len();
            for (m, name) in members.iter().zip(names) {
                self.u32(m.0);
                self.pointer(Some(name));
                self.pointer(m.2);
                self.u32(m.3);
                self.data.extend([0; 20]);
            }
            self.data.extend([0; 44]);
            start
        }
        fn file(self, types: usize, root: usize, packed: u32, order: Order) -> Vec<u8> {
            let mut out = if self.big { SWAPPED[1] } else { WIDE }.to_vec();
            out.extend([0; 16]);
            let start = 32 + 72 + 44;
            for v in [7, 0, 0, 72, 1, 0, types as u32, 0, root as u32] {
                out.extend(self.word(v));
            }
            out.resize(32 + 72, 0);
            let full = self.data.len() as u32;
            let part = if packed > 0 { full / 4 * 4 } else { 0 };
            let stops = [0, part as usize, full as usize];
            let data = match packed {
                1 => order.apply(&oodle0::tests::pack(&self.data, stops)).into_owned(),
                2 => order.apply(&oodle::tests::pack(&self.data, stops)).into_owned(),
                _ => self.data.clone(),
            };
            let size = data.len() as u32;
            for v in [packed, start, size, full, 4, 0, part, start + size, self.pointers.len() as u32, 0, 0] {
                out.extend(self.word(v));
            }
            let fixes: Vec<u8> = self.pointers.iter().flatten().flat_map(|v| self.word(*v)).collect();
            out.extend(data);
            out.extend(fixes);
            out
        }
    }

    fn sample(packed: u32, big: bool, order: Order) -> Vec<u8> {
        let mut w = Writer { big, ..Writer::default() };
        let byte = w.types(&[(12, "UInt8", None, 0)]);
        let short = w.types(&[(16, "UInt16", None, 0)]);
        let head = w.types(&[(12, "Format", None, 0), (12, "Degree", None, 0)]);
        let _ = byte;
        let curve3 = w.types(&[
            (1, "CurveDataHeader_D3K16uC16u", Some(head), 0),
            (16, "OneOverKnotScaleTrunc", None, 0),
            (10, "ControlScales", None, 3),
            (10, "ControlOffsets", None, 3),
            (3, "KnotsControls", Some(short), 0),
        ]);
        let curve4 = w.types(&[
            (1, "CurveDataHeader_D4nK16uC15u", Some(head), 0),
            (16, "ScaleOffsetTableEntries", None, 0),
            (10, "OneOverKnotScale", None, 0),
            (3, "KnotsControls", Some(short), 0),
        ]);
        let curve = w.types(&[(5, "CurveData", None, 0)]);
        let track = w.types(&[
            (8, "Name", None, 0),
            (19, "Flags", None, 0),
            (1, "OrientationCurve", Some(curve), 0),
            (1, "PositionCurve", Some(curve), 0),
            (1, "ScaleShearCurve", Some(curve), 0),
        ]);
        let group = w.types(&[(8, "Name", None, 0), (3, "TransformTracks", Some(track), 0)]);
        let animation = w.types(&[(8, "Name", None, 0), (10, "Duration", None, 0), (10, "TimeStep", None, 0), (4, "TrackGroups", Some(group), 0)]);
        let bone = w.types(&[(8, "Name", None, 0), (19, "ParentIndex", None, 0), (9, "Transform", None, 0)]);
        let skeleton = w.types(&[(8, "Name", None, 0), (3, "Bones", Some(bone), 0)]);
        let root = w.types(&[(4, "Skeletons", Some(skeleton), 0), (4, "Animations", Some(animation), 0)]);

        let name = w.text("boneDoorLF");
        let move_values = w.data.len();
        for v in [0u16, 100, 0, 0, 0, 1000, 2000, 3000] {
            w.u16(v);
        }
        // No turn, then half a turn around Y. The largest part is left out.
        let turn_values = w.data.len();
        let zero = 16384u16;
        for v in [0u16, 100, zero, zero | 0x8000, zero | 0x8000, zero, zero, zero | 0x8000] {
            w.u16(v);
        }
        let move_data = w.data.len();
        w.data.extend([0, 1]);
        w.u16((50f32.to_bits() >> 16) as u16);
        [0.001f32, 0.001, 0.001, 1.0, 0.0, 0.0].iter().for_each(|v| w.u32(v.to_bits()));
        w.u32(8);
        w.pointer(Some(move_values));
        let turn_data = w.data.len();
        w.data.extend([0, 1, 0, 0]);
        w.u32(50f32.to_bits());
        w.u32(8);
        w.pointer(Some(turn_values));
        let track_data = w.data.len();
        w.pointer(Some(name));
        w.u32(0);
        for (of, data) in [(Some(curve4), Some(turn_data)), (Some(curve3), Some(move_data)), (None, None)] {
            w.pointer(of);
            w.pointer(data);
        }
        let group_data = w.data.len();
        w.pointer(Some(name));
        w.u32(1);
        w.pointer(Some(track_data));
        let groups = w.data.len();
        w.pointer(Some(group_data));
        let animation_data = w.data.len();
        w.pointer(Some(name));
        w.u32(2f32.to_bits());
        w.u32(0.1f32.to_bits());
        w.u32(1);
        w.pointer(Some(groups));
        let animations = w.data.len();
        w.pointer(Some(animation_data));
        let bone_data = w.data.len();
        w.pointer(Some(name));
        w.u32(u32::MAX);
        w.u32(1);
        [4f32, 5.0, 6.0].iter().for_each(|v| w.u32(v.to_bits()));
        w.data.extend([0; 52]);
        let skeleton_data = w.data.len();
        w.pointer(Some(name));
        w.u32(1);
        w.pointer(Some(bone_data));
        let skeletons = w.data.len();
        w.pointer(Some(skeleton_data));
        let root_data = w.data.len();
        w.u32(1);
        w.pointer(Some(skeletons));
        w.u32(1);
        w.pointer(Some(animations));
        w.file(root, root_data, packed, order)
    }

    #[test]
    fn animations_and_bones_are_read() {
        check(&sample(0, false, Order::Plain));
        // The same file as an older console stores it
        check(&sample(0, true, Order::Plain));
    }

    fn check(file: &[u8]) {
        let content = read(file).unwrap();
        let bone = &content.skeletons[0].bones[0];
        assert_eq!((bone.name.as_str(), bone.position), ("boneDoorLF", Vec3::new(4.0, 5.0, 6.0)));
        let clip = &content.clips[0];
        assert_eq!((clip.duration, clip.tracks.len(), content.notes.len()), (2.0, 1, 0));
        let track = &clip.tracks[0];
        assert!(track.scale.is_still());
        let mut v = [0.0; 4];
        track.position.at(1.0, &mut v);
        assert!((v[0] - 1.5).abs() < 1e-4 && (v[1] - 1.0).abs() < 1e-4 && (v[2] - 1.5).abs() < 1e-4, "{v:?}");
        track.rotation.at(0.0, &mut v);
        assert!(v[3] > 0.999, "{v:?}");
        track.rotation.at(2.0, &mut v);
        assert!(v[1].abs() > 0.999, "{v:?}");
        for cut in (0..file.len()).step_by(7) {
            let _ = read(&file[..cut]);
        }
        for at in (32..file.len()).step_by(3) {
            let mut broken = file.to_vec();
            broken[at] ^= 0xFF;
            let _ = read(&broken);
        }
    }

    #[test]
    fn packed_files_are_read_in_every_order() {
        for packed in [1, 2] {
            for (big, order) in [(false, Order::Plain), (true, Order::Turned), (true, Order::HeadTurned), (true, Order::Plain)] {
                let content = read(&sample(packed, big, order)).unwrap();
                assert_eq!((content.clips.len(), content.skeletons[0].bones[0].position), (1, Vec3::new(4.0, 5.0, 6.0)));
            }
            assert!(read(&sample(packed, false, Order::Turned)).map_or(true, |c| c.clips.is_empty()));
        }
        assert!(read(&sample(3, false, Order::Plain)).is_ok_and(|c| c.clips.len() == 1));
    }
}
