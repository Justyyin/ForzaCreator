//! The "Grub" bundle: container of modelbin, materialbin, swatchbin and others.

use crate::{Result, err, reader::Reader};

pub const BUNDLE_TAG: u32 = 0x4772_7562;

pub mod tag {
    pub const MANUFACTURER_COLORS: u32 = 0x4D4E_434C;
    pub const TEXTURE_CONTENT: u32 = 0x5458_4342;
    pub const SKELETON: u32 = 0x536B_656C;
    pub const MESH: u32 = 0x4D65_7368;
    pub const INDEX_BUFFER: u32 = 0x496E_6442;
    pub const VERTEX_LAYOUT: u32 = 0x564C_6179;
    pub const INSTANCED_VERTEX_LAYOUT: u32 = 0x494C_6179;
    pub const VERTEX_BUFFER: u32 = 0x5665_7242;
    pub const MATERIAL_INSTANCE: u32 = 0x4D61_7449;
    pub const MATERIAL_RESOURCE: u32 = 0x4D41_5449;
    pub const MATERIAL_SHADER: u32 = 0x4D41_544C;
    pub const LIGHT_SCENARIO: u32 = 0x4C53_4345;
    pub const META_SHADER_INPUTS: u32 = 0x5644_434C;
    pub const MATERIAL_PARAMETERS: u32 = 0x4D54_5052;
    pub const DEFAULT_PARAMETERS: u32 = 0x4446_5052;

    pub const MORPH: u32 = 0x4D72_7068;
    pub const MORPH_BUFFER: u32 = 0x4D42_7566;
    pub const SKIN: u32 = 0x536B_696E;
    pub const MODEL: u32 = 0x4D6F_646C;
    pub const META_BOX: u32 = 0x4242_6F78;
    pub const META_ATLAS: u32 = 0x4154_5354;

    pub const META_NAME: u32 = 0x4E61_6D65;
    pub const META_ID: u32 = 0x4964_2020;
    pub const META_TEXTURE_HEADER: u32 = 0x5458_4348;
}

const BLOB_INFO_SIZE: usize = 0x18;
const METADATA_INFO_SIZE: usize = 0x08;

#[derive(Debug, Clone)]
pub struct Metadata<'a> {
    pub tag: u32,
    pub version: u8,
    pub data: &'a [u8],
}

#[derive(Debug, Clone)]
pub struct Blob<'a> {
    pub tag: u32,
    pub version: (u8, u8),
    pub metadata: Vec<Metadata<'a>>,
    pub data: &'a [u8],
}

#[derive(Debug, Clone)]
pub struct Bundle<'a> {
    pub version: (u8, u8),
    pub blobs: Vec<Blob<'a>>,
    /// Blobs that could not be read. The rest of the bundle stays usable.
    pub warnings: Vec<String>,
}

/// A bundle that can be changed and written.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OwnedBundle {
    pub version: (u8, u8),
    pub blobs: Vec<OwnedBlob>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct OwnedBlob {
    pub tag: u32,
    pub version: (u8, u8),
    pub metadata: Vec<OwnedMetadata>,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct OwnedMetadata {
    pub tag: u32,
    pub version: u8,
    pub data: Vec<u8>,
}

impl OwnedBlob {
    pub fn meta(&self, tag: u32) -> Option<&OwnedMetadata> {
        self.metadata.iter().find(|m| m.tag == tag)
    }
    pub fn at_least(&self, major: u8, minor: u8) -> bool {
        self.version >= (major, minor)
    }
    /// Replaces a metadata entry or adds it at the end.
    pub fn set_meta(&mut self, tag: u32, data: Vec<u8>) {
        match self.metadata.iter_mut().find(|m| m.tag == tag) {
            Some(meta) => meta.data = data,
            None => self.metadata.push(OwnedMetadata { tag, version: 0, data }),
        }
    }
    pub fn name(&self) -> Option<String> {
        self.meta(tag::META_NAME).map(|m| String::from_utf8_lossy(&m.data).trim_end_matches('\0').to_owned())
    }
    /// The name is stored without a terminator.
    pub fn set_name(&mut self, name: &str) {
        self.set_meta(tag::META_NAME, name.as_bytes().to_vec());
    }
    pub fn id(&self) -> Option<u32> {
        Some(u32::from_le_bytes(self.meta(tag::META_ID)?.data.get(..4)?.try_into().ok()?))
    }
    pub fn view(&self) -> Blob<'_> {
        let metadata = self.metadata.iter().map(|m| Metadata { tag: m.tag, version: m.version, data: &m.data }).collect();
        Blob { tag: self.tag, version: self.version, metadata, data: &self.data }
    }
}

impl OwnedBundle {
    /// Fails if a part cannot be read, because writing would lose it.
    pub fn parse(file: &[u8]) -> Result<Self> {
        let bundle = Bundle::parse(file)?;
        if let Some(warning) = bundle.warnings.first() {
            return err(format!("This file is damaged and cannot be changed safely. {warning}"));
        }
        let blobs = bundle.blobs.iter().map(Blob::to_owned).collect();
        Ok(Self { version: bundle.version, blobs })
    }
    pub fn view(&self) -> Bundle<'_> {
        Bundle { version: self.version, blobs: self.blobs.iter().map(OwnedBlob::view).collect(), warnings: Vec::new() }
    }
    pub fn first(&self, tag: u32) -> Option<&OwnedBlob> {
        self.blobs.iter().find(|b| b.tag == tag)
    }
    pub fn first_mut(&mut self, tag: u32) -> Option<&mut OwnedBlob> {
        self.blobs.iter_mut().find(|b| b.tag == tag)
    }

    pub fn write(&self) -> Result<Vec<u8>> {
        let mut out = Vec::new();
        out.extend(BUNDLE_TAG.to_le_bytes());
        out.extend([self.version.0, self.version.1]);
        let count = self.blobs.len();
        if self.version >= (1, 1) {
            out.extend([0; 10]);
            out.extend((count as u32).to_le_bytes());
        } else {
            out.extend((count as u16).to_le_bytes());
            out.extend([0; 8]);
        }
        let sizes = 8; // place of the header size and the total size in both layouts
        let headers = out.len();
        out.resize(headers + count * BLOB_INFO_SIZE, 0);
        for (i, blob) in self.blobs.iter().enumerate() {
            let start = out.len();
            let header = headers + i * BLOB_INFO_SIZE;
            out[header..header + 4].copy_from_slice(&blob.tag.to_le_bytes());
            out[header + 4..header + 6].copy_from_slice(&[blob.version.0, blob.version.1]);
            out[header + 6..header + 8].copy_from_slice(&(blob.metadata.len() as u16).to_le_bytes());
            out[header + 8..header + 12].copy_from_slice(&(start as u32).to_le_bytes());
            out.resize(start + blob.metadata.len() * METADATA_INFO_SIZE, 0);
            for (j, meta) in blob.metadata.iter().enumerate() {
                let info = start + j * METADATA_INFO_SIZE;
                let offset = out.len() - info;
                if meta.data.len() > 0xFFF || offset > 0xFFFF {
                    return err(format!("The entry {:08X} is too long for this file format", meta.tag));
                }
                let flags = (meta.data.len() as u16) << 4 | u16::from(meta.version & 0xF);
                out[info..info + 4].copy_from_slice(&meta.tag.to_le_bytes());
                out[info + 4..info + 6].copy_from_slice(&flags.to_le_bytes());
                out[info + 6..info + 8].copy_from_slice(&(offset as u16).to_le_bytes());
                out.extend(&meta.data);
            }
        }
        align(&mut out);
        let header_size = out.len() as u32;
        for (i, blob) in self.blobs.iter().enumerate() {
            let header = headers + i * BLOB_INFO_SIZE;
            let offset = out.len() as u32;
            let size = (blob.data.len() as u32).to_le_bytes();
            out[header + 12..header + 16].copy_from_slice(&offset.to_le_bytes());
            out[header + 16..header + 20].copy_from_slice(&size);
            out[header + 20..header + 24].copy_from_slice(&size);
            out.extend(&blob.data);
            // The game's own files end right after the picture; everything else is filled up.
            if blob.tag != tag::TEXTURE_CONTENT || i + 1 < count {
                align(&mut out);
            }
        }
        let Ok(total) = u32::try_from(out.len()) else { return err("The file would be larger than 4 GB") };
        out[sizes..sizes + 4].copy_from_slice(&header_size.to_le_bytes());
        out[sizes + 4..sizes + 8].copy_from_slice(&total.to_le_bytes());
        Ok(out)
    }
}

fn align(out: &mut Vec<u8>) {
    out.resize(out.len().next_multiple_of(4), 0);
}

impl<'a> Blob<'a> {
    pub fn to_owned(&self) -> OwnedBlob {
        let metadata = self.metadata.iter().map(|m| OwnedMetadata { tag: m.tag, version: m.version, data: m.data.to_vec() });
        OwnedBlob { tag: self.tag, version: self.version, metadata: metadata.collect(), data: self.data.to_vec() }
    }
    pub fn at_least(&self, major: u8, minor: u8) -> bool {
        self.version >= (major, minor)
    }
    pub fn meta(&self, tag: u32) -> Option<&Metadata<'a>> {
        self.metadata.iter().find(|m| m.tag == tag)
    }
    pub fn id(&self) -> Option<u32> {
        let data = self.meta(tag::META_ID)?.data;
        Some(u32::from_le_bytes(data.get(..4)?.try_into().ok()?))
    }
    pub fn name(&self) -> Option<String> {
        let data = self.meta(tag::META_NAME)?.data;
        Some(String::from_utf8_lossy(data).trim_end_matches('\0').to_owned())
    }

    fn read(file: &'a [u8], header: usize) -> Result<Self> {
        let mut r = Reader::at(file, header);
        let tag = r.u32()?;
        let version = (r.u8()?, r.u8()?);
        let metadata_count = r.u16()? as usize;
        let metadata_offset = r.u32()? as usize;
        let data_offset = r.u32()? as usize;
        let compressed = r.u32()? as usize;
        let uncompressed = r.u32()? as usize;

        let mut metadata = Vec::with_capacity(metadata_count);
        for i in 0..metadata_count {
            let start = metadata_offset + i * METADATA_INFO_SIZE;
            let mut r = Reader::at(file, start);
            let tag = r.u32()?;
            let flags = r.u16()?;
            let offset = r.u16()? as usize;
            let data = Reader::at(file, start + offset).bytes((flags >> 4) as usize)?;
            metadata.push(Metadata { tag, version: (flags & 0xF) as u8, data });
        }

        let size = if uncompressed > 0 { uncompressed } else { compressed };
        let data = Reader::at(file, data_offset).bytes(size)?;
        Ok(Self { tag, version, metadata, data })
    }
}

impl<'a> Bundle<'a> {
    pub fn is_bundle(data: &[u8]) -> bool {
        data.starts_with(&BUNDLE_TAG.to_le_bytes())
    }

    pub fn parse(file: &'a [u8]) -> Result<Self> {
        let mut r = Reader::new(file);
        let magic = r.u32()?;
        if magic != BUNDLE_TAG {
            return err(format!("Not a ForzaTech bundle (tag {magic:08X})"));
        }
        let version = (r.u8()?, r.u8()?);
        let count = if version >= (1, 1) {
            r.skip(2 + 4 + 4)?; // padding, header size, total size
            r.u32()? as usize
        } else {
            let count = r.u16()? as usize;
            r.skip(8)?;
            count
        };
        let headers = r.pos();
        if count.saturating_mul(BLOB_INFO_SIZE) > file.len() - headers {
            return err(format!("Damaged bundle: {count} blobs do not fit into the file"));
        }

        let mut blobs = Vec::with_capacity(count);
        let mut warnings = Vec::new();
        for i in 0..count {
            match Blob::read(file, headers + i * BLOB_INFO_SIZE) {
                Ok(blob) => blobs.push(blob),
                Err(e) => warnings.push(format!("Blob {i} skipped: {e}")),
            }
        }
        Ok(Self { version, blobs, warnings })
    }

    pub fn all(&self, tag: u32) -> impl Iterator<Item = &Blob<'a>> {
        self.blobs.iter().filter(move |b| b.tag == tag)
    }
}
