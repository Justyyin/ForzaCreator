//! Archives of GTA IV (IMG, version 3) without encryption.

use crate::{Error, Result, err};
use std::{
    fs::File,
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

const MARK: u32 = 0xA94E_2A52;
const BLOCK: u64 = 0x800;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    kind: u32,
    /// Size of a plain file, flags of a resource
    word: u32,
    start: u64,
}

pub struct Img {
    pub path: PathBuf,
    pub entries: Vec<Entry>,
}

#[derive(Clone, Debug)]
pub enum Change {
    /// A new file, or one in the place of a file with the same name
    Set(String, Vec<u8>),
    Remove(String),
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() < 64 && name.bytes().all(|b| b.is_ascii_graphic() && !b"/\\:".contains(&b))
}

/// Whether the file is an archive of GTA IV, open or encrypted; an older game marks its archives with VER2.
pub fn is_encrypted(head: &[u8]) -> bool {
    head.len() >= 4 && head[..4] != MARK.to_le_bytes() && &head[..4] != b"VER2"
}

impl Img {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let length = file.metadata()?.len();
        let mut head = [0; 20];
        file.read_exact(&mut head)?;
        let word = |b: &[u8], i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
        if &head[..4] == b"VER2" {
            return err("This is an archive of San Andreas. Open it on the San Andreas page");
        }
        if is_encrypted(&head) {
            return err("The list of this archive is encrypted, as in the game itself. Torqsmith has no keys and does not open it. Take the files out with OpenIV or SparkIV and your own game, or open the archive of a mod");
        }
        let (count, table) = (word(&head, 8) as usize, word(&head, 12) as usize);
        if word(&head, 4) != 3 || count > 1_000_000 || table > 1 << 28 || table < count * 16 {
            return err("The archive is damaged");
        }
        let mut list = vec![0; table];
        file.read_exact(&mut list)?;
        let (list, names) = list.split_at(count * 16);
        let names: Vec<&[u8]> = names.split(|b| *b == 0).collect();
        let mut entries = Vec::new();
        for (i, e) in list.as_chunks::<16>().0.iter().enumerate() {
            let (first, blocks, padding) = (word(e, 0), u64::from(u16::from_le_bytes([e[12], e[13]])), u64::from(u16::from_le_bytes([e[14], e[15]]) & 0x7FF));
            let size = if first & 0xC000_0000 != 0 { (blocks * BLOCK).saturating_sub(padding) } else { first.into() };
            let start = u64::from(word(e, 8)) * BLOCK;
            if start + size > length {
                return err(format!("The archive is damaged: file {i} reaches past its end"));
            }
            let name = names.get(i).map(|n| String::from_utf8_lossy(n).into_owned()).unwrap_or_default();
            entries.push(Entry { name, size, kind: word(e, 4), word: first, start });
        }
        Ok(Self { path: path.into(), entries })
    }

    pub fn read(&self, e: &Entry) -> Result<Vec<u8>> {
        let mut file = File::open(&self.path)?;
        file.seek(SeekFrom::Start(e.start))?;
        let mut out = vec![0; e.size as usize];
        file.read_exact(&mut out)?;
        Ok(out)
    }

    /// Writes the archive again with changes. It is made beside the target first.
    pub fn rebuild(&self, changes: &[Change], target: &Path) -> Result<()> {
        let mut all: Vec<(String, u32, From)> = self.entries.iter().map(|e| (e.name.clone(), e.kind, From::Old(e))).collect();
        for change in changes {
            let (Change::Set(name, _) | Change::Remove(name)) = change;
            let at = all.iter().position(|a| a.0.eq_ignore_ascii_case(name));
            match (change, at) {
                (Change::Remove(_), Some(i)) => {
                    all.remove(i);
                }
                (Change::Remove(_), None) => {}
                (Change::Set(name, data), at) => {
                    if !valid_name(name) {
                        return err(format!("{name} is no name for a file in an archive"));
                    }
                    let kind = if data.starts_with(b"RSC\x05") && data.len() > 12 { u32::from_le_bytes(data[4..8].try_into().unwrap()) } else { 1 };
                    match at {
                        Some(i) => all[i] = (all[i].0.clone(), kind, From::New(data)),
                        None => all.push((name.clone(), kind, From::New(data))),
                    }
                }
            }
        }
        let beside = target.with_extension("img.new");
        let work = || -> Result<()> {
            let mut old = File::open(&self.path)?;
            write(&beside, &all, &mut old)
        };
        if let Err(e) = work() {
            let _ = std::fs::remove_file(&beside);
            return Err(e);
        }
        std::fs::rename(&beside, target)?;
        Ok(())
    }
}

enum From<'a> {
    Old(&'a Entry),
    New(&'a [u8]),
}

fn write(path: &Path, all: &[(String, u32, From)], old: &mut File) -> Result<()> {
    let names: Vec<u8> = all.iter().flat_map(|a| a.0.bytes().chain([0])).collect();
    let table = all.len() * 16 + names.len();
    let mut next = (20 + table as u64).div_ceil(BLOCK);
    let mut list = Vec::new();
    for (name, kind, from) in all {
        let (size, word) = match from {
            From::Old(e) => (e.size, e.word),
            From::New(d) if d.starts_with(b"RSC\x05") && d.len() > 12 => (d.len() as u64, u32::from_le_bytes(d[8..12].try_into().unwrap()) | 0xC000_0000),
            From::New(d) => (d.len() as u64, d.len() as u32),
        };
        let resource = word & 0xC000_0000 != 0;
        let blocks = size.div_ceil(BLOCK);
        let count = u16::try_from(blocks).map_err(|_| Error(format!("{name} is larger than the archive allows")))?;
        list.extend(word.to_le_bytes());
        list.extend(kind.to_le_bytes());
        list.extend((next as u32).to_le_bytes());
        list.extend(count.to_le_bytes());
        list.extend(((blocks * BLOCK - size) as u16 | if resource { 0x2000 } else { 0 }).to_le_bytes());
        next += blocks;
    }
    let mut out = BufWriter::new(File::create(path)?);
    for word in [MARK, 3, all.len() as u32, table as u32, 0x10] {
        out.write_all(&word.to_le_bytes())?;
    }
    out.write_all(&list)?;
    out.write_all(&names)?;
    let mut at = 20 + table as u64;
    for (_, _, from) in all {
        let gap = at.next_multiple_of(BLOCK) - at;
        out.write_all(&vec![0; gap as usize])?;
        at += gap;
        at += match from {
            From::Old(e) => {
                old.seek(SeekFrom::Start(e.start))?;
                std::io::copy(&mut old.take(e.size), &mut out)?
            }
            From::New(d) => {
                out.write_all(d)?;
                d.len() as u64
            }
        };
    }
    out.write_all(&vec![0; (at.next_multiple_of(BLOCK) - at) as usize])?;
    out.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archives_are_rebuilt() {
        let folder = std::env::temp_dir().join(format!("torqsmith-iv-img-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("vehicles.img");
        let mut none = File::create(folder.join("none")).unwrap();
        let car = super::super::model::tests::wft();
        write(&path, &[("a.txt".into(), 1, From::New(b"hello")), ("car.wft".into(), 112, From::New(&car))], &mut none).unwrap();
        let img = Img::open(&path).unwrap();
        assert_eq!(img.entries.iter().map(|e| (e.name.as_str(), e.kind)).collect::<Vec<_>>(), [("a.txt", 1), ("car.wft", 112)]);
        assert_eq!(img.read(&img.entries[1]).unwrap(), car);
        img.rebuild(&[Change::Set("A.TXT".into(), vec![7; 3000]), Change::Set("b.wtd".into(), car.clone()), Change::Remove("none".into())], &path).unwrap();
        let img = Img::open(&path).unwrap();
        assert_eq!((img.entries.len(), img.read(&img.entries[0]).unwrap().len(), img.read(&img.entries[2]).unwrap() == car), (3, 3000, true));
        img.rebuild(&[Change::Remove("car.wft".into())], &path).unwrap();
        assert_eq!(Img::open(&path).unwrap().entries.len(), 2);
        std::fs::write(&path, [9; 64]).unwrap();
        assert!(Img::open(&path).err().unwrap().0.contains("encrypted"));
        assert!(!valid_name("../x"));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
