//! Small file work every program needs, so each does it the same way and
//! none drops an error.

use std::io;
use std::path::{Path, PathBuf};

/// The folder the programs share for their small files: the portable app's
/// `Data/settings`, else the system's settings folder.
pub fn settings_dir() -> Option<PathBuf> {
	let set = |name: &str| std::env::var_os(name).filter(|x| !x.is_empty()).map(PathBuf::from);
	if let Some(portable) = set("EPIINFO_HOME") {
		return Some(portable.join("settings"));
	}
	if cfg!(windows) {
		return Some(PathBuf::from(std::env::var_os("APPDATA")?).join("EpiInfo-rs"));
	}
	if cfg!(target_os = "macos") {
		let home = PathBuf::from(std::env::var_os("HOME")?);
		return Some(home.join("Library/Application Support/EpiInfo-rs"));
	}
	match set("XDG_CONFIG_HOME") {
		Some(config) => Some(config.join("epiinfo-rs")),
		None => Some(PathBuf::from(std::env::var_os("HOME")?).join(".config/epiinfo-rs")),
	}
}

/// Write a file, making its folder first if needed.
pub fn write_file(path: &Path, content: impl AsRef<[u8]>) -> io::Result<()> {
	if let Some(folder) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
		std::fs::create_dir_all(folder)?;
	}
	std::fs::write(path, content)
}

/// Remove a file; one that is not there is fine.
pub fn remove_if_there(path: &Path) -> io::Result<()> {
	match std::fs::remove_file(path) {
		Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
		_ => Ok(()),
	}
}

/// For work whose failure costs the user nothing (a remembered window
/// setting, a cached picture): say so on the terminal and go on. Anything
/// that touches records or results must be shown in the window instead.
pub fn report<T, E: std::fmt::Display>(what: &str, result: Result<T, E>) {
	if let Err(err) = result {
		eprintln!("Could not {what}: {err}");
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn writing_makes_the_folder_and_removing_twice_is_fine() {
		let dir = tempfile::tempdir().unwrap();
		let file = dir.path().join("new/folder/note.txt");
		write_file(&file, "x").unwrap();
		assert_eq!(std::fs::read_to_string(&file).unwrap(), "x");
		remove_if_there(&file).unwrap();
		remove_if_there(&file).unwrap();
		// a folder in the file's place is a real problem, and is said
		std::fs::create_dir(&file).unwrap();
		assert!(write_file(&file, "x").is_err());
		assert!(remove_if_there(&file).is_err());
	}
}
