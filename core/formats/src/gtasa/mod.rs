//! Files of GTA San Andreas, also used by MTA: models (DFF), textures (TXD), archives (IMG), collisions (COL)
//! and the text files with vehicles, handling and colors. Written after the public descriptions of the GTAMods wiki.

pub mod col;
pub mod data;
pub mod dff;
pub mod ifp;
pub mod img;
pub mod moon;
pub mod mta;
pub mod txd;

use crate::{Result, err};

/// Version of RenderWare in files of San Andreas: 3.6.0.3
pub const VERSION: u32 = 0x1803_FFFF;

pub const STRUCT: u32 = 0x01;
pub const STRING: u32 = 0x02;
pub const EXTENSION: u32 = 0x03;
pub const TEXTURE: u32 = 0x06;
pub const MATERIAL: u32 = 0x07;
pub const MATERIAL_LIST: u32 = 0x08;
pub const FRAME_LIST: u32 = 0x0E;
pub const GEOMETRY: u32 = 0x0F;
pub const CLUMP: u32 = 0x10;
pub const ATOMIC: u32 = 0x14;
pub const TEXTURE_NATIVE: u32 = 0x15;
pub const DICTIONARY: u32 = 0x16;
pub const GEOMETRY_LIST: u32 = 0x1A;
pub const BIN_MESH: u32 = 0x50E;
pub const COLLISION: u32 = 0x0253_F2FA;
pub const FRAME_NAME: u32 = 0x0253_F2FE;

/// One section of a RenderWare file. What is not understood is kept as it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Chunk {
    pub id: u32,
    pub version: u32,
    pub body: Body,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    Data(Vec<u8>),
    Chunks(Vec<Chunk>),
}

fn is_container(id: u32) -> bool {
    matches!(id, EXTENSION | TEXTURE | MATERIAL | MATERIAL_LIST | FRAME_LIST | GEOMETRY | CLUMP | ATOMIC | TEXTURE_NATIVE | DICTIONARY | GEOMETRY_LIST | 0x12)
}

fn read_list(data: &[u8], depth: usize) -> Option<Vec<Chunk>> {
    let (mut at, mut out) = (0, Vec::new());
    while at < data.len() {
        let word = |i: usize| Some(u32::from_le_bytes(data.get(at + i * 4..at + i * 4 + 4)?.try_into().ok()?));
        let (id, size, version) = (word(0)?, word(1)? as usize, word(2)?);
        let body = data.get(at + 12..(at + 12).checked_add(size)?)?;
        let inner = (is_container(id) && depth < 12).then(|| read_list(body, depth + 1)).flatten();
        out.push(Chunk { id, version, body: inner.map_or_else(|| Body::Data(body.to_vec()), Body::Chunks) });
        at += 12 + size;
    }
    Some(out)
}

/// The sections of a file. Zeros at the end, as archives add them, are left out.
pub fn read(data: &[u8]) -> Result<Vec<Chunk>> {
    let mut at = 0;
    while let Some(head) = data.get(at..at + 12) {
        let (id, size) = (u32::from_le_bytes(head[..4].try_into().unwrap()), u32::from_le_bytes(head[4..8].try_into().unwrap()) as usize);
        if id == 0 || at + 12 + size > data.len() {
            break;
        }
        at += 12 + size;
    }
    match read_list(&data[..at], 0) {
        Some(list) if !list.is_empty() => Ok(list),
        _ => err("This is not a RenderWare file, or it is damaged or locked"),
    }
}

pub fn write(chunks: &[Chunk]) -> Vec<u8> {
    let mut out = Vec::new();
    for chunk in chunks {
        let inner;
        let body = match &chunk.body {
            Body::Data(data) => data,
            Body::Chunks(all) => {
                inner = write(all);
                &inner
            }
        };
        for value in [chunk.id, body.len() as u32, chunk.version] {
            out.extend(value.to_le_bytes());
        }
        out.extend(body);
    }
    out
}

impl Chunk {
    pub fn data(id: u32, data: Vec<u8>) -> Self {
        Self { id, version: VERSION, body: Body::Data(data) }
    }
    pub fn list(id: u32, chunks: Vec<Chunk>) -> Self {
        Self { id, version: VERSION, body: Body::Chunks(chunks) }
    }
    pub fn text(text: &str) -> Self {
        let mut data = text.as_bytes().to_vec();
        data.resize((data.len() + 1).next_multiple_of(4), 0);
        Self::data(STRING, data)
    }
    pub fn chunks(&self) -> &[Chunk] {
        if let Body::Chunks(all) = &self.body { all } else { &[] }
    }
    pub fn chunks_mut(&mut self) -> &mut [Chunk] {
        if let Body::Chunks(all) = &mut self.body { all } else { &mut [] }
    }
    pub fn bytes(&self) -> &[u8] {
        if let Body::Data(data) = &self.body { data } else { &[] }
    }
    pub fn child(&self, id: u32) -> Option<&Chunk> {
        self.chunks().iter().find(|c| c.id == id)
    }
    pub fn all(&self, id: u32) -> impl Iterator<Item = &Chunk> {
        self.chunks().iter().filter(move |c| c.id == id)
    }
    /// The values every section starts with
    pub fn head(&self) -> &[u8] {
        self.child(STRUCT).map_or(&[], Chunk::bytes)
    }
    /// A plugin inside the extension
    pub fn plugin(&self, id: u32) -> Option<&[u8]> {
        Some(self.child(EXTENSION)?.child(id)?.bytes())
    }
    pub fn string(&self) -> String {
        latin(self.bytes())
    }
    /// Version as 0x36003, from both ways it is stored
    pub fn library(&self) -> u32 {
        if self.version & 0xFFFF_0000 == 0 { self.version << 8 } else { ((self.version >> 14 & 0x3FF00) + 0x30000) | (self.version >> 16 & 0x3F) }
    }
}

/// Text up to the first zero
pub fn latin(data: &[u8]) -> String {
    data.iter().take_while(|b| **b != 0).map(|b| *b as char).collect()
}

/// Reads numbers one after the other. Everything after the end is an error.
pub(crate) struct Cursor<'a>(pub &'a [u8]);
impl<'a> Cursor<'a> {
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if n > self.0.len() {
            return err("The file ends too early");
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    pub fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.u32()?))
    }
    pub fn floats<const N: usize>(&mut self) -> Result<[f32; N]> {
        let mut out = [0.0; N];
        for v in &mut out {
            *v = self.f32()?;
        }
        Ok(out)
    }
}

/// From the axes of the game (z up, the front at +y) to those of this app (y up, the front at +z)
pub fn to_view(p: glam::Vec3) -> glam::Vec3 {
    glam::Vec3::new(-p.x, p.z, p.y)
}
/// The way back is the same turn.
pub fn to_game(p: glam::Vec3) -> glam::Vec3 {
    to_view(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_stay_as_they_are() {
        let file = [Chunk::list(CLUMP, vec![Chunk::data(STRUCT, vec![1; 12]), Chunk::list(EXTENSION, vec![Chunk::data(0x0253_F2F9, vec![7; 5])]), Chunk::list(EXTENSION, vec![])])];
        let mut data = write(&file);
        assert_eq!(read(&data).unwrap(), file);
        data.resize(2048, 0);
        assert_eq!(read(&data).unwrap(), file);
        assert_eq!(file[0].library(), 0x36003);
        assert!(read(b"nothing at all").is_err() && read(&[]).is_err());
        // Every cut is an error or a shorter file, never a crash.
        (0..data.len().min(90)).for_each(|n| {
            let _ = read(&data[..n]);
        });
    }
}
