//! What the Receive window keeps for the next day: this base's key and the
//! projects others send to.

use super::desk::turn;
use crate::phone::far::Key;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Kept in the settings folder: the key others know this base by, and its
/// projects.
pub(crate) struct Settings {
	pub(crate) key: Key,
	pub(crate) projects: Vec<String>,
	/// Listed in the Receive window, but not receiving now.
	pub(crate) stopped: Vec<String>,
	/// The word each listed project had last: a copy is noticed also while
	/// the first file is away.
	pub(crate) words: BTreeMap<String, String>,
}

impl Settings {
	pub(crate) fn file() -> Result<PathBuf, String> {
		if cfg!(test) {
			// tests stay out of the user's own settings
			let name = format!("epi-enter-test-{}", std::process::id());
			return Ok(std::env::temp_dir().join(name).join("clinics.json"));
		}
		let dir = epi_data::files::settings_dir().ok_or("There is no settings folder")?;
		Ok(dir.join("clinics.json"))
	}

	/// A new key only when there is no file. A damaged one is an error: with
	/// a new key made quietly, nobody would find this base any more.
	pub(crate) fn load(file: &Path) -> Result<Settings, String> {
		let text = match std::fs::read_to_string(file) {
			Ok(text) => text,
			Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
				return Ok(Settings {
					key: Key::new(),
					projects: Vec::new(),
					stopped: Vec::new(),
					words: BTreeMap::new(),
				})
			}
			Err(e) => {
				return Err(format!(
					"The settings for receiving cannot be read: {e}"
				))
			}
		};
		let saved: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
		let key = saved["key"].as_str().and_then(Key::read).ok_or_else(|| {
			format!("The settings for receiving are damaged. Bring back {} from a copy, or delete it; then everyone needs a new key from the base", file.display())
		})?;
		let list = |name: &str| {
			let list = saved[name].as_array().into_iter().flatten();
			list.filter_map(|p| p.as_str().map(str::to_string)).collect()
		};
		let words = serde_json::from_value(saved["words"].clone()).unwrap_or_default();
		Ok(Settings { key, projects: list("projects"), stopped: list("stopped"), words })
	}

	/// Change what is kept, one program at a time: Enter and the Receive
	/// window both do.
	pub(crate) fn change(
		file: &Path,
		change: impl FnOnce(&mut Settings),
	) -> Result<Settings, String> {
		let _turn = turn(file)?;
		let mut settings = Settings::load(file)?;
		change(&mut settings);
		settings.save(file)?;
		Ok(settings)
	}

	/// Whole or not at all, and readable by this user only: the key is in it.
	fn save(&self, file: &Path) -> Result<(), String> {
		let text = serde_json::json!({
			"key": self.key.secret(),
			"projects": self.projects,
			"stopped": self.stopped,
			"words": self.words,
		});
		let folder = file.parent().unwrap_or(Path::new("."));
		let write = || -> std::io::Result<()> {
			std::fs::create_dir_all(folder)?;
			let new = tempfile::NamedTempFile::new_in(folder)?;
			std::fs::write(new.path(), text.to_string())?;
			new.persist(file)?;
			Ok(())
		};
		write().map_err(|e| format!("The settings for receiving could not be saved: {e}"))
	}

	/// Remember whether this project receives; if not, forget it.
	pub(crate) fn remember(&mut self, project: &str, receives: bool) {
		self.projects.retain(|p| p != project);
		self.stopped.retain(|p| p != project);
		if receives {
			self.projects.push(project.to_string());
		} else {
			self.words.remove(project);
		}
	}

	/// It stays in the list of the Receive window.
	pub(crate) fn stop(&mut self, project: &str) {
		self.projects.retain(|p| p != project);
		self.stopped.retain(|p| p != project);
		self.stopped.push(project.to_string());
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_key_lasts_and_damage_is_said() {
		let dir = tempfile::tempdir().unwrap();
		let file = dir.path().join("clinics.json");
		let mut settings = Settings::load(&file).unwrap();
		settings.remember("a", true);
		settings.remember("b", true);
		settings.remember("a", false);
		settings.save(&file).unwrap();
		let again = Settings::load(&file).unwrap();
		assert!(again.key == settings.key);
		assert_eq!(again.projects, ["b"]);
		std::fs::write(&file, "{").unwrap();
		assert!(Settings::load(&file).is_err());
	}
}
