//! The portable app (Windows, a USB stick, any folder, no installing): when
//! a file named `portable.txt` sits beside the programs, everything they
//! write goes into a `Data` folder there — projects and output (what is
//! otherwise ~/Documents/EpiInfo), map tiles, temporary files and window
//! settings — and nothing anywhere else on the computer.

use std::path::{Path, PathBuf};

/// The marker file that makes the programs portable.
pub const MARKER: &str = "portable.txt";

/// Call first thing in main: in portable mode, points everything at the
/// Data folder and returns it.
pub fn setup() -> Option<PathBuf> {
	let exe = std::env::current_exe().ok()?;
	let dir = exe.parent()?;
	if !dir.join(MARKER).exists() {
		return None;
	}
	Some(use_folder(&dir.join("Data")))
}

/// Make `data` the place for everything (also used by tests).
pub fn use_folder(data: &Path) -> PathBuf {
	for sub in ["", "settings", "cache", "temp"] {
		// a write-protected stick: each later save says it failed, too
		let made = std::fs::create_dir_all(data.join(sub));
		epi_data::files::report("make the portable Data folder", made);
	}
	// before any other thread starts: setting the environment is safe here
	std::env::set_var("EPIINFO_HOME", data);
	std::env::set_var("EPIINFO_DOCS", data);
	std::env::set_var("EPIINFO_CACHE", data.join("cache"));
	std::env::set_var("EPIINFO_TEMP", data.join("temp"));
	data.to_path_buf()
}

/// Where a program keeps its window settings when portable.
pub fn settings(data: &Option<PathBuf>, app: &str) -> Option<PathBuf> {
	data.as_ref().map(|d| d.join("settings").join(app))
}
