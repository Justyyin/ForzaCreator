//! The save of a player: C_ProfileData of FH6 after it was decrypted, or the folder of an FH2 save. Both hold settings,
//! progress, career and a database.
//! The layout follows the Forza Mod Tool by JXRDN and Draff. This module does not contain a decryption.

pub mod catalog;
pub mod early;
pub mod journal;
pub mod playlist;
#[cfg(test)]
mod progress_tests;
pub mod unlocks;

use crate::{
    Result, bxml, err,
    reader::Reader,
    revision::{self, Revision},
    xml::Node,
};
use std::path::{Path, PathBuf};

const MARKERS: [u32; 4] = [0x4A8B_F2B6, 0xB602_61FC, 0x986C_A5CB, 0xA9F1_F729];

/// A setting of the save
#[derive(Debug, Clone, PartialEq)]
pub struct Property {
    pub name: String,
    case: u8,
    kind: u32,
    raw: Vec<u8>,
    pub children: Vec<Property>,
}

#[derive(Debug, Clone, PartialEq)]
struct Record {
    name: String,
    serializer: String,
    data: Vec<u8>,
}

/// Balances that can be spent
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Balance {
    SkillPoints,
    Wheelspins,
    SuperWheelspins,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    sections: [Vec<u8>; 4],
    /// Settings, if this program understands all of them
    pub properties: Option<Vec<Property>>,
    after_properties: Vec<u8>,
    progress: Option<Node>,
    account: Option<u64>,
    records: Option<Vec<Record>>,
    /// The files of an FH2 save
    revision: Option<Revision>,
}

const KINDS: [&str; 18] = [
    "Bool", "UInt8", "UInt16", "UInt32", "UInt64", "Int8", "Int16", "Int32", "Int64", "Float32", "Float64", "Text", "Text", "Matrix",
    "Vector", "Group", "Group", "UInt32",
];
const GROUPS: [u32; 2] = [15, 16];

impl Property {
    /// `early`: FH2, which puts the name first
    fn read(r: &mut Reader, depth: usize, early: bool) -> Result<Self> {
        let (mut case, mut bits) = if early { (0, 0) } else { (r.u8()?, r.u32()?) };
        let length = r.u32()? as usize;
        let Ok(name) = String::from_utf8(r.bytes(length)?.to_vec()) else { return err("A setting has no readable name") };
        if early {
            (bits, case) = (r.u32()?, r.u8()?);
        }
        if depth > 64 || case > 1 || bits != 32 {
            return err("The settings of this save have another layout");
        }
        let kind = r.u32()?;
        let mut property = Self { name, case, kind, raw: Vec::new(), children: Vec::new() };
        let size = match kind {
            0 | 1 | 5 => 1,
            2 | 6 => 2,
            3 | 7 | 9 | 17 => 4,
            4 | 8 | 10 => 8,
            13 => 64,
            14 => 16,
            11 | 12 => {
                let count = r.u32()?;
                property.raw = count.to_le_bytes().to_vec();
                count as usize * if kind == 12 { 2 } else { 1 }
            }
            15 | 16 => {
                for _ in 0..r.u32()? {
                    property.children.push(Self::read(r, depth + 1, early)?);
                }
                return Ok(property);
            }
            _ => return err(format!("The setting {} has an unknown type", property.name)),
        };
        property.raw.extend(r.bytes(size)?);
        Ok(property)
    }

    fn write(&self, out: &mut Vec<u8>, early: bool) {
        let bits = 32u32.to_le_bytes();
        if !early {
            out.push(self.case);
            out.extend(bits);
        }
        out.extend((self.name.len() as u32).to_le_bytes());
        out.extend(self.name.as_bytes());
        if early {
            out.extend(bits);
            out.push(self.case);
        }
        out.extend(self.kind.to_le_bytes());
        if self.is_group() {
            out.extend((self.children.len() as u32).to_le_bytes());
            self.children.iter().for_each(|c| c.write(out, early));
        }
        out.extend(&self.raw);
    }

    pub fn is_group(&self) -> bool {
        GROUPS.contains(&self.kind)
    }
    pub fn kind(&self) -> &'static str {
        KINDS[self.kind as usize]
    }
    pub fn can_change(&self) -> bool {
        !self.is_group() && !matches!(self.kind, 13 | 14)
    }

    /// The value as text
    pub fn value(&self) -> String {
        macro_rules! number {
            ($t:ty) => {
                <[u8; size_of::<$t>()]>::try_from(&self.raw[..]).map(|b| <$t>::from_le_bytes(b).to_string()).unwrap_or_default()
            };
        }
        match self.kind {
            0 => (self.raw != [0]).to_string(),
            1 => number!(u8),
            2 => number!(u16),
            3 | 17 => number!(u32),
            4 => number!(u64),
            5 => number!(i8),
            6 => number!(i16),
            7 => number!(i32),
            8 => number!(i64),
            9 => number!(f32),
            10 => number!(f64),
            11 => String::from_utf8_lossy(&self.raw[4..]).into_owned(),
            12 => String::from_utf16_lossy(&self.raw[4..].as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect::<Vec<_>>()),
            13 | 14 => format!("{} numbers", self.raw.len() / 4),
            _ => format!("{} entries", self.children.len()),
        }
    }

    pub fn set(&mut self, text: &str) -> Result<()> {
        macro_rules! number {
            ($t:ty) => {
                match text.trim().parse::<$t>() {
                    Ok(v) => v.to_le_bytes().to_vec(),
                    Err(_) => return err(format!("\"{text}\" does not fit {} ({})", self.name, self.kind())),
                }
            };
        }
        self.raw = match self.kind {
            0 => match text.trim().to_lowercase().as_str() {
                "true" | "1" | "yes" => vec![1],
                "false" | "0" | "no" => vec![0],
                _ => return err("Enter true or false"),
            },
            1 => number!(u8),
            2 => number!(u16),
            3 | 17 => number!(u32),
            4 => number!(u64),
            5 => number!(i8),
            6 => number!(i16),
            7 => number!(i32),
            8 => number!(i64),
            9 => number!(f32),
            10 => number!(f64),
            11 => [&(text.len() as u32).to_le_bytes(), text.as_bytes()].concat(),
            12 => {
                let units: Vec<u16> = text.encode_utf16().collect();
                let mut raw = (units.len() as u32).to_le_bytes().to_vec();
                units.iter().for_each(|u| raw.extend(u.to_le_bytes()));
                raw
            }
            _ => return err(format!("{} cannot be changed", self.name)),
        };
        Ok(())
    }
}

/// The settings and what follows them, if this program can write them back the same
fn read_settings(data: &[u8], early: bool) -> (Option<Vec<Property>>, Vec<u8>) {
    let read = || -> Result<(Vec<Property>, Vec<u8>)> {
        let mut r = Reader::new(data);
        let count = r.u32()?;
        let list = (0..count).map(|_| Property::read(&mut r, 0, early)).collect::<Result<Vec<_>>>()?;
        let left = r.remaining();
        Ok((list, r.bytes(left)?.to_vec()))
    };
    let same = |(list, after): &(Vec<Property>, Vec<u8>)| {
        let mut out = (list.len() as u32).to_le_bytes().to_vec();
        list.iter().for_each(|p| p.write(&mut out, early));
        out.extend(after);
        out == data
    };
    read().ok().filter(same).map_or((None, Vec::new()), |(p, a)| (Some(p), a))
}

/// Number the game gives a name
fn name_hash(name: &str) -> u32 {
    let bytes = name.as_bytes().iter().chain(name.as_bytes());
    bytes.fold(0x1505u32, |h, b| h ^ u32::from(*b).wrapping_add(h >> 2).wrapping_add(h.wrapping_mul(32)))
}

fn read_records(data: &[u8], with_account: bool) -> Result<(Option<u64>, Vec<Record>)> {
    let mut r = Reader::new(data);
    let count = r.u32()?;
    let account = if with_account { Some(u64::from_le_bytes(r.bytes(8)?.try_into().expect("eight bytes"))) } else { None };
    let mut records = Vec::new();
    for i in 0..count {
        let mut text = || -> Result<String> {
            let length = r.u32()? as usize;
            Ok(String::from_utf8_lossy(r.bytes(length)?).into_owned())
        };
        let (name, serializer) = (text()?, text()?);
        if r.u32()? != name_hash(&format!("{name}{serializer}")) {
            return err("The career of this save has another layout");
        }
        let length = r.u32()? as usize;
        let data = r.bytes(length)?.to_vec();
        if r.u32()? != i {
            return err("The career of this save has another layout");
        }
        records.push(Record { name, serializer, data });
    }
    Ok((account, records))
}

fn write_records(account: Option<u64>, records: &[Record]) -> Vec<u8> {
    let mut out = (records.len() as u32).to_le_bytes().to_vec();
    out.extend(account.map(u64::to_le_bytes).into_iter().flatten());
    for (i, record) in records.iter().enumerate() {
        for text in [&record.name, &record.serializer] {
            out.extend((text.len() as u32).to_le_bytes());
            out.extend(text.as_bytes());
        }
        out.extend(name_hash(&format!("{}{}", record.name, record.serializer)).to_le_bytes());
        out.extend((record.data.len() as u32).to_le_bytes());
        out.extend(&record.data);
        out.extend((i as u32).to_le_bytes());
    }
    out
}

fn property<'a>(node: &'a mut Node, id: &str) -> Option<&'a mut Node> {
    let mut found = node.children.iter_mut().filter(|n| n.name == "property" && n.attribute("id") == Some(id));
    let first = found.next()?;
    if found.next().is_some() { None } else { Some(first) }
}

/// The entry of the progress that holds a balance: its value, and how many were bought
fn balance(progress: &mut Node, kind: Balance) -> Option<(&mut Node, i32)> {
    let key = if kind == Balance::SkillPoints { "CarPerkSaveState" } else { "TombolaState" };
    let is_entry = |n: &&mut Node| n.name == "map_element" && n.children.iter().any(|c| c.name == "key" && c.attribute("value") == Some(key));
    let holder = progress.children.iter_mut().find(is_entry)?.child_mut("value").filter(|v| v.attribute("type") == Some(key))?;
    let number = |n: &Node| n.attribute("value").and_then(|v| v.parse::<i32>().ok()).filter(|v| *v >= 0);
    if kind == Balance::SkillPoints {
        return property(holder, "CurrentSkillTokensTotal").map(|n| (n, 0));
    }
    let spins = property(holder, if kind == Balance::Wheelspins { "NormalSpinInfo" } else { "SuperSpinInfo" })?;
    let bought = number(property(spins, "NumSpinsPurchasedOfCurrentSpins")?)?;
    property(spins, "Spins").map(|n| (n, bought))
}

impl Profile {
    pub fn is_profile(data: &[u8]) -> bool {
        data.starts_with(&MARKERS[0].to_le_bytes())
    }

    pub fn parse(data: &[u8]) -> Result<Self> {
        if !Self::is_profile(data) {
            return err("This is not a decrypted save. Decrypt a copy of C_ProfileData with the original Forza Mod Tool on Windows first; ForzaCreator does not decrypt anything");
        }
        let mut r = Reader::new(data);
        let mut sections: [Vec<u8>; 4] = Default::default();
        for (section, marker) in sections.iter_mut().zip(MARKERS) {
            if r.u32()? != marker {
                return err("The save has another layout than that of FH6");
            }
            let length = r.u32()? as usize;
            *section = r.bytes(length)?.to_vec();
        }
        if r.remaining() > 0 || !sections[3].starts_with(b"SQLite format 3\0") {
            return err("The save has another layout than that of FH6");
        }
        let (properties, after_properties) = read_settings(&sections[0], false);
        // A part is only offered for changes if writing it gives the same bytes.
        let progress = bxml::parse(&sections[1]).ok().filter(|p| bxml::write(p).is_ok_and(|d| d == sections[1]));
        let career = [true, false].into_iter().filter_map(|a| read_records(&sections[2], a).ok()).find(|c| write_records(c.0, &c.1) == sections[2]);
        let (account, records) = career.map_or((None, None), |c| (c.0, Some(c.1)));
        Ok(Self { sections, properties, after_properties, progress, account, records, revision: None })
    }

    /// Opens a decrypted C_ProfileData, or an FH2 save by its folder or one of its files. Gives the place as well.
    pub fn open(path: &Path) -> Result<(PathBuf, Self)> {
        if !Revision::is_revision(path) {
            if path.is_dir() {
                return err("Choose the folder of an FH2 save that holds the file commit");
            }
            let data = std::fs::read(path).map_err(|e| crate::Error(format!("{}: {e}", path.display())))?;
            return Ok((path.to_owned(), Self::parse(&data)?));
        }
        let (folder, files) = Revision::open(path)?;
        let sections = files.sections()?;
        if !sections[3].starts_with(b"SQLite format 3\0") {
            return err("The save has another layout than that of FH2");
        }
        let (properties, after_properties) = read_settings(&sections[0], true);
        Ok((folder, Self { sections, properties, after_properties, progress: None, account: None, records: None, revision: Some(files) }))
    }

    /// FH2 saves are folders, those of FH6 single files.
    pub fn is_folder(&self) -> bool {
        self.revision.is_some()
    }

    /// Writes a new save: a folder for FH2, or a decrypted file for FH6.
    pub fn save(&self, path: &Path) -> Result<()> {
        let Some(files) = &self.revision else {
            return std::fs::write(path, self.write()?).map_err(|e| crate::Error(format!("{}: {e}", path.display())));
        };
        let mut sections = self.sections.clone();
        if let Some(settings) = self.settings_section() {
            sections[0] = settings;
        }
        files.export(&sections, path)
    }

    fn settings_section(&self) -> Option<Vec<u8>> {
        let list = self.properties.as_ref()?;
        let mut out = (list.len() as u32).to_le_bytes().to_vec();
        list.iter().for_each(|p| p.write(&mut out, self.is_folder()));
        out.extend(&self.after_properties);
        Some(out)
    }

    pub fn write(&self) -> Result<Vec<u8>> {
        let progress = self.progress.as_ref().map(bxml::write).transpose()?;
        let career = self.records.as_ref().map(|r| write_records(self.account, r));
        let changed = [self.settings_section(), progress, career, None];
        let mut out = Vec::new();
        for ((section, new), marker) in self.sections.iter().zip(changed).zip(MARKERS) {
            let data = new.unwrap_or_else(|| section.clone());
            out.extend(marker.to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            out.extend(data);
        }
        Ok(out)
    }

    /// The database with garage, parts and so on
    pub fn database(&self) -> &[u8] {
        &self.sections[3]
    }
    pub fn set_database(&mut self, data: Vec<u8>) -> Result<()> {
        if !data.starts_with(b"SQLite format 3\0") {
            return err("This is not a plain SQLite database");
        }
        self.sections[3] = data;
        Ok(())
    }

    /// A setting by its path, as in "Main/Credits"
    pub fn setting(&mut self, path: &str) -> Option<&mut Property> {
        let mut list = self.properties.as_mut()?;
        let mut parts = path.split('/').peekable();
        loop {
            let name = parts.next()?;
            let found = list.iter_mut().find(|p| p.name == name)?;
            if parts.peek().is_none() {
                return Some(found);
            }
            list = &mut found.children;
        }
    }

    /// The skill points are stored a second time in the career. They only change if both agree.
    fn skill_record(&mut self) -> Option<&mut Record> {
        let mut found = self.records.as_mut()?.iter_mut().filter(|r| r.name == "CarPerkSaveState" && r.serializer == "CarPerkSaveState");
        let record = found.next().filter(|r| r.data.len() >= 25 && r.data[..4] == [1, 0, 0, 0] && r.data[16] <= 1)?;
        if found.next().is_some() { None } else { Some(record) }
    }

    /// Where the progress of an FH2 save holds a balance
    fn early_balance(&self, kind: Balance) -> Option<std::ops::Range<usize>> {
        let state = std::str::from_utf8(&self.sections[1]).ok()?;
        match kind {
            Balance::SkillPoints => revision::number(state, "SkillsState", "CurrentSkillTokensTotal"),
            Balance::Wheelspins => revision::number(state, "TombolaState", "Spins"),
            Balance::SuperWheelspins => None,
        }
    }

    pub fn balance(&mut self, kind: Balance) -> Option<i32> {
        if self.is_folder() {
            let place = self.early_balance(kind)?;
            return std::str::from_utf8(&self.sections[1][place]).ok()?.parse().ok().filter(|v| *v >= 0);
        }
        let value = balance(self.progress.as_mut()?, kind)?.0.attribute("value")?.parse().ok().filter(|v| *v >= 0)?;
        let fits = kind != Balance::SkillPoints || self.skill_record().is_some_and(|r| r.data[12..16] == i32::to_le_bytes(value));
        fits.then_some(value)
    }

    pub fn set_balance(&mut self, kind: Balance, value: i32) -> Result<()> {
        if self.balance(kind).is_none() {
            return err("This save does not store the value in a known way");
        }
        if self.is_folder()
            && let Some(place) = self.early_balance(kind)
        {
            self.sections[1].splice(place, value.max(0).to_string().into_bytes());
            return Ok(());
        }
        let Some((node, bought)) = self.progress.as_mut().and_then(|p| balance(p, kind)) else { return err("The value is missing") };
        if value < bought {
            return err(format!("The value must be at least {bought}, the number that was bought"));
        }
        node.set("value", value.to_string());
        if kind == Balance::SkillPoints
            && let Some(record) = self.skill_record()
        {
            record.data[12..16].copy_from_slice(&value.to_le_bytes());
        }
        Ok(())
    }

    /// Parts of the career with their sizes
    pub fn career(&self) -> Vec<(&str, usize)> {
        self.records.iter().flatten().map(|r| (r.name.as_str(), r.data.len())).collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn sample() -> Vec<u8> {
        let leaf = |name: &str, kind: u32, raw: &[u8]| Property { name: name.into(), case: 0, kind, raw: raw.to_vec(), children: Vec::new() };
        let main = Property { children: vec![leaf("Credits", 17, &[1, 0, 0, 0]), leaf("Name", 12, &[1, 0, 0, 0, 65, 0]), leaf("Look", 14, &[0; 16])], ..leaf("Main", 15, &[]) };
        let node = |name: &str, id: &str, kind: &str| Node::new(name).with("id", id).with("type", kind);
        let int = |id: &str, v: &str| node("property", id, "int").with("value", v);
        let spins = |id: &str| {
            let mut n = node("property", id, "TombolaSpinTypeInfo");
            n.children = vec![int("Spins", "4"), int("NumSpinsPurchasedOfCurrentSpins", "2")];
            n
        };
        let entry = |key: &str, children: Vec<Node>| {
            let mut value = Node::new("value").with("type", key);
            value.children = children;
            let mut n = Node::new("map_element");
            n.children = vec![Node::new("key").with("value", key), value];
            n
        };
        let mut root = Node::new("map");
        root.children = vec![entry("TombolaState", vec![spins("NormalSpinInfo"), spins("SuperSpinInfo")]), entry("CarPerkSaveState", vec![int("CurrentSkillTokensTotal", "9")])];
        let mut perks = vec![0; 25];
        (perks[0], perks[12]) = (1, 9);
        let record = |name: &str, data: Vec<u8>| Record { name: name.into(), serializer: name.into(), data };
        let mut settings = 1u32.to_le_bytes().to_vec();
        main.write(&mut settings, false);
        settings.extend(b"tail");
        let career = write_records(Some(2_533_274_000_000_000), &[record("Other", vec![5; 7]), record("CarPerkSaveState", perks)]);
        let sections = [settings, bxml::write(&root).unwrap(), career, b"SQLite format 3\0rest".to_vec()];
        let mut out = Vec::new();
        for (data, marker) in sections.iter().zip(MARKERS) {
            out.extend(marker.to_le_bytes());
            out.extend((data.len() as u32).to_le_bytes());
            out.extend(data);
        }
        out
    }

    #[test]
    fn fh2_saves_are_changed() {
        let leaf = |name: &str, kind: u32, raw: &[u8]| Property { name: name.into(), case: 0, kind, raw: raw.to_vec(), children: Vec::new() };
        let main = Property { children: vec![leaf("Credits", 3, &[1, 0, 0, 0])], ..leaf("Main", 15, &[]) };
        let mut settings = 1u32.to_le_bytes().to_vec();
        main.write(&mut settings, true);
        let base = std::env::temp_dir().join(format!("forzacreator-fh2-{}", std::process::id()));
        let folder = base.join("revisions").join("0000000000000012");
        revision::tests::sample(&folder, &settings);
        // The newest revision is found from above, from a file and from the folder itself.
        for path in [base.clone(), folder.clone(), folder.join("commit"), folder.join("data").join("ProfileData")] {
            assert_eq!(Profile::open(&path).unwrap().0, folder);
        }
        let (_, mut save) = Profile::open(&folder).unwrap();
        let same = base.join("same");
        save.save(&same).unwrap();
        for file in ["commit", "data/ProfileData", "data/SaveState", "data/PlayerDatabase"] {
            assert_eq!(std::fs::read(same.join(file)).unwrap(), std::fs::read(folder.join(file)).unwrap(), "{file}");
        }
        assert!(save.save(&same).unwrap_err().to_string().contains("exists"));
        save.setting("Main/Credits").unwrap().set("5000000").unwrap();
        save.set_balance(Balance::SkillPoints, 900).unwrap();
        save.set_balance(Balance::Wheelspins, 1000).unwrap();
        assert!(save.balance(Balance::SuperWheelspins).is_none());
        save.save(&base.join("new")).unwrap();
        let (_, mut again) = Profile::open(&base.join("new")).unwrap();
        assert_eq!((again.setting("Main/Credits").unwrap().value().as_str(), again.balance(Balance::SkillPoints), again.balance(Balance::Wheelspins)), ("5000000", Some(900), Some(1000)));
        again.set_database([&b"SQLite format 3\0"[..], &[1; 100]].concat()).unwrap();
        assert!(again.save(&base.join("big")).unwrap_err().to_string().contains("room"));
        std::fs::write(folder.join("data/SaveState"), "x").unwrap();
        assert!(Profile::open(&folder).unwrap_err().to_string().contains("checksums"));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn saves_are_changed_in_both_places() {
        // The markers are the names of the sections.
        assert_eq!(["profile", "savestate", "binary", "database"].map(name_hash), MARKERS);
        let data = sample();
        if let Some(file) = std::env::var_os("FORZACREATOR_SAMPLE_SAVE") {
            std::fs::write(file, &data).unwrap();
        }
        let mut save = Profile::parse(&data).unwrap();
        assert_eq!(save.write().unwrap(), data);
        assert_eq!(save.setting("Main/Credits").unwrap().value(), "1");
        save.setting("Main/Credits").unwrap().set("999000").unwrap();
        assert!(save.setting("Main/Credits").unwrap().set("-1").is_err());
        save.setting("Main/Name").unwrap().set("Jörg").unwrap();
        assert!(save.setting("Main/Look").unwrap().set("1").is_err() && save.setting("Main/None").is_none());
        for (kind, value) in [(Balance::SkillPoints, 500), (Balance::Wheelspins, 77), (Balance::SuperWheelspins, 88)] {
            save.set_balance(kind, value).unwrap();
        }
        assert!(save.set_balance(Balance::Wheelspins, 1).is_err());
        let mut again = Profile::parse(&save.write().unwrap()).unwrap();
        assert_eq!(again.setting("Main/Name").unwrap().value(), "Jörg");
        assert_eq!([Balance::SkillPoints, Balance::Wheelspins, Balance::SuperWheelspins].map(|b| again.balance(b)), [Some(500), Some(77), Some(88)]);
        assert_eq!(again.career()[1].0, "CarPerkSaveState");
        assert_eq!(again, { let mut s = save; s.sections = again.sections.clone(); s });
        for cut in 0..data.len() {
            assert!(Profile::parse(&data[..cut]).is_err());
        }
    }
}
