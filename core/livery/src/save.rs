//! Saves of the games from the Microsoft Store: a folder with containers.index, which lists containers with
//! files of random names. A new livery or vinyl group is added; nothing that is there is changed.
//! Saves of the emulator Azimuth are opened here too.

use crate::{Error, Result, azimuth, create::{Game, Header, game, header}, err};
use std::path::{Path, PathBuf};

const TITLES: [(&str, &str); 7] = [
    ("FM5", "A72E0E3DCE314AE089B8741C625AB197"),
    ("FH2", "788F0100A4BC46C3B19BD1001A96545B"),
    ("FM6", "417D0100B23041CF975D3EAA64F9397E"),
    ("FH3", "1902010095754C2B99163D664CE1DFAB"),
    ("FM7", "000000000000000000000000772F15B8"),
    ("FH4", "000000000000000000000000765B6743"),
    ("FH5", "0000000000000000000000007900C3C7"),
];
const CONFLICT: u32 = 16;
const UPLOADED: u32 = 1;
const ENTRY: usize = 45;

/// A save folder
#[derive(Debug, Clone)]
pub struct Save {
    pub folder: PathBuf,
    pub game: &'static Game,
    pub creator: [u8; 8],
    /// The save belongs to the emulator Azimuth and has no index.
    pub azimuth: bool,
    index: Vec<u8>,
    /// Place of the time in the index
    time: usize,
    /// Names with the places of their entries
    pub names: Vec<(String, usize)>,
}

/// An asset in a save
#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub container: String,
    pub title: String,
    pub livery: bool,
    pub file: PathBuf,
    pub header: Option<PathBuf>,
}

pub struct New<'a> {
    pub name: &'a str,
    pub livery: bool,
    /// C_livery or C_group
    pub artwork: &'a [u8],
    pub layers: u32,
    pub car: u32,
    /// Draws the thumbnail in a size as PNG
    pub thumbnail: &'a dyn Fn([u32; 2]) -> Result<Vec<u8>>,
    pub date: [u16; 6],
    /// Seconds since 1970
    pub seconds: u64,
    pub random: &'a mut dyn FnMut() -> [u8; 16],
}

struct Cursor<'a> {
    data: &'a [u8],
    at: usize,
}
impl Cursor<'_> {
    fn take(&mut self, count: usize) -> Result<&[u8]> {
        let part = self.at.checked_add(count).and_then(|end| self.data.get(self.at..end)).ok_or_else(|| Error("The save is damaged".into()))?;
        self.at += count;
        Ok(part)
    }
    fn number(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("four bytes")))
    }
    fn text(&mut self) -> Result<String> {
        let count = self.number()? as usize;
        let units: Vec<u16> = self.take(count.min(1 << 20) * 2)?.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
        Ok(String::from_utf16_lossy(&units))
    }
}

/// Name of a file or folder for a number in the index
fn file_name(id: &[u8]) -> String {
    let order = [3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15];
    order.iter().map(|i| format!("{:02X}", id[*i])).collect()
}

fn text(out: &mut Vec<u8>, text: &str) {
    let units: Vec<u16> = text.encode_utf16().collect();
    out.extend((units.len() as u32).to_le_bytes());
    units.iter().for_each(|u| out.extend(u.to_le_bytes()));
}

fn io(path: &Path, e: std::io::Error) -> Error {
    Error(format!("{}: {e}", path.display()))
}

impl Save {
    /// Opens the folder with containers.index, or that file, or the folder of a player in Azimuth.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(found) = azimuth::find(path) {
            let (folder, game, creator) = found?;
            return Ok(Self { folder, game, creator, azimuth: true, index: Vec::new(), time: 0, names: Vec::new() });
        }
        let folder = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
        let file = folder.join("containers.index");
        let index = std::fs::read(&file).map_err(|_| Error("Choose the folder of the save that holds containers.index, or the User_ folder of Azimuth".into()))?;
        let name = folder.canonicalize().map_err(|e| io(folder, e))?.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let (owner, title) = name.split_once('_').ok_or_else(|| Error("The folder needs its original name: the number of the account, _ and the number of the game".into()))?;
        let code = TITLES.iter().find(|t| t.1.eq_ignore_ascii_case(title)).map(|t| t.0);
        let Some(game) = code.and_then(game) else { return err("This is not the save of a Forza game this program knows") };
        let owner = Some(owner).filter(|o| o.len() == 16).and_then(|o| u64::from_str_radix(o, 16).ok()).filter(|o| *o != 0);
        let Some(owner) = owner else { return err("The name of the folder does not start with the number of the account") };
        let mut c = Cursor { data: &index, at: 0 };
        if c.number()? != 14 {
            return err("This version of saves is not known");
        }
        let count = c.number()?;
        c.number()?;
        c.text()?;
        let time = c.at;
        c.take(12)?;
        c.text()?;
        c.take(8)?;
        let mut names = Vec::new();
        for _ in 0..count {
            let at = c.at;
            let name = c.text()?;
            c.text()?;
            c.text()?;
            c.take(ENTRY)?;
            names.push((name, at));
        }
        if c.at != index.len() {
            return err("The save holds data this program does not know");
        }
        Ok(Self { folder: folder.to_owned(), game, creator: owner.to_le_bytes(), azimuth: false, index, time, names })
    }

    fn flags(&self) -> u32 {
        u32::from_le_bytes(self.index[self.time + 8..self.time + 12].try_into().expect("four bytes"))
    }

    /// Liveries and vinyl groups in the save
    pub fn assets(&self) -> Vec<Asset> {
        if self.azimuth {
            return azimuth::assets(&self.folder);
        }
        let read = |(name, at): &(String, usize)| -> Result<Option<Asset>> {
            let mut c = Cursor { data: &self.index, at: *at };
            (0..3).try_for_each(|_| c.text().map(drop))?;
            let version = c.take(1)?[0];
            c.number()?;
            let folder = self.folder.join(file_name(c.take(16)?));
            let list = std::fs::read(folder.join(format!("container.{version}"))).map_err(|e| io(&folder, e))?;
            let files: Vec<(String, PathBuf)> = list.get(8..).unwrap_or(&[]).as_chunks::<160>().0.iter().map(|e| {
                let units: Vec<u16> = e[..128].as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).take_while(|u| *u != 0).collect();
                (String::from_utf16_lossy(&units).to_lowercase(), folder.join(file_name(&e[144..160])))
            }).collect();
            let find = |name: &str| files.iter().find(|f| f.0 == name).map(|f| f.1.clone());
            let header = find("header");
            let title = header.as_ref().and_then(|h| std::fs::read(h).ok()).and_then(|h| crate::game::header_name(&h));
            let livery = find("c_livery");
            let is_livery = livery.is_some();
            Ok(livery.or_else(|| find("c_group")).map(|file| Asset {
                container: name.clone(), title: title.unwrap_or_else(|| name.clone()), livery: is_livery, file, header,
            }))
        };
        // A container that cannot be read does not hide the others.
        self.names.iter().filter_map(|n| read(n).ok().flatten()).collect()
    }

    fn add_to_azimuth(&self, new: New) -> Result<PathBuf> {
        if !new.livery {
            return err(format!("Vinyl groups cannot be written for {}, only liveries of cars", self.game.code));
        }
        check(new.artwork, self, new.car)?;
        let id = (new.random)();
        let head = header(self.game, &Header { name: new.name, layers: new.layers, car: Some(new.car), creator: self.creator, date: new.date, id });
        let picture = (new.thumbnail)([816, 459])?;
        let files = vec![("C_livery", new.artwork.to_vec()), ("header", head), ("bigThumb.png", picture.clone()), ("smallThumb.png", picture)];
        azimuth::add(&self.folder, new.car, digits(new.date), files)
    }

    /// Adds a new asset. Returns the folder with the copy of the old index, or the new folder in a save of Azimuth.
    pub fn add(&self, new: New) -> Result<PathBuf> {
        if self.azimuth {
            return self.add_to_azimuth(new);
        }
        if !matches!(self.game.code, "FH3" | "FH4" | "FH5" | "FM7") {
            return err(format!("Saves of {} can be read, but not written", self.game.code));
        }
        if !new.livery && !matches!(self.game.code, "FH4" | "FH5") {
            return err("Vinyl groups can be written into saves of FH4 and FH5");
        }
        if self.flags() & CONFLICT != 0 {
            return err("The save has a conflict with the cloud. Start the game once and solve it there first");
        }
        let file = self.folder.join("containers.index");
        let unchanged = || std::fs::read(&file).is_ok_and(|now| now == self.index);
        if !unchanged() {
            return err("The save has changed since it was opened. Open it again");
        }
        if new.livery {
            check(new.artwork, self, new.car)?;
        }
        let id = (new.random)();
        let head = header(self.game, &Header { name: new.name, layers: new.layers, car: new.livery.then_some(new.car), creator: self.creator, date: new.date, id });
        let sizes: &[(&str, [u32; 2])] = match (new.livery, self.game.code) {
            (false, _) => &[("thumb.png", [256, 256])],
            (true, "FH5") => &[("bigThumb.png", [670, 376]), ("smallThumb.png", [328, 328])],
            (true, "FM7") => &[("bigThumb.png", [816, 459]), ("smallThumb.png", [192, 108])],
            (true, _) => &[("bigThumb.png", [816, 459]), ("smallThumb.png", [224, 126])],
        };
        let mut blobs: Vec<(&str, Vec<u8>)> = vec![(if new.livery { "C_livery" } else { "C_group" }, new.artwork.to_vec())];
        for (i, (name, size)) in sizes.iter().enumerate() {
            blobs.push((name, (new.thumbnail)(*size)?));
            if i == 0 {
                blobs.push(("header", head.clone()));
            }
        }
        if !new.livery {
            blobs.swap(1, 2);
        }

        // Everything is written into a folder the index does not know yet.
        let folder_id = (new.random)();
        let folder = self.folder.join(file_name(&folder_id));
        std::fs::create_dir(&folder).map_err(|e| io(&folder, e))?;
        let undo = |e: Error| {
            let _ = std::fs::remove_dir_all(&folder);
            e
        };
        let mut list = 4u32.to_le_bytes().to_vec();
        list.extend((blobs.len() as u32).to_le_bytes());
        for (name, data) in &blobs {
            let id = (new.random)();
            let start = list.len();
            name.encode_utf16().for_each(|u| list.extend(u.to_le_bytes()));
            list.resize(start + 144, 0);
            list.extend(id);
            let path = folder.join(file_name(&id));
            std::fs::write(&path, data).map_err(|e| undo(io(&path, e)))?;
        }
        std::fs::write(folder.join("container.1"), list).map_err(|e| undo(io(&folder, e)))?;

        let index = self.index_with(&new, &folder_id, blobs.iter().map(|b| b.1.len() as u64).sum());
        let stamp = new.date.map(|v| format!("{v:02}")).concat();
        let backup = self.folder.with_file_name(format!("{}-backup-{stamp}", self.folder.file_name().unwrap_or_default().to_string_lossy()));
        std::fs::create_dir_all(&backup).and_then(|()| std::fs::write(backup.join("containers.index"), &self.index)).map_err(|e| undo(io(&backup, e)))?;
        if !unchanged() {
            return Err(undo(Error("The save was changed by another program. Nothing was added".into())));
        }
        let part = self.folder.join("containers.index.new");
        std::fs::write(&part, index).and_then(|()| std::fs::rename(&part, &file)).map_err(|e| {
            let _ = std::fs::remove_file(&part);
            undo(io(&file, e))
        })?;
        Ok(backup)
    }

    fn index_with(&self, new: &New, folder: &[u8; 16], size: u64) -> Vec<u8> {
        let prefix = if new.livery { format!("Livery_{:04}_", new.car) } else { "LayerGroup_0000_".into() };
        let digits = digits(new.date);
        let taken = |n: &str| self.names.iter().any(|k| k.0.eq_ignore_ascii_case(n));
        let name = (0..).map(|i| format!("{prefix}{}", digits + i)).find(|n| !taken(n)).expect("endless");
        let before = u64::from_le_bytes(self.index[self.time..self.time + 8].try_into().expect("eight bytes"));
        // Windows counts tenths of microseconds since 1601.
        let time = ((new.seconds + 11_644_473_600) * 10_000_000).max(before.saturating_add(1));
        let mut entry = Vec::new();
        text(&mut entry, &name);
        text(&mut entry, &name);
        text(&mut entry, "");
        entry.push(1);
        entry.extend(5u32.to_le_bytes());
        entry.extend(folder);
        [time, 0, size].iter().for_each(|v| entry.extend(v.to_le_bytes()));
        let lower = name.to_lowercase();
        let next = self.names.iter().filter(|n| n.0.to_lowercase() > lower).min_by_key(|n| n.0.to_lowercase());
        let at = next.map_or(self.index.len(), |n| n.1);
        let mut index = self.index.clone();
        index.splice(at..at, entry);
        index[4..8].copy_from_slice(&(self.names.len() as u32 + 1).to_le_bytes());
        index[self.time..self.time + 8].copy_from_slice(&time.to_le_bytes());
        index[self.time + 8..self.time + 12].copy_from_slice(&(self.flags() & !UPLOADED).to_le_bytes());
        index
    }
}

/// The date as one number, as the games use it in names
fn digits([y, m, d, h, min, s]: [u16; 6]) -> u64 {
    [m, d, h, min, s].iter().fold(u64::from(y), |all, v| all * 100 + u64::from(*v))
}

fn check(artwork: &[u8], save: &Save, car: u32) -> Result<()> {
    let project = crate::car::open(artwork, None)?;
    let Some(livery) = &project.livery else { return err("This is not the livery of a car") };
    let raw = &livery.0.raw;
    let number = |at: usize| raw.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().expect("four bytes")));
    if number(4) != Some(1) || number(29) != Some(save.game.livery) {
        return err(format!("The livery was made for another game than {}", save.game.code));
    }
    if livery.0.car != car || raw.get(33..41) != Some(&save.creator[..]) {
        return err("The livery belongs to another car or account");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Layer, create, game as group};

    fn random() -> impl FnMut() -> [u8; 16] {
        let mut n = 0u8;
        move || {
            n += 1;
            std::array::from_fn(|i| n.wrapping_mul(31).wrapping_add(i as u8 * 7))
        }
    }

    #[test]
    fn liveries_and_groups_are_added_to_a_save() {
        for code in ["FH5", "FH4", "FH3", "FM7"] {
            let title = TITLES.iter().find(|t| t.0 == code).unwrap().1;
            let base = std::env::temp_dir().join(format!("forzacreator-save-{code}-{}", std::process::id()));
            let folder = base.join(format!("0009000012345678_{title}"));
            std::fs::create_dir_all(&folder).unwrap();
            let mut index = 14u32.to_le_bytes().to_vec();
            index.extend([0; 8]);
            text(&mut index, "Microsoft.Game");
            index.extend(5u64.to_le_bytes());
            index.extend(3u32.to_le_bytes());
            text(&mut index, "id");
            index.extend([0; 8]);
            std::fs::write(folder.join("containers.index"), &index).unwrap();

            let mut random = random();
            let png = |size: [u32; 2]| Ok(format!("PNG {size:?}").into_bytes());
            let save = Save::open(&folder).unwrap();
            assert_eq!((save.game.code, save.assets().len(), save.creator), (code, 0, 0x0009_0000_1234_5678u64.to_le_bytes()));
            let mut project = create::livery(save.game, 3456, save.creator).unwrap();
            if let crate::Kind::Group(sides) = &mut project.root.kind {
                sides[2].kind = crate::Kind::Group(vec![Layer::shape(101, [1, 2, 3, 255])]);
            }
            let file = project.livery.as_ref().unwrap().0.write(&project).unwrap();
            let mut add = |save: &Save, name: &str, livery, artwork: &[u8], car| {
                save.add(New { name, livery, artwork, layers: 1, car, thumbnail: &png, date: [2026, 12, 25, 10, 11, 12], seconds: 1_798_193_472, random: &mut random })
            };
            assert!(add(&save, "x", true, &file, 1).unwrap_err().0.contains("another car"));
            let backup = add(&save, "Zebra", true, &file, 3456).unwrap();
            assert_eq!(std::fs::read(backup.join("containers.index")).unwrap(), index);
            // The old state of the save is not written over the new one.
            assert!(add(&save, "Zebra", true, &file, 3456).unwrap_err().0.contains("changed"));
            let save = Save::open(&folder).unwrap();
            assert_eq!(save.flags(), 2);
            add(&save, "Again", true, &file, 3456).unwrap();
            let save = Save::open(&folder).unwrap();
            let found = save.assets();
            assert_eq!(found.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Zebra", "Again"]);
            assert_eq!(save.names[1].0, "Livery_3456_20261225101113");
            assert_eq!(std::fs::read(&found[0].file).unwrap(), file);
            let artwork = group::write(&Project2::one()).unwrap();
            let result = add(&save, "Star", false, &artwork, 0);
            assert_eq!(result.is_ok(), matches!(code, "FH4" | "FH5"), "{code}");
            std::fs::remove_dir_all(base).unwrap();
        }
    }

    #[test]
    fn liveries_are_added_to_saves_of_azimuth() {
        for (code, title) in [("FH2", "1A96545B"), ("FH3", "4CE1DFAB"), ("FM5", "7B35D917"), ("FM6", "64F9397E")] {
            let base = std::env::temp_dir().join(format!("forzacreator-azimuth-{code}-{}", std::process::id()));
            let slot = base.join("titles").join(title).join("saves").join("player-1");
            let player = slot.join("User_9000012345678");
            std::fs::create_dir_all(player.join("revisions")).unwrap();
            for path in [&player, &slot, &player.join("revisions")] {
                assert_eq!(Save::open(path).unwrap().creator, 0x0009_0000_1234_5678u64.to_le_bytes());
            }
            let save = Save::open(&player).unwrap();
            assert_eq!((save.game.code, save.assets().len()), (code, 0));
            let mut project = create::livery(save.game, 3456, save.creator).unwrap();
            if let crate::Kind::Group(sides) = &mut project.root.kind {
                sides[2].kind = crate::Kind::Group(vec![Layer::shape(101, [1, 2, 3, 255])]);
            }
            let file = project.livery.as_ref().unwrap().0.write(&project).unwrap();
            let mut random = random();
            let png = |size: [u32; 2]| Ok(format!("PNG {size:?}").into_bytes());
            let mut add = |name: &str, livery, car| {
                save.add(New { name, livery, artwork: &file, layers: 1, car, thumbnail: &png, date: [2026, 12, 25, 10, 11, 12], seconds: 0, random: &mut random })
            };
            assert!(add("x", true, 1).is_err() && add("x", false, 0).is_err());
            let folder = add("Zebra", true, 3456).unwrap();
            assert!(folder.ends_with("Livery_3456_20261225101112"));
            assert!(add("Again", true, 3456).unwrap().ends_with("Livery_3456_20261225101113"));
            let commit = std::fs::read_to_string(folder.join("revisions/0000000000000001/commit")).unwrap();
            let names: Vec<_> = commit.lines().skip(2).map(|l| l.rsplit(' ').next().unwrap()).collect();
            assert_eq!(names, ["C_livery", "bigThumb.png", "header", "smallThumb.png"]);
            let found = save.assets();
            assert_eq!(found.iter().map(|a| a.title.as_str()).collect::<Vec<_>>(), ["Zebra", "Again"]);
            assert_eq!(std::fs::read(&found[0].file).unwrap(), file);
            assert_eq!(std::fs::read_dir(&slot).unwrap().count(), 3);
            std::fs::remove_dir_all(base).unwrap();
        }
    }

    struct Project2;
    impl Project2 {
        fn one() -> crate::Project {
            crate::Project { root: Layer::group("Project", vec![Layer::shape(108, [9, 9, 9, 255])]), ..Default::default() }
        }
    }
}
