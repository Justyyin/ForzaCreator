//! Resources (RSC5): a head, then two packed parts, the second one for corners and pictures.

use crate::{Error, Result, err, rage::Memory};
use std::io::{Read, Write};

const HEAD: usize = 12;
/// Kinds of resources
pub const TEXTURES: u32 = 8;
pub const DRAWABLE: u32 = 110;
pub const VEHICLE: u32 = 112;

#[derive(Clone)]
pub struct Resource {
    pub kind: u32,
    flags: u32,
    pub data: Vec<u8>,
    system: usize,
    grown: bool,
}

impl Memory for Resource {
    const WIDE: bool = false;
    fn bytes(&self) -> &[u8] {
        &self.data
    }
    fn bytes_mut(&mut self) -> &mut Vec<u8> {
        // Whoever changes the number of bytes does it to add some.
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

/// Bytes of both parts
pub fn sizes(flags: u32) -> (usize, usize) {
    let part = |f: u32| ((f & 0x7FF) as usize) << ((f >> 11 & 0xF) + 8);
    (part(flags), part(flags >> 15))
}

/// One page for all of a part, as nothing may reach over the end of a page
fn page(bytes: usize) -> Result<(usize, u32)> {
    if bytes == 0 {
        return Ok((0, 0));
    }
    let size = bytes.next_power_of_two().max(0x1000);
    let step = size.trailing_zeros() - 12;
    if step > 15 { err("The file is too large for the game") } else { Ok((size, 16 | step << 11)) }
}

impl Resource {
    pub fn read(file: &[u8]) -> Result<Self> {
        if file.len() < HEAD + 2 || !file.starts_with(b"RSC\x05") {
            return err("This is not a model or texture file of GTA IV for the PC");
        }
        let word = |i: usize| u32::from_le_bytes(file[i * 4..i * 4 + 4].try_into().unwrap());
        let (kind, flags) = (word(1), word(2));
        let (system, graphics) = sizes(flags);
        if system + graphics > 1 << 29 {
            return err("The file says it is impossibly large. It is damaged");
        }
        let mut data = Vec::new();
        flate2::read::ZlibDecoder::new(&file[HEAD..]).take((system + graphics) as u64).read_to_end(&mut data).map_err(|e| Error(format!("The file cannot be unpacked: {e}. Files of the consoles are packed in another way")))?;
        if data.len() < system {
            return err("The file ends too early");
        }
        Ok(Self { kind, flags, data, system, grown: false })
    }

    /// A new file with the two parts
    pub fn new(kind: u32, system: Vec<u8>, graphics: &[u8]) -> Self {
        let size = system.len();
        let mut data = system;
        data.extend(graphics);
        Self { kind, flags: 0xC000_0000, data, system: size, grown: true }
    }

    pub fn write(&self) -> Result<Vec<u8>> {
        let (system, graphics) = sizes(self.flags);
        let (mut flags, mut data) = (self.flags, std::borrow::Cow::Borrowed(&self.data));
        if self.grown || self.data.len() > system + graphics {
            let ((a, low), (b, high)) = (page(self.system)?, page(self.data.len() - self.system)?);
            flags = self.flags & 0xC000_0000 | low | high << 15;
            let all = data.to_mut();
            all.resize(self.system + b, 0);
            all.splice(self.system..self.system, vec![0; a - self.system]);
        }
        let mut out = b"RSC\x05".to_vec();
        out.extend(self.kind.to_le_bytes());
        out.extend(flags.to_le_bytes());
        let mut packer = flate2::write::ZlibEncoder::new(&mut out, flate2::Compression::best());
        packer.write_all(&data)?;
        packer.finish()?;
        Ok(out)
    }
}

/// Builds the first part of a file from nothing.
pub struct Maker {
    pub data: Vec<u8>,
}

impl Maker {
    pub fn new(root: usize) -> Self {
        Self { data: vec![0; root] }
    }
    pub fn add(&mut self, bytes: &[u8]) -> u32 {
        self.data.resize(self.data.len().next_multiple_of(16), 0);
        let at = self.data.len();
        self.data.extend(bytes);
        0x5000_0000 | at as u32
    }
    pub fn put(&mut self, at: u32, bytes: &[u8]) {
        let at = (at & 0xFFF_FFFF) as usize;
        self.data[at..at + bytes.len()].copy_from_slice(bytes);
    }
    /// A list of numbers or places, with how many there are
    pub fn list(&mut self, at: u32, all: &[u32]) {
        let bytes: Vec<u8> = all.iter().flat_map(|p| p.to_le_bytes()).collect();
        let list = self.add(&bytes);
        self.put(at, &list.to_le_bytes());
        self.put(at + 4, &[(all.len() as u16).to_le_bytes(), (all.len() as u16).to_le_bytes()].concat());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rage::ROOT;

    #[test]
    fn files_are_unpacked_packed_and_grow() {
        // The example of listener: 0x1000 and 0x3000 bytes
        assert_eq!(sizes(16 | 48 << 15), (0x1000, 0x3000));
        let mut m = Maker::new(16);
        let text = m.add(b"hello\0");
        m.put(0x5000_0000, &text.to_le_bytes());
        let r = Resource::new(DRAWABLE, m.data, &[7; 5000]);
        let mut r = Resource::read(&r.write().unwrap()).unwrap();
        assert_eq!((r.system, r.data.len(), r.text(r.need(ROOT).unwrap()).unwrap().as_str()), (0x1000, 0x3000, "hello"));
        assert_eq!(r.at(0x6000_0000 + 4999, 2).unwrap(), [7, 0]);
        let more = r.add(&[9; 0x1800], false);
        let pictures = r.add(&[5; 3], true);
        let r = Resource::read(&r.write().unwrap()).unwrap();
        assert_eq!((r.at(more, 0x1800).unwrap()[0x17FF], r.at(pictures, 3).unwrap()[2], r.at(0x6000_0000, 1).unwrap()[0]), (9, 5, 7));
        assert!(Resource::read(b"RSC\x05123456789012").is_err());
    }
}
