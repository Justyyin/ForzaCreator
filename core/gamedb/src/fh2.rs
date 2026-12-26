//! Career of an FH2 save, as far as its database holds it: championships, unlocks, perks and photos.
//! The rules follow the Forza Mod Tool by JXRDN and Draff.

use crate::{Database, Result, err};
use std::{collections::HashSet, sync::LazyLock};

struct Championship {
    id: i64,
    destination: i64,
    finale: bool,
    /// Event and race
    races: Vec<(i64, i64)>,
}
static LIST: LazyLock<(Vec<Championship>, HashSet<i64>)> = LazyLock::new(|| {
    let number = |t: &str| t.parse::<i64>().expect("the list is part of the program");
    let numbers = |t: &str| t.split(' ').map(number).collect();
    let (mut list, mut photos) = (Vec::new(), HashSet::new());
    for line in include_str!("fh2.tsv").lines().filter(|l| !l.starts_with('#')) {
        match line.split('\t').collect::<Vec<_>>()[..] {
            ["photos", cars] => photos = numbers(cars),
            [id, destination, finale, races] => list.push(Championship {
                id: number(id),
                destination: number(destination),
                finale: finale == "1",
                races: races.split(' ').filter_map(|r| r.split_once(':')).map(|(e, r)| (number(e), number(r))).collect(),
            }),
            _ => {}
        }
    }
    (list, photos)
});

pub const DESTINATIONS: [(i64, &str); 7] =
    [(3, "Sisteron"), (4, "Nice Masséna"), (5, "Saint-Martin"), (6, "Castelletto"), (7, "Montellino"), (8, "San Giovanni"), (ISLAND, "Storm Island")];
pub const ISLAND: i64 = 9;
const FINALE: i64 = 201;
const POINTS: [i64; 12] = [20, 16, 14, 12, 10, 8, 6, 5, 4, 3, 2, 1];
pub const PERKS: i64 = 25;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    pub won: usize,
    pub total: usize,
    pub races_won: usize,
    pub races: usize,
}

/// What was entered into the database. The settings and the progress of the save have to follow.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Career {
    pub championships: u32,
    pub races: u32,
    /// New results of the finale on the mainland
    pub finales: u32,
}

fn prefix(island: bool) -> &'static str {
    if island { "IslandCareer" } else { "Career" }
}
fn chosen(destination: Option<i64>) -> impl Iterator<Item = &'static Championship> {
    // The finale of the island belongs to its story.
    LIST.0.iter().filter(move |c| !c.finale && destination.map_or(c.destination != ISLAND, |d| d == c.destination))
}

impl Database {
    fn won_races(&self, table: &str, key: &str) -> Result<HashSet<i64>> {
        Ok(self.list(&format!("SELECT {key} FROM main.{table} WHERE Place=1 AND TargetAchieved IN (0,100)"), &[])?.into_iter().collect())
    }

    pub fn championships(&self, destination: i64) -> Result<Progress> {
        let table = prefix(destination == ISLAND);
        let won: HashSet<i64> = self.list(&format!("SELECT CampaignId FROM main.{table}_ChampionshipsWon"), &[])?.into_iter().collect();
        let races = self.won_races("Career_RaceResults", "RaceId")?;
        let mut out = Progress::default();
        for c in chosen(Some(destination)) {
            out.total += 1;
            out.won += usize::from(won.contains(&c.id));
            out.races += c.races.len();
            out.races_won += c.races.iter().filter(|r| races.contains(&r.1)).count();
        }
        Ok(out)
    }

    /// The twelve drivers, the player first: number, kind, offline, friend
    fn drivers(&self, table: &str) -> Result<Vec<(String, i64, i64, i64)>> {
        let sql = format!("SELECT PlayerXUID,PlayerType,OfflineDrivatar,Friend FROM main.{table}_ChampionshipStandings ORDER BY PlayerType=1 DESC,Points DESC,rowid");
        let mut statement = self.connection.prepare(&sql)?;
        let list = statement.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        let known = list.iter().enumerate().all(|(i, d)| !d.0.is_empty() && (d.1, d.2, d.3) == if i == 0 { (1, 0, 0) } else { (0, 1, 0) });
        if list.len() != 12 || !known {
            return err("The save needs a championship with eleven offline drivers. Start one in the game and save");
        }
        Ok(list)
    }

    fn check_career(&self, island: bool) -> Result<()> {
        let table = prefix(island);
        if self.one::<i64>("SELECT COUNT(*) FROM main.sqlite_master WHERE type='trigger'", &[])? != Some(0) {
            return err("The database of this save has triggers this program does not know");
        }
        let known: HashSet<i64> = LIST.0.iter().filter(|c| (c.destination == ISLAND) == island).map(|c| c.id).collect();
        let done: HashSet<i64> = self.list(&format!("SELECT CampaignId FROM main.{table}_ChampionshipsCompleted WHERE Won=1"), &[])?.into_iter().collect();
        let won: HashSet<i64> = self.list(&format!("SELECT CampaignId FROM main.{table}_ChampionshipsWon"), &[])?.into_iter().collect();
        if done != won || !won.is_subset(&known) {
            return err("The championships in this save do not fit together");
        }
        let history = self.one::<i64>(&format!("SELECT COUNT(*) FROM main.{table}_ChampionshipHistory"), &[])?;
        if island && history != Some(0) {
            return err("This save stores the history of Storm Island in an unknown way");
        }
        let uneven = "SELECT COUNT(*) FROM (SELECT OrderIndex FROM main.Career_ChampionshipHistory GROUP BY OrderIndex HAVING COUNT(*)<>12)";
        let gaps = "SELECT COALESCE(MAX(OrderIndex)+1,0)-COUNT(DISTINCT OrderIndex) FROM main.Career_ChampionshipHistory";
        if !island && (self.one::<i64>(uneven, &[])? != Some(0) || self.one::<i64>(gaps, &[])? != Some(0)) {
            return err("The history of the championships does not fit together");
        }
        Ok(())
    }

    /// Wins championships: those of a destination, or all of the mainland with the end of the story. `current` is the
    /// running championship, `finals` how often the settings still miss the finale.
    pub fn win_championships(&mut self, destination: Option<i64>, current: i64, finals: u32) -> Result<Career> {
        let island = destination == Some(ISLAND);
        let table = prefix(island);
        self.check_career(island)?;
        let drivers = self.drivers(table)?;
        let won: HashSet<i64> = self.list(&format!("SELECT CampaignId FROM main.{table}_ChampionshipsWon"), &[])?.into_iter().collect();
        let list: Vec<&Championship> = chosen(destination).collect();
        let (race_wins, event_wins) = (self.won_races("Career_RaceResults", "RaceId")?, self.won_races("Career_EventResults", "EventId")?);
        let open: Vec<(i64, i64)> = list.iter().flat_map(|c| &c.races).copied().filter(|r| !race_wins.contains(&r.1)).collect();
        if list.iter().flat_map(|c| &c.races).any(|r| race_wins.contains(&r.1) != event_wins.contains(&r.0)) {
            return err("The results of races and events do not fit together");
        }
        let mut out = Career { races: open.len() as u32, ..Default::default() };
        self.atomic(|db| {
            let win = |table: &str, key: &str, id: i64, times: i64| {
                let sql = format!("INSERT INTO main.{table} ({key},Place,TargetAchieved,TimesCompleted) VALUES (?1,1,100,?2) ON CONFLICT({key}) DO UPDATE SET Place=1,TargetAchieved=100,TimesCompleted=TimesCompleted+?2");
                db.exec(&sql, &[&id, &times])
            };
            for (event, race) in &open {
                win("Career_RaceResults", "RaceId", *race, 1)?;
                win("Career_EventResults", "EventId", *event, 1)?;
            }
            for c in list.iter().filter(|c| !won.contains(&c.id)) {
                db.exec(&format!("INSERT INTO main.{table}_ChampionshipsCompleted (CampaignId,Won,BestFinishPosition) VALUES (?,1,0) ON CONFLICT(CampaignId) DO UPDATE SET Won=1,BestFinishPosition=0"), &[&c.id])?;
                db.exec(&format!("INSERT INTO main.{table}_ChampionshipsWon (CampaignId) VALUES (?)"), &[&c.id])?;
                if !island {
                    let order: i64 = db.one("SELECT COUNT(DISTINCT OrderIndex) FROM main.Career_ChampionshipHistory", &[])?.unwrap_or(0);
                    for (place, d) in drivers.iter().enumerate() {
                        let sql = "INSERT INTO main.Career_ChampionshipHistory (CampaignId,OrderIndex,PlayerXUID,Position,PlayerType,OfflineDrivatar,Friend) VALUES (?,?,?,?,?,?,?)";
                        db.exec(sql, &[&c.id, &order, &d.0, &(place as i64), &d.1, &d.2, &d.3])?;
                    }
                }
                out.championships += 1;
            }
            if let Some(c) = list.iter().find(|c| c.id == current && (!island || !won.contains(&c.id))) {
                for (event, _) in &c.races {
                    db.exec(&format!("INSERT INTO main.{table}_ChampionshipEventsCompleted (EventId) VALUES (?) ON CONFLICT(EventId) DO NOTHING"), &[event])?;
                }
                for (d, points) in drivers.iter().zip(POINTS) {
                    db.exec(&format!("UPDATE main.{table}_ChampionshipStandings SET Points=? WHERE PlayerXUID=?"), &[&(points * c.races.len() as i64), &d.0])?;
                }
            }
            if destination.is_none() {
                out.finales = db.finish_story(finals, &win)?;
            }
            Ok(())
        })?;
        self.check_career(island)?;
        Ok(out)
    }

    /// Unlocks all destinations and events of the mainland and wins its finale as often as it is missing.
    fn finish_story(&self, missing: u32, win: &dyn Fn(&str, &str, i64, i64) -> Result<usize>) -> Result<u32> {
        let order = self.list::<i64>("SELECT Id FROM main.Career_Playthrough ORDER BY PlaythroughOrder", &[])?;
        if order != [1, 2, 3, 4, 5] {
            return err("This save stores the road trips in an unknown way");
        }
        for (id, _) in DESTINATIONS.iter().filter(|d| d.0 != ISLAND) {
            self.unlock_in("Career_DestinationUnlock", "UnlockId", *id)?;
        }
        for event in chosen(None).flat_map(|c| &c.races).map(|r| r.0).chain([FINALE]) {
            self.unlock_in("Career_EventUnlock", "UnlockId", event)?;
        }
        let times = |table: &str, key: &str| self.one::<i64>(&format!("SELECT TimesCompleted FROM main.{table} WHERE {key}=? AND TargetAchieved=100"), &[&FINALE]);
        let (races, events) = (times("Career_RaceResults", "RaceId")?, times("Career_EventResults", "EventId")?);
        if races != events {
            return err("The results of the finale do not fit together");
        }
        let won = self.won_races("Career_EventResults", "EventId")?.contains(&FINALE);
        // The story has the finale twice.
        let count = i64::from(missing).max(2 - races.unwrap_or(0)).max(i64::from(!won));
        if count > 0 {
            win("Career_RaceResults", "RaceId", FINALE, count)?;
            win("Career_EventResults", "EventId", FINALE, count)?;
        }
        Ok(count as u32)
    }

    fn unlock_in(&self, table: &str, key: &str, id: i64) -> Result<usize> {
        self.exec(&format!("INSERT INTO main.{table} ({key}) SELECT ?1 WHERE NOT EXISTS (SELECT 1 FROM main.{table} WHERE {key}=?1)"), &[&id])
    }

    pub fn perks(&self) -> Result<usize> {
        let list = self.list::<i64>("SELECT UnlockId FROM main.PerkUnlock", &[])?;
        if list.iter().any(|id| !(0..PERKS).contains(id)) { err("This save has perks this program does not know") } else { Ok(list.len()) }
    }
    pub fn unlock_perks(&mut self) -> Result<()> {
        self.perks()?;
        self.atomic(|db| (0..PERKS).try_for_each(|id| db.unlock_in("PerkUnlock", "UnlockId", id).map(|_| ())))
    }

    /// Enters the owned cars as photographed. Gives how many cars are photographed now.
    pub fn photograph_owned(&mut self) -> Result<usize> {
        let cars: Vec<i64> = self.list("SELECT DISTINCT CarId FROM main.Career_Garage", &[])?.into_iter().filter(|c| LIST.1.contains(c)).collect();
        self.photograph(&cars)?;
        Ok(self.one::<i64>("SELECT COUNT(*) FROM main.PhotoCaptures", &[])?.unwrap_or(0) as usize)
    }
}
