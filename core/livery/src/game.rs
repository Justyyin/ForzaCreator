//! Vinyl groups as the games store them: a folder with the files C_group and header.

use crate::{Error, Kind, Layer, Project, Result, Transform, err, shapes};
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use glam::{DAffine2, DVec2};
use std::io::{Read, Write};

const MAGIC: &[u8] = b"gyvl";
const PLACE: usize = 0x0C;
const ROOT: usize = 0x1D;
/// Position, size and angle of a layer cannot be further out than this.
const FAR: f32 = 50_000.0;
pub(crate) const LOGO: u16 = 0x8000;

/// Length packed, length unpacked, zlib data
pub fn unpack(file: &[u8]) -> Result<Vec<u8>> {
    if file.starts_with(MAGIC) {
        return Ok(file.to_vec());
    }
    let size = |at: usize| file.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let (Some(packed), Some(whole)) = (size(0), size(4)) else { return err("This is not a vinyl group") };
    let Some(data) = file.get(8..8 + packed).filter(|_| whole < 1 << 28) else { return err("This is not a vinyl group") };
    let mut out = Vec::new();
    ZlibDecoder::new(data).read_to_end(&mut out).map_err(|_| Error("The vinyl group is damaged".into()))?;
    if out.len() == whole && out.starts_with(MAGIC) { Ok(out) } else { err("This is not a vinyl group") }
}

pub fn pack(payload: &[u8]) -> Result<Vec<u8>> {
    let mut packer = ZlibEncoder::new(Vec::new(), Compression::default());
    let data = packer.write_all(payload).and_then(|()| packer.finish()).map_err(|e| Error(e.to_string()))?;
    let mut out = (data.len() as u32).to_le_bytes().to_vec();
    out.extend((payload.len() as u32).to_le_bytes());
    out.extend(data);
    Ok(out)
}

struct Reader<'a> {
    data: &'a [u8],
    /// 1 to 3; games keep older ones in their saves
    generation: u8,
}

struct Header {
    children: Vec<bool>,
    mask: bool,
    /// First byte after it
    end: usize,
}

impl Reader<'_> {
    fn byte(&self, at: usize) -> Option<u8> {
        self.data.get(at).copied()
    }
    fn u16(&self, at: usize) -> Option<u16> {
        Some(u16::from_le_bytes(self.data.get(at..at + 2)?.try_into().ok()?))
    }
    fn f32(&self, at: usize) -> Option<f32> {
        Some(f32::from_le_bytes(self.data.get(at..at + 4)?.try_into().ok()?)).filter(|v| v.is_finite())
    }

    /// Position, size, angle
    fn placement(&self, at: usize) -> Option<Transform> {
        let v = [self.f32(at)?, self.f32(at + 4)?, self.f32(at + 8)?, self.f32(at + 12)?];
        let sensible = v[0].abs() < FAR && v[1].abs() < FAR && v[2].abs() > 1e-6 && v[2].abs() < 10_000.0 && v[3].abs() <= 10_000.0;
        // Tiny numbers are bytes of something else.
        let real = v.iter().all(|v| *v == 0.0 || v.abs() > 1e-20);
        (sensible && real).then(|| Transform {
            position: DVec2::new(v[0].into(), v[1].into()),
            scale: DVec2::splat(v[2].into()),
            rotation: v[3].into(),
            skew: 0.0,
        })
    }

    fn shape(&self, at: usize) -> Option<Layer> {
        let id = self.u16(at)?;
        let v: Vec<f32> = (0..6).map(|i| self.f32(at + 2 + i * 4)).collect::<Option<_>>()?;
        let color: [u8; 4] = self.data.get(at + 26..at + 30)?.try_into().ok()?;
        let sensible = v[0].abs() <= 10_000.0 && v[1..].iter().all(|v| v.abs() < FAR) && v.iter().all(|v| *v == 0.0 || v.abs() > 1e-20);
        if !sensible || !(shapes::known(id) || id > LOGO) {
            return None;
        }
        let logo = (id > LOGO).then(|| u32::from(id & !LOGO));
        let color = [color[2], color[1], color[0], color[3]];
        let mut layer = Layer::shape(if logo.is_some() { 0 } else { id }, color);
        if let Some(logo) = logo {
            layer.name = format!("Logo {logo}");
            layer.kind = Kind::Shape { shape: 0, logo: Some(logo), color, mask: false };
        }
        layer.transform = Transform {
            position: DVec2::new(v[1].into(), v[2].into()),
            scale: DVec2::new(v[3].into(), v[4].into()),
            rotation: v[0].into(),
            skew: v[5].into(),
        };
        Some(layer)
    }

    /// Number and kinds of the children; `at` is the marker 20 or 60, or directly the number.
    fn header(&self, at: usize, root: bool) -> Option<Header> {
        let marker = self.byte(at)?;
        let counted = matches!(marker, 0x20 | 0x60);
        for start in if counted { [at + 1, at] } else { [at, at + 1] } {
            if start == at + 1 && !counted && marker != 0 {
                continue;
            }
            let (count, blocks) = (usize::from(self.u16(start)?), usize::from(self.u16(start + 2)?));
            // The first group may store fewer bits; the rest are shapes.
            let fits = blocks == count.div_ceil(8) || root && blocks <= count.div_ceil(8);
            let end = start + 6 + blocks;
            if count == 0 || !fits || end > self.data.len() {
                continue;
            }
            let bit = |i: usize| self.data.get(start + 6 + i / 8).is_some_and(|b| i / 8 < blocks && b >> (i % 8) & 1 == 1);
            return Some(Header { children: (0..count).map(bit).collect(), mask: counted && marker == 0x60, end });
        }
        None
    }

    /// Children in order; returns where they end.
    fn children(&self, header: &Header, place: DAffine2, mask: bool, depth: usize) -> Result<(Vec<Layer>, usize)> {
        if depth > 64 {
            return err("The groups are nested too deeply");
        }
        let marker = if self.generation == 3 { 2 } else { 1 };
        let mut at = header.end;
        let mut list: Vec<Layer> = Vec::new();
        for group in &header.children {
            // Zeros and ones between the records close groups before them.
            let controls = |at: usize| (0..80).take_while(move |k| *k == 0 || self.byte(at + k - 1).is_some_and(|b| b <= 1));
            if !group {
                let found = controls(at).find_map(|k| (self.byte(at + k) == Some(marker)).then(|| Some((k, self.shape(at + k + 1)?)))?);
                let Some((k, mut layer)) = found else { return err(format!("Unknown record at byte {at} of the group")) };
                // An odd byte in front masks the shape before it.
                if self.generation == 3 && k > 0 && self.byte(at + k - 1) == Some(1) {
                    mask_previous(&mut list);
                }
                if let (true, Kind::Shape { mask, .. }) = (mask, &mut layer.kind) {
                    *mask = true;
                }
                layer.transform = Transform::from_matrix(place * layer.transform.matrix());
                list.push(layer);
                at += k + 31;
                continue;
            }
            let framed = controls(at).find_map(|k| {
                let start = at + k + 1;
                let mut own = (self.byte(at + k) == Some(self.generation)).then(|| self.placement(start))??;
                let mut next = start + 16;
                let mut found = self.header(next, false);
                if found.is_none() {
                    // Attributes: an identity and a height of its own
                    let flags = self.byte(next)?;
                    next += 1 + if flags & 0x01 != 0 { 8 } else { 0 };
                    if flags & 0x10 != 0 {
                        own.scale.y = self.f32(next)?.into();
                        next += 4;
                    }
                    found = self.header(next, false);
                }
                Some((k, own, found?))
            });
            // A group without a placement of its own starts with its number of children.
            let (own, inner) = match framed {
                Some((k, own, inner)) => {
                    if self.generation == 3 && k > 0 && self.byte(at) == Some(1) {
                        mask_previous(&mut list);
                    }
                    (own, inner)
                }
                None => match controls(at).find_map(|k| self.header(at + k, false)) {
                    Some(inner) => (Transform::default(), inner),
                    None => return err(format!("Unknown group at byte {at}")),
                },
            };
            let (children, end) = self.children(&inner, place * own.matrix(), mask || inner.mask, depth + 1)?;
            let name = format!("Group ({})", children.len());
            list.push(Layer::group(&name, children));
            at = end;
        }
        Ok((list, at))
    }
}

/// Only colorless shapes mask; others carry the mark by accident.
fn mask_previous(list: &mut [Layer]) {
    if let Some(Layer { kind: Kind::Shape { mask, color, .. }, .. }) = list.last_mut()
        && color[0] == color[1]
        && color[1] == color[2]
    {
        *mask = true;
    }
}

/// Reads C_group, with the content of the file "header" next to it.
pub fn read(file: &[u8], header: Option<Vec<u8>>) -> Result<Project> {
    let data = unpack(file)?;
    if data.get(ROOT) == Some(&0x21) {
        return err("The creator locked this vinyl group. It cannot be opened.");
    }
    let generation = data.get(PLACE).copied().filter(|g| (1..=3).contains(g));
    let Some(generation) = generation else { return err("This version of vinyl groups is not known") };
    let reader = Reader { data: &data, generation };
    let place = reader.placement(PLACE + 1).unwrap_or_default();
    let Some(root) = reader.header(ROOT, true) else { return err("The vinyl group has no layers") };
    let (mut children, end) = reader.children(&root, place.matrix(), root.mask, 0)?;
    // The mark for the last shape stands at the end.
    if generation == 3 && data.get(end) == Some(&1) {
        mask_previous(&mut children);
    }
    let name = header.as_deref().and_then(header_name).unwrap_or("Vinyl group".into());
    Ok(Project { name, root: Layer::group("Project", children), document: None, header, livery: None, paint: Vec::new(), pictures: Default::default() })
}

// ---------------------------------------------------------------- writing, third generation (FH4, FH5, FH6)

/// A layer as the game has it: empty groups are gone and groups with one child are that child.
pub(crate) enum Item<'a> {
    Shape(&'a Layer, Transform),
    Group(Vec<Item<'a>>),
}

pub(crate) fn items<'a>(layers: &'a [Layer], place: DAffine2) -> Vec<Item<'a>> {
    let mut out = Vec::new();
    for layer in layers.iter().filter(|l| l.visible) {
        let own = place * layer.transform.matrix();
        match &layer.kind {
            Kind::Group(children) => {
                let mut inner = items(children, own);
                match inner.len() {
                    0 => {}
                    1 => out.append(&mut inner),
                    _ => out.push(Item::Group(inner)),
                }
            }
            Kind::Shape { .. } => out.push(Item::Shape(layer, Transform::from_matrix(own))),
            Kind::Other => {}
        }
    }
    out
}

fn masked(layer: &Layer) -> bool {
    matches!(layer.kind, Kind::Shape { mask: true, .. })
}

impl Item<'_> {
    pub(crate) fn all_masked(&self) -> bool {
        match self {
            Self::Shape(layer, _) => masked(layer),
            Self::Group(children) => children.iter().all(Self::all_masked),
        }
    }
    fn bounds(&self, low: &mut DVec2, high: &mut DVec2) {
        match self {
            Self::Shape(_, place) => {
                let m = place.matrix();
                for corner in [DVec2::new(-64.0, -64.0), DVec2::new(64.0, -64.0), DVec2::new(64.0, 64.0), DVec2::new(-64.0, 64.0)] {
                    let p = m.transform_point2(corner);
                    (*low, *high) = (low.min(p), high.max(p));
                }
            }
            Self::Group(children) => children.iter().for_each(|c| c.bounds(low, high)),
        }
    }
    pub(crate) fn count(&self) -> usize {
        match self {
            Self::Shape(..) => 1,
            Self::Group(children) => children.iter().map(Self::count).sum(),
        }
    }
    pub(crate) fn ends_masked(&self) -> bool {
        match self {
            Self::Shape(layer, _) => masked(layer),
            Self::Group(children) => children.last().is_some_and(Self::ends_masked),
        }
    }
    /// Whether nothing was changed
    pub(crate) fn same(&self, other: &Self) -> bool {
        self.compare(other, &|a, b| a.0.kind == b.0.kind && a.1 == b.1)
    }
    /// Whether both look alike in the game, which stores shorter numbers
    pub(crate) fn close(&self, other: &Self) -> bool {
        self.compare(other, &|a, b| {
            let (Kind::Shape { shape, logo, color, mask }, Kind::Shape { shape: s, logo: l, color: c, mask: m }) = (&a.0.kind, &b.0.kind) else {
                return false;
            };
            let colored = color[0] != color[1] || color[1] != color[2];
            let (a, b) = (a.1.matrix(), b.1.matrix());
            let size = b.matrix2.x_axis.length().max(b.matrix2.y_axis.length()).max(1.0);
            (shape, logo, color) == (s, l, c) && (mask == m || colored) && a.translation.distance(b.translation) < 0.5 && a.matrix2.abs_diff_eq(b.matrix2, 0.01 * size)
        })
    }
    fn compare(&self, other: &Self, equal: &impl Fn((&Layer, &Transform), (&Layer, &Transform)) -> bool) -> bool {
        match (self, other) {
            (Self::Shape(a, x), Self::Shape(b, y)) => equal((a, x), (b, y)),
            (Self::Group(a), Self::Group(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.compare(b, equal)),
            _ => false,
        }
    }
    /// How many groups end together with this one
    fn depth(&self) -> usize {
        match self {
            Self::Shape(..) => 0,
            Self::Group(children) => 1 + children.last().map_or(0, Self::depth),
        }
    }
}

pub(crate) fn middle(items: &[Item]) -> DVec2 {
    let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    items.iter().for_each(|i| i.bounds(&mut low, &mut high));
    (low + high) / 2.0
}

pub(crate) fn write_header(out: &mut Vec<u8>, children: &[Item], mask: bool) -> Result<()> {
    let Ok(count) = u16::try_from(children.len()) else { return err("A group can hold at most 65535 layers") };
    let blocks = children.len().div_ceil(8);
    out.push(if mask { 0x60 } else { 0x20 });
    out.extend(count.to_le_bytes());
    out.extend((blocks as u16).to_le_bytes());
    out.extend([0, 0]);
    let mut bits = vec![0u8; blocks];
    for (i, _) in children.iter().enumerate().filter(|(_, c)| matches!(c, Item::Group(_))) {
        bits[i / 8] |= 1 << (i % 8);
    }
    out.extend(bits);
    Ok(())
}

/// The record of a shape without the state in front of it. Tells whether it is a mask.
pub(crate) fn write_shape(out: &mut Vec<u8>, layer: &Layer, place: &Transform, origin: DVec2) -> Result<bool> {
    let Kind::Shape { shape, logo, color, mask } = &layer.kind else { return Ok(false) };
    if logo.is_some_and(|l| l >= crate::own::FIRST) {
        return err(format!("The picture \"{}\" has to become shapes first", layer.name));
    }
    let id = logo.map_or(*shape, |l| LOGO | l as u16);
    if id == 0 {
        return err(format!("The layer \"{}\" has no shape", layer.name));
    }
    out.push(2);
    out.extend(id.to_le_bytes());
    let values = [place.rotation, place.position.x - origin.x, place.position.y - origin.y, place.scale.x, place.scale.y, place.skew];
    values.iter().for_each(|v| out.extend((*v as f32).to_le_bytes()));
    out.extend([color[2], color[1], color[0], color[3]]);
    Ok(*mask)
}

/// `previous_mask`: the shape before masks, which the next record has to tell.
fn write_children(out: &mut Vec<u8>, children: &[Item], origin: DVec2, previous_mask: &mut bool) -> Result<()> {
    let mut before: Option<&Item> = None;
    for child in children {
        let depth = before.map_or(0, Item::depth);
        match child {
            Item::Group(inner) => {
                let mut lead = match before {
                    None => vec![3],
                    Some(_) if depth == 0 => vec![0, 3],
                    Some(_) => std::iter::once(0).chain(std::iter::repeat_n(1, depth)).chain([3]).collect(),
                };
                if std::mem::take(previous_mask) && lead[0] == 0 {
                    lead[0] = 1;
                }
                out.extend(lead);
                let own = middle(inner);
                for v in [own.x - origin.x, own.y - origin.y, 1.0, 0.0] {
                    out.extend((v as f32).to_le_bytes());
                }
                write_header(out, inner, child.all_masked())?;
                write_children(out, inner, own, previous_mask)?;
            }
            Item::Shape(layer, place) => {
                if depth > 0 {
                    out.push(0);
                    out.extend(std::iter::repeat_n(1, depth - 1));
                }
                if before.is_some() {
                    out.push(u8::from(depth > 0 || *previous_mask));
                }
                *previous_mask = write_shape(out, layer, place, origin)?;
            }
        }
        before = Some(child);
    }
    Ok(())
}

/// The file C_group for FH4, FH5 and FH6. The artwork is centred, as the game expects it.
pub fn write(project: &Project) -> Result<Vec<u8>> {
    let children = items(project.root.children(), project.root.transform.matrix());
    if children.is_empty() {
        return err("There is no visible layer to export");
    }
    let mut out = MAGIC.to_vec();
    out.extend(1u32.to_le_bytes());
    out.extend([0; 4]);
    out.push(3);
    [0f32, 0.0, 1.0, 0.0].iter().for_each(|v| out.extend(v.to_le_bytes()));
    write_header(&mut out, &children, false)?;
    let mut mask = false;
    write_children(&mut out, &children, middle(&children), &mut mask)?;
    out.push(u8::from(mask));
    out.extend(std::iter::repeat_n(1, children.last().map_or(0, Item::depth) + 1));
    pack(&out)
}

// ---------------------------------------------------------------- header

pub(crate) fn header_name(header: &[u8]) -> Option<String> {
    let length = u32::from_le_bytes(header.get(4..8)?.try_into().ok()?) as usize;
    let text = header.get(8..8 + length.checked_mul(2)?)?;
    let units: Vec<u16> = text.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
    Some(String::from_utf16_lossy(&units)).filter(|n| !n.is_empty())
}

/// Where the number of layers stands in the file "header"
pub(crate) fn header_count(header: &[u8]) -> Option<usize> {
    let number = |at: usize| Some(u32::from_le_bytes(header.get(at..at.checked_add(4)?)?.try_into().ok()?) as usize);
    let version = number(0)?;
    let (marker, category) = match version {
        0..=2 => (1, 0),
        4 | 6 => (5, 0),
        7 => (9, 0),
        9 => (9, 4),
        _ => return None,
    };
    // Name and description, then date, a block and the creator
    let mut at = 4usize;
    for skip in [0, 0, 4 + 16 + 8] {
        at += skip;
        at = at.checked_add(4)?.checked_add(number(at)?.checked_mul(2)?)?;
    }
    if version < 2 {
        return Some(at + 16 + version).filter(|at| at + 4 <= header.len());
    }
    at += 28;
    (header.get(at) == Some(&1)).then_some(at + marker + category)
}

/// The file "header" of a new draft, version 7 (FH6). `date` is year and month, `id` a new random number.
pub fn draft_header(name: &str, layers: usize, date: (u16, u8), id: [u8; 16]) -> Vec<u8> {
    let units: Vec<u16> = name.encode_utf16().take(64).collect();
    let mut out = 7u32.to_le_bytes().to_vec();
    out.extend((units.len() as u32).to_le_bytes());
    units.iter().for_each(|u| out.extend(u.to_le_bytes()));
    out.extend([0; 4]); // no description: a draft
    out.extend(date.0.to_le_bytes());
    out.extend([date.1, 0]);
    let mut block = [0u8; 16];
    block[12] = 2;
    out.extend(block);
    out.extend([0; 8 + 4 + 28]); // creator, its name, section
    out.extend([1, 2, 0, 0, 0, 0, 0, 0, 0]);
    out.extend((layers as u32).to_le_bytes());
    out.extend([0; 4]); // car
    out.extend(id);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Project {
        let place = |x: f64, y: f64, sx: f64, sy: f64, rotation: f64, skew: f64| Transform {
            position: DVec2::new(x, y),
            scale: DVec2::new(sx, sy),
            rotation,
            skew,
        };
        let shape = |id: u16, t: Transform, color: [u8; 4]| Layer { transform: t, ..Layer::shape(id, color) };
        let mut mask = shape(102, place(5.0, 5.0, 0.2, 0.2, 0.0, 0.0), [0, 0, 0, 255]);
        if let Kind::Shape { mask, .. } = &mut mask.kind {
            *mask = true;
        }
        let inner = Layer::group("inner", vec![shape(103, place(0.0, 10.0, 1.0, -0.5, 45.0, 0.0), [1, 2, 3, 128]), shape(105, place(9.0, 0.0, 0.3, 0.3, 0.0, 0.2), [9, 8, 7, 255])]);
        let mut outer = Layer::group("outer", vec![shape(101, place(-40.0, 0.0, 2.0, 0.1, 10.0, 0.0), [200, 0, 0, 255]), inner]);
        outer.transform = place(100.0, -20.0, 0.5, 0.5, 90.0, 0.0);
        let children = vec![
            shape(101, place(-200.0, 50.0, 1.0, 1.0, 0.0, 0.0), [255, 255, 0, 255]),
            mask.clone(),
            outer.clone(),
            outer,
            shape(108, place(0.0, 0.0, 0.7, 0.7, 350.0, 0.0), [0, 0, 255, 255]),
            Layer::group("one", vec![mask]),
        ];
        Project { root: Layer::group("Project", children), ..Project::default() }
    }

    fn flat(project: &Project) -> Vec<(DAffine2, Kind)> {
        let mut out = Vec::new();
        project.root.walk(DAffine2::IDENTITY, &mut Vec::new(), &mut |layer, place, _| out.push((place, layer.kind.clone())));
        out
    }

    #[test]
    fn groups_come_back_from_the_game_file() {
        let project = sample();
        let file = write(&project).unwrap();
        let header = draft_header("Flamme ä", 9, (2026, 12), [7; 16]);
        assert_eq!(header_count(&header).map(|at| header[at]), Some(9));
        let again = read(&file, Some(header)).unwrap();
        assert_eq!(again.name, "Flamme ä");
        let (a, b) = (flat(&project), flat(&again));
        assert_eq!(a.len(), b.len());
        // The artwork is centred, everything else stays.
        let shift = a[0].0.translation - b[0].0.translation;
        for (i, ((pa, ka), (pb, kb))) in a.iter().zip(&b).enumerate() {
            assert_eq!(ka, kb, "layer {i}");
            assert!((pa.translation - pb.translation).distance(shift) < 1e-3 && pa.matrix2.abs_diff_eq(pb.matrix2, 1e-4), "layer {i}: {pa:?} {pb:?}");
        }
        // Writing it again changes nothing.
        assert_eq!(unpack(&write(&again).unwrap()).unwrap().len(), unpack(&file).unwrap().len());
        assert!(matches!(again.root.children()[2].kind, Kind::Group(_)));
    }

    #[test]
    fn locked_and_broken_files_are_refused() {
        let mut data = unpack(&write(&sample()).unwrap()).unwrap();
        for cut in [30, 40, 100, data.len() / 2] {
            assert!(read(&data[..cut], None).is_err(), "{cut}");
        }
        data[ROOT] = 0x21;
        assert!(read(&data, None).unwrap_err().0.contains("locked"));
        assert!(read(b"nothing at all", None).is_err());
    }

    #[test]
    fn projects_keep_what_this_program_does_not_know() {
        let mut project = sample();
        project.document = Some(serde_json::json!({"format": "fls_editor_project", "version": 8, "livery_paint": [1, 2]}));
        let again = crate::project::read(&crate::project::write(&project).unwrap()).unwrap();
        assert_eq!(flat(&project), flat(&again));
        assert_eq!(again.document.unwrap()["livery_paint"][1], 2);
    }
}
