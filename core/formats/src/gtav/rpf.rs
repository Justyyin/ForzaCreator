//! Archives of GTA V (RPF7) without encryption, as mods have them. Archives of the game itself are encrypted and stay closed.

use crate::{Error, Result, err};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

const OPEN: u32 = 0x4E45_504F;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// With all folders and archives above it
    pub path: String,
    pub size: u64,
    /// Place in the file on disk
    offset: u64,
    stored: u64,
    /// Flags of the head a resource gets back
    resource: Option<(u32, u32)>,
}

pub struct Rpf {
    pub path: PathBuf,
    pub entries: Vec<Entry>,
    /// Archives inside that are encrypted
    pub closed: Vec<String>,
}

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

impl Rpf {
    pub fn open(path: &Path) -> Result<Self> {
        let mut out = Self { path: path.into(), entries: Vec::new(), closed: Vec::new() };
        let mut file = File::open(path)?;
        out.read_archive(&mut file, 0, "", 0)?;
        Ok(out)
    }

    fn read_archive(&mut self, file: &mut File, start: u64, above: &str, depth: usize) -> Result<()> {
        let mut head = [0; 16];
        file.seek(SeekFrom::Start(start))?;
        file.read_exact(&mut head)?;
        if &head[..4] != b"7FPR" {
            return err("This is not an archive of GTA V");
        }
        let (count, names, kind) = (word(&head, 4) as usize, word(&head, 8) as usize & 0xFFF_FFFF, word(&head, 12));
        if kind != 0 && kind != OPEN {
            return err("This archive is encrypted. Archives of the game itself are; Torqsmith has no keys and does not open them. Use the files of a mod, or take them out with a program that uses your own game, such as OpenIV or CodeWalker");
        }
        if count > 2_000_000 || names > 1 << 27 {
            return err("The archive is damaged");
        }
        let mut list = vec![0; count * 16 + names];
        file.read_exact(&mut list)?;
        let (list, names) = list.split_at(count * 16);
        let length = file.metadata()?.len();
        // Folders name a range of entries; everything is reached from the first.
        let mut open = vec![(0usize, above.to_owned())];
        let mut seen = vec![false; count];
        while let Some((i, path)) = open.pop() {
            let Some(e) = list.get(i * 16..i * 16 + 16) else { return err("The archive is damaged") };
            if std::mem::replace(&mut seen[i], true) {
                return err("The archive is damaged: a folder lies in itself");
            }
            let name = |at: usize| super::super::gtasa::latin(names.get(at..).unwrap_or(&[]));
            let join = |n: String| if path.is_empty() { n } else { format!("{path}/{n}") };
            if word(e, 4) == 0x7FFF_FF00 {
                let path = if i == 0 { path.clone() } else { join(name(word(e, 0) as usize)) };
                let (first, number) = (word(e, 8) as usize, word(e, 12) as usize);
                if first.checked_add(number).is_none_or(|end| end > count) {
                    return err("The archive is damaged");
                }
                open.extend((first..first + number).map(|k| (k, path.clone())));
                continue;
            }
            let path = join(name(usize::from(u16::from_le_bytes([e[0], e[1]]))));
            let three = |at: usize| u64::from(e[at]) | u64::from(e[at + 1]) << 8 | u64::from(e[at + 2]) << 16;
            let (stored, sector) = (three(2), three(5));
            let is_resource = sector & 0x80_0000 != 0;
            let offset = start + (sector & 0x7F_FFFF) * 512;
            let (size, stored, resource) = if is_resource {
                // Sizes that do not fit stand in the head of the file itself.
                let stored = if stored == 0xFF_FFFF {
                    let mut b = [0; 16];
                    file.seek(SeekFrom::Start(offset))?;
                    file.read_exact(&mut b)?;
                    u64::from(b[7]) | u64::from(b[14]) << 8 | u64::from(b[5]) << 16 | u64::from(b[2]) << 24
                } else {
                    stored
                };
                (stored, stored, Some((word(e, 8), word(e, 12))))
            } else {
                let size = u64::from(word(e, 8));
                (size, if stored == 0 { size } else { stored }, None)
            };
            if offset.checked_add(stored).is_none_or(|end| end > length) {
                return err(format!("{path} reaches past the end of the archive"));
            }
            if path.to_lowercase().ends_with(".rpf") && depth < 6 && stored == size {
                match self.read_archive(file, offset, &path, depth + 1) {
                    Ok(()) => continue,
                    Err(e) if e.0.contains("encrypted") => self.closed.push(path.clone()),
                    Err(e) => return Err(e),
                }
            }
            self.entries.push(Entry { path, size, offset, stored: if resource.is_none() && stored == size { 0 } else { stored }, resource });
        }
        if depth == 0 {
            self.entries.sort_by_cached_key(|e| e.path.to_lowercase());
        }
        Ok(())
    }

    /// A file as it is outside of an archive
    pub fn read(&self, entry: &Entry) -> Result<Vec<u8>> {
        let mut file = File::open(&self.path)?;
        file.seek(SeekFrom::Start(entry.offset))?;
        let mut data = Vec::new();
        file.take(if entry.stored == 0 { entry.size } else { entry.stored }).read_to_end(&mut data)?;
        if let Some((system, graphics)) = entry.resource {
            if data.len() < 16 {
                return err("The file is damaged");
            }
            let version = (system >> 28) << 4 | graphics >> 28;
            data[..4].copy_from_slice(b"RSC7");
            for (i, v) in [version, system, graphics].iter().enumerate() {
                data[4 + i * 4..8 + i * 4].copy_from_slice(&v.to_le_bytes());
            }
            return Ok(data);
        }
        if entry.stored == 0 {
            return Ok(data);
        }
        let mut out = Vec::new();
        flate2::read::DeflateDecoder::new(&data[..]).take(entry.size).read_to_end(&mut out).map_err(|e| Error(format!("{} cannot be unpacked: {e}", entry.path)))?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(kind: u32, inner: Option<Vec<u8>>) -> Vec<u8> {
        let names = b"\0data\0a.meta\0car.yft\0in.rpf\0";
        let resource = super::super::textures::tests::ytd(&[]);
        let mut b = b"7FPR".to_vec();
        let count = 4 + u32::from(inner.is_some());
        [count, names.len() as u32, kind].iter().for_each(|v| b.extend(v.to_le_bytes()));
        let folder = |name: u32, first: u32, n: u32| [name, 0x7FFF_FF00, first, n].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        let three = |v: usize| [v as u8, (v >> 8) as u8, (v >> 16) as u8];
        b.extend(folder(0, 1, count - 2));
        b.extend(folder(1, count - 1, 1));
        let mut resource_entry = 13u16.to_le_bytes().to_vec();
        resource_entry.extend(three(resource.len()));
        resource_entry.extend(three(2 | 0x80_0000));
        resource_entry.extend(&resource[8..16]);
        b.extend(&resource_entry);
        if let Some(inner) = &inner {
            let mut e = 21u16.to_le_bytes().to_vec();
            e.extend(three(0));
            e.extend(three(8));
            e.extend((inner.len() as u32).to_le_bytes());
            e.extend([0; 4]);
            b.extend(e);
        }
        let mut e = 6u16.to_le_bytes().to_vec();
        e.extend(three(0));
        e.extend(three(1));
        e.extend(5u32.to_le_bytes());
        e.extend([0; 4]);
        b.extend(e);
        b.extend(names);
        b.resize(512, 0);
        b.extend(b"hello");
        b.resize(1024, 0);
        b.extend(&resource);
        b.resize(8 * 512, 0);
        b.extend(inner.unwrap_or_default());
        b
    }

    #[test]
    fn open_archives_are_read_and_closed_ones_are_not() {
        let path = std::env::temp_dir().join(format!("torqsmith-rpf-{}.rpf", std::process::id()));
        std::fs::write(&path, archive(OPEN, Some(archive(0, None)))).unwrap();
        let rpf = Rpf::open(&path).unwrap();
        let names: Vec<&str> = rpf.entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(names, ["car.yft", "data/a.meta", "in.rpf/car.yft", "in.rpf/data/a.meta"]);
        assert_eq!(rpf.read(&rpf.entries[3]).unwrap(), b"hello");
        let r = super::super::rsc::Resource::read(&rpf.read(&rpf.entries[2]).unwrap());
        assert!(r.is_ok());
        std::fs::write(&path, archive(0x0FFF_FFF9, None)).unwrap();
        assert!(Rpf::open(&path).err().unwrap().0.contains("encrypted"));
        std::fs::write(&path, &archive(OPEN, None)[..600]).unwrap();
        assert!(Rpf::open(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
