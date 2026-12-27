//! Makes textures from pictures and writes them as .swatchbin.

use crate::{
    Result,
    bundle::{OwnedBlob, OwnedBundle, tag},
    codec::Guid,
    err,
    texture::{Image, Texture, level_size},
    xbox,
};
use glam::Vec4;

/// Formats a picture can be stored in: DXGI number without and with sRGB, name and use.
pub const FORMATS: [(u32, u32, &str, &str); 6] = [
    (98, 99, "BC7", "Best quality with transparency"),
    (71, 72, "BC1", "Smallest file, no transparency"),
    (77, 78, "BC3", "Transparency, for older games"),
    (83, 83, "BC5", "Normal maps"),
    (80, 80, "BC4", "One channel, such as roughness or AO"),
    (28, 29, "RGBA8", "Not compressed, very large"),
];

pub(crate) fn half_size(image: &Image) -> Image {
    let (width, height) = ((image.width / 2).max(1), (image.height / 2).max(1));
    let at = |x: u32, y: u32, c: usize| {
        let (x, y) = (x.min(image.width - 1), y.min(image.height - 1));
        u32::from(image.rgba[((y * image.width + x) * 4) as usize + c])
    };
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            for c in 0..4 {
                let (x, y) = (x * 2, y * 2);
                rgba.push(((at(x, y, c) + at(x + 1, y, c) + at(x, y + 1, c) + at(x + 1, y + 1, c) + 2) / 4) as u8);
            }
        }
    }
    Image { width, height, rgba }
}

/// Stores a picture in one of [`FORMATS`], with smaller copies for the distance if wanted.
pub fn encode(image: &Image, format: u32, mips: bool) -> Result<Texture> {
    if image.width == 0 || image.height == 0 || image.width.max(image.height) > 16384 {
        return err("A texture needs between 1 and 16384 pixels on each side");
    }
    if !FORMATS.iter().any(|f| f.0 == format || f.1 == format) {
        return err(format!("Pictures cannot be stored in format {format}"));
    }
    let (mut data, mut count) = (Vec::new(), 0);
    let mut level = Image { width: image.width, height: image.height, rgba: image.rgba.clone() };
    loop {
        data.extend(encode_level(&level, format));
        count += 1;
        if !mips || level.width == 1 && level.height == 1 {
            break;
        }
        level = half_size(&level);
    }
    Ok(Texture { width: image.width, height: image.height, mips: count, cube: false, layers: 1, depth: 1, format, details: None, data })
}

fn encode_level(image: &Image, format: u32) -> Vec<u8> {
    if matches!(format, 28 | 29) {
        return image.rgba.clone();
    }
    let blocks_y = image.height.div_ceil(4) as usize;
    let block_row = |by: usize| -> Vec<u8> {
        let mut out = Vec::new();
        for bx in 0..image.width.div_ceil(4) {
            let mut block = [[0u8; 4]; 16];
            for (i, pixel) in block.iter_mut().enumerate() {
                // Pictures that are not a multiple of four repeat their last pixels.
                let x = (bx * 4 + i as u32 % 4).min(image.width - 1);
                let y = (by as u32 * 4 + i as u32 / 4).min(image.height - 1);
                let at = ((y * image.width + x) * 4) as usize;
                pixel.copy_from_slice(&image.rgba[at..at + 4]);
            }
            match format {
                71 | 72 => out.extend(bc1(&block)),
                77 | 78 => {
                    out.extend(bc4(&block.map(|p| p[3])));
                    out.extend(bc1(&block));
                }
                80 => out.extend(bc4(&block.map(|p| p[0]))),
                83 => {
                    out.extend(bc4(&block.map(|p| p[0])));
                    out.extend(bc4(&block.map(|p| p[1])));
                }
                _ => out.extend(bc7(&block)),
            }
        }
        out
    };
    // Rows do not depend on each other.
    let threads = std::thread::available_parallelism().map_or(4, usize::from).min(blocks_y);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let rows = std::sync::Mutex::new(vec![Vec::new(); blocks_y]);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let y = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if y >= blocks_y {
                        break;
                    }
                    let row = block_row(y);
                    rows.lock().expect("no panics while locked")[y] = row;
                }
            });
        }
    });
    rows.into_inner().expect("no panics while locked").concat()
}

/// Ends of the line through the colours of a block.
fn line(points: &[Vec4; 16]) -> (Vec4, Vec4) {
    let mean = points.iter().copied().sum::<Vec4>() / 16.0;
    let (min, max) = points.iter().fold((Vec4::MAX, Vec4::MIN), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
    let mut axis = max - min;
    if axis == Vec4::ZERO {
        return (mean, mean);
    }
    // The strongest direction, found by applying the spread of the points to a guess again and again.
    for _ in 0..6 {
        let next: Vec4 = points.iter().map(|p| (*p - mean) * (*p - mean).dot(axis)).sum();
        if next.length_squared() < 1e-9 {
            break;
        }
        axis = next.normalize();
    }
    let axis = axis.normalize_or_zero();
    let along = points.iter().map(|p| (*p - mean).dot(axis));
    let (low, high) = along.fold((f32::MAX, f32::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    (mean + axis * low, mean + axis * high)
}

fn nearest(point: Vec4, palette: &[Vec4]) -> usize {
    let distance = |p: &Vec4| (*p - point).length_squared();
    (0..palette.len()).min_by(|a, b| distance(&palette[*a]).total_cmp(&distance(&palette[*b]))).unwrap_or(0)
}

fn bc1(block: &[[u8; 4]; 16]) -> [u8; 8] {
    let points = block.map(|p| Vec4::new(p[0].into(), p[1].into(), p[2].into(), 0.0));
    let (a, b) = line(&points);
    // Green has one bit more, which turns dark gray into green. Gray stays gray without it.
    let gray = block.iter().all(|p| p[0].abs_diff(p[1]) < 4 && p[1].abs_diff(p[2]) < 4);
    let pack = |c: Vec4| {
        let part = |v: f32, max: f32| (v / 255.0 * max).round().clamp(0.0, max) as u16;
        if gray {
            let v = part((c.x + c.y + c.z) / 3.0, 31.0);
            return v << 11 | (v << 1 | v >> 4) << 5 | v;
        }
        part(c.x, 31.0) << 11 | part(c.y, 63.0) << 5 | part(c.z, 31.0)
    };
    let (mut high, mut low) = (pack(b), pack(a));
    if high < low {
        std::mem::swap(&mut high, &mut low);
    }
    let unpack = |v: u16| Vec4::new((v >> 11) as f32 * 255.0 / 31.0, (v >> 5 & 63) as f32 * 255.0 / 63.0, (v & 31) as f32 * 255.0 / 31.0, 0.0);
    let (c0, c1) = (unpack(high), unpack(low));
    let palette = [c0, c1, (c0 * 2.0 + c1) / 3.0, (c0 + c1 * 2.0) / 3.0];
    // Equal ends would switch to the mode with a transparent colour.
    let choices = if high == low { 1 } else { 4 };
    let bits = points.iter().enumerate().fold(0u32, |bits, (i, p)| bits | (nearest(*p, &palette[..choices]) as u32) << (i * 2));
    let mut out = [0; 8];
    out[..2].copy_from_slice(&high.to_le_bytes());
    out[2..4].copy_from_slice(&low.to_le_bytes());
    out[4..].copy_from_slice(&bits.to_le_bytes());
    out
}

fn bc4(values: &[u8; 16]) -> [u8; 8] {
    let (low, high) = values.iter().fold((255, 0), |(lo, hi), v| (*v.min(&lo), *v.max(&hi)));
    let mut out = [high, low, 0, 0, 0, 0, 0, 0];
    if high == low {
        return out;
    }
    let (a, b) = (f32::from(high), f32::from(low));
    let mut palette = [a, b, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    for (i, p) in palette.iter_mut().enumerate().skip(2) {
        *p = (a * (8 - i) as f32 + b * (i - 1) as f32) / 7.0;
    }
    let mut bits = 0u64;
    for (i, v) in values.iter().enumerate() {
        let distance = |k: usize| (palette[k] - f32::from(*v)).abs();
        let best = (0..8).min_by(|a, b| distance(*a).total_cmp(&distance(*b))).unwrap_or(0);
        bits |= (best as u64) << (i * 3);
    }
    out[2..].copy_from_slice(&bits.to_le_bytes()[..6]);
    out
}

/// Mode 6: one line through all four channels with 16 steps.
fn bc7(block: &[[u8; 4]; 16]) -> [u8; 16] {
    const WEIGHTS: [f32; 16] = [0., 4., 9., 13., 17., 21., 26., 30., 34., 38., 43., 47., 51., 55., 60., 64.];
    let points = block.map(|p| Vec4::from_array(p.map(f32::from)));
    let (a, b) = line(&points);
    // Seven bits for each channel and one shared lowest bit.
    let quantize = |c: Vec4| {
        let with = |p: u32| {
            let q = c.to_array().map(|v| (((v - p as f32) / 2.0).round().clamp(0.0, 127.0)) as u32);
            let back = Vec4::from_array(q.map(|v| (v << 1 | p) as f32));
            (q, p, back, (back - c).length_squared())
        };
        let (zero, one) = (with(0), with(1));
        if one.3 < zero.3 { one } else { zero }
    };
    let (mut e0, mut e1) = (quantize(a), quantize(b));
    let mut palette = WEIGHTS.map(|w| (e0.2 * (64.0 - w) + e1.2 * w) / 64.0);
    // The highest bit of the first index is not stored and has to be zero.
    if nearest(points[0], &palette) >= 8 {
        std::mem::swap(&mut e0, &mut e1);
        palette.reverse();
    }
    let mut bits = 1u128 << 6;
    let mut at = 7;
    let mut put = |value: u32, width: u32| {
        bits |= u128::from(value) << at;
        at += width;
    };
    for c in 0..4 {
        put(e0.0[c], 7);
        put(e1.0[c], 7);
    }
    put(e0.1, 1);
    put(e1.1, 1);
    for (i, p) in points.iter().enumerate() {
        let limit = if i == 0 { 8 } else { 16 };
        put(nearest(*p, &palette[..limit]) as u32, if i == 0 { 3 } else { 4 });
    }
    bits.to_le_bytes()
}

// ---------------------------------------------------------------- swatchbin

fn encoding(format: u32) -> Option<i32> {
    Some(match format {
        71 | 72 => 0,
        74 | 75 => 1,
        77 | 78 => 2,
        80 => 3,
        81 => 4,
        83 => 5,
        84 => 6,
        95 => 7,
        96 => 8,
        98 | 99 => 9,
        2 => 10,
        11 => 11,
        10 => 12,
        28 | 29 => 13,
        85 => 14,
        86 => 15,
        61 => 19,
        65 => 20,
        49 => 21,
        _ => return None,
    })
}

/// Header of a PC texture. Only the texture itself decides its content; the id finds it in the game.
fn header(t: &Texture, guid: Guid) -> Result<Vec<u8>> {
    let Some(encoding) = encoding(t.format) else { return err(format!("{} cannot be stored as swatchbin", t.format_name())) };
    let (slices, depth) = (t.layers.max(1), t.depth.max(1));
    if slices > 2048 {
        return err("Too many pictures for one texture");
    }
    let premultiplied = t.details.as_ref().is_some_and(|d| d.premultiplied);
    const SLICES: u32 = 0x38;
    let mips = SLICES + 8 + slices * 12;
    let mut out = Vec::new();
    let mut put = |v: u32| out.extend(v.to_le_bytes());
    put(SLICES);
    put(mips + 4);
    guid.0.as_chunks::<4>().0.iter().for_each(|b| put(u32::from_le_bytes(*b)));
    [t.width, t.height, depth].into_iter().for_each(&mut put);
    put(slices | t.mips << 16 | u32::from(t.cube) << 24 | u32::from(premultiplied) << 25);
    let srgb = matches!(t.format, 29 | 72 | 75 | 78 | 99);
    [0, 0, srgb.into(), 0, SLICES + 8, SLICES + 12].into_iter().for_each(&mut put);
    for s in 0..slices {
        [encoding as u32, mips + s * t.mips * 12, u32::MAX].into_iter().for_each(&mut put);
    }
    let mut offset = 0u32;
    for s in 0..slices {
        let (mut width, mut height) = (t.width, t.height);
        for m in 0..t.mips {
            let Some(size) = level_size(t.format, width, height) else { return err("Unknown texture size") };
            let size = size as u32 * (depth >> m).max(1);
            let next = mips + (s * t.mips + m) * 12 + 16;
            [size, offset, if m + 1 == t.mips { u32::MAX } else { next }].into_iter().for_each(&mut put);
            offset += size;
            (width, height) = ((width / 2).max(1), (height / 2).max(1));
        }
    }
    if offset as usize > t.data.len() {
        return err(format!("The texture data is too short: {} instead of {offset} bytes", t.data.len()));
    }
    Ok(out)
}

/// A new .swatchbin for PC. The same id lets it take the place of an existing texture.
pub fn swatchbin(t: &Texture, guid: Guid) -> Result<Vec<u8>> {
    let mut blob = OwnedBlob { tag: tag::TEXTURE_CONTENT, data: t.data.clone(), ..OwnedBlob::default() };
    blob.set_meta(tag::META_TEXTURE_HEADER, header(t, guid)?);
    OwnedBundle { version: (1, 1), blobs: vec![blob] }.write()
}

/// Puts a picture into a .swatchbin. Size, format, identifier and all other pictures stay as they are.
/// `picture` counts the sides of a cube, the pictures of a list or the slices of a volume.
pub fn replace_picture(file: &[u8], picture: u32, image: &Image) -> Result<Vec<u8>> {
    let mut bundle = OwnedBundle::parse(file)?;
    let mut old = Texture::parse(file)?;
    if (image.width, image.height) != (old.width, old.height) {
        return err(format!("The picture must have {} x {} pixels", old.width, old.height));
    }
    if old.depth > 1 && old.mips > 1 {
        return err("A slice of a volume with smaller copies cannot be replaced, because the copies mix several slices");
    }
    let Some(blob) = bundle.first_mut(tag::TEXTURE_CONTENT) else { return err("The file contains no texture") };
    let durango = match blob.version {
        (2, 0) => Some(xbox::header(&blob.meta(tag::META_TEXTURE_HEADER).ok_or_else(|| crate::Error("The texture has no header".into()))?.data)?),
        _ => None,
    };
    if durango.as_ref().is_some_and(|h| h.mips.max(1) != old.mips) {
        return err("The Xbox texture is shorter than its size says, so it cannot be replaced");
    }
    let new = encode(image, old.format, old.mips > 1)?;
    let start = old.place(picture)?.start;
    // The old texture may have fewer levels than the new picture.
    let length = if old.depth > 1 { new.data.len() } else { (0..old.mips.clamp(1, 16)).filter_map(|m| level_size(old.format, (old.width >> m).max(1), (old.height >> m).max(1))).sum() };
    match (old.data.get_mut(start..start + length), new.data.get(..length)) {
        (Some(place), Some(new)) => place.copy_from_slice(new),
        _ => return err("The texture is shorter than its size says, so it cannot be replaced"),
    }
    blob.data = match durango {
        Some(header) => xbox::from_rows(&header, old.format, &old.data, &blob.data)?,
        None => old.data,
    };
    bundle.write()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xbox_textures_take_a_new_picture() {
        let mut data = vec![7u8; 16];
        for v in [32u16, 32, 1, 32, 32, 1] {
            data.extend(v.to_le_bytes());
        }
        data.extend([6, 6, 0]);
        data.extend((14u32 | 9 << 5 | 1 << 20).to_le_bytes());
        let mut blob = OwnedBlob { tag: tag::TEXTURE_CONTENT, version: (2, 0), data: vec![0; 1 << 17], ..OwnedBlob::default() };
        blob.set_meta(tag::META_TEXTURE_HEADER, data);
        let old = OwnedBundle { version: (1, 1), blobs: vec![blob] }.write().unwrap();
        let new = replace_picture(&old, 0, &picture()).unwrap();
        let (a, b) = (Texture::parse(&old).unwrap(), Texture::parse(&new).unwrap());
        assert_eq!((b.width, b.mips, b.format, new.len()), (32, 6, 99, old.len()));
        assert_eq!(a.details, b.details);
        assert!(b.data == encode(&picture(), 99, true).unwrap().data);
        assert!(replace_picture(&old, 0, &half_size(&picture())).is_err());
    }

/// Cubes, lists and volumes keep their other pictures, on the PC, on the Xbox One and as DDS.
    #[test]
    fn each_picture_of_a_texture_can_be_replaced() {
        let colored = |v: u8| Image { width: 32, height: 32, rgba: [v, 255 - v, 40, 255].repeat(1024) };
        for (cube, layers, depth, mips) in [(true, 6u32, 1u32, true), (false, 5, 1, true), (false, 1, 12, false)] {
            let count = layers * depth;
            let one = encode(&colored(0), 28, mips).unwrap();
            let data = (0..count).flat_map(|i| encode(&colored(i as u8 * 20), 28, mips).unwrap().data).collect();
            let all = Texture { cube, layers, depth, data, ..one };
            let mut meta = vec![7u8; 16];
            [32u16, 32, count as u16, 32, 32, count as u16].iter().for_each(|v| meta.extend(v.to_le_bytes()));
            meta.extend([all.mips as u8, all.mips as u8, 0]);
            let layout = if depth > 1 { 20u32 } else { 14 };
            meta.extend((layout | 13 << 5 | u32::from(cube) << 25 | u32::from(depth > 1) << 26).to_le_bytes());
            let h = xbox::header(&meta).unwrap();
            let memory = xbox::from_rows(&h, 28, &all.data, &vec![0; h.memory(28).unwrap()]).unwrap();
            let mut blob = OwnedBlob { tag: tag::TEXTURE_CONTENT, version: (2, 0), data: memory, ..OwnedBlob::default() };
            blob.set_meta(tag::META_TEXTURE_HEADER, meta);
            let console = OwnedBundle { version: (1, 1), blobs: vec![blob] }.write().unwrap();
            for file in [swatchbin(&all, Guid::random()).unwrap(), console] {
                let changed = Texture::parse(&replace_picture(&file, 3, &colored(250)).unwrap()).unwrap();
                assert_eq!((changed.cube, changed.layers, changed.depth, changed.mips), (cube, layers, depth, all.mips));
                for t in [&changed, &Texture::parse(&changed.to_dds()).unwrap()] {
                    assert_eq!(t.pictures(), count);
                    let first: Vec<u8> = (0..count).map(|i| t.decode_picture(i).unwrap().rgba[0]).collect();
                    let expected: Vec<u8> = (0..count).map(|i| if i == 3 { 250 } else { i as u8 * 20 }).collect();
                    assert_eq!(first, expected);
                    assert!(t.decode_picture(count).is_err());
                }
                assert!(replace_picture(&file, count, &colored(1)).is_err());
            }
        }
    }

        fn picture() -> Image {
        let mut rgba = Vec::new();
        for y in 0..32u32 {
            for x in 0..32u32 {
                rgba.extend([(x * 8) as u8, (y * 8) as u8, 128, (255 - x * 4) as u8]);
            }
        }
        Image { width: 32, height: 32, rgba }
    }

    #[test]
    fn every_format_shows_the_picture_again() {
        let image = picture();
        for (format, channels, limit) in [(98, 4, 3.0), (71, 3, 6.0), (77, 4, 6.0), (83, 2, 2.0), (80, 1, 2.0), (28, 4, 0.1)] {
            let texture = encode(&image, format, true).unwrap();
            assert_eq!(texture.mips, 6);
            let again = Texture::parse(&swatchbin(&texture, Guid::random()).unwrap()).unwrap();
            assert_eq!((again.width, again.mips, again.format, &again.data), (32, 6, format, &texture.data));
            let back = again.decode().unwrap();
            let pairs = image.rgba.as_chunks::<4>().0.iter().zip(back.rgba.as_chunks::<4>().0);
            let sum: f32 = pairs.flat_map(|(a, b)| (0..channels).map(|c| (f32::from(a[c]) - f32::from(b[c])).abs())).sum();
            let mean = sum / (1024 * channels) as f32;
            assert!(mean < limit, "format {format}: {mean}");
        }
    }

    #[test]
    fn odd_sizes_and_plain_colours() {
        let image = Image { width: 5, height: 3, rgba: [200, 10, 60, 255].repeat(15) };
        for (format, ..) in FORMATS {
            let back = encode(&image, format, true).unwrap().decode().unwrap();
            assert_eq!((back.width, back.height), (5, 3));
            assert!((i32::from(back.rgba[0]) - 200).abs() <= 4, "{format}: {:?}", &back.rgba[..4]);
        }
    }
}
