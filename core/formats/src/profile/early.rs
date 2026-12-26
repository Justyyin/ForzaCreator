//! The progress of an FH2 save: experience, boards, speed cameras, roads and the counters of the career.
//! The rules follow the Forza Mod Tool by JXRDN and Draff.

use super::{Profile, unlocks::u32_at};
use crate::{Error, Result, err, revision};
use std::collections::BTreeMap;

const BANDS: [&str; 11] = ["Yellow", "Green", "Blue", "Pink", "Orange", "Purple", "Red", "Turquoise", "Bronze", "Silver", "Gold"];
const LEVELS: u32 = 1000;
const BOARD: &str = "DiscountBoardSaveState";
/// Counter, and the boards it counts by the start of their names
const COUNTERS: [(&str, &str); 6] = [
    ("CompareStats/DiscountBoardsSmashed", ""),
    ("CompareStats/FastTravelBoardsSmashed", "discount_board_travel_"),
    ("CompareStats/SmallValueBoardsSmashed", "discount_board_xp_a_"),
    ("CompareStats/MediumValueBoardsSmashed", "discount_board_xp_b_"),
    ("CompareStats/HighValueBoardsSmashed", "discount_board_xp_c_"),
    ("MiscStats/UpgradesBoardsSmashed", "island_discount_board_upgrades_"),
];
/// Boards on the mainland, and those of Storm Island
const BOARDS: [(&str, usize); 4] = [("travel", 50), ("xp_a", 50), ("xp_b", 35), ("xp_c", 15)];
const ISLAND_BOARDS: &str = "island_discount_board_upgrades_";

fn step(index: u32) -> u32 {
    match index {
        0..14 => 15_000,
        14..149 => 20_000,
        _ => 20_000 + (index - 148) * 300,
    }
}
/// Points at which a level starts
pub fn level_points(level: u32) -> u32 {
    (0..level.clamp(1, LEVELS) - 1).map(step).sum()
}
/// Level, name of the wristband, and the number the save holds
pub fn level(points: u32) -> (u32, &'static str, u32) {
    let (mut index, mut start) = (0, 0);
    while index < LEVELS - 1 && points - start >= step(index) {
        start += step(index);
        index += 1;
    }
    let (band, first) = match index {
        0..14 => (0, 0),
        14..149 => (1 + (index - 14) / 15, 14 + (index - 14) / 15 * 15),
        _ => (10, 149),
    };
    (index + 1, BANDS[band as usize], index - first)
}
/// The last points of the last level
pub fn most_points() -> u32 {
    level_points(LEVELS) + step(LEVELS - 1) - 1
}

/// New results that the database of the save got
#[derive(Debug, Clone, Copy, Default)]
pub struct Won {
    pub championships: u32,
    pub races: u32,
    pub finales: u32,
}

fn unknown(what: &str) -> Error {
    Error(format!("The save stores {what} in an unknown way. Nothing was changed"))
}

impl Profile {
    fn text(&self) -> &str {
        if self.is_folder() { std::str::from_utf8(&self.sections[1]).unwrap_or("") } else { "" }
    }
    fn early(&self, object: &str, id: Option<&str>, name: &str) -> Option<&str> {
        let text = self.text();
        revision::value(text, object, id, name).map(|r| &text[r])
    }
    /// Values are plain words or numbers.
    fn set_early(&mut self, object: &str, id: Option<&str>, name: &str, value: &str) -> Result<()> {
        let place = revision::value(self.text(), object, id, name).ok_or_else(|| unknown(name))?;
        self.sections[1].splice(place, value.bytes());
        Ok(())
    }
    fn career_number(&self, name: &str) -> Result<i64> {
        self.early("CareerState", None, name).and_then(|v| v.parse().ok()).ok_or_else(|| unknown("the career"))
    }
    fn counts(&self, path: &str) -> Result<u32> {
        self.count(path, false).map(|v| v as u32).ok_or_else(|| unknown("its counters"))
    }

    /// Experience in FH2, if all places that hold it agree
    pub fn early_xp(&self) -> Option<u32> {
        let points = self.count("Main/XP", false)? as u32;
        let fits = self.is_folder() && self.count("CompareStats/WristbandLevel", false)? as u32 == points;
        (fits && self.count("Main/XpPendingUpload", false)? == 0 && self.count("Main/Level", false)? as u32 == level(points).2).then_some(points)
    }
    pub fn set_early_xp(&mut self, points: u32) -> Result<()> {
        let points = points.min(most_points());
        if self.early_xp().is_none() {
            return Err(unknown("the experience"));
        }
        for path in ["Main/XP", "CompareStats/WristbandLevel"] {
            self.set_count(path, points.into())?;
        }
        self.set_count("Main/Level", level(points).2.into())
    }

    /// Boards with their names and whether they are collected
    fn early_boards(&self) -> Result<Vec<(String, bool)>> {
        let ids = revision::ids(self.text(), BOARD);
        let state = |id: &&str| match self.early(BOARD, Some(id), "State") {
            Some(s @ ("Undiscovered" | "Discovered" | "Collected")) => Ok(((*id).to_owned(), s == "Collected")),
            _ => Err(unknown("the boards")),
        };
        let list: Vec<(String, bool)> = ids.iter().map(state).collect::<Result<_>>()?;
        let count = |start: &str| list.iter().filter(|b| b.0.starts_with(start)).count();
        let island = [count(ISLAND_BOARDS), count("discount_board_upgrades_")];
        let complete = BOARDS.iter().all(|(group, number)| count(&format!("discount_board_{group}_")) == *number) && island.iter().all(|n| [0, 25].contains(n));
        if !complete || list.len() != 150 + island[0] + island[1] {
            return Err(unknown("the boards"));
        }
        for (path, start) in COUNTERS {
            if self.counts(path)? as usize != Self::smashed(&list, start) {
                return err("The counters of the boards do not fit the boards. Nothing was changed");
            }
        }
        Ok(list)
    }
    fn smashed(list: &[(String, bool)], start: &str) -> usize {
        // The second list of the island is only a copy.
        list.iter().filter(|b| b.1 && b.0.starts_with(start) && !b.0.starts_with("discount_board_upgrades_")).count()
    }
    /// Collected boards and all boards, on the mainland or on Storm Island
    pub fn boards(&self, island: bool) -> Result<(usize, usize)> {
        let list = self.early_boards()?;
        let own = list.iter().filter(|b| if island { b.0.starts_with(ISLAND_BOARDS) } else { !b.0.contains("_upgrades_") });
        Ok(own.fold((0, 0), |n, b| (n.0 + usize::from(b.1), n.1 + 1)))
    }
    pub fn collect_boards(&mut self, island: bool) -> Result<()> {
        let mut next = self.clone();
        let mut list = next.early_boards()?;
        for board in list.iter_mut().filter(|b| if island { b.0.starts_with(ISLAND_BOARDS) } else { !b.0.contains("_upgrades_") }) {
            if !board.1 {
                next.set_early(BOARD, Some(&board.0), "State", "Collected")?;
                board.1 = true;
            }
        }
        for (path, start) in COUNTERS {
            next.set_count(path, Self::smashed(&list, start) as u64)?;
        }
        next.early_boards()?;
        *self = next;
        Ok(())
    }

    fn camera_names(island: bool) -> impl Iterator<Item = String> {
        let (start, traps, zones) = if island { ("pdlc_", 5, 5) } else { ("", 30, 15) };
        (1..=traps).map(move |i| format!("{start}speed_trap_{i:02}")).chain((1..=zones).map(move |i| format!("{start}speed_zone_{i:02}")))
    }
    /// Speed cameras shown on the map, and all of them
    pub fn cameras(&self, island: bool) -> Result<(usize, usize)> {
        let mut out = (0, 0);
        for name in Self::camera_names(island) {
            match self.early("CameraState", Some(&name), "Discovered") {
                Some("true") => out.0 += 1,
                Some("false") => {}
                _ => return Err(unknown("the speed cameras")),
            }
            out.1 += 1;
        }
        Ok(out)
    }
    pub fn show_cameras(&mut self, island: bool) -> Result<()> {
        self.cameras(island)?;
        Self::camera_names(island).try_for_each(|name| self.set_early("CameraState", Some(&name), "Discovered", "true"))
    }

    /// Where the career holds the picture of the discovered roads
    fn early_road_place(&self, island: bool) -> Option<std::ops::Range<usize>> {
        const RECORDS: [(&str, &str, u32); 6] = [
            ("ChampionshipDrivatarsState", "ChampionshipDrivatarsState", 1),
            ("GameDVRState", "GameDVRState", 0),
            ("IslandChampionshipDrivatarsState", "ChampionshipDrivatarsState", 1),
            ("RadioState", "RadioState", 1),
            ("RoadDiscovery", "RoadDiscoveryState", 1),
            ("RoadDiscoveryIsland", "RoadDiscoveryState", 1),
        ];
        let b = &self.sections[2][..];
        let count = u32_at(b, 0).filter(|n| (5..=6).contains(n) && self.is_folder())? as usize;
        let (mut at, mut found) = (4, None);
        for (name, serializer, marker) in &RECORDS[..count] {
            for text in [name, serializer] {
                let size = u32_at(b, at)? as usize;
                if b.get(at + 4..at.checked_add(4 + size)?)? != text.as_bytes() {
                    return None;
                }
                at += 4 + size;
            }
            let end = u32_at(b, at + 4)? as usize + 4;
            if u32_at(b, at)? != *marker || end < at + 8 || end > b.len() {
                return None;
            }
            at += 8;
            if *serializer == "RoadDiscoveryState" {
                let own = *name == "RoadDiscoveryIsland";
                let (map, last) = if own { (0x9A79_0429, 5) } else { (0xFA38_F25E, 4) };
                if end - at != 4104 || u32_at(b, at)? != map || u32_at(b, end - 4)? != last {
                    return None;
                }
                if own == island {
                    found = Some(at + 4..at + 4100);
                }
            }
            at = end;
        }
        found.filter(|_| at == b.len())
    }
    /// Discovered part of the roads in percent
    pub fn early_roads(&self, island: bool) -> Option<u32> {
        let place = self.early_road_place(island)?;
        Some(self.sections[2][place].iter().map(|b| b.count_ones()).sum::<u32>() * 100 / 32_768)
    }
    pub fn discover_early_roads(&mut self, island: bool) -> Result<()> {
        let place = self.early_road_place(island).ok_or_else(|| unknown("the roads"))?;
        self.sections[2][place].fill(0xFF);
        Ok(())
    }

    /// Checks that championships can be won, and gives the running one and how many finales are missing.
    pub fn early_career(&self, island: bool, story: bool) -> Result<(i64, u32)> {
        let is = |object: &str, name: &str, value: &str| self.early(object, None, name) == Some(value);
        let (intro, finale) = if island { ("IslandIESaveState", ["PendingIslandFinalEvent", "PendingIslandFinalSlamDown"]) } else { ("IESaveState", ["PendingFinalEvent", "PendingFinalSlamDown"]) };
        if !is(intro, "IEState", "Complete") {
            return err("Finish the introduction in the game first");
        }
        if !story && finale.iter().any(|n| !is("CareerState", n, "false")) {
            return err("Finish the finale that is waiting in the game first");
        }
        let known = |v: i64| (0..=8).contains(&v) && !(1..=2).contains(&v);
        if story {
            let booleans = ["RoadTripCreatorUnlocked", "RoadTripStarted", "PendingFinalEvent", "PendingFinalSlamDown", "WonFirstFinal", "WonSecondFinal"];
            let mode = is("CareerState", "DestinationSelectMode", "Scripted") || is("CareerState", "DestinationSelectMode", "UserSelected");
            let numbers = [("RoadTripPlaythroughId", 1, 5), ("NumScriptedPlaythroughsCompleted", 0, 4), ("NumLocationsVisitedThisRoadTrip", 0, 6)];
            let fits = numbers.iter().all(|(n, low, high)| self.career_number(n).is_ok_and(|v| (*low..=*high).contains(&v)));
            let places = ["RoadTripLocation", "UserSelectedNextLocation"].iter().all(|n| self.career_number(n).is_ok_and(known));
            let blocked = matches!(self.career_number("BlockingEventId")?, -1 | 201);
            if !mode || !fits || !places || !blocked || booleans.iter().any(|n| !is("CareerState", n, "true") && !is("CareerState", n, "false")) {
                return Err(unknown("the road trips"));
            }
        }
        let current = self.career_number(if island { "CurrentIslandCampaign" } else { "CurrentCampaign" })?;
        let missing = ["WonFirstFinal", "WonSecondFinal"].iter().filter(|n| !is("CareerState", n, "true")).count();
        Ok((current, if story { missing as u32 } else { 0 }))
    }

    /// Brings counters and story in line with championships the database got.
    pub fn early_won(&mut self, island: bool, story: bool, won: Won) -> Result<()> {
        self.early_career(island, story)?;
        let mut next = self.clone();
        let names = if island {
            ["Island/CarChampionshipsWon", "Island/CarChampionshipsCompleted", "Island/CarChampionshipEventsWon", "Island/CarChampionshipEventsRaced", "Island/CarChampionshipEventPodiums"]
        } else {
            ["CompareStats/CarChampionshipsWon", "MiscStats/CarChampionshipsCompleted", "CompareStats/CarChampionshipEventsWon", "MiscStats/CarChampionshipEventsRaced", "MiscStats/CarChampionshipEventPodiums"]
        };
        let mut values: BTreeMap<&str, u32> = BTreeMap::new();
        for (i, path) in names.into_iter().enumerate() {
            values.insert(path, self.counts(path)? + if i < 2 { won.championships } else { won.races });
        }
        for path in ["Main/NumRaces", "Main/NumVictories", "Main/NumPodiums", "MiscStats/NumRacesSinglePlayer"] {
            values.insert(path, self.counts(path)? + won.races + won.finales);
        }
        let counter = if island { "IslandChampionshipsPlayedCount" } else { "ChampionshipsPlayedCount" };
        let played = self.career_number(counter)? + i64::from(won.championships);
        next.set_early("CareerState", None, counter, &played.to_string())?;
        if story {
            for (path, least) in [("HorizonFinalProgress", 100), ("HorizonFinalProgress2", 100), ("DestinationsVisited", 6), ("RoadTripEventsCompleted", played as u32)] {
                let path = match path {
                    "HorizonFinalProgress" => "CompareStats/HorizonFinalProgress",
                    "HorizonFinalProgress2" => "CompareStats/HorizonFinalProgress2",
                    "DestinationsVisited" => "CompareStats/DestinationsVisited",
                    _ => "CompareStats/RoadTripEventsCompleted",
                };
                values.insert(path, self.counts(path)?.max(least));
            }
            let place = self.career_number("RoadTripLocation")?.to_string();
            let mut words = vec![
                ("RoadTripPlaythroughId", "5"), ("NumScriptedPlaythroughsCompleted", "4"), ("DestinationSelectMode", "UserSelected"), ("RoadTripCreatorUnlocked", "true"),
                ("WonFirstFinal", "true"), ("WonSecondFinal", "true"), ("PendingFinalEvent", "false"), ("PendingFinalSlamDown", "false"), ("BlockingEventId", "-1"),
            ];
            if self.early("CareerState", None, "DestinationSelectMode") == Some("Scripted") {
                words.push(("UserSelectedNextLocation", &place));
            }
            for (name, value) in words {
                next.set_early("CareerState", None, name, value)?;
            }
            for city in ["Sisteron", "Nice", "SaintMartin", "Castelletto", "Montellino", "SanGimignano"] {
                next.set_early("IESaveState", None, &format!("Introduced{city}"), "true")?;
            }
        }
        for (path, value) in values {
            next.set_count(path, value.into())?;
        }
        *self = next;
        Ok(())
    }

    /// Perks and photos in the database have their number in the settings as well.
    pub fn set_early_count(&mut self, perks: bool, number: u32) -> Result<()> {
        let path = if perks { "CompareStats/PerksUnlocked" } else { "CompareStats/PhotoChallengesCompleted" };
        self.counts(path)?;
        self.set_count(path, number.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{profile::Property, revision};

    #[test]
    fn levels_of_fh2() {
        for l in [1, 2, 15, 150, 151, 1000] {
            assert_eq!(level(level_points(l)).0, l);
        }
        assert_eq!((level(0), level(level_points(150)), level(most_points()).0), ((1, "Yellow", 0), (150, "Gold", 0), 1000));
        assert_eq!((level(level_points(15)).1, level(level_points(149)).1), ("Green", "Silver"));
    }

    #[test]
    fn an_fh2_save_moves_on() {
        let leaf = |name: &str| Property { name: name.into(), case: 0, kind: 3, raw: vec![0; 4], children: Vec::new() };
        let group = |name: &str, list: &[&str]| Property { kind: 15, raw: Vec::new(), children: list.iter().map(|n| leaf(n)).collect(), ..leaf(name) };
        let groups = [
            group("Main", &["XP", "Level", "XpPendingUpload", "NumRaces", "NumVictories", "NumPodiums"]),
            group("CompareStats", &["WristbandLevel", "CarChampionshipsWon", "CarChampionshipEventsWon", "HorizonFinalProgress", "HorizonFinalProgress2", "DestinationsVisited",
                "RoadTripEventsCompleted", "PerksUnlocked", "DiscountBoardsSmashed", "FastTravelBoardsSmashed", "SmallValueBoardsSmashed", "MediumValueBoardsSmashed", "HighValueBoardsSmashed"]),
            group("MiscStats", &["CarChampionshipsCompleted", "CarChampionshipEventsRaced", "CarChampionshipEventPodiums", "NumRacesSinglePlayer", "UpgradesBoardsSmashed"]),
            group("Island", &["CarChampionshipsWon", "CarChampionshipsCompleted", "CarChampionshipEventsWon", "CarChampionshipEventsRaced", "CarChampionshipEventPodiums"]),
        ];
        let mut settings = 4u32.to_le_bytes().to_vec();
        groups.iter().for_each(|g| g.write(&mut settings, true));
        let base = std::env::temp_dir().join(format!("forzacreator-early-{}", std::process::id()));
        revision::tests::sample(&base, &settings);
        let mut save = Profile::open(&base).unwrap().1;
        std::fs::remove_dir_all(&base).unwrap();

        let object = |kind: &str, id: &str, values: &[(&str, &str)]| {
            let list: String = values.iter().map(|(n, v)| format!("<Property Name=\"{n}\" Value=\"{v}\"/>")).collect();
            format!("<Object Type=\"{kind}\" Id=\"{id}\">{list}</Object>\n")
        };
        let mut text = String::new();
        for (name, number) in BOARDS {
            (1..=number).for_each(|i| text += &object(BOARD, &format!("discount_board_{name}_{i:03}"), &[("State", "Undiscovered")]));
        }
        (1..=25).for_each(|i| text += &object(BOARD, &format!("{ISLAND_BOARDS}{i:03}"), &[("State", "Discovered")]));
        for name in Profile::camera_names(false).chain(Profile::camera_names(true)) {
            text += &object("CameraState", &name, &[("Completed", "false"), ("Discovered", "false"), ("PersonalBest", "0")]);
        }
        let cities = ["Sisteron", "Nice", "SaintMartin", "Castelletto", "Montellino", "SanGimignano"].map(|c| format!("Introduced{c}"));
        let mut intro = vec![("IEState", "Complete")];
        intro.extend(cities.iter().map(|c| (c.as_str(), "false")));
        text += &object("IESaveState", "iestate", &intro);
        text += &object("IslandIESaveState", "island", &[("IEState", "Complete")]);
        text += &object("CareerState", "CareerState", &[
            ("ChampionshipsPlayedCount", "3"), ("IslandChampionshipsPlayedCount", "0"), ("CurrentCampaign", "12"), ("CurrentIslandCampaign", "0"), ("RoadTripPlaythroughId", "1"),
            ("NumScriptedPlaythroughsCompleted", "0"), ("NumLocationsVisitedThisRoadTrip", "1"), ("DestinationSelectMode", "Scripted"), ("RoadTripLocation", "4"),
            ("UserSelectedNextLocation", "0"), ("BlockingEventId", "-1"), ("RoadTripCreatorUnlocked", "false"), ("RoadTripStarted", "true"), ("PendingFinalEvent", "false"),
            ("PendingFinalSlamDown", "false"), ("PendingIslandFinalEvent", "false"), ("PendingIslandFinalSlamDown", "false"), ("WonFirstFinal", "false"), ("WonSecondFinal", "false"),
        ]);
        save.sections[1] = text.into_bytes();
        let mut roads = 6u32.to_le_bytes().to_vec();
        for (name, kind, marker, map, last) in [
            ("ChampionshipDrivatarsState", "ChampionshipDrivatarsState", 1u32, 0u32, 0u32), ("GameDVRState", "GameDVRState", 0, 0, 0),
            ("IslandChampionshipDrivatarsState", "ChampionshipDrivatarsState", 1, 0, 0), ("RadioState", "RadioState", 1, 0, 0),
            ("RoadDiscovery", "RoadDiscoveryState", 1, 0xFA38_F25E, 4), ("RoadDiscoveryIsland", "RoadDiscoveryState", 1, 0x9A79_0429, 5),
        ] {
            for text in [name, kind] {
                roads.extend((text.len() as u32).to_le_bytes());
                roads.extend(text.as_bytes());
            }
            roads.extend(marker.to_le_bytes());
            let size = if map > 0 { 4104 } else { 8 };
            roads.extend(((roads.len() + 4 + size - 4) as u32).to_le_bytes());
            roads.extend(map.to_le_bytes());
            roads.extend(vec![0; size - 8]);
            roads.extend(last.to_le_bytes());
        }
        save.sections[2] = roads;

        save.set_early_xp(2_000_000).unwrap();
        assert_eq!(save.early_xp(), Some(2_000_000));
        assert_eq!((save.boards(false).unwrap(), save.boards(true).unwrap()), ((0, 150), (0, 25)));
        save.collect_boards(true).unwrap();
        assert_eq!((save.count("CompareStats/DiscountBoardsSmashed", false), save.count("MiscStats/UpgradesBoardsSmashed", false)), (Some(25), Some(25)));
        save.collect_boards(false).unwrap();
        assert_eq!((save.boards(false).unwrap(), save.count("CompareStats/DiscountBoardsSmashed", false)), ((150, 150), Some(175)));
        save.show_cameras(false).unwrap();
        assert_eq!((save.cameras(false).unwrap(), save.cameras(true).unwrap()), ((45, 45), (0, 10)));
        assert_eq!((save.early_roads(false), save.early_roads(true)), (Some(0), Some(0)));
        save.discover_early_roads(true).unwrap();
        assert_eq!((save.early_roads(false), save.early_roads(true)), (Some(0), Some(100)));
        assert_eq!(save.early_career(false, true).unwrap(), (12, 2));
        save.early_won(false, true, Won { championships: 10, races: 40, finales: 2 }).unwrap();
        assert_eq!((save.early_career(false, true).unwrap(), save.career_number("UserSelectedNextLocation").unwrap()), ((12, 0), 4));
        assert_eq!((save.count("Main/NumRaces", false), save.count("CompareStats/RoadTripEventsCompleted", false)), (Some(42), Some(13)));
        save.set_early_count(true, 25).unwrap();
        assert!(save.set_early_count(false, 25).is_err());
    }
}
