//! Open any supported file as a dataset, choosing the reader from the file
//! extension: .csv, .xlsx/.xls/.xlsb/.ods, .db/.sqlite/.sqlite3, .mdb/.accdb
//! and Epi Info 7 project files (.prj), which point at the data file beside
//! them.
//!
//! `what` names the form, table or sheet. When it is `None`: a project with
//! exactly one Epi Info form opens that form; a spreadsheet opens its first
//! sheet; otherwise the error lists what there is to choose from.

use crate::mdb::MdbProject;
use crate::{csv_reader, excel, sqlite, DataError, Dataset};
use std::path::Path;

pub fn open(path: &Path, what: Option<&str>) -> Result<Dataset, DataError> {
    open_scoped(path, what, crate::sqlite::Scope::Undeleted)
}

/// [`open`], choosing which records of an Epi Info form to take (deleted,
/// undeleted or both); other files have no deleted records.
pub fn open_scoped(
    path: &Path,
    what: Option<&str>,
    scope: crate::sqlite::Scope,
) -> Result<Dataset, DataError> {
    // an Epi Info project on a PostgreSQL server
    if crate::db::is_url(&path.to_string_lossy()) {
        let forms = sqlite::list_forms(path)?;
        let tables = sqlite::list_tables(path)?;
        return pick(
            what,
            &forms,
            &tables,
            |f| sqlite::read_form_scoped(path, f, scope),
            |t| sqlite::read_table(path, t),
        );
    }
    if !path.exists() {
        return Err(DataError::Format(format!("there is no file at \"{}\"", path.display())));
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "csv" | "txt" => csv_reader::read_csv_path(path),
        "xlsx" | "xls" | "xlsb" | "xlsm" | "ods" => excel::read_sheet(path, what),
        "db" | "sqlite" | "sqlite3" => {
            let forms = sqlite::list_forms(path)?;
            let tables = sqlite::list_tables(path)?;
            pick(what, &forms, &tables, |f| sqlite::read_form_scoped(path, f, scope), |t| sqlite::read_table(path, t))
        }
        "mdb" | "accdb" => {
            let p = MdbProject::open(path)?;
            let forms = p.forms()?;
            let tables = p.tables()?;
            pick(what, &forms, &tables, |f| p.read_form_scoped(f, scope), |t| p.read_table(t))
        }
        "prj" => open_scoped(&prj_data(path)?, what, scope),
        _ => Err(DataError::Format(format!(
            "don't know how to read \"{}\" (use .csv, .xlsx, .xls, .ods, .db, .mdb, .accdb or .prj)",
            path.display()
        ))),
    }
}

/// The data file beside a `.prj` project, in Epi Info 7's default layout: the
/// same base name, trying .mdb, .accdb, .db then .sqlite. If none exists and
/// the project's `dataDriver` says a server, the error says so rather than
/// pretending the project is local.
pub(crate) fn prj_data(path: &Path) -> Result<std::path::PathBuf, DataError> {
    let base = path.with_extension("");
    for ext in ["mdb", "accdb", "db", "sqlite"] {
        let mut p = base.clone();
        p.set_extension(ext);
        if p.is_file() {
            return Ok(p);
        }
    }
    let driver = prj_driver(path).unwrap_or_default();
    let lower = driver.to_ascii_lowercase();
    if lower.contains("accessdbfactory") {
        Err(DataError::Format(format!(
            "\"{}\" is an Epi Info 7 project with no Access data file next to it (tried .mdb and .accdb)",
            path.display()
        )))
    } else if lower.contains("sqlitedbfactory") {
        Err(DataError::Format(format!(
            "\"{}\" is an Epi Info 7 project with no SQLite data file next to it (tried .db and .sqlite)",
            path.display()
        )))
    } else if lower.is_empty() {
        Err(DataError::Format(format!(
            "\"{}\" is an Epi Info 7 project with no data file next to it (tried .mdb, .accdb, .db and .sqlite)",
            path.display()
        )))
    } else {
        Err(DataError::Format(format!(
            "this project keeps its data in {} ({}), which is left out on purpose",
            friendly_driver(&driver),
            driver
        )))
    }
}

/// The `dataDriver` attribute as written in a `.prj` (no XML library needed
/// for the one attribute this dispatch cares about).
fn prj_driver(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let at = text.find("dataDriver")?;
    let after = text[at + "dataDriver".len()..].trim_start();
    let after = after.strip_prefix('=')?.trim_start();
    let quote = after.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let end = after[1..].find(quote)?;
    Some(after[1..1 + end].to_string())
}

/// A short human name for a `dataDriver` value ("SqlServer" -> "SQL Server").
fn friendly_driver(driver: &str) -> &str {
    let name = driver.split(',').next().unwrap_or(driver).trim();
    let short = name.strip_prefix("Epi.Data.").unwrap_or(name);
    let short = short.split('.').next().unwrap_or(short);
    match short {
        "SqlServer" => "SQL Server",
        "MySQL" => "MySQL",
        "MongoDB" => "MongoDB",
        "PostgreSQL" => "PostgreSQL",
        "REDCap" => "REDCap",
        _ => short,
    }
}

/// The programs saved in a project's `metaPrograms` table, as (name, content),
/// for any project Analysis can open: Access (.mdb/.accdb), SQLite,
/// PostgreSQL and Epi Info 7 project files (.prj). An empty list when the
/// file is not a project or holds none.
pub fn programs(path: &Path) -> Result<Vec<(String, String)>, DataError> {
    if crate::db::is_url(&path.to_string_lossy()) {
        return sqlite::read_programs(path);
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "db" | "sqlite" | "sqlite3" => sqlite::read_programs(path),
        "mdb" | "accdb" => {
            let p = MdbProject::open(path)?;
            sqlite::read_programs(p.sqlite_file())
        }
        "prj" => programs(&prj_data(path)?),
        _ => Ok(Vec::new()),
    }
}

/// Forms first (by name, any case), then raw tables.
fn pick(
    what: Option<&str>,
    forms: &[String],
    tables: &[String],
    read_form: impl Fn(&str) -> Result<Dataset, DataError>,
    read_table: impl Fn(&str) -> Result<Dataset, DataError>,
) -> Result<Dataset, DataError> {
    match what {
        Some(w) => {
            if let Some(f) = forms.iter().find(|f| f.eq_ignore_ascii_case(w)) {
                read_form(f)
            } else if let Some(t) = tables.iter().find(|t| t.eq_ignore_ascii_case(w)) {
                read_table(t)
            } else {
                Err(DataError::Format(format!(
                    "no form or table called \"{w}\"; forms: {}",
                    forms.join(", ")
                )))
            }
        }
        None if forms.len() == 1 => read_form(&forms[0]),
        None if forms.is_empty() && tables.len() == 1 => read_table(&tables[0]),
        None if !forms.is_empty() => Err(DataError::Format(format!(
            "this project has several forms; choose one: {}",
            forms.join(", ")
        ))),
        None => Err(DataError::Format(format!("choose a table: {}", tables.join(", ")))),
    }
}

/// A file name as a person types or pastes it, made usable: surrounding
/// quotes and a `file://` prefix removed, `~` for the home folder, Windows
/// `\` separators turned round, and a relative name taken from `base`.
pub fn resolve(base: &Path, written: &str) -> std::path::PathBuf {
    let mut s = written.trim().trim_matches(|c| c == '"' || c == '\'').trim().to_string();
    // a database address stays as written
    if crate::db::is_url(&s) {
        return std::path::PathBuf::from(s);
    }
    if let Some(rest) = s.strip_prefix("file://") {
        s = rest.to_string();
    }
    let s = s.replace('\\', "/");
    // the portable app keeps Epi Info's folder beside itself
    if let Some(docs) = std::env::var_os("EPIINFO_DOCS") {
        if let Some(rest) =
            s.strip_prefix("~/Documents/EpiInfo").filter(|r| r.is_empty() || r.starts_with('/'))
        {
            return std::path::PathBuf::from(docs).join(rest.trim_start_matches('/'));
        }
    }
    let expanded = match (s.strip_prefix('~'), home()) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => {
            home.join(rest.trim_start_matches('/'))
        }
        _ => std::path::PathBuf::from(&s),
    };
    if expanded.is_absolute() {
        expanded
    } else {
        base.join(expanded)
    }
}

/// The home folder: the portable app's (EPIINFO_HOME), else HOME (Linux,
/// macOS) or USERPROFILE (Windows).
pub fn home() -> Option<std::path::PathBuf> {
    ["EPIINFO_HOME", "HOME", "USERPROFILE"]
        .iter()
        .find_map(|v| std::env::var_os(v).filter(|x| !x.is_empty()))
        .map(std::path::PathBuf::from)
}

/// Where temporary files go: the portable app's own folder (EPIINFO_TEMP),
/// else the system's.
pub fn temp_dir() -> std::path::PathBuf {
    std::env::var_os("EPIINFO_TEMP")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

/// What a file offers to READ: its Epi Info forms, then raw tables (projects),
/// or its sheets (spreadsheets); empty for a CSV (nothing to choose).
pub fn parts(path: &Path) -> Result<Vec<String>, DataError> {
    if crate::db::is_url(&path.to_string_lossy()) {
        let mut v = sqlite::list_forms(path)?;
        let more: Vec<String> = sqlite::list_tables(path)?
            .into_iter()
            .filter(|t| !v.iter().any(|f| f.eq_ignore_ascii_case(t)))
            .collect();
        v.extend(more);
        return Ok(v);
    }
    if !path.exists() {
        return Err(DataError::Format(format!("there is no file at \"{}\"", path.display())));
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "csv" | "txt" => Ok(Vec::new()),
        "xlsx" | "xls" | "xlsb" | "xlsm" | "ods" => excel::sheet_names(path),
        "db" | "sqlite" | "sqlite3" => {
            let mut v = sqlite::list_forms(path)?;
            let more: Vec<String> =
                sqlite::list_tables(path)?.into_iter().filter(|t| !v.contains(t)).collect();
            v.extend(more);
            Ok(v)
        }
        "mdb" | "accdb" => {
            let p = MdbProject::open(path)?;
            let mut v = p.forms()?;
            let more: Vec<String> = p.tables()?.into_iter().filter(|t| !v.contains(t)).collect();
            v.extend(more);
            Ok(v)
        }
        "prj" => parts(&prj_data(path)?),
        _ => Ok(Vec::new()),
    }
}
