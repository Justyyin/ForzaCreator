//! Tests with game databases of the user. They hold empty tables for new saves, which become the save here.
//! Set FORZACREATOR_TEST_DB (FH6) and FORZACREATOR_TEST_DB_FH2 to run them.

use forzacreator_gamedb::{Database, fh2};

/// An empty save with the tables the game creates
fn new_save(variable: &str) -> Option<(Database, Database)> {
    let path = std::env::var_os(variable)?;
    let game = Database::open(path.as_ref()).unwrap();
    let mut save = Database::open(path.as_ref()).unwrap();
    let all: Vec<String> = save.tables().unwrap().into_iter().map(|t| t.0).collect();
    for table in &all {
        if let Some(new) = table.strip_prefix("NewProfile_") {
            if all.iter().any(|t| t == new) {
                save.run(&format!("DROP TABLE \"{new}\"")).unwrap();
            }
            save.run(&format!("ALTER TABLE \"{table}\" RENAME TO \"{new}\"")).unwrap();
        }
    }
    Some((game, save))
}

fn use_garage(game: &Database, mut save: Database) -> Database {
    let offers = game.offers().unwrap();
    let start = std::time::Instant::now();
    let cars: Vec<i64> = offers.iter().map(|o| o.car).collect();
    let (good, bad): (Vec<i64>, Vec<i64>) = cars.iter().partition(|c| save.add_cars(game, &[**c], &[7]).is_ok());
    println!("{} of {} cars in {:?}, without {bad:?}", good.len(), cars.len(), start.elapsed());
    assert!(good.len() * 100 >= cars.len() * 95);
    let garage = save.garage().unwrap();
    assert_eq!((garage.len(), garage[0].id, garage[0].car), (good.len(), 8, good[0]));
    let copy = save.copy_entry(9, &[]).unwrap();
    assert_eq!(copy, garage.last().unwrap().id + 1);
    save.set_history(&[8, copy], Some("Jörg"), Some(12), None).unwrap();
    assert!(save.set_history(&[8], Some("a\nb"), None, None).is_err() && save.set_history(&[8], None, Some(-1), None).is_err());
    assert!(save.remove_entries(&[8], &[8]).is_err());
    save.remove_entries(&[9, 10], &[8]).unwrap();
    let garage = save.garage().unwrap();
    assert_eq!((garage.len(), garage[0].owner.as_str(), garage[0].distance), (good.len() - 1, "Jörg", 12));
    let all: Vec<i64> = garage.iter().map(|e| e.id).collect();
    assert!(save.remove_entries(&all, &[]).is_err());
    Database::from_bytes(&save.to_bytes().unwrap()).unwrap()
}

#[test]
fn a_garage_of_fh6() {
    let Some((game, save)) = new_save("FORZACREATOR_TEST_DB") else { return };
    let mut save = use_garage(&game, save);
    assert_eq!((save.photograph(&[1, 2, 2]).unwrap(), save.photograph(&[2, 3]).unwrap()), (2, 1));
}

#[test]
fn a_career_of_fh2() {
    let Some((game, save)) = new_save("FORZACREATOR_TEST_DB_FH2") else { return };
    let mut save = use_garage(&game, save);
    assert!(save.win_championships(None, 0, 0).unwrap_err().0.contains("offline drivers"));
    for table in ["Career", "IslandCareer"] {
        save.run(&format!("DELETE FROM {table}_ChampionshipStandings")).unwrap();
        for i in 0..12 {
            save.run(&format!("INSERT INTO {table}_ChampionshipStandings (PlayerXUID,Points,PlayerType,OfflineDrivatar,Friend) VALUES ('x{i}',{i},{},{},0)", i32::from(i == 4), i32::from(i != 4))).unwrap();
        }
    }
    let first = save.win_championships(Some(3), 0, 0).unwrap();
    assert_eq!((first.championships, first.races, first.finales), (28, 112, 0));
    for i in 0..5 {
        save.run(&format!("INSERT INTO Career_Playthrough (Id,PlaythroughOrder) VALUES ({},{i})", i + 1)).unwrap();
    }
    let rest = save.win_championships(None, 0, 2).unwrap();
    assert_eq!((rest.championships, rest.races, rest.finales), (140, 560, 2));
    assert_eq!(save.win_championships(None, 0, 0).unwrap(), fh2::Career::default());
    let island = save.win_championships(Some(fh2::ISLAND), 0, 0).unwrap();
    assert_eq!(island.championships, 29);
    for (id, name) in fh2::DESTINATIONS {
        let p = save.championships(id).unwrap();
        assert!(p.won == p.total && p.races_won == p.races && p.total > 0, "{name}: {p:?}");
    }
    save.unlock_perks().unwrap();
    assert_eq!(save.perks().unwrap(), 25);
    assert!(save.photograph_owned().unwrap() > 300);
}
