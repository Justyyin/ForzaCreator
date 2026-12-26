//! Saves of FH2 as the Azimuth emulator stores them: a folder with the file "commit", which lists five files with
//! their checksums. They are not encrypted. The layout follows the Forza Mod Tool by JXRDN and Draff.

use crate::{Error, Result, err};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    ops::Range,
    path::{Path, PathBuf},
};

const SIGNATURE: &str = "Azimuth complete save revision v2";
const BINARY: &str = "BinarySaveState";
const DATABASE: &str = "PlayerDatabase";
const PROFILE: &str = "ProfileData";
const STATE: &str = "SaveState";
const VERSION: &str = "VersionFlags";
const FILES: [&str; 5] = [BINARY, DATABASE, PROFILE, STATE, VERSION];

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Revision {
    files: BTreeMap<String, Vec<u8>>,
}

fn io(path: &Path, e: std::io::Error) -> Error {
    Error(format!("{}: {e}", path.display()))
}

fn commit(files: &BTreeMap<String, Vec<u8>>) -> String {
    let lines = files.iter().map(|(name, data)| {
        let sum: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
        format!("{sum} {} {name}\n", data.len())
    });
    format!("{SIGNATURE}\nblobs {}\n{}", files.len(), lines.collect::<String>())
}

/// Takes the data out of the room reserved for it.
fn unwrap(file: &[u8]) -> Result<&[u8]> {
    let used = file.get(4..8).map(|b| u32::from_le_bytes(b.try_into().expect("four bytes")) as usize);
    let parts = used.filter(|_| file.starts_with(b"ssmc")).and_then(|u| file[8..].split_at_checked(u));
    match parts {
        Some((data, rest)) if rest.iter().all(|b| *b == 0) => Ok(data),
        _ => err("The save has another layout than that of FH2"),
    }
}

fn wrap(data: &[u8], old: &[u8]) -> Result<Vec<u8>> {
    if data.len() + 8 > old.len() {
        return err(format!("The changed data needs {} bytes, but this save only has room for {}", data.len(), old.len() - 8));
    }
    let mut out = b"ssmc".to_vec();
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    out.resize(old.len(), 0);
    Ok(out)
}

/// The folder that holds "commit": the given one, the one around it, or the newest revision below it
fn find(path: &Path) -> Option<PathBuf> {
    let folder = if path.is_dir() { path } else { path.parent()? };
    if let Some(found) = [Some(folder), folder.parent()].into_iter().flatten().find(|f| f.join("commit").is_file()) {
        return Some(found.to_owned());
    }
    let inner = folder.join("revisions");
    let list = std::fs::read_dir(if inner.is_dir() { &inner } else { folder }).ok()?;
    let number = |p: &Path| p.file_name()?.to_str().filter(|n| n.len() == 16).and_then(|n| u64::from_str_radix(n, 16).ok());
    list.flatten().map(|e| e.path()).filter_map(|p| Some((number(&p)?, p))).max_by_key(|p| p.0).map(|p| p.1).filter(|p| p.join("commit").is_file())
}

impl Revision {
    pub fn is_revision(path: &Path) -> bool {
        let known = path.is_dir() || path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n == "commit" || FILES.contains(&n));
        known && find(path).is_some()
    }

    /// Reads the files and gives the folder they are in.
    pub fn open(path: &Path) -> Result<(PathBuf, Self)> {
        let Some(folder) = find(path) else { return err("Choose the folder of an FH2 save that holds the file commit") };
        let list = folder.join("commit");
        let list = std::fs::read_to_string(&list).map_err(|e| io(&list, e))?.replace("\r\n", "\n");
        let mut files = BTreeMap::new();
        for name in FILES {
            let path = folder.join("data").join(name);
            files.insert(name.to_owned(), std::fs::read(&path).map_err(|e| io(&path, e))?);
        }
        if !list.starts_with(SIGNATURE) {
            return err("The save has another layout than that of FH2");
        }
        let sorted = |t: &str| {
            let mut lines: Vec<String> = t.trim_end().lines().map(str::to_lowercase).collect();
            lines.sort();
            lines
        };
        if sorted(&list) != sorted(&commit(&files)) {
            return err("The checksums in the file commit do not fit the save. It is damaged, or was changed by another program");
        }
        if files[VERSION] != [6, 0, 0, 0] {
            return err("This version of FH2 saves is not known");
        }
        Ok((folder, Self { files }))
    }

    /// Settings, progress, career and database
    pub fn sections(&self) -> Result<[Vec<u8>; 4]> {
        let state = &self.files[STATE];
        if std::str::from_utf8(state).is_err() {
            return err("The save has another layout than that of FH2");
        }
        Ok([unwrap(&self.files[PROFILE])?.to_vec(), state.clone(), self.files[BINARY].clone(), unwrap(&self.files[DATABASE])?.to_vec()])
    }

    /// Writes a new folder with "commit" and "data".
    pub fn export(&self, sections: &[Vec<u8>; 4], folder: &Path) -> Result<()> {
        let mut files = self.files.clone();
        let [profile, state, binary, database] = sections;
        files.insert(PROFILE.into(), wrap(profile, &self.files[PROFILE])?);
        files.insert(DATABASE.into(), wrap(database, &self.files[DATABASE])?);
        files.insert(STATE.into(), state.clone());
        files.insert(BINARY.into(), binary.clone());
        if folder.exists() {
            return err("This folder exists already. Choose a new name");
        }
        let data = folder.join("data");
        std::fs::create_dir_all(&data).map_err(|e| io(&data, e))?;
        for (name, content) in &files {
            let path = data.join(name);
            std::fs::write(&path, content).map_err(|e| io(&path, e))?;
        }
        let path = folder.join("commit");
        std::fs::write(&path, commit(&files)).map_err(|e| io(&path, e))
    }
}

/// Where the text of a tag has the value of an attribute
fn attribute(tag: &str, name: &str) -> Option<Range<usize>> {
    let start = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    Some(start..start + tag[start..].find('"')?)
}

/// The tags with this name and their places
fn tags<'a>(text: &'a str, name: &'a str) -> impl Iterator<Item = (usize, &'a str)> {
    text.match_indices(name).filter_map(move |(at, _)| {
        let end = text[at..].find('>')? + 1;
        text[at + name.len()..].starts_with(char::is_whitespace).then(|| (at, &text[at..at + end]))
    })
}

fn only<T>(mut list: impl Iterator<Item = T>) -> Option<T> {
    let first = list.next()?;
    if list.next().is_some() { None } else { Some(first) }
}

/// Place of a value in the progress: a property of the only object of a type, or of the one with an id
pub(crate) fn number(state: &str, object: &str, property: &str) -> Option<Range<usize>> {
    value(state, object, None, property)
}
pub(crate) fn value(state: &str, object: &str, id: Option<&str>, property: &str) -> Option<Range<usize>> {
    let is = |tag: &str, name: &str, value: &str| attribute(tag, name).is_some_and(|r| &tag[r] == value);
    let (start, tag) = only(tags(state, "<Object").filter(|t| is(t.1, "Type", object) && id.is_none_or(|id| is(t.1, "Id", id))))?;
    if tag.ends_with("/>") {
        return None;
    }
    let end = start + state[start..].find("</Object>")?;
    let (at, tag) = only(tags(&state[start..end], "<Property").filter(|t| is(t.1, "Name", property)))?;
    let value = attribute(tag, "Value")?;
    Some(start + at + value.start..start + at + value.end)
}
/// Ids of all objects of a type
pub(crate) fn ids<'a>(state: &'a str, object: &str) -> Vec<&'a str> {
    let tags = tags(state, "<Object").filter(|(_, t)| attribute(t, "Type").is_some_and(|r| &t[r] == object));
    tags.filter_map(|(_, t)| Some(&t[attribute(t, "Id")?])).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Writes the folder of a save.
    pub fn sample(folder: &Path, profile: &[u8]) {
        let state = "<ObjectDictionary>\r\n <Object Type=\"TombolaState\" Id=\"t\">\n  <Property Name=\"Spins\" Value=\"3\" />\n </Object>\n\
            <Object Type=\"Other\" Id=\"x\"/>\n<Object Type=\"SkillsState\" Id=\"skills\"><Property Name=\"CurrentSkillTokensTotal\" Value=\"12\"/></Object></ObjectDictionary>";
        let room = |data: &[u8], size: usize| {
            let mut out = b"ssmc".to_vec();
            out.extend((data.len() as u32).to_le_bytes());
            out.extend(data);
            out.resize(size, 0);
            out
        };
        let contents = [vec![1, 2, 3], room(b"SQLite format 3\0rest", 64), room(profile, profile.len() + 100), state.into(), vec![6, 0, 0, 0]];
        let files: BTreeMap<_, _> = FILES.map(str::to_owned).into_iter().zip(contents).collect();
        std::fs::create_dir_all(folder.join("data")).unwrap();
        files.iter().for_each(|(name, data)| std::fs::write(folder.join("data").join(name), data).unwrap());
        std::fs::write(folder.join("commit"), commit(&files)).unwrap();
    }

    #[test]
    fn numbers_are_found_in_the_right_object() {
        let text = r#"<A><Object Type="B" Id="1"><Property Name="N" Value="7"/></Object><Object Type="C"><Property Name="N" Value="8"/></Object></A>"#;
        assert_eq!(number(text, "C", "N").map(|r| &text[r]), Some("8"));
        assert!(number(text, "C", "M").is_none() && number(&text.replace("\"B\"", "\"C\""), "C", "N").is_none());
    }
}
