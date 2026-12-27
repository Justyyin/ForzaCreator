//! Texture dictionaries (WTD), and the textures inside models.

use super::rsc::{Maker, Resource, TEXTURES};
use crate::{Error, Result, err, gtav::{joaat, textures::scaled}, rage::{Memory, ROOT}, texture::{Image, Texture}, texture_write};

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub mips: u32,
    at: u64,
}

/// Number of the format for pictures, and bytes of a block; blocks of 0 are pixels of 4 bytes, of 1 are gray pixels.
fn format(code: u32) -> Option<(u32, usize, &'static str)> {
    Some(match &code.to_le_bytes() {
        b"DXT1" => (71, 8, "DXT1"),
        b"DXT3" => (74, 16, "DXT3"),
        b"DXT5" => (77, 16, "DXT5"),
        [21, 0, 0, 0] => (87, 0, "A8R8G8B8"),
        [50, 0, 0, 0] => (61, 1, "L8"),
        _ => return None,
    })
}

fn size(block: usize, width: u32, height: u32) -> usize {
    match block {
        0 => (width * height * 4) as usize,
        1 => (width * height) as usize,
        _ => (width.div_ceil(4) * height.div_ceil(4)) as usize * block,
    }
}

/// Names are stored as `pack:/name.dds`.
fn plain(name: &str) -> String {
    let name = name.rsplit(['/', '\\', ':']).next().unwrap_or(name);
    name.strip_suffix(".dds").unwrap_or(name).to_owned()
}

fn list(r: &Resource, dictionary: u64) -> Result<Vec<Entry>> {
    r.list(dictionary + 0x18)?
        .into_iter()
        .map(|t| {
            let code = r.u32(t + 0x20)?;
            let (width, height) = (u32::from(r.u16(t + 0x1C)?), u32::from(r.u16(t + 0x1E)?));
            if width == 0 || height == 0 || width.max(height) > 16384 {
                return err("A texture has an impossible size");
            }
            let name = r.pointer(t + 0x14)?.map(|p| r.text(p)).transpose()?.unwrap_or_default();
            Ok(Entry { name: plain(&name), width, height, format: format(code).map_or_else(|| format!("{code:08X}"), |f| f.2.into()), mips: u32::from(r.u8(t + 0x27)?).clamp(1, 15), at: t })
        })
        .collect()
}

/// All textures of a file: a dictionary, or the ones a model brings itself
pub fn all(r: &Resource) -> Result<Vec<Entry>> {
    if r.kind == TEXTURES {
        return list(r, ROOT);
    }
    let mut out = Vec::new();
    for drawable in super::model::drawables(r)? {
        if let Some(group) = r.pointer(drawable + 8)? && let Some(dictionary) = r.pointer(group + 4)? {
            out.extend(list(r, dictionary)?);
        }
    }
    Ok(out)
}

fn known(r: &Resource, e: &Entry) -> Result<(u32, usize, &'static str)> {
    format(r.u32(e.at + 0x20)?).ok_or_else(|| Error(format!("{} is stored in a form that is not known ({})", e.name, e.format)))
}

pub fn picture(r: &Resource, e: &Entry) -> Result<Image> {
    let (number, block, _) = known(r, e)?;
    let data = r.at(r.need(e.at + 0x48)?, size(block, e.width, e.height))?;
    let rgba = match block {
        0 => data.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]]).collect(),
        1 => data.iter().flat_map(|g| [*g, *g, *g, 255]).collect(),
        _ => return Texture { width: e.width, height: e.height, mips: 1, cube: false, layers: 1, depth: 1, format: number, details: None, data: data.to_vec() }.decode(),
    };
    Ok(Image { width: e.width, height: e.height, rgba })
}

/// All sizes of a picture in the form of the game
fn encoded(image: &Image, code: u32, mips: u32) -> Result<Vec<u8>> {
    let (number, block, _) = format(code).ok_or_else(|| Error("This form of texture cannot be written".into()))?;
    let mut out = Vec::new();
    for m in 0..mips {
        let level = scaled(image, (image.width >> m).max(1), (image.height >> m).max(1));
        match block {
            0 => out.extend(level.rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0], p[3]])),
            1 => out.extend(level.rgba.as_chunks::<4>().0.iter().map(|p| ((u32::from(p[0]) * 3 + u32::from(p[1]) * 6 + u32::from(p[2])) / 10) as u8)),
            _ => out.extend(texture_write::encode(&level, number, false)?.data),
        }
    }
    Ok(out)
}

/// Puts another picture in the place of a texture, in its size.
pub fn replace(r: &mut Resource, e: &Entry, image: &Image) -> Result<()> {
    let code = r.u32(e.at + 0x20)?;
    known(r, e)?;
    // DXT3 becomes DXT5, which is as large and looks better.
    let code = if &code.to_le_bytes() == b"DXT3" { u32::from_le_bytes(*b"DXT5") } else { code };
    let made = encoded(&scaled(image, e.width, e.height), code, e.mips)?;
    let at = r.need(e.at + 0x48)?;
    // The smallest sizes are left out in some files.
    let fits = r.place(at, made.len()).map_or(r.data.len() - r.place(at, 0)?.start, |p| p.len());
    r.set(at, &made[..fits.min(made.len())])?;
    r.set(e.at + 0x20, &code.to_le_bytes())
}

/// A texture for a new dictionary
pub enum New<'a> {
    Picture(String, &'a Image),
    /// As it is in another file
    Same(&'a Resource, &'a Entry),
}

/// Builds a dictionary from nothing.
pub fn build(all: &[New]) -> Result<Resource> {
    let mut m = Maker::new(0x20);
    let mut graphics: Vec<u8> = Vec::new();
    let mut list: Vec<(u32, u32)> = Vec::new();
    for t in all {
        let (name, width, height, code, mips, data) = match t {
            New::Picture(name, image) => {
                if !image.width.is_power_of_two() || !image.height.is_power_of_two() || image.width.min(image.height) < 4 {
                    return err(format!("{name}: the sides of a texture have to be 4, 8, 16 and so on"));
                }
                let code = u32::from_le_bytes(if image.rgba.iter().skip(3).step_by(4).all(|a| *a == 255) { *b"DXT1" } else { *b"DXT5" });
                let mips = image.width.min(image.height).ilog2() - 1;
                (name.clone(), image.width, image.height, code, mips, encoded(image, code, mips)?)
            }
            New::Same(r, e) => {
                let (_, block, _) = known(r, e)?;
                let total: usize = (0..e.mips).map(|m| size(block, (e.width >> m).max(1), (e.height >> m).max(1))).sum();
                (e.name.clone(), e.width, e.height, r.u32(e.at + 0x20)?, e.mips, r.at(r.need(e.at + 0x48)?, total)?.to_vec())
            }
        };
        let hash = joaat(&name);
        if list.iter().any(|l| l.0 == hash) {
            continue;
        }
        graphics.resize(graphics.len().next_multiple_of(128), 0);
        let place = 0x6000_0000 | graphics.len() as u32;
        graphics.extend(data);
        let text = m.add(format!("pack:/{name}.dds\0").as_bytes());
        let mut s = [0u8; 0x50];
        s[8..12].copy_from_slice(&1u32.to_le_bytes());
        s[0x14..0x18].copy_from_slice(&text.to_le_bytes());
        s[0x1C..0x1E].copy_from_slice(&(width as u16).to_le_bytes());
        s[0x1E..0x20].copy_from_slice(&(height as u16).to_le_bytes());
        s[0x20..0x24].copy_from_slice(&code.to_le_bytes());
        let row = match format(code).expect("checked").1 { 0 => width * 4, 8 => width / 2, _ => width };
        s[0x24..0x26].copy_from_slice(&(row as u16).to_le_bytes());
        s[0x27] = mips as u8;
        for i in 0..3 {
            s[0x28 + i * 4..0x2C + i * 4].copy_from_slice(&1f32.to_le_bytes());
        }
        s[0x48..0x4C].copy_from_slice(&place.to_le_bytes());
        list.push((hash, m.add(&s)));
    }
    if list.is_empty() {
        return err("There are no textures to save");
    }
    // The game searches the names by halves, so they have to be in order.
    list.sort_unstable();
    let map = m.add(&[0; 512]);
    m.put(0x5000_0004, &map.to_le_bytes());
    m.put(0x5000_000C, &1u32.to_le_bytes());
    m.list(0x5000_0010, &list.iter().map(|l| l.0).collect::<Vec<_>>());
    m.list(0x5000_0018, &list.iter().map(|l| l.1).collect::<Vec<_>>());
    Ok(Resource::new(TEXTURES, m.data, &graphics))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dictionary_is_built_and_changed() {
        let red = Image { width: 32, height: 16, rgba: [250, 0, 0, 255].repeat(512) };
        let see = Image { width: 8, height: 8, rgba: [0, 250, 0, 100].repeat(64) };
        let first = build(&[New::Picture("body".into(), &red), New::Picture("glass".into(), &see)]).unwrap();
        let first = Resource::read(&first.write().unwrap()).unwrap();
        let entries = all(&first).unwrap();
        let glass = entries.iter().find(|e| e.name == "glass").unwrap();
        assert_eq!((glass.format.as_str(), picture(&first, glass).unwrap().rgba[3].abs_diff(100) < 4), ("DXT5", true));
        let hashes: Vec<u32> = (0..2).map(|i| first.u32(first.need(ROOT + 0x10).unwrap() + 4 * i).unwrap()).collect();
        assert!(hashes[0] < hashes[1]);
        let mut second = build(&[New::Same(&first, glass), New::Picture("body".into(), &see)]).unwrap();
        for e in all(&second).unwrap() {
            replace(&mut second, &e, &red).unwrap();
        }
        let second = Resource::read(&second.write().unwrap()).unwrap();
        for e in all(&second).unwrap() {
            assert!(picture(&second, &e).unwrap().rgba[0] > 240, "{}", e.name);
        }
        assert_eq!(plain("pack:/a.b.dds"), "a.b");
    }
}
