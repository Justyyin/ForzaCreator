//! Textures of the Xbox One: header, and the memory layouts that are publicly described.

use crate::{Result, err, reader::Reader, texture::level_size};

/// Memory of the graphics chip is handed out in pieces of this size.
const PIECE: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub guid: [u8; 16],
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub mips: u32,
    pub layout: u32,
    pub encoding: i32,
    pub transcoding: i32,
    pub profile: i32,
    pub cube: bool,
    pub volume: bool,
    pub premultiplied: bool,
}

const LAYOUTS: [&str; 27] = [
    "compressed depth 0", "compressed depth 1", "compressed depth 2", "compressed depth 3", "compressed depth 4", "depth 5", "depth 6",
    "depth 7", "linear", "display", "2D display", "tiled display", "tiled 2D display", "1D thin", "2D thin", "3D thin", "tiled 1D thin",
    "tiled 2D thin", "tiled 3D thin", "1D thick", "2D thick", "3D thick", "tiled 1D thick", "tiled 2D thick", "tiled 3D thick",
    "2D extra thick", "3D extra thick",
];
const LINEAR: u32 = 8;
const THIN: u32 = 13;

pub fn layout_name(layout: u32) -> &'static str {
    LAYOUTS.get(layout as usize).copied().unwrap_or(if layout == 31 { "linear general" } else { "unknown" })
}

pub fn header(data: &[u8]) -> Result<Header> {
    let mut r = Reader::new(data);
    let guid = r.bytes(16)?.try_into().expect("16 bytes");
    let (width, height, depth) = (r.u16()?.into(), r.u16()?.into(), r.u16()?.into());
    r.skip(6)?; // size relative to the tiles
    let mips = r.u8()?.into();
    r.skip(2)?;
    let flags = r.u32()?;
    let part = |shift: u32, bits: u32| flags >> shift & ((1 << bits) - 1);
    Ok(Header {
        guid,
        width,
        height,
        depth,
        mips,
        layout: part(0, 5),
        encoding: part(5, 6) as i32,
        transcoding: part(11, 6) as i32,
        profile: part(20, 3) as i32,
        cube: part(25, 1) != 0,
        volume: part(26, 1) != 0,
        premultiplied: part(27, 1) != 0,
    })
}

/// Bits of a number spread out, so that another one fits between them
fn spread(v: usize) -> usize {
    (v & 1) | (v & 2) << 1 | (v & 4) << 2
}

/// Turns the memory of the console into rows, as on the PC. All mip levels follow each other.
pub fn to_rows(h: &Header, format: u32, data: &[u8]) -> Result<Vec<u8>> {
    let block = matches!(format, 71..=84 | 95..=99);
    let Some(size) = level_size(format, if block { 4 } else { 1 }, if block { 4 } else { 1 }) else {
        return err("The format of this Xbox texture is not known");
    };
    if h.layout != LINEAR && h.layout != THIN {
        return err(format!(
            "Xbox texture with the memory layout \"{}\": it depends on the wiring of the console's graphics chip, which is not publicly described. Only \"linear\" and \"1D thin\" can be read",
            layout_name(h.layout)
        ));
    }
    if h.volume || h.cube || h.depth > 1 {
        return err("Xbox textures with several layers are not supported");
    }
    let mut out = Vec::new();
    let mut at = 0usize;
    for mip in 0..h.mips.clamp(1, 16) {
        let (w, ht) = ((h.width >> mip).max(1) as usize, (h.height >> mip).max(1) as usize);
        let (columns, rows) = if block { (w.div_ceil(4), ht.div_ceil(4)) } else { (w, ht) };
        // Smaller levels are laid out as if their sides were powers of two.
        let round = |v: usize| if mip > 0 { v.next_power_of_two() } else { v };
        let (pitch, lines) = if h.layout == LINEAR {
            (round(columns).next_multiple_of((PIECE / size).max(8)), round(rows))
        } else {
            let lines = round(rows).next_multiple_of(8);
            let mut pitch = round(columns).next_multiple_of(8);
            while !(pitch * lines * size).is_multiple_of(PIECE) {
                pitch += 8;
            }
            (pitch, lines)
        };
        let Some(level) = data.get(at..).filter(|d| d.len() >= pitch * lines * size) else {
            // The last small levels may be missing; the picture itself must be there.
            if mip > 0 {
                break;
            }
            return err("The Xbox texture is shorter than its size says");
        };
        for y in 0..rows {
            for x in 0..columns {
                let place = if h.layout == LINEAR {
                    y * pitch + x
                } else {
                    (y / 8 * (pitch / 8) + x / 8) * 64 + (spread(x & 7) | spread(y & 7) << 1)
                };
                out.extend(&level[place * size..(place + 1) * size]);
            }
        }
        at += (pitch * lines * size).next_multiple_of(PIECE);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_tiles_become_rows() {
        let mut data = vec![7u8; 16];
        for v in [16u16, 8, 1, 16, 8, 1] {
            data.extend(v.to_le_bytes());
        }
        data.extend([1, 1, 0]);
        data.extend((THIN | 13 << 5 | 1 << 20).to_le_bytes());
        let mut h = header(&data).unwrap();
        assert_eq!((h.width, h.height, h.mips, h.encoding, h.profile), (16, 8, 1, 13, 1));
        // Every pixel holds its number in the memory of the console.
        let memory: Vec<u8> = (0..128u32).flat_map(u32::to_le_bytes).collect();
        let rows = to_rows(&h, 28, &memory).unwrap();
        let pixel = |x: usize, y: usize| rows[(y * 16 + x) * 4];
        assert_eq!([pixel(0, 0), pixel(1, 0), pixel(0, 1), pixel(2, 0), pixel(7, 7), pixel(8, 0)], [0, 1, 2, 4, 63, 64]);
        h.layout = 14;
        assert!(to_rows(&h, 28, &memory).unwrap_err().to_string().contains("2D thin"));
        h.layout = LINEAR;
        assert!(to_rows(&h, 28, &memory).is_err());
    }
}
