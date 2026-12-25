//! ForzaTech car archives: ZIP with the extra compression method 21 (XMem LZX).

use crate::{Error, Result, err, reader::Reader};
use lzxd::{Lzxd, WindowSize};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::Mutex,
};

const CENTRAL_SIGNATURE: u32 = 0x0201_4B50;
const LOCAL_SIGNATURE: u32 = 0x0403_4B50;
const END_SIGNATURE: [u8; 4] = 0x0605_4B50u32.to_le_bytes();
/// Extra field with the absolute offset of the payload; it takes precedence over the local header.
const FORZA_OFFSET_FIELD: u16 = 0x1123;
const LZX_FRAME: usize = 0x8000;

#[derive(Debug, Clone)]
pub struct Entry {
    /// Name with forward slashes.
    pub name: String,
    pub method: u16,
    pub compressed: u32,
    pub size: u32,
    pub crc: u32,
    /// DOS date in the upper and time in the lower 16 bits.
    pub modified: u32,
    local_header: u32,
    payload: Option<u32>,
}

pub struct Archive {
    file: Mutex<File>,
    len: u64,
    pub entries: Vec<Entry>,
}

impl Entry {
    /// "2026-12-25 17:30"
    pub fn modified_text(&self) -> String {
        let (time, date) = (self.modified & 0xFFFF, self.modified >> 16);
        let (year, month, day) = (1980 + (date >> 9), date >> 5 & 15, date & 31);
        format!("{year}-{month:02}-{day:02} {:02}:{:02}", time >> 11, time >> 5 & 63)
    }
}

impl Archive {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();

        // End of central directory: at most 64 KB of comment behind it.
        let tail_len = len.min(65_535 + 22);
        file.seek(SeekFrom::Start(len - tail_len))?;
        let mut tail = vec![0; tail_len as usize];
        file.read_exact(&mut tail)?;
        let end = (0..tail.len().saturating_sub(21)).rev().find(|&i| tail[i..i + 4] == END_SIGNATURE);
        let Some(end) = end else {
            return err("Not a valid ZIP file: no central directory found");
        };

        let mut r = Reader::at(&tail, end + 8);
        let on_disk = r.u16()?;
        let total = r.u16()?;
        let count = if on_disk == 0 { total } else { on_disk };
        let _size = r.u32()?;
        let offset = r.u32()? as u64;
        if count == u16::MAX || offset == u32::MAX as u64 {
            return err("ZIP64 archives are not supported");
        }
        let end = len - tail_len + end as u64;
        if offset > end {
            return err("Damaged ZIP file: central directory lies outside the file");
        }

        file.seek(SeekFrom::Start(offset))?;
        let mut directory = vec![0; (end - offset) as usize];
        file.read_exact(&mut directory)?;
        let mut r = Reader::new(&directory);
        let mut entries = Vec::with_capacity(count as usize);
        for i in 0..count {
            let entry = read_entry(&mut r, len).map_err(|e| Error(format!("ZIP entry {i}: {e}")))?;
            if !entry.name.ends_with('/') {
                entries.push(entry);
            }
        }
        Ok(Self { file: Mutex::new(file), len, entries })
    }

    /// Finds an entry by its full name, ignoring case and slash direction.
    pub fn find(&self, name: &str) -> Option<&Entry> {
        let name = name.replace('\\', "/");
        self.entries.iter().find(|e| e.name.eq_ignore_ascii_case(&name))
    }

    pub fn extract(&self, entry: &Entry) -> Result<Vec<u8>> {
        self.try_extract(entry).map_err(|e| Error(format!("{}: {e}", entry.name)))
    }

    fn try_extract(&self, entry: &Entry) -> Result<Vec<u8>> {
        let raw = {
            let mut file = self.file.lock().map_err(|_| Error("Archive is locked".into()))?;
            let start = match entry.payload {
                Some(offset) => offset as u64,
                None => {
                    let mut header = [0; 30];
                    file.seek(SeekFrom::Start(entry.local_header as u64))?;
                    file.read_exact(&mut header)?;
                    if header[..4] != LOCAL_SIGNATURE.to_le_bytes() {
                        return err("Invalid local header");
                    }
                    let mut r = Reader::at(&header, 26);
                    entry.local_header as u64 + 30 + r.u16()? as u64 + r.u16()? as u64
                }
            };
            if start + entry.compressed as u64 > self.len {
                return err("Data extends past the end of the archive");
            }
            file.seek(SeekFrom::Start(start))?;
            let mut raw = vec![0; entry.compressed as usize];
            file.read_exact(&mut raw)?;
            raw
        };

        let size = entry.size as usize;
        let data = match entry.method {
            0 => return Ok(raw),
            8 => {
                let mut out = Vec::new();
                flate2::read::DeflateDecoder::new(&raw[..])
                    .take(size as u64 + 1)
                    .read_to_end(&mut out)
                    .map_err(|e| Error(format!("Deflate: {e}")))?;
                out
            }
            21 => decompress_xmem_lzx(&raw, size)?,
            22 => {
                return err("Compression method 22 is not supported: \
                            the format of this codec is not publicly documented");
            }
            other => return err(format!("Unknown compression method {other}")),
        };
        if data.len() != size {
            return err(format!("Wrong size after unpacking: expected {size}, got {}", data.len()));
        }
        let mut crc = flate2::Crc::new();
        crc.update(&data);
        if crc.sum() != entry.crc {
            return err("Checksum (CRC) does not match, the data is damaged");
        }
        Ok(data)
    }
}

fn read_entry(r: &mut Reader, file_len: u64) -> Result<Entry> {
    if r.u32()? != CENTRAL_SIGNATURE {
        return err("Damaged central directory");
    }
    r.skip(4)?;
    let flags = r.u16()?;
    let method = r.u16()?;
    let modified = r.u32()?;
    let crc = r.u32()?;
    let compressed = r.u32()?;
    let size = r.u32()?;
    let name_len = r.u16()? as usize;
    let extra_len = r.u16()? as usize;
    let comment_len = r.u16()? as usize;
    r.skip(8)?;
    let local_header = r.u32()?;
    let name = decode_name(r.bytes(name_len)?, flags & 0x0800 != 0);
    let payload = forza_offset(r.bytes(extra_len)?).filter(|&o| (o as u64) < file_len);
    r.skip(comment_len)?;
    Ok(Entry { name, method, compressed, size, crc, modified, local_header, payload })
}

fn forza_offset(extra: &[u8]) -> Option<u32> {
    let mut r = Reader::new(extra);
    loop {
        let id = r.u16().ok()?;
        let len = r.u16().ok()? as usize;
        let mut field = Reader::new(r.bytes(len).ok()?);
        if id == FORZA_OFFSET_FIELD {
            return field.u32().ok();
        }
    }
}

fn decode_name(bytes: &[u8], utf8: bool) -> String {
    const CP437: &str = "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒáíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{A0}";
    let text = match std::str::from_utf8(bytes) {
        Ok(text) if utf8 || text.is_ascii() => text.to_owned(),
        _ => bytes
            .iter()
            .map(|&b| if b < 0x80 { b as char } else { CP437.chars().nth(b as usize - 0x80).unwrap_or('_') })
            .collect(),
    };
    text.replace('\\', "/").chars().filter(|c| !c.is_control()).collect()
}

/// XMemCompress stream: LZX frames with a big-endian size prefix.
///
/// `hi lo` = compressed size, 32 KB unpacked; `FF uhi ulo hi lo` = explicit unpacked size.
/// The window is 128 KB, the default of `XMemCreateDecompressionContext`.
pub fn decompress_xmem_lzx(raw: &[u8], size: usize) -> Result<Vec<u8>> {
    let mut decoder = Lzxd::new(WindowSize::KB128);
    let mut out = Vec::with_capacity(size.min(raw.len().saturating_mul(64)));
    let mut pos = 0;
    let be16 = |at: usize| -> Result<usize> {
        match raw.get(at..at + 2) {
            Some(b) => Ok(u16::from_be_bytes([b[0], b[1]]) as usize),
            None => err("LZX stream ends too early"),
        }
    };
    while out.len() < size {
        let (unpacked, packed) = if raw.get(pos) == Some(&0xFF) {
            let sizes = (be16(pos + 1)?, be16(pos + 3)?);
            pos += 5;
            sizes
        } else {
            let packed = be16(pos)?;
            pos += 2;
            (LZX_FRAME, packed)
        };
        let unpacked = unpacked.min(size - out.len());
        let Some(chunk) = raw.get(pos..pos + packed).filter(|c| !c.is_empty()) else {
            return err("LZX stream ends too early");
        };
        if unpacked == 0 || unpacked > LZX_FRAME {
            return err("Invalid LZX frame size");
        }
        let data = decoder.decompress_next(chunk, unpacked).map_err(|e| Error(format!("LZX: {e}")))?;
        out.extend_from_slice(data);
        pos += packed;
    }
    Ok(out)
}
