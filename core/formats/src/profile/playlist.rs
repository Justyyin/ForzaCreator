//! The Festival Playlist of an FH6 save. The layout follows the Forza Mod Tool by JXRDN and Draff.
//! Rewards are never touched, only activities and points.

use super::{
    Profile,
    catalog::{Series, catalog},
    unlocks::{u32_at, u64_at},
};
use crate::{Error, Result, err};
use std::collections::HashSet;

const RECORD: &str = "FestivalPassSaveState";
const TRACK: i32 = 820;
const MAX: usize = 4096;
const HISTORY: (&str, &str, &str) = ("CurrencyBucket_CollectionCategoryProgress_cc_festival_playlist", "cc_festival_playlist", "CollectionCategoryProgress");
pub const SEASONS: [&str; 4] = ["Summer", "Autumn", "Winter", "Spring"];

#[derive(Debug, Clone, PartialEq)]
pub struct Playlist {
    pub series: u32,
    pub name: String,
    pub points: i32,
    pub maximum: i32,
    /// Points of the seasons the save has
    pub seasons: Vec<(u32, i32)>,
    /// Why it cannot be completed
    pub problem: Option<&'static str>,
}

/// Progress of activities: number and one value per stage
type Entries = Vec<(u64, Vec<f32>)>;
type Tracks = Vec<(i32, i32)>;
/// Seasons with their kinds of activities
type Seasons = Vec<(u32, Vec<(u32, Entries)>)>;

struct State {
    /// Everything before the points, kept as it is
    head: Vec<u8>,
    points: Vec<(u32, i32)>,
    seasons: Vec<(u32, Vec<(u32, i32)>)>,
    /// Series, a number of the game, highest points, and those per track
    maxima: Vec<(u32, u64, i32, Tracks)>,
    /// Series and its seasons
    activities: Vec<(u32, Seasons)>,
    /// Clock values
    clocks: Vec<u8>,
    tracks: Vec<(u32, Tracks)>,
    seen: Vec<u32>,
    total: i32,
    rewards: Vec<u8>,
}

struct Read<'a> {
    b: &'a [u8],
    at: usize,
}
impl Read<'_> {
    fn u32(&mut self) -> Option<u32> {
        self.at += 4;
        u32_at(self.b, self.at - 4)
    }
    fn u64(&mut self) -> Option<u64> {
        self.at += 8;
        u64_at(self.b, self.at - 8)
    }
    fn points(&mut self) -> Option<i32> {
        self.u32()?.try_into().ok()
    }
    /// A list whose entries start with a number that is there only once
    fn list<T>(&mut self, max: usize, mut entry: impl FnMut(&mut Self, u32) -> Option<T>) -> Option<Vec<(u32, T)>> {
        let count = self.u32()? as usize;
        let mut seen = HashSet::new();
        if count > max {
            return None;
        }
        (0..count)
            .map(|_| {
                let id = self.u32()?;
                let value = entry(self, id)?;
                seen.insert(id).then_some((id, value))
            })
            .collect()
    }
    fn rewards(&mut self) -> Option<()> {
        for _ in 0..self.u32().filter(|n| *n <= 10_000)? {
            let id = self.u64()?;
            let flags = self.b.get(self.at..self.at + 3)?;
            if id == 0 || flags.iter().any(|f| *f > 1) {
                return None;
            }
            self.at += 3;
        }
        Some(())
    }
    fn tracks(&mut self) -> Option<Tracks> {
        Some(self.list(64, |r, _| r.points())?.into_iter().map(|(t, p)| (t as i32, p)).collect())
    }
}

fn read(b: &[u8]) -> Option<State> {
    let mut r = Read { b, at: 0 };
    if !matches!(r.u32()?, 2 | 4 | 5) || b.len() > 2_000_000 {
        return None;
    }
    let season = |id: u32| (id < 4).then_some(());
    r.list(MAX, |r, _| r.list(4, |r, s| season(s).and_then(|_| r.rewards())).map(|_| ()))?;
    r.list(MAX, |r, _| r.rewards())?;
    let head = b[..r.at].to_vec();
    let points = r.list(MAX, |r, _| r.points())?;
    let of = |id: u32| points.iter().find(|p| p.0 == id).map(|p| p.1);
    let seasons = r.list(MAX, |r, id| {
        let list = r.list(4, |r, s| season(s).and_then(|_| r.points()))?;
        // Activities of a whole series can add points of their own.
        (list.iter().map(|s| i64::from(s.1)).sum::<i64>() <= of(id)?.into()).then_some(list)
    })?;
    let maxima = r.list(MAX, |r, _| {
        let (number, most, tracks) = (r.u64()?, r.points()?, r.tracks()?);
        (tracks.iter().map(|t| i64::from(t.1)).sum::<i64>() == i64::from(most)).then_some((number, most, tracks))
    })?;
    if r.u32()? != 0 {
        return None;
    }
    let activities = r.list(MAX, |r, id| {
        of(id)?;
        r.list(4, |r, s| {
            season(s)?;
            r.list(128, |r, _| {
                let (mut out, mut seen) = (Entries::new(), HashSet::new());
                for _ in 0..r.u32().filter(|n| *n <= 4096)? {
                    let (id, count) = (r.u64()?, r.u32().filter(|n| (1..=64).contains(n))?);
                    let values = (0..count).map(|_| r.u32().map(f32::from_bits).filter(|v| (0.0..=1.0).contains(v))).collect::<Option<_>>()?;
                    if id == 0 || !seen.insert(id) {
                        return None;
                    }
                    out.push((id, values));
                }
                Some(out)
            })
        })
    })?;
    let start = r.at;
    for _ in 0..2 {
        r.list(MAX, |r, id| of(id).and_then(|_| r.list(4, |r, s| season(s).and_then(|_| r.u32()))).map(|_| ()))?;
    }
    let clocks = b[start..r.at].to_vec();
    let tracks = r.list(MAX, |r, id| of(id).and_then(|_| r.tracks()))?;
    let seen = (0..r.u32().filter(|n| *n as usize <= points.len() && *n > 0)?).map(|_| r.u32().filter(|id| of(*id).is_some())).collect::<Option<Vec<_>>>()?;
    let total = r.points()?;
    let sum: i64 = points.iter().map(|p| i64::from(p.1)).sum();
    let rewards = b.get(r.at..)?.to_vec();
    r.rewards()?;
    let missing = points.iter().any(|p| p.1 > 0 && !tracks.iter().any(|t| t.0 == p.0));
    let state = State { head, points, seasons, maxima: maxima.into_iter().map(|(id, (n, m, t))| (id, n, m, t)).collect(), activities, clocks, tracks, seen, total, rewards };
    (r.at == b.len() && sum == i64::from(total) && !missing && write(&state) == b).then_some(state)
}

fn write(s: &State) -> Vec<u8> {
    fn tracks(out: &mut Vec<u8>, list: &Tracks) {
        out.extend((list.len() as u32).to_le_bytes());
        list.iter().for_each(|(t, p)| out.extend([t.to_le_bytes(), p.to_le_bytes()].concat()));
    }
    let mut out = s.head.clone();
    let count = |out: &mut Vec<u8>, n: usize| out.extend((n as u32).to_le_bytes());
    count(&mut out, s.points.len());
    s.points.iter().for_each(|(id, p)| out.extend([id.to_le_bytes(), p.to_le_bytes()].concat()));
    count(&mut out, s.seasons.len());
    for (id, list) in &s.seasons {
        out.extend(id.to_le_bytes());
        count(&mut out, list.len());
        list.iter().for_each(|(id, p)| out.extend([id.to_le_bytes(), p.to_le_bytes()].concat()));
    }
    count(&mut out, s.maxima.len());
    for (id, number, most, list) in &s.maxima {
        out.extend(id.to_le_bytes());
        out.extend(number.to_le_bytes());
        out.extend(most.to_le_bytes());
        tracks(&mut out, list);
    }
    out.extend([0; 4]);
    count(&mut out, s.activities.len());
    for (id, seasons) in &s.activities {
        out.extend(id.to_le_bytes());
        count(&mut out, seasons.len());
        for (season, kinds) in seasons {
            out.extend(season.to_le_bytes());
            count(&mut out, kinds.len());
            for (kind, entries) in kinds {
                out.extend(kind.to_le_bytes());
                count(&mut out, entries.len());
                for (id, values) in entries {
                    out.extend(id.to_le_bytes());
                    count(&mut out, values.len());
                    values.iter().for_each(|v| out.extend(v.to_le_bytes()));
                }
            }
        }
    }
    out.extend(&s.clocks);
    count(&mut out, s.tracks.len());
    for (id, list) in &s.tracks {
        out.extend(id.to_le_bytes());
        tracks(&mut out, list);
    }
    count(&mut out, s.seen.len());
    s.seen.iter().for_each(|id| out.extend(id.to_le_bytes()));
    out.extend(s.total.to_le_bytes());
    out.extend(&s.rewards);
    out
}

/// The entry with this number, added if it is missing
fn entry<K: PartialEq, T: Default>(list: &mut Vec<(K, T)>, id: K) -> &mut T {
    let at = list.iter().position(|e| e.0 == id).unwrap_or_else(|| {
        list.push((id, T::default()));
        list.len() - 1
    });
    &mut list[at].1
}

impl State {
    fn points_of(&self, id: u32) -> i32 {
        self.points.iter().find(|p| p.0 == id).map_or(0, |p| p.1)
    }
    fn tracks_fit(&self, id: u32) -> bool {
        self.tracks.iter().find(|t| t.0 == id).map_or(0, |t| t.1.iter().map(|t| i64::from(t.1)).sum::<i64>()) == i64::from(self.points_of(id))
    }
    fn problem(&self, series: Option<&Series>, id: u32) -> Option<&'static str> {
        let Some(series) = series else { return Some("This series is newer than the list of ForzaCreator") };
        let Some(most) = self.maxima.iter().find(|m| m.0 == id) else { return Some("Open the Festival Playlist in the game once, so that it creates this series") };
        if !most.3.iter().all(|t| if t.0 == TRACK { t.1 == most.2 } else { t.1 == 0 }) || !most.3.iter().any(|t| t.0 == TRACK) {
            return Some("This series counts its points in an unknown way");
        }
        (self.points_of(id) > series.points()).then_some("The save has more points than this series offers")
    }
}

fn unknown() -> Error {
    Error("The save stores the Festival Playlist in an unknown way. Nothing was changed".into())
}

impl Profile {
    fn playlist_state(&self) -> Result<State> {
        read(&self.record(RECORD, RECORD).ok_or_else(unknown)?.data).ok_or_else(unknown)
    }

    pub fn playlists(&self) -> Result<Vec<Playlist>> {
        let state = self.playlist_state()?;
        let known = &catalog().playlists;
        let mut ids: Vec<u32> = known.iter().map(|s| s.id).chain(state.points.iter().map(|p| p.0)).chain(state.maxima.iter().map(|m| m.0)).filter(|id| *id != 0).collect();
        ids.sort_unstable_by(|a, b| b.cmp(a));
        ids.dedup();
        let show = |id: u32| {
            let series = known.iter().find(|s| s.id == id);
            let mut seasons = state.seasons.iter().find(|s| s.0 == id).map(|s| s.1.clone()).unwrap_or_default();
            seasons.sort_unstable();
            Playlist {
                series: id,
                name: series.map_or_else(|| "Playlist".into(), |s| s.name.clone()),
                points: state.points_of(id),
                maximum: series.map(Series::points).or_else(|| state.maxima.iter().find(|m| m.0 == id).map(|m| m.2)).unwrap_or(0),
                seasons,
                problem: state.problem(series, id),
            }
        };
        Ok(ids.into_iter().map(show).collect())
    }

    /// Sets the points of a season. Series, track and total follow.
    pub fn set_season_points(&mut self, series: u32, season: u32, points: i32) -> Result<()> {
        let mut state = self.playlist_state()?;
        let old = state.seasons.iter().find(|s| s.0 == series).and_then(|s| s.1.iter().find(|s| s.0 == season)).ok_or_else(unknown)?.1;
        if !state.tracks_fit(series) {
            return err("The points of this series do not fit together. Complete the whole series instead");
        }
        let change = points - old;
        let track = state.tracks.iter().find(|t| t.0 == series).and_then(|t| t.1.iter().find(|t| t.0 == TRACK)).map_or(0, |t| t.1);
        if points < 0 || track + change < 0 {
            return err("These points belong to another track. Nothing was changed");
        }
        *entry(entry(&mut state.seasons, series), season) = points;
        *entry(&mut state.points, series) += change;
        *entry(entry(&mut state.tracks, series), TRACK) = track + change;
        if track + change == 0 {
            entry(&mut state.tracks, series).retain(|t| t.0 != TRACK);
            state.tracks.retain(|t| !t.1.is_empty());
        }
        state.total += change;
        self.safely(|s| s.put_playlist(&state))
    }

    /// Completes all activities of a series and gives how many were open.
    pub fn complete_playlist(&mut self, id: u32) -> Result<usize> {
        let mut state = self.playlist_state()?;
        let series = catalog().playlists.iter().find(|s| s.id == id);
        if let Some(problem) = state.problem(series, id) {
            return err(problem);
        }
        let Some(series) = series else { return err("This series is not known") };
        let history = self.bucket(HISTORY.0, HISTORY.1, HISTORY.2).ok_or_else(unknown)?;
        let mut open = 0;
        let seasons = entry(&mut state.activities, id);
        for season in &series.seasons {
            for activity in &season.activities {
                let values = entry(entry(entry(seasons, season.index), activity.kind), activity.id);
                if values.len() != activity.stages || values.iter().any(|v| *v < 1.0) {
                    *values = vec![1.0; activity.stages];
                    open += 1;
                }
            }
        }
        let most = series.points();
        let gain = most - state.points_of(id);
        *entry(&mut state.points, id) = most;
        *entry(&mut state.seasons, id) = series.seasons.iter().map(|s| (s.index, s.points())).collect();
        *entry(&mut state.tracks, id) = vec![(TRACK, most)];
        for m in state.maxima.iter_mut().filter(|m| m.0 == id) {
            m.2 = most;
            *entry(&mut m.3, TRACK) = most;
        }
        if !state.seen.contains(&id) {
            state.seen.push(id);
        }
        state.total += gain;
        let history = (history + gain).max(state.total);
        self.safely(|s| {
            s.put_playlist(&state)?;
            s.set_bucket(HISTORY.0, history)?;
            Ok(open)
        })
    }

    fn put_playlist(&mut self, state: &State) -> Result<()> {
        let data = write(state);
        if read(&data).is_none() {
            return Err(unknown());
        }
        self.set_record(RECORD, data);
        Ok(())
    }
}

/// Parts of a made-up record for tests
#[cfg(test)]
pub(super) fn sample() -> Vec<u8> {
    let head = [4u32, 0, 0].map(u32::to_le_bytes).concat();
    let state = State {
        head,
        points: vec![(1, 5), (2, 0)],
        seasons: vec![(1, vec![(0, 5), (1, 0)])],
        maxima: vec![(1, 7, 9, vec![(TRACK, 9)]), (2, 8, 9, vec![(TRACK, 9)])],
        activities: vec![(1, vec![(0, vec![(0, vec![(80_001, vec![0.5])])])])],
        clocks: vec![0; 8],
        tracks: vec![(1, vec![(TRACK, 5)])],
        seen: vec![1],
        total: 5,
        rewards: vec![0; 4],
    };
    write(&state)
}
