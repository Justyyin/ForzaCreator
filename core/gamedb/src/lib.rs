//! The car database of Forza games (gamedbRC.slt): browsing, changing cars and merging mods into a new version.
//! The car functions and the merge follow the Forza Mod Tool by JXRDN and Draff, with permission of the author.
//! Encrypted databases have to be decrypted first; this module does not contain a decryption.

pub mod browse;
pub mod cars;
pub mod extras;
pub mod fh2;
pub mod garage;
pub mod handling;
pub mod kits;
pub mod merge;
pub mod names;
pub mod share;
pub mod upgrades;

use fallible_iterator::FallibleIterator;
pub use rusqlite::types::Value;
use rusqlite::{Connection, ToSql, backup::Backup};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);
pub type Result<T> = std::result::Result<T, Error>;

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Self(e.to_string())
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self(e.to_string())
    }
}
pub(crate) fn err<T>(text: impl Into<String>) -> Result<T> {
    Err(Error(text.into()))
}

/// A name inside a statement
pub(crate) fn q(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Refuses anything but plain SQLite, with a hint for encrypted files.
pub fn check_file(path: &Path) -> Result<()> {
    use std::io::Read;
    let mut head = Vec::new();
    std::fs::File::open(path)?.take(16).read_to_end(&mut head)?;
    if head == b"SQLite format 3\0" {
        return Ok(());
    }
    err(format!(
        "{} is not a plain SQLite database. The databases of FH5, FH6 and Forza Motorsport are encrypted; decrypt a copy \
         with the original Forza Mod Tool on Windows first and open the .sqlite file here. FH2 databases open directly.",
        path.file_name().unwrap_or_default().to_string_lossy()
    ))
}

/// A database opened as a private copy. The original is never changed.
pub struct Database {
    pub(crate) connection: Connection,
    pub source: PathBuf,
    copy: PathBuf,
    /// Something differs from the last export
    pub changed: bool,
    pub(crate) has_reference: bool,
    /// The opened file is attached as `loaded`
    pub(crate) has_baseline: bool,
    /// State to go back to
    pub(crate) kept: Option<Vec<u8>>,
}

impl Drop for Database {
    fn drop(&mut self) {
        // Windows does not delete a file that is still open.
        if let Ok(nothing) = Connection::open_in_memory() {
            self.connection = nothing;
        }
        let _ = std::fs::remove_file(&self.copy);
        let _ = std::fs::remove_file(self.copy.with_extension("sqlite-journal"));
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub name: String,
    pub kind: String,
    pub key: bool,
}

pub struct Page {
    pub columns: Vec<Column>,
    /// Row number and values
    pub rows: Vec<(i64, Vec<Value>)>,
    pub total: i64,
    pub editable: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Request {
    pub table: String,
    pub search: String,
    /// Column and text; numbers can start with >, <, >=, <=, = or <>
    pub filters: Vec<(String, String)>,
    pub sort: Option<(String, bool)>,
    pub page: i64,
}

pub const PAGE_SIZE: i64 = 200;

pub fn show(value: &Value) -> String {
    match value {
        Value::Null => "NULL".into(),
        Value::Integer(v) => v.to_string(),
        Value::Real(v) => v.to_string(),
        Value::Text(v) => v.clone(),
        Value::Blob(v) => {
            let hex: String = v.iter().take(32).map(|b| format!("{b:02X}")).collect();
            format!("BLOB ({} bytes) {hex}{}", v.len(), if v.len() > 32 { "..." } else { "" })
        }
    }
}

/// Reads an entry in the form its column expects. "NULL" empties the cell.
pub fn parse_value(text: &str, kind: &str) -> Result<Value> {
    let kind = kind.to_uppercase();
    let plain = text.trim();
    if plain == "NULL" {
        return Ok(Value::Null);
    }
    let bad = |what: &str| Error(format!("\"{text}\" is not {what}"));
    if kind.contains("INT") {
        plain.parse().map(Value::Integer).map_err(|_| bad("a whole number"))
    } else if ["REAL", "FLOA", "DOUB"].iter().any(|k| kind.contains(k)) {
        let number: f64 = plain.replace(',', ".").parse().map_err(|_| bad("a number"))?;
        if number.is_finite() { Ok(Value::Real(number)) } else { Err(bad("a number")) }
    } else if kind.contains("BLOB") {
        let digits: Vec<u8> = plain.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
        let pairs = digits.as_chunks::<2>();
        let byte = |p: &[u8; 2]| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok();
        let bytes: Option<Vec<u8>> = pairs.0.iter().map(byte).collect();
        bytes.filter(|_| pairs.1.is_empty()).map(Value::Blob).ok_or_else(|| bad("hexadecimal data"))
    } else {
        Ok(Value::Text(text.into()))
    }
}

/// The type a new text for a cell is read as. Binary data stays binary, and columns without a type keep that of the value.
pub fn kind_of<'a>(value: &Value, column: &'a str) -> &'a str {
    match value {
        Value::Blob(_) => "BLOB",
        Value::Integer(_) if column.is_empty() => "INTEGER",
        Value::Real(_) if column.is_empty() => "REAL",
        _ => column,
    }
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        check_file(path)?;
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let copy = std::env::temp_dir().join(format!("torqsmith-db-{}-{number}.sqlite", std::process::id()));
        std::fs::copy(path, &copy)?;
        let mut permissions = std::fs::metadata(&copy)?.permissions();
        // The file of the game may be read-only; the copy must not be.
        #[cfg(unix)]
        std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o600);
        #[cfg(not(unix))]
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        std::fs::set_permissions(&copy, permissions)?;
        let connection = Connection::open(&copy)?;
        // The game's files are not always consistent in this respect.
        connection.execute_batch("PRAGMA foreign_keys=OFF; PRAGMA journal_mode=MEMORY; PRAGMA synchronous=OFF;")?;
        let database = Self { connection, source: path.to_owned(), copy, changed: false, has_reference: false, has_baseline: false, kept: None };
        database.tables()?;
        Ok(database)
    }

    /// Adds an untouched database of the same game to compare with and to restore from.
    pub fn set_reference(&mut self, path: &Path) -> Result<()> {
        check_file(path)?;
        if self.has_reference {
            self.release("stockref")?;
            self.has_reference = false;
        }
        self.connection.execute("ATTACH ? AS stockref", [path.to_string_lossy()])?;
        let cars = self.connection.query_row("SELECT COUNT(*) FROM stockref.Data_Car", [], |r| r.get::<_, i64>(0));
        if cars.is_err() {
            self.connection.execute_batch("DETACH stockref")?;
            return err("The reference has no cars");
        }
        self.has_reference = true;
        Ok(())
    }

    pub fn has_reference(&self) -> bool {
        self.has_reference
    }

    /// Tables and views with their number of rows
    pub fn tables(&self) -> Result<Vec<(String, i64)>> {
        let mut statement = self.connection.prepare(
            "SELECT name FROM main.sqlite_master WHERE type IN ('table','view') AND name NOT LIKE 'sqlite_%' ORDER BY name COLLATE NOCASE",
        )?;
        let names: Vec<String> = statement.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let count = |name: String| {
            let rows = self.connection.query_row(&format!("SELECT COUNT(*) FROM main.{}", q(&name)), [], |r| r.get(0)).unwrap_or(0);
            (name, rows)
        };
        Ok(names.into_iter().map(count).collect())
    }

    pub(crate) fn columns_in(&self, schema: &str, table: &str) -> Result<Vec<Column>> {
        let mut statement = self.connection.prepare(&format!("PRAGMA {schema}.table_info({})", q(table)))?;
        let read = |r: &rusqlite::Row| Ok(Column { name: r.get(1)?, kind: r.get(2)?, key: r.get::<_, i64>(5)? > 0 });
        Ok(statement.query_map([], read)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn columns(&self, table: &str) -> Result<Vec<Column>> {
        self.columns_in("main", table)
    }

    pub fn has(&self, table: &str, column: &str) -> bool {
        self.columns(table).is_ok_and(|c| c.iter().any(|c| c.name.eq_ignore_ascii_case(column)))
    }

    pub fn page(&self, request: &Request) -> Result<Page> {
        let columns = self.columns(&request.table)?;
        if columns.is_empty() {
            return err(format!("{} has no columns", request.table));
        }
        let like = |text: &str| format!("%{}%", text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let mut conditions = Vec::new();
        let mut values: Vec<Value> = Vec::new();
        if !request.search.is_empty() {
            let each = columns.iter().map(|c| format!("CAST({} AS TEXT) LIKE ? ESCAPE '\\'", q(&c.name)));
            conditions.push(format!("({})", each.collect::<Vec<_>>().join(" OR ")));
            values.extend(columns.iter().map(|_| Value::Text(like(&request.search))));
        }
        for (column, text) in request.filters.iter().filter(|f| !f.1.trim().is_empty()) {
            let Some(column) = columns.iter().find(|c| c.name == *column) else { return err(format!("Unknown column {column}")) };
            let (name, text) = (q(&column.name), text.trim());
            if text.eq_ignore_ascii_case("null") || text.eq_ignore_ascii_case("not null") {
                conditions.push(format!("{name} IS {}", text.to_uppercase()));
                continue;
            }
            match [">=", "<=", "<>", "=", ">", "<"].into_iter().find(|o| text.starts_with(o)) {
                Some(operator) => {
                    let value = text[operator.len()..].trim();
                    conditions.push(format!("{name} {operator} ?"));
                    values.push(value.replace(',', ".").parse().map_or_else(|_| Value::Text(value.into()), Value::Real));
                }
                None => {
                    conditions.push(format!("CAST({name} AS TEXT) LIKE ? ESCAPE '\\'"));
                    values.push(Value::Text(like(text)));
                }
            }
        }
        let filter = if conditions.is_empty() { String::new() } else { format!(" WHERE {}", conditions.join(" AND ")) };
        let table = format!("main.{}", q(&request.table));
        let parameters: Vec<&dyn ToSql> = values.iter().map(|v| v as &dyn ToSql).collect();
        let total = self.connection.query_row(&format!("SELECT COUNT(*) FROM {table}{filter}"), &parameters[..], |r| r.get(0))?;
        let editable = self.connection.prepare(&format!("SELECT rowid FROM {table} LIMIT 0")).is_ok()
            && self.connection.query_row("SELECT type FROM main.sqlite_master WHERE name=?", [&request.table], |r| r.get::<_, String>(0))? == "table";
        let order = match &request.sort {
            Some((column, down)) if columns.iter().any(|c| c.name == *column) => {
                format!(" ORDER BY {}{}", q(column), if *down { " DESC" } else { "" })
            }
            _ if editable => " ORDER BY rowid".into(),
            _ => String::new(),
        };
        let row = if editable { "rowid" } else { "0" };
        let list = columns.iter().map(|c| q(&c.name)).collect::<Vec<_>>().join(",");
        let offset = request.page.max(0) * PAGE_SIZE;
        let sql = format!("SELECT {row},{list} FROM {table}{filter}{order} LIMIT {PAGE_SIZE} OFFSET {offset}");
        let mut statement = self.connection.prepare(&sql)?;
        let read = |r: &rusqlite::Row| Ok((r.get(0)?, (0..columns.len()).map(|i| r.get(i + 1)).collect::<rusqlite::Result<_>>()?));
        let rows = statement.query_map(&parameters[..], read)?.collect::<rusqlite::Result<_>>()?;
        Ok(Page { columns, rows, total, editable })
    }

    /// Runs changes completely or not at all.
    pub fn atomic<T>(&mut self, work: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        self.connection.execute_batch("SAVEPOINT change")?;
        match work(self) {
            Ok(value) => {
                self.connection.execute_batch("RELEASE change")?;
                self.changed = true;
                Ok(value)
            }
            Err(e) => {
                self.connection.execute_batch("ROLLBACK TO change; RELEASE change")?;
                Err(e)
            }
        }
    }

    pub fn set_cell(&mut self, table: &str, row: i64, column: &str, value: &Value) -> Result<()> {
        self.atomic(|db| {
            let sql = format!("UPDATE main.{} SET {}=? WHERE rowid=?", q(table), q(column));
            match db.connection.execute(&sql, (value, row))? {
                1 => Ok(()),
                _ => err("The row no longer exists"),
            }
        })
    }

    pub fn delete_row(&mut self, table: &str, row: i64) -> Result<()> {
        self.atomic(|db| Ok(db.connection.execute(&format!("DELETE FROM main.{} WHERE rowid=?", q(table)), [row]).map(|_| ())?))
    }

    /// A copy of a row with the next free number, or an empty row.
    pub fn add_row(&mut self, table: &str, copy: Option<i64>) -> Result<i64> {
        let columns = self.columns(table)?;
        let key: Vec<&Column> = columns.iter().filter(|c| c.key).collect();
        let number = key.len() == 1 && key[0].kind.eq_ignore_ascii_case("INTEGER");
        self.atomic(|db| {
            match copy {
                None => db.connection.execute(&format!("INSERT INTO main.{} DEFAULT VALUES", q(table)), [])?,
                Some(row) => {
                    let list: Vec<String> = columns.iter().filter(|c| !(number && c.key)).map(|c| q(&c.name)).collect();
                    let list = list.join(",");
                    db.connection.execute(&format!("INSERT INTO main.{0} ({list}) SELECT {list} FROM main.{0} WHERE rowid=?", q(table)), [row])?
                }
            };
            Ok(db.connection.last_insert_rowid())
        })
    }

    /// Runs statements of the user. The last result comes back with at most 1000 rows.
    pub fn run(&mut self, sql: &str) -> Result<(Vec<String>, Vec<Vec<String>>, u64)> {
        self.run_limited(sql, Duration::from_secs(15))
    }
    /// Runs a long script, for example a dump of a database.
    pub(crate) fn run_script(&mut self, sql: &str) -> Result<u64> {
        let head = sql.to_lowercase();
        if head.lines().any(|l| ["attach", "detach", "vacuum", "savepoint", "rollback"].iter().any(|w| l.trim_start().starts_with(w))) {
            return err("The script opens other files or has its own transactions");
        }
        self.run_checked(sql, Duration::from_secs(120)).map(|r| r.2)
    }
    fn run_limited(&mut self, sql: &str, longest: Duration) -> Result<(Vec<String>, Vec<Vec<String>>, u64)> {
        let lower = sql.to_lowercase();
        let words = || lower.split(|c: char| !c.is_alphanumeric() && c != '_');
        if let Some(word) = words().find(|w| ["attach", "detach", "begin", "commit", "rollback", "savepoint", "release", "vacuum", "load_extension"].contains(w)) {
            return err(format!("{} is not allowed here: every run is one step that can fail as a whole.", word.to_uppercase()));
        }
        self.run_checked(sql, longest)
    }
    fn run_checked(&mut self, sql: &str, longest: Duration) -> Result<(Vec<String>, Vec<Vec<String>>, u64)> {
        let start = Instant::now();
        self.connection.progress_handler(1000, Some(move || start.elapsed() > longest))?;
        let before = self.connection.total_changes();
        let was = self.changed;
        let result = self.atomic(|db| {
            let (mut names, mut rows) = (Vec::new(), Vec::new());
            let mut batch = rusqlite::Batch::new(&db.connection, sql);
            while let Some(mut statement) = batch.next()? {
                let own: Vec<String> = statement.column_names().map(str::to_owned).collect();
                let count = own.len();
                let mut found = statement.query([])?;
                let mut list = Vec::new();
                while let Some(row) = found.next()? {
                    if list.len() < 1000 {
                        let text = |i| row.get::<_, Value>(i).map(|v| show(&v));
                        list.push((0..count).map(text).collect::<rusqlite::Result<Vec<_>>>()?);
                    }
                }
                if count > 0 {
                    (names, rows) = (own, list);
                }
            }
            Ok((names, rows))
        });
        self.connection.progress_handler(0, None::<fn() -> bool>)?;
        let changes = self.connection.total_changes() - before;
        self.changed = was || changes > 0;
        let (names, rows) = result?;
        Ok((names, rows, changes))
    }

    /// Writes the working copy to a new file.
    pub fn export(&mut self, output: &Path) -> Result<()> {
        if same_file(output, &self.source) {
            return err("Choose a new name. The opened file is never overwritten.");
        }
        let partial = output.with_extension("partial");
        let _ = std::fs::remove_file(&partial);
        let done = (|| {
            let mut target = Connection::open(&partial)?;
            Backup::new(&self.connection, &mut target)?.run_to_completion(4096, Duration::ZERO, None)?;
            let state: String = target.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
            if state != "ok" {
                return err(format!("The export is damaged: {state}"));
            }
            target.close().map_err(|e| Error(e.1.to_string()))?;
            Ok(std::fs::rename(&partial, output)?)
        })();
        match done {
            Ok(()) => self.changed = false,
            Err(_) => drop(std::fs::remove_file(&partial)),
        }
        done
    }

    pub fn export_csv(&self, table: &str, output: &Path) -> Result<usize> {
        use std::io::Write;
        let quote = |t: &str| format!("\"{}\"", t.replace('"', "\"\""));
        let mut file = std::io::BufWriter::new(std::fs::File::create(output)?);
        let mut statement = self.connection.prepare(&format!("SELECT * FROM main.{}", q(table)))?;
        let names: Vec<String> = statement.column_names().map(quote).collect();
        writeln!(file, "{}", names.join(","))?;
        let mut rows = statement.query([])?;
        let mut count = 0;
        while let Some(row) = rows.next()? {
            let text = |i| row.get::<_, Value>(i).map(|v| if v == Value::Null { String::new() } else { quote(&show(&v)) });
            let line: Vec<String> = (0..names.len()).map(text).collect::<rusqlite::Result<_>>()?;
            writeln!(file, "{}", line.join(","))?;
            count += 1;
        }
        file.flush()?;
        Ok(count)
    }

    // ------------------------------------------------------------ helpers

    pub(crate) fn exec(&self, sql: &str, values: &[&dyn ToSql]) -> Result<usize> {
        Ok(self.connection.prepare_cached(sql)?.execute(values)?)
    }
    /// First value of the first row
    pub(crate) fn one<T: rusqlite::types::FromSql>(&self, sql: &str, values: &[&dyn ToSql]) -> Result<Option<T>> {
        let mut statement = self.connection.prepare_cached(sql)?;
        let mut rows = statement.query(values)?;
        Ok(match rows.next()? {
            Some(row) => row.get::<_, Option<T>>(0)?,
            None => None,
        })
    }
    pub(crate) fn list<T: rusqlite::types::FromSql>(&self, sql: &str, values: &[&dyn ToSql]) -> Result<Vec<T>> {
        let mut statement = self.connection.prepare_cached(sql)?;
        Ok(statement.query_map(values, |r| r.get(0))?.collect::<rusqlite::Result<_>>()?)
    }
    /// A whole row with its column names
    pub(crate) fn row(&self, sql: &str, values: &[&dyn ToSql]) -> Result<Option<Vec<(String, Value)>>> {
        let mut statement = self.connection.prepare_cached(sql)?;
        let names: Vec<String> = statement.column_names().map(str::to_owned).collect();
        let mut rows = statement.query(values)?;
        let Some(row) = rows.next()? else { return Ok(None) };
        Ok(Some(names.into_iter().enumerate().map(|(i, n)| Ok((n, row.get(i)?))).collect::<rusqlite::Result<_>>()?))
    }
    /// Inserts the columns that this game's table has.
    pub(crate) fn insert(&self, table: &str, values: &[(&str, &dyn ToSql)]) -> Result<()> {
        let known = self.columns(table)?;
        let used: Vec<_> = values.iter().filter(|v| known.iter().any(|k| k.name.eq_ignore_ascii_case(v.0))).collect();
        let names: Vec<String> = used.iter().map(|v| q(v.0)).collect();
        let sql = format!("INSERT INTO main.{} ({}) VALUES ({})", q(table), names.join(","), vec!["?"; used.len()].join(","));
        let values: Vec<&dyn ToSql> = used.iter().map(|v| v.1).collect();
        self.exec(&sql, &values).map(|_| ())
    }
}

pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

#[cfg(test)]
mod working_copy {
    #[test]
    fn nothing_stays_behind() {
        let database = super::Database::empty().unwrap();
        let copy = database.copy.clone();
        assert!(copy.is_file());
        drop(database);
        assert!(!copy.exists());
    }
}
