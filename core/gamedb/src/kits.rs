//! Widebody kits and body parts of another database for one car. The rules follow the Forza Mod Tool by JXRDN and Draff.

use crate::{
    Database, Error, Result, check_file, err,
    handling::{BODY_TABLES, block},
    q,
};
use std::{collections::BTreeSet, path::Path};

const BODIES: &str = "List_UpgradeCarBody";
const WINGS: &str = "List_UpgradeRearWing";
const TUNES: &str = "UpgradePresetPackages";

/// What the other database has for a car
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KitOffer {
    pub car: i64,
    pub media: String,
    /// Kits, and those the open database does not have
    pub kits: usize,
    pub new_kits: usize,
    /// New parts for the body from the factory
    pub new_parts: usize,
}

impl Database {
    fn with_donor<T>(&mut self, path: &Path, work: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        check_file(path)?;
        self.connection.execute("ATTACH ? AS donor", [path.to_string_lossy()])?;
        let result = self.body_tables().and_then(|_| work(self));
        self.release("donor")?;
        result
    }

    /// Tables with body parts that both databases have
    fn body_tables(&self) -> Result<Vec<(&'static str, &'static str)>> {
        for table in ["Data_Car", "Data_CarBody", BODIES, WINGS] {
            if self.columns(table)?.is_empty() || self.columns_in("donor", table)?.is_empty() {
                return err(format!("The table {table} is missing. Choose the complete database of the same game."));
            }
        }
        let mut out = Vec::new();
        for (table, body) in BODY_TABLES {
            let there = [self.columns(table)?.is_empty(), self.columns_in("donor", table)?.is_empty()];
            let newer = table.contains("AspectRatio") || table.contains("TrackSpacing");
            match there {
                [false, false] => out.push((table, body)),
                [true, true] if newer => {}
                _ => return err(format!("The databases do not fit together: {table} is missing in one of them")),
            }
        }
        Ok(out)
    }

    /// Cars for which the other database has kits or parts
    pub fn kit_offers(&mut self, donor: &Path) -> Result<Vec<KitOffer>> {
        self.with_donor(donor, |db| {
            let stock = format!("JOIN main.{BODIES} b ON b.Ordinal=s.Ordinal AND b.IsStock=1 AND b.CarBodyID=s.CarBodyID");
            let mut parts: Vec<String> = db.body_tables()?.iter().map(|(table, body)| {
                format!("SELECT s.Ordinal car FROM donor.{BODIES} s {stock} JOIN donor.{table} p ON p.{body}=s.CarBodyID
                         WHERE s.IsStock=1 AND p.IsStock=0 AND NOT EXISTS (SELECT 1 FROM main.{table} x WHERE x.Id=p.Id)")
            }).collect();
            parts.push(format!(
                "SELECT s.Ordinal FROM donor.{BODIES} s {stock} JOIN donor.{WINGS} w ON w.Ordinal=s.Ordinal
                 WHERE s.IsStock=1 AND w.IsStock=0 AND NOT EXISTS (SELECT 1 FROM main.{WINGS} x WHERE x.Id=w.Id)"
            ));
            let sql = format!(
                "WITH parts AS (SELECT car, COUNT(*) n FROM ({}) GROUP BY car),
                 kits AS (SELECT d.Ordinal car, COUNT(*) n, SUM(NOT EXISTS (SELECT 1 FROM main.{BODIES} x WHERE x.Ordinal=d.Ordinal AND x.CarBodyID=d.CarBodyID)) fresh
                          FROM donor.{BODIES} d WHERE d.IsStock=0 GROUP BY d.Ordinal)
                 SELECT c.Id, COALESCE(c.MediaName,''), COALESCE(k.n,0), COALESCE(k.fresh,0), COALESCE(p.n,0) FROM donor.Data_Car c JOIN main.Data_Car m ON m.Id=c.Id
                 LEFT JOIN kits k ON k.car=c.Id LEFT JOIN parts p ON p.car=c.Id WHERE k.n>0 OR p.n>0 ORDER BY 2 COLLATE NOCASE",
                parts.join(" UNION ALL ")
            );
            let mut statement = db.connection.prepare(&sql)?;
            let read = |r: &rusqlite::Row| Ok(KitOffer { car: r.get(0)?, media: r.get(1)?, kits: r.get::<_, i64>(2)? as usize, new_kits: r.get::<_, i64>(3)? as usize, new_parts: r.get::<_, i64>(4)? as usize });
            Ok(statement.query_map([], read)?.collect::<rusqlite::Result<_>>()?)
        })
    }

    /// Takes over the kits and body parts of a car. `replace` also takes rows this database has with other values.
    /// Returns the number of written rows.
    pub fn import_kits(&mut self, donor: &Path, car: i64, replace: bool) -> Result<usize> {
        self.with_donor(donor, |db| db.atomic(|db| db.kits_of(car, replace)))
    }

    fn kits_of(&mut self, car: i64, replace: bool) -> Result<usize> {
        let tables = self.body_tables()?;
        let replace_all = i64::from(replace);
        let sql = format!(
            "SELECT d.CarBodyID, d.Id FROM donor.{BODIES} d JOIN main.{BODIES} b ON b.Ordinal=d.Ordinal AND b.CarBodyID=d.CarBodyID AND b.IsStock=1 WHERE d.Ordinal=? AND d.IsStock=1"
        );
        let pairs = |db: &Self, sql: &str, values: &[&dyn rusqlite::ToSql]| -> Result<Vec<(i64, i64)>> {
            Ok(db.connection.prepare(sql)?.query_map(values, |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?)
        };
        let stock = pairs(self, &sql, &[&car])?;
        let [(stock_body, stock_part)] = stock[..] else { return err("Both databases must have the same single body from the factory for this car") };
        let kits = pairs(
            self,
            &format!("SELECT d.CarBodyID, d.Id FROM donor.{BODIES} d WHERE d.Ordinal=? AND d.IsStock=0 AND (?=1 OR NOT EXISTS (SELECT 1 FROM main.{BODIES} b WHERE b.Ordinal=d.Ordinal AND b.CarBodyID=d.CarBodyID)) ORDER BY 1"),
            &[&car, &replace_all],
        )?;
        let mut written = 0;
        for (table, body) in &tables {
            let missing = format!("SELECT p.Id FROM donor.{table} p WHERE p.{body}=? AND p.IsStock=0 AND (?=1 OR NOT EXISTS (SELECT 1 FROM main.{table} b WHERE b.Id=p.Id))");
            for id in self.list::<i64>(&missing, &[&stock_body, &replace_all])? {
                written += self.take(table, "Id", id, Some(body), true, replace)?;
            }
        }
        let tunes = !self.columns(TUNES)?.is_empty() && !self.columns_in("donor", TUNES)?.is_empty();
        let mut presets = |db: &Self, part: i64, all: i64| -> Result<()> {
            if tunes {
                let sql = format!("SELECT p.Id FROM donor.{TUNES} p WHERE p.Ordinal=? AND p.CarBody=? AND (?=1 OR NOT EXISTS (SELECT 1 FROM main.{TUNES} b WHERE b.Id=p.Id))");
                for id in db.list::<i64>(&sql, &[&car, &part, &all])? {
                    written += db.take(TUNES, "Id", id, Some("Ordinal"), true, replace)?;
                }
            }
            Ok(())
        };
        presets(self, stock_part, replace_all)?;
        for (_, part) in &kits {
            presets(self, *part, 1)?;
        }
        for &(body, part) in &kits {
            let start = block(body);
            if !(1..=9).contains(&(body - car * 1000)) || !(start..start + 100).contains(&part) {
                return err(format!("The kit {part} has an unusual number and was not taken over"));
            }
            if self.count(BODIES, "CarBodyID=? AND Ordinal<>?", &[&body, &car])? > 0 {
                return err(format!("The body {body} belongs to another car here"));
            }
            written += self.take("Data_CarBody", "Id", body, None, true, replace)?;
            written += self.take("Data_CarBody_DummyAxle", "Id", body, None, false, replace)?;
            written += self.take(BODIES, "Id", part, Some("Ordinal"), true, replace)?;
            for (table, column) in &tables {
                let ids = self.list::<i64>(&format!("SELECT Id FROM donor.{table} WHERE {column}=? ORDER BY Id"), &[&body])?;
                if ids.is_empty() {
                    return err(format!("The kit {part} has no rows in {table}"));
                }
                for id in ids {
                    written += self.take(table, "Id", id, Some(column), true, replace)?;
                }
            }
            written += self.part_positions(car, body, replace)?;
        }
        let wings = format!("SELECT w.Id FROM donor.{WINGS} w WHERE w.Ordinal=? AND (?=1 OR NOT EXISTS (SELECT 1 FROM main.{WINGS} b WHERE b.Id=w.Id))");
        for id in self.list::<i64>(&wings, &[&car, &replace_all])? {
            written += self.take(WINGS, "Id", id, Some("Ordinal"), true, replace)?;
        }
        let mut aero = BTreeSet::new();
        for body in kits.iter().map(|k| k.0).chain([stock_body]) {
            aero.extend(self.list::<Option<i64>>("SELECT AeroPhysicsID FROM donor.List_UpgradeCarBodyFrontBumper WHERE CarBodyID=?", &[&body])?);
        }
        let sql = format!("SELECT AeroPhysicsID FROM donor.{WINGS} WHERE Ordinal=?1 AND Id IN (SELECT Id FROM main.{WINGS} WHERE Ordinal=?1)");
        aero.extend(self.list::<Option<i64>>(&sql, &[&car])?);
        for id in aero.into_iter().flatten().filter(|id| *id > 0) {
            written += self.take("List_AeroPhysics", "AeroPhysicsID", id, None, false, replace)?;
        }
        Ok(written)
    }

    fn part_positions(&self, car: i64, body: i64, replace: bool) -> Result<usize> {
        const TABLE: &str = "CarPartPositions";
        let Some(columns) = self.same_columns("donor", TABLE)? else { return Ok(0) };
        let there = self.one::<i64>(&format!("SELECT COUNT(*) FROM donor.{TABLE} WHERE Ordinal=? AND ID=?"), &[&car, &body])?.unwrap_or(0) > 0;
        let list = columns.as_str();
        let side = |schema: &str| format!("SELECT {list} FROM {schema}.{TABLE} WHERE Ordinal={car} AND ID={body}");
        let differs = self.one::<i64>(&format!("SELECT (SELECT COUNT(*) FROM ({0} EXCEPT {1})) + (SELECT COUNT(*) FROM ({1} EXCEPT {0}))", side("main"), side("donor")), &[])?;
        if differs == Some(0) {
            return Ok(0);
        }
        if replace && there {
            self.exec(&format!("DELETE FROM main.{TABLE} WHERE Ordinal=? AND ID=?"), &[&car, &body])?;
        }
        let sql = format!(
            "INSERT INTO main.{TABLE} ({columns}) SELECT {columns} FROM donor.{TABLE} WHERE Ordinal=?1 AND ID=?2 EXCEPT SELECT {columns} FROM main.{TABLE} WHERE Ordinal=?1 AND ID=?2"
        );
        self.exec(&sql, &[&car, &body])
    }

    /// Copies a row. One that is here with other values stays, unless `replace` is set; a needed one is an error then.
    fn take(&self, table: &str, key: &str, id: i64, owner: Option<&str>, needed: bool, replace: bool) -> Result<usize> {
        let Some(columns) = self.same_columns("donor", table)? else {
            return if needed { err(format!("{table} has other columns in the two databases")) } else { Ok(0) };
        };
        let (name, key) = (q(table), q(key));
        if self.one::<i64>(&format!("SELECT COUNT(*) FROM donor.{name} WHERE {key}=?"), &[&id])? != Some(1) {
            return if needed { err(format!("{table} {id} is not there exactly once in the other database")) } else { Ok(0) };
        }
        if self.count(table, &format!("{key}=?"), &[&id])? > 0 {
            if let Some(owner) = owner {
                let read = |schema: &str| self.one::<i64>(&format!("SELECT {} FROM {schema}.{name} WHERE {key}=?", q(owner)), &[&id]);
                if read("main")? != read("donor")? {
                    return err(format!("{table} {id} belongs to another car or body here"));
                }
            }
            let same = format!("SELECT COUNT(*) FROM (SELECT {columns} FROM donor.{name} WHERE {key}=?1 EXCEPT SELECT {columns} FROM main.{name} WHERE {key}=?1)");
            if self.one::<i64>(&same, &[&id])? == Some(0) {
                return Ok(0);
            }
            if !replace {
                let text = format!("{table} {id} is here with other values. Nothing was changed; choose \"Replace\" to take the values of the other database");
                return if needed { Err(Error(text)) } else { Ok(0) };
            }
            self.exec(&format!("DELETE FROM main.{name} WHERE {key}=?"), &[&id])?;
        }
        self.exec(&format!("INSERT INTO main.{name} ({columns}) SELECT {columns} FROM donor.{name} WHERE {key}=?"), &[&id])
    }
}
