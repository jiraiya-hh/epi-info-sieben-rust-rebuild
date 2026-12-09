//! Nothing typed is lost. While a record has changes not yet saved, Enter
//! keeps a copy in `enter-recovery.json` in the settings folder. Saving the
//! record (or moving on, which saves) removes it. If Enter stops before the
//! record is saved (a bug, a power cut, closing with errors still marked),
//! the next start offers the record back.
//!
//! Epi Info 7 saves as you move between pages for the same reason; this
//! also covers what is typed on the page itself.

use serde_json::{json, Value};
use std::path::PathBuf;

/// A record waiting to be restored.
#[derive(Debug, Clone, PartialEq)]
pub struct Pending {
    /// The project file, as Enter opened it.
    pub project: String,
    pub form: String,
    /// The record's GlobalRecordId; None for a new record.
    pub record: Option<String>,
    /// What was typed: (field name, text), as the form's boxes hold it.
    pub values: Vec<(String, String)>,
}

pub fn file() -> Option<PathBuf> {
    // tests never read or remove the real copy
    if cfg!(test) {
        return None;
    }
    epi_ui::settings::dir().map(|d| d.join("enter-recovery.json"))
}

/// Keep a copy of the record being typed.
pub fn keep(p: &Pending) {
    if let Some(f) = file() {
        keep_in(&f, p);
    }
}

/// The record is saved (or there is nothing to keep): no copy.
pub fn clear() {
    if let Some(f) = file() {
        let _ = std::fs::remove_file(f);
    }
}

/// A record left from last time, if its project is still there.
pub fn waiting() -> Option<Pending> {
    file().and_then(|f| read_in(&f))
}

pub fn keep_in(file: &std::path::Path, p: &Pending) {
    let values: serde_json::Map<String, Value> =
        p.values.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect();
    let doc = json!({ "project": p.project, "form": p.form, "record": p.record, "values": values, "order": p.values.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>() });
    if let Some(d) = file.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    // write then rename: a stop half-way never leaves a broken copy
    let tmp = file.with_extension("json.tmp");
    if std::fs::write(&tmp, doc.to_string()).is_ok() {
        let _ = std::fs::rename(&tmp, file);
    }
}

pub fn read_in(file: &std::path::Path) -> Option<Pending> {
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok()?;
    let project = doc["project"].as_str()?.to_string();
    if !epi_data::db::is_url(&project) && !std::path::Path::new(&project).exists() {
        return None;
    }
    let order: Vec<String> =
        doc["order"].as_array()?.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
    let values = order
        .iter()
        .filter_map(|k| doc["values"][k].as_str().map(|v| (k.clone(), v.to_string())))
        .collect();
    Some(Pending {
        project,
        form: doc["form"].as_str()?.to_string(),
        record: doc["record"].as_str().map(str::to_string),
        values,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_and_read_back() {
        let dir = std::env::temp_dir().join(format!("epi-recovery-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let project = dir.join("survey.db");
        std::fs::write(&project, "").unwrap();
        let f = dir.join("settings/enter-recovery.json");
        let p = Pending {
            project: project.display().to_string(),
            form: "Cases".into(),
            record: None,
            values: vec![
                ("Name".into(), "Aye \"Aye\"".into()),
                ("Age".into(), "34".into()),
                ("Notes".into(), "line 1\nline 2".into()),
            ],
        };
        keep_in(&f, &p);
        assert_eq!(read_in(&f), Some(p.clone()));
        // its project gone: nothing to offer
        std::fs::remove_file(&project).unwrap();
        assert_eq!(read_in(&f), None);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
