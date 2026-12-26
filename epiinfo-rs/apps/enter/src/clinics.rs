//! The base receives from clinics on any network while its shared project is
//! open: the switch, and what is kept for the next day.

use super::*;
use crate::clinic_line::{words, Gate};
use crate::phone::far::{Far, Key, Leads, Reach};
use crate::phone::server::random_hex;
use epi_data::project::base::{is_local_host, local_addresses};
use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr};

/// The base's receiving end, and the project it receives for.
pub(super) struct Receiving {
	far: Far,
	project: String,
}

/// Kept in the settings folder: the key clinic files name, and the projects
/// that receive as soon as they are opened.
pub(super) struct Settings {
	pub(super) key: Key,
	pub(super) projects: Vec<String>,
	/// Listed in the Receive window, but not receiving now.
	pub(super) stopped: Vec<String>,
	/// The word each listed project had last: a copy is noticed also while
	/// the first file is away.
	pub(super) words: BTreeMap<String, String>,
}

impl Settings {
	pub(super) fn file() -> Result<PathBuf, String> {
		if cfg!(test) {
			// tests stay out of the user's own settings
			let name = format!("epi-enter-test-{}", std::process::id());
			return Ok(std::env::temp_dir().join(name).join("clinics.json"));
		}
		let dir = epi_data::files::settings_dir().ok_or("There is no settings folder")?;
		Ok(dir.join("clinics.json"))
	}

	/// A new key only when there is no file. A damaged one is an error: with
	/// a new key made quietly, no clinic would find this base any more.
	pub(super) fn load(file: &Path) -> Result<Settings, String> {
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
			format!("The settings for receiving are damaged. Bring back {} from a copy, or delete it; then everyone needs a new file from the base", file.display())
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
	pub(super) fn change(
		file: &Path,
		change: impl FnOnce(&mut Settings),
	) -> Result<Settings, String> {
		let _turn = crate::computers::desk::turn(file)?;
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
	pub(super) fn remember(&mut self, project: &str, receives: bool) {
		self.projects.retain(|p| p != project);
		self.stopped.retain(|p| p != project);
		if receives {
			self.projects.push(project.to_string());
		} else {
			self.words.remove(project);
		}
	}

	/// It stays in the list of the Receive window.
	pub(super) fn stop(&mut self, project: &str) {
		self.projects.retain(|p| p != project);
		self.stopped.retain(|p| p != project);
		self.stopped.push(project.to_string());
	}
}

/// The server's place on this computer; None when it is another computer.
fn own_server(address: &str) -> Option<SocketAddr> {
	let place = address.split_once("://")?.1.split(['/', '?']).next()?;
	let place = place.rsplit_once('@').map_or(place, |(_, place)| place);
	let (host, port) = place.rsplit_once(':').unwrap_or((place, "5432"));
	let port = port.parse().ok()?;
	is_local_host(host).then(|| (Ipv4Addr::LOCALHOST, port).into())
}

impl App {
	/// Whether clinics could come in over the line: the project is on a
	/// server on this computer.
	pub(super) fn can_receive(&self) -> bool {
		own_server(&self.path).is_some()
	}

	/// The words a clinic file needs to find this base from any network.
	pub(super) fn words_for_clinics(&self) -> Result<String, String> {
		let settings = Settings::change(&Settings::file()?, |_| {})?;
		let addresses: Vec<_> = local_addresses().into_iter().take(3).collect();
		Ok(words(&settings.key, &addresses))
	}

	/// The switch in the base's bar, and how the line is. A project that
	/// received before does so again when it is opened.
	pub(super) fn receive_bar(&mut self, ui: &mut egui::Ui) {
		if !self.can_receive() {
			return;
		}
		if self.clinics_asked.as_ref() != Some(&self.path) {
			self.clinics_asked = Some(self.path.clone());
			self.clinics = None;
			let saved = Settings::file().and_then(|file| Settings::load(&file));
			if saved.is_ok_and(|s| s.projects.contains(&self.path)) {
				self.receive_from_clinics(true);
			}
		}
		let mut on = self.clinics.is_some();
		let text = tr("Receive from others on any network");
		if ui.checkbox(&mut on, text).changed() {
			self.receive_from_clinics(on);
		}
		let Some(receiving) = &self.clinics else { return };
		// nothing else wakes the window when this changes
		ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
		let state = if receiving.far.online() {
			tr("Ready. Computers connected now: {n}")
				.replace("{n}", &receiving.far.guests().to_string())
		} else {
			tr("Looking for the internet…").to_string()
		};
		ui.label(egui::RichText::new(state).weak());
	}

	/// Start or stop, and remember it for the next time.
	pub(super) fn receive_from_clinics(&mut self, on: bool) {
		self.clinics = None;
		let result = if on { self.start_receiving() } else { Ok(()) };
		let result = result.and_then(|()| {
			let file = Settings::file()?;
			Settings::change(&file, |s| s.remember(&self.path, on)).map(|_| ())
		});
		if let Err(why) = result {
			self.notice = Some(tr(&why).to_string());
		}
	}

	fn start_receiving(&mut self) -> Result<(), String> {
		let file = Settings::file()?;
		// clinic files name this key: it must last before anyone uses it
		let settings = Settings::change(&file, |_| {})?;
		let gate = self.gate()?;
		let far = Far::start(&settings.key, Leads::Clinics(gate), Reach::Internet);
		let far = far.map_err(|why| {
			if !crate::computers::desk::Only::is_held(&file) {
				return why;
			}
			eprintln!("{why}");
			"The Receive window is receiving for other projects. This computer can do one of the two at a time: stop them there first.".into()
		})?;
		self.clinics = Some(Receiving { far, project: self.path.clone() });
		Ok(())
	}

	/// Who may come in: the clinic login, to this database only, and only
	/// when PostgreSQL asks for its password.
	pub(super) fn gate(&self) -> Result<Gate, String> {
		let entry = self.entry.as_ref().ok_or("No project is open")?;
		let server = own_server(&self.path).ok_or("The server is not on this computer")?;
		let (user, database) =
			entry.project.clinic_sign_in().map_err(|e| e.to_string())?.ok_or(
				"This shared project was not set up as a base for other computers.",
			)?;
		if entry.project.check_clinic_password(&random_hex(16)?).is_ok() {
			return Err("PostgreSQL on this computer lets others in with any password. In pg_hba.conf, change trust to scram-sha-256 and reload PostgreSQL. Then receive from others.".into());
		}
		Ok(Gate { server, user, database })
	}

	/// Another project is open now: stop receiving for the old one.
	pub(super) fn check_receiving(&mut self) {
		if self.clinics.as_ref().is_some_and(|r| r.project != self.path) {
			self.clinics = None;
			self.clinics_asked = None;
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_a_server_on_this_computer_receives() {
		let place = |address: &str| own_server(address).map(|a| a.port());
		assert_eq!(
			place("postgresql://me@localhost:5433/survey?sslmode=disable"),
			Some(5433)
		);
		assert_eq!(place("postgresql://127.0.0.1/survey"), Some(5432));
		assert_eq!(place("postgresql://me@10.0.0.5:5432/survey"), None);
		assert_eq!(place("/home/me/survey.db"), None);
	}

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
