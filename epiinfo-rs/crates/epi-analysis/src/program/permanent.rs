//! PERMANENT variables: one file on disk shared by Analysis and Enter.
//!
//! The value type is Analysis's [`Val`]; Enter already uses that type for its
//! check-code expressions, so both programs read and write the same JSON.

use super::interp::Val;
use epi_data::{Date, DateTime};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The folder small per-user files live in: the portable app's Data/settings,
/// else the system settings folder (the same logic as epi-ui's settings).
pub fn settings_dir() -> Option<PathBuf> {
    Some(if let Some(h) = std::env::var_os("EPIINFO_HOME").filter(|x| !x.is_empty()) {
        PathBuf::from(h).join("settings")
    } else if cfg!(windows) {
        PathBuf::from(std::env::var_os("APPDATA")?).join("EpiInfo-rs")
    } else if cfg!(target_os = "macos") {
        PathBuf::from(std::env::var_os("HOME")?).join("Library/Application Support/EpiInfo-rs")
    } else {
        match std::env::var_os("XDG_CONFIG_HOME").filter(|x| !x.is_empty()) {
            Some(c) => PathBuf::from(c).join("epiinfo-rs"),
            None => PathBuf::from(std::env::var_os("HOME")?).join(".config/epiinfo-rs"),
        }
    })
}

pub fn permanent_file() -> Option<PathBuf> {
    settings_dir().map(|d| d.join("permanent-variables.json"))
}

fn val_to_json(v: &Val) -> serde_json::Value {
    match v {
        Val::Num(x) => serde_json::json!({"t": "number", "v": x}),
        Val::Text(s) => serde_json::json!({"t": "text", "v": s}),
        Val::Bool(b) => serde_json::json!({"t": "yesno", "v": b}),
        Val::Date(d) => serde_json::json!({"t": "date", "v": d.days}),
        Val::DateTime(t) => serde_json::json!({"t": "datetime", "v": t.seconds}),
        Val::Missing => serde_json::json!({"t": "missing"}),
    }
}

fn val_from_json(v: &serde_json::Value) -> Option<Val> {
    match v.get("t")?.as_str()? {
        "number" => v.get("v")?.as_f64().map(Val::Num),
        "text" => v.get("v")?.as_str().map(|s| Val::Text(s.to_string())),
        "yesno" => v.get("v")?.as_bool().map(Val::Bool),
        "date" => v.get("v")?.as_i64().map(|d| Val::Date(Date { days: d as i32 })),
        "datetime" => v.get("v")?.as_i64().map(|s| Val::DateTime(DateTime { seconds: s })),
        "missing" => Some(Val::Missing),
        _ => None,
    }
}

/// Every PERMANENT variable, by name: (declared kind, value).
pub fn load_permanents() -> BTreeMap<String, (Option<String>, Val)> {
    let Some(path) = permanent_file() else {
        return Default::default();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Default::default();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Default::default();
    };
    let Some(obj) = json.as_object() else {
        return Default::default();
    };
    obj.iter()
        .filter_map(|(name, entry)| {
            let kind = entry.get("kind").and_then(|k| k.as_str().map(str::to_string));
            let value = entry.get("value").and_then(val_from_json)?;
            Some((name.clone(), (kind, value)))
        })
        .collect()
}

/// Write the PERMANENT variables to their file (atomically).
pub fn save_permanent_file(map: &BTreeMap<String, (Option<String>, Val)>) -> Result<(), String> {
    let Some(path) = permanent_file() else {
        return Ok(());
    };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let entries: serde_json::Map<String, serde_json::Value> = map
        .iter()
        .map(|(name, (kind, value))| {
            (name.clone(), serde_json::json!({"kind": kind, "value": val_to_json(value)}))
        })
        .collect();
    let text = serde_json::to_string_pretty(&serde_json::Value::Object(entries))
        .map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, &text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(())
}
