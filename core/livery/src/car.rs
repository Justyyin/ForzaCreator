//! Liveries of whole cars (C_livery): the artwork of every side of a car, next to paint and other data.
//! Everything this program does not know stays as it was, and so do sides nobody has changed.

use crate::{
    Error, Kind, Layer, Project, Result, Transform, err,
    game::{self, Item, LOGO, items, middle},
    legacy, paint, shapes,
};
use flate2::read::ZlibDecoder;
use glam::{DAffine2, DVec2};
use std::{collections::HashMap, io::Read, ops::Range, rc::Rc, sync::Arc};

/// Sides of a car in the order of the file. Only FH6 has artwork on the windows.
pub const SECTIONS: [&str; 11] = [
    "Front", "Back", "Top", "Left", "Right", "Spoiler", "Front windshield", "Back windshield", "Top window", "Left window",
    "Right window",
];
const BODY: usize = 6;
const SPOILER: usize = 5;
const TOP: usize = 2;
const TAG: &[u8] = b"yrvl";
const ARTWORK: &[u8] = b"gyvl";
const ARTWORK_HEADER: usize = 0x15;
const BOUNDARY: usize = 17;
/// Angle in the frame after a side, and in front of an empty one
const ANGLES: [f32; 11] = [0.0, 0.0, 0.0, 180.0, 90.0, -90.0, 90.0, 0.0, 0.0, 180.0, 0.0];
pub(crate) const EMPTY_ANGLES: [f32; 11] = [0.0, 0.0, 0.0, 0.0, 180.0, 90.0, -90.0, 90.0, 0.0, 0.0, 180.0];

/// Most layers the games accept on a side
pub fn most(section: usize) -> usize {
    if matches!(section, 2..=4) { 3000 } else { 1000 }
}

/// How the artwork of a side lies on its canvas
fn canvas(section: usize) -> DAffine2 {
    if section == SPOILER { DAffine2::from_scale(DVec2::NEG_ONE) } else { DAffine2::IDENTITY }
}

/// A side in the file. Ranges count from the start of the artwork without its header.
#[derive(Debug, Clone, Default)]
struct Section {
    span: Range<usize>,
    artwork: Range<usize>,
    boundary: Option<Range<usize>>,
    /// As the file counts them; a logo can count more than once.
    count: u32,
    layers: Vec<Layer>,
}

/// The livery as it was in the game
#[derive(Debug)]
pub struct Livery {
    pub raw: Vec<u8>,
    pub car: u32,
    /// Games up to FH3 and Motorsport 7 store shapes differently.
    pub legacy: bool,
    /// Size of the packed parts in Motorsport
    block: Option<usize>,
    start: usize,
    body: Range<usize>,
    counters: usize,
    sections: Vec<Section>,
}

/// Shared between the steps of the undo history
#[derive(Debug, Clone)]
pub struct Shared(pub Arc<Livery>);
impl PartialEq for Shared {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || self.0.raw == other.0.raw
    }
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?))
}
fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at.checked_add(2)?)?.try_into().ok()?))
}
fn f32_at(data: &[u8], at: usize) -> Option<f32> {
    u32_at(data, at).map(f32::from_bits)
}
fn find(data: &[u8], what: &[u8], from: usize) -> Option<usize> {
    data.get(from..)?.windows(what.len()).position(|w| w == what).map(|i| i + from)
}

/// Unpacks a file of the games. Motorsport splits it into several parts.
fn inflate(file: &[u8]) -> Result<(Vec<u8>, Option<usize>)> {
    const MOST: usize = 1 << 28;
    let mut out = Vec::new();
    let mut block = None;
    let mut at = 0;
    while at < file.len() {
        let sizes = u32_at(file, at).zip(u32_at(file, at + 4)).map(|(a, b)| (a as usize, b as usize));
        let part = sizes.and_then(|(packed, whole)| Some((file.get(at + 8..)?.get(..packed)?, whole)));
        let Some((part, whole)) = part.filter(|p| p.1 > 0 && out.len() + p.1 < MOST) else { return err("This is not a livery") };
        let before = out.len();
        ZlibDecoder::new(part).take(whole as u64 + 1).read_to_end(&mut out).map_err(|_| Error("The livery is damaged".into()))?;
        if out.len() - before != whole {
            return err("The livery is damaged");
        }
        if at > 0 {
            block = block.or(Some(before));
        }
        at += 8 + part.len();
    }
    Ok((out, block))
}

/// Opens a vinyl group or the livery of a whole car.
pub fn open(file: &[u8], header: Option<Vec<u8>>) -> Result<Project> {
    match inflate(file) {
        Ok((raw, block)) if raw.starts_with(b"vlrc") => {
            let name = header.as_deref().and_then(game::header_name).unwrap_or("Livery".into());
            let livery = Livery::parse(raw, block)?;
            Ok(Project { pictures: Default::default(), name, root: livery.root(), paint: livery.paint(), livery: Some(Shared(Arc::new(livery))), header, document: None })
        }
        _ => game::read(file, header),
    }
}

// ---------------------------------------------------------------- reading

struct Group {
    end: usize,
    /// Bytes in front of the placement
    lead: Range<usize>,
    place: Option<Transform>,
    /// Placement after the number of children, in front of the first shape
    inner: Option<Transform>,
    mask: bool,
    children: Vec<Child>,
    shapes: usize,
}

enum Child {
    /// With the mark for the shape before it
    Shape(Layer, bool),
    Group(Rc<Group>),
}

struct Reader<'a> {
    data: &'a [u8],
    /// 2, or 1 in older games
    marker: u8,
    /// Accepts shapes that this program does not know.
    lenient: bool,
    known: HashMap<usize, Option<Rc<Group>>>,
}

enum Record {
    Children(Rc<Group>, Range<usize>),
    Boundary(Range<usize>),
    State(bool, Range<usize>),
}
impl Record {
    fn range(&self) -> &Range<usize> {
        match self {
            Self::Children(_, r) | Self::Boundary(r) | Self::State(_, r) => r,
        }
    }
}

impl Reader<'_> {
    fn byte(&self, at: usize) -> Option<u8> {
        self.data.get(at).copied()
    }

    /// The next shape, with the byte before its marker and its end
    fn shape(&self, at: usize) -> Option<(Layer, bool, usize)> {
        for start in at..=at + 32 {
            for lead in [2, 1] {
                let marked = if lead == 2 { self.byte(start).is_some_and(|b| b < 2) && self.byte(start + 1) == Some(self.marker) } else { self.byte(start) == Some(self.marker) };
                if let Some(layer) = marked.then(|| self.shape_fields(start + lead)).flatten() {
                    return Some((layer, lead == 2 && self.byte(start) == Some(1), start + lead + 30));
                }
            }
            if self.byte(start).is_none_or(|b| b > 1) {
                break;
            }
        }
        None
    }

    fn shape_fields(&self, at: usize) -> Option<Layer> {
        let id = u16_at(self.data, at)?;
        if id == 0 || !(self.lenient || shapes::known(id) || id >= LOGO) {
            return None;
        }
        let v: Vec<f64> = (0..6).map(|i| f32_at(self.data, at + 2 + i * 4).filter(|v| v.is_finite()).map(f64::from)).collect::<Option<_>>()?;
        let color: [u8; 4] = self.data.get(at + 26..at + 30)?.try_into().ok()?;
        let (rotation, x, y, sx, sy, skew) = (v[0], v[1], v[2], v[3], v[4], v[5]);
        let empty = sx == 0.0 && sy == 0.0 && skew == 0.0;
        let shear = (skew * sy).abs();
        let sound = sx.abs() > 1e-6 && sx.abs() < 200.0 && sy != 0.0 && sy.abs() < 5000.0 && sy.hypot(shear) > 1e-6 && shear < 200.0 * sy.abs().max(1.0);
        if !(empty || sound) || rotation.abs() > 10_000.0 || x.abs() >= 50_000.0 || y.abs() >= 50_000.0 {
            return None;
        }
        let mut layer = Layer::shape(if id >= LOGO { 0 } else { id }, [color[2], color[1], color[0], color[3]]);
        if id >= LOGO {
            let logo = u32::from(id & !LOGO);
            layer.name = format!("Logo {logo}");
            if let Kind::Shape { logo: number, .. } = &mut layer.kind {
                *number = Some(logo);
            }
        }
        layer.transform = Transform { position: DVec2::new(x, y), scale: DVec2::new(sx, sy), rotation, skew };
        Some(layer)
    }

    fn placement(&self, at: usize, size: usize) -> Option<Transform> {
        let v: Vec<f64> = (0..size / 4).map(|i| f32_at(self.data, at + i * 4).filter(|v| v.is_finite()).map(f64::from)).collect::<Option<_>>()?;
        let rotation = v.get(3).copied().unwrap_or(0.0);
        let sound = v[0].abs() < 50_000.0 && v[1].abs() < 50_000.0 && (0.0001..=200.0).contains(&v[2].abs()) && rotation.abs() <= 10_000.0;
        sound.then(|| Transform { position: DVec2::new(v[0], v[1]), scale: DVec2::splat(v[2]), rotation, skew: 0.0 })
    }

    /// Flags, size and height of a group
    fn attributes(&self, at: usize) -> Option<(u8, usize, Option<f64>)> {
        let flags = self.byte(at).filter(|f| f & !0xF1 == 0)?;
        let size = 1 + if flags & 1 != 0 { 8 } else { 0 } + if flags & 0x10 != 0 { 4 } else { 0 };
        self.data.get(at..at + size)?;
        let height = if flags & 0x10 != 0 {
            Some(f32_at(self.data, at + size - 4).map(f64::from).filter(|h| (0.0001..=5000.0).contains(&h.abs()))?)
        } else {
            None
        };
        Some((flags, size, height))
    }

    /// Number of children and which of them are groups
    fn header(&self, at: usize) -> Option<(Vec<bool>, usize)> {
        let (count, blocks) = (usize::from(u16_at(self.data, at)?), usize::from(u16_at(self.data, at + 2)?));
        let bits = self.data.get(at + 6..at + 6 + blocks)?;
        let unused = count % 8 != 0 && bits.last().is_some_and(|b| b >> (count % 8) != 0);
        if blocks != count.div_ceil(8) || unused || self.data[at + 4..at + 6] != [0, 0] {
            return None;
        }
        Some(((0..count).map(|i| bits[i / 8] >> (i % 8) & 1 == 1).collect(), at + 6 + blocks))
    }

    /// Where the number of children can stand after a placement, with flags and height
    fn successors(&self, at: usize) -> Vec<(usize, u8, Option<f64>)> {
        let direct = self.header(at).is_some_and(|h| !h.0.is_empty());
        let mut list = Vec::new();
        if direct {
            list.push((at, 0, None));
        }
        if let Some((flags, size, height)) = self.attributes(at) {
            let next = at + size;
            list.push((next, flags, height));
            if let Some(b @ (0x20 | 0x60)) = self.byte(next) {
                list.push((next + 1, flags | b, height));
            }
        }
        if !direct {
            list.push((at, 0, None));
        }
        list
    }

    fn group(&mut self, at: usize, depth: usize) -> Option<Rc<Group>> {
        if depth > 128 || at >= self.data.len() {
            return None;
        }
        if let Some(known) = self.known.get(&at) {
            return known.clone();
        }
        let mut leads = if self.marker == 1 { vec![0, 1] } else { vec![1, 0] };
        let run = (0..32).take_while(|i| self.byte(at + i).is_some_and(|b| b < 2)).count();
        leads.extend(2..=run);
        let mut found = None;
        'search: for size in [16, 12] {
            for lead in &leads {
                let start = at + lead;
                let Some(place) = self.placement(start, size) else { continue };
                for (header, flags, height) in self.successors(start + size) {
                    if let Some(mut group) = self.children(header, depth) {
                        let height = height.unwrap_or(place.scale.y);
                        group.place = Some(Transform { scale: DVec2::new(place.scale.x, height), ..place });
                        group.lead = at..start;
                        group.mask = flags & 0x40 != 0;
                        found = Some(group);
                        break 'search;
                    }
                }
            }
        }
        if found.is_none() {
            for (header, flags, _) in self.successors(at) {
                if let Some(mut group) = self.children(header, depth) {
                    group.mask = flags & 0x40 != 0;
                    found = Some(group);
                    break;
                }
            }
        }
        let found = found.map(Rc::new);
        self.known.insert(at, found.clone());
        found
    }

    fn children(&mut self, at: usize, depth: usize) -> Option<Group> {
        let (kinds, mut at) = self.header(at)?;
        let mut group = Group { end: at, lead: at..at, place: None, inner: None, mask: false, children: Vec::new(), shapes: 0 };
        if kinds.first() == Some(&false) && self.shape(at).is_none() {
            for lead in [1, 0] {
                let Some(mut place) = self.placement(at + lead, 16) else { continue };
                let mut next = at + lead + 16;
                if let Some((_, size, Some(height))) = self.attributes(next) {
                    place.scale.y = height;
                    next += size;
                }
                if self.shape(next).is_some() {
                    group.inner = Some(place);
                    at = next;
                    break;
                }
            }
        }
        for is_group in kinds {
            if is_group {
                let child = self.group(at, depth + 1)?;
                at = child.end;
                group.shapes += child.shapes;
                group.children.push(Child::Group(child));
            } else {
                let (layer, marked, end) = self.shape(at)?;
                at = end;
                group.shapes += 1;
                group.children.push(Child::Shape(layer, marked));
            }
        }
        group.end = at;
        Some(group)
    }

    fn boundary(&self, at: usize) -> Option<Range<usize>> {
        let angle = f32_at(self.data, at + 12)?;
        self.data.get(at..at + BOUNDARY)?;
        (f32_at(self.data, at + 8) == Some(1.0) && angle.is_finite() && angle.abs() <= 10_000.0).then_some(at..at + BOUNDARY)
    }

    /// The whole artwork as records, or nothing if something in it is unknown
    fn records(&mut self) -> Option<Vec<Record>> {
        let mut list = Vec::new();
        let mut at = 0;
        while at < self.data.len() {
            if let Some(range) = self.boundary(at) {
                at = range.end;
                list.push(Record::Boundary(range));
                continue;
            }
            let group = self.children(at, 0)?;
            let filled = !group.children.is_empty();
            let range = at..group.end;
            at = group.end;
            list.push(Record::Children(Rc::new(group), range));
            if let Some(state @ 0..=1) = self.byte(at).filter(|_| self.marker == 2 && filled) {
                list.push(Record::State(state == 1, at..at + 1));
                at += 1;
            }
        }
        Some(list)
    }

    fn layers(&self, group: &Group, place: DAffine2, mask: bool, section: usize) -> Vec<Layer> {
        let mut list: Vec<Layer> = Vec::new();
        for child in &group.children {
            match child {
                Child::Shape(layer, marked) => {
                    if *marked && self.marker == 2 {
                        mask_last(&mut list);
                    }
                    let mut layer = layer.clone();
                    if let (true, Kind::Shape { mask, .. }) = (mask, &mut layer.kind) {
                        *mask = true;
                    }
                    layer.transform = Transform::from_matrix(place * layer.transform.matrix());
                    list.push(layer);
                }
                Child::Group(inner) => {
                    let lead = &self.data[inner.lead.clone()];
                    if self.marker == 2 && lead.first().is_some_and(|b| b & 1 == 1) {
                        mask_last(&mut list);
                    }
                    let mut own = inner.place.unwrap_or_default();
                    // Groups around a scaled group turn the other way, except on the roof.
                    let scaled = matches!(inner.children.first(), Some(Child::Group(g)) if g.place.is_some_and(|p| (p.scale.abs() - 1.0).abs().max_element() > 1e-6));
                    if lead == [1] && section != TOP && scaled && !inner.mask && own.scale.x * own.scale.y > 0.0 {
                        own.rotation = -own.rotation;
                    }
                    let own = own.matrix() * inner.inner.unwrap_or_default().matrix();
                    let children = self.layers(inner, place * own, mask || inner.mask, section);
                    list.push(Layer::group("Group", children));
                }
            }
        }
        list
    }
}

/// The mark behind a shape masks it, also when it is the last one of a group. Colored shapes never mask.
fn mask_last(list: &mut [Layer]) {
    match list.last_mut().map(|l| &mut l.kind) {
        Some(Kind::Group(children)) => mask_last(children),
        Some(Kind::Shape { mask, color, .. }) if color[0] == color[1] && color[1] == color[2] => *mask = true,
        _ => {}
    }
}

/// Assigns the records to the sides of the car.
fn assign(records: &[Record], counts: &[u32], section: usize, at: usize, out: &mut Vec<(usize, Section)>) -> bool {
    if section == counts.len() {
        return at == records.len();
    }
    let is_boundary = |i: usize| matches!(records.get(i), Some(Record::Boundary(_)));
    for before in [0, 1] {
        let child = at + before;
        let Some(Record::Children(group, artwork)) = records.get(child) else { continue };
        if before == 1 && !is_boundary(at) || (counts[section] > 0) == group.children.is_empty() {
            continue;
        }
        let mut last = child + 1;
        if matches!(records.get(last), Some(Record::State(..))) {
            last += 1;
        }
        for after in [1, 0] {
            if after == 1 && (before == 1 || !is_boundary(last)) {
                continue;
            }
            let next = last + after;
            let boundary = if before == 1 { Some(at) } else { (after == 1).then_some(last) };
            let new = Section {
                span: records[at].range().start..records[next - 1].range().end,
                artwork: artwork.clone(),
                boundary: boundary.map(|i| records[i].range().clone()),
                count: counts[section],
                layers: Vec::new(),
            };
            out.push((child, new));
            if assign(records, counts, section + 1, next, out) {
                return true;
            }
            out.pop();
        }
    }
    false
}

impl Livery {
    pub fn parse(raw: Vec<u8>, block: Option<usize>) -> Result<Self> {
        let damaged = || Error("The livery is damaged".into());
        if !raw.starts_with(b"vlrc") {
            return err("This is not a livery");
        }
        if u32_at(&raw, 8) == Some(1) {
            return err("The creator locked this livery. It cannot be opened.");
        }
        let car = u32_at(&raw, 0x10).ok_or_else(damaged)?;
        let start = find(&raw, ARTWORK, 0).filter(|s| *s >= 4).ok_or_else(damaged)?;
        let size = u32_at(&raw, start - 4).ok_or_else(damaged)? as usize;
        let end = start.checked_add(size).filter(|e| size >= ARTWORK_HEADER && *e <= raw.len()).ok_or_else(damaged)?;
        let body = start + ARTWORK_HEADER..end;

        let tagged = raw[end..].starts_with(TAG);
        let counters = end + if tagged { 4 } else { 0 };
        let stored = match find(&raw, TAG, end + 4) {
            Some(next) if tagged => ((next - counters) / 4).min(SECTIONS.len()),
            _ => BODY,
        };
        let old = u32_at(&raw, 4) == Some(1) && u32_at(&raw, 29).is_some_and(|v| v <= 7) || !tagged;
        let mut choices = Vec::new();
        for sections in [if stored == BODY + 1 { BODY } else { stored }, stored] {
            choices.extend([(old, sections), (!old, sections)]);
        }
        let mut best: Option<(bool, Vec<Section>)> = None;
        for (legacy, count) in choices {
            let counts: Vec<u32> = (0..count).map(|i| u32_at(&raw, counters + i * 4)).collect::<Option<_>>().ok_or_else(damaged)?;
            let Some((sections, exact)) = sections(&raw[body.clone()], legacy, &counts) else { continue };
            // Both ways of reading can fit. The one with the right number of layers wins.
            if exact || best.is_none() {
                best = Some((legacy, sections));
            }
            if exact {
                break;
            }
        }
        // Motorsport splits long liveries into parts of this size.
        let motorsport = u32_at(&raw, 4) == Some(2) && raw.get(41..45) == Some(TAG);
        let block = block.or(motorsport.then_some(32_768));
        let Some((legacy, sections)) = best else { return err("The artwork of this livery is stored in a way this program does not know") };
        Ok(Self { car, legacy, block, start, body, counters, sections, raw })
    }

    /// One group for each side of the car
    pub fn root(&self) -> Layer {
        let sides = self.sections.iter().enumerate().map(|(i, section)| {
            let mut side = Layer::group(SECTIONS[i], section.layers.clone());
            side.section = Some(i);
            side
        });
        Layer::group("Project", sides.collect())
    }

    pub fn paint(&self) -> Vec<paint::Material> {
        paint::read(&self.raw, self.body.end)
    }

    /// Short name of the game
    pub fn game(&self) -> &'static str {
        if u32_at(&self.raw, 4) == Some(2) {
            return if self.raw.get(41..45) == Some(TAG) { "FM2023" } else { "FH6" };
        }
        let paints = (self.raw.len() - self.body.end) / 40;
        match (u32_at(&self.raw, 29), paints) {
            (Some(..=4), _) => "FM5",
            (Some(5), ..=25) => "FH2",
            (Some(5), _) => "FM6",
            (Some(6), _) => "FH3",
            (Some(7), _) => "FM7",
            (Some(8..=17), _) => "FH4",
            _ => "FH5",
        }
    }

    /// The same livery for another account. The games only load their player's own drafts from a save.
    pub fn with_creator(&self, creator: [u8; 8]) -> Result<Self> {
        let mut raw = self.raw.clone();
        let at = if u32_at(&raw, 4) == Some(1) && raw.get(25..29) == Some(TAG) { 33 } else { return err("The creator of this livery cannot be changed") };
        raw[at..at + 8].copy_from_slice(&creator);
        Self::parse(raw, self.block)
    }

    /// Number of sides that can carry artwork
    pub fn sides(&self) -> usize {
        self.sections.len()
    }

    /// Writes the sides of the project into the file.
    pub fn write(&self, project: &Project) -> Result<Vec<u8>> {
        let payload = self.payload(project)?;
        let size = self.block.unwrap_or(payload.len()).max(1);
        Ok(payload.chunks(size).map(game::pack).collect::<Result<Vec<_>>>()?.concat())
    }

    fn payload(&self, project: &Project) -> Result<Vec<u8>> {
        let count = self.sections.len();
        let mut sides: Vec<Option<&Layer>> = vec![None; count];
        for child in project.root.children() {
            match child.section {
                Some(i) if i < count && sides[i].is_none() => sides[i] = Some(child),
                _ if child.count() == 0 => {}
                Some(i) if i >= count => return err(format!("This game has no artwork on the side \"{}\"", child.name)),
                _ => return err(format!("\"{}\" is on no side of the car. Drag or paste it into one", child.name)),
            }
        }
        let root = project.root.transform.matrix();
        let new: Vec<Vec<Item>> = sides
            .iter()
            .enumerate()
            .map(|(i, side)| side.filter(|s| s.visible).map(|s| items(s.children(), canvas(i).inverse() * root * s.transform.matrix())).unwrap_or_default())
            .collect();
        let old: Vec<Vec<Item>> = self.sections.iter().enumerate().map(|(i, s)| items(&s.layers, canvas(i).inverse())).collect();
        let same: Vec<bool> = new.iter().zip(&old).map(|(a, b)| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.same(b))).collect();
        if same.iter().all(|s| *s) {
            let mut raw = self.raw.clone();
            paint::write(&mut raw, self.body.end, &project.paint);
            return Ok(raw);
        }
        for (i, side) in new.iter().enumerate().filter(|(i, _)| !same[*i]) {
            let layers: usize = side.iter().map(Item::count).sum();
            if layers > most(i) {
                return err(format!("The side \"{}\" has {layers} layers. The game allows {}", SECTIONS[i], most(i)));
            }
        }

        let source = &self.raw[self.body.clone()];
        let last = new.iter().rposition(|s| !s.is_empty());
        let mut body = Vec::new();
        let mut counts = Vec::new();
        for (i, side) in new.iter().enumerate() {
            let section = &self.sections[i];
            if self.legacy {
                if same[i] {
                    body.extend(&source[section.artwork.clone()]);
                } else if side.is_empty() {
                    body.extend([0; 6]);
                } else {
                    legacy::write_side(&mut body, side)?;
                }
                counts.push(if same[i] { section.count } else { side.iter().map(Item::count).sum::<usize>() as u32 });
                if let Some(next) = self.sections.get(i + 1) {
                    let between = &source[section.artwork.end..next.artwork.start];
                    if between.len() == BOUNDARY && side.is_empty() == (section.count == 0) {
                        body.extend(between);
                    } else {
                        boundary(&mut body, if side.is_empty() { 0.0 } else { ANGLES[i] });
                    }
                }
                continue;
            }
            if side.is_empty() {
                counts.push(0);
                let kept = &source[section.span.clone()];
                if i == last.map_or(0, |l| l + 1) {
                    body.extend([0; 6]);
                } else if section.count == 0 && kept.len() == BOUNDARY + 6 {
                    body.extend(kept);
                } else {
                    boundary(&mut body, EMPTY_ANGLES[i]);
                    body.extend([0; 6]);
                }
                continue;
            }
            if same[i] {
                body.extend(&source[section.artwork.clone()]);
                counts.push(section.count);
            } else {
                write_side(&mut body, side, count < SECTIONS.len())?;
                counts.push(side.iter().map(Item::count).sum::<usize>() as u32);
            }
            body.push(u8::from(side.last().is_some_and(Item::ends_masked)));
            if i + 1 < count {
                match &section.boundary {
                    Some(b) if section.count > 0 => body.extend(&source[b.clone()]),
                    _ => boundary(&mut body, ANGLES[i]),
                }
            }
        }

        // Reads it back, so that nothing the game cannot open is written.
        let check = sections(&body, self.legacy, &counts).ok_or_else(|| Error("The artwork could not be written. Nothing was changed".into()))?;
        for (i, (a, b)) in check.0.iter().zip(&new).enumerate() {
            let a = items(&a.layers, canvas(i).inverse());
            if !(a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.close(b))) {
                return err(format!("The side \"{}\" could not be written. Nothing was changed", SECTIONS[i]));
            }
        }

        let mut out = self.raw[..self.start - 4].to_vec();
        out.extend(((ARTWORK_HEADER + body.len()) as u32).to_le_bytes());
        out.extend(&self.raw[self.start..self.body.start]);
        out.extend(body);
        let moved = out.len();
        out.extend(&self.raw[self.body.end..]);
        for (i, count) in counts.iter().enumerate() {
            let at = moved + self.counters - self.body.end + i * 4;
            out[at..at + 4].copy_from_slice(&count.to_le_bytes());
        }
        paint::write(&mut out, moved, &project.paint);
        Ok(out)
    }

    /// Number of layers as the game counts them
    pub fn total(&self) -> u32 {
        self.sections.iter().map(|s| s.count).sum()
    }
}

/// The sides with their layers, and whether every side has as many as the file says
fn sections(body: &[u8], legacy: bool, counts: &[u32]) -> Option<(Vec<Section>, bool)> {
    [false, true].into_iter().find_map(|lenient| {
        let mut reader = Reader { data: body, marker: if legacy { 1 } else { 2 }, lenient, known: HashMap::new() };
        let records = reader.records()?;
        let mut found = Vec::new();
        assign(&records, counts, 0, 0, &mut found).then_some(())?;
        let mut exact = true;
        let sections = found.into_iter().enumerate().map(|(i, (child, mut section))| {
            if let Record::Children(group, _) = &records[child] {
                exact &= group.shapes == section.count as usize;
                section.layers = reader.layers(group, canvas(i) * group.inner.unwrap_or_default().matrix(), false, i);
                if matches!(records.get(child + 1), Some(Record::State(true, _))) {
                    mask_last(&mut section.layers);
                }
            }
            section
        });
        let sections = sections.collect();
        Some((sections, exact))
    })
}

// ---------------------------------------------------------------- writing

pub(crate) fn boundary(out: &mut Vec<u8>, angle: f32) {
    out.extend([0; 8]);
    out.extend(1f32.to_le_bytes());
    out.extend(angle.to_le_bytes());
    out.push(0);
}

/// `native`: games before FH6, which mark the first layer of a group differently
fn write_side(out: &mut Vec<u8>, children: &[Item], native: bool) -> Result<()> {
    let start = out.len();
    game::write_header(out, children, false)?;
    // The number of children of a side has no marker in front.
    out.remove(start);
    write_children(out, children, DVec2::ZERO, false, true, native, &mut false)
}

fn write_children(
    out: &mut Vec<u8>, children: &[Item], origin: DVec2, inherited: bool, top: bool, native: bool, previous: &mut bool,
) -> Result<()> {
    for (i, child) in children.iter().enumerate() {
        match child {
            Item::Group(inner) => {
                match (i, top) {
                    (0, true) => {}
                    (0, false) if !native => out.push(1),
                    _ => out.push(u8::from(*previous)),
                }
                *previous = false;
                let own = middle(inner);
                for v in [own.x - origin.x, own.y - origin.y, 1.0, 0.0] {
                    out.extend((v as f32).to_le_bytes());
                }
                let mask = child.all_masked();
                game::write_header(out, inner, mask)?;
                write_children(out, inner, own, inherited || mask, false, native, previous)?;
            }
            Item::Shape(layer, place) => {
                if !(top && i == 0) {
                    out.push(u8::from(*previous || inherited || !top && i == 0));
                }
                *previous = game::write_shape(out, layer, place, origin)? || inherited;
            }
        }
    }
    Ok(())
}

/// Puts the new number of layers into the file "header", if it is where it belongs.
pub fn header(old: &[u8], before: u32, after: u32) -> Vec<u8> {
    let mut out = old.to_vec();
    if let Some(at) = game::header_count(old).filter(|at| u32_at(old, *at) == Some(before)) {
        out[at..at + 4].copy_from_slice(&after.to_le_bytes());
        // Motorsport 7 repeats it behind the number of the car and its own.
        let second = at + 32;
        if u32_at(old, 0) == Some(2) && u32_at(old, second) == Some(before) {
            out[second..second + 4].copy_from_slice(&after.to_le_bytes());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(id: u16, x: f64, y: f64, rotation: f64, color: [u8; 4]) -> Layer {
        let transform = Transform { position: DVec2::new(x, y), scale: DVec2::new(1.5, -0.5), rotation, skew: 0.0 };
        Layer { transform, ..Layer::shape(id, color) }
    }
    fn masked(mut layer: Layer) -> Layer {
        if let Kind::Shape { mask, .. } = &mut layer.kind {
            *mask = true;
        }
        layer
    }

    /// An empty livery as the games store it
    fn empty(sides: usize) -> Livery {
        let mut body = vec![0; 6];
        for angle in &EMPTY_ANGLES[1..sides] {
            boundary(&mut body, *angle);
            body.extend([0; 6]);
        }
        let mut raw = b"vlrc".to_vec();
        let info: &[u8] = if sides == BODY { &[0; 1] } else { &[0; 2] };
        for v in [if sides == BODY { 1u32 } else { 2 }, 0, 0, 1234, 0] {
            raw.extend(v.to_le_bytes());
        }
        raw.extend(info);
        raw.extend(TAG);
        raw.extend(19u32.to_le_bytes());
        raw.extend([9; 13]);
        raw.extend(((ARTWORK_HEADER + body.len()) as u32).to_le_bytes());
        raw.extend([0x67, 0x79, 0x76, 0x6C, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x80, 0x3F, 0, 0, 0, 0, 0]);
        raw.extend(body);
        raw.extend(TAG);
        raw.extend(vec![0; (sides + 1) * 4]);
        raw.extend(TAG);
        raw.extend(b"paint and other things");
        raw.extend(TAG);
        raw.extend([0; 4]);
        Livery::parse(raw, None).unwrap()
    }

    fn put(project: &mut Project, side: usize, layers: Vec<Layer>) {
        if let Kind::Group(sides) = &mut project.root.kind {
            sides[side].kind = Kind::Group(layers);
        }
    }

    fn flat(project: &Project) -> Vec<(Vec<usize>, DAffine2, Kind)> {
        let mut out = Vec::new();
        project.root.walk(DAffine2::IDENTITY, &mut Vec::new(), &mut |l, p, spot| out.push((spot.to_vec(), p, l.kind.clone())));
        out
    }

    fn equal(a: &Project, b: &Project) {
        let (a, b) = (flat(a), flat(b));
        assert_eq!(a.len(), b.len());
        for (a, b) in a.iter().zip(&b) {
            assert_eq!((&a.0, &a.2), (&b.0, &b.2));
            assert!(a.1.abs_diff_eq(b.1, 1e-3), "{a:?} {b:?}");
        }
    }

    #[test]
    fn whole_cars_come_back_from_the_game_file() {
        for sides in [BODY, SECTIONS.len()] {
            let livery = empty(sides);
            let mut project = Project { root: livery.root(), livery: Some(Shared(Arc::new(livery))), ..Project::default() };
            let cut = || masked(shape(102, 3.0, 4.0, 0.0, [0, 0, 0, 255]));
            let inner = Layer::group("inner", vec![shape(103, 0.0, 10.0, 45.0, [1, 2, 3, 128]), cut()]);
            let mask = Layer::group("mask", vec![cut(), cut()]);
            let outer = Layer::group("outer", vec![inner.clone(), shape(101, -40.0, 0.0, 10.0, [200, 0, 0, 255])]);
            put(&mut project, 2, vec![shape(101, 5.0, 6.0, 7.0, [255, 0, 0, 255]), cut(), outer.clone(), mask, inner.clone(), cut()]);
            put(&mut project, 3, vec![outer]);
            put(&mut project, SPOILER, vec![shape(108, 20.0, 0.0, 90.0, [0, 0, 255, 255]), inner]);
            let write = |p: &Project| p.livery.as_ref().unwrap().0.write(p).unwrap();
            let file = write(&project);
            let again = open(&file, Some(game::draft_header("Rennwagen", 5, (2026, 12), [1; 16]))).unwrap();
            assert_eq!((again.name.as_str(), again.root.children().len()), ("Rennwagen", sides));
            equal(&project, &again);
            let source = &again.livery.as_ref().unwrap().0;
            assert_eq!((source.car, source.total(), source.legacy), (1234, 16, false));
            assert!(find(&source.raw, b"paint and other things", 0).is_some());

            // Nothing changed: the same file. One side changed: the others keep their bytes.
            assert_eq!(source.payload(&again).unwrap(), source.raw);
            let mut changed = again.clone();
            put(&mut changed, 0, vec![shape(105, 1.0, 1.0, 0.0, [9, 9, 9, 255])]);
            let third = open(&write(&changed), None).unwrap();
            equal(&changed, &third);
            let new = &third.livery.as_ref().unwrap().0;
            for i in 2..6 {
                let bytes = |l: &Livery| l.raw[l.body.clone()][l.sections[i].artwork.clone()].to_vec();
                assert_eq!(bytes(source), bytes(new), "side {i}");
            }

            // Layers beside the car and too many of them are refused.
            let mut wrong = again.clone();
            if let Kind::Group(sides) = &mut wrong.root.kind {
                sides.push(shape(101, 0.0, 0.0, 0.0, [0; 4]));
            }
            assert!(source.write(&wrong).unwrap_err().0.contains("no side"));
            let mut full = again.clone();
            put(&mut full, 1, vec![shape(101, 0.0, 0.0, 0.0, [0; 4]); 1001]);
            assert!(source.write(&full).unwrap_err().0.contains("1000"));
        }
    }

    /// Writes a livery to look at, if the variable names a file.
    #[test]
    fn example_file() {
        let livery = empty(SECTIONS.len());
        let mut project = Project { root: livery.root(), livery: Some(Shared(Arc::new(livery))), ..Project::default() };
        let bar = |x: f64, y: f64, w: f64, h: f64, turn: f64, color: [u8; 4]| Layer {
            transform: Transform { position: DVec2::new(x, y), scale: DVec2::new(w, h) / 128.0, rotation: turn, skew: 0.0 },
            ..Layer::shape(101, color)
        };
        let (red, dark, white) = ([178, 24, 32, 255], [24, 25, 28, 255], [240, 240, 240, 255]);
        let round = |x: f64, y: f64, size: f64, color| Layer { transform: Transform { position: DVec2::new(x, y), scale: DVec2::splat(size / 128.0), ..Transform::default() }, ..Layer::shape(102, color) };
        let number = |x: f64, y: f64| {
            Layer::group("Start number", vec![round(x, y, 230.0, white), bar(x - 22.0, y, 26.0, 130.0, 0.0, dark), bar(x + 22.0, y, 26.0, 130.0, 0.0, dark)])
        };
        for (side, sign) in [(3, 1.0), (4, -1.0)] {
            let stripes = (0..3).map(|i| bar(sign * (380.0 + f64::from(i) * 110.0), 0.0, 60.0, 900.0, sign * -25.0, if i == 1 { dark } else { red })).collect();
            put(&mut project, side, vec![bar(0.0, -190.0, 2000.0, 120.0, 0.0, dark), Layer::group("Stripes", stripes), number(sign * -30.0, 10.0)]);
        }
        put(&mut project, 2, vec![bar(0.0, 70.0, 2000.0, 70.0, 0.0, red), bar(0.0, -70.0, 2000.0, 70.0, 0.0, red), number(60.0, 0.0)]);
        put(&mut project, 0, vec![bar(70.0, 0.0, 70.0, 600.0, 0.0, red), bar(-70.0, 0.0, 70.0, 600.0, 0.0, red)]);
        put(&mut project, 1, vec![bar(0.0, 0.0, 900.0, 60.0, 0.0, red)]);
        let file = project.livery.as_ref().unwrap().0.write(&project).unwrap();
        equal(&project, &open(&file, None).unwrap());
        if let Ok(path) = std::env::var("FORZACREATOR_LIVERY") {
            std::fs::write(path, file).unwrap();
        }
    }

    #[test]
    fn several_parts_and_projects_keep_the_livery() {
        let livery = empty(BODY);
        let whole = livery.raw.clone();
        let file = whole.chunks(100).map(|c| game::pack(c).unwrap()).collect::<Vec<_>>().concat();
        let mut project = open(&file, None).unwrap();
        let source = project.livery.clone().unwrap().0;
        assert_eq!((source.block, &source.raw), (Some(100), &whole));
        assert_eq!(inflate(&source.write(&project).unwrap()).unwrap().0, whole);
        put(&mut project, 1, vec![shape(101, 1.0, 2.0, 3.0, [4, 5, 6, 255])]);
        let again = crate::project::read(&crate::project::write(&project).unwrap()).unwrap();
        equal(&project, &again);
        assert_eq!(again.livery, project.livery);
        assert_eq!(again.root.children()[1].section, Some(1));
        assert_eq!(again.livery.as_ref().unwrap().0.payload(&again).unwrap(), source.payload(&project).unwrap());
    }

    #[test]
    fn older_games_can_be_opened() {
        // Horizon 3: every shape starts with 1, sides end without a state.
        let mut body = vec![2, 0, 1, 0, 0, 0, 0];
        for x in [10f32, 20.0] {
            body.extend([1, 1]);
            body.extend(101u16.to_le_bytes());
            [0f32, x, 0.0, 1.0, 1.0, 0.0].iter().for_each(|v| body.extend(v.to_le_bytes()));
            body.extend([0, 0, 255, 255]);
        }
        for _ in 1..BODY {
            boundary(&mut body, 0.0);
            body.extend([0; 6]);
        }
        let new = empty(BODY);
        let mut raw = new.raw[..new.start - 4].to_vec();
        raw[29..33].copy_from_slice(&6u32.to_le_bytes());
        raw.extend(((ARTWORK_HEADER + body.len()) as u32).to_le_bytes());
        raw.extend(&new.raw[new.start..new.body.start]);
        raw.extend(&body);
        raw.extend(TAG);
        raw.extend(2u32.to_le_bytes());
        raw.extend([0; 24]);
        raw.extend(TAG);
        let livery = Livery::parse(raw, None).unwrap();
        assert!(livery.legacy);
        let project = Project { root: livery.root(), ..Project::default() };
        assert_eq!(project.root.children()[0].count(), 2);
        // Unchanged sides keep their bytes, new ones come back.
        let mut project = Project { livery: Some(Shared(Arc::new(livery))), ..project };
        let source = project.livery.clone().unwrap().0;
        assert_eq!(source.payload(&project).unwrap(), source.raw);
        let cut = || masked(shape(102, 3.0, 4.0, 0.0, [0, 0, 0, 255]));
        let inner = Layer::group("inner", vec![shape(103, 0.0, 10.0, 45.0, [1, 2, 3, 128]), cut()]);
        let deep = Layer::group("outer", vec![inner.clone(), shape(101, -40.0, 0.0, 10.0, [200, 0, 0, 255]), inner.clone()]);
        put(&mut project, 2, vec![shape(101, 5.0, 6.0, 7.0, [255, 0, 0, 255]), cut(), deep, Layer::group("mask", vec![cut(), cut()])]);
        put(&mut project, SPOILER, vec![inner, shape(108, 20.0, 0.0, 90.0, [0, 0, 255, 255])]);
        put(&mut project, 4, vec![shape(101, 48_000.0, 0.0, 0.0, [1, 1, 1, 255])]);
        let again = Livery::parse(source.payload(&project).unwrap(), None).unwrap();
        assert!(again.legacy);
        assert_eq!((again.sections[0].count, again.sections[2].count), (2, 9));
        let new = Project { root: again.root(), ..Project::default() };
        for i in 0..BODY {
            let list = |p: &Project| flat(&Project { root: p.root.children()[i].clone(), ..Project::default() });
            let (a, b) = (list(&project), list(&new));
            assert_eq!(a.len(), b.len(), "side {i}");
            for (a, b) in a.iter().zip(&b) {
                assert_eq!(a.2, b.2, "side {i}");
                assert!(a.1.abs_diff_eq(b.1, 0.02), "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn locked_and_broken_liveries_are_refused() {
        let livery = empty(SECTIONS.len());
        let mut project = Project { root: livery.root(), ..Project::default() };
        put(&mut project, 4, vec![shape(101, 1.0, 2.0, 3.0, [4, 5, 6, 255]); 3]);
        let raw = livery.payload(&project).unwrap();
        for cut in 0..raw.len() - 40 {
            let _ = Livery::parse(raw[..cut].to_vec(), None);
        }
        for at in 0..raw.len() {
            let mut broken = raw.clone();
            broken[at] ^= 0xFF;
            let _ = Livery::parse(broken, None);
        }
        let mut locked = raw;
        locked[8] = 1;
        assert!(Livery::parse(locked, None).unwrap_err().0.contains("locked"));
    }
}
