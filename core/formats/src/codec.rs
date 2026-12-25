//! One description of a format that both reads and writes it, so the two cannot drift apart.

use crate::{Result, err, reader::Reader};
use glam::{Mat4, Vec3, Vec4};

pub enum Codec<'a> {
    Read(Reader<'a>),
    Write(Vec<u8>),
}

/// Reads a whole file. Data after the end of the format is returned.
pub fn read<'a, T: Default>(data: &'a [u8], format: impl FnOnce(&mut Codec<'a>, &mut T) -> Result<()>) -> Result<(T, usize)> {
    let mut codec = Codec::Read(Reader::new(data));
    let mut value = T::default();
    let result = format(&mut codec, &mut value);
    let Codec::Read(r) = &codec else { unreachable!() };
    match result {
        Ok(()) => Ok((value, r.remaining())),
        Err(e) => err(format!("near 0x{:X}: {e}", r.pos())),
    }
}

pub fn write<T>(value: &mut T, format: impl FnOnce(&mut Codec<'static>, &mut T) -> Result<()>) -> Result<Vec<u8>> {
    let mut codec = Codec::Write(Vec::new());
    format(&mut codec, value)?;
    match codec {
        Codec::Write(out) => Ok(out),
        Codec::Read(_) => unreachable!(),
    }
}

macro_rules! numbers {
    ($($name:ident: $kind:ty),*) => {$(
        pub fn $name(&mut self, value: &mut $kind) -> Result<()> {
            match self {
                Codec::Read(r) => *value = <$kind>::from_le_bytes(r.bytes(size_of::<$kind>())?.try_into().expect("size")),
                Codec::Write(out) => out.extend_from_slice(&value.to_le_bytes()),
            }
            Ok(())
        }
    )*};
}

impl<'a> Codec<'a> {
    numbers!(u8: u8, i8: i8, u16: u16, i16: i16, u32: u32, i32: i32, u64: u64, f32: f32);

    pub fn reading(&self) -> bool {
        matches!(self, Codec::Read(_))
    }
    pub fn bool(&mut self, value: &mut bool) -> Result<()> {
        let mut byte = u8::from(*value);
        self.u8(&mut byte)?;
        *value = byte != 0;
        Ok(())
    }
    /// Flag that takes four bytes.
    pub fn bool32(&mut self, value: &mut bool) -> Result<()> {
        let mut number = u32::from(*value);
        self.u32(&mut number)?;
        *value = number != 0;
        Ok(())
    }
    pub fn vec3(&mut self, v: &mut Vec3) -> Result<()> {
        self.f32(&mut v.x)?;
        self.f32(&mut v.y)?;
        self.f32(&mut v.z)
    }
    pub fn vec4(&mut self, v: &mut Vec4) -> Result<()> {
        self.f32(&mut v.x)?;
        self.f32(&mut v.y)?;
        self.f32(&mut v.z)?;
        self.f32(&mut v.w)
    }
    pub fn matrix(&mut self, m: &mut Mat4) -> Result<()> {
        let mut values = m.to_cols_array();
        for value in &mut values {
            self.f32(value)?;
        }
        *m = Mat4::from_cols_array(&values);
        Ok(())
    }
    pub fn guid(&mut self, guid: &mut Guid) -> Result<()> {
        match self {
            Codec::Read(r) => guid.0.copy_from_slice(r.bytes(16)?),
            Codec::Write(out) => out.extend_from_slice(&guid.0),
        }
        Ok(())
    }
    /// Bytes without a length in the file; `len` is only used for reading.
    pub fn bytes(&mut self, value: &mut Vec<u8>, len: usize) -> Result<()> {
        match self {
            Codec::Read(r) => *value = r.bytes(len)?.to_vec(),
            Codec::Write(out) => out.extend_from_slice(value),
        }
        Ok(())
    }
    /// Everything that is left.
    pub fn rest(&mut self, value: &mut Vec<u8>) -> Result<()> {
        let len = if let Codec::Read(r) = self { r.remaining() } else { 0 };
        self.bytes(value, len)
    }
    pub fn count(&mut self, value: usize, min_element_size: usize) -> Result<usize> {
        match self {
            Codec::Read(r) => r.count(min_element_size),
            Codec::Write(out) => {
                let Ok(count) = u32::try_from(value) else { return err("Too many entries") };
                out.extend_from_slice(&count.to_le_bytes());
                Ok(value)
            }
        }
    }
    pub fn string32(&mut self, value: &mut String) -> Result<()> {
        match self {
            Codec::Read(r) => *value = r.string32()?,
            Codec::Write(out) => {
                out.extend_from_slice(&(value.len() as u32).to_le_bytes());
                out.extend_from_slice(value.as_bytes());
            }
        }
        Ok(())
    }
    /// String with a 7-bit encoded length.
    pub fn string7(&mut self, value: &mut String) -> Result<()> {
        match self {
            Codec::Read(r) => *value = r.string7()?,
            Codec::Write(out) => {
                let mut len = value.len();
                while len >= 0x80 {
                    out.push(len as u8 | 0x80);
                    len >>= 7;
                }
                out.push(len as u8);
                out.extend_from_slice(value.as_bytes());
            }
        }
        Ok(())
    }
    /// `count` entries, after the count itself was read or written.
    pub fn entries<T: Default>(&mut self, list: &mut Vec<T>, count: usize, mut each: impl FnMut(&mut Self, &mut T) -> Result<()>) -> Result<()> {
        if self.reading() {
            list.clear();
            for _ in 0..count {
                let mut item = T::default();
                each(self, &mut item)?;
                list.push(item);
            }
            return Ok(());
        }
        list.iter_mut().try_for_each(|item| each(self, item))
    }
    /// List with a 32-bit count.
    pub fn list<T: Default>(
        &mut self,
        list: &mut Vec<T>,
        min_element_size: usize,
        each: impl FnMut(&mut Self, &mut T) -> Result<()>,
    ) -> Result<()> {
        let count = self.count(list.len(), min_element_size)?;
        self.entries(list, count, each)
    }
}

/// Identifier in the byte order of .NET and Windows.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Guid(pub [u8; 16]);

impl Guid {
    pub fn is_empty(&self) -> bool {
        self.0 == [0; 16]
    }
    /// A random identifier. The standard library seeds its hash maps from the system's random source.
    pub fn random() -> Self {
        use std::hash::{BuildHasher, Hasher, RandomState};
        let half = || RandomState::new().build_hasher().finish();
        let mut bytes = [0; 16];
        bytes[..8].copy_from_slice(&half().to_le_bytes());
        bytes[8..].copy_from_slice(&half().to_le_bytes());
        bytes[7] = bytes[7] & 0x0F | 0x40;
        bytes[8] = bytes[8] & 0x3F | 0x80;
        Self(bytes)
    }
    pub fn parse(text: &str) -> Option<Self> {
        let digits: String = text.trim().trim_matches(['{', '}']).chars().filter(|c| *c != '-').collect();
        if digits.len() != 32 || !digits.is_ascii() {
            return None;
        }
        let mut bytes = [0; 16];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&digits[i * 2..i * 2 + 2], 16).ok()?;
        }
        Some(Self(Self::swap(bytes)))
    }
    fn swap(mut b: [u8; 16]) -> [u8; 16] {
        b[..4].reverse();
        b[4..6].reverse();
        b[6..8].reverse();
        b
    }
}
impl std::fmt::Display for Guid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, byte) in Self::swap(self.0).iter().enumerate() {
            let dash = if matches!(i, 4 | 6 | 8 | 10) { "-" } else { "" };
            write!(f, "{dash}{byte:02x}")?;
        }
        Ok(())
    }
}
impl std::fmt::Debug for Guid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_text() {
        let text = "00112233-4455-6677-8899-aabbccddeeff";
        let guid = Guid::parse(text).unwrap();
        assert_eq!(guid.0[..8], [0x33, 0x22, 0x11, 0x00, 0x55, 0x44, 0x77, 0x66]);
        assert_eq!(guid.to_string(), text);
        assert_ne!(Guid::random(), Guid::random());
        assert!(Guid::parse("x").is_none());
    }

    #[test]
    fn long_strings_survive() {
        let mut text = "ä".repeat(200);
        let data = write(&mut text, |c, t| c.string7(t)).unwrap();
        assert_eq!(read::<String>(&data, |c, t| c.string7(t)).unwrap(), (text, 0));
    }
}
