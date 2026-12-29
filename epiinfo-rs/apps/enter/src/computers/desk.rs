//! Receiving for several projects at one time. Each project has its own key;
//! the word in the key says which project a guest may reach. One program at
//! a time does this, because the base has one address: the Receive window.

use super::key::{read_pass, Invitation, PASS};
use super::line::{Door, Doors};
use crate::computers::settings::Settings;
use crate::phone::far::{Far, Leads, Reach};
use crate::phone::server::random_hex;
use crate::tr;
use epi_data::project::base::local_addresses;
use epi_data::project::offline::Arrived;
use epi_data::project::Project;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

/// News that is listed; older ones are only counted.
const LISTED: usize = 200;
/// How often the files are looked at: is each still there, with its key?
const CHECK: Duration = Duration::from_secs(10);

/// News of one project.
pub type News = (PathBuf, Arrived);

/// A project in the Receive window.
pub struct Row {
	pub path: String,
	pub state: State,
	/// Records that came since the window was opened.
	pub records: usize,
	/// Records that wait for a decision in Enter.
	pub check: usize,
}

/// A project that was not added: it has the key of a listed one.
#[derive(Debug, PartialEq)]
pub struct Clash {
	pub path: String,
	pub other: String,
}

pub enum State {
	/// Others can send, with this key.
	On(String),
	Stopped,
	/// It should receive but cannot, and why.
	Failed(String),
}

impl Row {
	pub fn name(&self) -> String {
		let name = Path::new(&self.path).file_stem().unwrap_or_default();
		name.to_string_lossy().into_owned()
	}
}

/// What happened, for the list in the window.
pub struct Line {
	pub time: String,
	pub project: String,
	pub text: String,
}

pub struct Desk {
	settings: PathBuf,
	reach: Reach,
	wake: Arc<dyn Fn() + Send + Sync>,
	far: Option<Far>,
	doors: Doors,
	tell: Sender<News>,
	came: Receiver<News>,
	pub rows: Vec<Row>,
	/// The newest first.
	pub news: Vec<Line>,
	/// The settings file as it was last read.
	seen: Option<SystemTime>,
	checked: Instant,
	/// A project stopped receiving by itself: the window calls for a look.
	pub alarm: bool,
	pub clash: Option<Clash>,
	/// What concerns no single project.
	pub error: Option<String>,
}

impl Desk {
	pub fn new(settings: PathBuf, reach: Reach, wake: Arc<dyn Fn() + Send + Sync>) -> Desk {
		let (tell, came) = channel();
		Desk {
			settings,
			reach,
			wake,
			far: None,
			doors: Doors::default(),
			tell,
			came,
			rows: Vec::new(),
			news: Vec::new(),
			seen: None,
			checked: Instant::now(),
			alarm: false,
			clash: None,
			error: None,
		}
	}

	/// Take in what came, and what Enter asked for in the settings.
	pub fn update(&mut self) {
		let news: Vec<News> = self.came.try_iter().collect();
		for (project, arrived) in news {
			self.note(&project, arrived);
		}
		let changed = std::fs::metadata(&self.settings).and_then(|m| m.modified()).ok();
		if changed != self.seen {
			self.seen = changed;
			self.read_settings();
		}
		if self.checked.elapsed() > CHECK {
			self.check();
		}
	}

	/// A file that was moved must not look as if it received, and one that
	/// is back receives again.
	pub(super) fn check(&mut self) {
		let settings = Settings::load(&self.settings);
		let paths: Vec<String> = self.rows.iter().map(|row| row.path.clone()).collect();
		for path in paths {
			let was_on = match &self.row(&path).state {
				State::On(key) => {
					if still_opens(&path, key) {
						self.count_checks(&path);
						continue;
					}
					true
				}
				State::Failed(_) => false,
				State::Stopped => continue,
			};
			match &settings {
				Ok(settings) => self.open(&path, false, settings),
				Err(why) => {
					self.row(&path).state = State::Failed(tr(why).to_string());
				}
			}
			let failed = |row: &Row| {
				row.path == path && matches!(row.state, State::Failed(_))
			};
			self.alarm |= was_on && self.rows.iter().any(failed);
		}
		self.close_unused();
		self.checked = Instant::now();
	}

	pub fn is_on(&self) -> bool {
		self.rows.iter().any(|row| matches!(row.state, State::On(_)))
	}

	/// Where the others knock, while something is received.
	pub fn port(&self) -> Option<u16> {
		let keys = self.rows.iter().filter_map(|row| match &row.state {
			State::On(key) => Invitation::read(key),
			_ => None,
		});
		keys.flat_map(|key| key.at).map(|at| at.port()).next()
	}

	fn read_settings(&mut self) {
		let settings = match Settings::load(&self.settings) {
			Ok(settings) => settings,
			Err(why) => return self.error = Some(tr(&why).to_string()),
		};
		self.error = None;
		let files = |list: &[String]| -> Vec<String> {
			// a project on a server is received by the Enter that has it open
			list.iter().filter(|p| !epi_data::db::is_url(p)).cloned().collect()
		};
		let (on, stopped) = (files(&settings.projects), files(&settings.stopped));
		self.rows.retain(|row| on.contains(&row.path) || stopped.contains(&row.path));
		for path in &stopped {
			self.row(path).state = State::Stopped;
		}
		for path in &on {
			if !matches!(self.row(path).state, State::On(_)) {
				self.open(path, false, &settings);
			}
		}
		self.close_unused();
	}

	/// The row of a project; a new one at the end when there is none.
	fn row(&mut self, path: &str) -> &mut Row {
		let at = self.rows.iter().position(|row| row.path == path).unwrap_or_else(|| {
			self.rows.push(Row {
				path: path.into(),
				state: State::Stopped,
				records: 0,
				check: 0,
			});
			self.rows.len() - 1
		});
		&mut self.rows[at]
	}

	/// Receive for this project from now on, also the next time.
	pub fn start(&mut self, path: &str) {
		// the same file may be in the list by another way
		let path = &self
			.rows
			.iter()
			.find(|row| same_file(&row.path, path))
			.map_or_else(|| path.to_string(), |row| row.path.clone());
		self.keep(|settings| settings.remember(path, true));
	}

	/// Others are not answered any more; the project stays in the list.
	pub fn stop(&mut self, path: &str) {
		self.keep(|settings| settings.stop(path));
	}

	/// Out of the list. The project itself stays as it is.
	pub fn remove(&mut self, path: &str) {
		self.keep(|settings| settings.remember(path, false));
	}

	/// Those who have the old key are not let in any more.
	pub fn renew(&mut self, path: &str) {
		let listed = Settings::change(&self.settings, |s| s.remember(path, true));
		match listed {
			Ok(settings) => {
				self.open(path, true, &settings);
				self.close_unused();
				let row = self.row(path);
				if let State::Failed(why) = &row.state {
					// it must not start again by itself with the old key
					let why = why.clone();
					self.stop(path);
					self.error = Some(why);
				}
			}
			Err(why) => self.error = Some(tr(&why).to_string()),
		}
	}

	/// Change the settings, then do as they say.
	fn keep(&mut self, change: impl FnOnce(&mut Settings)) {
		match Settings::change(&self.settings, change) {
			Ok(_) => self.read_settings(),
			Err(why) => self.error = Some(tr(&why).to_string()),
		}
	}

	/// Let guests in to this project. A new key is made when it has none, or
	/// when `new_key` asks for one.
	fn open(&mut self, path: &str, new_key: bool, settings: &Settings) {
		if !new_key {
			if let Some(other) = self.same_word(path, settings) {
				return self.refuse(path, other);
			}
		}
		let state = match self.let_in(path, new_key, settings) {
			Ok(key) => State::On(key),
			Err(why) => State::Failed(tr(&why).to_string()),
		};
		self.row(path).state = state;
		self.count_checks(path);
	}

	fn let_in(
		&mut self,
		path: &str,
		new_key: bool,
		settings: &Settings,
	) -> Result<String, String> {
		let file = place(path);
		if !file.is_file() {
			return Err("The file is not there. Was it moved or renamed?".into());
		}
		let project = Project::open(&file).map_err(|e| e.to_string())?;
		if project.offline_source().map_err(|e| e.to_string())?.is_some() {
			return Err("This is a copy for sending records. A base needs a project of its own.".into());
		}
		let known = project.line_pass().map_err(|e| e.to_string())?;
		let pass = match known.filter(|pass| !new_key && read_pass(pass).is_some()) {
			Some(pass) => pass,
			None => {
				let pass = random_hex(PASS)?;
				project.set_line_pass(&pass).map_err(|e| e.to_string())?;
				pass
			}
		};
		let (public, port) = (settings.key.public(), settings.key.port());
		let key = Invitation::new(&public, &pass, &local_addresses(), port)
			.ok_or("The key could not be made")?;
		if self.far.is_none() {
			let leads = Leads::Computers(self.doors.clone());
			let far = Far::start(&settings.key, leads, self.reach).map_err(|why| {
				eprintln!("{why}");
				"Receiving could not start. Is another program using this computer's place on the network? Close it, then try again."
			})?;
			self.far = Some(far);
		}
		self.doors.open(Door {
			project: file,
			pass: key.pass,
			tell: self.tell.clone(),
			wake: self.wake.clone(),
		});
		if settings.words.get(path) != Some(&pass) {
			Settings::change(&self.settings, |s| {
				s.words.insert(path.into(), pass);
			})?;
		}
		Ok(key.text())
	}

	/// The name of another listed project with the same word, also a stopped
	/// one: a copied file brings its word with it, and records for the one
	/// must not end in the other.
	fn same_word(&self, path: &str, settings: &Settings) -> Option<String> {
		let pass = word(path)?;
		let others = self.rows.iter().filter(|row| !same_file(&row.path, path));
		let mut same = others.filter(|row| {
			let now = word(&row.path);
			now.as_ref().or(settings.words.get(&row.path)) == Some(&pass)
		});
		same.next().map(Row::name)
	}

	/// Not in the list, so that it can never stand in the way of the other.
	fn refuse(&mut self, path: &str, other: String) {
		let forgotten = Settings::change(&self.settings, |s| s.remember(path, false));
		if let Err(why) = forgotten {
			self.error = Some(tr(&why).to_string());
		}
		self.rows.retain(|row| row.path != path);
		self.clash = Some(Clash { path: path.into(), other });
		self.alarm = true;
	}

	/// Close the doors of projects that do not receive, and the line when
	/// none is left.
	fn close_unused(&mut self) {
		let rows = &self.rows;
		self.doors.keep(|project| {
			rows.iter().any(|row| {
				matches!(row.state, State::On(_)) && place(&row.path) == project
			})
		});
		if !self.is_on() {
			self.far = None;
		}
	}

	fn note(&mut self, project: &Path, arrived: Arrived) {
		let of = |row: &&mut Row| place(&row.path) == project;
		let Some(row) = self.rows.iter_mut().find(of) else { return };
		let path = row.path.clone();
		let text = match arrived {
			Arrived::FormTaken(form) => {
				tr("{form} was taken by another computer").replace("{form}", &form)
			}
			Arrived::Records { from, counts } => {
				row.records += counts.new + counts.changed;
				tr("{place}: {new} new, {changed} changed, {check} to check")
					.replace("{place}", &from)
					.replace("{new}", &counts.new.to_string())
					.replace("{changed}", &counts.changed.to_string())
					.replace("{check}", &counts.conflicts.to_string())
			}
		};
		let now = epi_data::DateTime::local_now().time();
		let time = format!("{:02}:{:02}", now.0, now.1);
		self.news.insert(0, Line { time, project: row.name(), text });
		self.news.truncate(LISTED);
		self.count_checks(&path);
	}

	/// How many records wait for a decision; as before when it cannot be read.
	pub fn count_checks(&mut self, path: &str) {
		let count = Project::open(&place(path)).and_then(|p| p.conflict_count());
		match count {
			Ok(count) => self.row(path).check = count,
			Err(why) => eprintln!("{path}: records to check were not counted: {why}"),
		}
	}
}

/// The file a written path means, as Enter opens it.
fn place(path: &str) -> PathBuf {
	epi_data::resolve(Path::new(""), path)
}

/// The word a project file has now.
fn word(path: &str) -> Option<String> {
	let file = place(path);
	// opening a file that is not there would make one
	let project = file.is_file().then(|| Project::open(&file).ok()).flatten()?;
	project.line_pass().ok().flatten()
}

fn still_opens(path: &str, key: &str) -> bool {
	let pass = word(path).and_then(|word| read_pass(&word));
	pass.is_some() && pass == Invitation::read(key).map(|key| key.pass)
}

/// Whether two paths lead to one file.
pub fn same_file(a: &str, b: &str) -> bool {
	let real = |path: &str| std::fs::canonicalize(place(path)).ok();
	a == b || real(a).is_some_and(|a| Some(a) == real(b))
}

/// Held while the Receive window is open; the system gives it back when the
/// program ends in any way.
pub struct Only(#[allow(dead_code)] File);

impl Only {
	/// None when another Receive window is open.
	pub fn take(settings: &Path) -> Result<Option<Only>, String> {
		// Enter looks at the lock for a moment now and then: try again
		for _ in 0..5 {
			let file =
				lock_file(settings, "receiving.lock").map_err(|e| e.to_string())?;
			match file.try_lock() {
				Ok(()) => return Ok(Some(Only(file))),
				Err(std::fs::TryLockError::WouldBlock) => {}
				Err(std::fs::TryLockError::Error(e)) => return Err(e.to_string()),
			}
			std::thread::sleep(std::time::Duration::from_millis(50));
		}
		Ok(None)
	}

	/// Whether a Receive window is open.
	pub fn is_held(settings: &Path) -> bool {
		let Ok(file) = lock_file(settings, "receiving.lock") else { return false };
		matches!(file.try_lock_shared(), Err(std::fs::TryLockError::WouldBlock))
	}
}

/// Wait for the turn to change the settings; it ends when this is dropped.
pub fn turn(settings: &Path) -> Result<File, String> {
	let file = lock_file(settings, "clinics.lock").map_err(|e| e.to_string())?;
	file.lock().map_err(|e| e.to_string())?;
	Ok(file)
}

fn lock_file(settings: &Path, name: &str) -> std::io::Result<File> {
	if let Some(folder) = settings.parent() {
		std::fs::create_dir_all(folder)?;
	}
	let file = settings.with_file_name(name);
	File::options().create(true).truncate(false).write(true).read(true).open(file)
}

/// The file whose change asks an open Receive window to come to the front.
pub fn call_file(settings: &Path) -> PathBuf {
	settings.with_file_name("receiving.show")
}

#[cfg(test)]
mod tests {
	use super::*;

	fn project(dir: &Path, name: &str) -> String {
		let path = dir.join(format!("{name}.db"));
		Project::create(&path, name).unwrap().add_form("Cases").unwrap();
		path.display().to_string()
	}

	fn desk(dir: &Path) -> Desk {
		Desk::new(dir.join("clinics.json"), Reach::Here, Arc::new(|| {}))
	}

	fn key(desk: &Desk, path: &str) -> Option<String> {
		match &desk.rows.iter().find(|row| row.path == path)?.state {
			State::On(key) => Some(key.clone()),
			State::Stopped | State::Failed(_) => None,
		}
	}

	#[test]
	fn each_project_has_its_own_key_and_keeps_it() {
		let dir = tempfile::tempdir().unwrap();
		let (a, b) = (project(dir.path(), "a"), project(dir.path(), "b"));
		let mut one = desk(dir.path());
		one.start(&a);
		one.start(&b);
		let keys = (key(&one, &a).unwrap(), key(&one, &b).unwrap());
		assert_ne!(keys.0, keys.1);
		one.stop(&b);
		assert!(key(&one, &b).is_none() && one.is_on());
		drop(one);
		let mut next = desk(dir.path());
		next.update();
		assert_eq!(key(&next, &a), Some(keys.0.clone()));
		assert!(matches!(next.rows[0].state, State::Stopped), "b is still listed");
		next.start(&b);
		assert_eq!(key(&next, &b), Some(keys.1));
		next.renew(&a);
		assert_ne!(key(&next, &a), Some(keys.0));
		next.remove(&a);
		next.remove(&b);
		assert!(next.rows.is_empty() && next.far.is_none());
	}

	/// Two files with one key: records would go to the wrong one.
	#[test]
	fn a_copied_project_needs_a_key_of_its_own() {
		let dir = tempfile::tempdir().unwrap();
		let a = project(dir.path(), "a");
		let mut desk = desk(dir.path());
		desk.start(&a);
		let b = dir.path().join("b.db").display().to_string();
		std::fs::copy(&a, &b).unwrap();
		let first = key(&desk, &a);
		// not even while the first one is stopped
		for stopped in [false, true] {
			if stopped {
				desk.stop(&a);
			}
			desk.start(&b);
			assert!(key(&desk, &b).is_none() && desk.rows.len() == 1);
			let clash = Clash { path: b.clone(), other: "a".into() };
			assert_eq!(desk.clash.take(), Some(clash));
		}
		desk.start(&a);
		assert!(first.is_some() && key(&desk, &a) == first);
		desk.renew(&b);
		assert!(key(&desk, &b).is_some() && key(&desk, &b) != first);
		assert_eq!(key(&desk, &a), first);
		// both the next time too
		let mut next = self::desk(dir.path());
		drop(desk);
		next.update();
		assert_eq!(next.rows.len(), 2);
		assert!(next.is_on() && next.clash.is_none());
	}

	#[test]
	fn a_missing_file_is_said_and_the_others_go_on() {
		let dir = tempfile::tempdir().unwrap();
		let a = project(dir.path(), "a");
		let mut desk = desk(dir.path());
		desk.start("/not/there.db");
		desk.start(&a);
		assert!(matches!(desk.rows[0].state, State::Failed(_)));
		assert!(key(&desk, &a).is_some());
	}

	#[test]
	fn a_file_that_went_away_and_came_back() {
		let dir = tempfile::tempdir().unwrap();
		let a = project(dir.path(), "a");
		let mut desk = desk(dir.path());
		desk.start(&a);
		let first = key(&desk, &a);
		let away = dir.path().join("away.db");
		std::fs::rename(&a, &away).unwrap();
		desk.check();
		assert!(key(&desk, &a).is_none() && desk.alarm && desk.far.is_none());
		std::fs::rename(&away, &a).unwrap();
		desk.check();
		assert_eq!(key(&desk, &a), first);

		// a copy cannot take its place while it is away, also after a restart
		std::fs::rename(&a, &away).unwrap();
		drop(desk);
		let mut desk = self::desk(dir.path());
		desk.update();
		desk.start(&away.display().to_string());
		assert!(!desk.is_on() && desk.clash.is_some());
		// and a new key that could not be made does not bring back the old one
		desk.renew(&a);
		assert!(desk.error.is_some());
		std::fs::rename(&away, &a).unwrap();
		desk.check();
		assert!(!desk.is_on());
	}

	/// Settings of 0.7.1 have no list of stopped projects.
	#[test]
	fn receiving_goes_on_after_the_update() {
		let dir = tempfile::tempdir().unwrap();
		let a = project(dir.path(), "a");
		let word = "00112233445566778899aabbccddeeff";
		Project::open(Path::new(&a)).unwrap().set_line_pass(word).unwrap();
		let secret = crate::phone::far::Key::new();
		let old = serde_json::json!({ "key": secret.secret(), "projects": [a] });
		std::fs::write(dir.path().join("clinics.json"), old.to_string()).unwrap();
		let mut desk = desk(dir.path());
		desk.update();
		let to = Invitation::read(&key(&desk, &a).unwrap()).unwrap();
		assert_eq!(
			(to.base.to_string(), to.pass),
			(secret.public(), read_pass(word).unwrap())
		);
	}

	/// Enter and the Receive window write at the same time.
	#[test]
	fn no_change_of_the_settings_is_lost() {
		let dir = tempfile::tempdir().unwrap();
		let file = dir.path().join("clinics.json");
		let place = &file;
		let add = move |i: usize| {
			Settings::change(place, |s| s.remember(&i.to_string(), true)).unwrap();
		};
		std::thread::scope(|all| {
			(0..8).for_each(|i| drop(all.spawn(move || add(i))));
		});
		assert_eq!(Settings::load(&file).unwrap().projects.len(), 8);
	}

	/// What Enter writes is seen without a new start.
	#[test]
	fn a_project_added_by_enter_is_received() {
		let dir = tempfile::tempdir().unwrap();
		let a = project(dir.path(), "a");
		let mut desk = desk(dir.path());
		desk.update();
		assert!(desk.rows.is_empty());
		let file = dir.path().join("clinics.json");
		Settings::change(&file, |settings| settings.remember(&a, true)).unwrap();
		desk.update();
		assert!(key(&desk, &a).is_some());
	}

	#[test]
	fn one_receive_window_at_a_time() {
		let dir = tempfile::tempdir().unwrap();
		let settings = dir.path().join("clinics.json");
		assert!(!Only::is_held(&settings));
		let first = Only::take(&settings).unwrap();
		assert!(first.is_some() && Only::is_held(&settings));
		assert!(Only::take(&settings).unwrap().is_none());
		drop(first);
		assert!(!Only::is_held(&settings));
	}
}
