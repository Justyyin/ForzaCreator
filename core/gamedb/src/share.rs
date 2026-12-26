//! Hands single cars to others: a small database with everything that belongs to them, and the way back into a full one.
//! Which rows belong to a car follows the Forza Mod Tool by JXRDN and Draff; its files and these can be exchanged.

use crate::{Column, Database, Error, Result, check_file, err, extras::BODY_PARTS, q, same_file};
use rusqlite::Connection;
use std::{collections::BTreeSet, path::Path};

/// Marks a database with single cars ("FH6C")
const MARK: i64 = 0x4648_3643;
/// Marks a database that holds one rebuilt car in place of the one of the game ("FHRP"), and its version for FH6
const REBUILT: i64 = 0x4648_5250;
const REBUILT_VERSION: i64 = 0x4601_0003;
/// Lists of the game that keep what they say about a car when a rebuilt one takes its place
const KEPT: [&str; 7] = ["OnDiscContent", "ContentOffersMapping", "AllIECars", "CarRarities", "List_AeroPhysics", "List_SpringDamperPhysics", "List_AntiSwayPhysics"];
/// The original refuses files without these tables, even if they are empty.
const ALWAYS: [&str; 12] = [
    "Data_Car", "Data_CarBody", "List_UpgradeCarBody", "List_UpgradeCarBodyChassisStiffness", "List_UpgradeCarBodyTireAspectRatioFront",
    "List_UpgradeCarBodyTireAspectRatioRear", "List_UpgradeCarBodyTireWidthFront", "List_UpgradeCarBodyTireWidthRear",
    "List_UpgradeCarBodyTrackSpacingFront", "List_UpgradeCarBodyTrackSpacingRear", "List_UpgradeCarBodyWeight", "UpgradePresetPackages",
];

/// Column of any table, the table it points to, and the possible names of the key there
const POINTERS: [(&str, &str, &[&str]); 22] = [
    ("CarBodyID", "Data_CarBody", &["Id"]),
    ("EngineID", "Data_Engine", &["EngineID"]),
    ("MotorID", "Data_Motor", &["MotorID"]),
    ("DrivetrainID", "Data_Drivetrain", &["DrivetrainID"]),
    ("TireCompoundID", "List_TireCompound", &["TireCompoundID"]),
    ("AeroPhysicsID", "List_AeroPhysics", &["AeroPhysicsID"]),
    ("FrontSpringDamperPhysicsID", "List_SpringDamperPhysics", &["SpringDamperPhysicsID"]),
    ("RearSpringDamperPhysicsID", "List_SpringDamperPhysics", &["SpringDamperPhysicsID"]),
    ("AntiSwayPhysicsID", "List_AntiSwayPhysics", &["AntiSwayPhysicsID"]),
    ("StockWheelID", "List_Wheels", &["Id"]),
    ("WheelID", "List_Wheels", &["Id"]),
    ("TorqueCurveID", "List_TorqueCurve", &["TorqueCurveID"]),
    ("TorqueCurveFullThrottleID", "List_TorqueCurve", &["TorqueCurveID"]),
    ("TorqueCurveClosedThrottleID", "List_TorqueCurve", &["TorqueCurveID"]),
    ("PartsStringId", "List_PartsStrings", &["Id"]),
    ("PartManufacturerID", "List_PartManufacturer", &["Id"]),
    ("ManufacturerID", "List_PartManufacturer", &["Id"]),
    ("MakeID", "List_CarMake", &["Id"]),
    ("CarBucket", "CarBuckets", &["Id"]),
    ("ParentBucketId", "CarBuckets", &["Id"]),
    ("TireFrictionCurveID", "List_TireFrictionCurve", &["FrictionCurveID", "TireFrictionCurveID"]),
    ("MediaName", "AllIECars", &["MediaName"]),
];
/// The same for columns that come numbered
const NUMBERED: [(&str, &str, &[&str]); 3] = [
    ("frictionmulticurve", "List_TireFrictionMultiCurve", &["FrictionMultiCurveID"]),
    ("affectcurve", "List_TireAffectCurve", &["AffectCurveID"]),
    ("tirefrictioncurveid", "List_TireFrictionCurve", &["FrictionCurveID", "TireFrictionCurveID"]),
];
/// Things that bring along every upgrade that names them
const ENTITIES: [(&str, &str, &str); 4] =
    [("Data_CarBody", "Id", "CarBodyID"), ("Data_Engine", "EngineID", "EngineID"), ("Data_Motor", "MotorID", "MotorID"), ("Data_Drivetrain", "DrivetrainID", "DrivetrainID")];

#[derive(Debug, Clone, PartialEq)]
pub struct SharedCar {
    pub id: i64,
    pub media: String,
    pub year: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shared {
    pub cars: usize,
    pub tables: usize,
    pub removed: usize,
    pub added: usize,
    /// Rows other cars use too, which the file has with other values
    pub conflicts: Vec<String>,
}

struct Table {
    name: String,
    columns: Vec<Column>,
}
impl Table {
    fn find(&self, name: &str) -> Option<String> {
        self.columns.iter().find(|c| c.name.eq_ignore_ascii_case(name)).map(|c| q(&c.name))
    }
    /// Its rows belong to a car, not to a list that cars share.
    fn is_owned(&self) -> bool {
        self.name.starts_with("List_Upgrade") || self.name.starts_with("Data_Car") || self.name == "CarTrackOffsets" || self.find("Ordinal").is_some() || self.find("CarId").is_some()
    }
}

/// Whether a file holds a rebuilt car that takes the place of the one of the game
fn is_rebuilt(connection: &Connection) -> Result<bool> {
    let number = |name: &str| connection.query_row(&format!("PRAGMA {name}"), [], |r| r.get::<_, i64>(0));
    if number("application_id")? != REBUILT {
        return Ok(false);
    }
    if number("user_version")? != REBUILT_VERSION {
        return err("The rebuilt car is for another game than Forza Horizon 6");
    }
    Ok(true)
}

/// Cars in a file with shared cars
pub fn read_shared(path: &Path) -> Result<Vec<SharedCar>> {
    check_file(path)?;
    let connection = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let rebuilt = is_rebuilt(&connection)?;
    if !rebuilt && connection.query_row("PRAGMA application_id", [], |r| r.get::<_, i64>(0))? != MARK {
        return err("This is not a file with single cars. Use Merge for whole databases");
    }
    let mut statement = connection.prepare("SELECT Id, COALESCE(MediaName,''), COALESCE(Year,0) FROM Data_Car ORDER BY MediaName")?;
    let read = |r: &rusqlite::Row| Ok(SharedCar { id: r.get(0)?, media: r.get(1)?, year: r.get(2)? });
    let cars: Vec<SharedCar> = statement.query_map([], read)?.collect::<rusqlite::Result<_>>()?;
    let bodies = "SELECT COUNT(*) FROM List_UpgradeCarBody WHERE Ordinal=? AND IsStock=1";
    for car in &cars {
        if connection.query_row(bodies, [car.id], |r| r.get::<_, i64>(0))? != 1 {
            return err(format!("The file has no body for {}; it has to be exported again", car.media));
        }
    }
    if rebuilt && (cars.len() != 1 || cars[0].id <= 0 || cars[0].media.trim().is_empty()) {
        return err("A file with a rebuilt car has to hold exactly one car");
    }
    if cars.is_empty() { err("The file has no cars") } else { Ok(cars) }
}

impl Database {
    /// Tables that can hold something of a car. The version and the save of a player never move.
    fn shareable(&self, schema: &str) -> Result<Vec<Table>> {
        let names: Vec<String> = self.list(&format!("SELECT name FROM {schema}.sqlite_master WHERE type='table' ORDER BY name"), &[])?;
        let barred = |n: &str| ["sqlite_", "Profile", "NewProfile_", "VersionInfo"].iter().any(|b| n.starts_with(b));
        names.into_iter().filter(|n| !barred(n)).map(|name| Ok(Table { columns: self.columns_in(schema, &name)?, name })).collect()
    }

    /// Notes every row that belongs to some cars, or to all others, in a list of its own.
    fn mark(&self, schema: &str, tables: &[Table], list: &str, cars: &str, others: bool) -> Result<()> {
        self.connection.execute_batch(&format!("DROP TABLE IF EXISTS temp.{list}; CREATE TEMP TABLE {list} (t INT, r INT, PRIMARY KEY (t, r)) WITHOUT ROWID"))?;
        let number = |name: &str| tables.iter().position(|t| t.name.eq_ignore_ascii_case(name));
        let place = |i: usize| format!("{schema}.{}", q(&tables[i].name));
        let chosen = |column: &str| format!("{column} {}IN ({cars})", if others { "NOT " } else { "" });
        let start = |i: usize, condition: &str| self.exec(&format!("INSERT OR IGNORE INTO temp.{list} SELECT {i}, rowid FROM {} WHERE {condition}", place(i)), &[]);
        for (i, table) in tables.iter().enumerate() {
            let condition = match (table.name.as_str(), table.find("Ordinal").or(table.find("CarId"))) {
                ("Data_Car" | "CarTrackOffsets", _) => chosen("Id"),
                ("OnDiscContent" | "ContentOffersMapping", _) => format!("ContentType=1 AND {}", chosen("CAST(ContentId AS INT)")),
                (_, Some(column)) => chosen(&column),
                // Wheels in the shop belong to everybody.
                ("List_Wheels", _) if others && number("WheelAnnotations").is_some() => format!("Id IN (SELECT WheelID FROM {schema}.WheelAnnotations)"),
                _ => continue,
            };
            start(i, &condition)?;
        }
        // What the marked rows of one table bring along from another
        let mut links: Vec<(usize, String)> = Vec::new();
        let marked = |i: usize, column: &str| format!("(SELECT s.{column} FROM {} s JOIN temp.{list} m ON m.t={i} AND m.r=s.rowid)", place(i));
        let mut link = |from: usize, column: &str, to: &str, keys: &[&str], more: &str| {
            let Some(target) = number(to).filter(|t| tables[*t].name != "Data_Car") else { return };
            if let Some(key) = keys.iter().find_map(|k| tables[target].find(k)) {
                let compare = if to == "AllIECars" { " COLLATE NOCASE" } else { "" };
                links.push((target, format!("{key}{compare} IN {}{more}", marked(from, column))));
            }
        };
        for (i, table) in tables.iter().enumerate() {
            for column in &table.columns {
                let (name, lower) = (q(&column.name), column.name.to_lowercase());
                let numbered = |p: &&(&str, &str, &[&str])| lower.strip_prefix(p.0).is_some_and(|r| p.0 != "tirefrictioncurveid" || r.bytes().all(|b| b.is_ascii_digit()));
                let known = POINTERS.iter().find(|p| p.0.eq_ignore_ascii_case(&column.name)).or(NUMBERED.iter().find(numbered));
                if let Some((from, to, keys)) = known
                    && (*from != "MediaName" || ["Data_Car", "Data_Engine", "Data_Motor"].contains(&table.name.as_str()))
                {
                    link(i, &name, to, keys, "");
                }
            }
            if table.name.starts_with("List_Upgrade") && table.find("Id").is_some() {
                link(i, "Id", "CarPartNames", &["Id"], "");
                if table.name == "List_UpgradeTireCompound" {
                    link(i, "Id", "List_UpgradeTireCompoundFictionModOverride", &["PartId"], "");
                }
            }
            if let Some(axle) = table.name.strip_prefix("List_UpgradeCarBodyTrackSpacing")
                && let Some(types) = number("UpgradeTypes")
            {
                let part = if tables[types].find("PartName").is_some() { format!("PartName='TrackSpacing{axle}'") } else { format!("PartEnum={}", if axle == "Front" { 42 } else { 43 }) };
                let kinds = format!("(SELECT Id FROM {} WHERE {part} AND IsException=0)", place(types));
                link(i, "Level", "Upgrades", &["Level"], &format!(" AND IsException=0 AND TypeId IN {kinds}"));
            }
            if let Some((_, key, column)) = ENTITIES.iter().find(|e| e.0 == table.name) {
                for other in tables.iter().filter(|o| o.name.starts_with("List_Upgrade") && o.find("Ordinal").is_none()) {
                    link(i, key, &other.name, &[column], "");
                }
                if table.name == "Data_CarBody" {
                    link(i, key, "Data_CarBody_DummyAxle", &["Id"], "");
                }
            }
        }
        for (i, table) in tables.iter().enumerate() {
            let mut statement = self.connection.prepare(&format!("PRAGMA {schema}.foreign_key_list({})", q(&table.name)))?;
            let read = |r: &rusqlite::Row| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(2)?, r.get::<_, String>(3)?, r.get::<_, Option<String>>(4)?));
            let keys: Vec<(i64, String, String, Option<String>)> = statement.query_map([], read)?.collect::<rusqlite::Result<_>>()?;
            for group in keys.chunk_by(|a, b| a.0 == b.0) {
                let Some(target) = number(&group[0].1).filter(|t| tables[*t].name != "Data_Car") else { continue };
                let own: Vec<&Column> = tables[target].columns.iter().filter(|c| c.key).collect();
                let pairs: Option<Vec<(String, String)>> =
                    group.iter().enumerate().map(|(n, k)| Some((q(&k.2), q(k.3.as_deref().or(own.get(n).map(|c| c.name.as_str()))?)))).collect();
                let Some(pairs) = pairs else { continue };
                links.push((target, match &pairs[..] {
                    [(from, to)] => format!("{to} IN {}", marked(i, from)),
                    _ => {
                        let side = |s: fn(&(String, String)) -> &String| pairs.iter().map(s).cloned().collect::<Vec<_>>();
                        let from = side(|p| &p.0).join(",s.");
                        format!("({}) IN {}", side(|p| &p.1).join(","), marked(i, &from))
                    }
                }));
            }
        }
        for _ in 0..64 {
            let mut new = 0;
            for (target, condition) in &links {
                new += start(*target, condition)?;
            }
            if new == 0 {
                return Ok(());
            }
        }
        err("The parts of these cars point to each other without end")
    }

    /// Writes some cars with everything they need into a file for others.
    pub fn export_cars(&mut self, cars: &[i64], output: &Path) -> Result<Shared> {
        if cars.is_empty() || same_file(output, &self.source) {
            return err("Choose a car and a new name for the file");
        }
        let ids = cars.iter().collect::<BTreeSet<_>>().into_iter().map(i64::to_string).collect::<Vec<_>>().join(",");
        let tables = self.shareable("main")?;
        self.mark("main", &tables, "mine", &ids, false)?;
        let partial = output.with_extension("partial");
        let _ = std::fs::remove_file(&partial);
        self.connection.execute("ATTACH ? AS target", [partial.to_string_lossy()])?;
        let mut done = Shared { cars: cars.len(), ..Shared::default() };
        let result = (|| -> Result<()> {
            self.connection.execute_batch(&format!("PRAGMA target.application_id={MARK}; PRAGMA target.user_version=1; BEGIN"))?;
            for (i, table) in tables.iter().enumerate() {
                let rows: i64 = self.one("SELECT COUNT(*) FROM temp.mine WHERE t=?", &[&(i as i64)])?.unwrap_or(0);
                if rows == 0 && !ALWAYS.contains(&table.name.as_str()) && !BODY_PARTS.iter().any(|p| p.0 == table.name) {
                    continue;
                }
                let sql: String = self.one("SELECT sql FROM main.sqlite_master WHERE type='table' AND name=?", &[&table.name])?.unwrap_or_default();
                let Some(open) = sql.find('(') else { return err(format!("{} cannot be copied", table.name)) };
                let name = q(&table.name);
                self.connection.execute_batch(&format!("CREATE TABLE target.{name} {}", &sql[open..]))?;
                done.added += self.exec(&format!("INSERT INTO target.{name} SELECT x.* FROM main.{name} x JOIN temp.mine m ON m.t={i} AND m.r=x.rowid"), &[])?;
                done.tables += 1;
            }
            Ok(())
        })();
        self.connection.execute_batch(if result.is_ok() { "COMMIT" } else { "ROLLBACK" })?;
        self.release("target")?;
        let result = result.and_then(|_| read_shared(&partial)).and_then(|_| Ok(std::fs::rename(&partial, output)?));
        if result.is_err() {
            let _ = std::fs::remove_file(&partial);
        }
        result.map(|_| done)
    }

    /// Lets go of an attached file.
    pub(crate) fn release(&self, name: &str) -> Result<()> {
        self.connection.flush_prepared_statement_cache();
        Ok(self.connection.execute_batch(&format!("DETACH {name}"))?)
    }

    /// Puts cars of a file in the place of those here, or adds them. Other cars keep every row they use; where the file has other
    /// values for such a row, nothing happens and the report names it, unless `replace` is set.
    pub fn import_cars(&mut self, path: &Path, replace: bool) -> Result<Shared> {
        let cars = read_shared(path)?;
        let rebuilt = is_rebuilt(&Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?)?;
        if rebuilt {
            let here: Option<String> = self.one("SELECT MediaName FROM main.Data_Car WHERE Id=?", &[&cars[0].id])?;
            if !here.is_some_and(|h| h.eq_ignore_ascii_case(&cars[0].media)) {
                return err(format!("The rebuilt car takes the place of {} with the number {}, but that car is not in this database", cars[0].media, cars[0].id));
            }
        }
        let ids = cars.iter().map(|c| c.id.to_string()).collect::<Vec<_>>().join(",");
        self.connection.execute("ATTACH ? AS donor", [path.to_string_lossy()])?;
        let mut done = Shared { cars: cars.len(), ..Shared::default() };
        let result = self.atomic(|db| {
            let (ours, theirs) = (db.shareable("main")?, db.shareable("donor")?);
            db.mark("main", &ours, "mine", &ids, false)?;
            db.mark("main", &ours, "others", &ids, true)?;
            for (i, table) in ours.iter().enumerate() {
                let supplied = theirs.iter().any(|t| t.name.eq_ignore_ascii_case(&table.name));
                let kept = rebuilt && KEPT.iter().any(|k| table.name.eq_ignore_ascii_case(k));
                if !kept && (supplied || table.is_owned()) {
                    let rows = format!("SELECT r FROM temp.mine WHERE t={i} EXCEPT SELECT r FROM temp.others WHERE t={i}");
                    done.removed += db.exec(&format!("DELETE FROM main.{} WHERE rowid IN ({rows})", q(&table.name)), &[])?;
                }
            }
            for table in &theirs {
                let name = q(&table.name);
                let list = table.columns.iter().map(|c| q(&c.name)).collect::<Vec<_>>();
                match ours.iter().find(|t| t.name.eq_ignore_ascii_case(&table.name)) {
                    None if rebuilt => return err(format!("The rebuilt car is for another version of the game: {} is not in this database", table.name)),
                    None => {
                        let sql: String = db.one("SELECT sql FROM donor.sqlite_master WHERE type='table' AND name=?", &[&table.name])?.unwrap_or_default();
                        let Some(open) = sql.find('(') else { return err(format!("{} cannot be copied", table.name)) };
                        db.connection.execute_batch(&format!("CREATE TABLE main.{name} {}", &sql[open..]))?;
                    }
                    Some(own) if own.columns.len() != list.len() || !table.columns.iter().all(|c| own.find(&c.name).is_some()) => {
                        return err(format!("The file is for another version of the game: {} has other columns", table.name));
                    }
                    Some(_) => {}
                }
                let equal = |names: &mut dyn Iterator<Item = &String>| names.map(|c| format!("b.{c} IS d.{c}")).collect::<Vec<_>>().join(" AND ");
                let keys: Vec<String> = table.columns.iter().filter(|c| c.key).map(|c| q(&c.name)).collect();
                let (same, columns) = (equal(&mut list.iter()), list.join(","));
                // Keys are never empty, and only "=" is sure to use their index.
                let here = if keys.is_empty() { same.clone() } else { keys.iter().map(|c| format!("b.{c}=d.{c}")).collect::<Vec<_>>().join(" AND ") };
                if !keys.is_empty() {
                    let differs = format!("FROM donor.{name} d CROSS JOIN main.{name} b ON {here} WHERE NOT ({same})");
                    let first = q(keys[0].trim_matches('"'));
                    if replace {
                        db.exec(&format!("DELETE FROM main.{name} WHERE rowid IN (SELECT b.rowid {differs})"), &[])?;
                    } else {
                        let found: Vec<String> = db.list(&format!("SELECT CAST(d.{first} AS TEXT) {differs}"), &[])?;
                        done.conflicts.extend(found.into_iter().map(|id| format!("{} {id}", table.name)));
                    }
                }
                let added = db.exec(&format!("INSERT INTO main.{name} ({columns}) SELECT {columns} FROM donor.{name} d WHERE NOT EXISTS (SELECT 1 FROM main.{name} b WHERE {here})"), &[])?;
                done.added += added;
                done.tables += usize::from(added > 0);
            }
            // Leaves everything as it was.
            if done.conflicts.is_empty() { Ok(()) } else { Err(Error(String::new())) }
        });
        self.release("donor")?;
        match result {
            Err(e) if done.conflicts.is_empty() => Err(e),
            _ => Ok(done),
        }
    }
}
