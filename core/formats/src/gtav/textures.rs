//! Texture dictionaries (YTD), and the textures inside models: reading, and other pictures in the same place.

use super::rsc::{ROOT, Resource};
use crate::{Error, Result, err, texture::{Image, Texture}, texture_write};

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub mips: u32,
    at: u64,
}

/// Number of the format for pictures, and bytes of a block; blocks of 0 are single pixels.
fn format(code: u32) -> Option<(u32, usize, &'static str)> {
    Some(match &code.to_le_bytes() {
        b"DXT1" => (71, 8, "DXT1"),
        b"DXT3" => (74, 16, "DXT3"),
        b"DXT5" => (77, 16, "DXT5"),
        b"ATI1" => (80, 8, "ATI1"),
        b"ATI2" => (83, 16, "ATI2"),
        b"BC7 " => (98, 16, "BC7"),
        [21, 0, 0, 0] => (87, 0, "A8R8G8B8"),
        [22, 0, 0, 0] => (88, 0, "X8R8G8B8"),
        [32, 0, 0, 0] => (28, 0, "A8B8G8R8"),
        _ => return None,
    })
}

fn size(block: usize, width: u32, height: u32) -> usize {
    if block == 0 { (width * height * 4) as usize } else { (width.div_ceil(4) * height.div_ceil(4)) as usize * block }
}

/// The textures of a dictionary in a resource
pub fn list(r: &Resource, dictionary: u64) -> Result<Vec<Entry>> {
    r.list(dictionary + 0x30)?
        .into_iter()
        .map(|t| {
            let code = r.u32(t + 0x58)?;
            let (width, height) = (u32::from(r.u16(t + 0x50)?), u32::from(r.u16(t + 0x52)?));
            if width == 0 || height == 0 || width.max(height) > 16384 {
                return err("A texture has an impossible size");
            }
            let name = r.pointer(t + 0x28)?.map(|p| r.text(p)).transpose()?.unwrap_or_default();
            Ok(Entry { name, width, height, format: format(code).map_or_else(|| format!("{code:08X}"), |f| f.2.into()), mips: u32::from(r.u8(t + 0x5D)?).clamp(1, 15), at: t })
        })
        .collect()
}

/// All textures of a file: a dictionary, or the ones a model brings itself
pub fn all(r: &Resource) -> Result<Vec<Entry>> {
    if r.version == 13 {
        return list(r, ROOT);
    }
    let mut out = Vec::new();
    for drawable in super::model::drawables(r)? {
        if let Some(group) = r.pointer(drawable + 0x10)? && let Some(dictionary) = r.pointer(group + 8)? {
            out.extend(list(r, dictionary)?);
        }
    }
    Ok(out)
}

pub fn picture(r: &Resource, e: &Entry) -> Result<Image> {
    let (number, block, name) = format(r.u32(e.at + 0x58)?).ok_or_else(|| Error(format!("{} is stored in a form that is not known ({})", e.name, e.format)))?;
    let data = r.at(r.need(e.at + 0x70)?, size(block, e.width, e.height))?;
    if block == 0 {
        let rgba = data.as_chunks::<4>().0.iter().flat_map(|p| match name {
            "A8B8G8R8" => *p,
            "A8R8G8B8" => [p[2], p[1], p[0], p[3]],
            _ => [p[2], p[1], p[0], 255],
        });
        return Ok(Image { width: e.width, height: e.height, rgba: rgba.collect() });
    }
    Texture { width: e.width, height: e.height, mips: 1, cube: false, layers: 1, depth: 1, format: number, details: None, data: data.to_vec() }.decode()
}

/// Puts another picture in the place of a texture. It gets the size and the format of the old one, so nothing else moves.
pub fn replace(r: &mut Resource, e: &Entry, image: &Image) -> Result<()> {
    let (number, block, name) = format(r.u32(e.at + 0x58)?).ok_or_else(|| Error(format!("{} is stored in a form that is not known ({})", e.name, e.format)))?;
    let image = scaled(image, e.width, e.height);
    // DXT3 becomes DXT5, which is as large and looks better.
    let (number, code) = if number == 74 { (77, Some(*b"DXT5")) } else { (number, None) };
    let mut made = texture_write::encode(&image, if block == 0 { 28 } else { number }, e.mips > 1)?.data;
    if block == 0 && name != "A8B8G8R8" {
        made.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
    }
    let total: usize = (0..e.mips).map(|m| size(block, (e.width >> m).max(1), (e.height >> m).max(1))).sum();
    if made.len() < total {
        // More sizes are stored than there are down to one pixel: the last is repeated.
        let last = made[made.len() - block.max(4)..].to_vec();
        while made.len() < total {
            made.extend(&last);
        }
    }
    let place = r.place(r.need(e.at + 0x70)?, total)?;
    r.data[place].copy_from_slice(&made[..total]);
    if let Some(code) = code {
        let place = r.place(e.at + 0x58, 4)?;
        r.data[place].copy_from_slice(&code);
    }
    Ok(())
}

/// A texture for a new dictionary
pub enum New<'a> {
    Picture(String, &'a Image),
    /// As it is in another file
    Same(&'a Resource, &'a Entry),
}

/// Builds a dictionary (YTD) from nothing.
pub fn build(all: &[New]) -> Result<Resource> {
    let (mut system, mut graphics) = (vec![0u8; 0x40], Vec::new());
    let mut add = |bytes: &[u8]| {
        system.resize(system.len().next_multiple_of(16), 0);
        let at = ROOT + system.len() as u64;
        system.extend(bytes);
        at
    };
    // Room for what the game notes about the pages when it loads the file
    let pages = add(&{ let mut p = [0u8; 0x30]; (p[8], p[9]) = (1, 1); p });
    let mut list: Vec<(u32, u64)> = Vec::new();
    for t in all {
        let (name, width, height, code, mips, data) = match t {
            New::Picture(name, image) => {
                if !image.width.is_power_of_two() || !image.height.is_power_of_two() || image.width.min(image.height) < 4 {
                    return err(format!("{name}: the sides of a texture have to be 4, 8, 16 and so on"));
                }
                let clear = image.rgba.iter().skip(3).step_by(4).any(|a| *a != 255);
                let (code, number) = if clear { (*b"DXT5", 77) } else { (*b"DXT1", 71) };
                let mips = image.width.min(image.height).ilog2() - 1;
                let made = texture_write::encode(image, number, true)?.data;
                let block = if clear { 16 } else { 8 };
                let total = (0..mips).map(|m| size(block, (image.width >> m).max(1), (image.height >> m).max(1))).sum();
                (name.clone(), image.width, image.height, u32::from_le_bytes(code), mips, made[..total].to_vec())
            }
            New::Same(r, e) => {
                let code = r.u32(e.at + 0x58)?;
                let (_, block, _) = format(code).ok_or_else(|| Error(format!("{} is stored in a form that is not known ({})", e.name, e.format)))?;
                let total: usize = (0..e.mips).map(|m| size(block, (e.width >> m).max(1), (e.height >> m).max(1))).sum();
                (e.name.clone(), e.width, e.height, code, e.mips, r.at(r.need(e.at + 0x70)?, total)?.to_vec())
            }
        };
        let hash = super::joaat(&name);
        if list.iter().any(|l| l.0 == hash) {
            continue;
        }
        graphics.resize(usize::next_multiple_of(graphics.len(), 128), 0);
        let place = 0x6000_0000 + graphics.len() as u64;
        graphics.extend(data);
        let text = add(format!("{name}\0").as_bytes());
        let mut s = [0u8; 0x90];
        s[4..8].copy_from_slice(&1u32.to_le_bytes());
        s[0x28..0x30].copy_from_slice(&text.to_le_bytes());
        s[0x30..0x32].copy_from_slice(&1u16.to_le_bytes());
        s[0x50..0x52].copy_from_slice(&(width as u16).to_le_bytes());
        s[0x52..0x54].copy_from_slice(&(height as u16).to_le_bytes());
        s[0x54..0x56].copy_from_slice(&1u16.to_le_bytes());
        let row = match format(code).expect("checked").1 { 0 => width * 4, 8 => width / 2, _ => width };
        s[0x56..0x58].copy_from_slice(&(row as u16).to_le_bytes());
        s[0x58..0x5C].copy_from_slice(&code.to_le_bytes());
        s[0x5D] = mips as u8;
        s[0x70..0x78].copy_from_slice(&place.to_le_bytes());
        list.push((hash, add(&s)));
    }
    if list.is_empty() {
        return err("There are no textures to save");
    }
    // The game searches the names by halves, so they have to be in order.
    list.sort_unstable();
    let hashes = add(&list.iter().flat_map(|l| l.0.to_le_bytes()).collect::<Vec<_>>());
    let places = add(&list.iter().flat_map(|l| l.1.to_le_bytes()).collect::<Vec<_>>());
    let count = (list.len() as u16).to_le_bytes();
    let mut put = |at: usize, bytes: &[u8]| system[at..at + bytes.len()].copy_from_slice(bytes);
    put(4, &1u32.to_le_bytes());
    put(8, &pages.to_le_bytes());
    put(0x18, &1u32.to_le_bytes());
    for (at, place) in [(0x20, hashes), (0x30, places)] {
        put(at, &place.to_le_bytes());
        put(at + 8, &count);
        put(at + 10, &count);
    }
    Ok(Resource::new(13, system, &graphics))
}

/// The mean of the area each new pixel covers
pub fn scaled(image: &Image, width: u32, height: u32) -> Image {
    if (width, height) == (image.width, image.height) {
        return Image { width, height, rgba: image.rgba.clone() };
    }
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    let (fx, fy) = (image.width as f32 / width as f32, image.height as f32 / height as f32);
    for y in 0..height {
        for x in 0..width {
            let (x0, x1, y0, y1) = (x as f32 * fx, (x + 1) as f32 * fx, y as f32 * fy, (y + 1) as f32 * fy);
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

#[cfg(test)]
pub(crate) mod tests {
    use super::{super::rsc::tests::Maker, *};

    /// Adds a dictionary at `root` and gives the file its textures.
    pub fn dictionary(m: &mut Maker, root: u64, all: &[(&str, u32, u32, u32, [u8; 4])]) {
        let mut places = Vec::new();
        for (name, width, height, code, color) in all {
            let name = m.add(format!("{name}\0").as_bytes());
            let image = Image { width: *width, height: *height, rgba: color.repeat((width * height) as usize) };
            let (number, block, _) = format(*code).unwrap();
            let made = texture_write::encode(&image, if block == 0 { 28 } else { number }, true).unwrap();
            let data = m.add(&made.data);
            let mut t = [0u8; 0x90];
            t[0x28..0x30].copy_from_slice(&name.to_le_bytes());
            t[0x50..0x52].copy_from_slice(&(*width as u16).to_le_bytes());
            t[0x52..0x54].copy_from_slice(&(*height as u16).to_le_bytes());
            t[0x58..0x5C].copy_from_slice(&code.to_le_bytes());
            t[0x5D] = made.mips as u8;
            t[0x70..0x78].copy_from_slice(&data.to_le_bytes());
            places.push(m.add(&t));
        }
        m.list(root + 0x30, &places);
    }

    pub fn ytd(all: &[(&str, u32, u32, u32, [u8; 4])]) -> Vec<u8> {
        let mut m = Maker::new(64);
        dictionary(&mut m, ROOT, all);
        m.finish(13)
    }

    #[test]
    fn a_dictionary_is_built_from_nothing() {
        let old = Resource::read(&ytd(&[("old", 8, 8, u32::from_le_bytes(*b"DXT5"), [9, 200, 9, 128])])).unwrap();
        let entry = all(&old).unwrap().remove(0);
        let red = Image { width: 64, height: 32, rgba: [255, 0, 0, 255].repeat(64 * 32) };
        let made = build(&[New::Picture("new".into(), &red), New::Same(&old, &entry)]).unwrap();
        let again = Resource::read(&made.write().unwrap()).unwrap();
        let list = all(&again).unwrap();
        let of = |n: &str| list.iter().find(|e| e.name == n).unwrap();
        assert_eq!((list.len(), of("new").width, of("new").height, of("new").mips, of("new").format.as_str()), (2, 64, 32, 4, "DXT1"));
        assert_eq!(picture(&again, of("new")).unwrap().rgba[..4], [255, 0, 0, 255]);
        assert_eq!(picture(&again, of("old")).unwrap().rgba, picture(&old, &entry).unwrap().rgba);
        assert!(build(&[]).is_err());
    }

    #[test]
    fn a_picture_takes_the_place_of_another() {
        let code = |c: &[u8; 4]| u32::from_le_bytes(*c);
        let mut r = Resource::read(&ytd(&[("a_sign_1", 32, 16, code(b"DXT5"), [250, 0, 0, 255]), ("plain", 8, 8, 32, [1, 2, 3, 4])])).unwrap();
        let entries = all(&r).unwrap();
        assert_eq!((entries[0].name.as_str(), entries[0].mips, entries[1].format.as_str()), ("a_sign_1", 6, "A8B8G8R8"));
        assert_eq!(picture(&r, &entries[1]).unwrap().rgba[..4], [1, 2, 3, 4]);
        let blue = Image { width: 5, height: 50, rgba: [0, 0, 250, 128].repeat(250) };
        for e in &entries {
            replace(&mut r, e, &blue).unwrap();
        }
        let r = Resource::read(&r.write().unwrap()).unwrap();
        for e in all(&r).unwrap() {
            let p = picture(&r, &e).unwrap();
            assert!(p.rgba[0] < 9 && p.rgba[2] > 240 && p.rgba[3].abs_diff(128) < 4, "{:?}", &p.rgba[..4]);
        }
    }
}
