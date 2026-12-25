//! Textures of the Xbox One: header, and the memory layouts that are publicly described.

use crate::{
    Result, err,
    reader::Reader,
    texture::{decode, level_size},
};
use std::{collections::HashMap, rc::Rc, sync::Mutex};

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
const BANKED: u32 = 14;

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

/// Turns the memory of the console into rows, as on the PC. Gives the mip levels one after another, and their number.
pub fn to_rows(h: &Header, format: u32, data: &[u8]) -> Result<(Vec<u8>, u32)> {
    let block = matches!(format, 71..=84 | 95..=99);
    let Some(size) = level_size(format, if block { 4 } else { 1 }, if block { 4 } else { 1 }) else {
        return err("The format of this Xbox texture is not known");
    };
    if !matches!(h.layout, LINEAR | THIN | BANKED) {
        return err(format!(
            "Xbox texture with the memory layout \"{}\": it depends on the wiring of the console's graphics chip, which is not publicly described",
            layout_name(h.layout)
        ));
    }
    if h.volume || h.cube || h.depth > 1 {
        return err("Xbox textures with several layers are not supported");
    }
    if h.layout == BANKED {
        let side = |v: u32| if block { v.div_ceil(4) as usize } else { v as usize };
        return banked(format, size, side(h.width), side(h.height), if block { 4 } else { 1 }, data).map(|d| (d, 1));
    }
    let mut out = Vec::new();
    let mut levels = 0;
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
        levels += 1;
        at += (pitch * lines * size).next_multiple_of(PIECE);
    }
    Ok((out, levels))
}

/// How the tiles of a texture are spread over the memory chips. The equations are those of AMD's address library for
/// chips of this family; which values the console uses is not published.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Wiring {
    /// Position in `PIPES`
    pipes: usize,
    banks: usize,
    bank_width: usize,
    bank_height: usize,
    aspect: usize,
}

/// For every bit of the pipe number, the bits of the tile's column and row that are combined
const PIPES: [&[(usize, usize)]; 11] = [
    &[(0b11, 0b01), (0b10, 0b10)],
    &[(0b10, 0b01), (0b01, 0b10)],
    &[(0b11, 0b01), (0b10, 0b100)],
    &[(0b101, 0b01), (0b100, 0b100)],
    &[(0b11, 0b01), (0b10, 0b10), (0b100, 0b100)],
    &[(0b110, 0b01), (0b01, 0b10), (0b100, 0b100)],
    &[(0b11, 0b01), (0b100, 0b10), (0b10, 0b100)],
    &[(0b110, 0b01), (0b01, 0b10), (0b10, 0b100)],
    &[(0b11, 0b01), (0b10, 0b1000), (0b100, 0b100)],
    &[(0b11, 0b01), (0b10, 0b10), (0b100, 0b1000), (0b1000, 0b100)],
    &[(0b10, 0b01), (0b01, 0b10), (0b100, 0b1000), (0b1000, 0b100)],
];

fn odd(v: usize) -> usize {
    (v.count_ones() & 1) as usize
}

impl Wiring {
    fn all() -> impl Iterator<Item = Self> {
        let sizes = || [1, 2, 4, 8].into_iter();
        (0..PIPES.len()).flat_map(move |pipes| {
            [16, 8].into_iter().flat_map(move |banks| {
                sizes().flat_map(move |bank_width| {
                    sizes().flat_map(move |bank_height| sizes().map(move |aspect| Self { pipes, banks, bank_width, bank_height, aspect }))
                })
            })
        })
    }

    fn pipe_count(&self) -> usize {
        1 << PIPES[self.pipes].len()
    }

    /// Columns and rows of tiles in a large tile
    fn large(&self) -> (usize, usize) {
        (self.bank_width * self.pipe_count() * self.aspect, self.bank_height * self.banks / self.aspect)
    }

    fn bank(&self, column: usize, row: usize) -> usize {
        let (x, y) = (column / (self.bank_width * self.pipe_count()), row / self.bank_height);
        let bits: &[(usize, usize)] = match self.banks {
            8 => &[(1, 4), (2, 6), (4, 1)],
            _ => &[(1, 8), (2, 12), (4, 2), (8, 1)],
        };
        bits.iter().enumerate().map(|(i, (a, b))| odd((x & a) << 8 | y & b) << i).sum()
    }

    /// Place of a piece of 256 bytes: where the tile `(column, row)` keeps its part `part`
    fn place(&self, column: usize, row: usize, part: usize, parts: usize, columns: usize) -> usize {
        let (wide, high) = self.large();
        let pipes = self.pipe_count();
        let large = row / high * columns.div_ceil(wide) + column / wide;
        let small = row % self.bank_height * self.bank_width + column / pipes % self.bank_width;
        let offset = (large * self.bank_width * self.bank_height + small) * parts + part;
        let pipe: usize = PIPES[self.pipes].iter().enumerate().map(|(i, (a, b))| odd((column & a) << 8 | row & b) << i).sum();
        (offset * self.banks + self.bank(column, row)) * pipes + pipe
    }
}

/// The wiring found last; it settles pictures that are too plain to tell.
static FOUND: Mutex<Option<Wiring>> = Mutex::new(None);

/// Tiles spread over memory chips. All possible wirings are tried; the right one gives a picture without breaks
/// between the tiles. If that is not clear, nothing is returned.
fn banked(format: u32, size: usize, columns: usize, rows: usize, pixels: usize, data: &[u8]) -> Result<Vec<u8>> {
    const UNCLEAR: &str = "The memory layout \"2D thin\" of this Xbox texture could not be found out: no arrangement of its tiles gives a clear picture";
    let tile = 64 * size;
    let (wide, high) = (columns.div_ceil(8), rows.div_ceil(8));
    if tile < PIECE {
        return err("Xbox textures with the memory layout \"2D thin\" and less than 4 bytes for a pixel are not supported");
    }
    let parts = tile / PIECE;
    let fits = |w: &Wiring| {
        let (a, b) = w.large();
        a * b * tile * wide.div_ceil(a) * high.div_ceil(b) <= data.len()
    };
    // Every piece must be used once at most, or it is not a possible wiring.
    let possible = |w: &Wiring| {
        let (a, b) = w.large();
        let mut used = vec![false; a * b];
        fits(w) && (0..a * b).all(|i| {
            let place = w.place(i % a, i / a, 0, parts, a);
            let place = place / (w.pipe_count() * w.banks) / parts * w.pipe_count() * w.banks + place % (w.pipe_count() * w.banks);
            used.get_mut(place).is_some_and(|u| !std::mem::replace(u, true))
        })
    };
    let arrange = |w: &Wiring, column: usize, row: usize| -> Vec<u8> {
        (0..parts).flat_map(|p| {
            let at = w.place(column, row, p, parts, wide) * PIECE;
            data[at..at + PIECE].iter().copied()
        }).collect()
    };
    // Tiles are looked at again and again, always the same ones.
    let mut seen: HashMap<usize, Rc<Vec<u8>>> = HashMap::new();
    let mut image = |w: &Wiring, column: usize, row: usize| -> Result<Rc<Vec<u8>>> {
        let key = w.place(column, row, 0, parts, wide) << 24 | if parts > 1 { w.place(column, row, 1, parts, wide) & 0xFF_FFFF } else { 0 };
        if let Some(known) = seen.get(&key) {
            return Ok(known.clone());
        }
        let raw = arrange(w, column, row);
        let order = (0..64).map(|i| spread(i & 7) | spread(i >> 3) << 1);
        let sorted: Vec<u8> = order.flat_map(|p| raw[p * size..(p + 1) * size].iter().copied()).collect();
        let new = Rc::new(decode(format, &sorted, 8 * pixels, 8 * pixels)?);
        seen.insert(key, new.clone());
        Ok(new)
    };
    let side = 8 * pixels;
    let difference = |a: &[u8], b: &[u8], i: usize, j: usize| (0..4).map(|c| u64::from(a[i * 4 + c].abs_diff(b[j * 4 + c]))).sum::<u64>();
    // Breaks at the edges of some tiles, and the usual change from pixel to pixel inside them
    let mut judge = |w: &Wiring, most: usize| -> Result<(f64, f64)> {
        let (full_columns, full_rows) = (columns / 8, rows / 8);
        if full_columns < 2 || full_rows < 2 {
            return err(UNCLEAR);
        }
        let count = (full_columns - 1) * (full_rows - 1);
        let step = (count / most).max(1) | 1;
        let (mut edges, mut inside, mut n) = (0, 0, 0u64);
        for i in (0..count).step_by(step) {
            let (x, y) = (i % (full_columns - 1), i / (full_columns - 1));
            let (here, right, below) = (image(w, x, y)?, image(w, x + 1, y)?, image(w, x, y + 1)?);
            for k in 0..side {
                edges += difference(&here, &right, k * side + side - 1, k * side) + difference(&here, &below, (side - 1) * side + k, k);
                inside += difference(&here, &here, k * side + side / 2 - 1, k * side + side / 2);
                inside += difference(&here, &here, (side / 2 - 1) * side + k, side / 2 * side + k);
            }
            n += side as u64;
        }
        Ok((edges as f64 / n as f64, inside as f64 / n as f64))
    };
    let same = |a: &Wiring, b: &Wiring| (0..high).all(|y| (0..wide).all(|x| a.place(x, y, 0, parts, wide) == b.place(x, y, 0, parts, wide)));

    let mut list = Vec::new();
    for w in Wiring::all().filter(possible) {
        list.push((judge(&w, 40)?, w));
    }
    list.sort_by(|a, b| a.0.0.total_cmp(&b.0.0));
    list.truncate(24);
    for entry in &mut list {
        entry.0 = judge(&entry.1, 600)?;
    }
    list.sort_by(|a, b| a.0.0.total_cmp(&b.0.0));
    let Some(&((edges, inside), best)) = list.first() else { return err(UNCLEAR) };
    let second = list.iter().find(|e| !same(&e.1, &best)).map_or(f64::INFINITY, |e| e.0.0);
    let clear = edges <= inside * 2.0 + 2.0 && second > edges * 1.15 + 0.5;
    let mut found = FOUND.lock().expect("wiring");
    let wiring = if clear {
        *found = Some(best);
        best
    } else {
        match *found {
            Some(w) if list.iter().any(|e| e.1 == w && e.0.0 <= edges * 1.15 + 0.5) => w,
            _ => return err(UNCLEAR),
        }
    };
    let mut out = vec![0; columns * rows * size];
    for row in 0..high {
        for column in 0..wide {
            let raw = arrange(&wiring, column, row);
            for i in 0..64 {
                let (x, y) = (column * 8 + i % 8, row * 8 + i / 8);
                if x < columns && y < rows {
                    let from = (spread(i & 7) | spread(i >> 3) << 1) * size;
                    let to = (y * columns + x) * size;
                    out[to..to + size].copy_from_slice(&raw[from..from + size]);
                }
            }
        }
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
        let (rows, _) = to_rows(&h, 28, &memory).unwrap();
        let pixel = |x: usize, y: usize| rows[(y * 16 + x) * 4];
        assert_eq!([pixel(0, 0), pixel(1, 0), pixel(0, 1), pixel(2, 0), pixel(7, 7), pixel(8, 0)], [0, 1, 2, 4, 63, 64]);
        h.layout = 15;
        assert!(to_rows(&h, 28, &memory).unwrap_err().to_string().contains("3D thin"));
        h.layout = BANKED;
        assert!(to_rows(&h, 28, &memory).unwrap_err().to_string().contains("2D thin"));
        h.layout = LINEAR;
        assert!(to_rows(&h, 28, &memory).is_err());
    }

    /// Lays a picture out as the console would with this wiring.
    fn spread_out(w: &Wiring, picture: &[u8], size: usize, columns: usize, rows: usize) -> Vec<u8> {
        let (a, b) = w.large();
        let (wide, high) = (columns / 8, rows / 8);
        let mut out = vec![0; a * b * 64 * size * wide.div_ceil(a) * high.div_ceil(b)];
        for y in 0..rows {
            for x in 0..columns {
                let inner = (spread(x & 7) | spread(y & 7) << 1) * size;
                let place = w.place(x / 8, y / 8, inner / PIECE, 64 * size / PIECE, wide) * PIECE + inner % PIECE;
                out[place..place + size].copy_from_slice(&picture[(y * columns + x) * size..][..size]);
            }
        }
        out
    }

    #[test]
    fn the_wiring_is_found_from_the_picture() {
        let (columns, rows) = (256, 256);
        let value = |x: usize, y: usize| {
            let (x, y) = (x as f32 / 256.0, y as f32 / 256.0);
            let wave = |a: f32, b: f32, c: f32| (((x * a + y * b + c).sin() * 0.4 + (x * b * 1.7 - y * a).cos() * 0.4) * 127.0 + 128.0) as u8;
            [wave(9.0, 4.0, 0.0), wave(3.0, 11.0, 1.0), wave(7.0, 7.5, 2.0), 255]
        };
        let colors: Vec<u8> = (0..columns * rows).flat_map(|i| value(i % columns, i / columns)).collect();
        // Blocks of one color each
        let blocks: Vec<u8> = (0..columns * rows)
            .flat_map(|i| {
                let c = value(i % columns, i / columns);
                let packed = (u16::from(c[0] >> 3) << 11 | u16::from(c[1] >> 2) << 5 | u16::from(c[2] >> 3)).to_le_bytes();
                [packed[0], packed[1], packed[0], packed[1], 0, 0, 0, 0]
            })
            .collect();
        let wirings = [
            Wiring { pipes: 0, banks: 16, bank_width: 1, bank_height: 2, aspect: 4 },
            Wiring { pipes: 4, banks: 16, bank_width: 1, bank_height: 4, aspect: 2 },
        ];
        for w in wirings {
            assert!(banked(28, 4, columns, rows, 1, &spread_out(&w, &colors, 4, columns, rows)).unwrap() == colors, "{w:?}");
        }
        assert!(banked(71, 8, columns, rows, 4, &spread_out(&wirings[1], &blocks, 8, columns, rows)).unwrap() == blocks);
        // Noise fits nowhere.
        let mut seed = 1u32;
        let noise: Vec<u8> = (0..columns * rows * 4).map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        }).collect();
        *FOUND.lock().unwrap() = None;
        assert!(banked(28, 4, columns, rows, 1, &noise).is_err());
    }
}
