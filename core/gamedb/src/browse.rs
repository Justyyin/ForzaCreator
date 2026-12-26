//! More for the DB Browser: structure, CSV and SQL files, and steps back. The rules follow the Forza Mod Tool by JXRDN and Draff.

use crate::{Column, Database, Error, Result, err, parse_value, q};
use rusqlite::{Connection, ToSql, types::Value};
use std::{io::Write, path::Path};

const LARGEST: u64 = 64 * 1024 * 1024;

/// A table, view, index or trigger with the statement that made it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    pub kind: String,
    pub name: String,
    pub table: String,
    pub sql: String,
}

fn literal(value: &Value) -> String {
    let hex = |b: &[u8]| b.iter().map(|b| format!("{b:02X}")).collect::<String>();
    match value {
        Value::Null => "NULL".into(),
        Value::Integer(v) => v.to_string(),
        Value::Real(v) if v.is_infinite() => if *v > 0.0 { "9e999" } else { "-9e999" }.into(),
        Value::Real(v) => format!("{v:?}"),
        Value::Text(v) if v.contains('\0') => format!("CAST(X'{}' AS TEXT)", hex(v.as_bytes())),
        Value::Text(v) => format!("'{}'", v.replace('\'', "''")),
        Value::Blob(v) => format!("X'{}'", hex(v)),
    }
}

/// Fields with whether they were in quotes: an empty field without quotes is NULL
fn read_csv(text: &str) -> Result<Vec<Vec<(String, bool)>>> {
    let mut rows = Vec::new();
    let mut fields: Vec<(String, bool)> = Vec::new();
    let (mut value, mut quoted, mut open) = (String::new(), false, false);
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if open && chars.peek() == Some(&'"') => value.push(chars.next().unwrap_or('"')),
            '"' if open => open = false,
            _ if open => value.push(c),
            '"' if value.is_empty() && !quoted => (quoted, open) = (true, true),
            '"' => return err("A quote is at a wrong place in the CSV file"),
            ',' => fields.push((std::mem::take(&mut value), std::mem::take(&mut quoted))),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\r' | '\n' => {
                fields.push((std::mem::take(&mut value), std::mem::take(&mut quoted)));
                rows.push(std::mem::take(&mut fields));
            }
            _ if quoted => return err("Text follows a closed quote in the CSV file"),
            _ => value.push(c),
        }
    }
    if open {
        return err("A quote is not closed in the CSV file");
    }
    if !value.is_empty() || quoted || !fields.is_empty() {
        fields.push((value, quoted));
        rows.push(fields);
    }
    Ok(rows)
}

fn small_text(path: &Path) -> Result<String> {
    if std::fs::metadata(path)?.len() > LARGEST {
        return err("The file is larger than 64 MB");
    }
    String::from_utf8(std::fs::read(path)?).map_err(|_| Error("The file is not UTF-8 text".into()))
}

impl Database {
    /// An empty database, to start from a script or with new tables
    pub fn empty() -> Result<Self> {
        let path = std::env::temp_dir().join(format!("forzacreator-new-{}.sqlite", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Connection::open(&path)?.execute_batch("PRAGMA user_version=1; PRAGMA user_version=0;")?;
        let mut database = Self::open(&path)?;
        database.source = "new.sqlite".into();
        std::fs::remove_file(&path)?;
        Ok(database)
    }

    pub fn objects(&self) -> Result<Vec<Object>> {
        let sql = "SELECT type, name, tbl_name, COALESCE(sql,'') FROM main.sqlite_master WHERE name NOT LIKE 'sqlite_%'
                   ORDER BY CASE type WHEN 'table' THEN 0 WHEN 'view' THEN 1 WHEN 'index' THEN 2 ELSE 3 END, name COLLATE NOCASE";
        let mut statement = self.connection.prepare(sql)?;
        let read = |r: &rusqlite::Row| Ok(Object { kind: r.get(0)?, name: r.get(1)?, table: r.get(2)?, sql: r.get(3)? });
        Ok(statement.query_map([], read)?.collect::<rusqlite::Result<_>>()?)
    }

    /// `user_version` and `application_id`
    pub fn numbers(&self) -> Result<[i64; 2]> {
        let read = |name: &str| self.connection.query_row(&format!("PRAGMA main.{name}"), [], |r| r.get(0));
        Ok([read("user_version")?, read("application_id")?])
    }

    /// Adds the rows of a CSV file. The first line names the columns. A mistake adds nothing.
    pub fn import_csv(&mut self, table: &str, path: &Path) -> Result<usize> {
        let rows = read_csv(&small_text(path)?)?;
        let Some((head, rows)) = rows.split_first() else { return err("The CSV file is empty") };
        let known = self.columns(table)?;
        let find = |name: &str| known.iter().find(|c| c.name.eq_ignore_ascii_case(name)).ok_or_else(|| Error(format!("{table} has no column \"{name}\"")));
        let columns: Vec<&Column> = head.iter().map(|h| find(h.0.trim())).collect::<Result<_>>()?;
        if (1..columns.len()).any(|i| columns[..i].contains(&columns[i])) {
            return err("A column is in the CSV file twice");
        }
        let names: Vec<String> = columns.iter().map(|c| q(&c.name)).collect();
        let sql = format!("INSERT INTO main.{} ({}) VALUES ({})", q(table), names.join(","), vec!["?"; names.len()].join(","));
        self.atomic(|db| {
            for (i, row) in rows.iter().enumerate() {
                let line = |e: Error| Error(format!("Line {}: {e}", i + 2));
                if row.len() != columns.len() {
                    return Err(line(Error(format!("{} fields instead of {}", row.len(), columns.len()))));
                }
                let value = |((text, quoted), column): (&(String, bool), &&Column)| match text.as_str() {
                    "" if !quoted => Ok(Value::Null),
                    "NULL" if *quoted => Ok(Value::Text(text.clone())),
                    _ => parse_value(text, &column.kind),
                };
                let values: Vec<Value> = row.iter().zip(&columns).map(value).collect::<Result<_>>().map_err(line)?;
                let values: Vec<&dyn ToSql> = values.iter().map(|v| v as &dyn ToSql).collect();
                db.exec(&sql, &values).map_err(line)?;
            }
            Ok(rows.len())
        })
    }

    /// Writes everything as SQL statements.
    pub fn export_sql(&self, output: &Path) -> Result<usize> {
        let objects = self.objects()?;
        if objects.iter().any(|o| o.sql.to_uppercase().contains("CREATE VIRTUAL")) {
            return err("Virtual tables cannot be written as SQL. Use Export instead");
        }
        let mut file = std::io::BufWriter::new(std::fs::File::create(output)?);
        let tables: Vec<&Object> = objects.iter().filter(|o| o.kind == "table").collect();
        for table in &tables {
            writeln!(file, "{};", table.sql.trim_end_matches(';'))?;
        }
        let mut count = 0;
        for table in &tables {
            let names: Vec<String> = self.columns(&table.name)?.iter().map(|c| q(&c.name)).collect();
            let (name, names) = (q(&table.name), names.join(","));
            let mut statement = self.connection.prepare(&format!("SELECT {names} FROM main.{name}"))?;
            let width = statement.column_count();
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                let values = (0..width).map(|i| Ok(literal(&row.get::<_, Value>(i)?))).collect::<rusqlite::Result<Vec<_>>>()?;
                writeln!(file, "INSERT INTO {name} ({names}) VALUES ({});", values.join(","))?;
                count += 1;
            }
        }
        for object in objects.iter().filter(|o| o.kind != "table" && !o.sql.is_empty()) {
            writeln!(file, "{};", object.sql.trim_end_matches(';'))?;
        }
        let [version, application] = self.numbers()?;
        writeln!(file, "PRAGMA user_version={version};\nPRAGMA application_id={application};")?;
        file.flush()?;
        Ok(count)
    }

    /// Runs a file with SQL statements as one step. The transaction around a dump of another program is left out.
    pub fn import_sql(&mut self, path: &Path) -> Result<u64> {
        let text = small_text(path)?;
        let outer = |line: &str| {
            let line = line.trim().trim_end_matches(';').trim().to_uppercase();
            ["BEGIN", "BEGIN TRANSACTION", "BEGIN IMMEDIATE", "COMMIT", "COMMIT TRANSACTION", "END TRANSACTION"].contains(&line.as_str()) || line.starts_with("PRAGMA FOREIGN_KEYS")
        };
        let text: String = text.split_inclusive('\n').filter(|l| !outer(l)).collect();
        self.run_script(&text)
    }

    /// Keeps the present state, so that later changes can be taken back at once.
    pub fn keep(&mut self) -> Result<()> {
        let changed = self.changed;
        self.kept = Some(self.to_bytes()?);
        self.changed = changed;
        Ok(())
    }
    pub fn has_kept(&self) -> bool {
        self.kept.is_some()
    }
    /// Goes back to the state that was kept.
    pub fn go_back(&mut self) -> Result<()> {
        let Some(bytes) = &self.kept else { return err("No state was kept") };
        let path = std::env::temp_dir().join(format!("forzacreator-kept-{}.sqlite", std::process::id()));
        std::fs::write(&path, bytes)?;
        let result = (|| {
            let source = Connection::open(&path)?;
            self.connection.flush_prepared_statement_cache();
            Ok(rusqlite::backup::Backup::new(&source, &mut self.connection)?.run_to_completion(4096, std::time::Duration::ZERO, None)?)
        })();
        let _ = std::fs::remove_file(&path);
        self.changed = true;
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_is_read_as_it_is_written() {
        let plain = |s: &str| (s.to_owned(), false);
        let quoted = |s: &str| (s.to_owned(), true);
        assert_eq!(read_csv("a,\"b\"\r\n1,\"x \"\"y\"\",\nz\"\n,\"\"").unwrap(), vec![vec![plain("a"), quoted("b")], vec![plain("1"), quoted("x \"y\",\nz")], vec![plain(""), quoted("")]]);
        assert!(["\"a", "\"a\"b", "a\"b\""].iter().all(|t| read_csv(t).is_err()));
    }
}
