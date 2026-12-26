//! Changes to the progress of an FH6 save: experience, horns, emotes, clothing, phrases, badges and roads.
//! The layouts follow the Forza Mod Tool by JXRDN and Draff. A part that looks different is refused, never guessed.

use super::{Node, Profile, Property, Record, catalog::*};
use crate::{Result, err};
use std::{collections::HashSet, ops::Range};

pub(super) fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().expect("four bytes")))
}
pub(super) fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    b.get(at..at + 8).map(|b| u64::from_le_bytes(b.try_into().expect("eight bytes")))
}
pub(super) fn put32(b: &mut [u8], at: usize, value: u32) {
    b[at..at + 4].copy_from_slice(&value.to_le_bytes());
}
pub(super) fn put64(b: &mut [u8], at: usize, value: u64) {
    b[at..at + 8].copy_from_slice(&value.to_le_bytes());
}
/// Microseconds since 1970, as the game stores times
pub fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros() as u64)
}

/// Things that can be unlocked
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Items {
    Horns,
    Emotes,
    Clothing,
    Phrases,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub id: u64,
    pub name: String,
    pub group: String,
    pub unlocked: bool,
}

/// Where a record keeps its list of numbers
struct List {
    /// Place of the count, and of the entries behind it
    count: usize,
    entries: Range<usize>,
    step: usize,
    owned: Vec<u64>,
}

const HIDDEN_CLOTHING: [u64; 2] = [0x0710_CA5E_5431_2B16, 0xF9FC_C4F1_6FBE_87D4];

fn list(kind: Items, b: &[u8]) -> Option<List> {
    let read = |count: usize, step: usize, tail: usize| {
        let number = u32_at(b, count)? as usize;
        let entries = count + 4..(count + 4).checked_add(number.checked_mul(step)?)?;
        let owned: Vec<u64> = (0..number).map(|i| u64_at(b, count + 4 + i * step)).collect::<Option<_>>()?;
        let unique = owned.iter().collect::<HashSet<_>>().len() == number && !owned.contains(&0);
        (number <= 100_000 && unique && entries.end + tail == b.len()).then_some(List { count, entries, step, owned })
    };
    match kind {
        Items::Horns => {
            let found = read(13, 8, 0)?;
            (u32_at(b, 0)? == 1 && b[4] == 1 && found.owned.contains(&u64_at(b, 5)?)).then_some(found)
        }
        Items::Emotes => {
            let found = read(28, 8, 0)?;
            (u32_at(b, 0)? == 0).then_some(found)
        }
        Items::Phrases => {
            let contexts = u32_at(b, 4)? as usize;
            if u32_at(b, 0)? != 0 || !(11..=12).contains(&contexts) || !(0..contexts).all(|i| u32_at(b, 8 + i * 56 + 4) == Some(4)) {
                return None;
            }
            read(8 + contexts * 56, 8, 0)
        }
        Items::Clothing => {
            let slots = u32_at(b, 4)? as usize;
            if u32_at(b, 0)? != 3 || !(1..=64).contains(&slots) {
                return None;
            }
            let found = read(8 + slots * 16 + 1, 10, 1)?;
            let flags = b[found.entries.clone()].as_chunks::<10>().0.iter().all(|e| e[8] <= 1 && e[9] <= 1);
            (flags && found.owned.is_sorted() && b[b.len() - 1] <= 1).then_some(found)
        }
    }
}

impl Items {
    pub const ALL: [(Self, &'static str); 4] = [(Self::Horns, "Horns"), (Self::Emotes, "Emotes"), (Self::Clothing, "Clothing"), (Self::Phrases, "Phrases")];

    fn record(self) -> (&'static str, &'static str) {
        match self {
            Self::Horns => ("CarHornSaveState", "CarHornSaveState"),
            Self::Emotes => ("EmoteSaveState", "EmoteSaveState"),
            Self::Clothing => ("CharacterCustomisation", "CharacterCustomisationState"),
            Self::Phrases => ("QuickChatSaveState", "QuickChatSaveState"),
        }
    }

    /// Everything the game has, with the group it is in
    fn all(self) -> Vec<(u64, String, String)> {
        let c = catalog();
        match self {
            Self::Horns => c.horns.iter().map(|h| (h.0, h.1.clone(), ["Car", "Melody", "Sound"][usize::from(h.2.min(2))].into())).collect(),
            Self::Emotes => c.emotes.iter().map(|e| (e.0, e.1.clone(), String::new())).collect(),
            Self::Clothing => c.clothing.iter().filter(|i| !HIDDEN_CLOTHING.contains(&i.0)).map(|i| (i.0, i.1.clone(), place_on_body(&i.2))).collect(),
            Self::Phrases => c.phrases.iter().map(|p| (p.0, p.1.clone(), if p.2 { "Journal reward".into() } else { String::new() })).collect(),
        }
    }
}

/// "UpperBodyLayer1" as "Upper Body Layer 1"
fn place_on_body(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if !out.is_empty() && (c.is_uppercase() || c.is_numeric()) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// A level of the driver: number, prestige, points in the level, and points it needs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Level {
    pub number: u32,
    pub prestige: u32,
    pub into: u32,
    pub needs: Option<u32>,
}

const LEVELS: [u32; 11] = [199, 299, 399, 499, 599, 749, 849, 899, 999, 1499, 2999];

pub fn driver_level(points: u32) -> Level {
    let mut left = u64::from(points);
    for (prestige, count) in LEVELS.into_iter().enumerate() {
        let rate = if prestige == 0 { 15_000 } else { 30_000 };
        let prestige = prestige as u32;
        let top = u64::from(count - 1) * rate;
        if prestige as usize == LEVELS.len() - 1 && left >= top {
            return Level { number: count, prestige, into: (left - top) as u32, needs: None };
        }
        if left < top + rate {
            return Level { number: 1 + (left / rate) as u32, prestige, into: (left % rate) as u32, needs: Some(rate as u32) };
        }
        left -= top + rate;
    }
    unreachable!("the last prestige has no end")
}

/// The first points of a level of a prestige
pub fn driver_points(prestige: u32, number: u32) -> u32 {
    let before: u64 = LEVELS.iter().take(prestige as usize).enumerate().map(|(i, n)| u64::from(*n) * if i == 0 { 15_000 } else { 30_000 }).sum();
    let rate = if prestige == 0 { 15_000 } else { 30_000 };
    u32::try_from(before + u64::from(number.saturating_sub(1)) * rate).unwrap_or(u32::MAX)
}

pub fn online_level(points: u32) -> Level {
    let steps = &catalog().online;
    let at = steps.partition_point(|s| *s <= points).max(1) - 1;
    Level { number: at as u32, prestige: 0, into: points - steps[at], needs: steps.get(at + 1).map(|n| n - steps[at]) }
}

const CAREER: &str = "CurrencyBucket_CareerXP_";
const ONLINE: &str = "CurrencyBucket_HorizonOpenXP_HorizonOpenXP";
const ONLINE_COPY: &str = "CompareStats/OnlineXP";
const DRIVER: [&str; 3] = ["Main/XP", "Main/TotalSkills", "CompareStats/WristbandLevel"];
const ROADS: (&str, &str, &str) = ("RoadDiscoveryBrio", "RoadDiscoveryState", "CompareStats/RoadsDiscovered");
const DECALS: &str = "LiveryDecalsSaveState";
const REWARD_DECALS: [u32; 29] = [
    11024, 11025, 11026, 11041, 11042, 11043, 11044, 11045, 11046, 11047, 11048, 11049, 11050, 11051, 11052, 11053, 11054, 11055, 11056, 11058, 11059, 11060,
    11061, 11062, 11063, 11064, 11065, 11066, 11077,
];
const ROAD_COUNT: u32 = 671;
const ROAD_PARTS: usize = 55_089;

#[derive(Debug, Clone, PartialEq)]
pub struct BadgeState {
    pub number: u32,
    pub name: String,
    pub description: String,
    pub category: String,
    pub unlocked: bool,
    /// False if the save has another version of this badge
    pub known: bool,
    /// Microseconds since 1970
    pub earned: Option<u64>,
}

struct BadgeEntry {
    id: u64,
    known: Option<&'static Badge>,
    objectives: Vec<usize>,
    tail: usize,
}

/// The entries of the badges
fn badge_entries(b: &[u8]) -> Option<Vec<BadgeEntry>> {
    let count = u32_at(b, 8)?;
    if u32_at(b, 4)? != 1 || !(1..=10_000).contains(&count) {
        return None;
    }
    let (mut at, mut seen, mut out) = (12, HashSet::new(), Vec::new());
    for _ in 0..count {
        let (id, linked, version, number) = (u64_at(b, at)?, u64_at(b, at + 16)?, u32_at(b, at + 24)?, u32_at(b, at + 28)?);
        if id == 0 || !seen.insert(id) || u64_at(b, at + 8)? != id || !(1..=4096).contains(&number) {
            return None;
        }
        at += 32;
        let known = catalog().badges.iter().find(|k| k.id == id && k.linked == linked && k.version == version && k.objectives.len() == number as usize);
        let (mut objectives, mut own) = (Vec::new(), Vec::new());
        for _ in 0..number {
            let entry = b.get(at..at + 14)?;
            let objective = u64_at(b, at)?;
            if entry[8] > 1 || !(1..=3).contains(&entry[9]) || objective == 0 || own.contains(&objective) {
                return None;
            }
            own.push(objective);
            objectives.push(at);
            at += 14;
        }
        let tail = b.get(at..at + 29)?;
        let active = u64_at(tail, 1)?;
        if tail[0] != 1 || u64_at(tail, 9)? > 1 || (active != 0 && !own.contains(&active)) {
            return None;
        }
        let known = known.filter(|k| k.objectives.iter().map(|o| o.0).eq(own));
        out.push(BadgeEntry { id, known, objectives, tail: at });
        at += 29;
    }
    let rest = u32_at(b, at)? as usize;
    (rest <= 100_000 && b.len() == at + 4 + rest * 4).then_some(out)
}

const PLAYLIST_START: u64 = 1_779_373_800;
const WEEK: u64 = 7 * 86_400;
const PLAYLIST_BADGES: [u32; 14] = [68, 69, 71, 72, 73, 74, 75, 76, 97, 98, 99, 100, 103, 104];

/// The weeks in which the badge of a playlist could be earned
fn badge_window(number: u32) -> Option<Range<u64>> {
    let known = [(69, 0), (71, 4), (73, 8), (74, 12), (76, 16), (97, 20), (99, 24), (103, 28), (100, 32)];
    let week = known.iter().find(|k| k.0 == number)?.1;
    let start = PLAYLIST_START + week * WEEK;
    Some(start * 1_000_000..(start + 4 * WEEK) * 1_000_000)
}

/// A date that fits a badge: the wanted one, or now, or the end of its weeks
fn badge_date(number: u32, wanted: Option<u64>, now: u64) -> Result<u64> {
    let window = badge_window(number);
    let playlist = PLAYLIST_BADGES.contains(&number);
    if wanted.is_none() && playlist && window.is_none() {
        return err(format!("The weeks of badge {number} are not known. Enter the date yourself"));
    }
    let date = wanted.unwrap_or(window.as_ref().filter(|w| now >= w.end).map_or(now, |w| w.end - 1_000_000));
    if date == 0 || date > now {
        return err("The date must be after 1970 and not in the future");
    }
    if (playlist && date < PLAYLIST_START * 1_000_000) || window.is_some_and(|w| !w.contains(&date)) {
        return err(format!("Badge {number} could not be earned at this date"));
    }
    Ok(date)
}

impl Profile {
    /// Runs changes on a copy and keeps them only if all worked and the save can be read again.
    pub(super) fn safely<T>(&mut self, change: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let mut next = self.clone();
        let result = change(&mut next)?;
        let data = next.write()?;
        if Self::parse(&data)?.write()? != data {
            return err("The changed save could not be read again. Nothing was changed");
        }
        *self = next;
        Ok(result)
    }

    /// The only record with this name, if it has the expected type
    pub(super) fn record(&self, name: &str, serializer: &str) -> Option<&Record> {
        let mut found = self.records.as_ref()?.iter().filter(|r| r.name == name);
        let first = found.next().filter(|r| r.serializer == serializer)?;
        if found.next().is_some() { None } else { Some(first) }
    }
    pub(super) fn set_record(&mut self, name: &str, data: Vec<u8>) {
        if let Some(record) = self.records.iter_mut().flatten().find(|r| r.name == name) {
            record.data = data;
        }
    }

    /// The only entry of the progress with this name, if it has the expected type
    pub(super) fn entry(&self, key: &str, kind: &str) -> Option<&Node> {
        let is = |n: &&Node| n.name == "map_element" && n.children.iter().any(|c| c.name == "key" && c.attribute("value") == Some(key));
        let mut found = self.progress.as_ref()?.children.iter().filter(is);
        let mut values = found.next()?.children.iter().filter(|c| c.name == "value");
        let value = values.next().filter(|v| v.attribute("type") == Some(kind))?;
        if found.next().is_some() || values.next().is_some() { None } else { Some(value) }
    }
    /// A record that the progress names as well, without data there
    pub(super) fn named_record(&self, name: &str, serializer: &str, kind: &str) -> Option<&Record> {
        self.entry(name, kind).filter(|v| v.children.is_empty())?;
        self.record(name, serializer)
    }
    pub(super) fn field(&self, key: &str, kind: &str, id: &str, value: &str) -> Option<&str> {
        let mut found = self.entry(key, kind)?.children.iter().filter(|n| n.name == "property" && n.attribute("id") == Some(id));
        let first = found.next().filter(|n| n.attribute("type") == Some(value) && n.children.is_empty())?;
        if found.next().is_some() { None } else { first.attribute("value") }
    }
    /// Changes a field that `field` finds.
    pub(super) fn set_field(&mut self, key: &str, kind: &str, id: &str, value: &str, new: String) -> Result<()> {
        if self.field(key, kind, id, value).is_none() {
            return err(format!("This save does not store {id} of {key} in a known way"));
        }
        let entries = self.progress.iter_mut().flat_map(|p| &mut p.children);
        let mut entries = entries.filter(|n| n.name == "map_element" && n.children.iter().any(|c| c.name == "key" && c.attribute("value") == Some(key)));
        if let Some(node) = entries.next().and_then(|n| n.child_mut("value")).and_then(|v| super::property(v, id)) {
            node.set("value", new);
        }
        Ok(())
    }

    /// Points in a bucket such as the experience
    pub(super) fn bucket(&self, key: &str, name: &str, kind: &str) -> Option<i32> {
        let text = |id, t| self.field(key, "CurrencyBucket", id, t);
        if text("Name", "string") != Some(name) || text("Type", "CurrencyTypes") != Some(kind) {
            return None;
        }
        text("Total", "int")?.parse().ok().filter(|v| *v >= 0)
    }
    pub(super) fn set_bucket(&mut self, key: &str, value: i32) -> Result<()> {
        self.set_field(key, "CurrencyBucket", "Total", "int", value.to_string())
    }

    fn found(&self, path: &str) -> Option<&Property> {
        let mut list = self.properties.as_ref()?;
        let mut parts = path.split('/').peekable();
        loop {
            let name = parts.next()?;
            let mut same = list.iter().filter(|p| p.name == name);
            let first = same.next()?;
            if same.next().is_some() {
                return None;
            }
            if parts.peek().is_none() {
                return Some(first);
            }
            list = &first.children;
        }
    }
    /// A setting that holds a whole number of the expected size
    pub(super) fn count(&self, path: &str, wide: bool) -> Option<u64> {
        let found = self.found(path)?;
        let fits = if wide { found.kind == 4 } else { matches!(found.kind, 3 | 17) };
        found.value().parse().ok().filter(|_| fits)
    }
    pub(super) fn set_count(&mut self, path: &str, value: u64) -> Result<()> {
        match self.setting(path) {
            Some(p) => p.set(&value.to_string()),
            None => err(format!("The setting {path} is missing")),
        }
    }

    /// The buckets that make up the experience of the driver: key and points
    fn career_buckets(&self) -> Option<Vec<(String, i32)>> {
        let mut out: Vec<(String, i32)> = Vec::new();
        for node in self.progress.as_ref()?.children.iter().filter(|n| n.name == "map_element") {
            let Some(key) = node.child("key").and_then(|k| k.attribute("value")) else { continue };
            let Some(name) = key.strip_prefix(CAREER) else { continue };
            out.push((key.to_owned(), self.bucket(key, name, "CareerXP")?));
        }
        (!out.is_empty()).then_some(out)
    }

    /// Experience of the driver, if all places that hold it are known
    pub fn driver_xp(&self) -> Option<u32> {
        self.career_buckets()?;
        for path in &DRIVER[1..] {
            self.count(path, *path == DRIVER[1])?;
        }
        self.count(DRIVER[0], false).map(|v| v as u32)
    }

    fn put_driver_xp(&mut self, points: u32) -> Result<()> {
        let (Some(mut buckets), Some(_)) = (self.career_buckets(), self.driver_xp()) else {
            return err("This save does not store the experience in a known way");
        };
        let mut left = i64::from(points) - buckets.iter().map(|b| i64::from(b.1)).sum::<i64>();
        buckets.sort_by_key(|(key, value)| (!key.ends_with("_skills") || key.len() != CAREER.len() + 6, -i64::from(*value), key.clone()));
        for (key, value) in buckets {
            let part = left.clamp(-i64::from(value), i64::from(i32::MAX - value));
            if part != 0 {
                self.set_bucket(&key, (i64::from(value) + part) as i32)?;
            }
            left -= part;
        }
        if left != 0 {
            return err("This number does not fit the parts the experience is made of");
        }
        DRIVER.iter().try_for_each(|path| self.set_count(path, points.into()))
    }
    pub fn set_driver_xp(&mut self, points: u32) -> Result<()> {
        self.safely(|s| s.put_driver_xp(points))
    }

    pub fn online_xp(&self) -> Option<u32> {
        self.count(ONLINE_COPY, false)?;
        self.driver_xp()?;
        self.bucket(ONLINE, "HorizonOpenXP", "HorizonOpenXP").map(|v| v as u32)
    }
    /// Online experience counts for the driver as well.
    pub fn set_online_xp(&mut self, points: u32) -> Result<()> {
        let (Some(old), Some(driver), Some(copy)) = (self.online_xp(), self.driver_xp(), self.count(ONLINE_COPY, false)) else {
            return err("This save does not store the online experience in a known way");
        };
        let change = |v: u64| u32::try_from(v as i64 + i64::from(points) - i64::from(old)).ok();
        let (Ok(new), Some(driver), Some(copy)) = (i32::try_from(points), change(driver.into()), change(copy)) else {
            return err("This number does not fit the experience of the driver");
        };
        self.safely(|s| {
            s.put_driver_xp(driver)?;
            s.set_bucket(ONLINE, new)?;
            s.set_count(ONLINE_COPY, copy.into())
        })
    }

    /// Things of a kind and whether they are unlocked. `None` if the save stores them in an unknown way.
    pub fn items(&self, kind: Items) -> Option<Vec<Item>> {
        let (name, serializer) = kind.record();
        let data = &self.named_record(name, serializer, serializer)?.data;
        let found = list(kind, data)?;
        let owned: HashSet<u64> = match kind {
            // Clothing can be listed without being unlocked.
            Items::Clothing => data[found.entries.clone()].as_chunks::<10>().0.iter().filter(|e| e[8] == 1).filter_map(|e| u64_at(e, 0)).collect(),
            _ => found.owned.iter().copied().collect(),
        };
        Some(kind.all().into_iter().map(|(id, name, group)| Item { id, name, group, unlocked: owned.contains(&id) }).collect())
    }

    pub(super) fn put_items(&mut self, kind: Items, ids: &[u64]) -> Result<usize> {
        let (name, serializer) = kind.record();
        let known: HashSet<u64> = kind.all().iter().map(|i| i.0).collect();
        let Some(data) = self.named_record(name, serializer, serializer).map(|r| r.data.clone()) else { return err("The save has no such list") };
        let Some(found) = list(kind, &data) else { return err("The save stores this list in an unknown way") };
        if ids.iter().any(|id| !known.contains(id)) {
            return err("One of these things is not known");
        }
        let mut new: Vec<u64> = ids.iter().copied().filter(|id| !found.owned.contains(id)).collect::<HashSet<_>>().into_iter().collect();
        new.sort_unstable();
        let mut entries: Vec<Vec<u8>> = data[found.entries.clone()].chunks(found.step).map(<[u8]>::to_vec).collect();
        let mut count = new.len();
        if kind == Items::Clothing {
            for entry in entries.iter_mut().filter(|e| e[8] == 0 && u64_at(e, 0).is_some_and(|id| ids.contains(&id))) {
                entry[8..].fill(1);
                count += 1;
            }
        }
        entries.extend(new.iter().map(|id| {
            let mut entry = id.to_le_bytes().to_vec();
            entry.resize(found.step, 1);
            entry
        }));
        if kind == Items::Clothing {
            entries.sort_by_key(|e| u64_at(e, 0));
        }
        let mut out = data[..found.count].to_vec();
        out.extend((entries.len() as u32).to_le_bytes());
        out.extend(entries.concat());
        out.extend(&data[found.entries.end..]);
        if list(kind, &out).is_none() {
            return err("The new list could not be read again. Nothing was changed");
        }
        self.set_record(name, out);
        Ok(count)
    }

    fn badge_data(&self) -> Option<&[u8]> {
        self.named_record("BadgeChallengeSaveState", "BaseChallengeSaveState", "BadgeChallengeSaveState").map(|r| &r.data[..])
    }
    pub fn badges(&self) -> Option<Vec<BadgeState>> {
        let data = self.badge_data()?;
        let entries = badge_entries(data)?;
        let state = |e: &BadgeEntry| {
            let (unlocked, date) = (u64_at(data, e.tail + 9)? == 1, u64_at(data, e.tail + 17)?);
            let shown = e.known.or_else(|| catalog().badges.iter().find(|b| b.id == e.id));
            let earned = Some(date).filter(|d| (1..=253_402_300_799_999_999).contains(d));
            Some(BadgeState {
                number: shown.map_or(0, |b| b.number),
                name: shown.map_or_else(|| format!("Unknown badge {:016X}", e.id), |b| b.name.clone()),
                description: shown.map(|b| b.description.clone()).unwrap_or_default(),
                category: shown.map(|b| b.category.clone()).unwrap_or_default(),
                unlocked,
                known: e.known.is_some(),
                earned,
            })
        };
        let mut out: Vec<BadgeState> = entries.iter().map(state).collect::<Option<_>>()?;
        out.sort_by_key(|b| b.number);
        Some(out)
    }

    /// Unlocks badges, or changes the date of unlocked ones. Without a date the game's own weeks are kept.
    pub fn set_badges(&mut self, numbers: &[u32], date: Option<u64>) -> Result<usize> {
        let Some(mut data) = self.badge_data().map(<[u8]>::to_vec) else { return err("The save has no list of badges") };
        let Some(entries) = badge_entries(&data) else { return err("The save stores the badges in an unknown way") };
        let (now, mut count) = (now(), 0);
        for number in numbers {
            let Some((entry, badge)) = entries.iter().find_map(|e| e.known.filter(|k| k.number == *number).map(|k| (e, k))) else {
                return err(format!("Badge {number} is missing in this save, or has another version"));
            };
            let unlocked = u64_at(&data, entry.tail + 9) == Some(1);
            if unlocked && date.is_none() {
                continue;
            }
            let date = badge_date(*number, date, now)?;
            if !unlocked {
                for (at, goal) in entry.objectives.iter().zip(&badge.objectives) {
                    data[at + 8] = 1;
                    let old = u32_at(&data, at + 10).unwrap_or(0);
                    put32(&mut data, at + 10, if goal.2 { goal.1 } else { old.max(goal.1) });
                }
                put64(&mut data, entry.tail + 1, 0);
                put64(&mut data, entry.tail + 9, 1);
            }
            put64(&mut data, entry.tail + 17, date);
            count += 1;
        }
        if badge_entries(&data).is_none() {
            return err("The badges could not be read again. Nothing was changed");
        }
        self.safely(|s| {
            s.set_record("BadgeChallengeSaveState", data);
            Ok(count)
        })
    }

    /// Discovered parts of the roads, and the number of roads the game shows
    pub fn roads(&self) -> Option<(usize, usize, u32)> {
        let data = &self.record(ROADS.0, ROADS.1)?.data;
        let roads = self.count(ROADS.2, false)? as u32;
        if data.len() != 8201 || u32_at(data, 0)? != 3 || u32_at(data, 4)? as usize != ROAD_PARTS || roads > ROAD_COUNT {
            return None;
        }
        let (full, rest) = data[8..].split_at(ROAD_PARTS / 8);
        // One bit belongs to the last byte, everything behind it is empty.
        if rest[0] > 1 || rest[1..].iter().any(|b| *b != 0) {
            return None;
        }
        Some((full.iter().map(|b| b.count_ones() as usize).sum::<usize>() + usize::from(rest[0]), ROAD_PARTS, roads))
    }
    pub fn discover_roads(&mut self) -> Result<()> {
        if self.roads().is_none() {
            return err("This save stores the roads in an unknown way");
        }
        self.safely(|s| {
            let mut data = s.record(ROADS.0, ROADS.1).map(|r| r.data.clone()).unwrap_or_default();
            data[8..8 + ROAD_PARTS / 8].fill(0xFF);
            data[8 + ROAD_PARTS / 8] = 1;
            s.set_record(ROADS.0, data);
            s.set_count(ROADS.2, ROAD_COUNT.into())
        })
    }

    fn decal_data(&self) -> Option<&[u8]> {
        let data = &self.named_record(DECALS, DECALS, DECALS)?.data[..];
        let count = u32_at(data, 4)? as usize;
        (u32_at(data, 0)? == 1 && count <= 10_000 && data.len() == 8 + count * 4).then_some(data)
    }
    /// How many of the known reward decals are unlocked, and how many there are
    pub fn reward_decals(&self) -> Option<(usize, usize)> {
        let data = self.decal_data()?;
        let owned = data[8..].as_chunks::<4>().0;
        Some((REWARD_DECALS.iter().filter(|d| owned.contains(&d.to_le_bytes())).count(), REWARD_DECALS.len()))
    }
    pub fn unlock_reward_decals(&mut self) -> Result<()> {
        let Some(mut data) = self.decal_data().map(<[u8]>::to_vec) else { return err("The save stores the decals in an unknown way") };
        for decal in REWARD_DECALS.map(u32::to_le_bytes) {
            if !data[8..].as_chunks::<4>().0.contains(&decal) {
                data.extend(decal);
            }
        }
        let count = (data.len() as u32 - 8) / 4;
        put32(&mut data, 4, count);
        self.safely(|s| {
            s.set_record(DECALS, data);
            Ok(())
        })
    }
}
