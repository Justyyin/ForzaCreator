//! Names and numbers of the things a save of FH6 knows. Collected by JXRDN and Draff for the Forza Mod Tool.

use serde::{Deserialize, Deserializer};
use std::{collections::HashMap, io::Read, sync::LazyLock};

fn id<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    u64::from_str_radix(&String::deserialize(d)?, 16).map_err(serde::de::Error::custom)
}
fn ids<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u64>, D::Error> {
    Vec::<String>::deserialize(d)?.iter().map(|t| u64::from_str_radix(t, 16).map_err(serde::de::Error::custom)).collect()
}

/// A horn (`kind`: 0 of a car, 1 melody, 2 sound)
#[derive(Debug, Deserialize)]
pub struct Horn(#[serde(deserialize_with = "id")] pub u64, pub String, pub u8);
#[derive(Debug, Deserialize)]
pub struct Emote(#[serde(deserialize_with = "id")] pub u64, pub String);
/// Clothing with its place on the body
#[derive(Debug, Deserialize)]
pub struct Clothing(#[serde(deserialize_with = "id")] pub u64, pub String, pub String);
/// A phrase of Forza Link; the last field says that the Journal gives it.
#[derive(Debug, Deserialize)]
pub struct Phrase(#[serde(deserialize_with = "id")] pub u64, pub String, pub bool);

#[derive(Debug, Deserialize)]
pub struct Badge {
    pub number: u32,
    #[serde(deserialize_with = "id")]
    pub id: u64,
    #[serde(deserialize_with = "id")]
    pub linked: u64,
    pub version: u32,
    pub name: String,
    pub description: String,
    pub category: String,
    pub objectives: Vec<BadgeObjective>,
}
/// Number, target, and whether the value has to be the target
#[derive(Debug, Deserialize)]
pub struct BadgeObjective(#[serde(deserialize_with = "id")] pub u64, pub u32, pub bool);

#[derive(Debug, Deserialize)]
pub struct Category {
    #[serde(deserialize_with = "id")]
    pub id: u64,
    pub name: String,
    pub bucket: String,
    /// Horizon Festival, else Discover Japan
    pub festival: bool,
}

#[derive(Debug, Deserialize)]
pub struct Challenge {
    #[serde(deserialize_with = "id")]
    pub id: u64,
    #[serde(deserialize_with = "id")]
    pub linked: u64,
    pub version: u32,
    #[serde(deserialize_with = "id")]
    pub category: u64,
    pub name: String,
    pub description: String,
    pub subtitle: String,
    pub points: i32,
    pub objectives: Vec<Objective>,
}
#[derive(Debug, Deserialize)]
pub struct Objective {
    #[serde(deserialize_with = "id")]
    pub id: u64,
    pub target: u32,
    pub kind: String,
    /// Categories whose completed entries count for this
    #[serde(deserialize_with = "ids")]
    pub counts: Vec<u64>,
    /// All completed entries count for this.
    pub all: bool,
    pub stats: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct Race {
    #[serde(deserialize_with = "id")]
    pub challenge: u64,
    pub race: u32,
    pub collection: u32,
    pub mode: String,
    pub win: bool,
}
/// Name, activity, type in the save, and the results for one, two and three stars
#[derive(Debug, Deserialize)]
pub struct Stunt(pub String, pub String, pub String, pub f32, pub f32, pub f32);
/// For a horn or else a phrase: number, category and the points it needs
#[derive(Debug, Deserialize)]
pub struct Reward(pub bool, #[serde(deserialize_with = "id")] pub u64, #[serde(deserialize_with = "id")] pub u64, pub i32);

#[derive(Debug, Deserialize)]
pub struct Series {
    pub id: u32,
    pub name: String,
    pub seasons: Vec<Season>,
}
#[derive(Debug, Deserialize)]
pub struct Season {
    pub index: u32,
    pub activities: Vec<Activity>,
}
#[derive(Debug, Deserialize)]
pub struct Activity {
    pub kind: u32,
    #[serde(deserialize_with = "id")]
    pub id: u64,
    pub stages: usize,
    pub points: i32,
}
impl Category {
    /// The name, or one made from the inner name where the game has none
    pub fn title(&self) -> String {
        if !self.name.trim().is_empty() && !self.name.starts_with("CollectionCampaignCategory.IDS_") {
            return self.name.clone();
        }
        let word = |w: &str| w[..1].to_uppercase() + &w[1..];
        self.bucket.trim_start_matches("cc_").split('_').filter(|w| !w.is_empty()).map(word).collect::<Vec<_>>().join(" ")
    }
}
impl Season {
    pub fn points(&self) -> i32 {
        self.activities.iter().map(|a| a.points).sum()
    }
}
impl Series {
    pub fn points(&self) -> i32 {
        self.seasons.iter().map(Season::points).sum()
    }
}

#[derive(Debug, Deserialize)]
pub struct Catalog {
    pub horns: Vec<Horn>,
    pub emotes: Vec<Emote>,
    pub clothing: Vec<Clothing>,
    pub phrases: Vec<Phrase>,
    pub badges: Vec<Badge>,
    pub categories: Vec<Category>,
    pub challenges: Vec<Challenge>,
    pub races: Vec<Race>,
    pub playlists: Vec<Series>,
    /// Points at which the online levels start
    pub online: Vec<u32>,
    pub stunts: Vec<Stunt>,
    pub landmarks: Vec<String>,
    #[serde(deserialize_with = "ids")]
    pub regions: Vec<u64>,
    aliases: Vec<(String, String)>,
    /// Cars that belong to an extension of the game
    pub paid_cars: Vec<i64>,
    pub rewards: Vec<Reward>,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let mut text = Vec::new();
    flate2::read::GzDecoder::new(&include_bytes!("catalog.json.gz")[..]).read_to_end(&mut text).expect("the catalogue is part of the program");
    serde_json::from_slice(&text).expect("the catalogue is part of the program")
});
pub fn catalog() -> &'static Catalog {
    &CATALOG
}

/// What the game itself stores for an entry of the Journal
#[derive(Debug, Clone, PartialEq)]
pub enum World {
    Race(usize),
    /// Place in the list of stunts, and stars
    Stunt(usize, u8),
    /// Level of the food delivery
    Job(u8),
    Board(String),
    Mascot(String),
    Landmark(String),
    Region,
    /// Chapter and stars
    Story(u64, u8),
    /// A car that has to be photographed
    Photo(i64),
    /// A car that has to be owned
    Car(i64),
}

pub const PHOTOS: u64 = 0x0751_35FB_3A14_D21E;
pub const CARS: u64 = 0x8D8E_DF10_324B_BF91;

/// Number the game gives the name of a place
pub fn place(name: &str) -> u64 {
    name.bytes().fold(0xCBF2_9CE4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3))
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    text.strip_prefix(start)?.strip_suffix(end)
}

fn world_of(c: &Challenge, list: &Catalog) -> Option<World> {
    if matches!(c.category, PHOTOS | CARS)
        && let [o] = &c.objectives[..]
        && let Some(car) = c.name.rsplit_once(" [car ").and_then(|(_, n)| n.strip_suffix(']')?.parse().ok())
    {
        match o.kind.as_str() {
            "TakePhotoObjective" if c.category == PHOTOS => return Some(World::Photo(car)),
            "CarCollectionObjective" if c.category == CARS => return Some(World::Car(car)),
            _ => {}
        }
    }
    if let Some(i) = list.races.iter().position(|r| r.challenge == c.id) {
        return Some(World::Race(i));
    }
    if c.objectives.iter().any(|o| o.kind != "SimpleStatObjective") {
        return None;
    }
    let stats: Vec<&str> = c.objectives.iter().flat_map(|o| &o.stats).map(String::as_str).collect();
    let once = c.objectives.iter().all(|o| o.target == 1);
    if let ([stat], [o]) = (&stats[..], &c.objectives[..]) {
        if *stat == "Career/Threads.Thread.job_food_delivery" && (2..=10).contains(&o.target) {
            return Some(World::Job(o.target as u8));
        }
        if once && let Some(name) = between(stat, "Freeroam/Boards/Interacted.GameplayId.", ".Track.*").map(str::to_lowercase) {
            return match name.strip_prefix("mascots_region_") {
                Some(rest) => Some(World::Mascot(format!("mascot_region_{rest}"))),
                None => name.starts_with("discount_board_xp_").then_some(World::Board(name)),
            };
        }
        if once && between(stat, "Discovery/MapRegionDiscovered.RegionId.", ".Track.820").is_some() {
            return Some(World::Region);
        }
        if (1..=3).contains(&o.target)
            && let Some((_, chapter)) = between(stat, "HorizonStories/StarsEarnedPerChapter.StoryId.", ".Track.*").and_then(|r| r.split_once(".ChapterId."))
        {
            return Some(World::Story(place(chapter), o.target as u8));
        }
    }
    let mut triggers = stats.iter().filter_map(|s| between(s, "Discovery/TimesEnteredTrigger.TriggerZoneName.", ".Track.820"));
    if let (true, Some(first), None) = (once, triggers.next(), triggers.next()) {
        let name = list.aliases.iter().find(|a| a.0 == first).map_or(first, |a| a.1.as_str());
        let known = list.landmarks.iter().any(|l| l == name) || matches!(name, "daikoku_car_meet" | "okuibuki_car_meet" | "festival_car_meet");
        return known.then(|| World::Landmark(name.to_owned()));
    }
    // One to three medals of the same stunt, down from gold
    let medal = |stat: &str| {
        let (name, rest) = between(stat, "Ambient/ActivityCompletedShortWithEntity.EntityName.", ".Track.820")?.split_once(".Medal.")?;
        let (medal, activity) = rest.split_once(".Activity.")?;
        let stars = 1 + ["Bronze", "Silver", "Gold"].iter().position(|m| *m == medal)? as u8;
        Some((list.stunts.iter().position(|s| s.0 == name && s.1 == activity)?, stars))
    };
    let medals: Vec<(usize, u8)> = stats.iter().map(|s| medal(s)).collect::<Option<_>>()?;
    let first = medals.first()?.0;
    let mut stars: Vec<u8> = medals.iter().map(|m| m.1).collect();
    stars.sort_unstable();
    let fits = once && stats.len() == c.objectives.len() && medals.iter().all(|m| m.0 == first) && stars.iter().copied().eq(stars[0]..=3);
    fits.then_some(World::Stunt(first, stars[0]))
}

static WORLD: LazyLock<HashMap<u64, World>> = LazyLock::new(|| CATALOG.challenges.iter().filter_map(|c| Some((c.id, world_of(c, &CATALOG)?))).collect());
pub fn world() -> &'static HashMap<u64, World> {
    &WORLD
}
static CHALLENGES: LazyLock<HashMap<u64, &'static Challenge>> = LazyLock::new(|| CATALOG.challenges.iter().map(|c| (c.id, c)).collect());
pub fn challenge(id: u64) -> Option<&'static Challenge> {
    CHALLENGES.get(&id).copied()
}
pub fn category(id: u64) -> Option<&'static Category> {
    CATALOG.categories.iter().find(|c| c.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_is_complete() {
        let c = catalog();
        assert_eq!([c.horns.len(), c.emotes.len(), c.clothing.len(), c.phrases.len(), c.badges.len()], [193, 39, 506, 65, 104]);
        assert_eq!([c.categories.len(), c.challenges.len(), c.races.len(), c.playlists.len(), c.stunts.len(), c.landmarks.len(), c.regions.len()], [38, 2945, 174, 9, 111, 74, 10]);
        let mut count = [0; 10];
        for w in world().values() {
            count[match w {
                World::Race(_) => 0,
                World::Stunt(..) => 1,
                World::Job(_) => 2,
                World::Board(_) => 3,
                World::Mascot(_) => 4,
                World::Landmark(_) => 5,
                World::Region => 6,
                World::Story(..) => 7,
                World::Photo(_) => 8,
                World::Car(_) => 9,
            }] += 1;
        }
        assert_eq!((count[0], count[1], count[2], count[3], count[6], count[9]), (174, 333, 9, 200, 10, 681));
        assert!(count[4] > 0 && count[5] > 0 && count[7] > 0 && count[8] > 0);
        assert!(c.categories.iter().all(|c| !c.name.contains("IDS_") || c.name.is_empty() || !c.bucket.is_empty()));
    }
}
