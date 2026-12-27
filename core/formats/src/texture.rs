//! Textures: swatchbin and DDS to RGBA, plus DDS and PNG output.

use crate::{
    Error, Result,
    bundle::{Bundle, tag},
    err,
    model::half,
    reader::Reader,
    xbox,
};

const MAX_SIDE: u32 = 16_384;

#[derive(Debug, Clone)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub mips: u32,
    pub cube: bool,
    /// Pictures of a list, six for a cube
    pub layers: u32,
    /// Slices of a volume
    pub depth: u32,
    /// DXGI_FORMAT number.
    pub format: u32,
    /// Only for swatchbins.
    pub details: Option<Details>,
    pub data: Vec<u8>,
}

/// Header values of a swatchbin that have no influence on the picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Details {
    pub depth: u32,
    pub premultiplied: bool,
    pub encoding: &'static str,
    pub transcoding: &'static str,
    pub color_profile: &'static str,
    pub guid: String,
    pub bundle_version: (u8, u8),
    pub blob_version: (u8, u8),
}

const ENCODINGS: [&str; 23] = [
    "Bc1", "Bc2", "Bc3", "UnsignedBc4", "SignedBc4", "UnsignedBc5", "SignedBc5", "UnsignedBc6H", "SignedBc6H", "Bc7",
    "R32G32B32A32Float", "R16G16B16A16", "R16G16B16A16Float", "R8G8B8A8", "B5G6R5", "B5G5R5A1", "Dct", "IntegerDct",
    "Procedural", "R8", "A8", "R8G8", "Bc7_HighQuality",
];
const COLOR_PROFILES: [&str; 4] = ["Rec709Linear", "Rec709SRgb", "Rec709Gamma2", "XvYccLinear"];

fn name_of(names: &[&'static str], index: i32) -> &'static str {
    usize::try_from(index).ok().and_then(|i| names.get(i)).copied().unwrap_or("Unknown")
}

/// A GUID as .NET writes it: the first three groups are little-endian.
fn guid_text(b: &[u8]) -> String {
    let order = [3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15];
    let mut text = String::new();
    for (n, i) in order.into_iter().enumerate() {
        if matches!(n, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        text.push_str(&format!("{:02x}", b[i]));
    }
    text
}

/// The largest mip level as RGBA, 8 bits per channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Texture {
    /// Opens a swatchbin or DDS file.
    pub fn parse(file: &[u8]) -> Result<Self> {
        let texture = if file.starts_with(b"DDS ") { parse_dds(file)? } else { parse_swatchbin(file)? };
        if texture.width == 0 || texture.height == 0 || texture.width > MAX_SIDE || texture.height > MAX_SIDE {
            return err(format!("Invalid texture size {} x {}", texture.width, texture.height));
        }
        Ok(texture)
    }

    pub fn format_name(&self) -> &'static str {
        format_name(self.format)
    }

    pub fn decode(&self) -> Result<Image> {
        self.decode_picture(0)
    }

    /// Side of a cube, picture of a list or slice of a volume
    pub fn pictures(&self) -> u32 {
        self.layers.max(1).saturating_mul(self.depth.max(1))
    }

    /// Where the largest level of a picture lies in `data`
    pub(crate) fn place(&self, picture: u32) -> Result<std::ops::Range<usize>> {
        let unknown = || Error(format!("Texture format {} is not supported", self.format_name()));
        let size = level_size(self.format, self.width, self.height).ok_or_else(unknown)?;
        // A volume holds all slices of a level together, a list all levels of a picture.
        let step = if self.depth > 1 {
            size
        } else {
            (0..self.mips.clamp(1, 16)).filter_map(|m| level_size(self.format, (self.width >> m).max(1), (self.height >> m).max(1))).sum()
        };
        let start = step.saturating_mul(picture as usize);
        if picture >= self.pictures() || start.saturating_add(size) > self.data.len() {
            return err(format!("Texture data too short: {} of {} bytes", self.data.len(), start.saturating_add(size)));
        }
        Ok(start..start + size)
    }

    pub fn decode_picture(&self, picture: u32) -> Result<Image> {
        let (w, h) = (self.width as usize, self.height as usize);
        let data = &self.data[self.place(picture)?];
        Ok(Image { width: self.width, height: self.height, rgba: decode(self.format, data, w, h)? })
    }

    /// The texture unchanged, with all mip levels, as a DDS file.
    pub fn to_dds(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(148 + self.data.len());
        let linear = level_size(self.format, self.width, self.height).unwrap_or(0) as u32;
        let caps = if self.mips > 1 { 0x40_1008 } else { 0x1000 };
        out.extend(b"DDS ");
        let mut put = |values: &[u32]| values.iter().for_each(|v| out.extend(v.to_le_bytes()));
        let (volume, layers) = (self.depth > 1, self.layers.max(1));
        let flags = if volume { 0x008A_1007 } else { 0x000A_1007 };
        put(&[124, flags, self.height, self.width, linear, self.depth.max(1), self.mips.max(1)]);
        put(&[0; 11]);
        put(&[32, 0x4, u32::from_le_bytes(*b"DX10"), 0, 0, 0, 0, 0]);
        let caps = if volume || layers > 1 { caps | 8 } else { caps };
        put(&[caps, if self.cube { 0xFE00 } else if volume { 0x20_0000 } else { 0 }, 0, 0, 0]);
        put(&[self.format, if volume { 4 } else { 3 }, if self.cube { 4 } else { 0 }, if self.cube { (layers / 6).max(1) } else { layers }, 0]);
        out.extend(&self.data);
        out
    }
}

impl Image {
    pub fn to_png(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let png = |e: png::EncodingError| Error(format!("PNG: {e}"));
        let mut writer = encoder.write_header().map_err(png)?;
        writer.write_image_data(&self.rgba).map_err(png)?;
        writer.finish().map_err(png)?;
        Ok(out)
    }
}

fn parse_swatchbin(file: &[u8]) -> Result<Texture> {
    let bundle = Bundle::parse(file)?;
    let Some(blob) = bundle.all(tag::TEXTURE_CONTENT).next() else {
        return err("The file contains no texture");
    };
    let Some(header) = blob.meta(tag::META_TEXTURE_HEADER) else {
        return err("The texture has no header");
    };
    if blob.version == (2, 0) {
        let h = xbox::header(header.data)?;
        let format = format_of(h.encoding, h.transcoding, h.profile != 0)?;
        let details = details_of(&bundle, blob.version, h.depth, h.premultiplied, h.encoding, h.transcoding, h.profile, guid_text(&h.guid));
        let (layers, depth) = if h.volume { (1, h.slices() as u32) } else { (h.slices() as u32, 1) };
        let (data, mips) = xbox::to_rows(&h, format, blob.data)?;
        return Ok(Texture { width: h.width, height: h.height, mips, cube: h.cube, layers, depth, format, details: Some(details), data });
    }

    let mut r = Reader::new(header.data);
    r.skip(8)?; // fixups
    let guid = guid_text(r.bytes(16)?);
    let width = r.u32()?;
    let height = r.u32()?;
    let depth = r.u32()?;
    let slices = r.u16()? & 0x3FFF;
    let mips = r.u8()? as u32;
    let flags = r.u8()?;
    let cube = flags & 1 != 0;
    let transcoding = r.i32()?;
    r.skip(4)?; // encoded color profile
    let profile = r.i32()?;
    let srgb = profile == 1;
    r.skip(4)?; // domain
    let slice_offset = r.u32()? as usize;
    let encoding = if slices > 0 && slice_offset != 0 { Reader::at(header.data, slice_offset).i32()? } else { 0 };

    let format = format_of(encoding, transcoding, srgb)?;
    let details = details_of(&bundle, blob.version, depth, flags & 2 != 0, encoding, transcoding, profile, guid);
    let layers = u32::from(slices).max(1);
    Ok(Texture { width, height, mips, cube, layers, depth: depth.max(1), format, details: Some(details), data: blob.data.to_vec() })
}

fn format_of(encoding: i32, transcoding: i32, srgb: bool) -> Result<u32> {
    let kind = if transcoding <= 1 { encoding } else { transcoding - 2 };
    Ok(match (kind, srgb) {
        (0, false) => 71,
        (0, true) => 72,
        (1, false) => 74,
        (1, true) => 75,
        (2, false) => 77,
        (2, true) => 78,
        (3, _) => 80,
        (4, _) => 81,
        (5, _) => 83,
        (6, _) => 84,
        (7, _) => 95,
        (8, _) => 96,
        (9 | 22, false) => 98,
        (9 | 22, true) => 99,
        (10, _) => 2,
        (11, _) => 11,
        (12, _) => 10,
        (13, false) => 28,
        (13, true) => 29,
        (14, _) => 85,
        (15, _) => 86,
        (19, _) => 61,
        (20, _) => 65,
        (21, _) => 49,
        _ => return err(format!("Unknown texture encoding {kind}")),
    })
}

#[expect(clippy::too_many_arguments)]
fn details_of(
    bundle: &Bundle,
    blob_version: (u8, u8),
    depth: u32,
    premultiplied: bool,
    encoding: i32,
    transcoding: i32,
    profile: i32,
    guid: String,
) -> Details {
    Details {
        depth,
        premultiplied,
        encoding: name_of(&ENCODINGS, encoding),
        transcoding: match transcoding {
            0 => "None",
            1 => "BcBlockRle",
            t => name_of(&ENCODINGS[..10], t.saturating_sub(2)),
        },
        color_profile: name_of(&COLOR_PROFILES, profile),
        guid,
        bundle_version: bundle.version,
        blob_version,
    }
}

fn parse_dds(file: &[u8]) -> Result<Texture> {
    let mut r = Reader::at(file, 12);
    let height = r.u32()?;
    let width = r.u32()?;
    r.skip(4)?;
    let mut depth = r.u32()?.max(1);
    let mips = r.u32()?;
    r.skip(44 + 4)?;
    let flags = r.u32()?;
    let four_cc = r.bytes(4)?;
    let bits = r.u32()?;
    let red_mask = r.u32()?;
    r.skip(12 + 4)?;
    let caps2 = r.u32()?;
    r.skip(12)?;
    let cube = caps2 & 0x200 != 0;
    let mut layers = if cube { 6 } else { 1 };
    if caps2 & 0x20_0000 == 0 {
        depth = 1;
    }
    let format = if flags & 4 != 0 {
        match four_cc {
            b"DXT1" => 71,
            b"DXT2" | b"DXT3" => 74,
            b"DXT4" | b"DXT5" => 77,
            b"ATI1" | b"BC4U" => 80,
            b"BC4S" => 81,
            b"ATI2" | b"BC5U" => 83,
            b"BC5S" => 84,
            b"DX10" => {
                let format = r.u32()?;
                r.skip(8)?;
                layers *= r.u32()?.clamp(1, 2048);
                r.skip(4)?;
                format
            }
            other => return err(format!("Unknown DDS format \"{}\"", String::from_utf8_lossy(other))),
        }
    } else {
        match (bits, red_mask) {
            (32, 0xFF) => 28,
            (32, 0xFF_0000) => 87,
            (8, _) => 61,
            _ => return err(format!("Unknown DDS format with {bits} bits per pixel")),
        }
    };
    let data = file[r.pos()..].to_vec();
    Ok(Texture { width, height, mips, cube, layers, depth, format, details: None, data })
}

fn format_name(format: u32) -> &'static str {
    match format {
        2 => "RGBA32F",
        10 => "RGBA16F",
        11 => "RGBA16",
        28 => "RGBA8",
        29 => "RGBA8 sRGB",
        49 => "RG8",
        61 => "R8",
        65 => "A8",
        71 => "BC1",
        72 => "BC1 sRGB",
        74 => "BC2",
        75 => "BC2 sRGB",
        77 => "BC3",
        78 => "BC3 sRGB",
        80 => "BC4",
        81 => "BC4 signed",
        83 => "BC5",
        84 => "BC5 signed",
        85 => "B5G6R5",
        86 => "B5G5R5A1",
        87 => "BGRA8",
        91 => "BGRA8 sRGB",
        95 => "BC6H",
        96 => "BC6H signed",
        98 => "BC7",
        99 => "BC7 sRGB",
        _ => "unknown",
    }
}

/// Bytes of the largest mip level.
pub(crate) fn level_size(format: u32, width: u32, height: u32) -> Option<usize> {
    let (w, h) = (width as usize, height as usize);
    let blocks = w.div_ceil(4) * h.div_ceil(4);
    Some(match format {
        71 | 72 | 80 | 81 => blocks * 8,
        74 | 75 | 77 | 78 | 83 | 84 | 95 | 96 | 98 | 99 => blocks * 16,
        2 => w * h * 16,
        10 | 11 => w * h * 8,
        28 | 29 | 87 | 91 => w * h * 4,
        49 | 85 | 86 => w * h * 2,
        61 | 65 => w * h,
        _ => return None,
    })
}

type BlockDecoder = fn(&[u8], usize, usize, &mut [u32]) -> std::result::Result<(), &'static str>;

pub(crate) fn decode(format: u32, data: &[u8], w: usize, h: usize) -> Result<Vec<u8>> {
    use texture2ddecoder as bc;
    let blocks = |f: BlockDecoder| {
        let mut pixels = vec![0u32; w * h];
        f(data, w, h, &mut pixels).map_err(|e| Error(format!("Texture: {e}")))?;
        // The decoder returns BGRA.
        Ok::<_, Error>(pixels
            .iter()
            .flat_map(|p| {
                let [b, g, r, a] = p.to_le_bytes();
                [r, g, b, a]
            })
            .collect::<Vec<u8>>())
    };
    let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[i * 2], b[i * 2 + 1]]);
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    let each = |size: usize, f: &dyn Fn(&[u8]) -> [u8; 4]| data.chunks_exact(size).flat_map(f).collect::<Vec<u8>>();
    let expand = |v: u16, shift: u32, bits: u32| {
        let max = (1u32 << bits) - 1;
        (((v as u32 >> shift) & max) * 255 / max) as u8
    };
    Ok(match format {
        71 | 72 => blocks(bc::decode_bc1a)?,
        74 | 75 => blocks(bc::decode_bc2)?,
        77 | 78 => blocks(bc::decode_bc3)?,
        95 => blocks(bc::decode_bc6_unsigned)?,
        96 => blocks(bc::decode_bc6_signed)?,
        98 | 99 => blocks(bc::decode_bc7)?,
        80 | 81 => decode_channels(data, w, h, 1, format == 81),
        83 | 84 => decode_channels(data, w, h, 2, format == 84),
        28 | 29 => data.to_vec(),
        87 | 91 => each(4, &|b| [b[2], b[1], b[0], b[3]]),
        61 => each(1, &|b| [b[0], b[0], b[0], 255]),
        65 => each(1, &|b| [255, 255, 255, b[0]]),
        49 => each(2, &|b| [b[0], b[1], 0, 255]),
        85 => each(2, &|b| {
            let v = u16_at(b, 0);
            [expand(v, 11, 5), expand(v, 5, 6), expand(v, 0, 5), 255]
        }),
        86 => each(2, &|b| {
            let v = u16_at(b, 0);
            [expand(v, 10, 5), expand(v, 5, 5), expand(v, 0, 5), expand(v, 15, 1)]
        }),
        11 => each(8, &|b| [0, 1, 2, 3].map(|i| b[i * 2 + 1])),
        10 => each(8, &|b| [0, 1, 2, 3].map(|i| byte(half(u16_at(b, i))))),
        2 => each(16, &|b| [0, 4, 8, 12].map(|i| byte(f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])))),
        _ => return err(format!("Texture format {format} is not supported")),
    })
}

/// BC4 (one channel, shown as grey) and BC5 (red and green), unsigned and signed.
fn decode_channels(data: &[u8], w: usize, h: usize, channels: usize, signed: bool) -> Vec<u8> {
    let mut out = vec![0; w * h * 4];
    out.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
    let per_row = w.div_ceil(4);
    for (index, block) in data.as_chunks::<8>().0.iter().enumerate() {
        let channel = index % channels;
        let cell = index / channels;
        let (bx, by) = (cell % per_row * 4, cell / per_row * 4);
        let palette = ramp(block[0], block[1], signed);
        let bits = block[2..8].iter().rev().fold(0u64, |acc, &b| acc << 8 | b as u64);
        for i in 0..16 {
            let (x, y) = (bx + i % 4, by + i / 4);
            if x < w && y < h {
                let value = palette[(bits >> (i * 3) & 7) as usize];
                let pixel = &mut out[(y * w + x) * 4..][..4];
                if channels == 1 {
                    pixel[..3].fill(value);
                } else {
                    pixel[channel] = value;
                }
            }
        }
    }
    out
}

fn ramp(a: u8, b: u8, signed: bool) -> [u8; 8] {
    let (a, b, lo, hi) = if signed {
        ((a as i8).max(-127) as f32, (b as i8).max(-127) as f32, -127.0, 127.0)
    } else {
        (a as f32, b as f32, 0.0, 255.0)
    };
    let mix = |i: usize, n: usize| (a * (n - i) as f32 + b * i as f32) / n as f32;
    let values: [f32; 8] = if a > b {
        [a, b, mix(1, 7), mix(2, 7), mix(3, 7), mix(4, 7), mix(5, 7), mix(6, 7)]
    } else {
        [a, b, mix(1, 5), mix(2, 5), mix(3, 5), mix(4, 5), lo, hi]
    };
    values.map(|v| ((v - lo) / (hi - lo) * 255.0 + 0.5) as u8)
}
