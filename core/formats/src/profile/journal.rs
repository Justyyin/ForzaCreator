//! The Collection Journal of an FH6 save. Completing an entry also updates what the game stores for it: race results,
//! stunts, boards, places, stories, the food delivery, points and the wristband.
//! The layouts and rules follow the Forza Mod Tool by JXRDN and Draff.

use super::{
    Profile,
    catalog::*,
    unlocks::{Items, now, put32, put64, u32_at, u64_at},
};
use crate::{Error, Result, err};
use std::collections::{HashMap, HashSet};

const RECORD: &str = "CollectionCampaignSaveState";
const FESTIVAL: (&str, &str, &str) = ("CurrencyBucket_FestivalCollectionCampaignProgress_cc_festival", "cc_festival", "FestivalCollectionCampaignProgress");
const DISCOVERY: (&str, &str, &str) = ("CurrencyBucket_DiscoveryCollectionCampaignProgress_cc_discovery", "cc_discovery", "DiscoveryCollectionCampaignProgress");
const LIMIT: u32 = 100_000;

pub const WRISTBANDS: [&str; 8] = ["None", "Yellow", "Green", "Blue", "Pink", "Orange", "Purple", "Gold"];
const BAND_POINTS: [i32; 8] = [0, 1250, 2500, 6000, 10_000, 15_000, 20_000, 32_500];

/// What was changed
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Completed {
    /// Chosen entries, and bonus entries that followed from them
    pub entries: usize,
    pub bonus: usize,
    pub races: usize,
    pub stunts: usize,
    /// Boards, mascots, landmarks, regions and stories
    pub places: usize,
    /// Cars that have to be added to the photographed ones in the database
    pub photos: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: u64,
    pub festival: bool,
    pub category: String,
    pub name: String,
    pub description: String,
    pub points: i32,
    /// `None`: the save does not have this entry.
    pub completed: Option<bool>,
    /// Completes itself when enough others are complete
    pub automatic: bool,
    pub can_change: bool,
}

struct Part {
    flag: usize,
    value: usize,
    tag: u8,
}
struct Entry {
    id: u64,
    /// The entry of the catalogue, if it is the same
    known: Option<&'static Challenge>,
    parts: Vec<Part>,
    tail: usize,
}
struct State {
    data: Vec<u8>,
    entries: Vec<Entry>,
    /// The save has other entries than the catalogue.
    partial: bool,
}

impl Entry {
    fn done(&self, data: &[u8]) -> bool {
        u64_at(data, self.tail + 9).is_some_and(|n| n > 0)
    }
    fn category(&self) -> Option<u64> {
        self.known.or_else(|| challenge(self.id)).map(|c| c.category)
    }
}
impl Challenge {
    pub fn automatic(&self) -> bool {
        self.objectives.iter().all(|o| o.all || !o.counts.is_empty())
    }
    /// Cars of extensions are left out: they cannot be collected without them.
    fn excluded(&self) -> bool {
        matches!(world().get(&self.id), Some(World::Car(car)) if catalog().paid_cars.contains(car))
    }
}

fn read(data: Vec<u8>) -> Option<State> {
    let b = &data[..];
    let count = u32_at(b, 8)?;
    if (u32_at(b, 0)?, u32_at(b, 4)?) != (2, 1) || count > LIMIT {
        return None;
    }
    let (mut at, mut seen, mut entries) = (12, HashSet::new(), Vec::new());
    for _ in 0..count {
        let (id, linked, version, number) = (u64_at(b, at)?, u64_at(b, at + 16)?, u32_at(b, at + 24)?, u32_at(b, at + 28)?);
        if id == 0 || !seen.insert(id) || u64_at(b, at + 8)? != id || !(1..=4096).contains(&number) {
            return None;
        }
        at += 32;
        let mut known = challenge(id).filter(|c| c.linked == linked && c.version == version && c.objectives.len() == number as usize);
        let (mut parts, mut own) = (Vec::new(), Vec::new());
        for i in 0..number as usize {
            let (objective, flag, tag) = (u64_at(b, at)?, *b.get(at + 8)?, *b.get(at + 9)?);
            let size = match tag {
                1..=3 => 4,
                13 if *b.get(at + 10)? <= 1 => 1,
                _ => return None,
            };
            if objective == 0 || flag > 1 || own.contains(&objective) || b.len() < at + 10 + size {
                return None;
            }
            own.push(objective);
            known = known.filter(|c| {
                let o = &c.objectives[i];
                o.id == objective && matches!(o.kind.as_str(), "CarCollectionObjective" | "TakePhotoObjective") == (tag == 13)
            });
            parts.push(Part { flag: at + 8, value: at + 10, tag });
            at += 10 + size;
        }
        let active = u64_at(b, at + 1)?;
        if b[at] != 1 || u64_at(b, at + 9)? > 1_000_000 || b.len() < at + 29 || (active != 0 && !own.contains(&active)) {
            return None;
        }
        let known = known.filter(|c| !matches!(c.category, PHOTOS | CARS) || c.objectives.iter().all(|o| o.kind == "SimpleStatObjective" || !o.counts.is_empty() || o.all) || world().contains_key(&id));
        entries.push(Entry { id, known, parts, tail: at });
        at += 29;
    }
    if u32_at(b, at)? > LIMIT || b.len() - at > 2_000_000 {
        return None;
    }
    let partial = entries.iter().any(|e| e.known.is_none()) || !catalog().challenges.iter().all(|c| seen.contains(&c.id));
    Some(State { data, entries, partial })
}

impl State {
    fn count(&self, only_known: bool) -> HashMap<u64, u32> {
        let mut out = HashMap::new();
        for e in self.entries.iter().filter(|e| e.done(&self.data) && (!only_known || e.known.is_some())) {
            *out.entry(e.category().unwrap_or(0)).or_insert(0) += 1;
        }
        out
    }
    fn points(&self) -> HashMap<u64, i32> {
        let mut out = HashMap::new();
        for c in self.entries.iter().filter(|e| e.done(&self.data)).filter_map(|e| challenge(e.id)) {
            *out.entry(c.category).or_insert(0) += c.points;
        }
        out
    }
    fn complete(&mut self, index: usize, time: u64, keep: bool) {
        let entry = &self.entries[index];
        for (i, part) in entry.parts.iter().enumerate() {
            self.data[part.flag] = 1;
            match entry.known {
                _ if keep => {}
                Some(_) if part.tag == 13 => self.data[part.value] = 1,
                Some(c) => put32(&mut self.data, part.value, c.objectives[i].target),
                None => {}
            }
        }
        put64(&mut self.data, entry.tail + 1, 0);
        put64(&mut self.data, entry.tail + 9, 1);
        put64(&mut self.data, entry.tail + 17, time);
    }
}

fn key(c: &Category) -> String {
    format!("CurrencyBucket_CollectionCategoryProgress_{}", c.bucket)
}

fn unknown(what: &str) -> Error {
    Error(format!("The save stores {what} in an unknown way. Nothing was changed"))
}

/// Entries that belong together: lower stars of a stunt or story, all regions, taking part before winning
fn together(id: u64) -> Vec<u64> {
    let all = world();
    let Some(own) = all.get(&id) else { return vec![id] };
    let races = &catalog().races;
    let fits = |other: &World| match (own, other) {
        (World::Stunt(a, s), World::Stunt(b, t)) => a == b && t <= s,
        (World::Story(a, s), World::Story(b, t)) => a == b && t <= s,
        (World::Job(a), World::Job(b)) => b <= a,
        (World::Region, World::Region) => true,
        (World::Race(a), World::Race(b)) => races[*a].win && !races[*b].win && races[*a].race == races[*b].race && races[*a].mode == races[*b].mode,
        _ => false,
    };
    let mut out: Vec<u64> = all.iter().filter(|(other, w)| **other != id && fits(w)).map(|(other, _)| *other).collect();
    out.push(id);
    out.sort_unstable();
    out
}

/// Chooses entries that bring categories to the points a reward needs.
struct Chooser<'a> {
    state: &'a State,
    totals: &'a HashMap<u64, i32>,
    index: HashMap<u64, usize>,
    before: HashSet<u64>,
    done: HashSet<u64>,
    chosen: HashSet<u64>,
}

impl Chooser<'_> {
    fn definition(&self, id: u64) -> Option<&'static Challenge> {
        self.state.entries[*self.index.get(&id)?].known.filter(|c| !c.excluded())
    }
    fn new_in(&self, category: Option<u64>) -> impl Iterator<Item = &'static Challenge> {
        self.done.iter().filter(|id| !self.before.contains(id)).filter_map(|id| challenge(*id)).filter(move |c| category.is_none_or(|k| k == c.category))
    }
    fn points(&self, category: u64) -> i32 {
        self.totals.get(&category).copied().unwrap_or(0) + self.new_in(Some(category)).map(|c| c.points).sum::<i32>()
    }
    /// How much each part of a bonus entry still needs
    fn missing(&self, c: &Challenge) -> Vec<i64> {
        let entry = &self.state.entries[self.index[&c.id]];
        let part = |(o, p): (&Objective, &Part)| {
            let new = if o.all { self.new_in(None).count() } else { o.counts.iter().map(|k| self.new_in(Some(*k)).count()).sum() };
            i64::from(o.target) - i64::from(u32_at(&self.state.data, p.value).unwrap_or(0)) - new as i64
        };
        c.objectives.iter().zip(&entry.parts).map(part).collect()
    }
    fn add(&mut self, id: u64) -> bool {
        let list = together(id);
        if !list.iter().all(|id| self.definition(*id).is_some_and(|c| !c.automatic())) {
            return false;
        }
        self.chosen.extend(&list);
        self.done.extend(&list);
        loop {
            let open = self.state.entries.iter().filter_map(|e| e.known).filter(|c| c.automatic() && !self.done.contains(&c.id));
            let ready: Vec<u64> = open.filter(|c| self.missing(c).iter().all(|m| *m <= 0)).map(|c| c.id).collect();
            if ready.is_empty() {
                return true;
            }
            self.done.extend(ready);
        }
    }
    /// The next entry of a category: the largest that still fits, else the smallest
    fn next(&self, category: u64, gap: i32) -> Option<u64> {
        let open = self.state.entries.iter().filter_map(|e| self.definition(e.id));
        let open = open.filter(|c| c.category == category && c.points > 0 && !c.automatic() && !self.done.contains(&c.id));
        let open = open.filter(|c| together(c.id).iter().all(|id| self.definition(*id).is_some()));
        open.min_by_key(|c| (world().get(&c.id) == Some(&World::Region), c.points > gap, if c.points <= gap { -c.points } else { c.points }, c.id)).map(|c| c.id)
    }
    fn reach(&mut self, category: u64, goal: i32) -> bool {
        while self.points(category) < goal {
            if let Some(id) = self.next(category, goal - self.points(category)) {
                if !self.add(id) {
                    return false;
                }
                continue;
            }
            // Only bonus entries are left: complete what the nearest one counts.
            let open = self.state.entries.iter().filter_map(|e| self.definition(e.id)).filter(|c| c.category == category && c.automatic() && !self.done.contains(&c.id));
            let Some(bonus) = open.min_by_key(|c| (self.missing(c).iter().map(|m| (*m).max(0)).sum::<i64>(), c.id)) else { return false };
            let Some(part) = self.missing(bonus).iter().position(|m| *m > 0) else { return false };
            let o = &bonus.objectives[part];
            let from: Vec<u64> = if o.all { catalog().categories.iter().map(|c| c.id).collect() } else { o.counts.clone() };
            let Some(id) = from.iter().find_map(|c| self.next(*c, i32::MAX)) else { return false };
            if !self.add(id) {
                return false;
            }
        }
        true
    }
}

impl Profile {
    fn journal_state(&self) -> Result<State> {
        let record = self.named_record(RECORD, "BaseChallengeSaveState", RECORD).ok_or_else(|| unknown("the Collection Journal"))?;
        read(record.data.clone()).ok_or_else(|| unknown("the Collection Journal"))
    }
    /// Points of the categories the save has, and of both campaigns
    fn journal_totals(&self, state: &State) -> Result<(HashMap<u64, i32>, i32, i32)> {
        let has = |c: &&Category| !state.partial || state.entries.iter().any(|e| e.category() == Some(c.id));
        let read = |c: &Category| self.bucket(&key(c), &c.bucket, "CollectionCategoryProgress").map(|v| (c.id, v)).ok_or_else(|| unknown("the points of the Journal"));
        let totals = catalog().categories.iter().filter(has).map(read).collect::<Result<_>>()?;
        let campaign = |k: (&str, &str, &str)| self.bucket(k.0, k.1, k.2).ok_or_else(|| unknown("the points of the Journal"));
        Ok((totals, campaign(FESTIVAL)?, campaign(DISCOVERY)?))
    }

    /// All entries, with the points of Horizon Festival and Discover Japan
    pub fn journal(&self) -> Result<(Vec<Row>, i32, i32)> {
        let state = self.journal_state()?;
        let (_, festival, discovery) = self.journal_totals(&state)?;
        let saved: HashMap<u64, &Entry> = state.entries.iter().map(|e| (e.id, e)).collect();
        let row = |c: &'static Challenge| {
            let (entry, group) = (saved.get(&c.id), category(c.category));
            Row {
                id: c.id,
                festival: group.is_some_and(|g| g.festival),
                category: group.map(Category::title).unwrap_or_default(),
                name: c.name.clone(),
                description: c.description.clone(),
                points: c.points,
                completed: entry.map(|e| e.done(&state.data)),
                automatic: c.automatic(),
                can_change: entry.is_some_and(|e| e.known.is_some()),
            }
        };
        Ok((catalog().challenges.iter().filter(|c| !c.excluded()).map(row).collect(), festival, discovery))
    }

    /// Completes entries together with everything the game stores for them.
    pub fn complete(&mut self, ids: &[u64]) -> Result<Completed> {
        self.safely(|s| s.put_completed(ids))
    }

    /// Completes the entries of cars that were bought. Entries the save does not have are left out.
    pub fn own_cars(&mut self, cars: &[i64]) -> Result<Completed> {
        let rows = self.journal()?.0;
        let own = |id: &u64| matches!(world().get(id), Some(World::Car(car)) if cars.contains(car));
        let ids: Vec<u64> = rows.iter().filter(|r| r.can_change && r.completed == Some(false)).map(|r| r.id).filter(own).collect();
        if ids.is_empty() { Ok(Completed::default()) } else { self.complete(&ids) }
    }

    fn put_completed(&mut self, ids: &[u64]) -> Result<Completed> {
        let mut state = self.journal_state()?;
        let (mut totals, mut festival, mut discovery) = self.journal_totals(&state)?;
        self.wristband().ok_or_else(|| unknown("the wristband"))?;
        let chosen: HashSet<u64> = ids.iter().copied().collect();
        let index: HashMap<u64, usize> = state.entries.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
        for id in &chosen {
            match index.get(id).and_then(|i| state.entries[*i].known) {
                None => return err("A chosen entry is missing in this save, or has another version. Nothing was changed"),
                Some(c) if c.excluded() => return err("Cars of extensions are not completed in the Journal. Nothing was changed"),
                Some(_) => {}
            }
        }
        let (old_count, old_points, time, mut out) = (state.count(false), state.points(), now(), Completed::default());
        let saved = state.data.clone();
        for id in &chosen {
            let entry = &state.entries[index[id]];
            if !entry.done(&state.data) && !entry.known.is_some_and(Challenge::automatic) {
                state.complete(index[id], time, false);
                out.entries += 1;
            }
        }
        let done: HashSet<u64> = state.entries.iter().filter(|e| e.known.is_some() && e.done(&state.data)).map(|e| e.id).collect();
        out.races = self.put_races(&chosen)?;
        out.stunts = self.put_stunts(&chosen, &done)?;
        self.put_job(&chosen, &done)?;
        out.places = self.put_places(&chosen, &done)?;
        if chosen.iter().any(|id| matches!(world().get(id), Some(World::Photo(_)))) {
            out.photos = done.iter().filter_map(|id| if let Some(World::Photo(car)) = world().get(id) { Some(*car) } else { None }).collect();
            out.photos.sort_unstable();
        }
        // Bonus entries count others. Completing one can complete the next.
        loop {
            let (count, known) = (state.count(false), state.count(true));
            let new = |k: &u64| count.get(k).copied().unwrap_or(0) - old_count.get(k).copied().unwrap_or(0);
            let mut ready = Vec::new();
            for (i, entry) in state.entries.iter().enumerate() {
                let Some(c) = entry.known.filter(|c| c.automatic()) else { continue };
                if entry.done(&state.data) {
                    continue;
                }
                let mut values = Vec::new();
                for (o, part) in c.objectives.iter().zip(&entry.parts) {
                    if part.tag == 13 {
                        return Err(unknown("a bonus entry of the Journal"));
                    }
                    let sum = |f: &dyn Fn(&u64) -> u32, all: &HashMap<u64, u32>| if o.all { all.keys().map(f).sum::<u32>() } else { o.counts.iter().map(f).sum() };
                    let grown = u32_at(&saved, part.value).unwrap_or(0).saturating_add(sum(&new, &count));
                    values.push((part, o.target, grown.max(sum(&|k| known.get(k).copied().unwrap_or(0), &known))));
                }
                ready.push((i, values.iter().map(|(p, t, v)| (p.flag, p.value, *v, v >= t)).collect::<Vec<_>>()));
            }
            let mut added = 0;
            for (i, values) in ready {
                for (flag, at, value, reached) in &values {
                    put32(&mut state.data, *at, *value);
                    state.data[*flag] = u8::from(*reached);
                }
                if values.iter().all(|v| v.3) {
                    state.complete(i, time, true);
                    added += 1;
                }
            }
            out.bonus += added;
            if added == 0 {
                break;
            }
        }
        if out.entries + out.bonus == 0 {
            return Ok(out);
        }
        let points = state.points();
        let get = |m: &HashMap<u64, i32>, id| m.get(&id).copied().unwrap_or(0);
        if !state.partial {
            (festival, discovery) = (0, 0);
        }
        for c in &catalog().categories {
            // Saves with other entries keep their old points; only the new ones are added.
            let gain = if state.partial { get(&points, c.id) - get(&old_points, c.id) } else { get(&points, c.id) };
            *(if c.festival { &mut festival } else { &mut discovery }) += gain;
            if state.partial && gain == 0 {
                continue;
            }
            let Some(total) = totals.get_mut(&c.id) else { return Err(unknown("the points of the Journal")) };
            *total = if state.partial { *total + gain } else { gain };
            self.set_bucket(&key(c), *total)?;
        }
        self.set_bucket(FESTIVAL.0, festival)?;
        self.set_bucket(DISCOVERY.0, discovery)?;
        self.set_record(RECORD, state.data);
        self.journal_state()?;
        // Yellow is the first wristband.
        let band = (2..8).rev().find(|b| festival >= BAND_POINTS[*b as usize]).unwrap_or(1);
        self.put_wristband(band, true)?;
        Ok(out)
    }

    /// Unlocks things. Horns and phrases that belong to the Journal get the points they need first.
    pub fn unlock(&mut self, kind: Items, ids: &[u64]) -> Result<(usize, Completed)> {
        let mut goals: HashMap<u64, i32> = HashMap::new();
        if matches!(kind, Items::Horns | Items::Phrases) {
            for r in catalog().rewards.iter().filter(|r| r.0 == (kind == Items::Horns) && ids.contains(&r.1)) {
                let goal = goals.entry(r.2).or_insert(0);
                *goal = r.3.max(*goal);
            }
        }
        self.safely(|s| {
            let mut done = Completed::default();
            if !goals.is_empty() {
                let state = s.journal_state()?;
                let totals = s.journal_totals(&state)?.0;
                let before: HashSet<u64> = state.entries.iter().filter(|e| e.done(&state.data)).map(|e| e.id).collect();
                let index = state.entries.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
                let mut chooser = Chooser { state: &state, totals: &totals, index, done: before.clone(), before, chosen: HashSet::new() };
                let mut order: Vec<_> = goals.iter().collect();
                order.sort_unstable();
                for (id, goal) in &order {
                    if !totals.contains_key(id) || !chooser.reach(**id, **goal) {
                        let name = category(**id).map(Category::title).unwrap_or_default();
                        return err(format!("{name} cannot reach the {goal} points this needs in the Journal. Nothing was changed"));
                    }
                }
                let chosen: Vec<u64> = chooser.chosen.iter().copied().collect();
                if !chosen.is_empty() {
                    done = s.put_completed(&chosen)?;
                }
                let totals = s.journal_totals(&s.journal_state()?)?.0;
                if order.iter().any(|(id, goal)| totals.get(id) < Some(goal)) {
                    return err("The Journal does not reach the points this needs. Nothing was changed");
                }
            }
            Ok((s.put_items(kind, ids)?, done))
        })
    }

    fn put_races(&mut self, chosen: &HashSet<u64>) -> Result<usize> {
        let races = catalog().races.iter().filter(|r| chosen.contains(&r.challenge));
        let mut wanted: Vec<(u32, u32, &str, bool)> = races.map(|r| (r.race, r.collection, r.mode.as_str(), r.win)).collect();
        // A win comes first, and is enough.
        wanted.sort_by_key(|w| (w.0, w.1, w.2, !w.3));
        wanted.dedup_by_key(|w| (w.0, w.1, w.2));
        if wanted.is_empty() {
            return Ok(0);
        }
        let wrong = || unknown("the results of races");
        let record = self.record("CareerState", "CareerState").filter(|_| self.entry("CareerState", "CareerState").is_some()).ok_or_else(wrong)?;
        let mut career = Career::read(&record.data).filter(|c| c.write() == record.data).ok_or_else(wrong)?;
        let mut changed = HashSet::new();
        for (race, collection, mode, win) in wanted {
            let place = if win { 1 } else { 2 };
            let first = update(&mut career.races, race, place, Some(mode));
            if update(&mut career.collections, collection, place, None) || first {
                changed.insert(race);
            }
        }
        let data = career.write();
        if Career::read(&data).is_none() {
            return Err(wrong());
        }
        self.set_record("CareerState", data);
        Ok(changed.len())
    }

    /// Brings the results of the chosen stunts to the best medal the Journal has.
    fn put_stunts(&mut self, chosen: &HashSet<u64>, done: &HashSet<u64>) -> Result<usize> {
        let stunt = |id: &u64| if let Some(World::Stunt(i, stars)) = world().get(id) { Some((*i, *stars)) } else { None };
        let wanted: HashSet<usize> = chosen.iter().filter_map(stunt).map(|s| s.0).collect();
        let mut best: HashMap<usize, u8> = HashMap::new();
        for (i, stars) in done.iter().filter_map(stunt).filter(|s| wanted.contains(&s.0)) {
            let old = best.entry(i).or_insert(0);
            *old = stars.max(*old);
        }
        let mut count = 0;
        for (i, stars) in best {
            let Stunt(name, activity, kind, bronze, silver, gold) = &catalog().stunts[i];
            let key = format!("{name}_save_state");
            let old = self.field(&key, kind, "PersonalBest", "float").and_then(|v| v.parse::<f32>().ok()).filter(|v| v.is_finite() && *v >= 0.0);
            let (Some(old), Some(complete)) = (old, self.field(&key, kind, "Completed", "bool").map(|v| v == "true")) else {
                return Err(unknown("the results of stunts"));
            };
            let goal = [*bronze, *silver, *gold][usize::from(stars - 1)];
            if !complete {
                self.set_field(&key, kind, "Completed", "bool", "true".into())?;
            }
            if old < goal {
                let value = if activity == "DriftZone" { (goal * 1.01).floor() } else { goal * 1.01 };
                self.set_field(&key, kind, "PersonalBest", "float", value.to_string())?;
            }
            count += usize::from(!complete || old < goal);
        }
        Ok(count)
    }

    fn put_job(&mut self, chosen: &HashSet<u64>, done: &HashSet<u64>) -> Result<()> {
        const STEPS: [i32; 10] = [0, 6750, 27_650, 70_800, 137_200, 252_135, 434_480, 686_930, 1_075_885, 1_606_400];
        const POINTS: &str = "CurrencyBucket_JobXP_job_food_delivery";
        const THREAD: (&str, &str) = ("progression_thread_job_food_delivery", "ProgressionThreadSaveState");
        let job = |id: &u64| if let Some(World::Job(level)) = world().get(id) { Some(usize::from(*level)) } else { None };
        if !chosen.iter().any(|id| job(id).is_some()) {
            return Ok(());
        }
        let wrong = || unknown("the food delivery");
        let read = |id, kind| self.field(THREAD.0, THREAD.1, id, kind).and_then(|v| v.parse::<i64>().ok());
        let points = self.bucket(POINTS, "job_food_delivery", "JobXP").ok_or_else(wrong)?;
        let level = read("Level", "int").and_then(|l| usize::try_from(l).ok()).filter(|l| (1..=10).contains(l)).ok_or_else(wrong)?;
        let last = |level: usize| if level == 1 { i64::from(u32::MAX) } else { level as i64 + 8 };
        if read("LastAchievedObjectiveID", "u32") != Some(last(level)) || read("CurrencyAtLastObjective", "int") != Some(STEPS[level - 1].into()) {
            return Err(wrong());
        }
        let earned = STEPS.partition_point(|s| *s <= points);
        let new = done.iter().filter_map(job).max().unwrap_or(1).max(level).max(earned);
        self.set_bucket(POINTS, points.max(STEPS[new - 1]))?;
        let fields = [("Level", "int", new as i64), ("LastAchievedObjectiveID", "u32", last(new)), ("CurrencyAtLastObjective", "int", STEPS[new - 1].into())];
        fields.into_iter().try_for_each(|(id, kind, v)| self.set_field(THREAD.0, THREAD.1, id, kind, v.to_string()))
    }

    fn at_least(&mut self, path: &str, value: usize) -> Result<()> {
        match self.count(path, false) {
            Some(old) if old >= value as u64 => Ok(()),
            Some(_) => self.set_count(path, value as u64),
            None => Err(unknown("the counters of the map")),
        }
    }

    /// A record that holds a list of numbers
    fn number_set(&self, name: &str, serializer: &str) -> Option<Vec<u64>> {
        let data = &self.named_record(name, serializer, serializer)?.data;
        let count = u32_at(data, 4)?;
        if u32_at(data, 0)? != 1 || count > LIMIT || data.len() != 8 + count as usize * 8 {
            return None;
        }
        let list: Vec<u64> = (0..count as usize).map(|i| u64_at(data, 8 + i * 8)).collect::<Option<_>>()?;
        (list.iter().collect::<HashSet<_>>().len() == list.len()).then_some(list)
    }
    /// Adds numbers and gives how many are new and how many there are.
    fn extend_set(&mut self, name: &str, serializer: &str, new: impl Iterator<Item = u64>) -> Result<(usize, usize)> {
        let mut list = self.number_set(name, serializer).ok_or_else(|| unknown("the discovered places"))?;
        let old = list.len();
        for id in new {
            if !list.contains(&id) {
                list.push(id);
            }
        }
        let mut data = 1u32.to_le_bytes().to_vec();
        data.extend((list.len() as u32).to_le_bytes());
        list.iter().for_each(|id| data.extend(id.to_le_bytes()));
        self.set_record(name, data);
        Ok((list.len() - old, list.len()))
    }

    fn collected(&self, name: &str) -> Option<bool> {
        self.field(&format!("{name}_save_state"), "DiscountBoardSaveState", "IsCollected", "bool").map(|v| v == "true")
    }

    fn put_places(&mut self, chosen: &HashSet<u64>, done: &HashSet<u64>) -> Result<usize> {
        let wanted: Vec<&World> = chosen.iter().filter_map(|id| world().get(id)).collect();
        let mut count = 0;
        for name in wanted.iter().filter_map(|w| if let World::Board(n) | World::Mascot(n) = w { Some(n) } else { None }) {
            if !self.collected(name).ok_or_else(|| unknown("the boards and mascots"))? {
                self.set_field(&format!("{name}_save_state"), "DiscountBoardSaveState", "IsCollected", "bool", "true".into())?;
                count += 1;
            }
        }
        if wanted.iter().any(|w| matches!(w, World::Board(_))) {
            let boards = world().values().filter_map(|w| if let World::Board(n) = w { Some(n) } else { None });
            let smashed: Vec<&String> = boards.filter(|n| self.collected(n) == Some(true)).collect();
            for (path, group) in [("DiscountBoardsSmashed", ""), ("SmallValueBoardsSmashed", "a_"), ("MediumValueBoardsSmashed", "b_"), ("HighValueBoardsSmashed", "c_")] {
                let number = smashed.iter().filter(|n| n["discount_board_xp_".len()..].starts_with(group)).count();
                self.at_least(&format!("CompareStats/{path}"), number)?;
            }
        }
        let landmarks: Vec<&String> = wanted.iter().filter_map(|w| if let World::Landmark(n) = w { Some(n) } else { None }).collect();
        if !landmarks.is_empty() {
            let full = world().iter().all(|(id, w)| !matches!(w, World::Landmark(_)) || (chosen.contains(id) && done.contains(id)));
            // Places where cars meet are only triggers, the game does not list them.
            let new = catalog().landmarks.iter().filter(|n| full || landmarks.contains(n)).map(|n| place(n));
            let (added, all) = self.extend_set("LandmarkSaveStateBrio", "LandmarkSaveState", new)?;
            self.at_least("MiscStats/LocationsDiscovered", all)?;
            count += added;
        }
        if wanted.contains(&&World::Region) {
            if !world().iter().all(|(id, w)| *w != World::Region || done.contains(id)) {
                return err("Choose all ten regions together. Nothing was changed");
            }
            count += self.extend_set("MapRegionsStateBrio", "MapRegionsSaveState", catalog().regions.iter().copied())?.0;
            self.clear_fog()?;
        }
        let chapters: HashSet<u64> = wanted.iter().filter_map(|w| if let World::Story(c, _) = w { Some(*c) } else { None }).collect();
        if !chapters.is_empty() {
            count += self.put_stories(&chapters, done)?;
        }
        Ok(count)
    }

    fn put_stories(&mut self, chapters: &HashSet<u64>, done: &HashSet<u64>) -> Result<usize> {
        const NAME: (&str, &str) = ("BucketListChallengeState", "HorizonStoryChapterState");
        let wrong = || unknown("the stories");
        let mut data = self.named_record(NAME.0, NAME.1, NAME.1).ok_or_else(wrong)?.data.clone();
        let fits = u32_at(&data, 0) == Some(2) && u32_at(&data, 4).is_some_and(|n| n <= LIMIT && data.len() == 8 + n as usize * 24);
        if !fits || !data[8..].as_chunks::<24>().0.iter().all(|e| e[8] <= 1 && e[9] <= 1 && e[10] <= 1 && e[15] <= 1 && u32_at(e, 11) <= Some(3)) {
            return Err(wrong());
        }
        let mut count = 0;
        for chapter in chapters {
            let at = (8..data.len()).step_by(24).find(|at| u64_at(&data, *at) == Some(*chapter)).ok_or_else(wrong)?;
            let stars = done.iter().filter_map(|id| if let Some(World::Story(c, s)) = world().get(id) { (c == chapter).then_some(u32::from(*s)) } else { None }).max().unwrap_or(0);
            let old = u32_at(&data, at + 11).unwrap_or(0);
            count += usize::from(data[at + 8] == 0 || old < stars);
            data[at + 8] = 1;
            put32(&mut data, at + 11, old.max(stars));
        }
        self.set_record(NAME.0, data);
        Ok(count)
    }

    /// Clears the fog of the map: a picture of 1024 x 1024 behind three lists.
    fn clear_fog(&mut self) -> Result<()> {
        const NAME: (&str, &str) = ("DiscoveryStateBrio", "DiscoveryState");
        const SIZE: usize = 1024 * 1024;
        let wrong = || unknown("the fog of the map");
        let mut data = self.named_record(NAME.0, NAME.1, NAME.1).ok_or_else(wrong)?.data.clone();
        let mut at = 4;
        for _ in 0..3 {
            let count = u32_at(&data, at).filter(|n| *n <= LIMIT).ok_or_else(wrong)?;
            at += 4 + count as usize * 8;
        }
        if u32_at(&data, 0) != Some(2) || [0, 4, 8].map(|i| u32_at(&data, at + i)) != [Some(1024), Some(1024), Some(SIZE as u32)] || data.len() - at != SIZE + 136 {
            return Err(wrong());
        }
        data[at + 12..at + 12 + SIZE].fill(0);
        self.set_record(NAME.0, data);
        Ok(())
    }

    /// Number of the wristband, see `WRISTBANDS`
    pub fn wristband(&self) -> Option<u8> {
        band_place(&self.named_record("Stats", "StatsSaveState", "StatsSaveState")?.data).map(|p| p.1)
    }
    /// Gives a wristband with the points and festival sites that belong to it.
    pub fn set_wristband(&mut self, band: u8) -> Result<()> {
        self.safely(|s| s.put_wristband(band, false))
    }

    fn put_wristband(&mut self, band: u8, keep_points: bool) -> Result<()> {
        const BANDS: (&str, &str) = ("PlayerWristbandSaveState", "WristbandSaveState");
        const FEATURES: (&str, &str) = ("CampaignUnlockSaveState", "CampaignFeatureUnlockSaveState");
        let wrong = || unknown("the wristband");
        let named = |(name, kind): (&str, &str)| self.named_record(name, kind, kind).map(|r| r.data.clone()).ok_or_else(wrong);
        let (bands, mut stats, features) = (named(BANDS)?, named(("Stats", "StatsSaveState"))?, named(FEATURES)?);
        let earned = bands.len().checked_sub(9).filter(|n| *n < 8 && u32_at(&bands, 0) == Some(1) && u32_at(&bands, 4) == Some(*n as u32 + 1)).ok_or_else(wrong)?;
        if band > 7 || !bands[8..].iter().copied().eq(0..=earned as u8) {
            return Err(wrong());
        }
        let (at, current, present) = band_place(&stats).ok_or_else(wrong)?;
        let mut names = read_names(&features).ok_or_else(wrong)?;
        let points = self.bucket(FESTIVAL.0, FESTIVAL.1, FESTIVAL.2).ok_or_else(wrong)?;
        for (site, on) in [("main_outpost_festival_save_state", band >= 1), ("legend_island_outpost_festival_save_state", band == 7)] {
            for id in ["Activated", "Built"] {
                self.set_field(site, "FestivalSiteState", id, "bool", on.to_string())?;
            }
        }
        let mut list = vec![1, 0, 0, 0, band + 1, 0, 0, 0];
        list.extend(0..=band);
        self.set_record(BANDS.0, list);
        if present {
            put64(&mut stats, at + 20, band.into());
        } else if band > 0 {
            put32(&mut stats, at + 8, 1);
            let new = [TRACK.to_le_bytes(), u64::from(band).to_le_bytes()].concat();
            stats.splice(at + 12..at + 12, new);
        }
        self.set_record("Stats", stats);
        let legend = "FestivalLegend";
        if names.iter().any(|n| n == legend) != (band == 7) {
            names.retain(|n| n != legend);
            if band == 7 {
                names.push(legend.into());
            }
            names.sort();
            let mut data = [0u32.to_le_bytes(), (names.len() as u32).to_le_bytes(), [0; 4]].concat();
            for name in &names {
                data.extend((name.len() as u32).to_le_bytes());
                data.extend(name.as_bytes());
            }
            self.set_record(FEATURES.0, data);
        }
        let goal = BAND_POINTS[usize::from(band)];
        let above = band < 7 && points >= BAND_POINTS[usize::from(band) + 1];
        if !keep_points && (band < current.max(earned as u8) || points < goal || above) {
            self.set_bucket(FESTIVAL.0, goal)?;
        }
        Ok(())
    }
}

const TRACK: u64 = 0x949D_BE18_4554_5D4D;

/// Where the statistics hold the wristband: place, value, and whether there is a value
fn band_place(data: &[u8]) -> Option<(usize, u8, bool)> {
    const ID: u64 = 0x5FB8_9E7F_5981_EAF8;
    const NEXT: u64 = 0x6094_2A5B_203C_8F1C;
    let count = u32_at(data, 4)?;
    if u32_at(data, 0)? != 2 || count == 0 || count > LIMIT {
        return None;
    }
    let id = ID.to_le_bytes();
    let mut found = data[8..].windows(8).enumerate().filter(|(_, w)| *w == id);
    let at = 8 + found.next()?.0;
    if found.next().is_some() {
        return None;
    }
    let (value, end) = match u32_at(data, at + 8)? {
        0 => (0, at + 12),
        1 if u64_at(data, at + 12)? == TRACK => (u64_at(data, at + 20)?, at + 28),
        _ => return None,
    };
    let fits = value <= 7 && u64_at(data, end)? == NEXT && u32_at(data, end + 8)? <= LIMIT;
    fits.then_some((at, value as u8, end == at + 28))
}

fn read_names(data: &[u8]) -> Option<Vec<String>> {
    if u32_at(data, 0)? != 0 || u32_at(data, 8)? != 0 || u32_at(data, 4)? > 1000 {
        return None;
    }
    let (mut at, mut out) = (12, Vec::new());
    for _ in 0..u32_at(data, 4)? {
        let size = u32_at(data, at)? as usize;
        let name = String::from_utf8(data.get(at + 4..at + 4 + size)?.to_vec()).ok()?;
        if name.is_empty() || out.contains(&name) || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return None;
        }
        out.push(name);
        at += 4 + size;
    }
    (at == data.len()).then_some(out)
}

/// Results of races, and of the collections they belong to
#[derive(PartialEq)]
struct Career {
    version: u32,
    races: Vec<RaceResult>,
    collections: Vec<RaceResult>,
    rest: Vec<u8>,
}
#[derive(PartialEq, Clone)]
struct RaceResult {
    id: u32,
    completed: u32,
    best: u32,
    modes: Vec<(String, u32)>,
}

impl Career {
    fn read(b: &[u8]) -> Option<Self> {
        let version = u32_at(b, 0).filter(|v| (1..=2).contains(v))?;
        let mut at = 4;
        let mut results = || -> Option<Vec<RaceResult>> {
            let count = u32_at(b, at).filter(|n| *n <= LIMIT)?;
            at += 4;
            let mut out: Vec<RaceResult> = Vec::new();
            for _ in 0..count {
                let [id, inner, completed, best, modes, high] = [0, 4, 8, 12, 16, 20].map(|i| u32_at(b, at + i));
                let (id, count) = (id?, modes?);
                if inner? != 1 || high? != 0 || count > 1024 || out.last().is_some_and(|l| l.id >= id) {
                    return None;
                }
                at += 24;
                let mut modes = Vec::new();
                for _ in 0..count {
                    let size = u32_at(b, at)? as usize;
                    modes.push((String::from_utf8(b.get(at + 4..at.checked_add(4 + size)?)?.to_vec()).ok()?, u32_at(b, at + 4 + size)?));
                    at += 8 + size;
                }
                out.push(RaceResult { id, completed: completed?, best: best?, modes });
            }
            Some(out)
        };
        let (races, collections) = (results()?, results()?);
        (b.len() >= at + 4).then(|| Self { version, races, collections, rest: b[at..].to_vec() })
    }
    fn write(&self) -> Vec<u8> {
        let mut out = self.version.to_le_bytes().to_vec();
        for list in [&self.races, &self.collections] {
            out.extend((list.len() as u32).to_le_bytes());
            for r in list {
                [r.id, 1, r.completed, r.best, r.modes.len() as u32, 0].iter().for_each(|v| out.extend(v.to_le_bytes()));
                for (name, best) in &r.modes {
                    out.extend((name.len() as u32).to_le_bytes());
                    out.extend(name.as_bytes());
                    out.extend(best.to_le_bytes());
                }
            }
        }
        out.extend(&self.rest);
        out
    }
}

/// Enters a result if it is better than the old one.
fn update(list: &mut Vec<RaceResult>, id: u32, place: u32, mode: Option<&str>) -> bool {
    let at = list.partition_point(|r| r.id < id);
    let old = list.get(at).filter(|r| r.id == id).cloned();
    let better = |old: u32| if (1..u32::MAX).contains(&old) { old.min(place) } else { place };
    let mut new = old.clone().unwrap_or(RaceResult { id, completed: 0, best: 0, modes: Vec::new() });
    new.completed = new.completed.max(1);
    new.best = better(new.best);
    if let Some(mode) = mode {
        match new.modes.iter_mut().find(|m| m.0 == mode) {
            Some(m) => m.1 = better(m.1),
            None => new.modes.push((mode.into(), place)),
        }
    }
    let changed = old.as_ref() != Some(&new);
    if old.is_some() {
        list[at] = new;
    } else {
        list.insert(at, new);
    }
    changed
}
