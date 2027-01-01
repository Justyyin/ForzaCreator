//! Libraries a game uses for upscaling and frame generation: which there are, which version, and your own ones in their place.

use crate::{Error, Result, err, zip::Archive};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Beginning of the file name, what it does, and who makes the graphics cards for it
const KINDS: [(&str, &str, &str); 13] = [
    ("nvngx_dlssg", "Frame generation", "NVIDIA RTX 40 and newer"),
    ("nvngx_dlssd", "Ray reconstruction", "NVIDIA RTX"),
    ("nvngx_dlss", "Upscaling", "NVIDIA RTX"),
    ("sl.", "Link between the game and the NVIDIA libraries", "NVIDIA RTX"),
    ("amd_fidelityfx_framegen", "Frame generation", "All cards"),
    ("amd_fidelityfx_upscaler", "Upscaling", "All cards"),
    ("amd_fidelityfx", "Upscaling and frame generation", "All cards"),
    ("ffx_", "Upscaling", "All cards"),
    ("libxess_fg", "Frame generation", "Intel Arc and others"),
    ("libxess", "Upscaling", "Intel Arc and others"),
    ("libxell", "Shorter delay", "Intel Arc"),
    ("directml", "Calculations for upscaling", "All cards"),
    ("dstorage", "Loading from the disk", "All cards"),
];

/// Protection against cheats: with it a changed library can lock the player out.
const GUARDS: [&str; 9] = ["easyanticheat", "eac_launcher", "battleye", "beclient", "beservice", "vanguard", "xigncode", "nprotect", "equ8"];

#[derive(Clone, Debug, PartialEq)]
pub struct Library {
    pub path: PathBuf,
    pub what: &'static str,
    pub cards: &'static str,
    pub version: Option<[u16; 4]>,
}

fn kind(name: &str) -> Option<(&'static str, &'static str)> {
    let name = name.to_lowercase();
    KINDS.iter().find(|k| name.starts_with(k.0) && name.ends_with(".dll")).map(|k| (k.1, k.2))
}

/// The version in the resources of a Windows library
pub fn version(data: &[u8]) -> Option<[u16; 4]> {
    let at = data.windows(8).position(|w| w == [0xBD, 0x04, 0xEF, 0xFE, 0, 0, 1, 0])?;
    let word = |i: usize| data.get(at + i..at + i + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    Some([word(10)?, word(8)?, word(14)?, word(12)?])
}

/// Whether this is a library for 64-bit Windows
pub fn is_library(data: &[u8]) -> bool {
    let pe = data.get(60..64).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    data.starts_with(b"MZ") && data.get(pe..pe.saturating_add(6)) == Some(b"PE\0\0\x64\x86") && data.get(pe + 22..pe + 24).is_some_and(|b| b[1] & 0x20 != 0)
}

/// Everything in the folder of a game: its libraries, and signs of a protection against cheats
pub fn find(root: &Path) -> (Vec<Library>, Vec<String>) {
    let (mut out, mut guards) = (Vec::new(), Vec::new());
    let mut open = vec![(root.to_owned(), 0)];
    while let Some((folder, deep)) = open.pop() {
        for e in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            let (name, path) = (e.file_name().to_string_lossy().into_owned(), e.path());
            let small = name.to_lowercase();
            if GUARDS.iter().any(|g| small.contains(g)) {
                guards.push(name.clone());
            }
            match e.file_type() {
                // Links could lead in circles.
                Ok(t) if t.is_dir() && deep < 8 => open.push((path, deep + 1)),
                Ok(t) if t.is_file() => {
                    if let Some((what, cards)) = kind(&name) {
                        let version = std::fs::read(&path).ok().and_then(|d| version(&d));
                        out.push(Library { path, what, cards, version });
                    }
                }
                _ => {}
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    guards.sort();
    guards.dedup();
    (out, guards)
}

/// What was put into a game, so it can be taken out again
#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Record {
    /// File in the game, and the copy of the one that was there
    pub files: Vec<(PathBuf, Option<PathBuf>)>,
}

/// Puts files into the folder of a game. `keep` holds the copies and the record. If one fails, all are put back.
pub fn put(folder: &Path, files: &[(String, Vec<u8>)], keep: &Path) -> Result<usize> {
    let fail = |p: &Path, e: std::io::Error| Error(format!("{}: {e}", p.display()));
    std::fs::create_dir_all(keep).map_err(|e| fail(keep, e))?;
    let note = keep.join("record.json");
    let mut record: Record = std::fs::read(&note).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
    let before = record.files.len();
    let mut work = || -> Result<()> {
        for (name, data) in files {
            if name.split(['/', '\\']).any(|p| p == ".." || p.contains(':')) || name.starts_with(['/', '\\']) {
                return err(format!("{name} would leave the folder of the game"));
            }
            let to = folder.join(name.replace('\\', "/"));
            // The first original counts, also after a second change.
            if !record.files.iter().any(|f| f.0 == to) {
                let old = if to.exists() {
                    let copy = keep.join(format!("{}_{}", record.files.len(), to.file_name().unwrap_or_default().to_string_lossy()));
                    std::fs::copy(&to, &copy).map_err(|e| fail(&to, e))?;
                    Some(copy)
                } else {
                    None
                };
                record.files.push((to.clone(), old));
            }
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent).map_err(|e| fail(parent, e))?;
            }
            std::fs::write(&to, data).map_err(|e| fail(&to, e))?;
        }
        Ok(())
    };
    let result = work();
    std::fs::write(&note, serde_json::to_vec_pretty(&record).map_err(|e| Error(e.to_string()))?).map_err(|e| fail(&note, e))?;
    if let Err(e) = result {
        take_out(keep, before)?;
        return Err(e);
    }
    Ok(files.len())
}

/// Puts back what was there before, all but the first `stay` files.
pub fn take_out(keep: &Path, stay: usize) -> Result<usize> {
    let note = keep.join("record.json");
    let Ok(data) = std::fs::read(&note) else { return Ok(0) };
    let mut record: Record = serde_json::from_slice(&data).map_err(|e| Error(format!("{}: {e}", note.display())))?;
    let fail = |p: &Path, e: std::io::Error| Error(format!("{}: {e}", p.display()));
    let gone = record.files.split_off(stay.min(record.files.len()));
    for (to, old) in &gone {
        match old {
            Some(copy) => drop(std::fs::copy(copy, to).map_err(|e| fail(to, e))?),
            None if to.exists() => std::fs::remove_file(to).map_err(|e| fail(to, e))?,
            None => {}
        }
    }
    std::fs::write(&note, serde_json::to_vec_pretty(&record).map_err(|e| Error(e.to_string()))?).map_err(|e| fail(&note, e))?;
    Ok(gone.len())
}

/// The files of a package for pictures after the game has drawn them, such as color filters. Programs are left out.
pub fn package(path: &Path) -> Result<(Vec<(String, Vec<u8>)>, Vec<String>)> {
    let archive = Archive::open(path)?;
    let (mut files, mut left) = (Vec::new(), Vec::new());
    for e in &archive.entries {
        let name = e.name.replace('\\', "/");
        let small = name.to_lowercase();
        if name.ends_with('/') {
            continue;
        }
        if [".exe", ".bat", ".cmd", ".ps1", ".vbs", ".msi", ".reg", ".lnk", ".scr"].iter().any(|x| small.ends_with(x)) {
            left.push(name);
        } else {
            files.push((name, archive.extract(e)?));
        }
    }
    Ok((files, left))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(v: [u16; 4]) -> Vec<u8> {
        let mut d = vec![0; 256];
        d[..2].copy_from_slice(b"MZ");
        d[60] = 64;
        d[64..70].copy_from_slice(b"PE\0\0\x64\x86");
        d[87] = 0x20;
        d.extend([0xBD, 0x04, 0xEF, 0xFE, 0, 0, 1, 0]);
        for w in [v[1], v[0], v[3], v[2]] {
            d.extend(w.to_le_bytes());
        }
        d
    }

    #[test]
    fn libraries_are_changed_and_put_back() {
        assert!(is_library(&library([1, 2, 3, 4])) && !is_library(b"MZ") && !is_library(b"PK"));
        let root = std::env::temp_dir().join(format!("torqsmith-graphics-{}", std::process::id()));
        let game = root.join("game");
        std::fs::create_dir_all(game.join("bin/EasyAntiCheat")).unwrap();
        std::fs::write(game.join("bin/nvngx_dlss.dll"), library([3, 7, 10, 0])).unwrap();
        std::fs::write(game.join("bin/other.dll"), b"x").unwrap();
        let (found, guards) = find(&game);
        assert!(found.len() == 1 && found[0].version == Some([3, 7, 10, 0]) && found[0].what == "Upscaling" && guards == ["EasyAntiCheat"]);
        let keep = root.join("keep");
        for v in [[310, 1, 0, 0], [310, 2, 1, 0]] {
            put(&game.join("bin"), &[("nvngx_dlss.dll".into(), library(v)), ("new/a.ini".into(), b"a".to_vec())], &keep).unwrap();
            assert_eq!(find(&game).0[0].version, Some(v));
        }
        // A bad file changes nothing.
        assert!(put(&game.join("bin"), &[("b.txt".into(), Vec::new()), ("../evil.dll".into(), Vec::new())], &keep).is_err());
        assert!(!game.join("bin/b.txt").exists());
        assert_eq!(take_out(&keep, 0).unwrap(), 2);
        assert!(find(&game).0[0].version == Some([3, 7, 10, 0]) && !game.join("bin/new/a.ini").exists() && take_out(&keep, 0).unwrap() == 0);
        std::fs::remove_dir_all(root).unwrap();
    }
}
