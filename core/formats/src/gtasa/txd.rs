//! Texture files of San Andreas (TXD): reading, exchanging pictures and building new ones.

use super::{Body, Chunk, Cursor, DICTIONARY, EXTENSION, STRUCT, TEXTURE_NATIVE, latin};
use crate::{Error, Result, err, texture::{Image, Texture}, texture_write};

const BC1: u32 = 71;
const BC2: u32 = 74;
const BC3: u32 = 77;

pub struct Entry {
    pub name: String,
    pub mask: String,
    pub width: u32,
    pub height: u32,
    /// DXT1, 8888 and so on
    pub format: String,
    pub mips: u8,
    pub alpha: bool,
}

pub struct Txd {
    chunks: Vec<Chunk>,
}

/// Header of a texture for the PC
struct Head<'a> {
    entry: Entry,
    platform: u32,
    raster: u32,
    code: [u8; 4],
    depth: u8,
    palette: &'a [u8],
    /// The largest picture
    data: &'a [u8],
}

fn head(chunk: &Chunk) -> Result<Head<'_>> {
    let mut c = Cursor(chunk.head());
    let platform = c.u32()?;
    if platform != 8 && platform != 9 {
        return err("The textures are stored for a console and cannot be read");
    }
    c.u32()?;
    let (name, mask) = (latin(c.take(32)?), latin(c.take(32)?));
    let raster = c.u32()?;
    let code: [u8; 4] = c.take(4)?.try_into().unwrap();
    let (width, height) = (u32::from(c.u16()?), u32::from(c.u16()?));
    let [depth, mips, _kind, flags] = c.take(4)?.try_into().unwrap();
    let palette = c.take(if raster & 0x2000 != 0 { 1024 } else if raster & 0x4000 != 0 { if depth == 4 { 64 } else { 128 } } else { 0 })?;
    let size = c.u32()? as usize;
    let data = c.take(size)?;
    // On Direct3D 8 the last byte is the kind of compression, on 9 a set of flags.
    let packed = if platform == 8 { flags } else if flags & 8 != 0 { code[3].wrapping_sub(b'0') } else { 0 };
    let format = match (packed, raster >> 8 & 0xF) {
        (1..=5, _) => format!("DXT{packed}"),
        _ if !palette.is_empty() => "Palette".into(),
        (_, 1) => "1555".into(),
        (_, 2) => "565".into(),
        (_, 3) => "4444".into(),
        (_, 4) => "Gray".into(),
        (_, 5) => "8888".into(),
        (_, 6) => "888".into(),
        (_, 10) => "555".into(),
        (_, n) => return err(format!("{name} has an unknown format ({n})")),
    };
    let alpha = if platform == 8 { u32::from_le_bytes(code) != 0 } else { flags & 1 != 0 };
    if width == 0 || height == 0 || width.max(height) > 8192 {
        return err(format!("{name} has an impossible size"));
    }
    Ok(Head { entry: Entry { name, mask, width, height, format, mips, alpha }, platform, raster, code, depth, palette, data })
}

fn decode(h: &Head) -> Result<Image> {
    let (width, height) = (h.entry.width, h.entry.height);
    let n = (width * height) as usize;
    let short = || Error(format!("{} is cut off", h.entry.name));
    let packed = match h.entry.format.as_str() {
        "DXT1" => BC1,
        "DXT2" | "DXT3" => BC2,
        "DXT4" | "DXT5" => BC3,
        _ => 0,
    };
    if packed != 0 {
        return Texture { width, height, mips: 1, cube: false, layers: 1, depth: 1, format: packed, details: None, data: h.data.to_vec() }.decode();
    }
    let wide = |v: u32, bits: u32| (v * 255 / ((1 << bits) - 1)) as u8;
    let mut rgba = Vec::with_capacity(n * 4);
    if !h.palette.is_empty() {
        for i in h.data.get(..n).ok_or_else(short)? {
            let color = h.palette.as_chunks::<4>().0.get(*i as usize).copied().unwrap_or([0; 4]);
            rgba.extend(if h.entry.alpha { color } else { [color[0], color[1], color[2], 255] });
        }
        return Ok(Image { width, height, rgba });
    }
    match h.entry.format.as_str() {
        "8888" | "888" => {
            let step = if h.depth == 24 { 3 } else { 4 };
            for p in h.data.get(..n * step).ok_or_else(short)?.chunks_exact(step) {
                let alpha = if step == 4 && h.entry.format == "8888" { p[3] } else { 255 };
                rgba.extend([p[2], p[1], p[0], alpha]);
            }
        }
        "Gray" => h.data.get(..n).ok_or_else(short)?.iter().for_each(|v| rgba.extend([*v, *v, *v, 255])),
        format => {
            for p in h.data.get(..n * 2).ok_or_else(short)?.as_chunks::<2>().0 {
                let v = u32::from(u16::from_le_bytes(*p));
                rgba.extend(match format {
                    "565" => [wide(v >> 11, 5), wide(v >> 5 & 63, 6), wide(v & 31, 5), 255],
                    "4444" => [wide(v >> 8 & 15, 4), wide(v >> 4 & 15, 4), wide(v & 15, 4), wide(v >> 12, 4)],
                    "1555" => [wide(v >> 10 & 31, 5), wide(v >> 5 & 31, 5), wide(v & 31, 5), if v >> 15 == 1 { 255 } else { 0 }],
                    _ => [wide(v >> 10 & 31, 5), wide(v >> 5 & 31, 5), wide(v & 31, 5), 255],
                });
            }
        }
    }
    Ok(Image { width, height, rgba })
}

/// The next power of two, which old graphics cards and the game expect, at most `most`
fn side(v: u32, most: u32) -> u32 {
    let up = v.max(4).next_power_of_two();
    let near = if up > v && up - v > v - up / 2 && up > 4 { up / 2 } else { up };
    near.min(most)
}

/// Fits a picture to sides the game takes.
pub fn fit(image: &Image, most: u32) -> Image {
    let (width, height) = (side(image.width, most), side(image.height, most));
    if (width, height) == (image.width, image.height) {
        return Image { width, height, rgba: image.rgba.clone() };
    }
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    // The mean of the area each new pixel covers; for larger pictures the nearest pixel between two is blended.
    for y in 0..height {
        for x in 0..width {
            let span = |v: u32, new: u32, old: u32| (v as f32 * old as f32 / new as f32, (v + 1) as f32 * old as f32 / new as f32);
            let ((x0, x1), (y0, y1)) = (span(x, width, image.width), span(y, height, image.height));
            let (mut sum, mut weight) = ([0.0f32; 4], 0.0f32);
            for sy in y0 as u32..(y1.ceil() as u32).min(image.height) {
                for sx in x0 as u32..(x1.ceil() as u32).min(image.width) {
                    let part = (x1.min(sx as f32 + 1.0) - x0.max(sx as f32)) * (y1.min(sy as f32 + 1.0) - y0.max(sy as f32));
                    let at = ((sy * image.width + sx) * 4) as usize;
                    sum.iter_mut().zip(&image.rgba[at..at + 4]).for_each(|(s, v)| *s += *v as f32 * part);
                    weight += part;
                }
            }
            rgba.extend(sum.map(|s| (s / weight.max(1e-6)).round().clamp(0.0, 255.0) as u8));
        }
    }
    Image { width, height, rgba }
}

fn native(name: &str, mask: &str, image: &Image, version: u32) -> Result<Chunk> {
    let image = fit(image, 4096);
    let alpha = image.rgba.as_chunks::<4>().0.iter().any(|p| p[3] < 255);
    let (format, code) = if alpha { (BC3, b"DXT5") } else { (BC1, b"DXT1") };
    let texture = texture_write::encode(&image, format, true)?;
    let mut head = 9u32.to_le_bytes().to_vec();
    head.extend(0x1106u32.to_le_bytes());
    for text in [name, mask] {
        let mut field = [0u8; 32];
        field.iter_mut().zip(text.bytes().take(31)).for_each(|(a, b)| *a = b);
        head.extend(field);
    }
    let raster: u32 = 0x8000 | if alpha { 0x0300 } else { 0x0200 };
    head.extend(raster.to_le_bytes());
    head.extend(code);
    head.extend((image.width as u16).to_le_bytes());
    head.extend((image.height as u16).to_le_bytes());
    head.extend([16, texture.mips as u8, 4, 8 | u8::from(alpha)]);
    let mut at = 0;
    let block = if alpha { 16 } else { 8 };
    for level in 0..texture.mips {
        let size = ((image.width >> level).max(1).div_ceil(4) * (image.height >> level).max(1).div_ceil(4) * block) as usize;
        head.extend((size as u32).to_le_bytes());
        head.extend(texture.data.get(at..at + size).ok_or_else(|| Error("The picture could not be packed".into()))?);
        at += size;
    }
    let part = |id, body| Chunk { id, version, body };
    Ok(part(TEXTURE_NATIVE, Body::Chunks(vec![part(STRUCT, Body::Data(head)), part(EXTENSION, Body::Chunks(vec![]))])))
}

/// Whether the game takes this as the name of a texture
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() < 32 && name.bytes().all(|b| b.is_ascii_graphic())
}

impl Txd {
    pub fn new() -> Self {
        Self { chunks: vec![Chunk::list(DICTIONARY, vec![Chunk::data(STRUCT, vec![0, 0, 2, 0]), Chunk::list(EXTENSION, vec![])])] }
    }

    pub fn read(data: &[u8]) -> Result<Self> {
        let chunks = super::read(data)?;
        if !chunks.iter().any(|c| c.id == DICTIONARY) {
            return err("The file holds no textures");
        }
        Ok(Self { chunks })
    }

    pub fn write(&self) -> Vec<u8> {
        super::write(&self.chunks)
    }

    fn dictionary(&self) -> &Chunk {
        self.chunks.iter().find(|c| c.id == DICTIONARY).expect("checked when opened")
    }

    fn natives(&self) -> impl Iterator<Item = &Chunk> {
        self.dictionary().all(TEXTURE_NATIVE)
    }

    /// All textures. One that cannot be read is given with the reason.
    pub fn entries(&self) -> Vec<Result<Entry>> {
        self.natives().map(|c| head(c).map(|h| h.entry)).collect()
    }

    fn find(&self, name: &str) -> Option<&Chunk> {
        self.natives().find(|c| c.head().get(8..40).is_some_and(|n| latin(n).eq_ignore_ascii_case(name)))
    }

    pub fn picture(&self, name: &str) -> Result<Image> {
        decode(&head(self.find(name).ok_or_else(|| Error(format!("There is no texture called {name}")))?)?)
    }

    fn change(&mut self, work: impl FnOnce(&mut Vec<Chunk>)) {
        let dictionary = self.chunks.iter_mut().find(|c| c.id == DICTIONARY).expect("checked when opened");
        let Body::Chunks(all) = &mut dictionary.body else { return };
        work(all);
        let count = all.iter().filter(|c| c.id == TEXTURE_NATIVE).count() as u16;
        if let Some(Body::Data(head)) = all.iter_mut().find(|c| c.id == STRUCT).map(|c| &mut c.body)
            && head.len() >= 2
        {
            head[..2].copy_from_slice(&count.to_le_bytes());
        }
    }

    /// Exchanges the picture of a texture or adds a new one.
    pub fn set(&mut self, name: &str, image: &Image) -> Result<()> {
        if !valid_name(name) {
            return err("The name of a texture has 1 to 31 letters, digits or signs, and no spaces");
        }
        let (mask, version) = (self.find(name).and_then(|c| head(c).ok()).map(|h| h.entry.mask).unwrap_or_default(), self.dictionary().version);
        let new = native(name, &mask, image, version)?;
        self.change(|all| {
            let named = |c: &Chunk| c.id == TEXTURE_NATIVE && c.head().get(8..40).is_some_and(|n| latin(n).eq_ignore_ascii_case(name));
            match all.iter().position(named) {
                Some(i) => all[i] = new,
                None => {
                    let end = all.iter().rposition(|c| c.id == TEXTURE_NATIVE).map_or(1, |i| i + 1).min(all.len());
                    all.insert(end, new);
                }
            }
        });
        Ok(())
    }

    pub fn remove(&mut self, name: &str) {
        self.change(|all| all.retain(|c| !(c.id == TEXTURE_NATIVE && c.head().get(8..40).is_some_and(|n| latin(n).eq_ignore_ascii_case(name)))));
    }

    pub fn rename(&mut self, name: &str, new: &str) -> Result<()> {
        if !valid_name(new) {
            return err("The name of a texture has 1 to 31 letters, digits or signs, and no spaces");
        }
        if !name.eq_ignore_ascii_case(new) && self.find(new).is_some() {
            return err(format!("There is a texture called {new} already"));
        }
        self.change(|all| {
            for chunk in all.iter_mut().filter(|c| c.id == TEXTURE_NATIVE) {
                if let Some(Body::Data(head)) = chunk.chunks_mut().iter_mut().find(|c| c.id == STRUCT).map(|c| &mut c.body)
                    && head.len() >= 40
                    && latin(&head[8..40]).eq_ignore_ascii_case(name)
                {
                    head[8..40].fill(0);
                    head[8..8 + new.len()].copy_from_slice(new.as_bytes());
                }
            }
        });
        Ok(())
    }

    /// Platform and raw values of a texture, for the page that shows them
    pub fn details(&self, name: &str) -> Option<String> {
        let h = head(self.find(name)?).ok()?;
        let e = &h.entry;
        Some(format!("{} x {}, {}, {} sizes, Direct3D {}, raster {:04X}, {}{}", e.width, e.height, e.format, e.mips, h.platform, h.raster, latin(&h.code), if e.alpha { ", transparent" } else { "" }))
    }
}

impl Default for Txd {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: u32, height: u32, alpha: u8) -> Image {
        Image { width, height, rgba: (0..width * height).flat_map(|_| [200, 40, 80, alpha]).collect() }
    }

    fn raw(raster: u32, depth: u8, flags: u8, palette: &[u8], data: &[u8]) -> Vec<u8> {
        let mut head = 9u32.to_le_bytes().to_vec();
        head.extend([0; 4]);
        let mut name = [0u8; 64];
        name[0] = b'x';
        head.extend(name);
        head.extend(raster.to_le_bytes());
        head.extend(21u32.to_le_bytes());
        head.extend([2, 0, 1, 0, depth, 1, 4, flags]);
        head.extend(palette);
        head.extend((data.len() as u32).to_le_bytes());
        head.extend(data);
        super::super::write(&[Chunk::list(DICTIONARY, vec![Chunk::data(STRUCT, vec![1, 0, 2, 0]), Chunk::list(TEXTURE_NATIVE, vec![Chunk::data(STRUCT, head)])])])
    }

    #[test]
    fn pictures_go_in_and_come_out() {
        let mut txd = Txd::new();
        txd.set("body", &picture(100, 60, 255)).unwrap();
        txd.set("glass", &picture(16, 16, 128)).unwrap();
        let mut txd = Txd::read(&txd.write()).unwrap();
        let all: Vec<_> = txd.entries().into_iter().map(|e| e.unwrap()).collect();
        assert_eq!(all.iter().map(|e| (e.name.as_str(), e.width, e.height, e.format.as_str(), e.alpha, e.mips)).collect::<Vec<_>>(), [("body", 128, 64, "DXT1", false, 8), ("glass", 16, 16, "DXT5", true, 5)]);
        let p = txd.picture("GLASS").unwrap();
        assert!(p.rgba[0].abs_diff(200) < 9 && p.rgba[3].abs_diff(128) < 3);
        txd.rename("glass", "window").unwrap();
        assert!(txd.rename("window", "body").is_err() && txd.set("a b", &p).is_err());
        txd.remove("body");
        let txd = Txd::read(&txd.write()).unwrap();
        assert_eq!((txd.entries().len(), txd.dictionary().head()[0]), (1, 1));
        assert!(txd.picture("window").is_ok() && txd.picture("body").is_err());
    }

    #[test]
    fn every_way_to_store_a_picture_is_read() {
        let read = |data: Vec<u8>| Txd::read(&data).unwrap().picture("x").unwrap().rgba;
        assert_eq!(read(raw(0x500, 32, 1, &[], &[1, 2, 3, 4, 5, 6, 7, 8])), [3, 2, 1, 4, 7, 6, 5, 8]);
        assert_eq!(read(raw(0x600, 32, 0, &[], &[1, 2, 3, 4, 5, 6, 7, 8])), [3, 2, 1, 255, 7, 6, 5, 255]);
        assert_eq!(read(raw(0x200, 16, 0, &[], &[0, 0xF8, 0x1F, 0])), [255, 0, 0, 255, 0, 0, 255, 255]);
        assert_eq!(read(raw(0x100, 16, 1, &[], &[0xFF, 0x7F, 0, 0x80])), [255, 255, 255, 0, 0, 0, 0, 255]);
        let mut palette = vec![0; 1024];
        palette[4..8].copy_from_slice(&[9, 8, 7, 6]);
        assert_eq!(read(raw(0x2500, 8, 1, &palette, &[1, 0])), [9, 8, 7, 6, 0, 0, 0, 0]);
        let whole = raw(0x500, 32, 1, &[], &[0; 8]);
        for n in 0..whole.len() {
            if let Ok(t) = Txd::read(&whole[..n]) {
                assert!(t.picture("x").is_err());
            }
        }
    }
}
