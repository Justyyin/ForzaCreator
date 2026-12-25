//! Bounds-checked little-endian reader.

use crate::{Result, err};
use glam::{Mat4, Vec3, Vec4};

#[derive(Clone)]
pub struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    /// Numbers of older consoles have their bytes the other way round.
    big: bool,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0, big: false }
    }
    pub fn at(data: &'a [u8], pos: usize) -> Self {
        Self { data, pos, big: false }
    }
    pub fn big(self, big: bool) -> Self {
        Self { big, ..self }
    }
    pub fn pos(&self) -> usize {
        self.pos
    }
    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }
    pub fn bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        match self.pos.checked_add(len).and_then(|end| self.data.get(self.pos..end)) {
            Some(slice) => {
                self.pos += len;
                Ok(slice)
            }
            None => err(format!(
                "Unexpected end of data: {len} bytes at 0x{:X}, but only {} left",
                self.pos,
                self.remaining()
            )),
        }
    }
    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut out = [0; N];
        out.copy_from_slice(self.bytes(N)?);
        Ok(out)
    }
    fn number<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut out = self.array()?;
        if self.big {
            out.reverse();
        }
        Ok(out)
    }
    pub fn skip(&mut self, len: usize) -> Result<()> {
        self.bytes(len).map(|_| ())
    }
    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.array::<1>()?[0])
    }
    pub fn bool(&mut self) -> Result<bool> {
        Ok(self.u8()? != 0)
    }
    pub fn u16(&mut self) -> Result<u16> {
        self.number().map(u16::from_le_bytes)
    }
    pub fn i16(&mut self) -> Result<i16> {
        self.number().map(i16::from_le_bytes)
    }
    pub fn u32(&mut self) -> Result<u32> {
        self.number().map(u32::from_le_bytes)
    }
    pub fn i32(&mut self) -> Result<i32> {
        self.number().map(i32::from_le_bytes)
    }
    pub fn f32(&mut self) -> Result<f32> {
        self.number().map(f32::from_le_bytes)
    }
    pub fn vec3(&mut self) -> Result<Vec3> {
        Ok(Vec3::new(self.f32()?, self.f32()?, self.f32()?))
    }
    pub fn vec4(&mut self) -> Result<Vec4> {
        Ok(Vec4::new(self.f32()?, self.f32()?, self.f32()?, self.f32()?))
    }
    /// Reads a row-major matrix for row vectors (`v * M`), as DirectX and System.Numerics use it.
    /// Read as columns this is exactly glam's matrix for column vectors (`M * v`).
    pub fn matrix(&mut self) -> Result<Mat4> {
        let mut m = [0f32; 16];
        for value in &mut m {
            *value = self.f32()?;
        }
        Ok(Mat4::from_cols_array(&m))
    }
    /// An element count, rejected when the rest of the data cannot hold that many elements.
    pub fn count(&mut self, min_element_size: usize) -> Result<usize> {
        let n = self.u32()? as usize;
        if n.saturating_mul(min_element_size.max(1)) > self.remaining() {
            return err(format!("Implausible count {n} at 0x{:X}", self.pos - 4));
        }
        Ok(n)
    }
    /// String with a 32-bit length prefix.
    pub fn string32(&mut self) -> Result<String> {
        let len = self.count(1)?;
        Ok(String::from_utf8_lossy(self.bytes(len)?).into_owned())
    }
    /// String with a 7-bit encoded length prefix (.NET BinaryWriter).
    pub fn string7(&mut self) -> Result<String> {
        let mut len = 0usize;
        for shift in (0..35).step_by(7) {
            let b = self.u8()?;
            len |= ((b & 0x7F) as usize) << shift;
            if b & 0x80 == 0 {
                return Ok(String::from_utf8_lossy(self.bytes(len)?).into_owned());
            }
        }
        err("Invalid string length")
    }
}
