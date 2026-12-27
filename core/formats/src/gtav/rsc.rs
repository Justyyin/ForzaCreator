//! Resources (RSC7): a head, then packed pages in two parts, with pointers into both.

use crate::{Error, Result, err};
use std::io::{Read, Write};

pub use crate::rage::ROOT;

const MOST: usize = 1 << 30;

#[derive(Clone)]
pub struct Resource {
    head: [u8; 16],
    pub version: u32,
    pub data: Vec<u8>,
    system: usize,
    /// More was added than the pages of the file can hold.
    grown: bool,
}

impl crate::rage::Memory for Resource {
    const WIDE: bool = true;
    fn bytes(&self) -> &[u8] {
        &self.data
    }
    fn bytes_mut(&mut self) -> &mut Vec<u8> {
        &mut self.data
    }
    fn system(&self) -> usize {
        self.system
    }
    fn grow_system(&mut self, by: usize) {
        self.system += by;
        self.grown = true;
    }
}

/// Bytes the pages of a flag take
pub fn pages(flags: u32) -> usize {
    let count = |shift: u32, mask: u32| (flags >> shift & mask) as usize;
    let sixteenths = count(27, 1) + count(26, 1) * 2 + count(25, 1) * 4 + count(24, 1) * 8 + count(17, 0x7F) * 16 + count(11, 0x3F) * 32 + count(7, 0xF) * 64 + count(5, 3) * 128 + count(4, 1) * 256;
    (0x200 << (flags & 0xF)) * sixteenths
}

impl Resource {
    /// A file from nothing; `graphics` is the second part.
    pub fn new(version: u32, system: Vec<u8>, graphics: &[u8]) -> Self {
        let mut head = [0; 16];
        head[..4].copy_from_slice(b"RSC7");
        head[4..8].copy_from_slice(&version.to_le_bytes());
        // The version stands in the flags once more, in two halves.
        head[8..12].copy_from_slice(&((version >> 4 & 15) << 28).to_le_bytes());
        head[12..16].copy_from_slice(&((version & 15) << 28).to_le_bytes());
        let mut data = system;
        data.resize(data.len().next_multiple_of(16), 0);
        let system = data.len();
        data.extend(graphics);
        Self { head, version, data, system, grown: true }
    }

    pub fn read(file: &[u8]) -> Result<Self> {
        if file.starts_with(b"FXAP") {
            return err("The maker of this file locked it for FiveM (asset escrow). It cannot be read");
        }
        if file.len() < 17 || !file.starts_with(b"RSC7") {
            return err("This is not a model or texture file of GTA V. Files taken out of encrypted archives without unlocking them look like this too");
        }
        let head: [u8; 16] = file[..16].try_into().unwrap();
        let word = |i: usize| u32::from_le_bytes(head[i * 4..i * 4 + 4].try_into().unwrap());
        let (version, system, graphics) = (word(1), pages(word(2)), pages(word(3)));
        if system.saturating_add(graphics) > MOST {
            return err("The file says it is impossibly large. It is damaged");
        }
        let mut data = Vec::new();
        flate2::read::DeflateDecoder::new(&file[16..]).take((system + graphics) as u64).read_to_end(&mut data).map_err(|e| Error(format!("The file cannot be unpacked: {e}")))?;
        if data.len() < system {
            return err("The file ends too early");
        }
        Ok(Self { head, version, data, system, grown: false })
    }

    /// The file again. All places and sizes stay, so the pages stay as well.
    pub fn write(&self) -> Result<Vec<u8>> {
        let mut out = self.head.to_vec();
        if self.grown {
            // One page that everything fits into; what is behind the end is empty.
            let size = self.system.next_power_of_two().max(0x2000);
            let step = size.trailing_zeros() - 13;
            if step > 15 {
                return err("The model is too large for the game");
            }
            let old = u32::from_le_bytes(self.head[8..12].try_into().unwrap());
            out[8..12].copy_from_slice(&(old & 0xF000_0000 | 1 << 17 | step).to_le_bytes());
            let mut all = self.data.clone();
            all.splice(self.system..self.system, vec![0; size - self.system]);
            let graphics = self.data.len() - self.system;
            let old = u32::from_le_bytes(self.head[12..16].try_into().unwrap());
            if graphics > 0 && pages(old) < graphics {
                let size = graphics.next_power_of_two().max(0x2000);
                let step = size.trailing_zeros() - 13;
                if step > 15 {
                    return err("The textures are too large for the game");
                }
                out[12..16].copy_from_slice(&(old & 0xF000_0000 | 1 << 17 | step).to_le_bytes());
                all.resize(all.len() + size - graphics, 0);
            }
            let mut packer = flate2::write::DeflateEncoder::new(&mut out, flate2::Compression::default());
            packer.write_all(&all)?;
            packer.finish()?;
            return Ok(out);
        }
        let mut packer = flate2::write::DeflateEncoder::new(&mut out, flate2::Compression::best());
        packer.write_all(&self.data)?;
        packer.finish()?;
        Ok(out)
    }

    pub fn place(&self, p: u64, size: usize) -> Result<std::ops::Range<usize>> {
        let low = (p & 0xFFF_FFFF) as usize;
        let start = match p >> 28 {
            5 => low,
            6 => self.system + low,
            _ => return err("The file is damaged: a place in it does not exist"),
        };
        match start.checked_add(size) {
            Some(end) if end <= self.data.len() => Ok(start..end),
            _ => err("The file is damaged: a part reaches past its end"),
        }
    }
    pub fn at(&self, p: u64, size: usize) -> Result<&[u8]> {
        Ok(&self.data[self.place(p, size)?])
    }
    pub fn u8(&self, p: u64) -> Result<u8> {
        Ok(self.at(p, 1)?[0])
    }
    pub fn u16(&self, p: u64) -> Result<u16> {
        Ok(u16::from_le_bytes(self.at(p, 2)?.try_into().unwrap()))
    }
    pub fn u32(&self, p: u64) -> Result<u32> {
        Ok(u32::from_le_bytes(self.at(p, 4)?.try_into().unwrap()))
    }
    pub fn u64(&self, p: u64) -> Result<u64> {
        Ok(u64::from_le_bytes(self.at(p, 8)?.try_into().unwrap()))
    }
    /// A pointer, or none for 0
    pub fn pointer(&self, p: u64) -> Result<Option<u64>> {
        Ok(Some(self.u64(p)?).filter(|v| *v != 0))
    }
    pub fn need(&self, p: u64) -> Result<u64> {
        self.pointer(p)?.ok_or_else(|| Error("The file is damaged: a part is missing".into()))
    }
    pub fn floats<const N: usize>(&self, p: u64) -> Result<[f32; N]> {
        let b = self.at(p, N * 4)?;
        Ok(std::array::from_fn(|i| f32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap())))
    }
    pub fn text(&self, p: u64) -> Result<String> {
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
    pub fn list(&self, p: u64) -> Result<Vec<u64>> {
        let Some(at) = self.pointer(p)? else { return Ok(Vec::new()) };
        (0..u64::from(self.u16(p + 8)?)).map(|i| self.need(at + 8 * i)).collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Builds small resources for tests; every page has the smallest size.
    pub struct Maker {
        pub data: Vec<u8>,
    }
    impl Maker {
        pub fn new(root: usize) -> Self {
            Self { data: vec![0; root] }
        }
        pub fn add(&mut self, bytes: &[u8]) -> u64 {
            self.data.resize(self.data.len().next_multiple_of(16), 0);
            let at = self.data.len();
            self.data.extend(bytes);
            ROOT + at as u64
        }
        pub fn put(&mut self, at: u64, bytes: &[u8]) {
            let at = (at - ROOT) as usize;
            self.data[at..at + bytes.len()].copy_from_slice(bytes);
        }
        pub fn list(&mut self, at: u64, all: &[u64]) {
            let bytes: Vec<u8> = all.iter().flat_map(|p| p.to_le_bytes()).collect();
            let list = self.add(&bytes);
            self.put(at, &list.to_le_bytes());
            self.put(at + 8, &(all.len() as u16).to_le_bytes());
        }
        pub fn finish(mut self, version: u32) -> Vec<u8> {
            let units = self.data.len().div_ceil(0x200 * 16);
            assert!(units < 128);
            self.data.resize(units * 0x200 * 16, 0);
            let mut head = [0u8; 16];
            head[..4].copy_from_slice(b"RSC7");
            head[4..8].copy_from_slice(&version.to_le_bytes());
            head[8..12].copy_from_slice(&((units as u32) << 17).to_le_bytes());
            Resource { head, version, system: self.data.len(), data: self.data, grown: false }.write().unwrap()
        }
    }

    #[test]
    fn resources_are_unpacked_and_packed() {
        let mut m = Maker::new(64);
        let text = m.add(b"hello\0");
        m.put(ROOT, &text.to_le_bytes());
        let file = m.finish(13);
        let mut r = Resource::read(&file).unwrap();
        assert_eq!((r.version, r.text(r.need(ROOT).unwrap()).unwrap().as_str()), (13, "hello"));
        let place = r.place(text, 5).unwrap();
        r.data[place].copy_from_slice(b"HELLO");
        assert_eq!(Resource::read(&r.write().unwrap()).unwrap().text(text).unwrap(), "HELLO");
        assert!(r.at(0x7000_0000, 1).is_err() && r.at(ROOT + (1 << 27), 1).is_err());
        assert!(Resource::read(b"FXAP0000000000000000").err().unwrap().0.contains("locked"));
        assert!(Resource::read(&file[..40]).is_err() || file.len() < 40);
        assert_eq!(pages(1 << 17), 0x2000);
    }
}
