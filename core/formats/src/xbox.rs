//! Textures of the Xbox One: header, and the memory layouts that are publicly described.
//! How the console spreads the layout "2D thin" over its memory follows Forza Livery Studio by Arstz;
//! the other layouts were measured by comparing addresses.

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

/// A tile: for every bit of the column, the row and the slice, the bits of the place in memory it flips
struct Tile {
    x: [usize; 8],
    y: [usize; 8],
    z: [usize; 3],
    width: usize,
    height: usize,
    /// Slices that share a tile
    thick: usize,
}

const fn thin(x: [usize; 8], y: [usize; 8], width: usize, height: usize) -> Tile {
    Tile { x, y, z: [0; 3], width, height, thick: 1 }
}

const fn thick(x: [usize; 8], y: [usize; 8], z: [usize; 3], width: usize, height: usize, thick: usize) -> Tile {
    Tile { x, y, z, width, height, thick }
}

const SMALL: Tile = thin([1, 4, 16, 0, 0, 0, 0, 0], [2, 8, 32, 0, 0, 0, 0, 0], 8, 8);
/// For elements of 1, 2, 4, 8 and 16 bytes
const LARGE: [Tile; 5] = [
    thin([1, 4, 16, 256, 768, 1024, 2048, 4096], [2, 8, 32, 320, 640, 4096, 2048, 3072], 128, 64),
    thin([1, 4, 16, 128, 384, 512, 1024, 2048], [2, 8, 32, 192, 2304, 1024, 1536, 0], 64, 64),
    thin([1, 4, 16, 64, 192, 256, 512, 1024], [2, 8, 32, 1088, 640, 768, 0, 0], 64, 32),
    thin([1, 4, 16, 32, 96, 128, 256, 512], [2, 8, 1024, 544, 320, 384, 0, 0], 64, 32),
    thin([1, 4, 512, 16, 48, 64, 128, 256], [2, 8, 1024, 272, 160, 192, 0, 0], 64, 32),
];
const SMALL_THICK: [Tile; 5] = [
    thick([1, 4, 64, 0, 0, 0, 0, 0], [2, 8, 128, 0, 0, 0, 0, 0], [16, 32, 0], 8, 8, 4),
    thick([1, 4, 64, 0, 0, 0, 0, 0], [2, 8, 128, 0, 0, 0, 0, 0], [16, 32, 0], 8, 8, 4),
    thick([1, 4, 64, 0, 0, 0, 0, 0], [2, 16, 128, 0, 0, 0, 0, 0], [8, 32, 0], 8, 8, 4),
    thick([1, 8, 64, 0, 0, 0, 0, 0], [2, 16, 128, 0, 0, 0, 0, 0], [4, 32, 0], 8, 8, 4),
    thick([1, 8, 64, 0, 0, 0, 0, 0], [2, 16, 128, 0, 0, 0, 0, 0], [4, 32, 0], 8, 8, 4),
];
const fn thicker(slices: usize) -> [Tile; 5] {
    [
        thick([1, 4, 64, 256, 768, 1024, 2048, 4096], [2, 8, 128, 4352, 2560, 3072, 0, 0], [16, 32, 8192], 64, 32, slices),
        thick([1, 4, 64, 128, 384, 512, 1024, 2048], [2, 8, 4096, 2176, 1280, 1536, 0, 0], [16, 32, 8192], 64, 32, slices),
        thick([1, 4, 2048, 64, 192, 256, 512, 1024], [2, 16, 4096, 1088, 640, 768, 0, 0], [8, 32, 8192], 64, 32, slices),
        thick([1, 8, 2048, 32, 96, 128, 256, 512], [2, 16, 4096, 544, 320, 384, 0, 0], [4, 1024, 8192], 64, 32, slices),
        thick([1, 8, 2048, 16, 48, 64, 128, 256], [2, 512, 4096, 272, 160, 192, 0, 0], [4, 1024, 8192], 64, 32, slices),
    ]
}
const LARGE_THICK: [Tile; 5] = thicker(4);
const EXTRA_THICK: [Tile; 5] = thicker(8);

/// How the memory banks change from slice to slice
#[derive(Debug, Clone, Copy, PartialEq)]
enum Turn {
    None,
    Banks,
    Pipes,
}

/// Tile of the small levels, and of the large ones where the layout has it
fn tiles(layout: u32, size: usize) -> Option<(&'static Tile, Option<&'static Tile>, Turn)> {
    let i = size.trailing_zeros() as usize;
    Some(match layout {
        THIN => (&SMALL, None, Turn::None),
        BANKED => (&SMALL, Some(&LARGE[i]), Turn::Banks),
        15 => (&SMALL, Some(&LARGE[i]), Turn::Pipes),
        19 => (&SMALL_THICK[i], None, Turn::None),
        20 => (&SMALL_THICK[i], Some(&LARGE_THICK[i]), Turn::Banks),
        21 => (&SMALL_THICK[i], Some(&LARGE_THICK[i]), Turn::Pipes),
        25 => (&SMALL_THICK[i], Some(&EXTRA_THICK[i]), Turn::Banks),
        26 => (&SMALL_THICK[i], Some(&EXTRA_THICK[i]), Turn::Pipes),
        _ => return None,
    })
}

fn flips(v: usize, bits: &[usize]) -> usize {
    bits.iter().enumerate().filter(|(i, _)| v >> i & 1 != 0).fold(0, |all, (_, b)| all ^ b)
}

/// A mip level in the memory of the console, in elements: pixels, or blocks of 4 x 4
struct Level {
    columns: usize,
    rows: usize,
    /// Slices of the picture, and with those that only fill the memory
    slices: usize,
    padded: usize,
    pitch: usize,
    lines: usize,
    /// None: plain rows
    tile: Option<&'static Tile>,
    turn: Turn,
    size: usize,
}

impl Level {
    fn new(h: &Header, size: usize, side: usize, mip: u32) -> Self {
        let count = |v: usize| v.max(1).div_ceil(side);
        let (width, height, depth) = (h.width as usize, h.height as usize, h.slices());
        let (columns, rows) = (count(width >> mip), count(height >> mip));
        let slices = if h.volume { (depth >> mip).max(1) } else { depth };
        // With mip levels, even the largest one is laid out for sides that are powers of two.
        let many = h.mips > 1;
        let padded = match (many, h.volume) {
            (false, _) => slices,
            (true, false) => depth.next_power_of_two(),
            (true, true) => slices.next_power_of_two(),
        };
        let tiles = tiles(h.layout, size);
        let Some((small, large, turn)) = tiles else {
            let round = |v: usize| if many { v.next_power_of_two() } else { v };
            let (step, lines) = ((64 / size).max(8), round(rows));
            let mut pitch = round(columns).next_multiple_of(step);
            while !(pitch * lines * size).is_multiple_of(PIECE) {
                pitch += step;
            }
            return Self { columns, rows, slices, padded, pitch, lines, tile: None, turn: Turn::None, size };
        };
        let (mut wide, high) =
            if many { ((count(width).next_power_of_two() >> mip).max(1), rows.next_power_of_two()) } else { (columns, rows) };
        let mut tile = small;
        if let Some(large) = large {
            wide = wide.max(large.width >> mip);
            if mip == 0 || wide >= large.width && high >= large.height {
                tile = large;
            }
        }
        let lines = high.next_multiple_of(tile.height);
        let mut pitch = wide.next_multiple_of(tile.width);
        while !(pitch * lines * tile.thick * size).is_multiple_of(PIECE) {
            pitch += tile.width;
        }
        let padded = padded.next_multiple_of(tile.thick);
        Self { columns, rows, slices, padded, pitch, lines, tile: Some(tile), turn: if tile.width > 8 { turn } else { Turn::None }, size }
    }

    /// Bytes of the level with all of its slices
    fn bytes(&self) -> usize {
        (self.pitch * self.lines * self.padded * self.size).next_multiple_of(PIECE)
    }

    /// Element of the memory that holds a place of the picture
    fn place(&self, x: usize, y: usize, z: usize) -> usize {
        let Some(t) = self.tile else { return (z * self.lines + y) * self.pitch + x };
        let layer = z / t.thick;
        let number = (layer * (self.lines / t.height) + y / t.height) * (self.pitch / t.width) + x / t.width;
        let turn = match self.turn {
            Turn::None => 0,
            Turn::Banks => (layer * 3 % 8) << 10,
            Turn::Pipes => (layer % 32) << 8,
        } / self.size;
        number * t.width * t.height * t.thick + (flips(x, &t.x) ^ flips(y, &t.y) ^ flips(z % t.thick, &t.z) ^ turn)
    }
}

impl Header {
    /// Slices of a volume, or pictures of a cube or a list of textures
    pub fn slices(&self) -> usize {
        let depth = self.depth.max(1) as usize;
        // Whether the depth of a cube counts its sides is not written down, so both are understood.
        if self.cube && !depth.is_multiple_of(6) { depth * 6 } else { depth }
    }

    /// Bytes the whole texture takes in the memory of the console
    pub fn memory(&self, format: u32) -> Result<usize> {
        let (size, side) = element(self, format)?;
        Ok((0..self.mips.max(1)).map(|m| Level::new(self, size, side, m).bytes()).sum())
    }

    /// Bytes from the start to one element of the texture
    pub fn address(&self, format: u32, mip: u32, x: usize, y: usize, z: usize) -> Result<usize> {
        let (size, side) = element(self, format)?;
        let before: usize = (0..mip).map(|m| Level::new(self, size, side, m).bytes()).sum();
        Ok(before + Level::new(self, size, side, mip).place(x, y, z) * size)
    }
}

/// Bytes of an element and its side in pixels, after checking that this program knows the layout
fn element(h: &Header, format: u32) -> Result<(usize, usize)> {
    let side = if matches!(format, 71..=84 | 95..=99) { 4 } else { 1 };
    let Some(size) = level_size(format, side as u32, side as u32) else {
        return err("The format of this Xbox texture is not known");
    };
    if h.layout != LINEAR && tiles(h.layout, size).is_none() {
        return err(format!("Xbox texture with the memory layout \"{}\", which this program does not know", layout_name(h.layout)));
    }
    if h.layout == LINEAR && h.slices() > 1 {
        return err("Xbox textures that hold several pictures as plain rows are not supported");
    }
    if !h.whole {
        return err("This Xbox texture is a part of a larger one, which is not supported");
    }
    if h.width == 0 || h.height == 0 || h.mips > 16 || h.depth > 4096 {
        return err("The Xbox texture has an invalid size");
    }
    Ok((size, side))
}

/// Mip levels in the order of a texture on the PC: every picture with all its levels, a volume level by level
fn order(h: &Header) -> Vec<(u32, Option<usize>)> {
    let mips = 0..h.mips.max(1);
    if h.volume { mips.map(|m| (m, None)).collect() } else { (0..h.slices()).flat_map(|z| mips.clone().map(move |m| (m, Some(z)))).collect() }
}

/// Turns the memory of the console into rows, as on the PC. Gives the mip levels one after another, and their number.
pub fn to_rows(h: &Header, format: u32, data: &[u8]) -> Result<(Vec<u8>, u32)> {
    let (size, side) = element(h, format)?;
    let mut levels = Vec::new();
    let mut at = 0usize;
    for mip in 0..h.mips.max(1) {
        let level = Level::new(h, size, side, mip);
        // The filling behind the last picture may be missing.
        let used = level.pitch * level.lines * level.slices.next_multiple_of(level.tile.map_or(1, |t| t.thick)) * size;
        if data.get(at..).is_none_or(|d| d.len() < used) {
            // The last small levels may be missing; the picture itself must be there.
            if mip > 0 {
                break;
            }
            return err("The Xbox texture is shorter than its size says");
        }
        let bytes = level.bytes();
        levels.push((at, level));
        at += bytes;
    }
    let mut out = Vec::new();
    for (mip, slice) in order(h) {
        let Some((start, level)) = levels.get(mip as usize) else { continue };
        for z in slice.map_or(0..level.slices, |z| z..z + 1) {
            for y in 0..level.rows {
                for x in 0..level.columns {
                    let place = start + level.place(x, y, z) * size;
                    out.extend(&data[place..place + size]);
                }
            }
        }
    }
    Ok((out, levels.len() as u32))
}

/// Puts rows into the memory of a texture of the console. What lies between the pixels stays as it was.
pub fn from_rows(h: &Header, format: u32, rows: &[u8], old: &[u8]) -> Result<Vec<u8>> {
    let (size, side) = element(h, format)?;
    let mut out = old.to_vec();
    let mut at = 0usize;
    let levels: Vec<_> = (0..h.mips.max(1))
        .map(|mip| {
            let level = Level::new(h, size, side, mip);
            let start = at;
            at += level.bytes();
            (start, level)
        })
        .collect();
    let mut left = rows.chunks_exact(size);
    for (mip, slice) in order(h) {
        let (start, level) = &levels[mip as usize];
        for z in slice.map_or(0..level.slices, |z| z..z + 1) {
            for y in 0..level.rows {
                for x in 0..level.columns {
                    let place = start + level.place(x, y, z) * size;
                    let (Some(new), Some(memory)) = (left.next(), out.get_mut(place..place + size)) else {
                        return err("The Xbox texture is shorter than its size says, so it cannot be replaced");
                    };
                    memory.copy_from_slice(new);
                }
            }
        }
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
        assert!(to_rows(&h, 28, &memory).unwrap_err().to_string().contains("shorter"));
        h.layout = 17;
        assert!(to_rows(&h, 28, &memory).unwrap_err().to_string().contains("does not know"));
        h.layout = BANKED;
        assert!(to_rows(&h, 28, &memory).unwrap_err().to_string().contains("shorter"));
        h.layout = LINEAR;
        assert!(to_rows(&h, 28, &memory).unwrap().0 == memory);
        h.cube = true;
        assert!(to_rows(&h, 28, &memory).unwrap_err().to_string().contains("plain rows"));
    }

    /// The places Forza Livery Studio names in its own test: BC5, 256 x 256 with three levels
    #[test]
    fn levels_lie_where_the_reference_says() {
        let h = sample(256, 256, 3, BANKED, 5);
        let levels: Vec<_> = (0..3).map(|m| Level::new(&h, 16, 4, m)).collect();
        assert_eq!(levels.iter().map(|l| l.bytes()).collect::<Vec<_>>(), [65536, 16384, 4096]);
        assert!(levels[0].tile.is_some_and(|t| t.width == 64) && levels[1].tile.is_some_and(|t| t.width == 8));
        let holds = |level: &Level, place| (0..level.rows * level.columns).any(|i| level.place(i % level.columns, i / level.columns, 0) == place);
        assert!(holds(&levels[0], 784) && holds(&levels[1], 36));
    }

    /// Sizes and places measured for textures with several pictures
    #[test]
    fn cubes_and_volumes_lie_where_they_were_measured() {
        let many = |width, height, depth, mips, layout, bits: u32| Header { depth, cube: bits == 1, volume: bits == 2, ..sample(width, height, mips, layout, 13) };
        for (h, format, bytes) in [
            (many(512, 512, 6, 10, BANKED, 1), 28, 11_190_272),
            (many(512, 512, 6, 1, BANKED, 1), 28, 6_291_456),
            (many(300, 90, 5, 5, BANKED, 0), 98, 712_704),
            (many(128, 128, 128, 8, 20, 2), 28, 9_589_760),
            (many(128, 64, 20, 5, 21, 2), 28, 1_199_104),
            (many(256, 256, 256, 9, 25, 2), 61, 19_174_656),
            (many(64, 64, 10, 3, 19, 2), 28, 299_008),
        ] {
            assert_eq!(h.memory(format).unwrap(), bytes);
        }
    }

    #[test]
    fn every_tile_uses_each_place_once() {
        for t in LARGE.iter().chain([&SMALL]).chain(&SMALL_THICK).chain(&LARGE_THICK).chain(&EXTRA_THICK) {
            let slice = t.width * t.height;
            let mut used = vec![false; slice * t.thick];
            for i in 0..used.len() {
                let place = flips(i % t.width, &t.x) ^ flips(i % slice / t.width, &t.y) ^ flips(i / slice, &t.z);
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
                    let memory = from_rows(&h, format, &rows, &vec![0xEE; levels.iter().map(|l| l.bytes()).sum()]).unwrap();
                    assert!(to_rows(&h, format, &memory).unwrap() == (rows.clone(), h.mips), "{format} {layout} {width}");
                    assert!(from_rows(&h, format, &rows, &memory[..PIECE]).is_err());
                }
            }
        }
    }
}
