//! The folder the programs share for their small files: the recent list,
//! Enter's recovery file and the logs. In the portable app it is the Data
//! folder's `settings`; otherwise the system's settings folder.

use std::path::PathBuf;

pub fn dir() -> Option<PathBuf> {
	Some(if let Some(h) = std::env::var_os("EPIINFO_HOME").filter(|x| !x.is_empty()) {
		PathBuf::from(h).join("settings")
	} else if cfg!(windows) {
		PathBuf::from(std::env::var_os("APPDATA")?).join("EpiInfo-rs")
	} else if cfg!(target_os = "macos") {
		PathBuf::from(std::env::var_os("HOME")?)
			.join("Library/Application Support/EpiInfo-rs")
	} else {
		match std::env::var_os("XDG_CONFIG_HOME").filter(|x| !x.is_empty()) {
			Some(c) => PathBuf::from(c).join("epiinfo-rs"),
			None => PathBuf::from(std::env::var_os("HOME")?).join(".config/epiinfo-rs"),
		}
	})
}
