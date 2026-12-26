//! The garage in the database of a save (FH6, and FH2 of Azimuth): cars, their history and the photographed ones.
//! The rules follow the Forza Mod Tool by JXRDN and Draff.

use crate::{Database, Result, err, handling::whole, names, q};
use rusqlite::types::Value;
use std::collections::HashSet;

const GARAGE: &str = "Career_Garage";
const PARTS: &str = "Career_PurchasedParts";
const NO_ID: &str = "00000000-0000-0000-0000-000000000000";
/// What belongs to the time of the owner, not to the car
const HISTORY: [&str; 17] = [
    "PartsValue", "DistanceDriven", "TimeDriven", "TotalWinnings", "TotalRepairs", "NumVictories", "NumPodiums", "NumRaces", "NumTimesSold",
    "TimeDrivenInRoadTrips", "CurOwnerNumRaces", "CurOwnerWinnings", "NumSkillPointsEarned", "HighestSkillScore", "SharedID", "IsFavorite", "HasCurrentOwnerViewedCar",
];
const SAME: [&str; 20] = [
    "PerformanceIndex", "ClassID", "SpeedRating", "OffroadRating", "AccelerationRating", "LaunchRating", "BrakingRating", "HandlingRating", "CurbWeight",
    "WeightDistribution", "AspirationTypeId", "SimPeakPower", "SimPeakAngVel", "SimPeakTorque", "SimPeakTorqueAngVel", "SimRedlineAngVel", "Traction_Road",
    "Traction_OffRoad", "Traction_Snow", "Thumbnail",
];
/// Column of the garage and the end of its table's name
type Parts = [(&'static str, &'static str)];
const OF_CAR: &Parts = &[
    ("Engine", "Engine"), ("Motor", "Motor"), ("Drivetrain", "Drivetrain"), ("CarBody", "CarBody"), ("Brakes", "Brakes"), ("SpringDamper", "SpringDamper"),
    ("AntiSwayFront", "AntiSwayFront"), ("AntiSwayRear", "AntiSwayRear"), ("TireCompound", "TireCompound"), ("RearWing", "RearWing"),
    ("RimSizeFront", "RimSizeFront"), ("RimSizeRear", "RimSizeRear"),
];
const OF_ENGINE: &Parts = &[
    ("Camshaft", "EngineCamshaft"), ("Valves", "EngineValves"), ("Displacement", "EngineDisplacement"), ("PistonsCompression", "EnginePistonsCompression"),
    ("FuelSystem", "EngineFuelSystem"), ("Ignition", "EngineIgnition"), ("Exhaust", "EngineExhaust"), ("Intake", "EngineIntake"), ("Flywheel", "EngineFlywheel"),
    ("Manifold", "EngineManifold"), ("RestrictorPlate", "EngineRestrictorPlate"), ("OilCooling", "EngineOilCooling"), ("SingleTurbo", "EngineTurboSingle"),
    ("TwinTurbo", "EngineTurboTwin"), ("QuadTurbo", "EngineTurboQuad"), ("SuperchargerCSC", "EngineSuperchargerCSC"), ("SuperchargerDSC", "EngineSuperchargerDSC"),
    ("Intercooler", "EngineIntercooler"),
];
const OF_BODY: &Parts = &[
    ("FrontBumper", "CarBodyFrontBumper"), ("RearBumper", "CarBodyRearBumper"), ("Hood", "CarBodyHood"), ("SideSkirts", "CarBodySideSkirt"),
    ("TireWidthFront", "CarBodyTireWidthFront"), ("TireWidthRear", "CarBodyTireWidthRear"), ("WeightReduction", "CarBodyWeight"),
    ("ChassisStiffness", "CarBodyChassisStiffness"), ("TrackSpacingFront", "CarBodyTrackSpacingFront"), ("TrackSpacingRear", "CarBodyTrackSpacingRear"),
    ("FrontAspectRatio", "CarBodyTireAspectRatioFront"), ("RearAspectRatio", "CarBodyTireAspectRatioRear"),
];
const OF_DRIVE: &Parts = &[
    ("Clutch", "DrivetrainClutch"), ("Transmission", "DrivetrainTransmission"), ("Driveline", "DrivetrainDriveline"), ("Differential", "DrivetrainDifferential"),
];
const OF_MOTOR: &Parts = &[("MotorParts", "MotorParts")];
/// Cars of the opening drive and the like, which the garage cannot hold
const NOT_FOR_SALE: [i64; 6] = [2903, 4124, 4125, 4126, 4127, 4129];

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: i64,
    pub car: i64,
    pub favorite: bool,
    pub index: f64,
    pub owner: String,
    pub distance: i64,
    pub top_speed: f64,
    /// The save refers to this entry as a barn find.
    pub barn_find: bool,
    /// Names its photo in the cache of the game, "CTN:…"
    pub picture: String,
}

/// A car of the game that can be put into the garage
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub car: i64,
    pub name: String,
    pub year: i64,
}

type Row = Vec<(String, Value)>;

impl Database {
    pub fn is_garage(&self) -> bool {
        ["Id", "CarId", "Guid"].iter().all(|c| self.has(GARAGE, c))
    }
    fn old_save(&self) -> bool {
        self.has("LastUsedGarageId", "LastUsedGarageId")
    }

    /// Refuses saves with links this program does not know.
    fn check_garage(&self) -> Result<()> {
        if !self.is_garage() || !["GarageId", "PartId"].iter().all(|c| self.has(PARTS, c)) {
            return err("This save stores the garage in an unknown way");
        }
        if self.one::<i64>("SELECT COUNT(*) FROM main.sqlite_master WHERE type='trigger'", &[])? != Some(0) {
            return err("The database of this save has triggers this program does not know");
        }
        let other = self.tables()?.into_iter().find(|t| t.0 != GARAGE && t.0 != PARTS && self.has(&t.0, "GarageId"));
        other.map_or(Ok(()), |t| err(format!("{} refers to the garage in an unknown way", t.0)))
    }

    pub fn garage(&self) -> Result<Vec<Entry>> {
        let pick = |name: &str| if self.has(GARAGE, name) { q(name) } else { "NULL".into() };
        let barn = match (self.has("BarnFinds", "VIN"), self.old_save() && self.has("BarnFinds", "CarOrdinal")) {
            (true, _) => format!("Guid<>'{NO_ID}' AND Guid COLLATE NOCASE IN (SELECT VIN FROM main.BarnFinds WHERE VIN IS NOT NULL)"),
            (_, true) => "CarId IN (SELECT CarOrdinal FROM main.BarnFinds)".into(),
            _ => "0".into(),
        };
        let columns = ["IsFavorite", "PerformanceIndex", "OriginalOwner", "DistanceDriven", "TopSpeed", "Thumbnail"].map(pick).join(",");
        let mut statement = self.connection.prepare(&format!("SELECT Id,CarId,{columns},{barn} FROM main.{GARAGE} ORDER BY Id"))?;
        let read = |r: &rusqlite::Row| {
            Ok(Entry {
                id: r.get(0)?,
                car: r.get(1)?,
                favorite: r.get::<_, Option<i64>>(2)?.unwrap_or(0) != 0,
                index: r.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
                owner: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                distance: r.get::<_, Option<i64>>(5)?.unwrap_or(0),
                top_speed: r.get::<_, Option<f64>>(6)?.unwrap_or(0.0),
                picture: r.get::<_, Value>(7).map(|v| if let Value::Text(t) = v { t } else { String::new() })?,
                barn_find: r.get::<_, Option<bool>>(8)?.unwrap_or(false),
            })
        };
        Ok(statement.query_map([], read)?.collect::<rusqlite::Result<_>>()?)
    }

    /// Adds a row with a new number. `reserved`: numbers the settings of the save refer to
    fn add_entry(&self, row: Row, reserved: &[i64]) -> Result<i64> {
        let mut last = reserved.iter().copied().max().unwrap_or(0);
        for sql in [format!("SELECT MAX(Id) FROM main.{GARAGE}"), format!("SELECT MAX(GarageId) FROM main.{PARTS}"), "SELECT MAX(LastUsedGarageId) FROM main.LastUsedGarageId".into()] {
            if !sql.contains("LastUsed") || self.old_save() {
                last = last.max(self.one(&sql, &[])?.unwrap_or(0));
            }
        }
        let id = last + 1;
        if id > i64::from(i32::MAX) {
            return err("The garage has no free numbers left");
        }
        let guid = "SELECT lower(hex(randomblob(4))||'-'||hex(randomblob(2))||'-4'||substr(hex(randomblob(2)),2)||'-a'||substr(hex(randomblob(2)),2)||'-'||hex(randomblob(6)))";
        let guid: String = self.one(guid, &[])?.unwrap_or_default();
        let mut row: Row = row.into_iter().filter(|c| !c.0.eq_ignore_ascii_case("Id") && !c.0.eq_ignore_ascii_case("Guid")).collect();
        row.extend([("Id".into(), Value::Integer(id)), ("Guid".into(), Value::Text(guid))]);
        let values: Vec<(&str, &dyn rusqlite::ToSql)> = row.iter().map(|c| (c.0.as_str(), &c.1 as &dyn rusqlite::ToSql)).collect();
        self.insert(GARAGE, &values)?;
        if self.old_save() {
            self.exec("UPDATE main.LastUsedGarageId SET LastUsedGarageId=?", &[&id])?;
        }
        Ok(id)
    }

    /// A copy of a car with its parts and tuning, without its history
    pub fn copy_entry(&mut self, id: i64, reserved: &[i64]) -> Result<i64> {
        self.check_garage()?;
        self.atomic(|db| {
            let Some(mut row) = db.row(&format!("SELECT * FROM main.{GARAGE} WHERE Id=?"), &[&id])? else { return err("This car is no longer in the garage") };
            for cell in row.iter_mut().filter(|c| c.0 != "PartsValue" && HISTORY.contains(&c.0.as_str())) {
                cell.1 = Value::Integer(0);
            }
            let new = db.add_entry(row, reserved)?;
            let columns: Vec<String> = db.columns(PARTS)?.iter().filter(|c| c.name != "GarageId").map(|c| q(&c.name)).collect();
            let columns = columns.join(",");
            db.exec(&format!("INSERT INTO main.{PARTS} (GarageId,{columns}) SELECT ?,{columns} FROM main.{PARTS} WHERE GarageId=?"), &[&new, &id])?;
            Ok(new)
        })
    }

    /// Removes cars. Cars in `used` are kept by the settings of the save and refused.
    pub fn remove_entries(&mut self, ids: &[i64], used: &[i64]) -> Result<()> {
        self.check_garage()?;
        let all = self.garage()?;
        if let Some(id) = ids.iter().find(|id| used.contains(id)) {
            return err(format!("Entry {id} is the car you drive. Make another one the current car first"));
        }
        if ids.len() >= all.len() {
            return err("At least one car has to stay in the garage");
        }
        let old = self.old_save();
        if old && all.iter().any(|e| e.barn_find && ids.contains(&e.id)) {
            return err("FH2 needs the cars of its barn finds");
        }
        self.atomic(|db| {
            for id in ids {
                let guid: Option<String> = db.one(&format!("SELECT Guid FROM main.{GARAGE} WHERE Id=?"), &[id])?;
                db.exec(&format!("DELETE FROM main.{PARTS} WHERE GarageId=?"), &[id])?;
                if db.exec(&format!("DELETE FROM main.{GARAGE} WHERE Id=?"), &[id])? != 1 {
                    return err("This car is no longer in the garage");
                }
                if !old && db.has("BarnFinds", "VIN") {
                    db.exec("UPDATE main.BarnFinds SET VIN=?1 WHERE VIN=?2 COLLATE NOCASE", &[&NO_ID, &guid])?;
                }
            }
            Ok(())
        })
    }

    /// Changes the owner, distance and top speed the game shows. `None` stays as it is.
    pub fn set_history(&mut self, ids: &[i64], owner: Option<&str>, distance: Option<i64>, top_speed: Option<f64>) -> Result<()> {
        self.check_garage()?;
        if owner.is_some_and(|o| o.chars().count() > 256 || o.contains(char::is_control)) {
            return err("The name of the owner must be one line with at most 256 letters");
        }
        if distance.is_some_and(|d| !(0..=i64::from(i32::MAX)).contains(&d)) || top_speed.is_some_and(|s| !(0.0..=f64::from(f32::MAX)).contains(&s)) {
            return err("Distance and top speed cannot be negative");
        }
        self.atomic(|db| {
            for id in ids {
                let sql = format!("UPDATE main.{GARAGE} SET OriginalOwner=COALESCE(?,OriginalOwner),DistanceDriven=COALESCE(?,DistanceDriven),TopSpeed=COALESCE(?,TopSpeed) WHERE Id=?");
                db.exec(&sql, &[&owner, &distance, &top_speed, id])?;
            }
            Ok(())
        })
    }

    /// Cars of this game database that fit into a garage
    pub fn offers(&self) -> Result<Vec<Offer>> {
        let drivable = if self.has("Data_Car", "IsDrivable") { "WHERE IsDrivable=1" } else { "" };
        let mut statement = self.connection.prepare(&format!("SELECT Id,MediaName,Year FROM main.Data_Car {drivable}"))?;
        let cars = statement.query_map([], |r| Ok((r.get(0)?, r.get::<_, String>(1)?, r.get(2)?)))?.collect::<rusqlite::Result<Vec<(i64, String, i64)>>>()?;
        let fits = |(id, media, _): &(i64, String, i64)| !names::is_opening_drive(*id, media) && !media.contains("_Traffic_") && !NOT_FOR_SALE.contains(id);
        let mut out: Vec<Offer> = cars.into_iter().filter(fits).map(|(car, media, year)| Offer { car, name: names::friendly(&media), year: names::year(car, &media, year) }).collect();
        out.sort_by_cached_key(|o| (o.name.to_lowercase(), o.year));
        Ok(out)
    }

    fn stock_part(&self, table: &str, key: &str, value: i64) -> Result<Option<Row>> {
        let table = format!("List_Upgrade{table}");
        if !self.has(&table, key) || !self.has(&table, "IsStock") {
            return Ok(None);
        }
        let from = format!("FROM main.{} WHERE {}=? AND IsStock=1", q(&table), q(key));
        if self.one::<i64>(&format!("SELECT COUNT(*) {from}"), &[&value])? > Some(1) {
            return err(format!("{table} has more than one stock part for this car"));
        }
        self.row(&format!("SELECT * {from}"), &[&value])
    }

    /// The values a new car has in the garage
    fn stock_entry(&self, car: i64) -> Result<Row> {
        let Some(data) = self.row("SELECT * FROM main.Data_Car WHERE Id=?", &[&car])? else { return err(format!("The game has no car {car}")) };
        let of = |name: &str| data.iter().find(|c| c.0.eq_ignore_ascii_case(name)).map_or(Value::Null, |c| c.1.clone());
        let mut out: Row = SAME.iter().map(|n| ((*n).to_owned(), of(n))).collect();
        out.push(("CarId".into(), Value::Integer(car)));
        out.push(("TopSpeed".into(), of("SimTopSpeed")));
        out.push(("PeakIntakePSI".into(), if of("PeakIntakePSI") == Value::Null { Value::Real(0.0) } else { of("PeakIntakePSI") }));
        out.extend(["WheelStyle", "WheelStyleRear"].map(|n| (n.to_owned(), Value::Integer(-1))));
        let mut add = |list: &Parts, key: &str, value: i64| -> Result<Vec<(&'static str, Row)>> {
            let mut found = Vec::new();
            for (column, table) in list {
                let part = if value < 0 { None } else { self.stock_part(table, key, value)? };
                out.push(((*column).to_owned(), Value::Integer(part.as_ref().map_or(-1, |p| whole(p, "Id")))));
                found.extend(part.map(|p| (*column, p)));
            }
            Ok(found)
        };
        let main = add(OF_CAR, "Ordinal", car)?;
        let of = |column: &str, key: &str| main.iter().find(|p| p.0 == column).map(|p| whole(&p.1, key));
        let (engine, motor) = (of("Engine", "EngineID"), of("Motor", "MotorID"));
        let (Some(body), Some(drive), true) = (of("CarBody", "CarBodyID"), of("Drivetrain", "DrivetrainID"), engine.or(motor).is_some()) else {
            return err(format!("The database has no complete stock parts for car {car}"));
        };
        add(OF_ENGINE, "EngineID", engine.unwrap_or(-1))?;
        add(OF_BODY, "CarBodyID", body)?;
        add(OF_DRIVE, "DrivetrainID", drive)?;
        add(OF_MOTOR, "MotorID", motor.unwrap_or(-1))?;
        Ok(out)
    }

    /// Puts new cars into the garage, with the stock parts from the database of the same game.
    pub fn add_cars(&mut self, game: &Database, cars: &[i64], reserved: &[i64]) -> Result<Vec<i64>> {
        self.check_garage()?;
        let old = self.old_save();
        if old == game.has("Data_Car", "NotAvailableInAutoshow") || !game.has("List_UpgradeCarBody", "IsStock") {
            return err("The database in the Car Editor is not of the same game as this save");
        }
        let mut statement = self.connection.prepare(&format!("PRAGMA main.table_info({GARAGE})"))?;
        let read = |r: &rusqlite::Row| Ok((r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, bool>(3)?, r.get::<_, Option<String>>(4)?));
        let columns = statement.query_map([], read)?.collect::<rusqlite::Result<Vec<_>>>()?;
        drop(statement);
        let mut rows = Vec::new();
        for car in cars {
            let stock = game.stock_entry(*car)?;
            let mut row = Row::new();
            for (name, kind, needed, default) in &columns {
                let text = kind.eq_ignore_ascii_case("TEXT");
                let value = match name.as_str() {
                    "Id" | "Guid" => continue,
                    n if n.starts_with("Tuning_") => Value::Real(-1.0),
                    "TireBrand" if old => Value::Integer(-1),
                    "TireBrand" => Value::Null,
                    "Thumbnail" if old => Value::Text(String::new()),
                    n if stock.iter().any(|c| c.0.eq_ignore_ascii_case(n)) => stock.iter().find(|c| c.0.eq_ignore_ascii_case(n)).map(|c| c.1.clone()).unwrap_or(Value::Null),
                    "NumOwners" => Value::Integer(1),
                    "Flags" => Value::Integer(if old { 8 } else { 11 }),
                    "OriginalOwner" | "LiveryFileName" | "TuneFileName" => Value::Text(String::new()),
                    "VersionedTuneId" | "VersionedLiveryId" if !old => Value::Text(NO_ID.into()),
                    "FrontTireAspectRatioOffset" | "RearTireAspectRatioOffset" => Value::Real(-1.0),
                    "DefaultManufacturerColorIndex" | "VersionedTuneXUID" => Value::Integer(0),
                    n if HISTORY.contains(&n) => Value::Integer(0),
                    _ if old && text => Value::Text(String::new()),
                    _ if old && !(*needed && default.is_none()) => Value::Integer(0),
                    _ if !needed => Value::Null,
                    _ if default.is_some() => continue,
                    n => return err(format!("The garage needs the value {n}, which this program does not know")),
                };
                row.push((name.clone(), value));
            }
            rows.push(row);
        }
        self.atomic(|db| rows.into_iter().map(|row| db.add_entry(row, reserved)).collect())
    }

    /// Enters cars as photographed and gives how many are new.
    pub fn photograph(&mut self, cars: &[i64]) -> Result<usize> {
        if self.columns("PhotoCaptures")?.iter().map(|c| c.name.as_str()).ne(["CarOrdinal"]) {
            return err("This save stores the photographed cars in an unknown way");
        }
        let known: HashSet<i64> = self.list("SELECT CarOrdinal FROM main.PhotoCaptures", &[])?.into_iter().collect();
        let new: HashSet<i64> = cars.iter().copied().filter(|c| !known.contains(c)).collect();
        self.atomic(|db| {
            for car in &new {
                db.exec("INSERT INTO main.PhotoCaptures (CarOrdinal) VALUES (?)", &[car])?;
            }
            Ok(new.len())
        })
    }

    /// The working copy as bytes
    pub fn to_bytes(&mut self) -> Result<Vec<u8>> {
        let path = self.copy.with_extension("bytes");
        let _ = std::fs::remove_file(&path);
        self.export(&path)?;
        let data = std::fs::read(&path)?;
        std::fs::remove_file(&path)?;
        Ok(data)
    }
    /// Opens a database that is in memory, such as that of a save.
    pub fn from_bytes(data: &[u8]) -> Result<Self> {
        use std::sync::atomic::{AtomicU32, Ordering};
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!("forzacreator-save-{}-{}.sqlite", std::process::id(), NUMBER.fetch_add(1, Ordering::Relaxed)));
        std::fs::write(&path, data)?;
        let database = Self::open(&path);
        std::fs::remove_file(&path)?;
        database
    }
}
