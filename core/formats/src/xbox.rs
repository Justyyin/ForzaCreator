//! Textures of the Xbox One: header, and the memory layouts that are publicly described.
//! How the console spreads the layout "2D thin" over its memory follows Forza Livery Studio by Arstz.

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
    /// The texture is stored on its own, not as a part of a larger one.
    whole: bool,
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
const BANKED: u32 = 14;

pub fn layout_name(layout: u32) -> &'static str {
    LAYOUTS.get(layout as usize).copied().unwrap_or(if layout == 31 { "linear general" } else { "unknown" })
}

pub fn header(data: &[u8]) -> Result<Header> {
    let mut r = Reader::new(data);
    let guid = r.bytes(16)?.try_into().expect("16 bytes");
    let (width, height, depth) = (r.u16()?.into(), r.u16()?.into(), r.u16()?.into());
    let tiled: [u32; 3] = [r.u16()?.into(), r.u16()?.into(), r.u16()?.into()];
    let mips: u32 = r.u8()?.into();
    let whole = u32::from(r.u8()?) == mips && r.u8()? == 0 && tiled[..2] == [width, height];
    let flags = r.u32()?;
    let part = |shift: u32, bits: u32| flags >> shift & ((1 << bits) - 1);
    Ok(Header {
        guid,
        width,
        height,
        depth,
        mips,
        whole,
        layout: part(0, 5),
        encoding: part(5, 6) as i32,
        transcoding: part(11, 6) as i32,
        profile: part(20, 3) as i32,
        cube: part(25, 1) != 0,
        volume: part(26, 1) != 0,
        premultiplied: part(27, 1) != 0,
    })
}

/// A tile: for every bit of the column and of the row, the bits of the place in memory it flips
struct Tile {
    x: [usize; 8],
    y: [usize; 8],
    width: usize,
    height: usize,
}

const SMALL: Tile = Tile { x: [1, 4, 16, 0, 0, 0, 0, 0], y: [2, 8, 32, 0, 0, 0, 0, 0], width: 8, height: 8 };
/// For elements of 1, 2, 4, 8 and 16 bytes
const LARGE: [Tile; 5] = [
    Tile { x: [1, 4, 16, 256, 768, 1024, 2048, 4096], y: [2, 8, 32, 320, 640, 4096, 2048, 3072], width: 128, height: 64 },
    Tile { x: [1, 4, 16, 128, 384, 512, 1024, 2048], y: [2, 8, 32, 192, 2304, 1024, 1536, 0], width: 64, height: 64 },
    Tile { x: [1, 4, 16, 64, 192, 256, 512, 1024], y: [2, 8, 32, 1088, 640, 768, 0, 0], width: 64, height: 32 },
    Tile { x: [1, 4, 16, 32, 96, 128, 256, 512], y: [2, 8, 1024, 544, 320, 384, 0, 0], width: 64, height: 32 },
    Tile { x: [1, 4, 512, 16, 48, 64, 128, 256], y: [2, 8, 1024, 272, 160, 192, 0, 0], width: 64, height: 32 },
];

fn flips(v: usize, bits: &[usize; 8]) -> usize {
    bits.iter().enumerate().filter(|(i, _)| v >> i & 1 != 0).fold(0, |all, (_, b)| all ^ b)
}

/// A mip level in the memory of the console, in elements: pixels, or blocks of 4 x 4
struct Level {
    columns: usize,
    rows: usize,
    pitch: usize,
    lines: usize,
    /// None: plain rows
    tile: Option<&'static Tile>,
}

impl Level {
    fn new(h: &Header, size: usize, side: usize, mip: u32) -> Self {
        let count = |v: usize| v.max(1).div_ceil(side);
        let (width, height) = (h.width as usize, h.height as usize);
        let (columns, rows) = (count(width >> mip), count(height >> mip));
        if h.layout == LINEAR {
            // Smaller levels are laid out as if their sides were powers of two.
            let round = |v: usize| if mip > 0 { v.next_power_of_two() } else { v };
            return Self { columns, rows, pitch: round(columns).next_multiple_of((PIECE / size).max(8)), lines: round(rows), tile: None };
        }
        // With mip levels, even the largest one is laid out for sides that are powers of two.
        let (wide, high) = if h.mips > 1 {
            ((count(width).next_power_of_two() >> mip).max(1), rows.next_power_of_two())
        } else {
            (columns, rows)
        };
        let large = &LARGE[size.trailing_zeros() as usize];
        let wide = if h.layout == BANKED { wide.max(large.width >> mip) } else { wide };
        let tile = if h.layout == BANKED && (mip == 0 || wide >= large.width && high >= large.height) { large } else { &SMALL };
        let lines = high.next_multiple_of(tile.height);
        let mut pitch = wide.next_multiple_of(tile.width);
        while !(pitch * lines * size).is_multiple_of(PIECE) {
            pitch += tile.width;
        }
        Self { columns, rows, pitch, lines, tile: Some(tile) }
    }

    fn bytes(&self, size: usize) -> usize {
        (self.pitch * self.lines * size).next_multiple_of(PIECE)
    }

    /// Element of the memory that holds a place of the picture
    fn place(&self, x: usize, y: usize) -> usize {
        let Some(t) = self.tile else { return y * self.pitch + x };
        let number = y / t.height * (self.pitch / t.width) + x / t.width;
        number * t.width * t.height + (flips(x, &t.x) ^ flips(y, &t.y))
    }
}

/// Bytes of an element and its side in pixels, after checking that this program knows the layout
fn element(h: &Header, format: u32) -> Result<(usize, usize)> {
    let side = if matches!(format, 71..=84 | 95..=99) { 4 } else { 1 };
    let Some(size) = level_size(format, side as u32, side as u32) else {
        return err("The format of this Xbox texture is not known");
    };
    if !matches!(h.layout, LINEAR | THIN | BANKED) {
        return err(format!("Xbox texture with the memory layout \"{}\", which is not publicly described", layout_name(h.layout)));
    }
    if h.volume || h.cube || h.depth > 1 {
        return err("Xbox textures with several layers are not supported: the order of their layers is not publicly described");
    }
    if !h.whole {
        return err("This Xbox texture is a part of a larger one, which is not supported");
    }
    if h.width == 0 || h.height == 0 || h.mips > 16 {
        return err("The Xbox texture has an invalid size");
    }
    Ok((size, side))
}

/// Turns the memory of the console into rows, as on the PC. Gives the mip levels one after another, and their number.
pub fn to_rows(h: &Header, format: u32, data: &[u8]) -> Result<(Vec<u8>, u32)> {
    let (size, side) = element(h, format)?;
    let mut out = Vec::new();
    let mut at = 0usize;
    for mip in 0..h.mips.max(1) {
        let level = Level::new(h, size, side, mip);
        let Some(memory) = data.get(at..).and_then(|d| d.get(..level.pitch * level.lines * size)) else {
            // The last small levels may be missing; the picture itself must be there.
            if mip > 0 {
                return Ok((out, mip));
            }
            return err("The Xbox texture is shorter than its size says");
        };
        for y in 0..level.rows {
            for x in 0..level.columns {
                let place = level.place(x, y) * size;
                out.extend(&memory[place..place + size]);
            }
        }
        at += level.bytes(size);
    }
    Ok((out, h.mips.max(1)))
}

/// Puts rows into the memory of an existing texture of the console. What lies between the pixels stays as it was.
pub fn from_rows(h: &Header, format: u32, rows: &[u8], old: &[u8]) -> Result<Vec<u8>> {
    let (size, side) = element(h, format)?;
    let mut out = old.to_vec();
    let mut left = rows;
    let mut at = 0usize;
    for mip in 0..h.mips.max(1) {
        let level = Level::new(h, size, side, mip);
        let row = level.columns * size;
        let (Some((new, rest)), Some(memory)) =
            (left.split_at_checked(row * level.rows), out.get_mut(at..).and_then(|d| d.get_mut(..level.pitch * level.lines * size)))
        else {
            return err("The Xbox texture is shorter than its size says, so it cannot be replaced");
        };
        for (i, element) in new.chunks_exact(size).enumerate() {
            let place = level.place(i % level.columns, i / level.columns) * size;
            memory[place..place + size].copy_from_slice(element);
        }
        left = rest;
        at += level.bytes(size);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(width: u16, height: u16, mips: u8, layout: u32, encoding: u32) -> Header {
        let mut data = vec![7u8; 16];
        for v in [width, height, 1, width, height, 1] {
            data.extend(v.to_le_bytes());
        }
        data.extend([mips, mips, 0]);
        data.extend((layout | encoding << 5 | 1 << 20).to_le_bytes());
        header(&data).unwrap()
    }

    #[test]
    fn small_tiles_become_rows() {
        let mut h = sample(16, 8, 1, THIN, 13);
        assert_eq!((h.width, h.height, h.mips, h.encoding, h.profile), (16, 8, 1, 13, 1));
        // Every pixel holds its number in the memory of the console.
        let memory: Vec<u8> = (0..128u32).flat_map(u32::to_le_bytes).collect();
        let (rows, _) = to_rows(&h, 28, &memory).unwrap();
        let pixel = |x: usize, y: usize| rows[(y * 16 + x) * 4];
        assert_eq!([pixel(0, 0), pixel(1, 0), pixel(0, 1), pixel(2, 0), pixel(7, 7), pixel(8, 0)], [0, 1, 2, 4, 63, 64]);
        h.layout = 15;
        assert!(to_rows(&h, 28, &memory).unwrap_err().to_string().contains("3D thin"));
        h.layout = BANKED;
        assert!(to_rows(&h, 28, &memory).unwrap_err().to_string().contains("shorter"));
        h.layout = LINEAR;
        assert!(to_rows(&h, 28, &memory).is_err());
        h.cube = true;
        assert!(to_rows(&h, 28, &memory).unwrap_err().to_string().contains("layers"));
    }

    /// The places Forza Livery Studio names in its own test: BC5, 256 x 256 with three levels
    #[test]
    fn levels_lie_where_the_reference_says() {
        let h = sample(256, 256, 3, BANKED, 5);
        let levels: Vec<_> = (0..3).map(|m| Level::new(&h, 16, 4, m)).collect();
        assert_eq!(levels.iter().map(|l| l.bytes(16)).collect::<Vec<_>>(), [65536, 16384, 4096]);
        assert!(levels[0].tile.is_some_and(|t| t.width == 64) && levels[1].tile.is_some_and(|t| t.width == 8));
        let holds = |level: &Level, place| (0..level.rows * level.columns).any(|i| level.place(i % level.columns, i / level.columns) == place);
        assert!(holds(&levels[0], 784) && holds(&levels[1], 36));
    }

    #[test]
    fn every_tile_uses_each_place_once() {
        for t in LARGE.iter().chain([&SMALL]) {
            let mut used = vec![false; t.width * t.height];
            for i in 0..used.len() {
                let place = flips(i % t.width, &t.x) ^ flips(i / t.width, &t.y);
                assert!(!std::mem::replace(&mut used[place], true));
            }
        }
    }

    #[test]
    fn written_textures_read_the_same() {
        let formats = [(61, 19), (49, 21), (28, 13), (71, 0), (98, 9)];
        for (format, encoding) in formats {
            for layout in [LINEAR, THIN, BANKED] {
                for (width, height, mips) in [(256, 256, 9), (512, 128, 1), (200, 60, 1), (300, 90, 4)] {
                    let h = sample(width, height, mips, layout, encoding);
                    let (size, side) = element(&h, format).unwrap();
                    let levels: Vec<_> = (0..h.mips).map(|m| Level::new(&h, size, side, m)).collect();
                    let count: usize = levels.iter().map(|l| l.columns * l.rows * size).sum();
                    let rows: Vec<u8> = (0..count).map(|i| (i * 7 + i / 251) as u8).collect();
                    let memory = from_rows(&h, format, &rows, &vec![0xEE; levels.iter().map(|l| l.bytes(size)).sum()]).unwrap();
                    assert!(to_rows(&h, format, &memory).unwrap() == (rows.clone(), h.mips), "{format} {layout} {width}");
                    assert!(from_rows(&h, format, &rows, &memory[..PIECE]).is_err());
                }
            }
        }
    }
}
