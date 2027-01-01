//! Building ZIP archives and replacing files inside existing ones.

use crate::{Error, Result, err, zip::Archive};
use std::{
    fs::File,
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// Files with their names in the archive; a folder brings its own name and everything in it.
pub fn collect(paths: &[PathBuf]) -> Result<Vec<(PathBuf, String)>> {
    fn walk(folder: &Path, prefix: &str, out: &mut Vec<(PathBuf, String)>) -> Result<()> {
        let mut entries: Vec<_> = std::fs::read_dir(folder)?.collect::<std::io::Result<_>>()?;
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = format!("{prefix}/{}", entry.file_name().to_string_lossy());
            let kind = entry.file_type()?;
            if kind.is_dir() {
                walk(&entry.path(), &name, out)?;
            } else if kind.is_file() && entry.file_name() != ".DS_Store" {
                out.push((entry.path(), name));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    for path in paths {
        let name = path.file_name().ok_or(Error("Path without a name".into()))?.to_string_lossy().into_owned();
        if path.is_dir() {
            walk(path, &name, &mut out)?;
        } else {
            out.push((path.clone(), name));
        }
    }
    Ok(out)
}

/// Writes a ZIP. Files are deflated, or stored when that is not smaller, as the Windows version does.
pub fn create(output: &Path, files: &[(PathBuf, String)]) -> Result<()> {
    create_with(output, files, Packing::Deflate)
}

/// How the files of an archive are made smaller
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Packing {
    /// As in every ZIP program
    Deflate,
    /// As in the archives of the games (method 21)
    Lzx,
    Store,
}

pub fn create_with(output: &Path, files: &[(PathBuf, String)], packing: Packing) -> Result<()> {
    let read = |(path, name): &(PathBuf, String)| {
        let context = |e: std::io::Error| Error(format!("{}: {e}", path.display()));
        let data = std::fs::read(path).map_err(context)?;
        let time = std::fs::metadata(path).and_then(|m| m.modified()).map_err(context)?;
        Ok((name.clone(), data, dos_time(time), packing))
    };
    write_all(output, files.len(), files.iter().map(read))
}

/// Writes a copy of an archive in which some files are replaced or added.
pub fn rebuild(source: &Path, output: &Path, files: &[(String, Vec<u8>)]) -> Result<()> {
    let archive = Archive::open(source)?;
    let now = dos_time(SystemTime::now());
    let same = |a: &str, b: &str| a.replace('\\', "/").eq_ignore_ascii_case(&b.replace('\\', "/"));
    let new = |name: &str| files.iter().find(|f| same(&f.0, name));
    let kept: Vec<_> = archive.entries.iter().filter(|e| !e.name.ends_with('/')).collect();
    let added: Vec<_> = files.iter().filter(|f| !kept.iter().any(|e| same(&e.name, &f.0))).collect();
    let old = kept.iter().map(|e| {
        let data = new(&e.name).map_or_else(|| archive.extract(e), |f| Ok(f.1.clone()))?;
        Ok((e.name.clone(), data, now, if e.method == 21 { Packing::Lzx } else { Packing::Deflate }))
    });
    write_all(output, kept.len() + added.len(), old.chain(added.iter().map(|f| Ok((f.0.clone(), f.1.clone(), now, Packing::Deflate)))))
}

/// Writes a ZIP from files in memory.
pub fn create_from(output: &Path, files: Vec<(String, Vec<u8>)>) -> Result<()> {
    let now = dos_time(SystemTime::now());
    write_all(output, files.len(), files.into_iter().map(|f| Ok((f.0, f.1, now, Packing::Deflate))))
}

fn write_all(output: &Path, count: usize, files: impl Iterator<Item = Result<(String, Vec<u8>, (u16, u16), Packing)>>) -> Result<()> {
    if count >= u16::MAX as usize {
        return err("Too many files for one ZIP archive");
    }
    write_replacing(output, |out| {
        let mut directory = Vec::new();
        let mut offset = 0u32;
        for file in files {
            let (name, data, (time, date), packing) = file?;
            let (packed, kind) = match packing {
                Packing::Deflate => (deflate(&data)?, 8u16),
                Packing::Lzx => (crate::lzx::compress(&data), 21),
                Packing::Store => (data.clone(), 0),
            };
            let (method, version, payload) =
                if packed.len() < data.len() { (kind, 20u16, &packed) } else { (0, 10, &data) };
            let flags: u16 = if name.is_ascii() { 0 } else { 0x0800 };

            // The part that local header and central directory have in common.
            let mut common = Vec::new();
            for v in [version, flags, method, time, date] {
                common.extend(v.to_le_bytes());
            }
            for v in [crc(&data), size32(payload.len())?, size32(data.len())?] {
                common.extend(v.to_le_bytes());
            }
            common.extend((name.len() as u16).to_le_bytes());
            common.extend([0; 2]);

            directory.extend(b"PK\x01\x02");
            directory.extend(version.to_le_bytes());
            directory.extend(&common);
            directory.extend([0; 10]);
            directory.extend(offset.to_le_bytes());
            directory.extend(name.as_bytes());

            out.write_all(b"PK\x03\x04")?;
            out.write_all(&common)?;
            out.write_all(name.as_bytes())?;
            out.write_all(payload)?;
            offset = size32(offset as usize + 30 + name.len() + payload.len())?;
        }
        out.write_all(&directory)?;
        write_end(out, count as u16, size32(directory.len())?, offset, &[])
    })
}

/// An archive as the game has for its characters: every file starts at a multiple of 4096, and the directory tells where.
pub fn aligned(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    const MARK: u16 = 0x1123;
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    for (name, data) in files {
        let name = name.replace('\\', "/");
        let (start, packed) = (out.len(), deflate(data)?);
        let space = (start + 30 + name.len() + 4).wrapping_neg() % 4096;
        let mut common = Vec::new();
        for v in [10u16, 0, 8, 0, 0] {
            common.extend(v.to_le_bytes());
        }
        for v in [crc(data), size32(packed.len())?, size32(data.len())?] {
            common.extend(v.to_le_bytes());
        }
        common.extend((name.len() as u16).to_le_bytes());
        out.extend(b"PK\x03\x04");
        out.extend(&common);
        out.extend((space as u16 + 4).to_le_bytes());
        out.extend(name.as_bytes());
        out.extend(MARK.to_le_bytes());
        out.extend((space as u16).to_le_bytes());
        out.resize(out.len() + space, 0);
        directory.extend(b"PK\x01\x02\x0A\0");
        directory.extend(&common);
        directory.extend(8u16.to_le_bytes());
        directory.extend([0; 10]);
        directory.extend(size32(start)?.to_le_bytes());
        directory.extend(name.as_bytes());
        directory.extend(MARK.to_le_bytes());
        directory.extend(4u16.to_le_bytes());
        directory.extend(size32(out.len())?.to_le_bytes());
        out.extend(packed);
    }
    let start = size32(out.len())?;
    out.extend(&directory);
    write_end(&mut out, files.len() as u16, size32(directory.len())?, start, &[])?;
    Ok(out)
}

/// Exchanges one file of an archive in place. All other files keep their bytes.
pub fn replace(archive_path: &Path, name: &str, data: &[u8]) -> Result<()> {
    let archive = Archive::open(archive_path)?;
    let target = archive
        .entries
        .iter()
        .position(|e| e.name.eq_ignore_ascii_case(name))
        .ok_or_else(|| Error(format!("ZIP entry not found: {name}")))?;
    if archive.entries.iter().filter(|e| e.name.eq_ignore_ascii_case(name)).count() > 1 {
        return err(format!("Duplicate ZIP entry name cannot be replaced safely: {name}"));
    }
    let method = archive.entries[target].method;
    if !matches!(method, 0 | 8 | 21) {
        return err(format!(
            "ZIP compression method {method} cannot be encoded for {name}; the archive was not changed"
        ));
    }

    let mut file = File::open(archive_path)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    let layout = Layout::read(&bytes)?;
    let payload = match method {
        8 => deflate(data)?,
        21 => crate::lzx::compress(data),
        _ => data.to_vec(),
    };

    write_replacing(archive_path, |out| {
        let mut directory = Vec::new();
        let mut position = 0usize;
        for (i, record) in layout.records.iter().enumerate() {
            let next = layout.records.get(i + 1).map_or(layout.directory, |r| r.local);
            let local = &bytes[record.local..next];
            let head = 30 + u16_at(local, 26) as usize + u16_at(local, 28) as usize;
            let replaced = record.name.eq_ignore_ascii_case(name);
            let mut header = local.get(..head).ok_or(Error("Damaged local header".into()))?.to_vec();
            let mut central = bytes[record.central.clone()].to_vec();

            // Room between header and data, for archives whose data is aligned.
            let start = record.payload.checked_sub(record.local).filter(|&s| s >= head && s <= local.len());
            let start = start.ok_or_else(|| Error(format!("Unsupported ZIP entry layout: {}", record.name)))?;
            let end = start + record.compressed;
            if end > local.len() || local[end..].iter().any(|&b| b != 0) {
                return err(format!("Unknown data after ZIP entry {} cannot be kept safely", record.name));
            }
            let (body, gap_after) = if replaced { (&payload[..], &local[end..]) } else { (&local[start..end], &local[end..]) };
            if replaced {
                let values = [crc(data), size32(payload.len())?, size32(data.len())?];
                for (n, v) in values.into_iter().enumerate() {
                    header[14 + n * 4..18 + n * 4].copy_from_slice(&v.to_le_bytes());
                    central[16 + n * 4..20 + n * 4].copy_from_slice(&v.to_le_bytes());
                }
            }
            let payload_offset = size32(position + start)?;
            let name_len = u16_at(&header, 26) as usize;
            patch_forza_offset(&mut header[30 + name_len..], payload_offset);
            let name_len = u16_at(&central, 28) as usize;
            let extra_len = u16_at(&central, 30) as usize;
            patch_forza_offset(&mut central[46 + name_len..][..extra_len], payload_offset);
            central[42..46].copy_from_slice(&size32(position)?.to_le_bytes());

            out.write_all(&header)?;
            out.write_all(&local[head..start])?;
            out.write_all(body)?;
            out.write_all(gap_after)?;
            directory.extend(central);
            position += start + body.len() + gap_after.len();
        }
        out.write_all(&directory)?;
        write_end(out, layout.records.len() as u16, size32(directory.len())?, size32(position)?, layout.comment)
    })
}

struct Record {
    name: String,
    local: usize,
    payload: usize,
    compressed: usize,
    central: std::ops::Range<usize>,
}

struct Layout<'a> {
    records: Vec<Record>,
    directory: usize,
    comment: &'a [u8],
}

impl<'a> Layout<'a> {
    /// Accepts only plain archives, so that nothing unknown gets lost.
    fn read(bytes: &'a [u8]) -> Result<Self> {
        const UNSAFE: &str = "This ZIP layout cannot be rewritten safely";
        let tail = bytes.len().saturating_sub(65_557);
        let end = (tail..bytes.len().saturating_sub(21))
            .rev()
            .find(|&i| bytes[i..].starts_with(b"PK\x05\x06"))
            .ok_or(Error("ZIP end record is missing".into()))?;
        let (count, total) = (u16_at(bytes, end + 8), u16_at(bytes, end + 10));
        let size = u32_at(bytes, end + 12) as usize;
        let directory = u32_at(bytes, end + 16) as usize;
        let comment = &bytes[end + 22..];
        if u32_at(bytes, end + 4) != 0
            || count != total
            || count == u16::MAX
            || directory + size != end
            || comment.len() != u16_at(bytes, end + 20) as usize
        {
            return err(format!("{UNSAFE} (several parts, ZIP64 or nonstandard directory)"));
        }
        let mut records: Vec<Record> = Vec::new();
        let mut at = directory;
        for _ in 0..count {
            if at + 46 > end || !bytes[at..].starts_with(b"PK\x01\x02") {
                return err("Damaged central directory");
            }
            let (name, extra) = (u16_at(bytes, at + 28) as usize, u16_at(bytes, at + 30) as usize);
            let next = at + 46 + name + extra + u16_at(bytes, at + 32) as usize;
            let local = u32_at(bytes, at + 42) as usize;
            if next > end || local + 30 > directory {
                return err("Damaged central directory");
            }
            let header = local + 30 + u16_at(bytes, local + 26) as usize + u16_at(bytes, local + 28) as usize;
            let payload = find_forza_offset(&bytes[at + 46 + name..][..extra]).map_or(header, |o| o as usize);
            let name = String::from_utf8_lossy(&bytes[at + 46..][..name]).replace('\\', "/");
            // 0x49: encrypted, sizes behind the data, or patch data
            if u16_at(bytes, at + 8) & 0x49 != 0 {
                return err(format!("Unsupported ZIP entry layout: {name}"));
            }
            if records.last().map_or(local != 0, |r| r.local >= local) {
                return err(format!("{UNSAFE} (order of the files)"));
            }
            records.push(Record { name, local, payload, compressed: u32_at(bytes, at + 20) as usize, central: at..next });
            at = next;
        }
        Ok(Self { records, directory, comment })
    }
}

/// Position of the value of the Forza offset field inside the extra data.
fn forza_field(extra: &[u8]) -> Option<usize> {
    let mut at = 0;
    while at + 4 <= extra.len() {
        let len = u16_at(extra, at + 2) as usize;
        if u16_at(extra, at) == 0x1123 && len >= 4 && at + 8 <= extra.len() {
            return Some(at + 4);
        }
        at += 4 + len;
    }
    None
}
fn find_forza_offset(extra: &[u8]) -> Option<u32> {
    forza_field(extra).map(|at| u32_at(extra, at))
}
fn patch_forza_offset(extra: &mut [u8], offset: u32) {
    if let Some(at) = forza_field(extra) {
        extra[at..at + 4].copy_from_slice(&offset.to_le_bytes());
    }
}

/// Writes next to the target first, so a failure leaves the old file as it was.
fn write_replacing(path: &Path, write: impl FnOnce(&mut BufWriter<File>) -> Result<()>) -> Result<()> {
    let name = path.file_name().ok_or(Error("Path without a name".into()))?.to_string_lossy();
    let temporary = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let result = (|| {
        let mut out = BufWriter::new(File::create(&temporary)?);
        write(&mut out)?;
        let mut file = out.into_inner().map_err(|e| Error(e.to_string()))?;
        file.sync_all()?;
        file.seek(SeekFrom::Start(0))?;
        std::fs::rename(&temporary, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

fn write_end(out: &mut impl Write, count: u16, size: u32, offset: u32, comment: &[u8]) -> Result<()> {
    out.write_all(b"PK\x05\x06\0\0\0\0")?;
    out.write_all(&count.to_le_bytes())?;
    out.write_all(&count.to_le_bytes())?;
    out.write_all(&size.to_le_bytes())?;
    out.write_all(&offset.to_le_bytes())?;
    out.write_all(&(comment.len() as u16).to_le_bytes())?;
    out.write_all(comment)?;
    Ok(())
}

fn deflate(data: &[u8]) -> Result<Vec<u8>> {
    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(data)?;
    Ok(encoder.finish()?)
}
fn crc(data: &[u8]) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(data);
    crc.sum()
}
fn size32(size: usize) -> Result<u32> {
    match u32::try_from(size) {
        Ok(size) if size != u32::MAX => Ok(size),
        _ => err("The archive would be larger than 4 GB"),
    }
}
fn u16_at(b: &[u8], i: usize) -> u16 {
    b.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}
fn u32_at(b: &[u8], i: usize) -> u32 {
    b.get(i..i + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

/// Year, month, day, hour, minute and second in UTC.
pub fn civil_time(time: SystemTime) -> (i64, u32, u32, u32, u32, u32) {
    let seconds = time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    let (days, rest) = (seconds / 86_400, (seconds % 86_400) as u32);
    // Howard Hinnant's algorithm, years starting in March
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day, rest / 3600, rest / 60 % 60, rest % 60)
}

fn dos_time(time: SystemTime) -> (u16, u16) {
    let (year, month, day, hour, minute, second) = civil_time(time);
    let year = (year - 1980).clamp(0, 127) as u32;
    (((hour << 11) | (minute << 5) | (second / 2)) as u16, ((year << 9) | (month << 5) | day) as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligned_files_start_at_pages() {
        let files = vec![("a.modelbin".to_owned(), vec![7; 9000]), ("textures/b.swatchbin".to_owned(), (0..255).collect())];
        let data = aligned(&files).unwrap();
        let path = std::env::temp_dir().join(format!("torqsmith-aligned-{}.zip", std::process::id()));
        std::fs::write(&path, &data).unwrap();
        let archive = Archive::open(&path).unwrap();
        for (name, content) in &files {
            assert_eq!(&archive.extract(archive.find(name).unwrap()).unwrap(), content);
        }
        std::fs::remove_file(path).unwrap();
        // Where the data is, as the directory says
        let marks: Vec<usize> = data.windows(4).enumerate().filter(|w| w.1 == [0x23, 0x11, 4, 0]).map(|w| u32::from_le_bytes([data[w.0 + 4], data[w.0 + 5], data[w.0 + 6], data[w.0 + 7]]) as usize).collect();
        assert!(marks.len() == 2 && marks.iter().all(|m| m % 4096 == 0), "{marks:?}");
    }

    #[test]
    fn archives_like_those_of_the_games_are_written_and_changed() {
        let base = std::env::temp_dir().join(format!("torqsmith-lzx-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let text = b"Game:\\Media\\cars ".repeat(5000);
        std::fs::write(base.join("a"), &text).unwrap();
        let (zip, copy) = (base.join("a.zip"), base.join("b.zip"));
        create_with(&zip, &[(base.join("a"), "x/a.bin".into())], Packing::Lzx).unwrap();
        let read = |path: &Path, method: u16| {
            let archive = Archive::open(path).unwrap();
            assert_eq!(archive.entries[0].method, method);
            archive.extract(&archive.entries[0]).unwrap()
        };
        assert!(read(&zip, 21) == text);
        rebuild(&zip, &copy, &[("new".into(), vec![1])]).unwrap();
        assert!(read(&copy, 21) == text);
        replace(&zip, "x/A.bin", &text[..70_000]).unwrap();
        assert!(read(&zip, 21) == text[..70_000]);
        create_with(&zip, &[(base.join("a"), "a".into())], Packing::Store).unwrap();
        assert!(read(&zip, 0) == text);
        std::fs::remove_dir_all(base).unwrap();
    }
}
