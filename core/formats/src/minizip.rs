//! Playground MiniZip (.minizip, "PGZP"): the chunk archives of the open world.

use crate::{Error, Result, err, reader::Reader};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::Mutex,
};

const MAGIC: u32 = 0x505A_4750;
/// Resource types of the chunk map with the file extension of each.
const TYPES: [&str; 29] = [
    "Procedural", "PhysicsTemplate", "MemoryPlaceholder", "AIOpenWorldBlock", "ModelBin", "Texture", "Unknown",
    "ModelGr2", "TriggerZone", "AudioSoundscape", "AudioSoundBank", "LightBlock", "PVSZone", "AmbientOcclusion",
    "WaterDepth", "HavokNavMesh", "VoxelGIPack", "MegaTextureChunk", "MegaTextureSource", "ProceduralMap", "FilePack",
    "Unknown", "IndirectLight", "Unknown", "MegaTextureSourceHQ", "EntityStreamingCell", "VolumetricFog",
    "VolumetricFogTexture", "Unk28",
];

#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub kind: &'static str,
    pub method: u16,
    pub size: u32,
    pub compressed: u32,
    offset: u64,
}

pub struct MiniZip {
    file: Mutex<File>,
    pub version: u32,
    pub entries: Vec<Entry>,
}

impl MiniZip {
    pub fn is_minizip(path: &Path) -> bool {
        let mut magic = [0; 4];
        File::open(path).and_then(|mut f| f.read_exact(&mut magic)).is_ok() && magic == MAGIC.to_le_bytes()
    }

    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        let mut header = [0; 32];
        file.read_exact(&mut header)?;
        let mut r = Reader::new(&header);
        if r.u32()? != MAGIC {
            return err("Not a minizip file");
        }
        let version = r.u32()?;
        let folder_offset = r.u32()? as u64;
        let count = r.u32()? as u64;
        let folders = r.u32()? as u64;
        let per_chunk = r.u32()? as u64;
        let chunks = r.u32()? as u64;
        if per_chunk == 0 || chunks == 0 || per_chunk * chunks < count {
            return err("Invalid MiniZip chunk layout");
        }
        // Folder indices, padded to 8 bytes; only the lowest byte of the count decides, as in the game.
        let padding = if (4 * (folders & 0xFF) + 4) % 8 != 0 { 8 } else { 4 };
        let start = folder_offset + 4 * folders + padding;
        let size = count * 12 + chunks * 8 + 12;
        if start + size > len {
            return err("MiniZip directory lies outside the file");
        }
        file.seek(SeekFrom::Start(start))?;
        let mut directory = vec![0; size as usize];
        file.read_exact(&mut directory)?;

        let mut r = Reader::new(&directory);
        let read = |r: &mut Reader, base: u64| -> Result<(u64, u32, u16, u64)> {
            let offset = base.checked_add(r.u32()? as u64).ok_or(Error("Invalid MiniZip offset".into()))?;
            let size = r.u32()?;
            let flags = r.u16()?;
            r.skip(2)?; // folder
            let (method, padding) = if version >= 101 { (flags & 0xFFF, flags >> 12) } else { (flags & 0x3FFF, flags >> 14) };
            Ok((offset, size, method, padding as u64))
        };
        let mut raw = Vec::with_capacity(count as usize + 1);
        let mut left = count;
        let mut base = 0;
        for _ in 0..chunks {
            base = r.u32()? as u64 | (r.u32()? as u64) << 32;
            for _ in 0..per_chunk.min(left) {
                raw.push(read(&mut r, base)?);
            }
            left -= per_chunk.min(left);
        }
        raw.push(read(&mut r, base)?); // marks the end of the last file

        let (types, names) = companions(path);
        let mut entries = Vec::with_capacity(count as usize);
        for (i, pair) in raw.windows(2).enumerate() {
            let [(offset, size, method, padding), (next, ..)] = [pair[0], pair[1]];
            let compressed = if method == 0 {
                size
            } else {
                let span = next.checked_sub(offset).and_then(|s| s.checked_sub(padding));
                span.and_then(|s| u32::try_from(s).ok())
                    .ok_or_else(|| Error(format!("Invalid MiniZip compressed span for entry {i}")))?
            };
            let kind = types.get(i).and_then(|&t| TYPES.get(t as usize)).copied().unwrap_or("Unknown");
            let name = names.get(i).cloned().unwrap_or_else(|| format!("{i}.{}", extension(types.get(i).copied().unwrap_or(6))));
            entries.push(Entry { name: name.replace('\\', "/"), kind, method, size, compressed, offset });
        }
        Ok(Self { file: Mutex::new(file), version, entries })
    }

    pub fn extract(&self, index: usize) -> Result<Vec<u8>> {
        let entry = self.entries.get(index).ok_or(Error("Entry not found".into()))?;
        let mut file = self.file.lock().map_err(|_| Error("Archive is locked".into()))?;
        file.seek(SeekFrom::Start(entry.offset))?;
        let input = Read::by_ref(&mut *file).take(entry.compressed as u64);
        let mut out = Vec::new();
        let limit = entry.size as u64 + 1;
        match entry.method {
            0 => input.take(limit).read_to_end(&mut out)?,
            8 => {
                // Version 101 leaves out the zlib header.
                let mut inflate: Box<dyn Read> = if self.version == 101 {
                    Box::new(flate2::read::DeflateDecoder::new(input))
                } else {
                    Box::new(flate2::read::ZlibDecoder::new(input))
                };
                let read = Read::by_ref(&mut inflate).take(limit).read_to_end(&mut out);
                read.map_err(|e| Error(format!("{}: Deflate: {e}", entry.name)))?
            }
            other => return err(format!("{}: compression method {other} is not supported", entry.name)),
        };
        if out.len() != entry.size as usize {
            return err(format!("{}: wrong size after unpacking", entry.name));
        }
        Ok(out)
    }
}

/// "GeoChunk12.minizip" has its types and names in two files next to it.
fn companions(path: &Path) -> (Vec<u8>, Vec<String>) {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let Some(id) = stem.strip_prefix("GeoChunk").filter(|s| s.parse::<u32>().is_ok()) else {
        return Default::default();
    };
    let types = std::fs::read(path.with_file_name(format!("ChunkMap{id}.dat")))
        .map(|d| d.as_chunks::<4>().0.iter().map(|b| b[3]).collect())
        .unwrap_or_default();
    let names = std::fs::read_to_string(path.with_file_name(format!("ChunkContentsMiniZip{id}.txt")))
        .map(|t| {
            t.lines()
                .filter(|l| !l.is_empty())
                .map(|l| l.replace("<PREZIPPED>", "").replace("d:\\", "").split('|').next().unwrap_or("").to_owned())
                .collect()
        })
        .unwrap_or_default();
    (types, names)
}

fn extension(kind: u8) -> String {
    let known = match kind {
        0 => "pgeo",
        1 => "phys",
        3 => "owb",
        4 => "modelbin",
        5 => "pb",
        7 => "gr2",
        8 => "tz",
        9 => "soundscape",
        10 => "bank",
        11 => "lightblock",
        12 => "pvsz",
        14 => "dds",
        15 => "hkx",
        16 => "zip",
        17 => "mtxmoddxt",
        18 => "dxt",
        19 => "mtp",
        22 => "gipack",
        24 => "hqdxt",
        26 => "tdft",
        27 => "fvt",
        28 => "predeform",
        other => return format!("unk{other}"),
    };
    known.to_owned()
}
