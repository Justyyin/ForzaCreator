//! Packages of Assetto Corsa EVO (KSPKG): files one after another, and a table at the end. The table and most files
//! are covered with a short key that stands in every tool for them, among them ACEvo.Package by Nenkai (MIT).

use super::Files;
use crate::{Result, err};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

const KEY: [u8; 8] = 0x9F97_21A9_7D11_35C1u64.to_le_bytes();
const ENTRY: usize = 256;
/// Sizes of the table: since version 0.7 and before
const TABLES: [u64; 2] = [0x400_0000, 0x200_0000];
const FOLDER: u16 = 1;
const COVERED: u16 = 0x100;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    at: u64,
    kind: u16,
}

pub struct Package {
    pub path: PathBuf,
    pub entries: Vec<Entry>,
}

fn cover(data: &mut [u8]) {
    data.iter_mut().enumerate().for_each(|(i, b)| *b ^= KEY[i % 8]);
}

/// The game finds a file by this number.
pub fn hash(name: &str) -> u64 {
    name.to_lowercase().replace('/', "\\").encode_utf16().flat_map(u16::to_le_bytes).fold(0xCBF2_9CE4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3))
}

fn entry(r: &[u8]) -> Option<Entry> {
    let number = |at: usize| u64::from_le_bytes(r[at..at + 8].try_into().unwrap());
    if number(232) == 0 {
        return None;
    }
    let end = r[..228].iter().position(|b| *b == 0).unwrap_or(228);
    Some(Entry { name: String::from_utf8_lossy(&r[..end]).into_owned(), size: number(240), at: number(248), kind: u16::from_le_bytes([r[228], r[229]]) })
}

impl Package {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let all = file.metadata()?.len();
        for table in TABLES.into_iter().filter(|t| *t <= all) {
            file.seek(SeekFrom::Start(all - table))?;
            let mut first = [0; ENTRY];
            file.read_exact(&mut first)?;
            cover(&mut first);
            let good = entry(&first).is_some_and(|e| !e.name.is_empty() && e.name.is_ascii() && hash(&e.name).to_le_bytes() == first[232..240]);
            if !good {
                continue;
            }
            file.seek(SeekFrom::Start(all - table))?;
            let mut data = vec![0; table as usize];
            file.read_exact(&mut data)?;
            let mut entries = Vec::new();
            for r in data.chunks_exact_mut(ENTRY) {
                cover(r);
                let Some(e) = entry(r) else { break };
                if e.kind & FOLDER == 0 {
                    if e.at.checked_add(e.size).is_none_or(|end| end > all - table) {
                        return err(format!("The package is damaged: {} reaches past its end", e.name));
                    }
                    entries.push(e);
                }
            }
            entries.sort_by_cached_key(|e| e.name.to_lowercase());
            return Ok(Self { path: path.into(), entries });
        }
        err("This is not a package of Assetto Corsa EVO")
    }

    pub fn read(&self, e: &Entry) -> Result<Vec<u8>> {
        let mut file = File::open(&self.path)?;
        file.seek(SeekFrom::Start(e.at))?;
        let mut out = vec![0; e.size as usize];
        file.read_exact(&mut out)?;
        if e.kind & COVERED != 0 {
            cover(&mut out);
        }
        Ok(out)
    }
}

/// A package from files. Places start with `content/`.
pub fn pack(files: &Files) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut table: BTreeMap<u64, [u8; ENTRY]> = BTreeMap::new();
    let mut folders = BTreeSet::new();
    let mut add = |name: &str, kind: u16, size: usize, at: usize| -> Result<()> {
        if name.len() > 227 || !name.is_ascii() {
            return err(format!("{name}: places in a package have 227 plain letters at most"));
        }
        let mut r = [0; ENTRY];
        r[..name.len()].copy_from_slice(name.as_bytes());
        r[228..230].copy_from_slice(&kind.to_le_bytes());
        r[230..232].copy_from_slice(&(name.len() as u16).to_le_bytes());
        r[232..240].copy_from_slice(&hash(name).to_le_bytes());
        r[240..248].copy_from_slice(&(size as u64).to_le_bytes());
        r[248..256].copy_from_slice(&(at as u64).to_le_bytes());
        if table.insert(hash(name), r).is_some() {
            return err(format!("{name} is in the mod twice"));
        }
        Ok(())
    };
    for (name, data) in files {
        let name = name.replace('/', "\\");
        for (i, _) in name.match_indices('\\') {
            folders.insert(name[..i].to_owned());
        }
        // The game sends these to the graphics card as they are.
        let open = name.to_lowercase().ends_with(".texturemips");
        let at = out.len();
        out.extend(data);
        if !open {
            cover(&mut out[at..]);
        }
        add(&name, if open { 0 } else { COVERED }, data.len(), at)?;
    }
    for folder in folders {
        add(&folder, FOLDER, 0, 0)?;
    }
    let size = TABLES[0] as usize;
    if table.len() > size / ENTRY {
        return err("The package has too many files");
    }
    let start = out.len();
    table.values().for_each(|r| out.extend(r));
    out.resize(start + size, 0);
    cover(&mut out[start..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packages_come_back() {
        let files: Files = vec![("content/cars/a/A.mesh".into(), vec![1, 2, 3, 4, 5, 6, 7, 8, 9]), ("content/cars/a/b.texturemips".into(), vec![7; 20])];
        let path = std::env::temp_dir().join(format!("torqsmith-{}.kspkg", std::process::id()));
        std::fs::write(&path, pack(&files).unwrap()).unwrap();
        let p = Package::open(&path).unwrap();
        assert_eq!(p.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["content\\cars\\a\\A.mesh", "content\\cars\\a\\b.texturemips"]);
        assert_eq!((p.read(&p.entries[0]).unwrap(), p.read(&p.entries[1]).unwrap()), (files[0].1.clone(), files[1].1.clone()));
        std::fs::write(&path, vec![5; 0x200_0100]).unwrap();
        assert!(Package::open(&path).is_err());
        std::fs::remove_file(path).unwrap();
        assert!(pack(&vec![("a".into(), Vec::new()), ("A".into(), Vec::new())]).is_err());
    }
}
