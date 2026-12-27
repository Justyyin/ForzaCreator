//! What the resources of GTA IV and GTA V have in common: memory saved as it is, with pointers of 4 or 8 bytes, and
//! the same way to store corners. On top of it: putting other triangles into a model that exists.

use crate::{Error, Result, err, geometry::Geometry};
use glam::{Mat4, Vec2, Vec3};
use std::{collections::HashMap, ops::Range};

/// Where the first structure of every resource is
pub const ROOT: u64 = 0x5000_0000;

pub trait Memory {
    /// Pointers have 8 bytes.
    const WIDE: bool;
    fn bytes(&self) -> &[u8];
    fn bytes_mut(&mut self) -> &mut Vec<u8>;
    /// Bytes of the first part; the second one follows it.
    fn system(&self) -> usize;
    fn grow_system(&mut self, by: usize);

    fn place(&self, p: u64, size: usize) -> Result<Range<usize>> {
        let low = (p & 0xFFF_FFFF) as usize;
        let start = match p >> 28 {
            5 => low,
            6 => self.system() + low,
            _ => return err("The file is damaged: a place in it does not exist"),
        };
        match start.checked_add(size) {
            Some(end) if end <= self.bytes().len() => Ok(start..end),
            _ => err("The file is damaged: a part reaches past its end"),
        }
    }
    fn at(&self, p: u64, size: usize) -> Result<&[u8]> {
        Ok(&self.bytes()[self.place(p, size)?])
    }
    fn u8(&self, p: u64) -> Result<u8> {
        Ok(self.at(p, 1)?[0])
    }
    fn u16(&self, p: u64) -> Result<u16> {
        Ok(u16::from_le_bytes(self.at(p, 2)?.try_into().unwrap()))
    }
    fn u32(&self, p: u64) -> Result<u32> {
        Ok(u32::from_le_bytes(self.at(p, 4)?.try_into().unwrap()))
    }
    fn u64(&self, p: u64) -> Result<u64> {
        Ok(u64::from_le_bytes(self.at(p, 8)?.try_into().unwrap()))
    }
    /// A pointer, or none for 0
    fn pointer(&self, p: u64) -> Result<Option<u64>> {
        Ok(Some(if Self::WIDE { self.u64(p)? } else { self.u32(p)?.into() }).filter(|v| *v != 0))
    }
    fn need(&self, p: u64) -> Result<u64> {
        self.pointer(p)?.ok_or_else(|| Error("The file is damaged: a part is missing".into()))
    }
    fn floats<const N: usize>(&self, p: u64) -> Result<[f32; N]> {
        let b = self.at(p, N * 4)?;
        Ok(std::array::from_fn(|i| f32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap())))
    }
    fn text(&self, p: u64) -> Result<String> {
        let mut out = String::new();
        for i in 0..256 {
            match self.u8(p + i)? {
                0 => break,
                c => out.push(c as char),
            }
        }
        Ok(out)
    }
    /// A list of pointers: its place, then the number of them
    fn list(&self, p: u64) -> Result<Vec<u64>> {
        let size = if Self::WIDE { 8 } else { 4 };
        let Some(at) = self.pointer(p)? else { return Ok(Vec::new()) };
        (0..u64::from(self.u16(p + size)?)).map(|i| self.need(at + size * i)).collect()
    }

    fn set(&mut self, p: u64, bytes: &[u8]) -> Result<()> {
        let place = self.place(p, bytes.len())?;
        self.bytes_mut()[place].copy_from_slice(bytes);
        Ok(())
    }
    fn set_pointer(&mut self, p: u64, to: u64) -> Result<()> {
        if Self::WIDE { self.set(p, &to.to_le_bytes()) } else { self.set(p, &(to as u32).to_le_bytes()) }
    }
    /// Adds bytes behind the first or the second part.
    fn add(&mut self, bytes: &[u8], second: bool) -> u64 {
        let (start, end) = if second { (self.system(), self.bytes().len()) } else { (0, self.system()) };
        let at = (end - start).next_multiple_of(16);
        let mut new = vec![0; at - (end - start)];
        new.extend(bytes);
        let count = new.len();
        self.bytes_mut().splice(end..end, new);
        if !second {
            self.grow_system(count);
        }
        (if second { 0x6000_0000 } else { ROOT }) + at as u64
    }
}

/// Where the fields of the structures are
pub struct Places {
    /// Of a drawable: shaders, skeleton, middle, lowest, highest, first of the lists of models, first of the distances
    pub drawable: [u64; 7],
    /// Of a model: list of geometries, boxes, numbers of shaders, binding
    pub model: [u64; 4],
    /// Bytes of a box
    pub bounds: usize,
    /// Of a geometry: corners, triangles, number of indices, of triangles, of corners, bones used, bytes of a corner
    pub geometry: [u64; 7],
    /// Of the corners: number, bytes of one, layout, first and second place of the data
    pub corners: [u64; 5],
    /// Of the triangles: number and place
    pub triangles: [u64; 2],
    /// Corners and triangles are in the second part.
    pub second: bool,
}

/// Fields of a corner: where, and in which form
pub type Fields = [Option<(usize, u8)>; 16];

pub fn fields(flags: u32, kinds: u64) -> Result<(Fields, usize)> {
    let (mut offset, mut out) = (0, [None; 16]);
    for (i, field) in out.iter_mut().enumerate().filter(|f| flags >> f.0 & 1 == 1) {
        let kind = (kinds >> (4 * i) & 15) as u8;
        *field = Some((offset, kind));
        offset += match kind {
            0 => 2,
            2 => 6,
            1 | 4 | 8 | 9 | 10 => 4,
            3 | 5 => 8,
            6 => 12,
            7 => 16,
            _ => return err("The corners of the model are stored in an unknown way"),
        };
    }
    Ok((out, offset))
}

pub fn half(b: [u8; 2]) -> f32 {
    let h = u16::from_le_bytes(b);
    let (sign, e, m) = (if h >> 15 == 1 { -1.0 } else { 1.0 }, i32::from(h >> 10 & 31), f32::from(h & 1023));
    sign * if e == 0 { m * 2f32.powi(-24) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) }
}

fn to_half(v: f32) -> [u8; 2] {
    let v = if v.is_finite() { v.clamp(-65504.0, 65504.0) } else { 0.0 };
    let (sign, a) = (if v.is_sign_negative() { 0x8000u16 } else { 0 }, v.abs());
    let bits = if a < 2f32.powi(-14) {
        (a * 2f32.powi(24)).round() as u16
    } else {
        let e = a.log2().floor() as i32;
        // Rounding up may reach the next power; the sum carries over by itself.
        (((e + 15) as u16) << 10) + ((a / 2f32.powi(e) - 1.0) * 1024.0).round() as u16
    };
    (sign | bits.min(0x7BFF)).to_le_bytes()
}

const MOST_TRIANGLES: usize = 10_000_000;

/// Triangles of a geometry by the bone they hang on most, in the axes of the game
pub fn read_geometry<M: Memory>(r: &M, places: &Places, at: u64, own: usize, skinned: bool) -> Result<Vec<(usize, Geometry)>> {
    let (o, c, t) = (&places.geometry, &places.corners, &places.triangles);
    let (vb, ib) = (r.need(at + o[0])?, r.need(at + o[1])?);
    let (count, stride) = if M::WIDE { (r.u32(vb + c[0])? as usize, r.u16(vb + c[1])? as usize) } else { (r.u16(vb + c[0])? as usize, r.u32(vb + c[1])? as usize) };
    let layout = r.need(vb + c[2])?;
    let (fields, least) = fields(r.u32(layout)?, r.u64(layout + 8)?)?;
    let Some((0, 6)) = fields[0] else { return err("The model has no positions") };
    if stride < least || stride == 0 {
        return err("The model is damaged");
    }
    let data = r.at(r.need(vb + c[3])?, count.checked_mul(stride).ok_or_else(|| Error("The model is damaged".into()))?)?;
    let corners = r.u32(ib + t[0])? as usize / 3 * 3;
    if corners / 3 > MOST_TRIANGLES {
        return err("The model has too many triangles");
    }
    let list: Vec<usize> = r.at(r.need(ib + t[1])?, corners * 2)?.as_chunks::<2>().0.iter().map(|b| usize::from(u16::from_le_bytes(*b))).collect();
    if list.iter().any(|i| *i >= count) {
        return err("The model is damaged: a triangle has no corner");
    }
    let used: Vec<u16> = match r.pointer(at + o[5])? {
        Some(p) => (0..u64::from(r.u16(at + o[6] + 2)?)).map(|i| r.u16(p + 2 * i)).collect::<Result<_>>()?,
        None => Vec::new(),
    };
    let float = |v: &[u8], o: usize| f32::from_le_bytes(v[o..o + 4].try_into().unwrap());
    let point = |v: &[u8], o: usize| Vec3::new(float(v, o), float(v, o + 4), float(v, o + 8));
    let corner = |i: usize| &data[i * stride..(i + 1) * stride];
    let bone = |v: &[u8]| {
        let (Some((w, wk)), Some((b, bk))) = (fields[1], fields[2]) else { return own };
        let most = (0..4).max_by_key(|k| (v[w + k], 4 - k)).expect("four");
        // Colors have their first and third byte the other way round than plain numbers in the older game.
        let most = if !M::WIDE && wk != bk { [2, 1, 0, 3][most] } else { most };
        used.get(v[b + most] as usize).map_or(v[b + most] as usize, |b| *b as usize)
    };
    let mut out: Vec<(usize, Geometry, HashMap<usize, u32>)> = Vec::new();
    for t in list.as_chunks::<3>().0 {
        let bone = if skinned { bone(corner(t[0])) } else { own };
        let slot = out.iter().position(|o| o.0 == bone).unwrap_or_else(|| {
            out.push((bone, Geometry { uvs: vec![Vec::new()], ..Geometry::default() }, HashMap::new()));
            out.len() - 1
        });
        let (_, g, known) = &mut out[slot];
        for i in t {
            let index = *known.entry(*i).or_insert_with(|| {
                let v = corner(*i);
                g.positions.push(point(v, 0));
                match fields[3] {
                    Some((o, 6 | 7)) => g.normals.push(point(v, o)),
                    Some((o, 10)) if M::WIDE => g.normals.push(Vec3::from(std::array::from_fn(|k| f32::from(v[o + k] as i8) / 127.0)).normalize_or_zero()),
                    Some((o, 10)) => {
                        let all = u32::from_le_bytes(v[o..o + 4].try_into().unwrap());
                        g.normals.push(Vec3::from(std::array::from_fn(|k| ((all >> (10 * k)) << 22) as i32 as f32 / (511u32 << 22) as f32)).normalize_or_zero());
                    }
                    _ => {}
                }
                let uv = match fields[6] {
                    Some((o, 5..=7)) => Vec2::new(float(v, o), float(v, o + 4)),
                    Some((o, 1..=3)) => Vec2::new(half([v[o], v[o + 1]]), half([v[o + 2], v[o + 3]])),
                    _ => Vec2::ZERO,
                };
                g.uvs[0].push(Vec2::new(uv.x, 1.0 - uv.y));
                g.positions.len() as u32 - 1
            });
            g.indices.push(index);
        }
    }
    Ok(out.into_iter().map(|o| (o.0, o.1)).collect())
}

/// One geometry of a model that exists
#[derive(Clone, Debug)]
pub struct Slot {
    pub at: u64,
    pub model: u64,
    /// Where the number of its shader stands
    shader_at: Option<u64>,
    pub shader: usize,
    pub bone: usize,
    pub skinned: bool,
    used: Option<(u64, Vec<u16>)>,
    layout: u64,
}

/// Triangles for a slot, in the axes of the game and around the car's middle
pub struct Fill {
    pub geometry: Geometry,
    pub shader: usize,
    pub bone: usize,
}

pub struct Refit<'a, M: Memory> {
    pub file: &'a mut M,
    places: &'static Places,
    pub slots: Vec<Slot>,
    taken: Vec<bool>,
    /// Places of data that is not needed any more
    free: Vec<(u64, usize)>,
    /// Shaders that were used, with the layout their corners have, for models that bend and those that do not
    pub(crate) layouts: HashMap<(usize, bool), u64>,
}

impl<'a, M: Memory> Refit<'a, M> {
    /// Takes the finest version of a drawable apart. The others are switched off.
    pub fn new(file: &'a mut M, places: &'static Places, drawable: u64) -> Result<Self> {
        let size = if M::WIDE { 8 } else { 4 };
        let lists: Vec<u64> = (0..4).map(|i| drawable + places.drawable[5] + size * i).collect();
        let Some(finest) = lists.iter().position(|l| file.pointer(*l).ok().flatten().is_some()) else { return err("There is no model in this file") };
        let models = file.list(file.need(lists[finest])?)?;
        let mut out = Self { file, places, slots: Vec::new(), taken: Vec::new(), free: Vec::new(), layouts: HashMap::new() };
        for model in models {
            out.slots_of(model)?;
        }
        out.taken = vec![false; out.slots.len()];
        for (i, list) in lists.iter().enumerate() {
            if i != finest {
                out.file.set_pointer(*list, 0)?;
            }
            out.file.set(drawable + places.drawable[6] + 4 * i as u64, &9999f32.to_le_bytes())?;
        }
        if finest != 0 {
            let to = out.file.need(lists[finest])?;
            out.file.set_pointer(lists[0], to)?;
            out.file.set_pointer(lists[finest], 0)?;
        }
        Ok(out)
    }

    fn slots_of(&mut self, model: u64) -> Result<()> {
        let (f, m, g, c, t) = (&*self.file, &self.places.model, &self.places.geometry, &self.places.corners, &self.places.triangles);
        let shaders = f.pointer(model + m[2])?;
        let binding = f.u32(model + m[3])?;
        let (skinned, bone) = (binding >> 8 & 0xFF != 0, (binding >> 24) as usize);
        for (i, at) in f.list(model + m[0])?.into_iter().enumerate() {
            let shader_at = shaders.map(|s| s + 2 * i as u64);
            let shader = shader_at.map_or(Ok(0), |s| f.u16(s))? as usize;
            let used = match f.pointer(at + g[5])? {
                Some(p) => Some((p, (0..u64::from(f.u16(at + g[6] + 2)?)).map(|k| f.u16(p + 2 * k)).collect::<Result<Vec<_>>>()?)).filter(|u| !u.1.is_empty()),
                None => None,
            };
            let (corners, triangles) = (f.need(at + g[0])?, f.need(at + g[1])?);
            let layout = f.need(corners + c[2])?;
            let weights = f.u32(layout)? & 6 == 6;
            let size = |p: u64, wide: bool| if wide { f.u32(p).map(|v| v as usize) } else { f.u16(p).map(usize::from) };
            let bytes = size(corners + c[0], M::WIDE)? * size(corners + c[1], !M::WIDE)?;
            let (data, list) = (f.need(corners + c[3])?, f.need(triangles + t[1])?);
            let indices = f.u32(triangles + t[0])? as usize * 2;
            for (p, n) in [(data, bytes), (list, indices)] {
                // Two geometries may share their data.
                if f.place(p, n).is_ok() && !self.free.iter().any(|x| p < x.0 + x.1 as u64 && x.0 < p + n as u64) {
                    self.free.push((p, n));
                }
            }
            self.layouts.entry((shader, skinned && weights)).or_insert(layout);
            self.slots.push(Slot { at, model, shader_at, shader, bone, skinned: skinned && weights, used, layout });
        }
        Ok(())
    }

    /// Half the height of what the drawable shows now
    pub fn radius(&self) -> Result<f32> {
        let (mut low, mut high) = (f32::MAX, f32::MIN);
        for s in &self.slots {
            for (_, g) in read_geometry(&*self.file, self.places, s.at, s.bone, false)? {
                g.positions.iter().for_each(|p| (low, high) = (low.min(p.z), high.max(p.z)));
            }
        }
        Ok(((high - low) / 2.0).max(0.0))
    }

    /// Whether a shader can be used at all
    pub fn has_shader(&self, shader: usize) -> bool {
        self.layouts.keys().any(|k| k.0 == shader)
    }

    /// The best geometry for a fill; it may change what the geometry hangs on.
    fn find(&mut self, fill: &Fill) -> Result<Option<usize>> {
        let ready = |s: &Slot| s.shader_at.is_some() && self.layouts.contains_key(&(fill.shader, s.skinned)) || s.shader == fill.shader;
        let free = |i: &usize| !self.taken[*i];
        let holds = |s: &Slot| if s.skinned { s.used.as_ref().map_or(fill.bone < 256, |u| u.1.iter().any(|b| usize::from(*b) == fill.bone)) } else { s.bone == fill.bone };
        let all = || (0..self.slots.len()).filter(free).filter(|i| ready(&self.slots[*i]));
        if let Some(i) = all().filter(|i| holds(&self.slots[*i])).max_by_key(|i| self.slots[*i].shader == fill.shader) {
            return Ok(Some(i));
        }
        // A geometry that bends can be given another bone, and a model nothing is in yet can hang on another one.
        if let Some(i) = all().find(|i| self.slots[*i].skinned) {
            let slot = &mut self.slots[i];
            let (at, used) = slot.used.as_mut().expect("one without holds every bone");
            used[0] = fill.bone as u16;
            let (at, bone) = (*at, used[0]);
            // The list may belong to several geometries.
            if self.slots.iter().enumerate().any(|(k, s)| k != i && s.used.as_ref().is_some_and(|u| u.0 == at)) {
                let list: Vec<u8> = self.slots[i].used.as_ref().expect("checked").1.iter().flat_map(|b| b.to_le_bytes()).collect();
                let new = self.file.add(&list, false);
                self.file.set_pointer(self.slots[i].at + self.places.geometry[5], new)?;
                self.slots[i].used.as_mut().expect("checked").0 = new;
            } else {
                self.file.set(at, &bone.to_le_bytes())?;
            }
            return Ok(Some(i));
        }
        let empty = |m: u64| (0..self.slots.len()).filter(|i| self.slots[*i].model == m).all(|i| !self.taken[i]);
        let Some(i) = all().find(|i| !self.slots[*i].skinned && empty(self.slots[*i].model)) else { return Ok(None) };
        let model = self.slots[i].model;
        self.file.set(model + self.places.model[3] + 3, &[fill.bone as u8])?;
        self.slots.iter_mut().filter(|s| s.model == model).for_each(|s| s.bone = fill.bone);
        Ok(Some(i))
    }

    fn store(&mut self, bytes: &[u8]) -> Result<u64> {
        let fits = (0..self.free.len()).filter(|i| self.free[*i].1 >= bytes.len()).min_by_key(|i| self.free[*i].1);
        let Some(i) = fits else { return Ok(self.file.add(bytes, self.places.second)) };
        let (at, size) = self.free[i];
        self.file.set(at, bytes)?;
        let used = bytes.len().next_multiple_of(16);
        self.free[i] = (at + used as u64, size.saturating_sub(used));
        Ok(at)
    }

    /// Puts triangles into a geometry. False when none is left.
    pub fn fill(&mut self, fill: &Fill, bones: &[Mat4]) -> Result<bool> {
        let g = &fill.geometry;
        if g.positions.len() > 65_535 || g.indices.is_empty() {
            return err("A part has too many corners, or no triangles");
        }
        let Some(i) = self.find(fill)? else { return Ok(false) };
        let slot = self.slots[i].clone();
        let layout = if slot.shader == fill.shader { slot.layout } else { self.layouts[&(fill.shader, slot.skinned)] };
        if let Some(at) = slot.shader_at {
            self.file.set(at, &(fill.shader as u16).to_le_bytes())?;
        }
        let place = if slot.skinned { Mat4::IDENTITY } else { bones.get(slot.bone).copied().unwrap_or(Mat4::IDENTITY).inverse() };
        let bone = if !slot.skinned { 0 } else { slot.used.as_ref().map_or(Some(fill.bone), |u| u.1.iter().position(|b| usize::from(*b) == fill.bone)).unwrap_or(0) as u8 };
        self.put(&slot, layout, g, place, bone)?;
        self.taken[i] = true;
        Ok(true)
    }

    fn put(&mut self, slot: &Slot, layout: u64, g: &Geometry, place: Mat4, bone: u8) -> Result<()> {
        let (fields, stride) = fields(self.file.u32(layout)?, self.file.u64(layout + 8)?)?;
        let stride = stride.max(usize::from(self.file.u16(layout + 4)?));
        let data = corners(g, &fields, stride, place, bone, M::WIDE);
        let list: Vec<u8> = g.indices.iter().flat_map(|i| (*i as u16).to_le_bytes()).collect();
        let (data, list) = (self.store(&data)?, self.store(&list)?);
        let (o, c, t) = (&self.places.geometry, &self.places.corners, &self.places.triangles);
        let (corners, triangles) = (self.file.need(slot.at + o[0])?, self.file.need(slot.at + o[1])?);
        let (count, indices) = (g.positions.len() as u32, g.indices.len() as u32);
        let f = &mut *self.file;
        f.set(slot.at + o[2], &indices.to_le_bytes())?;
        f.set(slot.at + o[3], &(indices / 3).to_le_bytes())?;
        f.set(slot.at + o[4], &(count as u16).to_le_bytes())?;
        f.set(slot.at + o[6], &(stride as u16).to_le_bytes())?;
        if M::WIDE {
            f.set(corners + c[0], &count.to_le_bytes())?;
            f.set(corners + c[1], &(stride as u16).to_le_bytes())?;
            // The place of the corners stands in the geometry once more.
            if f.pointer(slot.at + 0x78)?.is_some() {
                f.set_pointer(slot.at + 0x78, data)?;
            }
        } else {
            f.set(corners + c[0], &(count as u16).to_le_bytes())?;
            f.set(corners + c[1], &(stride as u32).to_le_bytes())?;
        }
        f.set_pointer(corners + c[2], layout)?;
        f.set_pointer(corners + c[3], data)?;
        if f.pointer(corners + c[4])?.is_some() {
            f.set_pointer(corners + c[4], data)?;
        }
        f.set(triangles + t[0], &indices.to_le_bytes())?;
        f.set_pointer(triangles + t[1], list)
    }

    /// Empties the geometries nothing was put into, and tells the game how large the model is now.
    pub fn finish(mut self, drawable: u64, low: Vec3, high: Vec3) -> Result<usize> {
        let nothing = Geometry { positions: vec![Vec3::ZERO; 3], normals: vec![Vec3::Z; 3], uvs: vec![vec![Vec2::ZERO; 3]], indices: vec![0, 1, 2], ..Geometry::default() };
        for i in (0..self.slots.len()).filter(|i| !self.taken[*i]).collect::<Vec<_>>() {
            let slot = self.slots[i].clone();
            self.put(&slot, slot.layout, &nothing, Mat4::IDENTITY, 0)?;
        }
        let (middle, radius) = ((low + high) / 2.0, (high - low).length() / 2.0);
        let four = |v: Vec3, w: f32| -> Vec<u8> { v.extend(w).to_array().iter().flat_map(|f| f.to_le_bytes()).collect() };
        let d = &self.places.drawable;
        let old = self.file.floats::<4>(drawable + d[2])?[3];
        // The fourth number of the middle is the radius in one game and unused in the other.
        self.file.set(drawable + d[2], &four(middle, if M::WIDE { radius } else { old }))?;
        for (at, v) in [(d[3], low), (d[4], high)] {
            let old = self.file.floats::<4>(drawable + at)?[3];
            self.file.set(drawable + at, &four(v, old))?;
        }
        let mut models: Vec<(u64, u64)> = Vec::new();
        for s in &self.slots {
            match models.iter_mut().find(|m| m.0 == s.model) {
                Some(m) => m.1 += 1,
                None => models.push((s.model, 1)),
            }
        }
        for (model, count) in models {
            let Some(boxes) = self.file.pointer(model + self.places.model[1])? else { continue };
            // One for each geometry, and one for all when there are several. They are around the bone, so a wide one is right everywhere.
            let one = if self.places.bounds == 32 { [four(low - high, 0.0), four(high - low, 0.0)].concat() } else { four(middle, radius * 1.5) };
            for i in 0..if count > 1 { count + 1 } else { 1 } {
                self.file.set(boxes + i * one.len() as u64, &one)?;
            }
        }
        Ok(self.taken.iter().filter(|t| **t).count())
    }
}

/// Corners in the form a layout wants. Fields without a value get one that does no harm.
fn corners(g: &Geometry, fields: &Fields, stride: usize, place: Mat4, bone: u8, wide: bool) -> Vec<u8> {
    let turn = glam::Mat3::from_mat4(place).inverse().transpose();
    let tangents = tangents(g);
    let mut out = vec![0; stride * g.positions.len()];
    for (i, v) in out.chunks_exact_mut(stride).enumerate() {
        let normal = (turn * g.normals.get(i).copied().unwrap_or(Vec3::Z)).normalize_or(Vec3::Z);
        let tangent = (turn * tangents[i]).normalize_or(Vec3::X);
        for (k, field) in fields.iter().enumerate() {
            let Some((o, kind)) = field else { continue };
            let (value, bytes) = match k {
                0 => (place.transform_point3(g.positions[i]).extend(1.0), None),
                1 => (glam::Vec4::X, Some([255, 0, 0, 0])),
                // Every weight means the same bone, whatever the order.
                2 => (glam::Vec4::splat(f32::from(bone)), Some([bone; 4])),
                3 => (normal.extend(0.0), None),
                4 => (glam::Vec4::ONE, Some([255; 4])),
                5 => (glam::Vec4::W, Some([0, 0, 0, 255])),
                6..=13 => {
                    let uv = g.uvs.get(k - 6).or(g.uvs.first()).and_then(|u| u.get(i)).copied().unwrap_or(Vec2::ZERO);
                    (Vec3::new(uv.x, uv.y, 0.0).extend(0.0), None)
                }
                14 => (tangent.extend(1.0), None),
                _ => (normal.cross(tangent).extend(0.0), None),
            };
            let all = value.to_array();
            let made: Vec<u8> = match kind {
                0..=3 => all[..usize::from(*kind) + 1].iter().flat_map(|f| to_half(*f)).collect(),
                4..=7 => all[..usize::from(*kind) - 3].iter().flat_map(|f| f.to_le_bytes()).collect(),
                10 if wide => all.iter().map(|f| (f.clamp(-1.0, 1.0) * 127.0).round() as i8 as u8).collect(),
                10 => {
                    let part = |f: f32| ((f.clamp(-1.0, 1.0) * 511.0).round() as i32 as u32) & 0x3FF;
                    (part(all[0]) | part(all[1]) << 10 | part(all[2]) << 20).to_le_bytes().to_vec()
                }
                _ => bytes.unwrap_or_else(|| all.map(|f| ((f * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0) as u8)).to_vec(),
            };
            v[*o..*o + made.len()].copy_from_slice(&made);
        }
    }
    out
}

pub(crate) fn tangents(g: &Geometry) -> Vec<Vec3> {
    let mut out = vec![Vec3::ZERO; g.positions.len()];
    let Some(uvs) = g.uvs.first().filter(|u| u.len() == g.positions.len()) else { return out };
    for t in g.indices.as_chunks::<3>().0 {
        let [a, b, c] = t.map(|i| i as usize);
        let (e1, e2, u1, u2) = (g.positions[b] - g.positions[a], g.positions[c] - g.positions[a], uvs[b] - uvs[a], uvs[c] - uvs[a]);
        let area = u1.perp_dot(u2);
        if area.abs() > 1e-12 {
            let along = (e1 * u2.y - e2 * u1.y) * area.signum();
            [a, b, c].iter().for_each(|i| out[*i] += along.normalize_or_zero());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_go_both_ways() {
        for v in [0.0f32, 1.0, -1.0, 0.333, 12.75, -0.00004, 0.99999, 1000.0] {
            assert!((half(to_half(v)) - v).abs() <= v.abs() * 0.001 + 1e-6, "{v}");
        }
        assert!(fields(1, 15).is_err());
        assert_eq!(fields(0b1001, 6 | 10 << 12).unwrap().1, 16);
    }
}
