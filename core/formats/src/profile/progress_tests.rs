//! Tests with a made-up save that has everything the progress functions look for.

use super::{journal::Completed, unlocks::*, *};
use catalog::*;
use std::collections::HashMap;

fn field(id: &str, kind: &str, value: impl ToString) -> Node {
    Node::new("property").with("id", id).with("type", kind).with("value", value.to_string())
}
fn entry(key: &str, kind: &str, children: Vec<Node>) -> Node {
    let mut value = Node::new("value").with("type", kind);
    value.children = children;
    let mut n = Node::new("map_element");
    n.children = vec![Node::new("key").with("value", key), value];
    n
}
fn bucket(key: &str, name: &str, kind: &str, total: i32) -> Node {
    entry(key, "CurrencyBucket", vec![field("Name", "string", name), field("Type", "CurrencyTypes", kind), field("Total", "int", total)])
}
fn le(values: &[u32]) -> Vec<u8> {
    values.iter().flat_map(|v| v.to_le_bytes()).collect()
}
/// An open entry of the Journal or of a badge
fn open_entry(out: &mut Vec<u8>, id: u64, linked: u64, version: u32, objectives: &[(u64, bool)]) {
    [id, id, linked].iter().for_each(|v| out.extend(v.to_le_bytes()));
    out.extend(le(&[version, objectives.len() as u32]));
    for (id, yes_no) in objectives {
        out.extend(id.to_le_bytes());
        out.extend(if *yes_no { vec![0, 13, 0] } else { vec![0, 3, 0, 0, 0, 0] });
    }
    out.push(1);
    out.extend(objectives[0].0.to_le_bytes());
    out.extend([0; 20]);
}

pub fn sample() -> Vec<u8> {
    let c = catalog();
    let mut save = Profile::parse(&super::tests::sample()).unwrap();
    let leaf = |name: &str, kind: u32, size: usize| Property { name: name.into(), case: 0, kind, raw: vec![0; size], children: Vec::new() };
    let list = save.properties.as_mut().unwrap();
    list[0].children.extend([leaf("XP", 3, 4), leaf("TotalSkills", 4, 8), leaf("CareerCar", 3, 4), leaf("CareerCarNext", 3, 4)]);
    let names = ["WristbandLevel", "OnlineXP", "RoadsDiscovered", "DiscountBoardsSmashed", "SmallValueBoardsSmashed", "MediumValueBoardsSmashed", "HighValueBoardsSmashed"];
    list.push(Property { children: names.map(|n| leaf(n, 17, 4)).to_vec(), ..leaf("CompareStats", 15, 0) });
    list.push(Property { children: vec![leaf("LocationsDiscovered", 3, 4)], ..leaf("MiscStats", 15, 0) });

    let progress = &mut save.progress.as_mut().unwrap().children;
    progress.extend(["skills", "races"].map(|n| bucket(&format!("CurrencyBucket_CareerXP_{n}"), n, "CareerXP", 0)));
    progress.push(bucket("CurrencyBucket_HorizonOpenXP_HorizonOpenXP", "HorizonOpenXP", "HorizonOpenXP", 0));
    progress.push(bucket("CurrencyBucket_JobXP_job_food_delivery", "job_food_delivery", "JobXP", 100));
    let thread = vec![field("Level", "int", 1), field("LastAchievedObjectiveID", "u32", u32::MAX), field("CurrencyAtLastObjective", "int", 0)];
    progress.push(entry("progression_thread_job_food_delivery", "ProgressionThreadSaveState", thread));
    for (campaign, kind) in [("cc_festival", "Festival"), ("cc_discovery", "Discovery")] {
        let kind = format!("{kind}CollectionCampaignProgress");
        progress.push(bucket(&format!("CurrencyBucket_{kind}_{campaign}"), campaign, &kind, 0));
    }
    for k in &c.categories {
        progress.push(bucket(&format!("CurrencyBucket_CollectionCategoryProgress_{}", k.bucket), &k.bucket, "CollectionCategoryProgress", 0));
    }
    for site in ["main_outpost", "legend_island_outpost"] {
        progress.push(entry(&format!("{site}_festival_save_state"), "FestivalSiteState", vec![field("Activated", "bool", false), field("Built", "bool", false)]));
    }
    for w in world().values() {
        if let World::Board(name) | World::Mascot(name) = w {
            progress.push(entry(&format!("{name}_save_state"), "DiscountBoardSaveState", vec![field("IsCollected", "bool", false)]));
        }
    }
    for s in &c.stunts {
        progress.push(entry(&format!("{}_save_state", s.0), &s.2, vec![field("Completed", "bool", false), field("PersonalBest", "float", 0)]));
    }

    let mut journal = le(&[2, 1, c.challenges.len() as u32]);
    for e in &c.challenges {
        let parts: Vec<(u64, bool)> = e.objectives.iter().map(|o| (o.id, matches!(o.kind.as_str(), "CarCollectionObjective" | "TakePhotoObjective"))).collect();
        open_entry(&mut journal, e.id, e.linked, e.version, &parts);
    }
    journal.extend([0; 4]);
    let mut badges = le(&[0, 1, c.badges.len() as u32]);
    for e in &c.badges {
        open_entry(&mut badges, e.id, e.linked, e.version, &e.objectives.iter().map(|o| (o.0, false)).collect::<Vec<_>>());
    }
    badges.extend([0; 4]);
    let horn = c.horns[0].0.to_le_bytes();
    let horns = [&le(&[1])[..], &[1], &horn, &le(&[1]), &horn].concat();
    let mut clothing = [le(&[3, 2]), vec![0; 33]].concat();
    clothing[8] = 1;
    clothing.extend(le(&[1]));
    clothing.extend(c.clothing[3].0.to_le_bytes());
    clothing.extend([0, 1, 0]);
    let mut phrases = le(&[0, 11]);
    for context in 0..11 {
        phrases.extend(le(&[context, 4]));
        (0..4).for_each(|slot| phrases.extend(le(&[slot, 0, 0])));
    }
    phrases.extend([0; 4]);
    let stats = [le(&[2, 5]), vec![7; 12], 0x5FB8_9E7F_5981_EAF8u64.to_le_bytes().to_vec(), le(&[0]), 0x6094_2A5B_203C_8F1Cu64.to_le_bytes().to_vec(), le(&[0])].concat();
    let stories: std::collections::BTreeSet<u64> = world().values().filter_map(|w| if let World::Story(c, _) = w { Some(*c) } else { None }).collect();
    let mut chapters = le(&[2, stories.len() as u32]);
    stories.iter().for_each(|s| chapters.extend([&s.to_le_bytes()[..], &[0; 16]].concat()));
    let fog = [le(&[2, 0, 0, 0, 1024, 1024, 1024 * 1024]), vec![255; 1024 * 1024], vec![0; 124]].concat();
    let mut roads = vec![0; 8201];
    roads[..8].copy_from_slice(&le(&[3, 55_089]));
    let records = [
        ("CollectionCampaignSaveState", "BaseChallengeSaveState", journal),
        ("BadgeChallengeSaveState", "BaseChallengeSaveState", badges),
        ("CarHornSaveState", "", horns),
        ("EmoteSaveState", "", vec![0; 32]),
        ("CharacterCustomisation", "CharacterCustomisationState", clothing),
        ("QuickChatSaveState", "", phrases),
        ("Stats", "StatsSaveState", stats),
        ("PlayerWristbandSaveState", "WristbandSaveState", [le(&[1, 1]), vec![0]].concat()),
        ("CampaignUnlockSaveState", "CampaignFeatureUnlockSaveState", [le(&[0, 1, 0, 3]), b"Abc".to_vec()].concat()),
        ("CareerState", "", le(&[2, 0, 0, 77])),
        ("LandmarkSaveStateBrio", "LandmarkSaveState", le(&[1, 0])),
        ("MapRegionsStateBrio", "MapRegionsSaveState", le(&[1, 0])),
        ("DiscoveryStateBrio", "DiscoveryState", fog),
        ("BucketListChallengeState", "HorizonStoryChapterState", chapters),
        ("LiveryDecalsSaveState", "", le(&[1, 1, 11_025])),
        ("RoadDiscoveryBrio", "RoadDiscoveryState", roads),
        ("FestivalPassSaveState", "", super::playlist::sample()),
    ];
    for (name, serializer, data) in records {
        let serializer = if serializer.is_empty() { name } else { serializer };
        // The Journal and the badges have their own name in the progress.
        let kind = if serializer == "BaseChallengeSaveState" { name } else { serializer };
        save.progress.as_mut().unwrap().children.push(entry(name, kind, Vec::new()));
        save.records.as_mut().unwrap().push(Record { name: name.into(), serializer: serializer.into(), data });
    }
    save.write().unwrap()
}

fn total(save: &Profile, bucket: &str) -> i32 {
    save.field(bucket, "CurrencyBucket", "Total", "int").unwrap().parse().unwrap()
}

#[test]
fn experience_and_things_are_changed() {
    let data = sample();
    if let Some(file) = std::env::var_os("FORZACREATOR_FULL_SAVE") {
        std::fs::write(file, &data).unwrap();
    }
    let mut save = Profile::parse(&data).unwrap();
    assert_eq!(save.write().unwrap(), data);
    for (points, level) in [(0, (1, 0, 0)), (14_999, (1, 0, 14_999)), (199 * 15_000, (1, 1, 0)), (199 * 15_000 + 30_001, (2, 1, 1))] {
        let l = driver_level(points);
        assert_eq!((l.number, l.prestige, l.into), level);
        assert_eq!(driver_points(l.prestige, l.number) + l.into, points);
    }
    assert_eq!((online_level(5000).number, online_level(u32::MAX).needs), (1, None));
    save.set_driver_xp(3_000_000_000).unwrap();
    assert_eq!(save.driver_xp(), Some(3_000_000_000));
    assert_eq!((total(&save, "CurrencyBucket_CareerXP_skills"), total(&save, "CurrencyBucket_CareerXP_races")), (i32::MAX, (3_000_000_000 - i64::from(i32::MAX)) as i32));
    save.set_driver_xp(100).unwrap();
    save.set_online_xp(5000).unwrap();
    assert_eq!((save.online_xp(), save.driver_xp()), (Some(5000), Some(5100)));

    for (kind, _) in Items::ALL {
        let items = save.items(kind).unwrap();
        let ids: Vec<u64> = items.iter().filter(|i| i.group != "Journal reward").take(20).map(|i| i.id).collect();
        let open = items.iter().take_while(|i| ids.contains(&i.id) || i.group == "Journal reward").filter(|i| !i.unlocked && ids.contains(&i.id)).count();
        let plain: Vec<u64> = ids.into_iter().filter(|id| !catalog().rewards.iter().any(|r| r.1 == *id)).collect();
        assert!(save.unlock(kind, &plain).unwrap().0 <= open);
        assert!(save.items(kind).unwrap().iter().filter(|i| plain.contains(&i.id)).all(|i| i.unlocked), "{kind:?}");
        assert_eq!(save.unlock(kind, &plain).unwrap(), (0, Completed::default()));
        assert!(save.unlock(kind, &[5]).is_err());
    }
    assert!(save.badges().unwrap().iter().all(|b| !b.unlocked && b.known));
    let day = |d: u64| Some(d * 86_400 * 1_000_000);
    assert!(save.set_badges(&[1], day(400_000)).is_err() && save.set_badges(&[69], day(20_000)).is_err());
    assert_eq!(save.set_badges(&[1, 69], None).unwrap(), 2);
    assert_eq!(save.set_badges(&[1], day(20_000)).unwrap(), 1);
    let badges = save.badges().unwrap();
    assert_eq!((badges[0].unlocked, badges[0].earned), (true, day(20_000)));
    assert_eq!(save.reward_decals(), Some((1, 29)));
    save.unlock_reward_decals().unwrap();
    assert_eq!(save.reward_decals(), Some((29, 29)));
    save.discover_roads().unwrap();
    assert_eq!(save.roads(), Some((55_089, 55_089, 671)));
    save.set_wristband(7).unwrap();
    assert_eq!(save.wristband(), Some(7));
    save.set_wristband(2).unwrap();
    assert_eq!((save.wristband(), save.journal().unwrap().1), (Some(2), 2500));
    let again = Profile::parse(&save.write().unwrap()).unwrap();
    assert_eq!(again.driver_xp(), Some(5100));
}

#[test]
fn the_journal_brings_the_game_along() {
    let mut save = Profile::parse(&sample()).unwrap();
    let rows = save.journal().unwrap().0;
    let of = |save: &Profile| save.journal().unwrap().0.into_iter().map(|r| (r.id, r.completed)).collect::<HashMap<_, _>>();
    assert!(rows.iter().all(|r| r.completed == Some(false) && r.can_change));

    let one = |f: &dyn Fn(&World) -> bool| *world().iter().filter(|w| f(w.1)).map(|w| w.0).min().unwrap();
    let race = catalog().races.iter().find(|r| r.win).unwrap();
    let done = save.complete(&[race.challenge]).unwrap();
    assert_eq!((done.entries, done.races), (1, 1));
    let stunt = one(&|w| matches!(w, World::Stunt(_, 3)));
    assert_eq!(save.complete(&[stunt]).unwrap().stunts, 1);
    let board = one(&|w| matches!(w, World::Board(_)));
    assert_eq!(save.complete(&[board]).unwrap().places, 1);
    assert_eq!(save.count("CompareStats/DiscountBoardsSmashed", false), Some(1));
    assert_eq!(of(&save)[&board], Some(true));
    let region = one(&|w| *w == World::Region);
    let before = save.clone();
    assert!(save.complete(&[region]).is_err() && save == before);
    let photo = one(&|w| matches!(w, World::Photo(_)));
    assert_eq!(save.complete(&[photo]).unwrap().photos.len(), 1);

    let reward = catalog().rewards.iter().filter(|r| r.0).max_by_key(|r| r.3).unwrap();
    let (new, journal) = save.unlock(Items::Horns, &[reward.1]).unwrap();
    assert!(new == 1 && journal.entries > 0);
    let mut reached = 0;
    for r in &catalog().rewards {
        let mut fresh = before.clone();
        let kind = if r.0 { Items::Horns } else { Items::Phrases };
        match fresh.unlock(kind, &[r.1]) {
            Ok(_) => reached += 1,
            Err(e) => println!("{e}"),
        }
    }
    println!("{reached} of {} rewards", catalog().rewards.len());
    assert!(reached > 60);

    let start = std::time::Instant::now();
    let all: Vec<u64> = rows.iter().map(|r| r.id).collect();
    let done = save.complete(&all).unwrap();
    println!("{} and {} in {:?}, {} photos", done.entries, done.bonus, start.elapsed(), done.photos.len());
    let (rows, festival, discovery) = save.journal().unwrap();
    let sum = |f: bool| rows.iter().filter(|r| r.festival == f && r.completed == Some(true)).map(|r| r.points).sum::<i32>();
    assert_eq!((festival, discovery), (sum(true), sum(false)));
    assert_eq!(save.wristband(), Some(7));
    println!("open: {:?}", rows.iter().filter(|r| r.completed != Some(true)).map(|r| &r.name).take(9).collect::<Vec<_>>());
}

#[test]
fn a_playlist_is_completed() {
    let mut save = Profile::parse(&sample()).unwrap();
    let key = "CurrencyBucket_CollectionCategoryProgress_cc_festival_playlist";
    save.set_season_points(1, 0, 3).unwrap();
    assert_eq!(save.playlists().unwrap().iter().find(|p| p.series == 1).unwrap().points, 3);
    assert!(save.complete_playlist(1).unwrap() > 10);
    let list = save.playlists().unwrap();
    let first = list.iter().find(|p| p.series == 1).unwrap();
    assert!(first.points == first.maximum && first.seasons.len() == 4 && first.problem.is_none());
    assert_eq!(total(&save, key), first.points);
    assert!(list.iter().find(|p| p.series == 9).unwrap().problem.is_some());
    assert_eq!(save.complete_playlist(1).unwrap(), 0);
}
