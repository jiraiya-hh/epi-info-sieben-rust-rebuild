//! One way to talk to the project database, SQLite (a file) or PostgreSQL
//! (a server, for several people entering at once).
//!
//! Statements are written once, in the SQL both understand, with `?1`
//! placeholders; for PostgreSQL they are adjusted here: `$1` placeholders,
//! and in table definitions BIGINT / DOUBLE PRECISION / BYTEA / BIGSERIAL
//! for SQLite's INTEGER / REAL / BLOB / INTEGER PRIMARY KEY. Names stay
//! as written when quoted ("Cases"); the meta tables are unquoted, so
//! PostgreSQL keeps them in lower case, consistently.

use crate::DataError;
use std::cell::RefCell;

/// A value going in or coming out.
#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl Val {
    pub fn int(&self) -> Option<i64> {
        match self {
            Val::Int(i) => Some(*i),
            Val::Real(x) => Some(*x as i64),
            Val::Text(t) => t.trim().parse().ok(),
            _ => None,
        }
    }
    pub fn real(&self) -> Option<f64> {
        match self {
            Val::Int(i) => Some(*i as f64),
            Val::Real(x) => Some(*x),
            Val::Text(t) => t.trim().parse().ok(),
            _ => None,
        }
    }
    pub fn text(&self) -> Option<String> {
        match self {
            Val::Text(t) => Some(t.clone()),
            Val::Int(i) => Some(i.to_string()),
            Val::Real(x) => Some(x.to_string()),
            _ => None,
        }
    }
}

macro_rules! from {
    ($t:ty, $e:expr) => {
        impl From<$t> for Val {
            fn from(v: $t) -> Val {
                $e(v)
            }
        }
    };
}
from!(i64, Val::Int);
from!(f64, Val::Real);
from!(String, Val::Text);
from!(Vec<u8>, Val::Blob);
impl From<&str> for Val {
    fn from(v: &str) -> Val {
        Val::Text(v.to_string())
    }
}
impl From<&String> for Val {
    fn from(v: &String) -> Val {
        Val::Text(v.clone())
    }
}
impl From<bool> for Val {
    fn from(v: bool) -> Val {
        Val::Int(v as i64)
    }
}
impl From<u32> for Val {
    fn from(v: u32) -> Val {
        Val::Int(v as i64)
    }
}
impl From<usize> for Val {
    fn from(v: usize) -> Val {
        Val::Int(v as i64)
    }
}
impl<T: Into<Val>> From<Option<T>> for Val {
    fn from(v: Option<T>) -> Val {
        v.map_or(Val::Null, Into::into)
    }
}
impl<T: Clone + Into<Val>> From<&Option<T>> for Val {
    fn from(v: &Option<T>) -> Val {
        v.clone().map_or(Val::Null, Into::into)
    }
}

/// `vals![a, b]`: statement parameters.
#[macro_export]
macro_rules! vals {
    ($($v:expr),* $(,)?) => { vec![$($crate::db::Val::from($v)),*] };
}

enum Backend {
    Sqlite(rusqlite::Connection),
    Pg(postgres::Client),
}

/// A connection. Methods take `&self` (the connection is used one call at
/// a time), so readers need not be mutable.
pub struct Db {
    b: RefCell<Backend>,
    pub(crate) initializing: bool,
}

fn sqlerr(e: impl std::fmt::Display) -> DataError {
    DataError::Sql(e.to_string())
}

/// Whether a location names a PostgreSQL database.
pub fn is_url(s: &str) -> bool {
    let s = s.trim().to_ascii_lowercase();
    s.starts_with("postgres://") || s.starts_with("postgresql://")
}

/// `?1` → `$1` (outside quoted text).
fn dollar(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len());
    let mut quote: Option<char> = None;
    for c in sql.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '\'' || c == '"' => quote = Some(c),
            None if c == '?' => {
                out.push('$');
                continue;
            }
            None => {}
        }
        out.push(c);
    }
    out
}

/// SQLite table definitions in PostgreSQL's words.
fn pg_ddl(sql: &str) -> String {
    let mut s = sql
        .replace("INTEGER PRIMARY KEY AUTOINCREMENT", "BIGSERIAL PRIMARY KEY")
        .replace("INTEGER PRIMARY KEY", "BIGSERIAL PRIMARY KEY")
        .replace(" COLLATE NOCASE", "");
    for (a, b) in [(" INTEGER", " BIGINT"), (" REAL", " DOUBLE PRECISION"), (" BLOB", " BYTEA")] {
        s = s.replace(a, b);
    }
    s
}

/// A value bound for PostgreSQL, converted to whatever the column wants.
struct PgVal<'a>(&'a Val);

impl std::fmt::Debug for PgVal<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl postgres::types::ToSql for PgVal<'_> {
    fn to_sql(
        &self,
        ty: &postgres::types::Type,
        out: &mut postgres::types::private::BytesMut,
    ) -> Result<postgres::types::IsNull, Box<dyn std::error::Error + Sync + Send>> {
        use postgres::types::Type as T;
        match (self.0, ty) {
            (Val::Null, _) => Ok(postgres::types::IsNull::Yes),
            (v, &T::INT8) => v.int().ok_or("not a whole number")?.to_sql(ty, out),
            (v, &T::INT4) => (v.int().ok_or("not a whole number")? as i32).to_sql(ty, out),
            (v, &T::INT2) => (v.int().ok_or("not a whole number")? as i16).to_sql(ty, out),
            (v, &T::FLOAT8) => v.real().ok_or("not a number")?.to_sql(ty, out),
            (v, &T::FLOAT4) => (v.real().ok_or("not a number")? as f32).to_sql(ty, out),
            (v, &T::BOOL) => (v.int().ok_or("not yes/no")? != 0).to_sql(ty, out),
            (Val::Blob(b), _) => b.to_sql(ty, out),
            (v, _) => v.text().unwrap_or_default().to_sql(ty, out),
        }
    }
    fn accepts(_: &postgres::types::Type) -> bool {
        true
    }
    postgres::types::to_sql_checked!();
}

fn pg_row(r: &postgres::Row) -> Vec<Val> {
    use postgres::types::Type as T;
    (0..r.len())
        .map(|i| {
            let t = r.columns()[i].type_().clone();
            let v = match t {
                T::INT8 => r.get::<_, Option<i64>>(i).map(Val::Int),
                T::INT4 => r.get::<_, Option<i32>>(i).map(|x| Val::Int(x as i64)),
                T::INT2 => r.get::<_, Option<i16>>(i).map(|x| Val::Int(x as i64)),
                T::FLOAT8 => r.get::<_, Option<f64>>(i).map(Val::Real),
                T::FLOAT4 => r.get::<_, Option<f32>>(i).map(|x| Val::Real(x as f64)),
                T::BOOL => r.get::<_, Option<bool>>(i).map(|b| Val::Int(b as i64)),
                T::BYTEA => r.get::<_, Option<Vec<u8>>>(i).map(Val::Blob),
                _ => r.try_get::<_, Option<String>>(i).ok().flatten().map(Val::Text),
            };
            v.unwrap_or(Val::Null)
        })
        .collect()
}

fn lite(v: &Val) -> rusqlite::types::Value {
    use rusqlite::types::Value as V;
    match v {
        Val::Null => V::Null,
        Val::Int(i) => V::Integer(*i),
        Val::Real(x) => V::Real(*x),
        Val::Text(t) => V::Text(t.clone()),
        Val::Blob(b) => V::Blob(b.clone()),
    }
}

fn from_lite(v: rusqlite::types::Value) -> Val {
    use rusqlite::types::Value as V;
    match v {
        V::Null => Val::Null,
        V::Integer(i) => Val::Int(i),
        V::Real(x) => Val::Real(x),
        V::Text(t) => Val::Text(t),
        V::Blob(b) => Val::Blob(b),
    }
}

impl Db {
    /// Open a SQLite file.
    pub fn sqlite(path: &std::path::Path) -> Result<Db, DataError> {
        let c = rusqlite::Connection::open(path).map_err(sqlerr)?;
        Ok(Db { initializing: false, b: RefCell::new(Backend::Sqlite(c)) })
    }

    /// Open a SQLite file for reading only.
    pub fn sqlite_read(path: &std::path::Path) -> Result<Db, DataError> {
        use rusqlite::OpenFlags as F;
        let c = rusqlite::Connection::open_with_flags(
            path,
            F::SQLITE_OPEN_READ_ONLY | F::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(sqlerr)?;
        Ok(Db { initializing: false, b: RefCell::new(Backend::Sqlite(c)) })
    }

    /// Connect to PostgreSQL: postgresql://user:password@host:port/database
    /// (or postgresql:///database for this computer's server, as you).
    pub fn postgres(url: &str) -> Result<Db, DataError> {
        let mut cfg: postgres::Config = url
            .trim()
            .parse()
            .map_err(|e| DataError::Sql(format!("the database address is not right: {e}")))?;
        if cfg.get_hosts().is_empty() {
            // this computer: the usual socket folders, then TCP
            for d in ["/var/run/postgresql", "/tmp"] {
                if std::path::Path::new(d).exists() {
                    #[cfg(unix)]
                    cfg.host_path(d);
                }
            }
            cfg.host("localhost");
        }
        if cfg.get_user().is_none() {
            if let Some(u) = std::env::var_os("USER").or_else(|| std::env::var_os("USERNAME")) {
                cfg.user(&u.to_string_lossy());
            }
        }
        // a password kept out of programs: PostgreSQL's usual PGPASSWORD
        if cfg.get_password().is_none() {
            if let Some(pw) = std::env::var_os("PGPASSWORD") {
                cfg.password(pw.to_string_lossy().as_bytes());
            }
        }
        cfg.connect_timeout(std::time::Duration::from_secs(10));
        cfg.application_name("Epi Info Sieben");
        let c = cfg
            .connect(postgres::NoTls)
            .map_err(|e| DataError::Sql(format!("could not connect to the database: {e}")))?;
        Ok(Db { initializing: false, b: RefCell::new(Backend::Pg(c)) })
    }

    /// A file path or a postgresql:// address.
    pub fn open(location: &str) -> Result<Db, DataError> {
        if is_url(location) {
            Db::postgres(location)
        } else {
            Db::sqlite(std::path::Path::new(location))
        }
    }

    pub fn is_pg(&self) -> bool {
        matches!(*self.b.borrow(), Backend::Pg(_))
    }

    /// Run one statement; how many rows it changed.
    pub fn exec(&self, sql: &str, params: &[Val]) -> Result<u64, DataError> {
        match &mut *self.b.borrow_mut() {
            Backend::Sqlite(c) => {
                let p: Vec<rusqlite::types::Value> = params.iter().map(lite).collect();
                c.execute(sql, rusqlite::params_from_iter(p)).map(|n| n as u64).map_err(sqlerr)
            }
            Backend::Pg(c) => {
                let p: Vec<PgVal> = params.iter().map(PgVal).collect();
                let refs: Vec<&(dyn postgres::types::ToSql + Sync)> =
                    p.iter().map(|v| v as &(dyn postgres::types::ToSql + Sync)).collect();
                c.execute(dollar(sql).as_str(), &refs).map_err(sqlerr)
            }
        }
    }

    /// Run statements without parameters (table definitions are adjusted
    /// for PostgreSQL).
    pub fn batch(&self, sql: &str) -> Result<(), DataError> {
        match &mut *self.b.borrow_mut() {
            Backend::Sqlite(c) => c.execute_batch(sql).map_err(sqlerr),
            Backend::Pg(c) => c.batch_execute(&pg_ddl(sql)).map_err(sqlerr),
        }
    }

    /// All rows of a query.
    pub fn rows(&self, sql: &str, params: &[Val]) -> Result<Vec<Vec<Val>>, DataError> {
        match &mut *self.b.borrow_mut() {
            Backend::Sqlite(c) => {
                let p: Vec<rusqlite::types::Value> = params.iter().map(lite).collect();
                let mut st = c.prepare(sql).map_err(sqlerr)?;
                let n = st.column_count();
                let rows = st
                    .query_map(rusqlite::params_from_iter(p), |r| {
                        (0..n)
                            .map(|i| r.get::<_, rusqlite::types::Value>(i).map(from_lite))
                            .collect::<Result<Vec<_>, _>>()
                    })
                    .map_err(sqlerr)?
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(sqlerr)?;
                Ok(rows)
            }
            Backend::Pg(c) => {
                let p: Vec<PgVal> = params.iter().map(PgVal).collect();
                let refs: Vec<&(dyn postgres::types::ToSql + Sync)> =
                    p.iter().map(|v| v as &(dyn postgres::types::ToSql + Sync)).collect();
                Ok(c.query(dollar(sql).as_str(), &refs)
                    .map_err(sqlerr)?
                    .iter()
                    .map(pg_row)
                    .collect())
            }
        }
    }

    /// A query's column names and rows.
    pub fn table_rows(&self, sql: &str) -> Result<(Vec<String>, Vec<Vec<Val>>), DataError> {
        let names = match &mut *self.b.borrow_mut() {
            Backend::Sqlite(c) => c
                .prepare(sql)
                .map_err(sqlerr)?
                .column_names()
                .iter()
                .map(|s| s.to_string())
                .collect(),
            Backend::Pg(c) => c
                .prepare(sql)
                .map_err(sqlerr)?
                .columns()
                .iter()
                .map(|col| col.name().to_string())
                .collect(),
        };
        Ok((names, self.rows(sql, &[])?))
    }

    /// The first row, if any.
    pub fn row(&self, sql: &str, params: &[Val]) -> Result<Option<Vec<Val>>, DataError> {
        Ok(self.rows(sql, params)?.into_iter().next())
    }

    /// The first value of the first row (Null if none).
    pub fn value(&self, sql: &str, params: &[Val]) -> Result<Val, DataError> {
        Ok(self.row(sql, params)?.and_then(|r| r.into_iter().next()).unwrap_or(Val::Null))
    }

    /// Insert a row and return its new `id_column` value.
    pub fn insert(&self, sql: &str, params: &[Val], id_column: &str) -> Result<i64, DataError> {
        if self.is_pg() {
            self.value(&format!("{sql} RETURNING {id_column}"), params)?
                .int()
                .ok_or_else(|| DataError::Sql("no id came back".into()))
        } else {
            self.exec(sql, params)?;
            match &*self.b.borrow() {
                Backend::Sqlite(c) => Ok(c.last_insert_rowid()),
                Backend::Pg(_) => unreachable!(),
            }
        }
    }

    /// Start a transaction: it is rolled back unless `commit` is called.
    pub fn begin(&self) -> Result<Tx<'_>, DataError> {
        self.batch(if self.initializing { "SAVEPOINT design_step" } else { "BEGIN" })?;
        Ok(Tx { db: self, done: false })
    }

    /// The tables of the database (as named there).
    pub fn tables(&self) -> Result<Vec<String>, DataError> {
        let sql = if self.is_pg() {
            "SELECT table_name FROM information_schema.tables WHERE table_schema = current_schema() AND table_type = 'BASE TABLE' ORDER BY table_name"
        } else {
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name"
        };
        Ok(self.rows(sql, &[])?.into_iter().filter_map(|r| r[0].text()).collect())
    }

    /// The table's name as stored, found ignoring case.
    pub fn table(&self, name: &str) -> Result<Option<String>, DataError> {
        Ok(self.tables()?.into_iter().find(|t| t.eq_ignore_ascii_case(name)))
    }

    pub fn has_table(&self, name: &str) -> Result<bool, DataError> {
        Ok(self.table(name)?.is_some())
    }

    /// A table's column names.
    pub fn columns(&self, table: &str) -> Result<Vec<String>, DataError> {
        let Some(t) = self.table(table)? else { return Ok(Vec::new()) };
        if self.is_pg() {
            let r = self.rows("SELECT column_name FROM information_schema.columns WHERE table_schema = current_schema() AND table_name = ?1 ORDER BY ordinal_position", &[Val::Text(t)])?;
            Ok(r.into_iter().filter_map(|r| r[0].text()).collect())
        } else {
            let r = self.rows("SELECT name FROM pragma_table_info(?1)", &[Val::Text(t)])?;
            Ok(r.into_iter().filter_map(|r| r[0].text()).collect())
        }
    }

    pub fn has_column(&self, table: &str, column: &str) -> Result<bool, DataError> {
        Ok(self.columns(table)?.iter().any(|c| c.eq_ignore_ascii_case(column)))
    }
}

/// An open transaction (see [`Db::begin`]).
pub struct Tx<'a> {
    db: &'a Db,
    done: bool,
}

impl Tx<'_> {
    pub fn commit(mut self) -> Result<(), DataError> {
        self.db.batch(if self.db.initializing { "RELEASE design_step" } else { "COMMIT" })?;
        self.done = true;
        Ok(())
    }
}

impl Drop for Tx<'_> {
    fn drop(&mut self) {
        if !self.done {
            let _ = self.db.batch(if self.db.initializing {
                "ROLLBACK TO design_step; RELEASE design_step"
            } else {
                "ROLLBACK"
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sql_for_postgres() {
        assert_eq!(
            dollar("SELECT a FROM t WHERE b = ?1 AND c = '?x' AND d = ?12"),
            "SELECT a FROM t WHERE b = $1 AND c = '?x' AND d = $12"
        );
        assert_eq!(
            pg_ddl("CREATE TABLE \"Cases\" (UniqueKey INTEGER PRIMARY KEY AUTOINCREMENT, Age REAL, Photo BLOB, Name TEXT NOT NULL UNIQUE COLLATE NOCASE, N INTEGER)"),
            "CREATE TABLE \"Cases\" (UniqueKey BIGSERIAL PRIMARY KEY, Age DOUBLE PRECISION, Photo BYTEA, Name TEXT NOT NULL UNIQUE, N BIGINT)"
        );
        assert!(
            is_url("postgresql://me@server/survey")
                && is_url(" postgres:///x")
                && !is_url("survey.db")
        );
    }

    #[test]
    fn sqlite_basics_and_rollback() {
        let p = std::env::temp_dir().join("epi-db-test.db");
        let _ = std::fs::remove_file(&p);
        let db = Db::sqlite(&p).unwrap();
        db.batch("CREATE TABLE t (Id INTEGER PRIMARY KEY, Name TEXT, X REAL)").unwrap();
        let id =
            db.insert("INSERT INTO t (Name, X) VALUES (?1, ?2)", &vals!["a", 1.5], "Id").unwrap();
        assert_eq!(id, 1);
        {
            let _tx = db.begin().unwrap();
            db.exec("INSERT INTO t (Name) VALUES (?1)", &vals!["gone"]).unwrap();
        } // dropped: rolled back
        let tx = db.begin().unwrap();
        db.exec("INSERT INTO t (Name, X) VALUES (?1, ?2)", &vals![Some("b"), None::<f64>]).unwrap();
        tx.commit().unwrap();
        let r = db.rows("SELECT Name, X FROM t ORDER BY Id", &[]).unwrap();
        assert_eq!(
            r,
            vec![
                vec![Val::Text("a".into()), Val::Real(1.5)],
                vec![Val::Text("b".into()), Val::Null]
            ]
        );
        assert!(
            db.has_table("T").unwrap()
                && db.has_column("t", "name").unwrap()
                && !db.has_column("t", "nope").unwrap()
        );
    }
}
