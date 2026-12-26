//! Carries the changes of a mod over to a newer database of the game.

use crate::{Database, Error, Result, err, q, same_file};
use rusqlite::{ToSql, types::Value};
use std::{collections::{BTreeMap, BTreeSet}, path::Path};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// Table with added, changed and removed rows
    pub tables: BTreeMap<String, [usize; 3]>,
    /// Values that both the update and the mod changed; the mod wins
    pub conflicts: Vec<String>,
    pub skipped: Vec<String>,
    /// What else happened, for example new columns
    pub notes: Vec<String>,
}

/// The game checks this one; it always stays as it is in the new version.
const KEEP: [&str; 1] = ["VersionInfo"];

/// `old` is the untouched version the mod was made for. Without it only rows are added that the new version
/// does not have, because changes of the mod cannot be told from changes of the update.
/// Tables in `leave` stay as they are in the new version.
pub fn merge(new: &Path, modded: &Path, old: Option<&Path>, leave: &BTreeSet<String>, output: &Path) -> Result<Report> {
    if [Some(new), Some(modded), old].into_iter().flatten().any(|p| same_file(p, output)) {
        return err("Choose a new name for the result. The sources are never overwritten.");
    }
    let mut db = Database::open(new)?;
    for (path, name) in [(Some(modded), "changed"), (old, "original")] {
        if let Some(path) = path {
            crate::check_file(path)?;
            db.connection.execute(&format!("ATTACH ? AS {name}"), [path.to_string_lossy()])?;
        }
    }
    let mut report = Report::default();
    db.atomic(|db| {
        let tables: Vec<String> = db.list("SELECT name FROM changed.sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name", &[])?;
        for table in tables.iter().filter(|t| !KEEP.contains(&t.as_str()) && !leave.contains(*t)) {
            match one_table(db, table, old.is_some(), &mut report) {
                Ok(counts) if counts != [0; 3] => drop(report.tables.insert(table.clone(), counts)),
                Ok(_) => {}
                Err(e) => return Err(Error(format!("{table}: {e}"))),
            }
        }
        Ok(())
    })?;
    db.export(output)?;
    Ok(report)
}

/// Columns that mods add for quad turbos and water-methanol injection. The new version gets them as well.
const ADDED: [&str; 5] = ["MassDiff", "WeightDistDiff", "OffThrottleMomentInertia", "releaseOrder", "WaterMethanolInjection"];

fn added_columns(db: &Database, table: &str, report: &mut Report) -> Result<()> {
    const QUAD: [(&str, &str); 4] = [("MassDiff", "REAL"), ("WeightDistDiff", "REAL"), ("OffThrottleMomentInertia", "REAL"), ("releaseOrder", "INTEGER")];
    const WATER: [(&str, &str); 1] = [("WaterMethanolInjection", "INTEGER DEFAULT 0")];
    let list: &[(&str, &str)] = match table {
        "List_UpgradeEngineTurboQuad" => &QUAD,
        "NewProfile_Career_Garage" | "UpgradePresetPackages" if !db.columns_in("changed", "List_UpgradeEngineWaterMethanolInjection")?.is_empty() => &WATER,
        _ => return Ok(()),
    };
    let has = |schema: &str, name: &str| Ok::<_, Error>(db.columns_in(schema, table)?.iter().any(|c| c.name.eq_ignore_ascii_case(name)));
    for (name, kind) in list {
        if has("changed", name)? && !has("main", name)? {
            if has("original", name).unwrap_or(false) {
                report.skipped.push(format!("{table}: the update removed the column {name} that the mod uses"));
                continue;
            }
            db.connection.execute_batch(&format!("ALTER TABLE main.{} ADD COLUMN {} {kind}", q(table), q(name)))?;
            report.notes.push(format!("{table}: the column {name} of the mod was added"));
        }
    }
    Ok(())
}

fn one_table(db: &Database, table: &str, three_way: bool, report: &mut Report) -> Result<[usize; 3]> {
    let name = q(table);
    let mut theirs = db.columns_in("changed", table)?;
    if !db.columns_in("main", table)?.is_empty() {
        added_columns(db, table, report)?;
    }
    let ours = db.columns_in("main", table)?;
    // Some mods made this table without a key. Their numbers must still be unique.
    if table == "List_UpgradeEngineTurboQuad" && !theirs.iter().any(|c| c.key) {
        let twice: Option<i64> = db.one(&format!("SELECT 1 FROM changed.{name} GROUP BY Id HAVING COUNT(*)>1 OR typeof(Id)<>'integer' LIMIT 1"), &[])?;
        if twice.is_none() {
            theirs.iter_mut().filter(|c| c.name.eq_ignore_ascii_case("Id")).for_each(|c| c.key = true);
        }
    }
    if ours.is_empty() {
        let sql: Option<String> = db.one("SELECT sql FROM changed.sqlite_master WHERE type='table' AND name=?", &[&table])?;
        let known = three_way && !db.columns_in("original", table)?.is_empty();
        let Some(sql) = sql.filter(|_| !known) else {
            report.skipped.push(format!("{table} no longer exists in the new version"));
            return Ok([0; 3]);
        };
        db.connection.execute_batch(&sql)?;
        return Ok([db.exec(&format!("INSERT INTO main.{name} SELECT * FROM changed.{name}"), &[])?, 0, 0]);
    }
    let key: Vec<String> = ours.iter().filter(|c| c.key).map(|c| q(&c.name)).collect();
    let same_key = key.iter().all(|k| theirs.iter().any(|c| c.key && q(&c.name) == *k)) && theirs.iter().filter(|c| c.key).count() == key.len();
    if !same_key {
        report.skipped.push(format!("{table}: the new version identifies rows in another way"));
        return Ok([0; 3]);
    }
    let shared: Vec<String> = ours.iter().filter(|c| theirs.iter().any(|t| t.name == c.name)).map(|c| q(&c.name)).collect();
    let list = shared.join(",");
    if key.is_empty() {
        // Rows without a key can only be compared as a whole.
        let except = if three_way { format!(" EXCEPT SELECT {list} FROM original.{name}") } else { String::new() };
        let sql = format!("INSERT INTO main.{name} ({list}) SELECT * FROM (SELECT {list} FROM changed.{name}{except} EXCEPT SELECT {list} FROM main.{name})");
        return Ok([db.exec(&sql, &[])?, 0, 0]);
    }
    let on = |a: &str, b: &str| key.iter().map(|k| format!("{a}.{k} IS {b}.{k}")).collect::<Vec<_>>().join(" AND ");
    let missing = |schema: &str, row: &str| format!("NOT EXISTS (SELECT 1 FROM {schema}.{name} x WHERE {})", on("x", row));
    let there = |schema: &str, row: &str| format!("EXISTS (SELECT 1 FROM {schema}.{name} x WHERE {})", on("x", row));
    let before = db.columns_in("original", table).unwrap_or_default();
    let in_original = |column: &str| before.iter().any(|c| q(&c.name) == column);
    let known = three_way && !before.is_empty() && key.iter().all(|k| in_original(k));

    let only_new = if known { format!(" AND {}", missing("original", "m")) } else { String::new() };
    let from = shared.iter().map(|c| format!("m.{c}")).collect::<Vec<_>>().join(",");
    let added = db.exec(&format!("INSERT INTO main.{name} ({list}) SELECT {from} FROM changed.{name} m WHERE {}{only_new}", missing("main", "m")), &[])?;
    if !known {
        return Ok([added, 0, 0]);
    }
    let mut changed = std::collections::BTreeSet::new();
    // Where the old version does not have a column, a difference can come from the update as well.
    let own = |c: &String| in_original(c) || ADDED.iter().any(|a| q(a) == *c);
    for column in shared.iter().filter(|c| !key.contains(c) && own(c)) {
        let keys = key.iter().map(|k| format!("m.{k}")).collect::<Vec<_>>().join(",");
        // A column that only the mod has starts with the value new rows get here.
        let old = if in_original(column) { format!("o.{column}") } else { format!("n.{column}") };
        let sql = format!(
            "SELECT m.{column}, n.{column}, {old}, {keys} FROM changed.{name} m JOIN original.{name} o ON {} JOIN main.{name} n ON {}
             WHERE m.{column} IS NOT {old} AND m.{column} IS NOT n.{column}",
            on("o", "m"),
            on("n", "m")
        );
        let mut statement = db.connection.prepare(&sql)?;
        let read = |r: &rusqlite::Row| (0..3 + key.len()).map(|i| r.get::<_, Value>(i)).collect::<rusqlite::Result<Vec<_>>>();
        let rows: Vec<Vec<Value>> = statement.query_map([], read)?.collect::<rusqlite::Result<_>>()?;
        let place = key.iter().map(|k| format!("{k} IS ?")).collect::<Vec<_>>().join(" AND ");
        let update = format!("UPDATE main.{name} SET {column}=? WHERE {place}");
        for row in rows {
            let id: Vec<String> = row[3..].iter().map(crate::show).collect();
            if row[1] != row[2] {
                let values = [&row[2], &row[1], &row[0]].map(crate::show);
                report.conflicts.push(format!("{table} {} {}: {} became {} in the update, the mod has {}", id.join("/"), column.trim_matches('"'), values[0], values[1], values[2]));
            }
            let values: Vec<&dyn ToSql> = std::iter::once(&row[0]).chain(&row[3..]).map(|v| v as &dyn ToSql).collect();
            db.exec(&update, &values)?;
            changed.insert(id);
        }
    }
    let removed = db.exec(&format!("DELETE FROM main.{name} AS n WHERE {} AND {}", there("original", "n"), missing("changed", "n")), &[])?;
    Ok([added, changed.len(), removed])
}
