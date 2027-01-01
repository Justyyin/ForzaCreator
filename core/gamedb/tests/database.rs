//! Checks with a small made-up database, and with a real one when TORQSMITH_TEST_DB names it.

use torqsmith_gamedb::{Database, Request, cars::Fitment, handling::Suspension, merge::merge, parse_value};
use rusqlite::{Connection, types::Value};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

fn folder(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("torqsmith-gamedb-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn sample(path: &Path) {
    let upgrade = "Id INTEGER PRIMARY KEY, Ordinal INT, Level INT, IsStock INT, ManufacturerID INT, Price INT, MassDiff REAL, WeightDistDiff REAL, DragScale REAL, WindInstabilityScale REAL, releaseOrder INT";
    let body = "Id INTEGER PRIMARY KEY, CarBodyId INT, Level INT, IsStock INT, Price INT, MassDiff REAL";
    let connection = Connection::open(path).unwrap();
    connection
        .execute_batch(&format!(
            "CREATE TABLE VersionInfo (database_version INTEGER);
             INSERT INTO VersionInfo VALUES (1);
             CREATE TABLE Data_Car (Id INTEGER PRIMARY KEY, MediaName TEXT, Year INT, BaseCost INT, NotAvailableInAutoshow INT, PowertrainID INT, NumGears INT, EngineConfigID INT, CylinderID INT, AspirationTypeId INT, Displacement INT);
             INSERT INTO Data_Car VALUES (10,'AAA_Fast_20',2020,50000,0,2,6,1,8,1,4000),(11,'BBB_Volt_22',2022,90000,1,5,1,6,0,0,0),(12,'CCC_Old_70',1970,9000,0,2,4,3,4,1,2000);
             CREATE TABLE List_EngineConfig (ConfigID INTEGER PRIMARY KEY, EngineConfig TEXT);
             INSERT INTO List_EngineConfig VALUES (1,'V'),(3,'I'),(6,'E');
             CREATE TABLE Data_Engine (EngineID INTEGER PRIMARY KEY, MediaName TEXT, EngineName TEXT, EngineGraphingMaxPower REAL, ConfigID INT, CylinderID INT, \"EngineMass-kg\" REAL);
             INSERT INTO Data_Engine VALUES (100,'AAA_Fast_20','4.0 V8',400,1,8,200),(101,'CCC_Old_70','2.0 I4',90,3,4,120),(102,'ZZZ_Race','Race V8',900,1,8,150);
             CREATE TABLE Data_Motor (MotorID INTEGER PRIMARY KEY, MediaName TEXT, MotorName TEXT, MotorGraphingMaxPower REAL);
             INSERT INTO Data_Motor VALUES (200,'BBB_Volt_22','Dual',500);
             CREATE TABLE List_UpgradeEngine ({upgrade}, EngineID INT);
             INSERT INTO List_UpgradeEngine (Id,Ordinal,Level,IsStock,ManufacturerID,EngineID) VALUES (10000,10,0,1,7,100),(12000,12,0,1,8,101);
             CREATE TABLE List_UpgradeMotor ({upgrade}, MotorID INT);
             INSERT INTO List_UpgradeMotor (Id,Ordinal,Level,IsStock,ManufacturerID,MotorID) VALUES (11000,11,0,1,9,200);
             CREATE TABLE List_UpgradeMotorParts (Id INTEGER PRIMARY KEY, MotorID INT, Level INT, IsStock INT, TorqueScale REAL);
             INSERT INTO List_UpgradeMotorParts VALUES (1,200,0,1,1),(2,200,1,0,1.1),(3,200,2,0,1.2);
             CREATE TABLE List_UpgradeEngineCamshaft (Id INTEGER PRIMARY KEY, EngineID INT, Level INT, IsStock INT, RedlineRPM REAL, TorqueCurveMaxRPM REAL);
             INSERT INTO List_UpgradeEngineCamshaft VALUES (1,100,0,1,7000,8000),(2,100,1,0,7500,9000);
             CREATE TABLE List_UpgradeEngineTurboSingle (Id INTEGER PRIMARY KEY, EngineID INT, Level INT, IsStock INT, TorqueDropOffScale0 REAL, TorqueDropOffScale1 REAL);
             INSERT INTO List_UpgradeEngineTurboSingle VALUES (1,100,1,0,0.8,0.4);
             CREATE TABLE Data_Drivetrain (DrivetrainID INTEGER PRIMARY KEY, DrivetypeID INT);
             INSERT INTO Data_Drivetrain VALUES (1,2),(2,3),(3,1);
             CREATE TABLE List_UpgradeDrivetrain (Id INTEGER PRIMARY KEY, Ordinal INT, DrivetrainID INT, PowertrainId INT, ManufacturerId INT, MassDiff REAL, WeightDistDiff REAL, Level INT, Price INT, IsStock INT, releaseOrder INT);
             INSERT INTO List_UpgradeDrivetrain (Id,Ordinal,DrivetrainID,PowertrainId,ManufacturerId,Level,IsStock) VALUES (10000,10,2,2,7,0,1),(11000,11,2,5,9,0,1),(12000,12,1,2,8,0,1),(99000,99,3,1,8,0,1);
             CREATE TABLE List_UpgradeCarBody (Id INTEGER PRIMARY KEY, Ordinal INT, Level INT, CarBodyID INT, IsStock INT);
             INSERT INTO List_UpgradeCarBody VALUES (10000,10,0,10000,1),(10001,10,1,10001,0);
             CREATE TABLE List_UpgradeRimSizeFront ({upgrade}, FrontWheelDiameter INT);
             INSERT INTO List_UpgradeRimSizeFront (Id,Ordinal,Level,IsStock,FrontWheelDiameter) VALUES (10000,10,0,1,18),(10001,10,1,0,19);
             CREATE TABLE List_UpgradeCarBodyTireWidthFront ({body}, FrontTireWidth INT);
             INSERT INTO List_UpgradeCarBodyTireWidthFront (Id,CarBodyId,Level,IsStock,FrontTireWidth) VALUES (10000,10000,0,1,225),(10100,10001,0,1,245);
             CREATE TABLE List_UpgradeCarBodyTrackSpacingFront ({body}, Spacing REAL);
             CREATE TABLE List_UpgradeCarBodyWeight (Id INTEGER PRIMARY KEY, CarBodyId INT, Level INT, IsStock INT, CMBackFront REAL);
             INSERT INTO List_UpgradeCarBodyWeight VALUES (10000,10000,0,1,0.5),(10002,10000,2,0,0.5);
             CREATE TABLE Notes (Text TEXT);"
        ))
        .unwrap();
}

#[test]
fn cells_filters_and_statements() {
    let folder = folder("browse");
    let file = folder.join("a.sqlite");
    sample(&file);
    let before = std::fs::read(&file).unwrap();
    let mut db = Database::open(&file).unwrap();
    let request = Request { table: "Data_Car".into(), filters: vec![("Year".into(), ">2000".into())], sort: Some(("Year".into(), true)), ..Request::default() };
    let page = db.page(&request).unwrap();
    assert_eq!((page.total, page.rows[0].0, page.editable), (2, 11, true));
    assert_eq!(db.page(&Request { table: "Data_Car".into(), search: "volt".into(), ..Request::default() }).unwrap().total, 1);
    db.set_cell("Data_Car", 11, "BaseCost", &parse_value("123", "INT").unwrap()).unwrap();
    assert!(parse_value("12a", "INT").is_err() && parse_value("0,5", "REAL") == Ok(Value::Real(0.5)));
    let copy = db.add_row("Data_Car", Some(11)).unwrap();
    assert_eq!(copy, 13);
    db.delete_row("Data_Car", 12).unwrap();
    let (names, rows, changes) = db.run("UPDATE Data_Car SET Year=1; SELECT COUNT(*) AS n FROM Data_Car").unwrap();
    assert_eq!((names, rows, changes), (vec!["n".to_owned()], vec![vec!["3".to_owned()]], 3));
    // A mistake undoes the whole run.
    assert!(db.run("DELETE FROM Data_Car; SELECT nonsense").is_err() && db.run("ATTACH 'x' AS y").is_err());
    assert_eq!(db.cars().unwrap().len(), 3);
    assert!(db.export(&file).is_err());
    db.export(&folder.join("b.sqlite")).unwrap();
    assert_eq!(Database::open(&folder.join("b.sqlite")).unwrap().cars().unwrap().len(), 3);
    assert_eq!(std::fs::read(&file).unwrap(), before, "the original was changed");
    std::fs::write(folder.join("c.slt"), [7; 64]).unwrap();
    assert!(Database::open(&folder.join("c.slt")).err().unwrap().0.contains("encrypted"));
    assert_eq!(db.export_csv("Data_Car", &folder.join("c.csv")).unwrap(), 3);
    std::fs::remove_dir_all(folder).unwrap();
}

/// Tires, suspension and kits on a real database
fn handling(db: &mut Database, part: usize) -> (i32, i32) {
    let one = |db: &mut Database, sql: &str| db.run(sql).unwrap().1[0][0].parse::<f64>().unwrap();
    let cars: Vec<i64> = db.cars().unwrap().iter().skip(part).step_by(6).map(|c| c.id).collect();
    assert!(db.can_improve_handling());
    let (mut kits, mut done) = (0, 0);
    for car in cars {
        assert!(db.add_whitewalls(car).unwrap() > 3);
        assert!(db.add_edition_tires(car).unwrap() > 2);
        db.add_edition_tires(car).unwrap();
        assert_eq!(one(db, &format!("SELECT COUNT(*) FROM List_UpgradeTireCompound WHERE Ordinal={car} AND IsStock=1")), 1.0);
        if let Err(e) = db.lift(car) {
            assert!(e.0.contains("missing"), "{car}: {e}");
            continue;
        }
        db.lift(car).unwrap();
        let rally = format!("SELECT p.MaxRideHeight - q.MaxRideHeight FROM List_UpgradeSpringDamper u JOIN List_SpringDamperPhysics p ON p.SpringDamperPhysicsID=u.RearSpringDamperPhysicsID JOIN List_UpgradeSpringDamper s ON s.Ordinal=u.Ordinal AND s.IsStock=1 JOIN List_SpringDamperPhysics q ON q.SpringDamperPhysicsID=s.RearSpringDamperPhysicsID WHERE u.Ordinal={car} AND u.Level=4 AND u.IsStock=0");
        let rise = one(db, &rally);
        assert!((rise - 0.508).abs() < 1e-3, "{car}: {rise}");
        db.remove_height_limit(car, Suspension::Race, None).unwrap();
        db.remove_height_limit(car, Suspension::Drift, Some(65.0)).unwrap();
        if let Ok(body) = db.add_widebody(car) {
            kits += 1;
            assert_eq!(db.bodies(car).unwrap().last(), Some(&body));
            assert!(db.remove_widebody(car, car * 1000).is_err());
            if kits % 2 == 0 {
                db.remove_widebody(car, body).unwrap();
            }
        }
        if let Err(e) = db.improve_handling(car) {
            assert!(e.0.contains("comes from"), "{car}: {e}");
        }
        done += 1;
        db.restore(car).unwrap();
    }
    for table in ["Data_Car", "List_SpringDamperPhysics", "List_AntiSwayPhysics", "List_UpgradeTireCompound", "List_UpgradeCarBody", "Data_CarBody", "List_UpgradeCarBodyWeight", "List_UpgradeSpringDamper", "List_UpgradeTireCompoundFictionModOverride"] {
        assert_eq!(one(db, &format!("SELECT COUNT(*) FROM (SELECT * FROM {table} EXCEPT SELECT * FROM stockref.{table})")), 0.0, "{table}");
    }
    (done, kits)
}

#[test]
fn engines_wheels_and_restoring() {
    let folder = folder("cars");
    let file = folder.join("a.sqlite");
    sample(&file);
    let mut db = Database::open(&file).unwrap();
    let cars = db.cars().unwrap();
    assert_eq!((cars[0].engine.as_str(), cars[1].electric, cars[1].autoshow), ("4.0 V8", true, false));
    assert_eq!(db.engines().unwrap()[0].kind, "V8");
    assert_eq!(db.add_swaps(10, false, &[100, 101, 102]).unwrap(), 2);
    assert!(db.add_swaps(11, false, &[100]).is_err());
    db.set_stock_engine(10, 102).unwrap();
    assert_eq!(db.fitted(10, false).unwrap(), [(102, true), (101, false)]);
    assert!(db.remove_swap(10, false, 102).is_err());
    db.remove_swap(10, false, 101).unwrap();
    // Electric to combustion and back
    db.set_stock_engine(11, 101).unwrap();
    assert!(!db.cars().unwrap()[1].electric && db.fitted(11, true).unwrap().is_empty());
    assert!(db.convert_to_electric(12, 200).is_err(), "there is no electric car left to copy from");
    // The opened file is enough to go back, without an untouched one.
    assert!(db.restore(11).unwrap() >= 3 && db.restore(11) == Ok(0));
    db.set_reference(&file).unwrap();
    assert_eq!(db.restore(11), Ok(0));
    assert!(db.cars().unwrap()[1].electric && db.fitted(11, true).unwrap() == [(200, true)]);
    db.convert_to_electric(12, 200).unwrap();
    assert!(db.cars().unwrap()[2].electric);

    let fitment = Fitment { rims_front: vec![21.0, 18.0, 20.0], width_front: vec![265.0, 285.0], track_front: vec![15.0], ..Fitment::default() };
    assert_eq!(db.set_fitment(10, 10001, fitment).unwrap(), 3);
    let now = db.fitment(10, 10001).unwrap();
    // 18 inches come from the factory and are not offered twice.
    assert_eq!((now.rims_front, now.width_front, now.track_front), (vec![20.0, 21.0], vec![265.0, 285.0], vec![15.0]));
    assert!(db.fitment(10, 10000).unwrap().width_front.is_empty());
    db.add_drive(10, true).unwrap();
    assert!(db.add_drive(10, true).is_err());

    let mut power = db.power(10, Some(100), None).unwrap();
    assert_eq!((power.redline, power.boost_drop, power.weight_balance), (Some(7500.0), Some(0.8), Some(0.5)));
    (power.redline, power.boost_drop) = (Some(8500.0), Some(1.6));
    db.set_power(10, &power).unwrap();
    let rows = db.run("SELECT RedlineRPM FROM List_UpgradeEngineCamshaft; SELECT TorqueDropOffScale1 FROM List_UpgradeEngineTurboSingle").unwrap().1;
    assert_eq!(rows, [["0.8"]]);
    assert_eq!(db.power(10, Some(100), None).unwrap().redline, Some(8500.0));
    assert_eq!(db.set_price(None, 1).unwrap(), 3);
    assert!(db.restore(10).unwrap() > 3);
    assert_eq!(db.cars().unwrap()[0].price, 50000);
    drop(db);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn mods_move_to_a_new_version() {
    let folder = folder("merge");
    let [old, new, modded, output] = ["old", "new", "mod", "out"].map(|n| folder.join(format!("{n}.sqlite")));
    for path in [&old, &new, &modded] {
        sample(path);
    }
    let run = |path: &Path, sql: &str| Connection::open(path).unwrap().execute_batch(sql).unwrap();
    run(&new, "UPDATE VersionInfo SET database_version=2; INSERT INTO Data_Car (Id,MediaName) VALUES (20,'DDD_New_26'); UPDATE Data_Car SET Year=2021, BaseCost=60000 WHERE Id=10;");
    run(&modded, "UPDATE Data_Car SET BaseCost=1 WHERE Id=10; UPDATE Data_Car SET NotAvailableInAutoshow=0 WHERE Id=11; DELETE FROM Data_Car WHERE Id=12;
                  INSERT INTO List_UpgradeEngine (Id,Ordinal,EngineID,IsStock) VALUES (10001,10,102,0); INSERT INTO Notes VALUES ('hello'); CREATE TABLE Extra (Id INTEGER PRIMARY KEY); INSERT INTO Extra VALUES (5);");
    let report = merge(&new, &modded, Some(&old), &BTreeSet::new(), &output).unwrap();
    assert_eq!(report.tables["Data_Car"], [0, 2, 1]);
    assert_eq!((report.tables["List_UpgradeEngine"], report.tables["Notes"], report.tables["Extra"]), ([1, 0, 0], [1, 0, 0], [1, 0, 0]));
    assert_eq!(report.conflicts.len(), 1, "{:?}", report.conflicts);
    let mut db = Database::open(&output).unwrap();
    let rows = db.run("SELECT Id,Year,BaseCost,NotAvailableInAutoshow FROM Data_Car WHERE Id IN (10,11,20) ORDER BY Id").unwrap().1;
    assert_eq!(rows, [["10", "2021", "1", "0"], ["11", "2022", "90000", "0"], ["20", "NULL", "NULL", "NULL"]]);
    assert_eq!(db.run("SELECT * FROM VersionInfo").unwrap().1, [["2"]]);
    // Without the old version nothing of the update is overwritten.
    std::fs::remove_file(&output).unwrap();
    let report = merge(&new, &modded, None, &BTreeSet::new(), &output).unwrap();
    assert!(report.conflicts.is_empty() && !report.tables.contains_key("Data_Car"));
    assert!(merge(&new, &modded, None, &BTreeSet::new(), &new).is_err());
    // Tables can be left out, and the mod's quad turbos bring their column along.
    std::fs::remove_file(&output).unwrap();
    for (path, more) in [(&old, ""), (&new, ""), (&modded, ", MassDiff REAL")] {
        run(path, &format!("CREATE TABLE List_UpgradeEngineTurboQuad (Id INTEGER{}, Level INT{more})", if more.is_empty() { " PRIMARY KEY" } else { "" }));
        run(path, "INSERT INTO List_UpgradeEngineTurboQuad (Id,Level) VALUES (1,1)");
    }
    run(&modded, "UPDATE List_UpgradeEngineTurboQuad SET MassDiff=2.5; INSERT INTO List_UpgradeEngineTurboQuad VALUES (2,2,3.5)");
    let report = merge(&new, &modded, Some(&old), &["Data_Car".to_owned()].into(), &output).unwrap();
    assert!(!report.tables.contains_key("Data_Car") && report.notes.len() == 1, "{report:?}");
    let rows = Database::open(&output).unwrap().run("SELECT Id,Level,MassDiff FROM List_UpgradeEngineTurboQuad ORDER BY Id").unwrap().1;
    assert_eq!(rows, [["1", "1", "2.5"], ["2", "2", "3.5"]]);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_real_database_works_too() {
    let Some(file) = std::env::var_os("TORQSMITH_TEST_DB").map(PathBuf::from) else { return };
    let mut db = Database::open(&file).unwrap();
    db.set_reference(&file).unwrap();
    let cars = db.cars().unwrap();
    let (car, electric) = (cars.iter().find(|c| !c.electric).unwrap().id, cars.iter().find(|c| c.electric).unwrap().id);
    let engines: Vec<i64> = db.engines().unwrap().iter().map(|e| e.id).collect();
    println!("{} cars, {} engines", cars.len(), engines.len());
    assert!(db.add_swaps(car, false, &engines[..40]).unwrap() >= 39);
    db.set_stock_engine(electric, engines[5]).unwrap();
    let motor = db.motors().unwrap()[0].id;
    db.convert_to_electric(car, motor).unwrap();
    let body = db.bodies(car).unwrap()[0];
    let old = db.fitment(car, body).unwrap();
    let mut new = old.clone();
    new.lists().into_iter().enumerate().for_each(|(i, l)| l.push(if i < 2 { 27.0 } else if i < 4 { 405.0 } else { 33.0 }));
    assert_eq!(db.set_fitment(car, body, new.clone()).unwrap(), 8, "{old:?}");
    assert_eq!(db.fitment(car, body).unwrap().width_rear.last(), Some(&405.0));
    db.set_price(None, 1).unwrap();
    for id in [car, electric] {
        assert!(db.restore(id).unwrap() > 2);
    }
    assert_eq!(db.fitment(car, body).unwrap(), old);
    let left = db.run("SELECT COUNT(*) FROM (SELECT * FROM List_UpgradeEngine EXCEPT SELECT * FROM stockref.List_UpgradeEngine)").unwrap().1;
    assert_eq!(left, [["0"]]);
    drop(db);
    // Several copies at the same time, each with a part of the cars
    let parts: Vec<(i32, i32)> = std::thread::scope(|scope| {
        let start = |part| {
            let file = &file;
            scope.spawn(move || {
                let mut db = Database::open(file).unwrap();
                db.set_reference(file).unwrap();
                handling(&mut db, part)
            })
        };
        let running: Vec<_> = (0..6).map(start).collect();
        running.into_iter().map(|r| r.join().unwrap()).collect()
    });
    let (done, kits) = parts.iter().fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    println!("{done} cars, {kits} kits");
    assert!(done > 100 && kits > 50);
}

#[test]
fn everything_else_about_cars() {
    use torqsmith_gamedb::extras::{Drive, Geometry};
    let folder = folder("extras");
    let file = folder.join("a.sqlite");
    sample(&file);
    let wing = "Id INTEGER PRIMARY KEY, IsStock INT, Level INT, Sequence INT, ManufacturerId INT, Price INT, RequiresGraphics INT";
    Connection::open(&file)
        .unwrap()
        .execute_batch(&format!(
            "UPDATE Data_Car SET MediaName='CCC_FE_70' WHERE Id=12;
             CREATE TABLE CarBuckets (Id INTEGER PRIMARY KEY, Name TEXT, ParentBucketId INT);
             INSERT INTO CarBuckets VALUES (1,'_&12810209389255790099',0),(2,'My own',1);
             CREATE TABLE Data_Car_Buckets (CarId INTEGER PRIMARY KEY, CarBucket INT);
             INSERT INTO Data_Car_Buckets VALUES (10,2);
             CREATE TABLE ContentOffersMapping (Id INTEGER PRIMARY KEY, ContentId TEXT, ContentType INT, ReleaseDateUTC TEXT);
             INSERT INTO ContentOffersMapping VALUES (1,'10',1,'2027-01-01'),(2,'11',1,'');
             CREATE TABLE List_UpgradeRearWing ({wing}, Ordinal INT);
             INSERT INTO List_UpgradeRearWing VALUES (10000,1,0,1,0,0,0,10);
             CREATE TABLE Data_CarBody (Id INTEGER PRIMARY KEY, Wheelbase REAL, BottomCenterWheelbasePosZ REAL, ModelFrontTrackOuter REAL, ModelRearTrackOuter REAL);
             INSERT INTO Data_CarBody VALUES (10000,2.5,1.2,1.5,1.6);
             CREATE TABLE UpgradeTypes (Id INTEGER PRIMARY KEY, PartName TEXT, IsException INT);
             INSERT INTO UpgradeTypes VALUES (5,'TrackSpacingFront',0);
             CREATE TABLE Upgrades (Id INTEGER PRIMARY KEY, TypeId INT, IsException INT, Name TEXT, Level INT, SortOrder INT, Description TEXT);
             INSERT INTO Upgrades VALUES (1,5,0,'_&1',1,1,'_&2');"
        ))
        .unwrap();
    let mut db = Database::open(&file).unwrap();
    let buckets = db.buckets().unwrap();
    assert_eq!((buckets[0].name.as_str(), buckets[0].group, buckets[1].group), ("Cult Cars", true, false));
    db.set_bucket(&[10], 1).unwrap();
    assert!(db.bucket(10) == Ok(Some(1)) && db.set_bucket(&[10, 11], 2).is_err() && db.bucket(10) == Ok(Some(1)));

    assert_eq!((db.set_released(&[10, 11], true), db.release_date(10)), (Ok(1), Ok(Some(String::new()))));
    assert_eq!((db.set_released(&[10], false), db.release_date(10)), (Ok(1), Ok(Some("2027-01-01".into()))));
    db.set_price(None, 1).unwrap();
    assert_eq!((db.revert_prices(), db.changed_cars().unwrap().len()), (Ok(3), 0));
    assert_eq!((db.set_editions_available(false), db.cars().unwrap()[2].autoshow), (Ok(1), false));

    db.add_body_part(10, 10000, 4).unwrap();
    assert_eq!(db.body_parts(10, 10000).unwrap(), [None, None, None, None, Some(1)]);
    assert!(db.remove_body_part(10, 10000, 4).is_ok() && db.remove_body_part(10, 10000, 4).is_err());
    let old = db.geometry(10, 10000).unwrap().unwrap();
    assert_eq!(old, Geometry { wheelbase: 2.5, position: 1.2, track: None });
    assert!(db.set_geometry(10, 10000, &Geometry { wheelbase: 0.0, ..old }).is_err());
    db.set_geometry(10, 10000, &Geometry { wheelbase: 2.7, ..old }).unwrap();

    let mut wide = db.fitment(10, 10000).unwrap();
    (wide.track_front, wide.rims_front) = (vec![12.5, 20.0], vec![21.0]);
    db.set_fitment(10, 10000, wide).unwrap();
    let texts = db.name_track_widths(&[10]).unwrap();
    assert_eq!(texts["FMT_TrackWidthPerSide_Front_12.5_Name"], "12.5 mm");
    assert_eq!(db.run("SELECT DISTINCT u.Level FROM Upgrades u JOIN List_UpgradeCarBodyTrackSpacingFront t ON t.Level=u.Level").unwrap().1.len(), 2);
    assert_eq!(db.name_track_widths(&[10]).unwrap(), texts);
    assert_eq!(db.changed_cars().unwrap().into_iter().collect::<Vec<_>>(), [10, 12]);

    // A changed car moves into an untouched database, and the others there stay.
    let shared = folder.join("car.sqlite");
    let out = db.export_cars(&[10], &shared).unwrap();
    assert!(out.added > 10);
    let mut clean = Database::open(&file).unwrap();
    clean.set_price(Some(&[11]), 77).unwrap();
    let done = clean.import_cars(&shared, false).unwrap();
    assert!(done.conflicts.is_empty() && done.removed > 5);
    assert_eq!((clean.fitment(10, 10000), clean.geometry(10, 10000).unwrap().unwrap().wheelbase), (db.fitment(10, 10000), 2.7));
    assert_eq!((clean.cars().unwrap().len(), clean.cars().unwrap()[1].price), (3, 77));
    // A rebuilt car takes the place of the same car, and only of that.
    let rebuilt = folder.join("rebuilt.sqlite");
    std::fs::copy(&shared, &rebuilt).unwrap();
    let mut marked = Database::open(&rebuilt).unwrap();
    marked.run("PRAGMA application_id=1179144784; PRAGMA user_version=1174470659").unwrap();
    let ready = folder.join("ready.sqlite");
    marked.export(&ready).unwrap();
    let mut other = Database::open(&file).unwrap();
    let done = other.import_cars(&ready, false).unwrap();
    assert!(done.conflicts.is_empty() && done.cars == 1);
    assert_eq!((other.fitment(10, 10000), other.cars().unwrap().len()), (db.fitment(10, 10000), 3));
    other.run("UPDATE Data_Car SET MediaName='XXX' WHERE Id=10").unwrap();
    assert!(other.import_cars(&ready, false).unwrap_err().0.contains("not in this database"));
    // An engine that another car uses as well is not changed without asking.
    clean.add_swaps(12, false, &[100]).unwrap();
    clean.run("UPDATE Data_Engine SET EngineName='Mine' WHERE EngineID=100").unwrap();
    assert_eq!(clean.import_cars(&shared, false).unwrap().conflicts, ["Data_Engine 100"]);
    assert!(clean.import_cars(&shared, true).unwrap().conflicts.is_empty());
    assert_eq!(clean.engines().unwrap()[0].name, "4.0 V8");

    assert_eq!(db.reset_fitment(10, 10000), Ok(2));
    assert_eq!(db.fitment(10, 10000).unwrap().rims_front, [19.0]);
    // Names by car work without a reference, and naming twice changes nothing.
    assert_eq!((db.name_stock_engines(false), db.name_stock_engines(false), db.name_stock_engines(true)), (Ok(2), Ok(0), Ok(2)));
    db.set_reference(&file).unwrap();
    assert_eq!(db.name_stock_engines(false), Ok(2));
    assert!(db.engines().unwrap()[0].name.starts_with("2020 AAA Fast - 4.0"));
    assert_eq!(db.name_stock_engines(true), Ok(2));
    db.set_stock_engine(11, 100).unwrap();
    assert_eq!((db.drive(11, "BBB_Volt_22", false), db.drive(10, "", true)), (Ok(Drive::MadeCombustion), Ok(Drive::MadeElectric)));
    drop(db);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn sharing_with_a_real_database() {
    let Some(file) = std::env::var_os("TORQSMITH_TEST_DB").map(PathBuf::from) else { return };
    let folder = folder("share");
    let mut db = Database::open(&file).unwrap();
    db.set_reference(&file).unwrap();
    let cars = db.cars().unwrap();
    let time = std::time::Instant::now();
    assert!(db.changed_cars().unwrap().is_empty());
    println!("comparing took {:?}", time.elapsed());
    println!("{:?}", db.buckets().unwrap().iter().map(|b| &b.name).take(60).collect::<Vec<_>>());
    let (car, electric) = (cars.iter().find(|c| !c.electric).unwrap().id, cars.iter().find(|c| c.electric).unwrap().id);
    println!("{} better gearboxes", db.fit_manual(electric).unwrap());
    db.restore(electric).unwrap();
    let engine = db.fitted(car, false).unwrap()[0].0;
    db.set_stock_engine(electric, engine).unwrap();
    let body = db.bodies(car).unwrap()[0];
    for kind in 0..5 {
        db.add_body_part(car, body, kind).unwrap();
    }
    let mut wide = db.fitment(car, body).unwrap();
    wide.track_front.push(31.0);
    db.set_fitment(car, body, wide.clone()).unwrap();
    assert!(!db.name_track_widths(&[car]).unwrap().is_empty());
    println!("{} engines named", db.name_stock_engines(false).unwrap());
    db.name_stock_engines(true).unwrap();
    assert_eq!(db.changed_cars().unwrap(), [car, electric].into_iter().collect());
    let time = std::time::Instant::now();
    let shared = folder.join("cars.sqlite");
    let out = db.export_cars(&[car, electric], &shared).unwrap();
    println!("{out:?} in {:?}, {} kB", time.elapsed(), std::fs::metadata(&shared).unwrap().len() / 1024);
    let mut clean = Database::open(&file).unwrap();
    let time = std::time::Instant::now();
    let done = clean.import_cars(&shared, false).unwrap();
    println!("{done:?} in {:?}", time.elapsed());
    assert!(time.elapsed().as_secs() < 10);
    assert!(done.conflicts.is_empty());
    assert_eq!(clean.fitment(car, body).unwrap(), wide);
    assert_eq!(clean.changed_cars().unwrap(), [car, electric].into_iter().collect());
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn files_scripts_and_steps_back() {
    let folder = folder("files");
    let [file, csv, sql] = ["a.sqlite", "a.csv", "a.sql"].map(|n| folder.join(n));
    sample(&file);
    let mut db = Database::open(&file).unwrap();
    db.keep().unwrap();
    db.export_csv("Data_Car", &csv).unwrap();
    db.run("DELETE FROM Data_Car").unwrap();
    assert_eq!(db.import_csv("Data_Car", &csv).unwrap(), 3);
    assert!(db.import_csv("Data_Car", &csv).is_err() && db.import_csv("Notes", &csv).is_err());
    assert_eq!(db.cars().unwrap().len(), 3);
    db.run("INSERT INTO Notes VALUES ('it''s\na; line'),(NULL); CREATE INDEX Years ON Data_Car (Year); PRAGMA user_version=7").unwrap();
    let rows = db.export_sql(&sql).unwrap();
    let mut new = Database::empty().unwrap();
    assert_eq!(new.import_sql(&sql).unwrap(), rows as u64);
    assert_eq!((new.tables().unwrap(), new.objects().unwrap(), new.numbers().unwrap()), (db.tables().unwrap(), db.objects().unwrap(), [7, 0]));
    assert_eq!(new.run("SELECT * FROM Notes").unwrap().1, [["it's\na; line"], ["NULL"]]);
    db.go_back().unwrap();
    assert!(db.objects().unwrap().iter().all(|o| o.name != "Years"));
    std::fs::remove_dir_all(folder).unwrap();
}

/// A kit that is taken out of a copy comes back from the original, and FH2 gets its drift suspension.
#[test]
fn kits_and_drift_with_real_databases() {
    let folder = folder("kits");
    if let Some(file) = std::env::var_os("TORQSMITH_TEST_DB").map(PathBuf::from) {
        // Without an untouched database as well: a kit comes, gets its wheels and goes, and the car is as before.
        let mut alone = Database::open(&file).unwrap();
        let cars: Vec<i64> = alone.cars().unwrap().iter().map(|c| c.id).collect();
        let made: Vec<(i64, i64)> = cars.iter().filter_map(|c| alone.add_widebody(*c).ok().map(|b| (*c, b))).take(5).collect();
        assert_eq!(made.len(), 5);
        for (car, body) in &made {
            let ids = alone.upgrade_ids(*car, "FrontBumper").unwrap();
            assert!(ids.iter().any(|i| i.stock && i.body == *body) && ids.iter().any(|i| i.stock && i.id == car * 1000), "{car}: {ids:?}");
            assert!(alone.upgrade_ids(*car, "RearWing").unwrap().iter().filter(|i| i.stock).count() <= 1 && !alone.upgrade_ids(*car, "Exhaust").unwrap().is_empty());
            assert!(alone.upgrade_ids(*car, "CarBody").unwrap().len() >= 2 && alone.upgrade_ids(*car, "Nonsense").unwrap().is_empty());
            assert!(alone.geometry(*car, *body).unwrap().is_some_and(|g| g.track.is_some()), "{car}");
            alone.remove_widebody(*car, *body).unwrap();
            assert_eq!(alone.restore(*car), Ok(0), "{car}");
        }
        let mut donor = Database::open(&file).unwrap();
        donor.set_reference(&file).unwrap();
        let car = donor.cars().unwrap()[20].id;
        let body = donor.add_widebody(car).unwrap();
        donor.add_body_part(car, donor.bodies(car).unwrap()[0], 1).unwrap();
        let made = folder.join("donor.sqlite");
        donor.export(&made).unwrap();
        let mut db = Database::open(&file).unwrap();
        assert!(db.kit_offers(&file).unwrap().iter().all(|o| o.new_kits + o.new_parts == 0));
        let offers = db.kit_offers(&made).unwrap();
        println!("{} cars with kits, {:?}", offers.len(), offers.iter().find(|o| o.car == car));
        assert_eq!(offers.iter().filter(|o| o.new_kits + o.new_parts > 0).map(|o| (o.car, o.new_kits, o.new_parts)).collect::<Vec<_>>(), [(car, 1, 1)]);
        println!("{} rows", db.import_kits(&made, car, false).unwrap());
        assert!(db.bodies(car).unwrap().contains(&body));
        assert_eq!((db.import_kits(&made, car, false).unwrap(), db.import_kits(&made, car, true).unwrap()), (0, 0));
        db.set_reference(&made).unwrap();
        println!("left: {:?}", db.changed_cars().unwrap());
        assert!(db.changed_cars().unwrap().is_empty());
        // Other values are only taken when asked for.
        db.run(&format!("UPDATE Data_CarBody SET ModelWheelbase=1 WHERE Id={body}")).unwrap();
        assert!(db.import_kits(&made, car, true).unwrap() == 1 && db.changed_cars().unwrap().is_empty());
    }
    if let Some(file) = std::env::var_os("TORQSMITH_TEST_DB_FH2").map(PathBuf::from) {
        let mut db = Database::open(&file).unwrap();
        db.set_reference(&file).unwrap();
        let cars = db.cars().unwrap();
        let mut worked = 0;
        for car in cars.iter().step_by(9) {
            worked += usize::from(db.remove_height_limit(car.id, Suspension::Drift, Some(50.0)).is_ok());
            db.remove_height_limit(car.id, Suspension::Drift, None).unwrap();
            let id = car.id * 1000 + 905;
            let rows = db.run(&format!("SELECT u.Level, p.MinRideHeight, p.MaxSpringRate>p.MinSpringRate, c.SteerMaxAngle=s.SteerMaxAngle FROM List_UpgradeSpringDamper u JOIN List_SpringDamperPhysics p ON p.SpringDamperPhysicsID=u.RearSpringDamperPhysicsID JOIN Data_Car c ON c.Id=u.Ordinal JOIN stockref.Data_Car s ON s.Id=c.Id WHERE u.Id={id}")).unwrap().1;
            assert_eq!(rows, [["3", "0.01", "1", "1"]], "{}", car.media);
        }
        assert_eq!(worked, cars.iter().step_by(9).count());
        let added: Vec<i64> = cars.iter().map(|c| c.id).filter(|id| db.add_drive(*id, false).is_ok()).collect();
        assert!(!added.is_empty());
        let wrong = "SELECT COUNT(*) FROM List_UpgradeDrivetrain u JOIN Data_Car c ON c.Id=u.Ordinal JOIN Powertrains p ON p.Id=u.PowertrainId WHERE u.DrivetrainID=2170 AND p.EnginePlacementId<>c.EnginePlacementID";
        assert_eq!(db.run(wrong).unwrap().1, [["0"]]);
    }
    std::fs::remove_dir_all(folder).unwrap();
}
