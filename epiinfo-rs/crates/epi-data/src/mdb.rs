//! Read Microsoft Access (.mdb) files, the format of Epi Info 7 projects.
//!
//! The file is converted once into a temporary SQLite database, and the
//! SQLite readers (including the Epi Info form reader) do the rest; the
//! temporary file is removed when the [`MdbProject`] is dropped.
//!
//! The conversion uses jetdb, a pure-Rust Access reader, so it works on
//! Windows, macOS and Linux with nothing installed. mdbtools (`mdb-schema`,
//! `mdb-export`; Linux) is kept as the reference the tests compare it with.

use crate::sqlite;
use crate::{DataError, Dataset};
use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

/// An Access file converted to SQLite for reading.
pub struct MdbProject {
    sqlite_path: PathBuf,
}

/// Whether mdbtools is installed.
pub fn mdbtools_available() -> bool {
    Command::new("mdb-ver").arg("--version").output().is_ok_and(|o| o.status.success())
}

fn run(cmd: &str, args: &[&std::ffi::OsStr]) -> Result<String, DataError> {
    let out = Command::new(cmd).args(args).output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            DataError::Format(format!(
                "{cmd} not found: reading Access (.mdb) files needs mdbtools (sudo apt install mdbtools)"
            ))
        } else {
            DataError::Io(e)
        }
    })?;
    if !out.status.success() {
        return Err(DataError::Format(format!(
            "{cmd} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn jet_err(e: impl std::fmt::Display) -> DataError {
    DataError::Format(format!("could not read the Access file: {e}"))
}

/// Access date-time (days since 1899-12-30) as "YYYY-MM-DD HH:MM:SS".
fn access_time(days: f64) -> String {
    let secs = ((days - 25_569.0) * 86_400.0).round() as i64;
    let d = crate::DateTime { seconds: secs }.date();
    let t = secs.rem_euclid(86_400);
    format!("{d} {:02}:{:02}:{:02}", t / 3600, t % 3600 / 60, t % 60)
}

/// Every user table of the Access file into `conn`, with the column types
/// mdbtools gives (INTEGER, REAL, TEXT, BLOB).
fn jet_to_sqlite(path: &Path, conn: &Connection) -> Result<(), DataError> {
    use jetdb::format::ColumnType as C;
    use jetdb::Value as V;
    let mut r = jetdb::PageReader::open(path).map_err(jet_err)?;
    let catalog = jetdb::read_catalog(&mut r).map_err(jet_err)?;
    let names = jetdb::table_names(&mut r).map_err(jet_err)?;
    let q = |n: &str| format!("\"{}\"", n.replace('"', "\"\""));
    for name in names {
        let Some(entry) = catalog.iter().find(|e| e.name == name) else { continue };
        let def = jetdb::read_table_def(&mut r, &name, entry.table_page).map_err(jet_err)?;
        let cols: Vec<String> = def
            .columns
            .iter()
            .map(|c| {
                let ty = match c.col_type {
                    C::Boolean | C::Byte | C::Int | C::Long | C::BigInt => "INTEGER",
                    C::Float | C::Double | C::Money | C::Numeric => "REAL",
                    C::Binary | C::Ole => "BLOB",
                    _ => "TEXT",
                };
                format!("{} {ty}", q(&c.name))
            })
            .collect();
        conn.execute_batch(&format!("CREATE TABLE {} ({});", q(&name), cols.join(", ")))
            .map_err(|e| DataError::Sql(format!("table {name}: {e}")))?;
        let rows = jetdb::read_table_rows(&mut r, &def).map_err(jet_err)?;
        let marks: Vec<String> = (1..=def.columns.len()).map(|k| format!("?{k}")).collect();
        let tx = conn.unchecked_transaction().map_err(|e| DataError::Sql(e.to_string()))?;
        {
            let mut st = tx
                .prepare(&format!("INSERT INTO {} VALUES ({})", q(&name), marks.join(", ")))
                .map_err(|e| DataError::Sql(e.to_string()))?;
            for row in rows.rows {
                use rusqlite::types::Value as S;
                let vals: Vec<S> = row
                    .into_iter()
                    .map(|v| match v {
                        V::Null => S::Null,
                        V::Bool(b) => S::Integer(b as i64),
                        V::Byte(x) => S::Integer(x as i64),
                        V::Int(x) => S::Integer(x as i64),
                        V::Long(x) => S::Integer(x as i64),
                        V::BigInt(x) => S::Integer(x),
                        V::Float(x) => S::Real(x as f64),
                        V::Double(x) => S::Real(x),
                        V::Money(t) | V::Numeric(t) => {
                            t.trim().parse::<f64>().map(S::Real).unwrap_or(S::Text(t))
                        }
                        // empty text is no value, as mdbtools gives it
                        V::Text(t) if t.is_empty() => S::Null,
                        V::Text(t) => S::Text(t),
                        V::Binary(b) => S::Blob(b),
                        V::Timestamp(d) => S::Text(access_time(d)),
                        V::Guid(g) => S::Text(g),
                        V::DateTimeExtended(t) => S::Text(t),
                    })
                    .collect();
                st.execute(rusqlite::params_from_iter(vals))
                    .map_err(|e| DataError::Sql(format!("table {name}: {e}")))?;
            }
        }
        tx.commit().map_err(|e| DataError::Sql(e.to_string()))?;
    }
    Ok(())
}

impl MdbProject {
    /// The SQLite copy of the Access file (all tables, same layout).
    pub fn sqlite_file(&self) -> &Path {
        &self.sqlite_path
    }

    /// Convert `path` (an .mdb file) into a temporary SQLite database.
    pub fn open(path: &Path) -> Result<MdbProject, DataError> {
        Self::open_with(path, false)
    }

    /// As [`MdbProject::open`]; `mdbtools`: use mdbtools instead of jetdb
    /// (for comparing the two).
    pub fn open_with(path: &Path, mdbtools: bool) -> Result<MdbProject, DataError> {
        if !path.is_file() {
            return Err(DataError::Format(format!("{} is not a file", path.display())));
        }
        static N: AtomicU64 = AtomicU64::new(0);
        let sqlite_path = crate::temp_dir().join(format!(
            "epi-mdb-{}-{}.db",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let project = MdbProject { sqlite_path };
        let _ = std::fs::remove_file(&project.sqlite_path);
        let conn =
            Connection::open(&project.sqlite_path).map_err(|e| DataError::Sql(e.to_string()))?;
        if !mdbtools {
            jet_to_sqlite(path, &conn)?;
            return Ok(project);
        }
        let p = path.as_os_str();

        // Schema: plain tables only (no indexes or constraints, which only slow
        // the load and can trip on Access quirks).
        let schema = run(
            "mdb-schema",
            &[
                "--no-drop-table".as_ref(),
                "--no-not-null".as_ref(),
                "--no-default-values".as_ref(),
                "--no-not_empty".as_ref(),
                "--no-comments".as_ref(),
                "--no-indexes".as_ref(),
                "--no-relations".as_ref(),
                p,
                "sqlite".as_ref(),
            ],
        )?;
        conn.execute_batch(&schema).map_err(|e| DataError::Sql(format!("schema: {e}")))?;

        let tables = run("mdb-tables", &["-1".as_ref(), p])?;
        for table in tables.lines().map(str::trim).filter(|t| !t.is_empty()) {
            // One table at a time, so memory stays at about one table's size.
            let inserts = run(
                "mdb-export",
                &[
                    "-I".as_ref(),
                    "sqlite".as_ref(),
                    "-D".as_ref(),
                    "%Y-%m-%d %H:%M:%S".as_ref(),
                    "-T".as_ref(),
                    "%Y-%m-%d %H:%M:%S".as_ref(),
                    "-b".as_ref(),
                    "strip".as_ref(),
                    p,
                    table.as_ref(),
                ],
            )?;
            conn.execute_batch(&format!("BEGIN;\n{inserts}\nCOMMIT;"))
                .map_err(|e| DataError::Sql(format!("table {table}: {e}")))?;
        }
        Ok(project)
    }

    pub fn tables(&self) -> Result<Vec<String>, DataError> {
        sqlite::list_tables(&self.sqlite_path)
    }

    pub fn forms(&self) -> Result<Vec<String>, DataError> {
        sqlite::list_forms(&self.sqlite_path)
    }

    pub fn read_form(&self, form: &str) -> Result<Dataset, DataError> {
        sqlite::read_form(&self.sqlite_path, form)
    }

    pub fn read_form_scoped(&self, form: &str, scope: sqlite::Scope) -> Result<Dataset, DataError> {
        sqlite::read_form_scoped(&self.sqlite_path, form, scope)
    }

    pub fn read_table(&self, table: &str) -> Result<Dataset, DataError> {
        sqlite::read_table(&self.sqlite_path, table)
    }
}

impl Drop for MdbProject {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.sqlite_path);
    }
}
