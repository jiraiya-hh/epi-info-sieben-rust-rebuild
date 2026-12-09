//! Chapter 13 file and table deletion. Resolve targets before asking for confirmation.
use epi_data::db::Db;
use epi_data::project::DeletedRows;
use std::path::{Path, PathBuf};

/// Quote an identifier for SQLite.
pub(super) fn quote(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// The timestamp for backup file names (local wall time, no separators).
fn stamp() -> String {
    let t = epi_data::DateTime::local_now();
    let (y, m, d) = t.date().ymd();
    let (h, mi, s) = t.time();
    format!("{y:04}{m:02}{d:02}-{h:02}{mi:02}{s:02}")
}

/// Copy `file` to `<stem>.backup-<stamp>.<ext>` beside it. Returns the backup
/// path.
pub(super) fn backup_sqlite(file: &Path) -> Result<PathBuf, String> {
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("db");
    let stem = file.file_stem().and_then(|s| s.to_str()).unwrap_or("data");
    let name = format!("{stem}.backup-{}.{ext}", stamp());
    let backup = file.with_file_name(name);
    // SQLite's own consistent snapshot (safe even if another program is
    // writing); a plain file copy if that is not possible.
    let snapshot = epi_data::db::Db::sqlite(file)
        .and_then(|db| db.exec("VACUUM INTO ?1", &[epi_data::db::Val::Text(backup.to_string_lossy().into_owned())]))
        .is_ok();
    if !snapshot || !backup.exists() {
        std::fs::copy(file, &backup).map_err(|e| format!("{}: {e}", backup.display()))?;
    }
    Ok(backup)
}

/// Write each table's rows as a CSV file in `dir` (a backup). Returns the
/// files written.
pub(super) fn backup_csvs(dir: &Path, tables: &[DeletedRows]) -> Result<Vec<PathBuf>, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let stamp = stamp();
    let mut files = Vec::new();
    for t in tables {
        let safe = t.table.replace(['/', '\\'], "_");
        let path = dir.join(format!("{safe}-{stamp}.csv"));
        let mut text = String::new();
        text.push_str(&csv_line(&t.columns));
        text.push('\n');
        for row in &t.rows {
            let cells: Vec<String> = row.iter().map(|v| v.text().unwrap_or_default()).collect();
            text.push_str(&csv_line(&cells));
            text.push('\n');
        }
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        files.push(path);
    }
    Ok(files)
}

fn csv_line(cells: &[String]) -> String {
    cells
        .iter()
        .map(|c| if c.contains([',', '"', '\n', '\r']) { format!("\"{}\"", c.replace('"', "\"\"")) } else { c.clone() })
        .collect::<Vec<_>>()
        .join(",")
}

pub(super) fn files(base: &Path, pattern: &str, active: Option<&Path>) -> Result<Vec<PathBuf>, String> {
    let target = epi_data::resolve(base, pattern);
    let name = target.file_name().and_then(|n| n.to_str()).ok_or("Choose a file.")?;
    let mut paths = Vec::new();
    if name.contains(['*','?']) {
        if Path::new(name).extension().is_none_or(|e| e.to_string_lossy().contains(['*','?'])) {
            return Err("Give the wildcard a fixed file extension, for example *.csv.".into());
        }
        let parent = target.parent().unwrap_or(base);
        for entry in std::fs::read_dir(parent).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            if super::interp::like(&entry.file_name().to_string_lossy(), name) { paths.push(entry.path()); }
        }
    } else { paths.push(target); }
    if paths.is_empty() { return Err("No matching files.".into()); }
    let in_use = active.and_then(|p| p.canonicalize().ok());
    for path in &paths {
        let real = path.canonicalize().map_err(|e| format!("{}: {e}",path.display()))?;
        if !real.is_file() || Some(&real) == in_use.as_ref() {
            return Err(format!("{} is a directory or the open data source.",path.display()));
        }
    }
    paths.sort();
    Ok(paths)
}

/// Work only on ordinary SQLite tables. Project forms and their backing tables
/// have relationships that must be handled by the Form Designer.
pub(super) fn table(path: &Path, name: &str, keep: bool) -> Result<(), String> {
    if !path.is_file() { return Err("Choose an existing SQLite database.".into()); }
    let db = Db::sqlite(path).map_err(|e| e.to_string())?;
    let tx = db.begin().map_err(|e| e.to_string())?;
    if db.has_table("metaViews").map_err(|e| e.to_string())? {
        return Err("Use Designer to change tables in a form project.".into());
    }
    let name = db.table(name).map_err(|e| e.to_string())?.ok_or("Unknown table.")?;
    let quoted = format!("\"{}\"", name.replace('"', "\"\""));
    if keep {
        if db.columns(&name).map_err(|e| e.to_string())?.iter().any(|c| c.eq_ignore_ascii_case("RECSTATUS")) {
            db.batch(&format!("ALTER TABLE {quoted} DROP COLUMN RECSTATUS")).map_err(|e| e.to_string())?;
        }
    } else {
        db.batch(&format!("DROP TABLE {quoted}")).map_err(|e| e.to_string())?;
    }
    tx.commit().map_err(|e| e.to_string())
}
