//! Archives of San Andreas (IMG, version 2): listing, extracting and rebuilding.

use crate::{Error, Result, err};
use std::{
    fs::File,
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

const SECTOR: u64 = 2048;

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub offset: u64,
    pub size: u64,
}

pub struct Img {
    pub path: PathBuf,
    pub entries: Vec<Entry>,
}

/// What a new archive does differently from the old one
#[derive(Clone, Debug)]
pub enum Change {
    /// Puts a file in, in place of one of the same name or as a new one
    Put(String, Vec<u8>),
    Remove(String),
    Rename(String, String),
}

pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() < 24 && name.bytes().all(|b| b.is_ascii_graphic() && !b"/\\:*?\"<>|".contains(&b))
}

impl Img {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = File::open(path)?;
        let length = file.metadata()?.len();
        let mut head = [0; 8];
        file.read_exact(&mut head)?;
        if &head[..4] != b"VER2" {
            return err("This is not an archive of San Andreas. Archives of GTA III and Vice City have another form");
        }
        let count = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
        if count as u64 * 32 + 8 > length {
            return err("The archive is damaged: its list of files is longer than the archive");
        }
        let mut list = vec![0; count * 32];
        file.read_exact(&mut list)?;
        let entries = list
            .as_chunks::<32>()
            .0
            .iter()
            .map(|e| {
                let word = |i: usize| u64::from(u16::from_le_bytes([e[i], e[i + 1]]));
                // The first size is the one for streaming; the other is mostly 0.
                let size = if word(4) != 0 { word(4) } else { word(6) };
                Entry { name: super::latin(&e[8..]), offset: u64::from(u32::from_le_bytes(e[..4].try_into().unwrap())) * SECTOR, size: size * SECTOR }
            })
            .collect();
        Ok(Self { path: path.into(), entries })
    }

    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name.eq_ignore_ascii_case(name))
    }

    pub fn read(&self, name: &str) -> Result<Vec<u8>> {
        let entry = self.find(name).ok_or_else(|| Error(format!("{name} is not in {}", self.path.display())))?;
        let mut file = File::open(&self.path)?;
        file.seek(SeekFrom::Start(entry.offset))?;
        let mut data = Vec::new();
        file.take(entry.size).read_to_end(&mut data)?;
        if (data.len() as u64) < entry.size {
            return err(format!("{name} reaches past the end of the archive"));
        }
        Ok(data)
    }

    /// Writes a new archive with the changes to `target`, without gaps. The old one is only read.
    pub fn rebuild(&self, changes: &[Change], target: &Path, progress: &dyn Fn(f32)) -> Result<()> {
        enum From<'a> {
            Old(&'a Entry),
            New(&'a [u8]),
        }
        let mut files: Vec<(String, From)> = self.entries.iter().map(|e| (e.name.clone(), From::Old(e))).collect();
        for change in changes {
            let at = |files: &[(String, From)], name: &str| files.iter().position(|f| f.0.eq_ignore_ascii_case(name));
            let missing = |name: &str| Error(format!("{name} is not in the archive"));
            match change {
                Change::Put(name, data) => {
                    if !valid_name(name) {
                        return err(format!("\"{name}\" is no name for a file in an archive. It may have 23 letters at most, and no spaces"));
                    }
                    match at(&files, name) {
                        Some(i) => files[i].1 = From::New(data),
                        None => files.push((name.clone(), From::New(data))),
                    }
                }
                Change::Remove(name) => {
                    let i = at(&files, name).ok_or_else(|| missing(name))?;
                    files.remove(i);
                }
                Change::Rename(name, new) => {
                    let i = at(&files, name).ok_or_else(|| missing(name))?;
                    if !valid_name(new) || at(&files, new).is_some_and(|k| k != i) {
                        return err(format!("\"{new}\" is taken or is no name for a file in an archive"));
                    }
                    files[i].0 = new.clone();
                }
            }
        }
        write_archive(files.len(), target, |i| {
            let (name, from) = &files[i];
            progress(i as f32 / files.len() as f32);
            let data = match from {
                From::New(data) => data.to_vec(),
                From::Old(e) => {
                    let mut file = File::open(&self.path)?;
                    file.seek(SeekFrom::Start(e.offset))?;
                    let mut data = Vec::new();
                    file.take(e.size).read_to_end(&mut data)?;
                    if (data.len() as u64) < e.size {
                        return err(format!("{name} reaches past the end of the archive"));
                    }
                    data
                }
            };
            Ok((name.clone(), data))
        })
    }
}

fn write_archive(count: usize, target: &Path, mut file: impl FnMut(usize) -> Result<(String, Vec<u8>)>) -> Result<()> {
    let mut out = BufWriter::new(File::create(target)?);
    let mut at = (8 + count as u64 * 32).div_ceil(SECTOR);
    out.write_all(&vec![0; (at * SECTOR) as usize])?;
    let mut list = b"VER2".to_vec();
    list.extend((count as u32).to_le_bytes());
    for i in 0..count {
        let (name, data) = file(i)?;
        let sectors = (data.len() as u64).div_ceil(SECTOR);
        let (Ok(start), Ok(size)) = (u32::try_from(at), u16::try_from(sectors)) else {
            return err(format!("{name} is too large. A file in an archive has 128 MB at most"));
        };
        list.extend(start.to_le_bytes());
        list.extend(size.to_le_bytes());
        list.extend([0; 2]);
        let mut field = [0u8; 24];
        field.iter_mut().zip(name.bytes().take(23)).for_each(|(a, b)| *a = b);
        list.extend(field);
        out.write_all(&data)?;
        out.write_all(&vec![0; (sectors * SECTOR) as usize - data.len()])?;
        at += sectors;
    }
    out.seek(SeekFrom::Start(0))?;
    out.write_all(&list)?;
    out.flush()?;
    Ok(())
}

/// A new archive from files
pub fn create(files: &[(String, Vec<u8>)], target: &Path) -> Result<()> {
    write_archive(files.len(), target, |i| Ok(files[i].clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archives_are_rebuilt_with_changes() {
        let folder = std::env::temp_dir().join(format!("torqsmith-img-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (old, new) = (folder.join("a.img"), folder.join("b.img"));
        create(&[("car.dff".into(), vec![1; 3000]), ("car.txd".into(), vec![2; 10]), ("old.ifp".into(), vec![3; 2048])], &old).unwrap();
        let img = Img::open(&old).unwrap();
        assert_eq!(img.entries[1], Entry { name: "car.txd".into(), offset: 3 * 2048, size: 2048 });
        let changes = [Change::Put("CAR.txd".into(), vec![9; 5000]), Change::Put("x.col".into(), vec![4]), Change::Remove("old.ifp".into()), Change::Rename("car.dff".into(), "van.dff".into())];
        img.rebuild(&changes, &new, &|_| {}).unwrap();
        let img = Img::open(&new).unwrap();
        assert_eq!(img.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["van.dff", "car.txd", "x.col"]);
        assert_eq!(&img.read("van.dff").unwrap()[..3000], &[1; 3000]);
        assert_eq!(&img.read("car.txd").unwrap()[..5000], &[9; 5000]);
        assert!(img.read("old.ifp").is_err());
        assert!(img.rebuild(&[Change::Put("much too long a name.dff".into(), vec![])], &old, &|_| {}).is_err());
        std::fs::write(&old, b"VER2\xFF\xFF\xFF\x7F").unwrap();
        assert!(Img::open(&old).is_err());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
