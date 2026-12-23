// a window program on Windows: no console window beside it
#![cfg_attr(windows, windows_subsystem = "windows")]
//! Epi Info Enter, rebuilt in Rust with egui: simple, fast data entry.
//!
//! Open a project (.db), pick a form, type. One clean column per page;
//! Tab moves between fields; moving to another record saves this one.
//! Keys: Ctrl+S save, Ctrl+N new record, Page Up / Page Down previous /
//! next record. Errors show in red under their field and stop the save.
//! What is entered reads straight into Analysis (READ {file.db}:Form).
//!
//!   epi-enter [project.db] [--form NAME] [--page N] [--design | --tab-order] [--theme light|dark] [--screenshot out.png]

use eframe::egui;
use epi_data::project::{comment_code, FieldType, Project};
use epi_ui::icons::{self, Icon};
use epi_ui::lang::tr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

mod base_setup;
mod canvas;
mod checkcode;
mod checkcode_commands;
mod checkcode_edit;
mod checkcode_window;
mod clinic;
mod design;
mod dictionary;
mod ei7_template;
mod find;
mod growth;
mod list_import;
mod model;
mod offline;
mod package_export;
mod pin;
mod preview;
mod printform;
mod record_import;
mod recovery;
mod templates;
use design::{Action, Ask, Designer};
use model::{Entry, Position};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
	Enter,
	Design,
}

/// One choice's effect in a line: totals, and the forms that change.
fn merge_counts(r: &epi_data::project::MergeReport) -> String {
	let sum = |f: fn(&epi_data::project::FormMerge) -> usize| {
		r.forms.iter().map(f).sum::<usize>()
	};
	let (added, updated, kept) = (sum(|f| f.added), sum(|f| f.updated), sum(|f| f.kept));
	let clashes = sum(|f| f.clashes.len());
	if added + updated + clashes == 0 {
		return format!("Nothing new: all {kept} records are already here.");
	}
	let forms: Vec<&str> =
		r.forms.iter()
			.filter(|f| f.added + f.updated > 0)
			.map(|f| f.form.as_str())
			.collect();
	let mut s = format!("{added} added, {updated} updated, {kept} left as they are");
	if !forms.is_empty() {
		s += &format!(" (in {})", forms.join(", "));
	}
	if clashes > 0 {
		s += &format!("; {clashes} not brought in, their ID is already used here");
	}
	s + "."
}

/// A template file: ours (.json) or Epi Info 7's (.xml, with its check
/// code and notes on what could not come over).
fn read_template(p: &Path) -> Result<ei7_template::Ei7Template, String> {
	let text = std::fs::read_to_string(p).map_err(|x| x.to_string())?;
	if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("xml")) {
		let stem =
			p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
		return ei7_template::read(&text, &stem);
	}
	Ok(ei7_template::Ei7Template {
		template: templates::Template::from_json(&text)?,
		..Default::default()
	})
}

/// An EI7 template's check code goes on below the form's own (it runs in
/// Enter, and the Check Code window shows it); then what was left out.
fn keep_ei7_code(e: &mut model::Entry, t: &ei7_template::Ei7Template) -> String {
	let mut note = String::new();
	if !t.check_code.trim().is_empty() {
		// the form's own code must be read first: writing without it would lose it
		let added = e.project.foreign_check_code(&e.form).and_then(|code| {
			let joined = format!("{}\n{}", code.trim_end(), t.check_code);
			e.project.write_foreign_check_code(&e.form, joined.trim_start())?;
			e.reload()
		});
		note = match added {
			Ok(()) => ". Its check code was added".into(),
			Err(err) => format!(". Its check code could not be added: {err}"),
		};
	}
	if !t.notes.is_empty() {
		note.push_str(&format!(". {}", t.notes.join(" ")));
	}
	note
}

/// The form that opens this visit form, with the child's values.
fn child_of_visit(e: &Entry, parent: &str) -> Result<(epi_data::project::Form, model::Buffer), String> {
	let opens = |f: &epi_data::project::Form| {
		f.fields.iter().any(|x| x.def.related.as_deref() == Some(e.form.name.as_str()))
	};
	for name in e.project.form_names().map_err(|x| x.to_string())? {
		let form = e.project.form(&name).map_err(|x| x.to_string())?;
		if opens(&form) {
			let values = model::load(&e.project, &form, parent).map_err(|x| x.to_string())?;
			return Ok((form, values));
		}
	}
	Err("the child's form was not found".into())
}

/// The related form that holds this child's visits, if there is one.
fn visit_form(e: &Entry) -> Result<Option<epi_data::project::Form>, String> {
	for name in e.form.fields.iter().filter_map(|f| f.def.related.as_deref()) {
		let form = e.project.form(name).map_err(|x| x.to_string())?;
		if growth::fits(&form) {
			return Ok(Some(form));
		}
	}
	Ok(None)
}

/// Bring in records: the copy and what each choice would do.
struct MergeAsk {
	path: PathBuf,
	both: epi_data::project::MergeReport,
	new_only: epi_data::project::MergeReport,
	update: bool,
}

struct App {
	path: String,
	open_path: String,
	forms: Vec<String>,
	/// Existing projects offered on Enter's start page.
	recent: Vec<PathBuf>,
	entry: Option<Entry>,
	entry_zoom: Option<f32>,
	status: String,
	mode: Mode,
	designer: Designer,
	/// Find records, open in place of the form page.
	find: Option<find::FindView>,
	/// A record left unsaved last time, offered back.
	offer: Option<recovery::Pending>,
	/// Keep a recovery copy of unsaved typing (off for screenshots/tests).
	recover_on: bool,
	pin: Option<pin::Picker>,
	/// What the recovery copy last held.
	kept: Option<Vec<String>>,
	/// Check code: the form, record and page last seen; the field with the
	/// cursor; the values last seen; messages waiting to be shown.
	cc_key: Option<(u64, usize)>,
	cc_focus: Option<usize>,
	/// The form whose Form Before last ran.
	cc_form_seen: Option<u64>,
	cc_choice: Option<usize>,
	running: Option<std::process::Child>,
	duplicates: Vec<find::Hit>,
	cc_dialogs: Vec<(String, String)>,
	/// The answer being typed for a check-code DIALOG question.
	cc_answer: String,
	/// A GOTO waiting until the message before it is acknowledged.
	cc_goto: Option<String>,
	/// The field a GOTO sent the cursor to, until the cursor is in it (only
	/// then can it be "left" again and run its After).
	cc_wait: Option<usize>,
	/// The frame a message appeared in (its key press must not close it).
	cc_dialog_frame: u64,
	/// After a failed save: the first field with a problem, to show and focus.
	jump: Option<usize>,
	/// A permanent removal waiting for Yes.
	confirm: Option<Confirm>,
	/// Leaving a record with unsaved changes: ask Save / Don't save / Cancel.
	leaving: Option<Leave>,
	/// Just imported (original, copy): said plainly until closed.
	imported: Option<(PathBuf, PathBuf)>,
	/// A result to read and close (backup, records brought in, export).
	notice: Option<String>,
	/// Days since the project's last backup (None: never), for the reminder;
	/// checked when a project opens and after a backup.
	backup_age: Option<Option<i64>>,
	/// For a project with no forms: the new form's name.
	first_form: String,
	/// A shared project on a PostgreSQL server: the connect form.
	server: Server,
	base_setup: Option<base_setup::SetupDialog>,
	/// The password for the server project open now (kept only in memory,
	/// never shown or saved).
	secret: Option<String>,
	/// A project open without forms (offered "New form").
	pending: Option<Project>,
	/// Import: the old project (.mdb) and its problem, if any.
	import_from: String,
	import_error: Option<String>,
	record_import: Option<record_import::RecordImport>,
	offline: offline::Offline,
	/// Bring in records: what each choice would do, before anything changes.
	merge_ask: Option<MergeAsk>,
	/// Package for transport: its window, also while the save window is open.
	package_export: Option<package_export::PackageExport>,
	shot: Option<Screenshot>,
	/// The system's Open / Save window.
	files: epi_ui::files::FileWindow,
	/// Related forms opened from parent records, outermost first: where to
	/// come back to (form, its parent filter, record, button text).
	trail: Vec<Back>,
}

/// Where a shared project lives.
#[derive(Default)]
struct Server {
	project_address: String,
	security: Option<epi_data::postgres_security::Mode>,
	certificate: Option<String>,
	host: String,
	port: String,
	database: String,
	user: String,
	password: String,
	error: Option<String>,
}

impl Server {
	/// The address without the password (shown, kept in the path box).
	fn url(&self) -> String {
		let address = self.base_url();
		let Ok(default) = epi_data::postgres_security::security(&address) else {
			return address;
		};
		let mode = if default.local {
			default.mode
		} else {
			self.security
				.filter(|mode| {
					default.tailscale || *mode != epi_data::postgres_security::Mode::Tailscale
				})
				.unwrap_or(default.mode)
		};
		epi_data::postgres_security::address_with_security(
			&address,
			mode,
			self.certificate
				.as_deref()
				.filter(|_| mode == epi_data::postgres_security::Mode::VerifyFull),
		)
	}

	fn base_url(&self) -> String {
		let host = self.host.trim();
		let port = self.port.trim();
		let user = self.user.trim();
		let at = if user.is_empty() { String::new() } else { format!("{user}@") };
		let host = host.strip_prefix('/').map_or_else(
			|| {
				if host.parse::<std::net::Ipv6Addr>().is_ok() {
					format!("[{host}]")
				} else {
					host.to_owned()
				}
			},
			|path| format!("%2F{}", path.replace('/', "%2F")),
		);
		let hp = match (host.is_empty(), port.is_empty()) {
			(true, _) => String::new(),
			(false, true) => host,
			(false, false) => format!("{host}:{port}"),
		};
		format!("postgresql://{at}{hp}/{}", self.database.trim())
	}
}

/// An address with the password put in (percent-encoded).
fn with_password(url: &str, password: &str) -> String {
	let Some(i) = url.find("://") else { return url.to_string() };
	let (scheme, rest) = url.split_at(i + 3);
	let end = rest.find('/').unwrap_or(rest.len());
	let (auth, path) = rest.split_at(end);
	let enc: String = password
		.bytes()
		.map(|b| {
			if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
				(b as char).to_string()
			} else {
				format!("%{b:02X}")
			}
		})
		.collect();
	match auth.split_once('@') {
		Some((user, host)) => {
			format!(
				"{scheme}{}:{enc}@{host}{path}",
				user.split(':').next().unwrap_or(user)
			)
		}
		None => {
			let user = std::env::var("USER")
				.or_else(|_| std::env::var("USERNAME"))
				.unwrap_or_default();
			format!("{scheme}{user}:{enc}@{auth}{path}")
		}
	}
}

struct Back {
	form: String,
	parent: Option<String>,
	record: String,
	title: String,
}

/// Where the person is going when they leave a record that is not saved.
#[derive(Debug, Clone, PartialEq)]
enum Leave {
	/// Another tool for this form (Dashboard, Map, Line list): its name and arguments.
	Open(String, Vec<String>),
	/// The Form Designer.
	Design,
}

/// What a confirmation removes, for good.
#[derive(Debug, Clone, PartialEq)]
enum Confirm {
	Record,
	AllDeleted(usize),
	FieldData(i64, String, usize),
	Form(String),
	/// Closing with a field edit that cannot be saved yet (why).
	Unsaved(String),
}

impl Confirm {
	fn text(&self) -> String {
		match self {
			Confirm::Record => "Remove this record from the file for good? It cannot be restored.".into(),
			Confirm::AllDeleted(n) => format!("Remove the {n} record(s) marked deleted from the file for good? They cannot be restored."),
			Confirm::FieldData(_, name, n) => format!("Remove the field {name} and what was entered in it in {n} record(s)? This cannot be undone."),
			Confirm::Form(f) => format!("Remove the form {f} ({form}'s pages, fields and all its records)? This cannot be undone.", form = f),
			Confirm::Unsaved(why) => format!("The field you are editing is not saved: {why}. Close and lose this change?"),
		}
	}
}

struct Screenshot {
	path: PathBuf,
	frames: u32,
	requested: bool,
	done: Arc<AtomicBool>,
}

const DEMO: &str = "~/Documents/EpiInfo/demo.db";

/// A relative page offset from GOTO (`GOTO +1` / `GOTO -1`): the signed
/// number is added to the current 0-based page. Out of range stays put,
/// as CDC's next/previous page does at the first/last page.
fn goto_relative_page(pages: usize, current: usize, t: &str) -> Option<usize> {
	let n = match t.parse::<isize>() {
		Ok(n) if t.starts_with('+') || t.starts_with('-') => n,
		_ => return None,
	};
	let target = current as isize + n;
	(0..pages as isize).contains(&target).then_some(target as usize)
}

impl App {
	fn new(file: Option<String>, form: Option<String>, shot: Option<PathBuf>) -> App {
		let mut app = App {
			open_path: String::new(),
			path: file.clone().unwrap_or_default(),
			forms: Vec::new(),
			recent: epi_ui::recent::list(),
			entry: None,
			entry_zoom: epi_ui::settings::Defaults::load().enter_zoom,
			status: "Open a project (.db), import one, or try the demo project.".into(),
			mode: Mode::Enter,
			designer: Designer::default(),
			find: None,
			offer: None,
			recover_on: false,
			pin: None,
			kept: None,
			cc_key: None,
			cc_focus: None,
			cc_form_seen: None,
			cc_choice: None,
			running: None,
			duplicates: Vec::new(),
			cc_dialogs: Vec::new(),
			cc_answer: String::new(),
			cc_goto: None,
			cc_wait: None,
			cc_dialog_frame: 0,
			jump: None,
			confirm: None,
			leaving: None,
			imported: None,
			notice: None,
			backup_age: None,
			first_form: "Cases".into(),
			server: Server {
				host: "localhost".into(),
				port: "5432".into(),
				..Default::default()
			},
			base_setup: None,
			secret: None,
			pending: None,
			import_from: String::new(),
			import_error: None,
			record_import: None,
			offline: offline::Offline::default(),
			merge_ask: None,
			package_export: None,
			shot: shot.map(|path| Screenshot {
				path,
				frames: 0,
				requested: false,
				done: Arc::new(AtomicBool::new(false)),
			}),
			trail: Vec::new(),
			files: Default::default(),
		};
		if file.is_some() {
			app.open_project(form.as_deref());
		}
		app
	}

	fn resolved(&self) -> PathBuf {
		let p = epi_data::resolve(&std::env::current_dir().unwrap_or_default(), &self.path);
		match &self.secret {
			Some(pw) if epi_data::db::is_url(&self.path) && !pw.is_empty() => {
				PathBuf::from(with_password(&self.path, pw))
			}
			_ => p,
		}
	}

	fn open_project(&mut self, form: Option<&str>) {
		// an Epi Info 7 project: import a copy, then open that
		let ext = Path::new(self.path.trim()).extension().and_then(|e| e.to_str());
		if !epi_data::db::is_url(&self.path)
			&& ext.is_some_and(|e| {
				["mdb", "accdb", "prj"].contains(&e.to_ascii_lowercase().as_str())
			}) {
			self.import_from = self.path.trim().to_string();
			self.path.clone_from(&self.open_path);
			self.import_project();
			if let Some(e) = self.import_error.take() {
				self.status = e;
			}
			return;
		}
		// another project: check its last backup again
		self.backup_age = None;
		if !self.leave_design() {
			self.status = "Finish or discard the field being edited first.".into();
			return;
		}
		if !self.save_current() {
			self.path.clone_from(&self.open_path);
			return;
		}
		self.find = None;
		// an Epi Info 7 Access project (or its .prj) is brought in once, by Import
		let lower = self.path.trim().to_ascii_lowercase();
		if !epi_data::db::is_url(&self.path)
			&& (lower.ends_with(".mdb")
				|| lower.ends_with(".accdb") || lower.ends_with(".prj"))
		{
			self.import_from = self.path.clone();
			self.entry = None;
			self.status = "This is an Epi Info 7 project (.mdb, .accdb, .prj). Press Import to bring its forms and records in, once; then open the copy.".into();
			return;
		}
		self.trail.clear();
		self.pending = None;
		if epi_data::db::is_url(&self.path) {
			if let Some(password) =
				epi_data::postgres_security::uri_password(&self.path)
			{
				self.secret = Some(password);
			}
			self.path = epi_data::postgres_security::stored_address(&self.path);
		} else {
			self.secret = None;
		}
		self.offline = offline::Offline::default();
		match Project::open(&self.resolved()) {
			Ok(p) => {
				// tests leave the real recent list alone
				if !cfg!(test) {
					if epi_data::db::is_url(&self.path) {
						epi_ui::recent::add(Path::new(&self.path));
					} else {
						epi_ui::recent::add(&self.resolved());
					}
				}
				self.forms = match p.form_names() {
					Ok(forms) => forms,
					Err(err) => {
						self.entry = None;
						self.status = format!("The project's forms could not be listed: {err}");
						return;
					}
				};
				let pick = form
					.map(str::to_string)
					.or_else(|| self.forms.first().cloned());
				match pick {
					Some(f) => self.open_form_in(p, &f),
					None => {
						self.entry = None;
						self.pending = Some(p);
						self.status = "This project has no forms yet: make one below.".into();
					}
				}
			}
			Err(e) => {
				self.entry = None;
				self.status = e.to_string();
			}
		}
	}

	fn open_form_in(&mut self, p: Project, form: &str) {
		match Entry::open(p, form) {
			Ok(e) => {
				if self.open_path != self.path
					|| self.entry
						.as_ref()
						.is_none_or(|old| old.form.name != e.form.name)
				{
					self.designer = Designer {
						snap: self.designer.snap,
						grid: self.designer.grid,
						zoom: self.designer.zoom,
						new_project: self.designer.new_project.clone(),
						..Designer::default()
					};
				}
				self.open_path.clone_from(&self.path);
				self.status =
					format!("{}: {} records", e.form.name, e.records.len());
				self.entry = Some(e);
				self.offline = offline::Offline::default();
				self.refresh_offline();
			}
			Err(e) => self.status = e.to_string(),
		}
	}

	/// A related-form button: save this record, open the linked records.
	fn open_related(&mut self, field: usize) {
		if !self.cc_flush() {
			return;
		}
		let Some(e) = &mut self.entry else { return };
		let Some(f) = e.form.fields.get(field) else { return };
		let (target, title) = (
			f.def.related.clone().unwrap_or_default(),
			if f.def.prompt.is_empty() {
				f.def.name.clone()
			} else {
				f.def.prompt.clone()
			},
		);
		let gid = match e.save_for_link() {
			Ok(Some(g)) => g,
			Ok(None) => {
				self.status =
					"Not saved: fix the fields marked in red first.".into();
				return;
			}
			Err(err) => {
				self.status = format!("Could not save: {err}");
				return;
			}
		};
		let back = Back {
			form: e.form.name.clone(),
			parent: e.parent.clone(),
			record: gid.clone(),
			title: format!("{} {}", e.form.name, e.position_text().to_lowercase()),
		};
		let e = self.entry.take().unwrap();
		let globals = e.globals();
		let parent_values = e.parent_values();
		let project = e.project;
		match Entry::open_with(project, &target, Some(gid)) {
			Ok(mut child) => {
				child.inherit_parent(parent_values);
				child.adopt_globals(&globals);
				self.status = format!(
					"{title}: {} record(s) for this {}",
					child.records.len(),
					back.form
				);
				self.trail.push(back);
				self.entry = Some(child);
			}
			Err(err) => {
				self.status = format!("Could not open {target}: {err}");
				self.trail.clear();
				// reopen the parent so nothing is lost
				match Project::open(&self.resolved()) {
					Ok(p) => {
						self.open_form_in(p, &back.form);
						if let Some(pe) = &mut self.entry {
							pe.adopt_globals(&globals);
						}
					}
					Err(err) => self.status.push_str(&format!(
						". {} could not be opened again: {err}",
						back.form
					)),
				}
			}
		}
	}

	/// Back from a related form to the record that opened it.
	fn go_back(&mut self) {
		if !self.save_current() {
			return;
		}
		let (Some(b), Some(e)) = (self.trail.pop(), self.entry.take()) else { return };
		let globals = e.globals();
		match Entry::open_with(e.project, &b.form, b.parent) {
			Ok(mut p) => {
				let moved = p.go_to_id(&b.record);
				p.adopt_globals(&globals);
				self.status = match moved {
					Ok(_) => format!("Back to {}. {}", p.form.name, p.position_text()),
					Err(err) => format!(
						"Back to {}, but not to the record you left: {err}",
						p.form.name
					),
				};
				self.entry = Some(p);
			}
			Err(err) => self.status = format!("Could not go back: {err}"),
		}
	}

	/// Leave the Form Designer's current field: save it if it changed.
	/// false: it cannot be saved yet (the designer says why); stay.
	fn leave_design(&mut self) -> bool {
		match &mut self.entry {
			Some(e) if self.mode == Mode::Design => {
				design::leave(e, &mut self.designer)
			}
			_ => true,
		}
	}

	fn save_current(&mut self) -> bool {
		if !self.cc_flush() {
			return false;
		}
		if let Some(e) = &mut self.entry {
			match e.save() {
				Ok(true) => {
					// an old "Not saved: …" is no longer true
					if self.status.starts_with("Not saved")
						|| self.status.starts_with("Could not save")
					{
						self.status.clear();
					}
					self.refresh_offline();
					return true;
				}
				Ok(false) => self.status = self.not_saved(),
				Err(err) => self.status = format!("Could not save: {err}"),
			}
			return false;
		}
		true
	}

	/// Run a move/save and report.
	fn act(
		&mut self,
		what: &'static str,
		f: impl FnOnce(&mut Entry) -> Result<bool, epi_data::DataError>,
	) {
		// the field being typed in is finished first (its After block), as
		// Epi Info leaves the field before it saves or moves
		if !self.cc_flush() {
			return;
		}
		let Some(e) = &mut self.entry else { return };
		let changed = e.changed();
		self.status = match f(e) {
			Ok(true) => format!("{}. {}", tr(what), e.position_text()),
			Ok(false) => self.not_saved(),
			Err(err) => format!("Problem: {err}"),
		};
		if changed {
			self.refresh_offline();
		}
	}

	/// A save was refused: say which fields and why, and go to the first one
	/// (it may be on another page), so the form never just seems stuck.
	fn not_saved(&mut self) -> String {
		let Some(e) = &self.entry else { return String::new() };
		let Some(&(first, _)) = e.errors.first() else {
			return "Not saved: fix the fields marked in red.".into();
		};
		self.jump = Some(first);
		let mut why: Vec<&str> = e.errors.iter().map(|(_, m)| m.as_str()).collect();
		let more = why.len().saturating_sub(3);
		why.truncate(3);
		let more = if more > 0 { format!(" (and {more} more)") } else { String::new() };
		format!("Not saved: {}{more}. Fix the field marked in red.", why.join("; "))
	}

	/// Beside Save, in plain words: saved, not saved yet, or the first field
	/// to fix (a click goes to it). The status line keeps the full summary.
	fn save_state(&mut self, ui: &mut egui::Ui, changed: bool) {
		let Some(e) = &self.entry else { return };
		match save_state_text(e, changed) {
			SaveState::Fix(i, text) => {
				let warn = epi_ui::fonts::palette(ui.visuals()).warn;
				if ui
					.add(egui::Button::new(egui::RichText::new(text).color(warn)).frame(false))
					.on_hover_text(tr("Go to the field"))
					.clicked()
				{
					self.jump = Some(i);
				}
			}
			SaveState::Plain(text) => {
				ui.label(egui::RichText::new(text).weak());
			}
			SaveState::None => {}
		}
	}

	/// Show the page of the field a failed save pointed to, cursor in it.
	fn jump_to_problem(&mut self, ctx: &egui::Context) {
		let Some(i) = self.jump.take() else { return };
		let Some(e) = self.entry.as_mut() else { return };
		let Some(f) = e.form.fields.get(i) else { return };
		if let Some(pg) = e.form.pages.iter().position(|p| p.page_id == f.page_id) {
			e.page = pg;
		}
		ctx.memory_mut(|m| m.request_focus(field_id(i)));
	}

	/// Leaving a record that is not saved: Save, Don't save, or Cancel.
	fn leave_window(&mut self, ctx: &egui::Context) {
		let Some(to) = self.leaving.clone() else { return };
		let where_to = match &to {
			Leave::Open(what, _) => format!("opening the {what}"),
			Leave::Design => "designing the form".to_string(),
		};
		let (mut save, mut drop, mut cancel) = (false, false, false);
		egui::Window::new("This record is not saved")
			.collapsible(false)
			.resizable(false)
			.anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
			.show(ctx, |ui| {
				ui.set_max_width(440.0);
				ui.label(format!("Save this record before {where_to}?"));
				if self.status.starts_with("Not saved")
					|| self.status.starts_with("Could not save")
				{
					ui.colored_label(ui.visuals().error_fg_color, &self.status);
				}
				ui.add_space(8.0);
				ui.horizontal(|ui| {
					save = ui.button(tr("Save")).clicked();
					drop = ui
						.button(tr("Don't save"))
						.on_hover_text(
							"Leave the record as it was last saved",
						)
						.clicked();
					cancel = ui.button(tr("Cancel")).clicked()
						|| ui.input(|i| i.key_pressed(egui::Key::Escape));
				});
			});
		if cancel {
			self.leaving = None;
			return;
		}
		if save && !self.save_current() {
			return; // the window stays and shows why
		}
		if drop {
			if let Some(e) = &mut self.entry {
				let at = e.at;
				if let Err(err) = e.show_record(at) {
					self.status = format!("Problem: {err}");
				}
			}
		}
		if save || drop {
			self.leaving = None;
			match to {
				Leave::Open(what, extra) => self.launch_in(&what, &extra),
				Leave::Design => {
					self.mode = Mode::Design;
					self.reload_entry();
				}
			}
		}
	}

	/// The confirmation box for a permanent removal.
	fn confirm_window(&mut self, ctx: &egui::Context) {
		let Some(c) = self.confirm.clone() else { return };
		let (mut yes, mut no) = (false, false);
		let unsaved = matches!(c, Confirm::Unsaved(_));
		egui::Window::new(if unsaved { "Not saved" } else { "Delete for good?" })
			.collapsible(false)
			.resizable(false)
			.anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
			.show(ctx, |ui| {
				ui.set_max_width(420.0);
				ui.label(c.text());
				ui.add_space(8.0);
				ui.horizontal(|ui| {
					if ui.button(egui::RichText::new(if unsaved {
						"Close without saving"
					} else {
						"Delete for good"
					})
					.color(ui.visuals().error_fg_color))
						.clicked()
					{
						yes = true;
					}
					if ui.button(if unsaved {
						"Keep editing"
					} else {
						"Cancel"
					})
					.clicked() || ui
						.input(|i| i.key_pressed(egui::Key::Escape))
					{
						no = true;
					}
				});
			});
		if no {
			self.confirm = None;
		}
		if !yes {
			return;
		}
		self.confirm = None;
		if unsaved {
			// the person chose to lose the edit: forget it and close
			self.designer.original = None;
			self.designer.open(design::Draft::new_field());
			ctx.send_viewport_cmd(egui::ViewportCommand::Close);
			return;
		}
		let Some(e) = &mut self.entry else { return };
		let form_def = e.form.clone();
		let result = match &c {
			Confirm::Record => match e.at {
				Position::Record(i) => {
					let g = e.records[i].global_id.clone();
					e.project
						.purge_record(&form_def, &g)
						.map(|_| "Record removed for good".to_string())
				}
				Position::New => Ok(String::new()),
			},
			Confirm::AllDeleted(_) => e
				.project
				.purge_deleted(&form_def)
				.map(|n| format!("{n} deleted record(s) removed for good")),
			Confirm::FieldData(id, name, _) => {
				e.project.delete_field_and_data(&form_def, *id).map(|_| {
					self.designer.open(design::Draft::new_field());
					format!("Field {name} and its data removed")
				})
			}
			Confirm::Form(_) => e
				.project
				.delete_form(&form_def)
				.map(|_| format!("Form {} removed", form_def.name)),
			Confirm::Unsaved(_) => Ok(String::new()),
		};
		match result {
			Ok(m) => {
				self.status = m.clone();
				self.designer.message = m;
				if matches!(c, Confirm::Form(_)) {
					// open another form of the project, if any
					self.open_project(None);
				} else {
					self.reload_entry();
				}
			}
			Err(err) => self.status = format!("Problem: {err}"),
		}
	}

	fn screenshot_step(&mut self, ctx: &egui::Context) {
		let Some(shot) = &mut self.shot else { return };
		if shot.done.load(Ordering::SeqCst) {
			ctx.send_viewport_cmd(egui::ViewportCommand::Close);
			return;
		}
		shot.frames += 1;
		// a street map still downloading: wait for it (at most ~300 frames)
		let waiting =
			self.pin.as_ref().is_some_and(pin::Picker::loading) && shot.frames < 300;
		if shot.frames >= 8 && !shot.requested && !waiting {
			shot.requested = true;
			let (path, done, ctx2) =
				(shot.path.clone(), shot.done.clone(), ctx.clone());
			ctx.request_screenshot(move |img| {
				let [w, h] = img.size;
				let bytes: Vec<u8> =
					img.pixels.iter().flat_map(|c| c.to_array()).collect();
				match image::save_buffer(
					&path,
					&bytes,
					w as u32,
					h as u32,
					image::ColorType::Rgba8,
				) {
					Ok(()) => eprintln!("saved {}", path.display()),
					Err(e) => {
						eprintln!("could not save {}: {e}", path.display())
					}
				}
				done.store(true, Ordering::SeqCst);
				ctx2.request_repaint();
			});
		}
		ctx.request_repaint();
	}

	fn top_bar(&mut self, ui: &mut egui::Ui) {
		epi_ui::app_bar(ui, "Enter", |ui| {
			if ui.button(tr("Open…"))
				.on_hover_text(tr("Open a project (.db)"))
				.clicked()
			{
				self.files.show(
					ui.ctx(),
					"open",
					"Open a project",
					epi_ui::files::start_dir(&self.path),
					epi_ui::files::PROJECT,
					None,
				);
			}
			// the path gives way, so "Design form" is never under the menus
			let rest_id = ui.scope_id().with("after-path");
			let rest = ui.data(|m| m.get_temp::<f32>(rest_id)).unwrap_or(0.0);
			let width = epi_ui::app_bar_box(ui, 260.0, rest);
			let r = epi_ui::files::project_path(ui, &mut self.path, width);
			let path_right = r.rect.right();
			if r.changed() {
				self.secret = None;
			}
			if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
				self.open_project(None);
			}
			if ui.button(tr("Demo project"))
				.on_hover_text(format!(
					"Make (or open) {DEMO}: a small outbreak form to try"
				))
				.clicked()
			{
				self.open_demo();
			}
			if self.forms.len() > 1 {
				let current = self
					.entry
					.as_ref()
					.map(|e| e.form.name.clone())
					.unwrap_or_default();
				let mut pick = current.clone();
				egui::ComboBox::from_id_salt("form")
					.selected_text(&pick)
					.show_ui(ui, |ui| choose_text(ui, &mut pick, &self.forms));
				if pick != current {
					self.open_project(Some(&pick)); // also leaves any related-form trail
				}
			}
			if self.entry.is_some() || self.mode == Mode::Design {
				ui.separator();
				self.mode_switch(ui);
			}
			let now = ui.cursor().left() - path_right + ui.spacing().item_spacing.x;
			if (now - rest).abs() > 0.5 {
				ui.data_mut(|m| m.insert_temp(rest_id, now));
				ui.ctx().request_repaint();
			}
		});
		if epi_data::db::is_url(&self.path) {
			epi_ui::postgres::edit(ui, &mut self.path);
		}
	}

	/// Make the demo project if needed, then open it.
	fn open_demo(&mut self) {
		self.path = DEMO.into();
		let p = self.resolved();
		if !p.exists() {
			if let Err(e) = model::create_demo(&p) {
				self.status = format!("Could not make the demo: {e}");
				return;
			}
		}
		self.open_project(None);
	}

	/// Data entry → the Form Designer (Epi Info 7's Edit Form): unsaved
	/// typing is asked about first, never dropped.
	fn edit_form(&mut self) {
		if !self.cc_flush() {
			// a check-code message is waiting; it says what to do
		} else if self.entry.as_ref().is_some_and(Entry::changed) {
			self.leaving = Some(Leave::Design);
		} else {
			self.mode = Mode::Design;
		}
	}

	/// "Enter data" | "Design form".
	fn mode_switch(&mut self, ui: &mut egui::Ui) {
		let before = self.mode;
		let mut to = self.mode;
		epi_ui::segmented(
			ui,
			&mut to,
			&[(Mode::Enter, tr("Enter data")), (Mode::Design, tr("Design form"))],
		);
		// design → entry: the field being edited is saved first;
		// entry → design with unsaved typing: ask, never refuse silently
		if to == Mode::Design && before == Mode::Enter {
			self.edit_form();
		} else if to != before && self.leave_design() && self.save_current() {
			self.mode = to;
		}
		if self.mode == before {
			return;
		}
		// entering → design: keep what was typed; design → entry: pick up changes
		self.reload_entry();
	}

	/// Read the open form again. If that fails, the old one stays and the
	/// status line says so, after what it already says.
	fn reload_entry(&mut self) {
		if let Some(Err(err)) = self.entry.as_mut().map(Entry::reload) {
			self.add_status(&format!(
				"The form could not be read again, so what is shown may be old: {err}"
			));
		}
	}

	fn add_status(&mut self, more: &str) {
		if !self.status.is_empty() {
			self.status.push_str(". ");
		}
		self.status.push_str(more);
	}

	/// "Back to" the record that opened this child form, if any. True
	/// when the user went back.
	fn back_bar(&mut self, ui: &mut egui::Ui, name: &str) -> bool {
		let Some(b) = self.trail.last() else { return false };
		let mut back = false;
		ui.horizontal(|ui| {
			back = ui
				.button(format!("◀ Back to {}", b.form))
				.on_hover_text(
					"Save and return to the record that opened this form",
				)
				.clicked();
			ui.label(egui::RichText::new(format!("{name} of {}", b.title)).weak());
		});
		if back {
			self.go_back();
			return true;
		}
		false
	}

	/// The More menu: this form in the Dashboard, Map or Line list, and Print.
	/// As Epi Info 7's Enter toolbar: this form in the other tools, then the
	/// rest under More (Epi Info 7's Edit Form is the Design form switch).
	fn tool_buttons(&mut self, ui: &mut egui::Ui) {
		let local = !epi_data::db::is_url(&self.path);
		let why = if local {
			""
		} else {
			" (for a project file; on a server, open it from the Dashboard)"
		};
		for (label, extra, hover) in [
			(
				"Line Listing",
				&["--list"][..],
				"All records in a table, in the Dashboard",
			),
			("Dashboard", &[][..], "Open this form in the Dashboard"),
			("Map", &["--map"][..], "Map this form's records"),
		] {
			if ui.add_enabled(local, egui::Button::new(tr(label)))
				.on_hover_text(format!("{}{why}", tr(hover)))
				.clicked()
			{
				self.open_in(label, extra);
			}
		}
		ui.menu_button(tr("More"), |ui| self.more_menu(ui));
	}

	fn more_menu(&mut self, ui: &mut egui::Ui) {
		let local = !epi_data::db::is_url(&self.path);
		if ui.button(tr("Growth chart for this child"))
			.on_hover_text(
				"This child's visits on a WHO growth chart, in the Dashboard",
			)
			.clicked()
		{
			self.growth_chart();
			ui.close();
		}
		if ui.add_enabled(local, egui::Button::new(tr("Back up project…")))
			.on_hover_text(tr("A dated copy of the whole project, e.g. on a USB stick"))
			.clicked()
		{
			self.ask_backup(ui.ctx());
			ui.close();
		}
		if ui.add_enabled(local, egui::Button::new(tr("Bring in records…")))
			.on_hover_text(tr("Add the records from a copy of this project used on another laptop"))
			.clicked()
		{
			let start = epi_ui::files::start_dir(&self.path);
			self.files.show(ui.ctx(), "merge", "Bring in records from another copy", start, epi_ui::files::PROJECT, None);
			ui.close();
		}
		if ui.add_enabled(local, egui::Button::new(tr("Import records from Epi Info 7…")))
			.clicked()
		{
			self.files.show(
				ui.ctx(),
				"record-import",
				"Choose an Epi Info 7 project",
				epi_ui::files::start_dir(&self.path),
				epi_ui::files::MDB,
				None,
			);
			ui.close();
		}
		self.package_items(ui, local);
		if ui.add_enabled(self.entry.is_some(), egui::Button::new(tr("Export to Excel…")))
			.on_hover_text(
				"This form's records as an Excel file, with Yes/No and list labels",
			)
			.clicked()
		{
			let name = self
				.entry
				.as_ref()
				.map(|e| format!("{}.xlsx", e.form.name))
				.unwrap_or_default();
			let start = epi_ui::files::start_dir(&self.path);
			self.files.show(
				ui.ctx(),
				"excel",
				"Export to Excel",
				start,
				("Excel workbook (.xlsx)", &["xlsx"]),
				Some(&name),
			);
			ui.close();
		}
		ui.menu_button(tr("Print"), |ui| {
			if ui
				.button(tr("Blank form (for field collection)"))
				.on_hover_text(tr("Answer lines and ☐ boxes to fill in by hand; type them in here later"))
				.clicked()
			{
				if let Some(e) = &self.entry {
					self.status = design::print_blank(e, &e.form);
				}
				ui.close();
			}
			if ui.button(tr("This record")).clicked() {
				self.print(false);
				ui.close();
			}
			if ui.button(tr("All records")).clicked() {
				self.print(true);
				ui.close();
			}
		});
	}

	/// The folder backups go to by default (made if needed).
	fn backup_dir(&self) -> PathBuf {
		let here = std::env::current_dir().unwrap_or_default();
		let dir = epi_data::resolve(&here, "~/Documents/EpiInfo/Backups");
		// the backup itself then fails, too, and says so in the window
		epi_data::files::report("make the Backups folder", std::fs::create_dir_all(&dir));
		dir
	}

	/// The project's name with today's date and time, for a backup file.
	fn dated_name(&self, what: &str) -> String {
		let stem = Path::new(&self.path)
			.file_stem()
			.map(|s| s.to_string_lossy().to_string())
			.unwrap_or_else(|| "project".into());
		let now = epi_data::DateTime::local_now().to_string();
		let stamp: String = now
			.chars()
			.take(16)
			.map(|c| if c == ' ' || c == ':' { '-' } else { c })
			.collect();
		format!("{stem}-{what}-{stamp}.db")
	}

	/// Ask where the backup goes (Backups folder, or a USB stick).
	fn ask_backup(&mut self, ctx: &egui::Context) {
		let name = self.dated_name("backup");
		let dir = self.backup_dir();
		self.files.show(
			ctx,
			"backup",
			"Back up project",
			dir,
			epi_ui::files::PROJECT,
			Some(&name),
		);
	}

	fn backup_to(&mut self, to: &Path) {
		let Some(e) = &self.entry else { return };
		self.notice = Some(match e.project.backup_to(to) {
			Ok(()) => {
				self.backup_age = Some(Some(0));
				format!("Backed up to {}. Keep a copy off this laptop too (a USB stick).", to.display())
			}
			Err(err) => format!("Not backed up: {err}"),
		});
	}

	/// Bring in another copy's records: a backup first, then the merge,
	/// then what happened, form by form.
	/// Bring in records from another copy: first show what would happen.
	fn merge_from(&mut self, from: &Path) {
		if !self.save_current() {
			return;
		}
		let Some(e) = &self.entry else { return };
		let previews = epi_data::project::Project::open(from).and_then(|other| {
			Ok((
				e.project.preview_merge(&other, true)?,
				e.project.preview_merge(&other, false)?,
			))
		});
		match previews {
			Ok((both, new_only)) => {
				self.merge_ask = Some(MergeAsk {
					path: from.to_path_buf(),
					both,
					new_only,
					update: true,
				});
			}
			Err(err) => self.notice = Some(format!("Nothing brought in: {err}")),
		}
	}

	/// The Bring in records window: the two choices with their counts.
	fn merge_window(&mut self, ctx: &egui::Context) {
		let Some(ask) = &mut self.merge_ask else { return };
		let (mut apply, mut cancel) = (false, false);
		let name =
			ask.path.file_name()
				.map(|n| n.to_string_lossy().to_string())
				.unwrap_or_default();
		egui::Window::new("Bring in records")
			.collapsible(false)
			.resizable(false)
			.anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
			.show(ctx, |ui| {
				ui.set_max_width(520.0);
				ui.label(format!("From {name}. Nothing has changed yet."));
				ui.add_space(6.0);
				ui.radio_value(&mut ask.update, true, "Add new records and update changed ones (the copy saved last wins)");
				ui.label(egui::RichText::new(merge_counts(&ask.both)).small().weak());
				ui.add_space(4.0);
				ui.radio_value(&mut ask.update, false, "Add new records only (leave the ones here as they are)");
				ui.label(egui::RichText::new(merge_counts(&ask.new_only)).small().weak());
				ui.add_space(8.0);
				ui.horizontal(|ui| {
					apply = ui.button(tr("Bring in")).clicked();
					cancel = ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape));
				});
			});
		if cancel {
			self.merge_ask = None;
		}
		if apply {
			self.apply_merge();
		}
	}

	fn apply_merge(&mut self) {
		let Some(ask) = self.merge_ask.take() else { return };
		let backup = self.backup_dir().join(self.dated_name("before-merge"));
		let Some(e) = &mut self.entry else { return };
		let result = epi_data::project::Project::open(&ask.path).and_then(|other| {
			e.project.backup_to(&backup)?;
			e.project.merge_with(&other, ask.update)
		});
		self.notice = Some(match result {
			Ok(r) => format!(
				"{}.\n\nA copy from before was kept: {}",
				r.summary(),
				backup.display()
			),
			Err(err) => format!("Nothing brought in: {err}"),
		});
		self.reload_entry();
		self.refresh_offline();
	}

	fn open_record_import(&mut self, path: &Path, preview: bool) {
		if !self.save_current() {
			return;
		}
		let Some(entry) = &self.entry else { return };
		if entry.project.is_shared() {
			return;
		}
		match record_import::RecordImport::open(path, &entry.form.name) {
			Ok(mut import) => {
				if preview {
					import.preview(&entry.project);
				}
				self.record_import = Some(import);
			}
			Err(err) => {
				self.notice =
					Some(format!("Could not open the source project: {err}"))
			}
		}
	}

	/// The Package for transport window; Save asks where, then writes.
	fn package_export_window(&mut self, ctx: &egui::Context) {
		if self.files.is_open() {
			return;
		}
		let (Some(export), Some(entry)) = (self.package_export.as_mut(), &self.entry)
		else {
			return;
		};
		match export.ui(ctx, &entry.form) {
			package_export::Action::KeepOpen => {}
			package_export::Action::Cancel => self.package_export = None,
			package_export::Action::Save => {
				let name = format!("{}.edp7", entry.form.name);
				let start = epi_ui::files::start_dir(&self.path);
				let title = "Save the data package";
				self.files.show(
					ctx,
					"package-save",
					title,
					start,
					epi_ui::files::PACKAGE,
					Some(&name),
				);
			}
		}
	}

	fn save_package(&mut self, to: &Path) {
		let (Some(mut export), Some(e)) = (self.package_export.take(), &self.entry) else {
			return;
		};
		self.notice = Some(match export.write(&e.project, &e.form, to) {
			Ok(n) => format!(
				"{n} record(s) of {} packaged to {}.\n\nSend the password to the receiver another way.",
				e.form.name,
				to.display()
			),
			Err(err) => format!("No package made: {err}"),
		});
	}

	/// A data package: the import window, asking for its password first.
	fn open_package(&mut self, path: &Path) {
		if !self.save_current() {
			return;
		}
		let Some(entry) = self.entry.as_ref().filter(|e| !e.project.is_shared()) else {
			return;
		};
		self.record_import =
			Some(record_import::RecordImport::package(path, &entry.form.name));
	}

	fn record_import_window(&mut self, ctx: &egui::Context) {
		let Some(mut import) = self.record_import.take() else { return };
		let Some(entry) = &self.entry else { return };
		match import.ui(ctx, &entry.project) {
			record_import::Action::Cancel => {}
			record_import::Action::KeepOpen => self.record_import = Some(import),
			record_import::Action::Apply => {
				let backup = record_import::backup_path(
					&self.backup_dir(),
					&self.dated_name("before-import"),
				);
				let Some(entry) = &mut self.entry else { return };
				self.notice = Some(match import.apply(&entry.project, &backup) {
					Ok(report) => {
						self.backup_age = Some(Some(0));
						let refresh = entry.reload().err().map_or_else(
							String::new,
							|err| {
								format!("
Could not reload the record: {err}")
							},
						);
						format!(
							"Added {}, updated {}, skipped {}.

Backup: {}{refresh}",
							report.added,
							report.updated,
							report.skipped(),
							backup.display(),
						)
					}
					Err(err) => {
						let copy = if backup.is_file() {
							format!(
								"

Backup file: {}",
								backup.display()
							)
						} else {
							String::new()
						};
						format!("No records imported: {err}{copy}")
					}
				});
				self.refresh_offline();
			}
		}
	}

	fn export_excel(&mut self, to: &Path) {
		let Some(e) = &self.entry else { return };
		let written = e.project.readable_dataset(&e.form).and_then(|d| {
			epi_data::write::write_xlsx(
				to,
				Some(&e.form.name),
				&d,
				epi_data::write::WriteMode::Replace,
			)
		});
		self.notice = Some(match written {
			Ok(n) => format!(
				"{n} record(s) of {} written to {}, with Yes/No and list labels.",
				e.form.name,
				to.display()
			),
			Err(err) => format!("Not exported: {err}"),
		});
	}

	/// A result to read: shown until OK.
	fn notice_window(&mut self, ctx: &egui::Context) {
		let Some(text) = self.notice.clone() else { return };
		let mut ok = false;
		egui::Window::new("Done")
			.collapsible(false)
			.resizable(false)
			.anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
			.show(ctx, |ui| {
				ui.set_max_width(480.0);
				ui.label(text);
				ui.add_space(8.0);
				ok = ui.button(tr("OK")).clicked()
					|| ui.input(|i| i.key_pressed(egui::Key::Escape));
			});
		if ok {
			self.notice = None;
		}
	}

	/// "Last backup: 9 days ago" (or never) once a project has records and
	/// a week has passed; Back up now.
	fn backup_reminder(&mut self, ui: &mut egui::Ui) {
		let Some(e) = &self.entry else { return };
		if epi_data::db::is_url(&self.path) || e.records.is_empty() {
			return;
		}
		let mut problem = None;
		let age = *self.backup_age.get_or_insert_with(|| {
			let now = std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.map_or(0, |d| d.as_secs() as i64);
			let last = e.project.last_backup().unwrap_or_else(|err| {
				problem = Some(format!("The last backup's date could not be read: {err}"));
				None
			});
			last.map(|t| (now - t.seconds) / 86_400)
		});
		if let Some(problem) = problem {
			self.status = problem;
		}
		let text = match age {
			Some(d) if d < 7 => return,
			Some(d) => tr("Last backup: {d} days ago.").replace("{d}", &d.to_string()),
			None => tr("This project has never been backed up.").to_string(),
		};
		ui.horizontal(|ui| {
			ui.label(egui::RichText::new(text).color(ui.visuals().warn_fg_color));
			if ui.small_button(tr("Back up now")).clicked() {
				self.ask_backup(ui.ctx());
			}
		});
	}

	/// After an import: where the copy is, and that the original is unchanged.
	fn imported_note(&mut self, ui: &mut egui::Ui) {
		let Some((from, dest)) = &self.imported else { return };
		let mut close = false;
		ui.horizontal_wrapped(|ui| {
			ui.label(format!(
				"Imported a copy into {}. The original {} was not changed.",
				dest.display(),
				from.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()
			));
			if ui.button(tr("Show folder")).clicked() {
				let dir = dest.parent().unwrap_or(dest);
				self.status = epi_ui::files::open_with_desktop(dir);
			}
			close = ui
				.add(icons::icon_button(ui, Icon::X))
				.on_hover_text(tr("Hide this note"))
				.clicked();
		});
		if close {
			self.imported = None;
		}
	}

	fn record_navigation(&mut self, ui: &mut egui::Ui, pos: &str, n: usize) {
		if ui.add(egui::Button::new(icons::image(
			ui,
			Icon::ChevronsLeft,
			icons::Size::Small,
		)))
		.on_hover_text(tr("First record"))
		.clicked() && n > 0
		{
			self.act("First record", |e| e.go(Position::Record(0)));
		}
		if ui.add(egui::Button::new(icons::image(
			ui,
			Icon::ChevronLeft,
			icons::Size::Small,
		)))
		.on_hover_text(tr("Previous record (Page Up)"))
		.clicked()
		{
			self.act("Previous record", Entry::previous);
		}
		ui.label(pos);
		if ui.add(egui::Button::new(icons::image(
			ui,
			Icon::ChevronRight,
			icons::Size::Small,
		)))
		.on_hover_text(tr("Next record (Page Down)"))
		.clicked()
		{
			self.act("Next record", Entry::next);
		}
		if ui.add(egui::Button::new(icons::image(
			ui,
			Icon::ChevronsRight,
			icons::Size::Small,
		)))
		.on_hover_text(tr("Last record"))
		.clicked() && n > 0
		{
			self.act("Last record", |e| e.go(Position::Record(e.records.len() - 1)));
		}
	}

	fn record_bar(&mut self, ui: &mut egui::Ui) {
		let Some(e) = &self.entry else { return };
		let (pos, deleted, changed, n, name) = (
			e.position_text(),
			e.current_deleted(),
			e.changed(),
			e.records.len(),
			e.form.name.clone(),
		);
		if self.back_bar(ui, &name) {
			return;
		}
		let one_form = self.forms.len() <= 1;
		ui.horizontal_wrapped(|ui| {
			// with several forms the picker above already names this one
			if one_form {
				ui.label(egui::RichText::new(&name).strong());
				ui.separator();
			}
			let find =
				(icons::image(ui, Icon::Search, icons::Size::Small), tr("Find…"));
			if ui.add(egui::Button::new(find).selected(self.find.is_some()))
				.on_hover_text(tr("Find records (Ctrl+F)"))
				.clicked()
			{
				self.toggle_find();
			}
			if ui.add(icons::button(ui, Icon::Plus, tr("New Record")))
				.on_hover_text(tr("New record (Ctrl+N)"))
				.clicked()
			{
				self.act("New record", |e| e.go(Position::New));
			}
			ui.separator();
			self.record_navigation(ui, &pos, n);
			ui.separator();
			if ui.add_enabled(changed, save_button(ui, changed))
				.on_hover_text(tr(
					"Save (Ctrl+S); moving to another record saves too",
				))
				.clicked()
			{
				self.act("Saved", Entry::save);
			}
			self.save_state(ui, changed);
			let in_record = matches!(
				self.entry.as_ref().map(|e| e.at),
				Some(Position::Record(_))
			);
			let del_label = if deleted { tr("Undelete") } else { tr("Delete") };
			let delete_button = if deleted {
				egui::Button::new(del_label)
			} else {
				icons::button(ui, Icon::Trash, del_label)
			};
			if ui.add_enabled(in_record && self.offline.source.is_none(), delete_button)
				.on_hover_text(tr(
					"Deleted records stay in the file and can be restored",
				))
				.clicked()
			{
				self.act(
					if deleted { "Restored" } else { "Marked deleted" },
					|e| e.toggle_deleted().map(|_| true),
				);
			}
			if self.offline.source.is_none()
				&& deleted && ui
				.button(egui::RichText::new("Delete for good…")
					.color(ui.visuals().error_fg_color))
				.clicked()
			{
				self.confirm = Some(Confirm::Record);
			}
			let marked = self
				.entry
				.as_ref()
				.map_or(0, |e| e.records.iter().filter(|r| r.deleted).count());
			if self.offline.source.is_none()
				&& marked > 0 && ui
				.small_button(format!("Remove all deleted ({marked})…"))
				.clicked()
			{
				self.confirm = Some(Confirm::AllDeleted(marked));
			}
			ui.separator();
			self.tool_buttons(ui);
			if deleted {
				ui.label(egui::RichText::new("DELETED")
					.strong()
					.color(ui.visuals().error_fg_color));
			}
		});
	}

	/// Open this form in the Dashboard (with `extra`: --map, --list). A
	/// record with unsaved changes is not saved silently: the person is
	/// asked first (Save / Don't save / Cancel).
	fn open_in(&mut self, what: &str, extra: &[&str]) {
		let extra: Vec<String> = extra.iter().map(|a| a.to_string()).collect();
		if !self.cc_flush() {
			return;
		}
		if self.entry.as_ref().is_some_and(Entry::changed) {
			self.leaving = Some(Leave::Open(what.to_string(), extra));
			return;
		}
		self.launch_in(what, &extra);
	}

	/// More: receive and make Epi Info 7 data packages.
	fn package_items(&mut self, ui: &mut egui::Ui, local: bool) {
		if ui.add_enabled(local, egui::Button::new(tr("Receive a data package (.edp7)…")))
			.on_hover_text(tr("Records an Epi Info 7 office packaged for transport"))
			.clicked()
		{
			self.files.show(
				ui.ctx(),
				"package-receive",
				"Choose a data package",
				epi_ui::files::start_dir(&self.path),
				epi_ui::files::PACKAGE,
				None,
			);
			ui.close();
		}
		if ui.add_enabled(local, egui::Button::new(tr("Package for transport (.edp7)…")))
			.on_hover_text(
				"Records for another Epi Info office, encrypted with a password",
			)
			.clicked()
		{
			if self.save_current() {
				let current = self.entry.as_ref().and_then(|e| e.current_id());
				self.package_export =
					Some(package_export::PackageExport::new(current));
			}
			ui.close();
		}
	}

	/// More → Growth chart for this child: the Dashboard with one growth
	/// chart of this child's visits (from the child's record or a visit).
	fn growth_chart(&mut self) {
		let Some(e) = &self.entry else { return };
		let plan = match e.parent.as_deref() {
			// on a visit: the child is the parent record
			Some(parent) => child_of_visit(e, parent).and_then(|(child, values)| {
				growth::plan(&child, &values, Some(parent), Some(&e.form))
			}),
			None => visit_form(e).and_then(|visits| {
				growth::plan(
					&e.form,
					&e.buf,
					e.current_id().as_deref(),
					visits.as_ref(),
				)
			}),
		};
		let p = match plan {
			Ok(p) => p,
			Err(m) => {
				self.status = format!("No growth chart: {m}.");
				return;
			}
		};
		let file = std::env::temp_dir().join(format!("sieben-growth-{}.pgm", p.form));
		let source = epi_data::postgres_security::stored_address(
			&self.resolved().to_string_lossy(),
		);
		let text = growth::program(&source, &p);
		self.status = match std::fs::write(&file, text).map_err(|e| e.to_string()).and_then(
			|()| {
				epi_ui::launch::launch_postgres(
					"epi-dashboard",
					"Epi Info Dashboard",
					&[file.display().to_string()],
					self.secret.as_deref(),
				)
			},
		) {
			Ok(()) => format!(
				"Opening the growth chart ({}, {})…",
				p.measure, p.indicator
			),
			Err(err) => format!("Could not open the growth chart: {err}"),
		};
	}

	/// Start the Dashboard for this form (the record is saved or left as it was).
	fn launch_in(&mut self, what: &str, extra: &[String]) {
		let Some(e) = &self.entry else { return };
		let mut args: Vec<String> = extra.to_vec();
		args.extend(["--form".to_string(), e.form.name.clone()]);
		if extra.iter().any(|a| a == "--map") {
			if let Some(&(la, lo)) = model::gps_pairs(&e.form).first() {
				args.extend([
					"--points".to_string(),
					format!(
						"{},{}",
						e.form.fields[la].def.name,
						e.form.fields[lo].def.name
					),
				]);
			}
		}
		args.push(epi_data::postgres_security::stored_address(
			&self.resolved().to_string_lossy(),
		));
		self.status = match epi_ui::launch::launch_postgres(
			"epi-dashboard",
			"Epi Info Dashboard",
			&args,
			self.secret.as_deref(),
		) {
			Ok(()) => format!(
				"Opening {} in the {}…",
				e.form.name,
				if what == "Dashboard" {
					"Dashboard".to_string()
				} else {
					format!("Dashboard ({})", what.to_lowercase())
				}
			),
			Err(err) => err,
		};
	}

	/// Keep (or drop) the recovery copy of what is being typed. Called at
	/// the end of each frame, so it holds this frame's keystrokes.
	fn track_recovery(&mut self) {
		// while last time's record is being offered, leave its copy alone
		if !self.recover_on || self.offer.is_some() {
			return;
		}
		let typing =
			self.entry.as_ref().filter(|e| self.mode == Mode::Enter && e.changed());
		match typing {
			Some(e) => {
				if self.kept.as_ref() != Some(&e.buf) {
					let kept = recovery::keep(&recovery::Pending {
						project: self.open_path.clone(),
						form: e.form.name.clone(),
						record: match e.at {
							Position::Record(i) => e
								.records
								.get(i)
								.map(|r| r.global_id.clone()),
							Position::New => None,
						},
						values: e
							.form
							.fields
							.iter()
							.zip(&e.buf)
							.map(|(f, v)| {
								(f.def.name.clone(), v.clone())
							})
							.collect(),
					});
					if let Err(err) = kept {
						self.status = format!("What you type is not protected if the computer stops ({err}). Save this record soon.");
					}
					self.kept = Some(e.buf.clone());
				}
			}
			None => {
				if self.kept.take().is_some() {
					self.clear_recovery();
				}
			}
		}
	}

	/// The recovery copy is not needed any more. One that stays would be
	/// offered again next time, so say it.
	fn clear_recovery(&mut self) {
		if let Err(err) = recovery::clear() {
			self.add_status(&format!("The recovery copy could not be removed: {err}"));
		}
	}

	/// Put last time's unsaved record back on the screen, not saved yet.
	fn restore(&mut self) {
		if !self.leave_design() || !self.save_current() {
			return;
		}
		let Some(p) = self.offer.take() else { return };
		self.mode = Mode::Enter;
		self.path = p.project.clone();
		self.open_project(Some(&p.form));
		let Some(e) = &mut self.entry else {
			self.status = format!("Could not open {} to restore the record. It is kept; try again after opening the project.", p.project);
			self.offer = Some(p);
			return;
		};
		if !e.form.name.eq_ignore_ascii_case(&p.form) {
			self.status = format!(
				"The form {} is not in this project any more; the record could not be restored.",
				p.form
			);
			self.clear_recovery();
			return;
		}
		// the record itself; if it was removed meanwhile, as a new one
		let there =
			p.record.as_ref()
				.and_then(|g| e.records.iter().position(|r| &r.global_id == g));
		let note = match (there, &p.record) {
			(Some(i), _) => e.go(Position::Record(i)).map(|_| ""),
			(None, Some(_)) => e
				.go(Position::New)
				.map(|_| " (its record was removed, so it is a new record now)"),
			(None, None) => e.go(Position::New).map(|_| ""),
		};
		match note {
			Ok(note) => {
				for (name, v) in &p.values {
					if let Some(i) =
						e.form.fields
							.iter()
							.position(|f| &f.def.name == name)
					{
						e.buf[i] = v.clone();
					}
				}
				self.kept = None;
				self.status =
					format!("Restored what you were typing{note}. Check it, then press Save.");
			}
			Err(err) => self.status = format!("Could not restore: {err}"),
		}
	}

	/// The offer, above everything else until answered.
	fn offer_bar(&mut self, ui: &mut egui::Ui) {
		let Some(p) = &self.offer else { return };
		let file = std::path::Path::new(&p.project)
			.file_name()
			.map(|n| n.to_string_lossy().to_string())
			.unwrap_or_else(|| p.project.clone());
		let what = if p.record.is_some() { "changes to a record" } else { "a new record" };
		let (mut restore, mut discard) = (false, false);
		egui::Frame::group(ui.style()).fill(ui.visuals().faint_bg_color).show(ui, |ui| {
			ui.horizontal_wrapped(|ui| {
				ui.label(egui::RichText::new(format!(
					"Enter closed before {what} in {} ({file}) was saved.",
					p.form
				))
				.strong());
				restore = ui.button(tr("Restore it")).clicked();
				discard = ui.button(tr("Discard")).clicked();
			});
		});
		if restore {
			self.restore();
		} else if discard {
			self.offer = None;
			self.clear_recovery();
			self.status = "Discarded the unsaved record from last time.".into();
		}
	}

	/// Epi Info's check code: run the blocks for what happened since the
	/// last frame (a form, record or page opened; the cursor left a field;
	/// a box or list was chosen), then do what they asked.
	fn cc_events(&mut self, ctx: &egui::Context) {
		// Find, a confirmation or the designer only cover the record for a
		// while: coming back is not a new record, so nothing re-runs
		let entering = self.mode == Mode::Enter
			&& self.find.is_none()
			&& self.confirm.is_none()
			&& self.duplicates.is_empty();
		let Some(e) = self.entry.as_mut().filter(|e| entering && !e.cc.blocks.is_empty())
		else {
			self.cc_focus = None;
			return;
		};
		// a message is open: it is modal, nothing else runs until OK
		if !self.cc_dialogs.is_empty() {
			return;
		}
		// after OK: the GOTO that came with the message
		if let Some(t) = self.cc_goto.take() {
			e.cc_out.goto = Some(t);
		}
		let prev = self.cc_key;
		// a form opened since: its Form Before runs (each Entry starts with
		// a fresh number, so any change of form or project shows here)
		let opened = self.cc_form_seen != Some(e.opened);
		let form_changed = opened;
		let record_changed = prev.is_none_or(|k| k.0 != e.shown);
		let n = e.form.fields.len();
		let focused = ctx.memory(|m| m.focused());
		let now = focused.and_then(|f| (0..n).find(|&i| field_id(i) == f));
		if record_changed {
			self.cc_focus = None;
			self.cc_wait = None;
			if let Some(note) = cc_new_record(e, form_changed) {
				self.status = note;
			}
		} else {
			let left = self.cc_focus.filter(|&a| Some(a) != now && a < n);
			let chosen = self.cc_choice.take().filter(|&i| i < n);
			let entered = now.filter(|&b| Some(b) != self.cc_focus);
			cc_moved(e, prev.map(|k| k.1), left, chosen, entered);
		}
		// after a GOTO, the field counts only once the cursor is really in it
		match self.cc_wait {
			Some(w) if now == Some(w) => {
				self.cc_wait = None;
				self.cc_focus = now;
			}
			Some(_) => self.cc_focus = None,
			None => self.cc_focus = now,
		}
		// Remember the event before pausing for a match or external program.
		self.cc_key = Some((e.shown, e.page));
		self.cc_form_seen = Some(e.opened);
		self.cc_apply(ctx);
	}

	/// Do what the check code asked for: messages, sounds, searches,
	/// GOTO, saving, a new record or another form.
	fn cc_apply(&mut self, ctx: &egui::Context) {
		use checkcode::{Scope, When};
		let Some(e) = self.entry.as_mut() else { return };
		// what the blocks asked for
		if !e.cc_out.launches.is_empty() {
			self.cc_focus = None;
			return;
		}
		let mut out = std::mem::take(&mut e.cc_out);
		// a DIALOG question stays with the record until it is answered
		e.cc_out.pending = out.pending.take();
		if std::mem::take(&mut out.quit) {
			// QUIT closes the form as the window's close does: saved first
			ctx.send_viewport_cmd(egui::ViewportCommand::Close);
		}
		if std::mem::take(&mut out.beep) {
			if let Err(err) = epi_analysis::desktop::beep() {
				out.notes.push(format!("BEEP: {err}"));
			}
		}
		if let Some(args) = out.auto_search.take() {
			match find::duplicates(e, &args) {
				Ok(hits) if !hits.is_empty() => {
					self.duplicates = hits;
					e.cc_out = out;
					self.cc_focus = None;
					return;
				}
				Err(err) => out.problems.push(err),
				_ => {}
			}
		}
		if !out.dialogs.is_empty() {
			self.cc_dialog_frame = ctx.cumulative_frame_nr();
			// the field was left; its After has run. Where to go next waits
			// for OK, so acknowledging does not leave the field again
			self.cc_focus = None;
			ctx.memory_mut(|m| m.stop_text_input());
		}
		self.cc_dialogs.extend(out.dialogs);
		let goto = if self.cc_dialogs.is_empty() {
			out.goto
		} else {
			self.cc_goto = out.goto.or(self.cc_goto.take());
			None
		};
		if let Some(p) = out.problems.first().or(out.notes.first()) {
			self.status = format!("Check code: {p}");
		}
		if let Some(t) = goto {
			let (field, target_page) = goto_target(e, &t);
			// another page: leave this one and enter that one, as moving does
			if let Some(pg) = target_page.filter(|&pg| pg != e.page) {
				e.cc_run(&Scope::Page(page_name(e, e.page)), When::After);
				e.page = pg;
				e.cc_run(&Scope::Page(page_name(e, pg)), When::Before);
				if !e.cc_out.dialogs.is_empty() {
					self.cc_dialog_frame = ctx.cumulative_frame_nr();
				}
				self.cc_dialogs.append(&mut e.cc_out.dialogs);
				ctx.request_repaint();
			}
			if let Some(i) = field {
				ctx.memory_mut(|m| m.request_focus(field_id(i)));
				self.cc_focus = None;
				self.cc_wait = Some(i);
			}
		}
		self.cc_choice = None;
		self.cc_key = Some((e.shown, e.page));
		if !self.cc_dialogs.is_empty() {
			e.cc_out.new_record |= out.new_record;
			e.cc_out.save_record |= out.save_record;
			if out.goto_form.is_some() {
				e.cc_out.goto_form = out.goto_form;
			}
			return;
		}
		if out.save_record {
			self.act("Saved", Entry::save);
		}
		if out.new_record {
			self.act("New record", |e| e.go(Position::New));
		}
		if let Some(f) = out.goto_form {
			if self.forms.iter().any(|x| x.eq_ignore_ascii_case(&f)) {
				self.open_project(Some(&f));
			} else {
				self.status =
					format!("Check code: no form called {f} in this project");
			}
		}
	}

	/// Run the After block of the field with the cursor, now (before a
	/// save or a move). false: the block asked to stay (a message or a
	/// GOTO), so the save or move waits.
	fn cc_flush(&mut self) -> bool {
		if !self.duplicates.is_empty()
			|| !self.cc_dialogs.is_empty()
			|| self.cc_goto.is_some()
		{
			return false;
		}
		if self.entry.as_ref().is_some_and(|e| {
			!e.cc_out.dialogs.is_empty()
				|| e.cc_out.goto.is_some() || !e.cc_out.launches.is_empty()
				|| e.cc_out.auto_search.is_some()
		}) {
			return false;
		}
		let Some(a) = self.cc_focus.take() else { return true };
		let Some(e) = self.entry.as_mut().filter(|e| {
			self.mode == Mode::Enter
				&& !e.cc.blocks.is_empty() && a < e.form.fields.len()
		}) else {
			return true;
		};
		e.cc_run(
			&checkcode::Scope::Field(e.form.fields[a].def.name.clone()),
			checkcode::When::After,
		);
		if let Some(args) = e.cc_out.auto_search.take() {
			match find::duplicates(e, &args) {
				Ok(hits) => self.duplicates = hits,
				Err(err) => e.cc_out.problems.push(err),
			}
		}
		let stay = !self.duplicates.is_empty()
			|| !e.cc_out.dialogs.is_empty()
			|| e.cc_out.goto.is_some()
			|| !e.cc_out.launches.is_empty();
		if stay {
			// shown and acted on by the next frame's events
			self.status = "Check the message, then try again.".into();
		}
		!stay
	}

	/// A check-code DIALOG question (after any messages): the answer goes in
	/// its field or variable and the rest of the block runs.
	fn cc_ask_window(&mut self, ctx: &egui::Context) {
		if !self.cc_dialogs.is_empty() {
			return;
		}
		let Some(ask) = self
			.entry
			.as_ref()
			.and_then(|e| e.cc_out.pending.as_ref())
			.map(|p| p.ask.clone())
		else {
			return;
		};
		use checkcode::AskKind;
		let mut done: Option<Option<String>> = None;
		let mut problem = String::new();
		// a typed answer: Enter pressed in the box, and the answer if valid
		let (mut typed, mut answer): (Option<bool>, Option<String>) = (None, None);
		egui::Modal::new(egui::Id::unique("check-code-question")).show(ctx, |ui| {
			ui.set_max_width(420.0);
			ui.heading(if ask.title.is_empty() { "Question" } else { &ask.title });
			ui.label(&ask.prompt);
			ui.add_space(8.0);
			match &ask.kind {
				AskKind::YesNo => {
					let yes_no = ["Yes".to_string(), "No".to_string()];
					if let Some(v) = ui
						.horizontal(|ui| choice_buttons(ui, &yes_no))
						.inner
					{
						done = Some(Some(v));
					}
				}
				AskKind::Choice(items) => {
					if let Some(v) = choice_buttons(ui, items) {
						done = Some(Some(v));
					}
				}
				kind => {
					let r = ui.text_edit_singleline(&mut self.cc_answer);
					r.request_focus();
					typed = Some(r.lost_focus()
						&& ui.input(|i| i.key_pressed(egui::Key::Enter)));
					let text = self.cc_answer.trim().to_string();
					match answer_problem(kind, &text) {
						Some(p) => problem = p.into(),
						None => answer = Some(text),
					}
				}
			}
			if !problem.is_empty() {
				ui.colored_label(ui.visuals().error_fg_color, &problem);
			}
			ui.add_space(4.0);
			// OK and Cancel side by side, OK first
			ui.horizontal(|ui| {
				let ok = typed.is_some_and(|enter| {
					ui.button(tr("OK")).clicked() || enter
				});
				if ok && answer.is_some() {
					done = Some(answer.take());
				}
				if ui.button(tr("Cancel")).clicked() {
					done = Some(None);
				}
			});
			if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
				done = Some(None);
			}
		});
		if let Some(answer) = done {
			self.cc_answer.clear();
			if let Some(e) = &mut self.entry {
				e.cc_answer(answer);
			}
			ctx.request_repaint();
		}
	}

	/// Check code's DIALOG messages, one at a time.
	fn cc_dialog_window(&mut self, ctx: &egui::Context) {
		let Some((title, text)) = self.cc_dialogs.first().cloned() else { return };
		let mut ok = false;
		egui::Modal::new(egui::Id::unique("check-code-dialog")).show(ctx, |ui| {
			ui.set_max_width(420.0);
			ui.heading(if title.is_empty() { "Message" } else { &title });
			ui.label(text);
			ui.add_space(8.0);
			// the key that brought the message up does not close it
			let fresh = ctx.cumulative_frame_nr() <= self.cc_dialog_frame;
			ok = ui.button(tr("OK")).clicked()
				|| (!fresh
					&& ui.input(|i| {
						i.key_pressed(egui::Key::Enter)
							|| i.key_pressed(egui::Key::Escape)
					}));
		});
		if ok {
			self.cc_dialogs.remove(0);
			self.cc_dialog_frame = ctx.cumulative_frame_nr();
			ctx.request_repaint();
		}
	}

	/// The form with this record (or every record) as a page to print, as
	/// Epi Info's Print. The record being typed is saved first.
	fn print(&mut self, all: bool) {
		if !self.save_current() {
			return;
		}
		let Some(e) = &self.entry else { return };
		let rules = match e.project.rules(&e.form) {
			Ok(rules) => rules,
			Err(err) => {
				self.status = format!("Not printed: the form's rules could not be read: {err}");
				return;
			}
		};
		let project = std::path::Path::new(&self.path)
			.file_stem()
			.map(|s| s.to_string_lossy().to_string())
			.unwrap_or_else(|| "project".into());
		let mut recs: Vec<(String, Vec<String>)> = Vec::new();
		if all {
			for (k, r) in e.records.iter().enumerate().filter(|(_, r)| !r.deleted) {
				// a record left out must not go unseen: print all or say why not
				match model::load(&e.project, &e.form, &r.global_id) {
					Ok(v) => recs.push((format!("Record {}", k + 1), v)),
					Err(err) => {
						self.status = format!(
							"Not printed: record {} could not be read: {err}",
							k + 1
						);
						return;
					}
				}
			}
		} else {
			recs.push((e.position_text(), e.buf.clone()));
		}
		if recs.is_empty() {
			self.status = "No records to print.".into();
			return;
		}
		let which = if all {
			"all".to_string()
		} else {
			e.current_id()
				.map(|g| g.chars().take(8).collect())
				.unwrap_or_else(|| "new".into())
		};
		let out = epi_data::resolve(
			&std::env::current_dir().unwrap_or_default(),
			&format!("~/Documents/EpiInfo/{}-{}-{which}.html", project, e.form.name),
		);
		self.status = match epi_data::files::write_file(
			&out,
			printform::html_records(&project, &e.form, &rules, &recs),
		) {
			Ok(()) => format!(
				"{} (print it from the browser)",
				epi_ui::files::open_with_desktop(&out)
			),
			Err(err) => format!("Could not save the page to print: {err}"),
		};
	}

	/// Open or close Find. Opening saves the record being typed first.
	fn toggle_find(&mut self) {
		if self.find.take().is_none() && self.entry.is_some() && self.save_current() {
			self.find = Some(find::FindView { focus: true, ..Default::default() });
		}
	}

	fn find_page(&mut self, ui: &mut egui::Ui) {
		let (Some(e), Some(f)) = (&self.entry, &mut self.find) else { return };
		match find::ui(ui, e, f) {
			find::Action::None => {}
			find::Action::Close => self.find = None,
			find::Action::Open(gid) => {
				self.find = None;
				self.act("Found", |e| e.go_to_id(&gid));
			}
		}
	}

	/// The form's pages on the left, as Epi Info 7's Enter shows them; a
	/// click goes to that page (its check code runs first).
	fn page_panel(&mut self, ui: &mut egui::Ui) {
		let Some(e) = &self.entry else { return };
		ui.add_space(6.0);
		ui.label(egui::RichText::new(tr("Pages")).strong());
		let mut page = e.page;
		for (i, p) in e.form.pages.iter().enumerate() {
			let width = (ui.available_width() - 2.0 * ui.spacing().button_padding.x).max(1.0);
			let text = egui::WidgetText::from(format!("{}. {}", i + 1, p.name));
			let label = text.into_galley_impl(
				ui.ctx(),
				ui.style(),
				egui::text::TextWrapping { max_width: width, max_rows: 2, ..Default::default() },
				egui::TextStyle::Button.into(),
				egui::Align::Center,
			);
			if ui.add(egui::Button::selectable(page == i, label))
				.on_hover_text(&p.name)
				.clicked()
			{
				page = i;
			}
		}
		if page != e.page && self.cc_flush() {
			if let Some(e) = &mut self.entry {
				e.page = page;
			}
		}
	}

	fn form_page(&mut self, ui: &mut egui::Ui) {
		if self.entry.is_none() {
			ui.add_space(40.0);
			ui.vertical_centered(|ui| {
				ui.label(egui::RichText::new("No form open.").heading());
				ui.label(tr("Type a project file above and press Open, or press Demo project."));
			});
			return;
		}
		let e = self.entry.as_mut().expect("form is open");
		let page_id = e.form.pages.get(e.page).map(|p| p.page_id);
		for pair @ (lat, lon) in model::gps_pairs(&e.form) {
			if Some(e.form.fields[lat].page_id) != page_id || !e.can_place_pin(pair) {
				continue;
			}
			if ui.button(format!(
				"Place pin for {} / {}",
				e.form.fields[lat].def.name, e.form.fields[lon].def.name
			))
			.clicked()
			{
				let current = e.buf[lat].parse().ok().zip(e.buf[lon].parse().ok());
				match pin::Picker::open(
					std::path::Path::new(epi_map::COUNTRIES),
					pair,
					current,
				) {
					Ok(picker) => self.pin = Some(picker),
					Err(error) => self.status = error,
				}
			}
		}
		let mut fields = e.form.fields.iter().filter(|f| Some(f.page_id) == page_id);
		let placed = |f: &epi_data::project::StoredField| {
			f.layout_index.is_some() || f.def.prompt_position.is_some()
		};
		let page_width = if fields.any(placed) {
			canvas::page_size(&e.form).x
		} else {
			ENTRY_GRID_WIDTH
		};
		let (fixed, scale) = entry_zoom(ui, self.entry_zoom, page_width);
		if fixed != self.entry_zoom {
			self.entry_zoom = fixed;
			let mut defaults = epi_ui::settings::Defaults::load();
			defaults.enter_zoom = fixed;
			if let Err(error) = defaults.save() {
				self.status = error.to_string();
			}
		}
		let _zoom = canvas::set_zoom(scale);
		// sideways too: a wide form never hides a field
		let clicked = egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
			ui.set_max_width(page_width.max(ENTRY_GRID_WIDTH) * scale);
			let style = ui.style_mut();
			for font in style.text_styles.values_mut() {
				font.size *= scale;
			}
			style.spacing.interact_size *= scale;
			style.spacing.item_spacing *= scale;
			style.spacing.button_padding *= scale;
			e.split_locations();
			e.calculate();
			let shown = e.visible();
			let calc = calculated(&e.form, &e.rules);
			fields_grid(
				ui,
				"fields",
				&e.form,
				page_id,
				&mut e.buf,
				&Extra {
					errors: &e.errors,
					shown: &shown,
					calc: &calc,
					counts: &e.child_counts,
					photos: Some(&e.photos),
					disabled: &e.cc_disabled,
					high: &e.cc_high,
					required: &e.cc_required,
				},
			)
		});
		e.drop_fixed_errors();
		if let Some(i) = clicked.inner {
			if e.form.fields[i].def.kind == FieldType::Related {
				self.open_related(i);
			} else {
				self.cc_choice = Some(i);
			}
		}
	}

	/// An open project without forms: make the first one on the designer's start page.
	fn first_form_box(&mut self, ui: &mut egui::Ui) {
		if !self.forms.is_empty() {
			return;
		}
		let Some(mut pr) = self.pending.take() else { return };
		ui.label(format!("{} has no forms. Make one:", self.path.trim()));
		ui.horizontal(|ui| {
			ui.add(egui::TextEdit::singleline(&mut self.first_form)
				.desired_width(160.0));
			if ui.button(tr("New form")).clicked() {
				self.make_first_form(&mut pr);
			}
		});
		ui.add_space(16.0);
		if self.pending.is_none() && self.entry.is_none() && self.forms.is_empty() {
			self.pending = Some(pr);
		}
	}

	/// Add the form named in the box and open it in Design.
	fn make_first_form(&mut self, pr: &mut Project) {
		match pr.add_form(self.first_form.trim()) {
			Ok(f) => {
				let name = f.name.clone();
				self.open_project(Some(&name));
				self.mode = Mode::Design;
			}
			Err(e) => self.status = e.to_string(),
		}
	}

	/// Nothing open in Enter: open or import an existing project.
	fn welcome(&mut self, ui: &mut egui::Ui) {
		ui.add_space(30.0);
		ui.label(egui::RichText::new("No form open").heading());
		ui.label(tr("Open a .db project above, import an Epi Info 7 project, or try Demo project."));
		ui.add_space(18.0);
		epi_ui::section(ui, "Import an Epi Info 7 project");
		ui.label(egui::RichText::new("Access project (.mdb, .accdb, .prj): its forms, fields and records, ready to enter into").small().weak());
		ui.horizontal(|ui| {
			if ui
				.button(tr("Choose and import…"))
				.on_hover_text(
					"Pick the .mdb, .accdb or .prj; a copy is made in ~/Documents/EpiInfo",
				)
				.clicked()
			{
				self.files.show(
					ui.ctx(),
					"import",
					"Import an Epi Info 7 project",
					epi_ui::files::start_dir(&self.import_from),
					epi_ui::files::MDB,
					None,
				);
			}
			ui.add(egui::TextEdit::singleline(&mut self.import_from)
				.hint_text("or type ~/Documents/old/Sample.mdb")
				.desired_width(260.0));
			if ui.button(tr("Import")).clicked() {
				self.import_project();
			}
		});
		if let Some(e) = &self.import_error {
			ui.label(egui::RichText::new(e).color(ui.visuals().error_fg_color));
		}
		ui.add_space(18.0);
		self.recent_projects(ui);
		ui.add_space(18.0);
		egui::CollapsingHeader::new("Open a shared project on a server (PostgreSQL)")
			.default_open(false)
			.show(ui, |ui| self.server_panel(ui, false));
	}

	fn recent_projects(&mut self, ui: &mut egui::Ui) {
		epi_ui::section(ui, "Recent projects");
		if self.recent.is_empty() {
			ui.label(egui::RichText::new("None yet.").weak());
			return;
		}
		let mut open = None;
		for p in &self.recent {
			let name = p.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
			ui.horizontal(|ui| {
				if ui.button(name).on_hover_text(p.display().to_string()).clicked()
				{
					open = Some(p.clone());
				}
				if let Some(folder) = p.parent() {
					ui.label(egui::RichText::new(folder.display().to_string())
						.small()
						.weak());
				}
			});
		}
		if let Some(p) = open {
			self.secret = None;
			self.path = p.display().to_string();
			self.open_project(None);
		}
	}

	/// Create Forms starts here: new local and shared projects make forms here too.
	fn design_start(&mut self, ui: &mut egui::Ui) {
		ui.add_space(30.0);
		ui.label(egui::RichText::new("Create Forms").heading());
		self.first_form_box(ui);
		ui.label(tr("Make a project, then design its first form."));
		ui.add_space(18.0);
		let action = design::new_project_panel(ui, &mut self.designer);
		self.project_action(ui, action);
		ui.add_space(18.0);
		egui::CollapsingHeader::new("Make a shared project on a server (PostgreSQL)")
			.default_open(false)
			.show(ui, |ui| self.server_panel(ui, true));
	}

	fn project_action(&mut self, ui: &mut egui::Ui, action: Action) {
		match action {
			Action::NewProject(path, form) => self.create_project(&path, &form),
			Action::Open(path) => {
				self.path = path;
				self.open_project(None);
			}
			Action::ChooseFolder => self.files.pick_folder(
				ui.ctx(),
				"new",
				"Choose a project folder",
				self.designer.new_project.clone(),
			),
			Action::None => {}
		}
	}

	/// Open a shared project in Enter, or make one from the Form Designer.
	fn server_panel(&mut self, ui: &mut egui::Ui, allow_create: bool) {
		let what = if allow_create {
			"Make a project that several people can enter into at once."
		} else {
			"Open an existing project that several people can enter into at once."
		};
		ui.label(egui::RichText::new(what).small().weak());
		let address = self.server_address_fields(ui, allow_create);
		let ready = if address {
			epi_data::db::is_url(self.server.project_address.trim())
		} else {
			!self.server.database.trim().is_empty()
		};
		let (mut open, mut make) = (false, false);
		ui.horizontal(|ui| {
			open = ui
				.add_enabled(ready, egui::Button::new(tr("Open project")))
				.clicked();
			if allow_create {
				make = ui
					.add_enabled(
						ready,
						egui::Button::new(tr("Make a new project there")),
					)
					.on_hover_text(format!("first form: {}", self.first_form))
					.clicked();
			}
		});
		if allow_create {
			self.base_setup_button(
				ui,
				ready && epi_data::project::check_name(self.first_form.trim())
					.is_ok(),
			);
		}
		if let Some(e) = &self.server.error {
			ui.label(egui::RichText::new(e).color(ui.visuals().error_fg_color));
		}
		if !open && !make {
			return;
		}
		self.path = if address {
			let input = self.server.project_address.trim().to_string();
			self.server.project_address =
				epi_data::postgres_security::stored_address(&input);
			input
		} else {
			self.server.url()
		};
		self.secret =
			(!self.server.password.is_empty()).then(|| self.server.password.clone());
		self.server.error = None;
		if make {
			let form = self.first_form.clone();
			let full = self.resolved().display().to_string();
			self.create_project(&full, &form);
			if let Some(e) = self.designer.create_error.take() {
				self.server.error = Some(e);
			}
		} else {
			self.open_project(None);
			if self.entry.is_none() && self.pending.is_none() {
				self.server.error = Some(self.status.clone());
			}
		}
	}

	/// Display either a pasted shared-project address or the individual fields.
	fn server_address_fields(&mut self, ui: &mut egui::Ui, allow_create: bool) -> bool {
		if !allow_create {
			ui.horizontal(|ui| {
				ui.label(tr("Project address"));
				ui.text_edit_singleline(&mut self.server.project_address);
			});
		}
		let address = !allow_create && !self.server.project_address.trim().is_empty();
		if address {
			ui.horizontal(|ui| {
				ui.label(tr("Password"));
				ui.add(egui::TextEdit::singleline(&mut self.server.password)
					.password(true));
			});
			epi_ui::postgres::edit(ui, &mut self.server.project_address);
		} else {
			Self::server_fields(ui, &mut self.server);
			if let Some(updated) = epi_ui::postgres::controls(ui, &self.server.url()) {
				match epi_data::postgres_security::security(&updated) {
					Ok(options) => {
						self.server.security = Some(options.mode);
						self.server.certificate = options.certificate;
					}
					Err(err) => self.status = format!("Security not changed: {err}"),
				}
			}
		}
		address
	}

	fn server_fields(ui: &mut egui::Ui, sv: &mut Server) {
		egui::Grid::new("server").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
			ui.label(tr("Server"));
			ui.horizontal(|ui| {
				ui.add(egui::TextEdit::singleline(&mut sv.host)
					.hint_text("localhost or 10.0.0.5")
					.desired_width(200.0));
				ui.label(tr("port"));
				ui.add(egui::TextEdit::singleline(&mut sv.port)
					.desired_width(60.0));
			});
			ui.end_row();
			ui.label(tr("Database"));
			ui.add(egui::TextEdit::singleline(&mut sv.database)
				.hint_text("e.g. survey")
				.desired_width(200.0));
			ui.end_row();
			ui.label(tr("User"));
			ui.add(egui::TextEdit::singleline(&mut sv.user)
				.hint_text("your server user name")
				.desired_width(200.0));
			ui.end_row();
			ui.label(tr("Password"));
			ui.add(egui::TextEdit::singleline(&mut sv.password)
				.password(true)
				.hint_text("if the server asks for one")
				.desired_width(200.0));
			ui.end_row();
		});
	}

	/// Import the .mdb/.accdb/.prj named in the box into ~/Documents/EpiInfo/<name>.db
	/// (a free name) and open it.
	fn import_project(&mut self) {
		self.import_error = None;
		let here = std::env::current_dir().unwrap_or_default();
		let from = epi_data::resolve(&here, &self.import_from);
		let stem = from
			.file_stem()
			.map(|s| s.to_string_lossy().to_string())
			.unwrap_or_else(|| "imported".into());
		let dest = (1..1000)
			.map(|n| {
				if n == 1 {
					format!("~/Documents/EpiInfo/{stem}.db")
				} else {
					format!("~/Documents/EpiInfo/{stem}{n}.db")
				}
			})
			.map(|p| epi_data::resolve(&here, &p))
			.find(|p| !p.exists())
			.unwrap_or_else(|| {
				epi_data::resolve(&here, "~/Documents/EpiInfo/imported.db")
			});
		match Project::import_mdb(&from, &dest) {
			Ok(_) => {
				self.path = dest.display().to_string();
				self.open_project(None);
				self.status = format!(
					"Imported {} into {}",
					from.display(),
					dest.display()
				);
				self.imported = Some((from, dest));
			}
			Err(e) => self.import_error = Some(format!("Could not import: {e}")),
		}
	}

	fn create_project(&mut self, path: &str, form: &str) {
		let url = epi_data::db::is_url(path);
		let mut p = epi_data::resolve(&std::env::current_dir().unwrap_or_default(), path);
		if p.extension().is_none() && !url {
			p.set_extension("db");
		}
		// what is shown: never the password
		let shown = if url {
			epi_data::postgres_security::stored_address(path)
		} else {
			p.display().to_string()
		};
		let form = if self.designer.clinic { "Patients" } else { form.trim() };
		self.designer.create_error = None;
		self.designer.existing = None;
		// check everything first, so a failed Create leaves no half-made file
		if let Err(e) = epi_data::project::check_name(form) {
			self.designer.create_error = Some(format!("Form name: {e}"));
			return;
		}
		if !url && p.exists() {
			self.designer.create_error =
				Some(format!("{} already exists.", p.display()));
			self.designer.existing = Some(p.display().to_string());
			return;
		}
		let name = if url {
			path.split('?')
				.next()
				.and_then(|base| base.rsplit('/').next())
				.filter(|d| !d.is_empty())
				.unwrap_or("Project")
				.to_string()
		} else {
			p.file_stem()
				.map(|s| s.to_string_lossy().to_string())
				.unwrap_or_else(|| "Project".into())
		};
		let made = Project::create_with(&p, &name, |pr| {
			if self.designer.clinic {
				clinic::install(pr)?;
			} else {
				pr.add_form(form)?;
			}
			Ok(())
		});
		match made {
			Ok(_) => {
				self.path =
					if url { shown.clone() } else { p.display().to_string() };
				self.open_project(Some(form));
				self.mode = Mode::Design;
				self.designer = Designer {
					new_project: self.designer.new_project.clone(),
					message: format!(
						"Project made: {shown}. Add fields to {form}.",
					),
					..Designer::default()
				};
			}
			Err(e) => {
				self.designer.create_error =
					Some(format!("Could not make the project: {e}"));
			}
		}
	}

	/// The file dialog the designer asked for: choices, a template or a sheet.
	fn design_file_dialog(&mut self, ui: &mut egui::Ui, w: &str) {
		let ctx = ui.ctx().clone();
		match w {
			"choices" => self.files.show(
				&ctx,
				"choices",
				"Load choices from a file",
				epi_ui::files::start_dir(""),
				("Choice lists", &["csv", "xlsx", "ods"]),
				None,
			),
			"background" => self.files.show(
				&ctx,
				"background",
				"Choose a background picture",
				epi_ui::files::start_dir(""),
				("Picture (PNG, JPEG)", &["png", "jpg", "jpeg", "webp"]),
				None,
			),
			"template" => self.files.show(
				&ctx,
				"template",
				"Add a template",
				templates::folder(),
				("Template (Sieben .json, Epi Info 7 .xml)", &["json", "xml"]),
				None,
			),
			_ => self.files.show(
				&ctx,
				"sheet",
				"Make a form from a spreadsheet",
				epi_ui::files::start_dir(""),
				(
					"Spreadsheet (Excel, CSV)",
					&["xlsx", "xls", "xlsm", "ods", "csv"],
				),
				None,
			),
		}
	}

	fn design_view(&mut self, ui: &mut egui::Ui) {
		if let Some(w) = self.designer.want_file.take() {
			self.design_file_dialog(ui, w);
		}
		if let Some(name) = self.designer.switch_to.take() {
			self.open_project(Some(&name));
			self.mode = Mode::Design;
		}
		if self.entry.is_none() {
			self.design_start(ui);
			return;
		}
		let Some(e) = &mut self.entry else { return };
		let d = &mut self.designer;
		// keep the form list current (new forms appear at once)
		match e.project.form_names() {
			Ok(forms) => self.forms = forms,
			Err(err) => {
				d.message = format!("The project's forms could not be listed: {err}")
			}
		}
		// one side panel at a time: while Properties is open the page gets
		// the outline's room (the canvas is where the work is)
		let properties_open = d.panel && d.arrange && !d.show_preview;
		egui::Panel::left("design-outline")
			.resizable(true)
			.default_size(250.0)
			.show_collapsible(ui, &mut !properties_open, |ui| {
				ui.horizontal(|ui| {
					if ui.selectable_label(
						d.arrange && !d.show_preview,
						tr("Page"),
					)
					.clicked() && design::leave(e, d)
					{
						d.arrange = true;
						d.show_preview = false;
					}
					if ui.selectable_label(
						(d.panel || !d.arrange) && !d.show_preview,
						tr("Properties"),
					)
					.clicked()
					{
						d.arrange = true;
						d.panel = true;
						d.show_preview = false;
					}
					if ui.selectable_label(d.show_preview, tr("Preview"))
						.clicked() && design::leave(e, d)
					{
						d.show_preview = true;
					}
				});
				egui::ScrollArea::vertical()
					.show(ui, |ui| design::outline(ui, e, d));
			});
		if d.arrange && !d.show_preview {
			if d.panel {
				properties_panel(ui, e, d);
			}
			canvas::designer(ui, e, d);
			return;
		}
		if d.preview.len() != e.form.fields.len() {
			d.preview = vec![String::new(); e.form.fields.len()];
		}
		let preview = |ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer| {
			// the editor may have just added or removed a field
			if d.preview.len() != e.form.fields.len() {
				d.preview = vec![String::new(); e.form.fields.len()];
			}
			let page_id = e.form.pages.get(d.page).map(|p| p.page_id);
			ui.label(egui::RichText::new("Preview").strong());
			ui.label(egui::RichText::new(
				"as it looks in Enter; typing here saves nothing",
			)
			.small()
			.weak());
			ui.separator();
			let shown = model::shown_for(&e.form, &e.rules, &d.preview);
			let calc = calculated(&e.form, &e.rules);
			fields_grid(
				ui,
				"preview",
				&e.form,
				page_id,
				&mut d.preview,
				&Extra { shown: &shown, calc: &calc, ..Default::default() },
			);
		};
		egui::CentralPanel::default().show(ui, |ui| {
			egui::ScrollArea::both().id_salt(("design-panel", d.show_preview)).show(
				ui,
				|ui| {
					if d.show_preview {
						preview(ui, e, d);
					} else {
						design::editor(ui, e, d);
					}
				},
			);
		});
	}
}

/// Properties beside the page: new and changed fields are filled in here
/// while the page stays in view (Epi Info 7's Field Definition, docked).
fn properties_panel(ui: &mut egui::Ui, e: &mut Entry, d: &mut design::Designer) {
	egui::Panel::right("design-properties")
		.resizable(true)
		.default_size(340.0)
		// rows wrap, so the page can take the room it needs
		.size_range(280.0..=720.0)
		.show(ui, |ui| {
			ui.horizontal(|ui| {
				ui.label(egui::RichText::new(tr("Properties")).strong());
				ui.with_layout(
					egui::Layout::right_to_left(egui::Align::Center),
					|ui| {
						if ui.button(tr("Close"))
							.on_hover_text(
								"Close Properties; the page stays",
							)
							.clicked() && design::leave(e, d)
						{
							d.panel = false;
						}
					},
				);
			});
			ui.separator();
			egui::ScrollArea::vertical()
				.id_salt("design-properties-scroll")
				.show(ui, |ui| design::editor(ui, e, d));
		});
}

/// Which fields are worked out by a rule (not typed).
fn calculated(
	form: &epi_data::project::Form,
	rules: &[(usize, epi_data::project::RuleKind, epi_analysis::program::Expr, String)],
) -> Vec<bool> {
	let mut c = vec![false; form.fields.len()];
	for (i, k, _, _) in rules {
		if *k == epi_data::project::RuleKind::Calculate {
			c[*i] = true;
		}
	}
	// filled by a Codes field: not typed either
	for (j, by) in model::filled_by(form).into_iter().enumerate() {
		if by.is_some() {
			c[j] = true;
		}
	}
	c
}

const ENTRY_GRID_WIDTH: f32 = 760.0;
const ENTRY_ZOOM_STEPS: [f32; 5] = [0.75, 1.0, 1.25, 1.5, 1.75];

/// The form's zoom: the size it was designed at (100%) unless the user
/// chose another with Ctrl +/−; Ctrl 0 goes back to 100%.
fn entry_zoom(
	ui: &egui::Ui,
	fixed: Option<f32>,
	_page_width: f32,
) -> (Option<f32>, f32) {
	let fit = 1.0;
	let current = fixed.unwrap_or(fit).clamp(0.75, 1.75);
	let next = ui.input_mut(|i| {
		let cmd = egui::Modifiers::COMMAND;
		if i.consume_key(cmd, egui::Key::Num0) {
			None
		} else if i.consume_key(cmd, egui::Key::Plus) || i.consume_key(cmd, egui::Key::Equals) {
			ENTRY_ZOOM_STEPS.into_iter().find(|&scale| scale > current + 0.01).or(fixed)
		} else if i.consume_key(cmd, egui::Key::Minus) {
			ENTRY_ZOOM_STEPS.into_iter().rev().find(|&scale| scale < current - 0.01).or(fixed)
		} else {
			fixed
		}
	});
	(next, next.unwrap_or(fit).clamp(0.75, 1.75))
}

/// The fields of one page as Enter shows them: prompt, input, error.
/// Fields hidden by a rule are left out; calculated ones cannot be typed in.
fn fields_grid(
	ui: &mut egui::Ui,
	id: &str,
	form: &epi_data::project::Form,
	page_id: Option<i64>,
	buf: &mut [String],
	extra: &Extra,
) -> Option<usize> {
	let mut clicked = None;
	let gps = model::gps_pairs(form);
	let custom =
		form.fields.iter().any(|f| Some(f.page_id) == page_id && f.layout_index.is_some());
	if custom
		|| form.fields
			.iter()
			.any(|f| Some(f.page_id) == page_id && f.def.prompt_position.is_some())
	{
		clicked = canvas::entry(ui, id, form, page_id, buf, extra, &gps);
		if custom {
			return clicked;
		}
	}
	let blocks = model::page_blocks(form, page_id, |i| {
		form.fields[i].def.prompt_position.is_none()
			&& extra.shown.get(i).copied().unwrap_or(true)
	});
	// one grid per block of rows (a group box's rows make one block)
	let grid = |ui: &mut egui::Ui,
	            buf: &mut [String],
	            clicked: &mut Option<usize>,
	            k: usize,
	            rows: &[Vec<usize>]| {
		// rows of headings only sit outside the grid, so a long heading
		// does not widen every field column (imported Epi Info 7 forms ran
		// off the right edge); the field rows between them share a grid
		let heading = |row: &Vec<usize>| {
			row.iter().all(|&i| form.fields[i].def.kind == FieldType::Label)
		};
		for (part, rows) in rows.chunk_by(|a, b| heading(a) == heading(b)).enumerate() {
			if heading(&rows[0]) {
				headings(ui, form, rows);
				continue;
			}
			let cols = rows.iter().map(Vec::len).max().unwrap_or(1) * 2;
			egui::Grid::new((id, k, part))
				.num_columns(cols)
				.spacing(egui::vec2(16.0, 8.0) * canvas::zoom())
				.min_col_width(if cols > 2 { 110.0 } else { 150.0 } * canvas::zoom())
				.show(ui, |ui| {
					let hit = grid_rows(ui, id, form, rows, buf, extra, &gps);
					*clicked = hit.or(*clicked);
				});
		}
	};
	for (k, (g, rows)) in blocks.iter().enumerate() {
		match g {
			Some(g) => {
				ui.add_space(4.0);
				egui::Frame::group(ui.style())
					.corner_radius(6.0)
					.inner_margin(8.0)
					.show(ui, |ui| {
						let t = &form.fields[*g].def;
						ui.label(egui::RichText::new(
							if t.prompt.is_empty() {
								&t.name
							} else {
								&t.prompt
							},
						)
						.strong());
						ui.add_space(4.0);
						grid(ui, buf, &mut clicked, k, rows);
					});
				ui.add_space(4.0);
			}
			None => grid(ui, buf, &mut clicked, k, rows),
		}
	}
	clicked
}

/// The rows of one grid; the field whose button or choice was pressed
/// (the last one, if several).
fn grid_rows(
	ui: &mut egui::Ui,
	id: &str,
	form: &epi_data::project::Form,
	rows: &[Vec<usize>],
	buf: &mut [String],
	extra: &Extra,
	gps: &[(usize, usize)],
) -> Option<usize> {
	let mut clicked = None;
	for row in rows {
		let multi = row.len() > 1;
		for &i in row {
			if cell(ui, (id, i), form, buf, extra, gps, multi) {
				clicked = Some(i);
			}
		}
		ui.end_row();
	}
	clicked
}

/// Rows of headings only, each heading on its own line.
fn headings(ui: &mut egui::Ui, form: &epi_data::project::Form, rows: &[Vec<usize>]) {
	for &i in rows.iter().flatten() {
		ui.label(egui::RichText::new(&form.fields[i].def.prompt).heading());
	}
}

/// A button per choice; returns the one clicked.
fn choice_buttons(ui: &mut egui::Ui, items: &[String]) -> Option<String> {
	let mut clicked = None;
	for c in items {
		if ui.button(c).clicked() {
			clicked = Some(c.clone());
		}
	}
	clicked
}

/// What is wrong with a typed DIALOG answer, if anything (empty is fine).
fn answer_problem(kind: &checkcode::AskKind, text: &str) -> Option<&'static str> {
	use checkcode::AskKind;
	if text.is_empty() {
		return None;
	}
	match kind {
		AskKind::Number if text.parse::<f64>().is_err() => Some("Type a number."),
		AskKind::Date if epi_data::DateTime::parse(text).is_none() => {
			Some("Type a date, e.g. 2024-03-01 or as set in Display.")
		}
		_ => None,
	}
}

/// The options of a drop-down list, one per line.
fn choose_text(ui: &mut egui::Ui, value: &mut String, options: &[String]) {
	for f in options {
		ui.selectable_value(value, f.clone(), f);
	}
}

/// The possible duplicates; returns the position of the one to open.
fn duplicate_rows(ui: &mut egui::Ui, hits: &[find::Hit]) -> Option<usize> {
	let mut selected = None;
	for hit in hits {
		if duplicate_row(ui, hit) {
			selected = Some(hit.number - 1);
		}
	}
	selected
}

/// Save: the window's one filled (primary) button while the record has
/// unsaved changes, a plain one otherwise.
enum SaveState {
	/// The first field to fix (its index) and the words to show.
	Fix(usize, String),
	Plain(String),
	None,
}

fn save_state_text(e: &Entry, changed: bool) -> SaveState {
	if let Some(&(i, _)) = e.errors.first() {
		let what = e.form.fields.get(i).map_or(String::new(), |f| {
			let prompt = f.def.prompt.trim().trim_end_matches(['?', ':', '*']).trim();
			if prompt.is_empty() { f.def.name.clone() } else { prompt.to_string() }
		});
		return SaveState::Fix(i, tr("Not saved: fix {field}").replace("{field}", &what));
	}
	if changed {
		SaveState::Plain(tr("Not saved yet").into())
	} else if matches!(e.at, Position::Record(_)) {
		SaveState::Plain(tr("Saved").into())
	} else {
		SaveState::None
	}
}

fn save_button(ui: &egui::Ui, changed: bool) -> egui::Button<'static> {
	if !changed {
		return icons::button(ui, Icon::Save, tr("Save"));
	}
	let p = epi_ui::fonts::palette(ui.visuals());
	let icon = icons::tinted(ui, Icon::Save, icons::Size::Small, p.primary_text);
	egui::Button::new((icon, egui::RichText::new(tr("Save")).color(p.primary_text)))
		.fill(p.primary)
		.corner_radius(epi_ui::fonts::RADIUS)
}

/// Yes and No as toggles: a click picks one, a second click clears it.
/// True when clicked.
fn yes_no_toggle(ui: &mut egui::Ui, text: &mut String) -> bool {
	let mut clicked = false;
	for v in ["Yes", "No"] {
		// framed both ways, so they read as buttons, not words
		if ui.add(egui::Button::new(v).selected(text == v)).clicked() {
			clicked = true;
			*text = if text == v { String::new() } else { v.into() };
		}
	}
	clicked
}

/// One possible duplicate: Open record N, then its values. True when
/// Open is clicked.
fn duplicate_row(ui: &mut egui::Ui, hit: &find::Hit) -> bool {
	ui.horizontal(|ui| {
		let open = ui.button(format!("Open record {}", hit.number)).clicked();
		for cell in &hit.cells {
			ui.label(cell);
		}
		open
	})
	.inner
}

/// A mirror field: another field's answer, shown again.
fn mirror_cell(
	ui: &mut egui::Ui,
	form: &epi_data::project::Form,
	buf: &[String],
	d: &epi_data::project::FieldDef,
) {
	// another field's answer, shown again (not typed, not stored)
	let src = d
		.mirror_of
		.as_deref()
		.and_then(|n| form.fields.iter().position(|f| f.def.name.eq_ignore_ascii_case(n)));
	let v = src.and_then(|k| buf.get(k)).cloned().unwrap_or_default();
	ui.label(egui::RichText::new(if v.is_empty() { "—".into() } else { v }).strong());
}

/// A related-form button with its record count; true when pressed.
fn related_button(
	ui: &mut egui::Ui,
	d: &epi_data::project::FieldDef,
	extra: &Extra,
	i: usize,
) -> bool {
	let title = &d.prompt;
	let n = extra.counts.get(i).copied().unwrap_or(0);
	let target = d.related.clone().unwrap_or_default();
	ui.button(egui::RichText::new(format!("{title} ({n}) →")).strong())
		.on_hover_text(format!("Open the {target} records of this record (saves it first)"))
		.clicked()
}

/// One field in the grid: its prompt and its input (two cells). True if
/// a related-form button or a choice was pressed.
fn cell(
	ui: &mut egui::Ui,
	key: (&str, usize),
	form: &epi_data::project::Form,
	buf: &mut [String],
	extra: &Extra,
	gps: &[(usize, usize)],
	narrow: bool,
) -> bool {
	let (_, i) = key;
	let d = &form.fields[i].def;
	cell_prompt(ui, d, extra, i, false);
	cell_input(ui, key, form, buf, extra, gps, narrow)
}

fn cell_prompt(
	ui: &mut egui::Ui,
	d: &epi_data::project::FieldDef,
	extra: &Extra,
	i: usize,
	single_line: bool,
) {
	if matches!(d.kind, FieldType::Label | FieldType::Group) {
		ui.heading(&d.prompt);
		return;
	}
	if d.kind == FieldType::Related {
		ui.label("");
		return;
	}
	if d.prompt.is_empty() {
		return;
	}
	let prompt = d.prompt.clone();
	let required = extra.required.get(i).copied().unwrap_or(d.required);
	let prompt = if required { format!("{prompt} *") } else { prompt };
	let font = epi_ui::fonts::entry_font(ui, &prompt);
	let text_p = if extra.high.get(i).copied().unwrap_or(false) {
		egui::RichText::new(prompt)
			.strong()
			.background_color(ui.visuals().selection.bg_fill)
	} else {
		egui::RichText::new(prompt)
	};
	let label = if single_line {
		let font = ui.style().override_font_id.clone().unwrap_or(font);
		egui::Label::new(text_p.font(font)).truncate()
	} else {
		egui::Label::new(text_p.family(font.family))
	};
	ui.add(label).on_hover_text(format!("{} ({})", d.name, d.kind.label()));
}

/// A Command Button: its click runs its Click check code (via the choice).
fn command_button(ui: &mut egui::Ui, d: &epi_data::project::FieldDef) -> bool {
	let size = ui.available_size().max(egui::vec2(16.0, 16.0));
	ui.add_sized(size, egui::Button::new(d.prompt.as_str())).clicked()
}

fn cell_input(
	ui: &mut egui::Ui,
	key: (&str, usize),
	form: &epi_data::project::Form,
	buf: &mut [String],
	extra: &Extra,
	gps: &[(usize, usize)],
	narrow: bool,
) -> bool {
	let (id, i) = key;
	let d = &form.fields[i].def;
	match d.kind {
		FieldType::Label | FieldType::Group => {
			ui.label("");
			return false;
		}
		FieldType::Mirror => {
			mirror_cell(ui, form, buf, d);
			return false;
		}
		FieldType::Related => return related_button(ui, d, extra, i),
		FieldType::CommandButton => return command_button(ui, d),
		_ => {}
	}
	let off = extra.disabled.get(i).copied().unwrap_or(false);
	let error = extra.errors.iter().find(|(k, _)| *k == i).map(|(_, m)| m.clone());
	// a longitude: its latitude, for the map link
	let lat_text = gps.iter().find(|(_, l)| *l == i).and_then(|(la, _)| buf.get(*la).cloned());
	// a field added this very frame has no value slot yet: it shows next frame
	// a list narrowed by another field's choice (a state's counties)
	let only = if d.kind == FieldType::Codes { model::narrowed(form, buf, i) } else { None };
	let Some(text) = buf.get_mut(i) else {
		ui.label("");
		return false;
	};
	let is_calc = extra.calc.get(i).copied().unwrap_or(false);
	let mut choice = false;
	let box_response = ui
		.vertical(|ui| {
			if d.kind == FieldType::Image {
				ui.add_enabled_ui(!d.read_only && !off, |ui| {
					photo_widget(
						ui,
						(id, i),
						text,
						extra.photos.and_then(|p| p.get(&i)),
					)
				});
			} else {
				choice = ui
					.add_enabled_ui(!d.read_only && !is_calc && !off, |ui| {
						field_widget(
							ui,
							(id, i),
							d,
							text,
							narrow,
							only.as_deref(),
						)
					})
					.inner;
			}
		})
		.response;
	let extras = |ui: &mut egui::Ui| {
		if is_calc {
			let by = model::filled_by(form)[i];
			let note = match by {
				Some(k) => format!(
					"from {}",
					if form.fields[k].def.prompt.is_empty() {
						&form.fields[k].def.name
					} else {
						&form.fields[k].def.prompt
					}
				),
				None => "calculated".into(),
			};
			ui.label(egui::RichText::new(note).small().weak());
		}
		if gps.iter().any(|(lat, _)| *lat == i) && text.trim().is_empty() {
			ui.label(
				egui::RichText::new(
					"or paste a whole location (16.6741, 97.2096 or a map link) to fill both",
				)
				.small()
				.weak(),
			);
		}
		if let Some(lat) = &lat_text {
			let (a, b) = (lat.trim().parse::<f64>(), text.trim().parse::<f64>());
			if let (Ok(a), Ok(b)) = (a, b) {
				if (-90.0..=90.0).contains(&a) && (-180.0..=180.0).contains(&b) {
					ui.hyperlink_to(
						egui::RichText::new("Show on map").small(),
						format!("https://www.openstreetmap.org/?mlat={a}&mlon={b}#map=16/{a}/{b}"),
					);
				}
			}
		}
		if let Some(m) = error {
			ui.label(egui::RichText::new(m).small().color(ui.visuals().error_fg_color));
		}
	};
	if d.prompt_position.is_some() {
		box_response.on_hover_ui(extras);
	} else {
		extras(ui);
	}
	choice
}

/// The id of field `i`'s box on the form, to see or move the cursor.
fn field_id(i: usize) -> egui::Id {
	field_widget_id(("fields", i))
}

fn field_widget_id((id, i): (&str, usize)) -> egui::Id {
	egui::Id::unique(("field", id, i))
}

/// The name of page `k` ("" if there is none).
fn page_name(e: &Entry, k: usize) -> String {
	e.form.pages.get(k).map(|p| p.name.clone()).unwrap_or_default()
}

/// Check code for a record just shown: Form Before (a newly opened form),
/// Record Before, Page Before. Returns a note when some code is skipped.
fn cc_new_record(e: &mut Entry, form_changed: bool) -> Option<String> {
	use checkcode::{Scope, When};
	e.cc_reset();
	let mut note = None;
	if form_changed {
		e.cc_run(&Scope::Form, When::Before);
		let skipped = e.cc.skipped();
		if !skipped.is_empty() {
			note = Some(format!(
				"This form's check code runs here, except: {}.",
				skipped.join(", ")
			));
		}
	}
	let fresh = e.at == Position::New && !e.changed();
	e.cc_run(&Scope::Record, When::Before);
	e.cc_run(&Scope::Page(page_name(e, e.page)), When::Before);
	if fresh {
		// starting values, as defaults: not typing
		e.saved = e.buf.clone();
	}
	note
}

/// Check code while moving within a record, in Epi Info's order: page
/// changed, field left, box/option/list chosen, field entered.
fn cc_moved(
	e: &mut Entry,
	prev_page: Option<usize>,
	left: Option<usize>,
	chosen: Option<usize>,
	entered: Option<usize>,
) {
	use checkcode::{Scope, When};
	if let Some(k) = prev_page.filter(|&k| k != e.page) {
		e.cc_run(&Scope::Page(page_name(e, k)), When::After);
		e.cc_run(&Scope::Page(page_name(e, e.page)), When::Before);
	}
	// the cursor left a field
	if let Some(a) = left {
		e.cc_run(&Scope::Field(e.form.fields[a].def.name.clone()), When::After);
	}
	// a box, option or list chosen
	if let Some(i) = chosen {
		let field = Scope::Field(e.form.fields[i].def.name.clone());
		e.cc_run(&field, When::Click);
		e.cc_run(&field, When::After);
	}
	if let Some(b) = entered {
		e.cc_run(&Scope::Field(e.form.fields[b].def.name.clone()), When::Before);
	}
}

/// Where a GOTO points: (field, page). A field name, a page name, a
/// relative page (+1, -1) or a page number.
fn goto_target(e: &Entry, t: &str) -> (Option<usize>, Option<usize>) {
	let field = e.form.fields.iter().position(|f| f.def.name.eq_ignore_ascii_case(t));
	let target_page = match field {
		Some(i) => e.form.pages.iter().position(|p| p.page_id == e.form.fields[i].page_id),
		None => {
			e.form.pages
				.iter()
				.position(|p| p.name.eq_ignore_ascii_case(t))
				.or_else(|| goto_relative_page(e.form.pages.len(), e.page, t))
				.or_else(|| {
					// a signed offset that lands outside the form stays put
					if t.starts_with('+') || t.starts_with('-') {
						return None;
					}
					t.parse::<usize>()
						.ok()
						.and_then(|k| k.checked_sub(1))
						.filter(|&k| k < e.form.pages.len())
				})
		}
	};
	(field, target_page)
}

/// A Date or Date-time field.
fn date_widget(
	ui: &mut egui::Ui,
	id: egui::Id,
	d: &epi_data::project::FieldDef,
	text: &mut String,
) {
	let order = epi_ui::fonts::date_order(ui.ctx());
	let compact = d.prompt_position.is_some();
	let size = ui.available_size();
	let row = ui.horizontal(|ui| {
		let hint = if d.kind == FieldType::Date {
			order.label().to_string()
		} else {
			format!("{} HH:MM", order.label())
		};
		// the box shows the date in the Display order; the record keeps
		// YYYY-MM-DD. While typing, what was typed stays as it is.
		let shown_id = id.with("shown");
		let focused = ui.memory(|m| m.has_focus(id));
		let mut shown = ui
			.data(|m| m.get_temp::<String>(shown_id))
			.filter(|_| focused)
			.unwrap_or_else(|| local_date(text, order));
		let response = ui.add(egui::TextEdit::singleline(&mut shown)
			.id(id)
			.desired_width(if compact { ui.available_width() } else { 160.0 * canvas::zoom() })
			.min_size(if compact { size } else { egui::Vec2::ZERO })
			.align(if compact {
				egui::Align2::LEFT_CENTER
			} else {
				egui::Align2::LEFT_TOP
			})
			.hint_text(hint));
		if response.changed() {
			let (date_part, rest) =
				shown.trim().split_once(' ').unwrap_or((shown.trim(), ""));
			*text = match order.read(date_part) {
				Some(day) if rest.is_empty() => day.to_string(),
				Some(day) => format!("{day} {rest}"),
				None => shown.trim().to_string(),
			};
		}
		if response.has_focus() {
			ui.data_mut(|m| m.insert_temp(shown_id, shown.clone()));
		} else {
			ui.data_mut(|m| m.remove::<String>(shown_id));
		}
		date_note(ui, &response, text, order, compact);
		let mut today = false;
		if compact {
			response.context_menu(|ui| {
				if ui.button(tr("Today")).clicked() {
					today = true;
					ui.close();
				}
			});
		} else {
			today = ui.small_button(tr("Today")).clicked();
		}
		if today {
			let now = epi_data::DateTime::local_now();
			*text = if d.kind == FieldType::Date {
				now.date().to_string()
			} else {
				now.to_string()
			};
		}
		response
	});
	let response = row.inner;
	if compact {
		return;
	}
	if let Some(why) = date_error(text, order, response.has_focus()) {
		ui.painter().rect_stroke(
			response.rect.expand(1.0),
			3.0,
			egui::Stroke::new(2.0, ui.visuals().error_fg_color),
			egui::StrokeKind::Outside,
		);
		ui.colored_label(ui.visuals().error_fg_color, why);
	}
}

/// The day portion of a Date or Date-time field.
fn entered_day(text: &str, order: epi_data::DateOrder) -> Option<epi_data::Date> {
	let text = text.trim();
	order.read(text.split_once(' ').map_or(text, |(day, _)| day))
}

fn date_error(text: &str, order: epi_data::DateOrder, focused: bool) -> Option<&'static str> {
	(!focused && !text.trim().is_empty() && entered_day(text, order).is_none())
		.then(|| tr("Not a real date: check the day and month"))
}

/// Under or on a date box: the date in words or "after today".
fn date_note(
	ui: &mut egui::Ui,
	response: &egui::Response,
	text: &str,
	order: epi_data::DateOrder,
	compact: bool,
) {
	match entered_day(text, order) {
		Some(day) if compact => {
			let future = day > epi_data::DateTime::local_now().date();
			if future {
				ui.painter().rect_stroke(
					response.rect.expand(1.0),
					3.0,
					egui::Stroke::new(1.5, ui.visuals().warn_fg_color),
					egui::StrokeKind::Outside,
				);
			}
			let tip = if future {
				format!("{} · {}", day.words(), tr("after today"))
			} else {
				day.words()
			};
			response.clone().on_hover_text(tip);
		}
		Some(day) => {
			ui.label(egui::RichText::new(day.words()).weak());
			// a soft check, never a block: a birth or onset date after
			// today is usually a typing slip
			if day > epi_data::DateTime::local_now().date() {
				ui.colored_label(ui.visuals().warn_fg_color, tr("after today"));
			}
		}
		None => {}
	}
}

/// A stored YYYY-MM-DD (with any time after it) in the Display order;
/// anything else as it is.
fn local_date(text: &str, order: epi_data::DateOrder) -> String {
	let (date_part, rest) = text.split_once(' ').unwrap_or((text, ""));
	match epi_data::Date::parse(date_part) {
		Some(day) if rest.is_empty() => order.write(day),
		// a time of 00:00:00 from an old Access record says nothing
		Some(day) if rest.trim() == "00:00:00" => order.write(day),
		Some(day) => format!("{} {rest}", order.write(day)),
		None => text.to_string(),
	}
}

/// Read a typed letter only while this list has keyboard focus.
fn typed_letter(response: &egui::Response) -> Option<char> {
	if !response.has_focus() {
		return None;
	}
	response.ctx.input(|input| {
		input.events.iter().find_map(|event| {
			let egui::Event::Text(s) = event else { return None };
			let mut chars = s.chars();
			let c = chars.next()?;
			(chars.next().is_none() && c.is_alphanumeric()).then_some(c)
		})
	})
}

/// Search after the current choice and wrap once at the end.
fn next_choice<'a>(
	choices: impl Iterator<Item = (usize, &'a str)>,
	current: Option<usize>,
	letter: char,
	comment: bool,
) -> Option<usize> {
	let prefix = letter.to_lowercase().to_string();
	let mut first = None;
	for (i, value) in choices {
		let caption = if comment {
			value.split_once('-').map_or(value, |(_, label)| label.trim())
		} else {
			value
		};
		if !value.to_lowercase().starts_with(&prefix)
			&& !caption.to_lowercase().starts_with(&prefix)
		{
			continue;
		}
		if current.is_none_or(|at| i > at) {
			return Some(i);
		}
		first.get_or_insert(i);
	}
	first
}

/// A list of choices (legal values or comment legal). True when chosen.
fn legal_widget(
	ui: &mut egui::Ui,
	i: (&str, usize),
	d: &epi_data::project::FieldDef,
	text: &mut String,
) -> bool {
	let mut choice = false;
	let shown = if text.is_empty() { "choose…".to_string() } else { text.clone() };
	// on a laid-out form: as wide as its box, so the ▼ is not cut off
	let width = if d.prompt_position.is_some() { ui.available_width() } else { 240.0 * canvas::zoom() };
	let combo = egui::ComboBox::from_id_salt(("combo", i.0, i.1))
		.width(width)
		.selected_text(shown)
		.show_ui(ui, |ui| {
			choice |= ui.selectable_value(text, String::new(), "(blank)").clicked();
			for c in &d.choices {
				choice |= ui
					.selectable_value(text, c.clone(), c)
					.on_hover_text(if d.kind == FieldType::CommentLegal {
						format!("stored as {}", comment_code(c))
					} else {
						String::new()
					})
					.clicked();
			}
		});
	if let Some(letter) = typed_letter(&combo.response) {
		let current = d.choices.iter().position(|c| c == text);
		let choices = d.choices.iter().map(String::as_str).enumerate();
		if let Some(i) =
			next_choice(choices, current, letter, d.kind == FieldType::CommentLegal)
		{
			text.clone_from(&d.choices[i]);
			return true;
		}
	}
	choice
}

/// A Time field.
fn time_widget(ui: &mut egui::Ui, id: egui::Id, text: &mut String) {
	ui.horizontal(|ui| {
		ui.add(egui::TextEdit::singleline(text)
			.id(id)
			.desired_width(90.0 * canvas::zoom())
			.hint_text("HH:MM"));
		if ui.small_button(tr("Now")).clicked() {
			let t = epi_data::DateTime::local_now().to_string();
			*text = t
				.split(' ')
				.nth(1)
				.map(|x| x.chars().take(5).collect())
				.unwrap_or_default();
		}
	});
}

/// A Codes field: pick a code; the linked fields fill in. True when picked.
fn codes_widget(
	ui: &mut egui::Ui,
	i: (&str, usize),
	d: &epi_data::project::FieldDef,
	text: &mut String,
	narrow: bool,
	only: Option<&[String]>,
) -> bool {
	let mut choice = false;
	let placed = d.prompt_position.is_some().then(|| ui.available_size());
	let w = |x: f32| placed.map_or(x * canvas::zoom() * if narrow { 0.6 } else { 1.0 }, |size| size.x);

	let shown = if text.is_empty() { "choose…".to_string() } else { text.clone() };
	let rows = || {
		let mut seen = std::collections::HashSet::new();
		d.code_table.iter().skip(1).filter(move |row| {
			row.first().is_some_and(|v| {
				!v.trim().is_empty()
					&& only.is_none_or(|o| o.contains(v))
					&& seen.insert(v.as_str())
			})
		})
	};
	let combo = egui::ComboBox::from_id_salt(("codes", i.0, i.1))
		.width(w(240.0))
		.selected_text(shown)
		.show_ui(ui, |ui| {
			choice |= ui.selectable_value(text, String::new(), "(blank)").clicked();
			let head = d.code_table.first().cloned().unwrap_or_default();
			// each choice once (a state has a row per county), and only
			// those allowed by the field that narrows it
			for row in rows() {
				let v = &row[0];
				// what else this choice fills, as a hint
				let fills: Vec<String> = head
					.iter()
					.zip(row)
					.skip(1)
					.map(|(h, c)| format!("{h}: {c}"))
					.collect();
				choice |= ui
					.selectable_value(text, v.clone(), v)
					.on_hover_text(fills.join(", "))
					.clicked();
			}
		});
	if let Some(letter) = typed_letter(&combo.response) {
		let values: Vec<_> = rows().map(|r| r[0].as_str()).collect();
		let current = values.iter().position(|&v| v == text.as_str());
		if let Some(i) =
			next_choice(values.iter().copied().enumerate(), current, letter, false)
		{
			*text = values[i].to_owned();
			return true;
		}
	}
	choice
}

/// Options display their labels and store their positions, starting at zero.
fn option_widget(ui: &mut egui::Ui, choices: &[String], text: &mut String) -> bool {
	let mut changed = false;
	ui.horizontal_wrapped(|ui| {
		for (i, label) in choices.iter().enumerate() {
			let radio = ui.radio(text.parse().ok() == Some(i), label);
			let index = if radio.clicked() {
				Some(i)
			} else {
				typed_letter(&radio).and_then(|letter| {
					next_choice(
						choices.iter().map(String::as_str).enumerate(),
						text.parse().ok(),
						letter,
						false,
					)
				})
			};
			if let Some(index) = index {
				*text = index.to_string();
				changed = true;
			}
		}
		if !text.is_empty() && ui.small_button(tr("clear")).clicked() {
			text.clear();
			changed = true;
		}
	});
	changed
}

/// The input for one field; edits `text` (see model::Buffer).
fn field_widget(
	ui: &mut egui::Ui,
	key: (&str, usize),
	d: &epi_data::project::FieldDef,
	text: &mut String,
	narrow: bool,
	only: Option<&[String]>,
) -> bool {
	let mut choice = false;
	let id = field_widget_id(key);
	let i = key;
	// side by side: inputs take less room
	let placed = d.prompt_position.is_some().then(|| ui.available_size());
	let w = |x: f32| placed.map_or(x * canvas::zoom() * if narrow { 0.6 } else { 1.0 }, |size| size.x);
	let minimum = placed.unwrap_or(egui::Vec2::ZERO);
	match d.kind {
		FieldType::Text | FieldType::Uppercase | FieldType::Number | FieldType::Phone => {
			// a number keeps room for a coordinate (16.674123) even side by side
			let w = if d.kind == FieldType::Number && placed.is_none() {
				w(140.0).max(110.0 * canvas::zoom())
			} else if d.kind == FieldType::Phone {
				placed.map_or(200.0 * canvas::zoom(), |size| size.x)
			} else {
				w(360.0)
			};
			let hint = match (d.kind, &d.lower, &d.upper) {
				(FieldType::Number, Some(l), Some(u)) => format!("{l} – {u}"),
				(FieldType::Phone, _, _) => "e.g. +95 9 123 456 789".into(),
				_ => String::new(),
			};
			let font = ui
				.style()
				.override_font_id
				.clone()
				.unwrap_or_else(|| epi_ui::fonts::entry_font(ui, text));
			let edit = egui::TextEdit::singleline(text)
				.font(font)
				.id(id)
				.desired_width(w)
				.min_size(minimum)
				.align(if placed.is_some() {
					egui::Align2::LEFT_CENTER
				} else {
					egui::Align2::LEFT_TOP
				})
				.hint_text(hint);
			if placed.is_some() {
				ui.add(edit.margin(egui::Margin::symmetric(1, 1)))
					.on_hover_text(text.as_str());
			} else {
				ui.add(edit);
			}
			if d.kind == FieldType::Uppercase && text.chars().any(|c| c.is_lowercase())
			{
				*text = text.to_uppercase();
			}
		}
		FieldType::Multiline => {
			let font = epi_ui::fonts::entry_font(ui, text);
			ui.add(egui::TextEdit::multiline(text)
				.font(font)
				.id(id)
				.desired_width(w(360.0))
				.min_size(minimum)
				.desired_rows(if placed.is_some() { 1 } else { 3 }));
		}
		FieldType::Date | FieldType::DateTime => date_widget(ui, id, d, text),
		FieldType::YesNo => choice |= ui.horizontal(|ui| yes_no_toggle(ui, text)).inner,
		FieldType::Checkbox => {
			let mut on = text == "Yes";
			if ui.checkbox(&mut on, "").changed() {
				choice = true;
				*text = if on { "Yes".into() } else { "No".into() };
			}
		}
		FieldType::Option => choice |= option_widget(ui, &d.choices, text),
		FieldType::LegalValues | FieldType::CommentLegal => {
			choice |= legal_widget(ui, i, d, text)
		}
		FieldType::Time => time_widget(ui, id, text),
		FieldType::AutoId => {
			ui.label(egui::RichText::new(if text.is_empty() {
				"made when the record starts"
			} else {
				text.as_str()
			})
			.monospace()
			.weak());
		}
		FieldType::Codes => choice |= codes_widget(ui, i, d, text, narrow, only),
		FieldType::Grid => grid_widget(ui, i, d, text),
		FieldType::Label
		| FieldType::Related
		| FieldType::Image
		| FieldType::Group
		| FieldType::CommandButton
		| FieldType::Mirror => {}
	}
	choice
}

/// The grid's table: headings, then one row each with a ✕ to remove it.
fn grid_table(
	ui: &mut egui::Ui,
	key: (&str, usize),
	d: &epi_data::project::FieldDef,
	rows: &mut [Vec<String>],
	changed: &mut bool,
	remove: &mut Option<usize>,
) {
	egui::Grid::new(("grid", key.0, key.1))
		.num_columns(d.grid.len() + 1)
		.spacing([8.0, 4.0])
		.striped(true)
		.show(ui, |ui| {
			for c in &d.grid {
				ui.label(egui::RichText::new(&c.text).small().strong());
			}
			ui.label("");
			ui.end_row();
			for (r, row) in rows.iter_mut().enumerate() {
				for (c, cell) in d.grid.iter().zip(row.iter_mut()) {
					let before = cell.clone();
					grid_cell(ui, key, r, c, cell);
					*changed |= *cell != before;
				}
				if ui.small_button(tr("✕"))
					.on_hover_text(tr("Remove this row"))
					.clicked()
				{
					*remove = Some(r);
				}
				ui.end_row();
			}
		});
}

/// Yes and No as two buttons; clicking the chosen one clears it.
fn yes_no(ui: &mut egui::Ui, cell: &mut String) {
	ui.horizontal(|ui| {
		for v in ["Yes", "No"] {
			if ui.selectable_label(cell.as_str() == v, v).clicked() {
				*cell = if cell.as_str() == v { String::new() } else { v.into() };
			}
		}
	});
}

/// One cell of a grid row: Yes/No buttons, a list of choices, or a box.
fn grid_cell(
	ui: &mut egui::Ui,
	key: (&str, usize),
	r: usize,
	c: &epi_data::project::GridColumn,
	cell: &mut String,
) {
	match c.kind {
		FieldType::YesNo => yes_no(ui, cell),
		FieldType::LegalValues if !c.choices.is_empty() => {
			egui::ComboBox::from_id_salt(("gridc", key.0, key.1, r, &c.name))
				.width(120.0)
				.selected_text(if cell.is_empty() {
					"…".to_string()
				} else {
					cell.clone()
				})
				.show_ui(ui, |ui| {
					ui.selectable_value(cell, String::new(), "(blank)");
					for ch in &c.choices {
						ui.selectable_value(cell, ch.clone(), ch);
					}
				});
		}
		k => {
			let (w, hint) = match k {
				FieldType::Number => (70.0, ""),
				FieldType::Date => (100.0, "YYYY-MM-DD"),
				_ => (140.0, ""),
			};
			ui.add_sized([w, 20.0], egui::TextEdit::singleline(cell).hint_text(hint));
		}
	}
}

/// A Grid field: a small table — a row per item, + Row, ✕ to remove.
fn grid_widget(
	ui: &mut egui::Ui,
	key: (&str, usize),
	d: &epi_data::project::FieldDef,
	text: &mut String,
) {
	let n = d.grid.len();
	let mut rows = model::grid_rows(text, n);
	let mut changed = false;
	let mut remove = None;
	egui::Frame::group(ui.style()).inner_margin(6.0).show(ui, |ui| {
		// wide tables scroll sideways rather than squeeze their cells
		egui::ScrollArea::horizontal().id_salt(("grid-scroll", key.0, key.1)).show(
			ui,
			|ui| {
				grid_table(ui, key, d, &mut rows, &mut changed, &mut remove);
			},
		);
		if ui.small_button(tr("+ Row")).clicked() {
			rows.push(vec![String::new(); n]);
			changed = true;
		}
	});
	if let Some(r) = remove {
		rows.remove(r);
		changed = true;
	}
	if changed {
		*text = model::grid_text(&rows);
	}
}

/// What the field grid shows beyond the typed values.
#[derive(Default)]
struct Extra<'a> {
	errors: &'a [(usize, String)],
	shown: &'a [bool],
	calc: &'a [bool],
	/// Related-form buttons: linked record counts, per field.
	counts: &'a [usize],
	/// Pictures stored in the record, per field.
	photos: Option<&'a std::collections::HashMap<usize, Vec<u8>>>,
	/// Check code's DISABLE, HIGHLIGHT and SET-REQUIRED, per field.
	disabled: &'a [bool],
	high: &'a [bool],
	required: &'a [bool],
}

/// An image field: the picture, a box for a file path (or drop a picture
/// on the window), Remove.
fn photo_widget(
	ui: &mut egui::Ui,
	key: (&str, usize),
	text: &mut String,
	stored: Option<&Vec<u8>>,
) {
	let t = text.trim().to_string();
	let is_stored = t.starts_with(model::STORED);
	let pic: Option<Result<egui::TextureHandle, String>> = if is_stored {
		stored.map(|b| thumbnail(ui.ctx(), b))
	} else if !t.is_empty() {
		Some(model::read_picture(&t).and_then(|b| thumbnail(ui.ctx(), &b)))
	} else {
		None
	};
	match &pic {
		Some(Ok(tex)) => {
			ui.add(egui::Image::new(tex)
				.max_size(egui::vec2(240.0, 180.0))
				.corner_radius(4.0));
		}
		Some(Err(m)) if !is_stored => {
			ui.label(egui::RichText::new(m).small().color(ui.visuals().warn_fg_color));
		}
		_ => {}
	}
	ui.horizontal(|ui| {
		if is_stored {
			ui.label(egui::RichText::new(&t).small().weak());
		} else {
			ui.add(egui::TextEdit::singleline(text)
				.id(egui::Id::unique(("photo", key.0, key.1)))
				.desired_width(300.0)
				.hint_text("picture file, or drop one on the window"));
		}
		if !text.is_empty() && ui.small_button(tr("Remove")).clicked() {
			text.clear();
		}
	});
}

/// A picture made small for the form, kept between frames.
fn thumbnail(ctx: &egui::Context, bytes: &[u8]) -> Result<egui::TextureHandle, String> {
	use std::hash::{Hash, Hasher};
	let mut h = std::collections::hash_map::DefaultHasher::new();
	bytes.len().hash(&mut h);
	bytes[..bytes.len().min(65536)].hash(&mut h);
	bytes[bytes.len().saturating_sub(65536)..].hash(&mut h);
	let id = egui::Id::unique(("thumb", h.finish()));
	if let Some(r) = ctx.data(|d| d.get_temp::<Result<egui::TextureHandle, String>>(id)) {
		return r;
	}
	let r = image::load_from_memory(bytes)
		.map_err(|_| "this picture could not be read".to_string())
		.map(|img| {
			let small = img.thumbnail(480, 480).to_rgba8();
			let size = [small.width() as usize, small.height() as usize];
			ctx.load_texture(
				format!("thumb{}", h.finish()),
				egui::ColorImage::from_rgba_unmultiplied(size, small.as_raw()),
				Default::default(),
			)
		});
	ctx.data_mut(|d| d.insert_temp(id, r.clone()));
	r
}

/// The Enter window, one screen part at a time.
impl App {
	/// The map pin picker fills the window while open.
	fn pin_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) -> bool {
		let Some(picker) = &mut self.pin else {
			return false;
		};
		if let Some((tag, path)) = self.files.take() {
			if tag == "pin" {
				match pin::Picker::open(&path, picker.pair, picker.location) {
					Ok(next) => *picker = next,
					Err(err) => self.status = err,
				}
			}
		}
		let mut close = false;
		egui::CentralPanel::default().show(ui, |ui| {
			ui.heading("Place a pin");
			if ui.button(tr("Choose boundary file…")).clicked() {
				self.files.show(
					ctx,
					"pin",
					"Choose boundaries",
					epi_ui::files::start_dir(&self.path),
					epi_ui::files::MAPS,
					None,
				);
			}
			picker.map(ui);
			let (accept, cancel) = ui
				.horizontal(|ui| {
					let can = picker.location.is_some();
					let accept = ui
						.add_enabled(can, egui::Button::new(tr("Accept")))
						.clicked();
					(accept, ui.button(tr("Cancel")).clicked())
				})
				.inner;
			if accept {
				if let (Some(entry), Some(location)) =
					(&mut self.entry, picker.location)
				{
					entry.place_pin(picker.pair, location);
				}
			}
			close |= accept || cancel;
			ui.label(&self.status);
		});
		if close {
			self.pin = None;
		}
		self.track_recovery();
		true
	}

	/// While an external program runs, wait for it.
	fn running_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) -> bool {
		let Some(child) = &mut self.running else {
			return false;
		};
		match child.try_wait() {
			Ok(Some(status)) => {
				self.status = format!("Program exited with {status}");
				self.running = None;
			}
			Err(err) => {
				self.status = err.to_string();
				self.running = None;
			}
			Ok(None) => {
				egui::CentralPanel::default().show(ui, |ui| {
					ui.label(tr("Waiting for the external program to close."));
				});
				ctx.request_repaint_after(std::time::Duration::from_millis(250));
				ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
				self.track_recovery();
				return true;
			}
		}
		false
	}

	/// Check code asked to run a program: ask first.
	fn launch_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) -> bool {
		let Some(launch) =
			self.entry.as_ref().and_then(|e| e.cc_out.launches.first()).cloned()
		else {
			return false;
		};
		let mut run = false;
		let mut skip = false;
		egui::CentralPanel::default().show(ui, |ui| {
			ui.heading("Run external program?");
			ui.label(launch.description());
			skip = ui.button(tr("Skip")).clicked()
				|| ui.input(|i| i.key_pressed(egui::Key::Escape));
			run = ui.button(tr("Run")).clicked();
		});
		if run {
			let path = self.resolved();
			let base = path
				.parent()
				.filter(|p| p.is_dir())
				.unwrap_or(std::path::Path::new("."));
			match launch.spawn(base) {
				Ok(child) if launch.wait => self.running = Some(child),
				Ok(mut child) => {
					std::thread::spawn(move || {
						epi_data::files::report("wait for the program", child.wait());
					});
				}
				Err(err) => self.status = format!("EXECUTE: {err}"),
			}
		}
		if run || skip {
			self.entry.as_mut().unwrap().cc_out.launches.remove(0);
		}
		ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
		self.track_recovery();
		true
	}

	/// Possible duplicate records: show them before going on.
	fn duplicates_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) -> bool {
		if self.duplicates.is_empty() {
			return false;
		}
		if ctx.input(|i| i.viewport().close_requested()) {
			ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
		}
		let mut selected = None;
		let mut close = false;
		egui::CentralPanel::default().show(ui, |ui| {
			ui.heading("Possible duplicate");
			close = ui.button(tr("Keep entering this record")).clicked()
				|| ui.input(|i| i.key_pressed(egui::Key::Escape));
			ui.label(tr("Opening a match discards unsaved changes to this record."));
			selected = egui::ScrollArea::both()
				.show(ui, |ui| duplicate_rows(ui, &self.duplicates))
				.inner;
		});
		if let (Some(i), Some(e)) = (selected, self.entry.as_mut()) {
			match e.show_record(Position::Record(i)) {
				Ok(_) => {
					e.cc_out = Default::default();
					close = true;
				}
				Err(err) => self.status = err.to_string(),
			}
		}
		if close {
			self.duplicates.clear();
		}
		self.track_recovery();
		true
	}

	/// A file was chosen in the file window; `tag` says what for.
	/// A spreadsheet chosen for a new form: the plan to check before making it.
	fn sheet_chosen(&mut self, p: &Path) {
		let name = p
			.file_stem()
			.map(|s| s.to_string_lossy().to_string())
			.unwrap_or_else(|| "Form".into());
		let mut taken = self.forms.clone();
		// the name typed beside the button, else one from the file
		let typed = self.designer.new_form.trim().to_string();
		let form_name = if typed.is_empty() {
			design::name_from_question(&name, &taken)
		} else {
			typed
		};
		let empty_form = self
			.entry
			.as_ref()
			.filter(|e| e.form.fields.is_empty() && e.records.is_empty())
			.map(|e| e.form.name.clone());
		let mut plan = design::SheetPlan {
			file: p.to_path_buf(),
			replace_empty: empty_form.is_some(),
			empty_form,
			..Default::default()
		};
		let ext = p.extension().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
		let names = match ext.as_str() {
			"xlsx" | "xls" | "xlsb" | "xlsm" | "ods" => epi_data::excel::sheet_names(p),
			_ => Ok(Vec::new()),
		};
		let setup = match names {
			Ok(names) if names.len() > 1 => plan.read_workbook(names, &mut taken),
			Ok(_) => epi_data::open(p, None)
				.map_err(|error| error.to_string())
				.and_then(|data| design::SheetForm::new(form_name, data))
				.map(|form| plan.forms.push(form)),
			Err(error) => Err(error.to_string()),
		};
		self.designer.message = match setup {
			Ok(()) => {
				self.designer.arrange = false;
				self.designer.show_preview = false;
				let workbook = plan.sheet_count > 1;
				self.designer.sheet = Some(plan);
				if workbook {
					String::new()
				} else {
					"Check the new form below, then press Make the form".into()
				}
			}
			Err(error) => format!("Could not read {}: {error}", p.display()),
		};
	}

	fn file_chosen(&mut self, tag: String, p: PathBuf) {
		let path = p.display().to_string();
		match tag.as_str() {
			"open" => {
				self.path = path;
				self.open_project(None);
			}
			"import" => {
				self.import_from = path;
				self.import_project();
			}
			"backup" => self.backup_to(&p),
			"merge" => self.merge_from(&p),
			"record-import" => self.open_record_import(&p, false),
			"offline-copy" => self.save_local_copy(&p),
			"package-receive" => self.open_package(&p),
			"package-save" => self.save_package(&p),
			"excel" => self.export_excel(&p),
			"new" => {
				self.designer.new_project = p;
				self.designer.existing = None;
				self.designer.create_error = None;
			}
			"template" => {
				if let Some(e) = &mut self.entry {
					let page_id =
						e.form.pages
							.get(self.designer.page)
							.map(|p| p.page_id);
					self.designer.message = match (read_template(&p), page_id) {
						(Ok(t), Some(pg)) => {
							let form = e.form.name.clone();
							let mut m = design::add_template(
								e,
								&form,
								pg,
								&t.template,
							);
							m.push_str(&keep_ei7_code(e, &t));
							m
						}
						(Err(err), _) => err,
						(_, None) => "Add a page first".into(),
					};
				}
			}
			"choices" => {
				if self.designer.import_draft.take().as_ref()
					== Some(&self.designer.draft)
				{
					match list_import::Import::open(&p, &self.designer.draft) {
						Ok(import) => {
							self.designer.list_import = Some(import)
						}
						Err(err) => self.designer.message = err,
					}
				} else {
					self.designer.message =
						"The field changed. Choose the file again.".into();
				}
			}
			"sheet" => self.sheet_chosen(&p),
			"background" => match std::fs::read(&p) {
				Ok(bytes) => {
					if let Some(canvas::Format::Background { draft, .. }) =
						&mut self.designer.format
					{
						draft.image = Some(bytes);
					}
				}
				Err(err) => {
					self.designer.message = format!("{}: {err}", p.display())
				}
			},
			_ => {}
		}
	}

	/// Keyboard shortcuts: save, new, next, previous, find.
	fn keys(&mut self, ctx: &egui::Context, message_open: bool) {
		let (save, new, next, prev, find) = ctx.input_mut(|i| {
			(
				i.consume_key(egui::Modifiers::COMMAND, egui::Key::S),
				i.consume_key(egui::Modifiers::COMMAND, egui::Key::N),
				i.consume_key(egui::Modifiers::NONE, egui::Key::PageDown),
				i.consume_key(egui::Modifiers::NONE, egui::Key::PageUp),
				i.consume_key(egui::Modifiers::COMMAND, egui::Key::F),
			)
		});
		if !message_open && find && self.mode == Mode::Enter {
			self.toggle_find();
		}
		if !message_open && save {
			self.act("Saved", Entry::save);
		}
		if !message_open && new {
			self.act("New record", |e| e.go(Position::New));
		}
		if !message_open && next {
			self.act("Next record", Entry::next);
		}
		if !message_open && prev {
			self.act("Previous record", Entry::previous);
		}
	}

	/// A picture dropped on the window goes into this page's image field.
	fn dropped_picture(&mut self, ctx: &egui::Context, message_open: bool) {
		let dropped: Vec<PathBuf> = ctx.input(|i| {
			i.raw.dropped_files
				.iter()
				.map(|f| f.path().to_path_buf())
				.filter(|p| !p.as_os_str().is_empty())
				.collect()
		});
		if let (false, Some(path), Mode::Enter, Some(e)) =
			(message_open, dropped.first(), self.mode, &mut self.entry)
		{
			let page_id = e.form.pages.get(e.page).map(|p| p.page_id);
			let shown = e.shown();
			let slots: Vec<usize> = (0..e.form.fields.len())
				.filter(|&i| {
					e.form.fields[i].def.kind == FieldType::Image
						&& Some(e.form.fields[i].page_id) == page_id
						&& shown.get(i).copied().unwrap_or(true) && !e.form.fields
						[i]
						.def
						.read_only
				})
				.collect();
			match slots.iter().find(|&&i| e.buf[i].is_empty()).or(slots.first()) {
				Some(&i) => {
					e.buf[i] = path.display().to_string();
					self.status = format!(
						"Picture put in {} (saved with the record)",
						e.form.fields[i].def.name
					);
				}
				None => self.status =
					"This page has no photo field to put the picture in."
						.into(),
			}
		}
	}
}

impl eframe::App for App {
	fn persist_egui_memory(&self) -> bool {
		self.shot.is_none()
	}

	fn raw_input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
		canvas::route_text_clipboard(ctx, input);
	}

	#[cfg(target_os = "macos")]
	fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
		epi_ui::lifecycle::close_shortcuts(ctx);
	}

	fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
		epi_ui::options::windows(ui.ctx(), false);
		epi_ui::report::bar(ui, "enter");
		self.files.set_parent(frame);
		self.frame_body(ui);
	}

	/// Save the record being edited when the window closes.
	fn on_exit(&mut self) {
		self.save_current();
		// saved: no copy needed; not saved (errors marked): keep it to offer
		self.track_recovery();
	}
}

impl App {
	/// Closing saves the field being designed, as moving on does; if it cannot
	/// be saved, ask before losing it. Open Check Code asks its own question.
	fn close_requested(&mut self, ctx: &egui::Context) {
		let check_code_unsaved = self.mode == Mode::Design
			&& self.designer.check_code.as_ref().is_some_and(|editor| editor.changed());
		if ctx.input(|i| i.viewport().close_requested()) && check_code_unsaved {
			ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
			if let Some(editor) = &mut self.designer.check_code {
				editor.ask_close = true;
			}
		}
		if !ctx.input(|i| i.viewport().close_requested()) || check_code_unsaved {
			return;
		}
		if self.confirm.is_some() || !self.save_current() {
			ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
		} else if !self.leave_design() {
			ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
			let why = self
				.designer
				.message
				.trim_start_matches("Not saved yet: ")
				.split(". Finish it")
				.next()
				.unwrap_or_default()
				.to_string();
			self.confirm = Some(Confirm::Unsaved(why));
		}
	}

	/// One frame of the window, without eframe's frame (tests drive it).
	fn frame_body(&mut self, ui: &mut egui::Ui) {
		let ctx = ui.ctx().clone();
		// first, so full-window screens (pin, running) can be captured too
		self.screenshot_step(&ctx);
		// A closing window or a Check Code message dismisses the map picker.
		if ctx.input(|i| i.viewport().close_requested()) || !self.cc_dialogs.is_empty() {
			self.pin = None;
		}
		if self.pin_screen(ui, &ctx)
			|| self.running_screen(ui, &ctx)
			|| self.launch_screen(ui, &ctx)
			|| self.duplicates_screen(ui, &ctx)
		{
			return;
		}
		let message_open = !self.cc_dialogs.is_empty()
			|| self.record_import.is_some()
			|| self.offline.dialog_open()
			|| self.base_setup.is_some();
		if message_open {
			ui.disable();
		}
		self.close_requested(&ctx);
		if let Some((tag, p)) = self.files.take() {
			self.file_chosen(tag, p);
		}
		self.keys(&ctx, message_open);
		self.dropped_picture(&ctx, message_open);

		egui::Panel::top("top").show(ui, |ui| {
			ui.add_space(6.0);
			self.top_bar(ui);
			ui.add_space(4.0);
			if self.mode == Mode::Enter {
				self.record_bar(ui);
				self.offline_bar(ui);
				ui.add_space(4.0);
			}
			if self.offer.is_some() {
				self.offer_bar(ui);
				ui.add_space(4.0);
			}
			if self.imported.is_some() {
				self.imported_note(ui);
				ui.add_space(4.0);
			} else if self.mode == Mode::Enter {
				self.backup_reminder(ui);
			}
		});
		let problems =
			self.entry.as_mut().map(|e| std::mem::take(&mut e.problems)).unwrap_or_default();
		for problem in problems {
			self.add_status(&problem);
		}
		egui::Panel::bottom("status").show(ui, |ui| {
			ui.label(egui::RichText::new(&self.status).weak());
		});
		if let Some(a) = self.designer.ask.take() {
			self.confirm = Some(match a {
				Ask::DeleteFieldData(id, name, n) => {
					Confirm::FieldData(id, name, n)
				}
				Ask::DeleteForm(f) => Confirm::Form(f),
			});
		}
		self.confirm_window(&ctx);
		self.leave_window(&ctx);
		self.notice_window(&ctx);
		self.merge_window(&ctx);
		self.record_import_window(&ctx);
		self.offline_window(&ctx);
		self.base_setup_window(&ctx);
		self.package_export_window(&ctx);
		if self.mode == Mode::Enter && self.find.is_none() && self.entry.is_some() {
			egui::Panel::left("enter-pages")
				.resizable(true)
				.default_size(170.0)
				.show(ui, |ui| self.page_panel(ui));
		}
		egui::CentralPanel::default().show(ui, |ui| {
			if self.mode == Mode::Design {
				self.design_view(ui);
			} else if self.entry.is_none() {
				self.welcome(ui);
			} else if self.find.is_some() {
				self.find_page(ui);
			} else {
				self.form_page(ui);
			}
		});
		if let (Mode::Design, Some(e)) = (self.mode, self.entry.as_mut()) {
			checkcode_window::show(&ctx, e, &mut self.designer);
		}
		self.cc_events(&ctx);
		self.jump_to_problem(&ctx);
		self.cc_dialog_window(&ctx);
		self.cc_ask_window(&ctx);
		self.track_recovery();
	}
}

/// `--check-code`: the Check Code window open (for screenshots).
fn open_check_code(app: &mut App, open: bool) {
	let Some(e) = app.entry.as_ref().filter(|_| open) else { return };
	match e.project.foreign_check_code(&e.form) {
		Ok(code) => {
			app.designer.check_code = Some(checkcode_edit::Editor::new(
				e.form.view_id,
				code,
				checkcode::Scope::Form,
				checkcode::When::After,
			));
		}
		Err(err) => app.status = format!("Could not open Check Code: {err}"),
	}
}

fn start_page(app: &mut App, page: usize, design: bool, tab_order: bool, field_picker: bool) {
	if let Some(e) = &mut app.entry {
		e.page = page.saturating_sub(1).min(e.form.pages.len().saturating_sub(1));
	}
	if design || tab_order || field_picker {
		app.mode = Mode::Design;
	}
	if let Some(e) = app.entry.as_ref().filter(|_| design || tab_order || field_picker) {
		app.designer.page = e.page;
		app.designer.quick = field_picker;
		if field_picker {
			// as after a right-click → New Field on an empty spot
			app.designer.new_position =
				e.form.pages
					.get(e.page)
					.map(|p| (p.page_id, egui::pos2(300.0, 330.0)));
		}
		if let Some(page) = e.form.pages.get(e.page).filter(|_| tab_order) {
			app.designer.tabs.show_on(page.page_id);
		}
	}
}

/// --select and --format: a selection and an open Format dialog, for
/// screenshots of the Form Designer.
fn screenshot_state(
	app: &mut App,
	select: Option<&str>,
	format: Option<&str>,
	source: Option<&Path>,
) {
	if let Some(source) = source.filter(|_| app.shot.is_some()) {
		// a Sieben copy: Bring in records; else an Epi Info 7 import
		if source.extension().is_some_and(|x| x.eq_ignore_ascii_case("db")) {
			app.merge_from(source);
		} else {
			app.open_record_import(source, true);
		}
	}
	if let (Some(names), Some(e)) = (select, &app.entry) {
		app.designer.selected = names
			.split(',')
			.filter_map(|n| e.form.field(n.trim()).map(|f| f.field_id))
			.collect();
	}
	app.designer.format = match format {
		Some("grid") => Some(canvas::Format::Grid),
		Some("page") => Some(canvas::Format::PageSetup),
		Some("font") => Some(canvas::Format::Font {
			input: false,
			font: epi_data::project::FontSpec::standard(),
		}),
		Some("background") => Some(canvas::Format::Background {
			draft: epi_data::project::Background {
				color: Some(0xFFFF_F4E0),
				image: None,
				layout: "None".into(),
			},
			all_pages: false,
		}),
		_ => None,
	};
}

/// --preview-to OUT.html: a page's browser preview, written without a window.
fn write_preview(file: &str, form: Option<&str>, page: usize, out: &str) -> Result<(), String> {
	let project = Project::open(std::path::Path::new(file)).map_err(|e| e.to_string())?;
	let e = Entry::open(project, form.unwrap_or_default()).map_err(|e| e.to_string())?;
	let page_id = e.form.pages.get(page.saturating_sub(1)).map_or(0, |p| p.page_id);
	std::fs::write(out, preview::html(&e.form, page_id)).map_err(|e| e.to_string())
}

fn screenshot_find(app: &mut App, query: Option<&str>) {
	if let (Some(q), Some(e)) = (query, &app.entry) {
		let mut f = find::FindView::default();
		for part in q.split(';') {
			if let Some((n, v)) = part.split_once('=') {
				f.chosen.push((n.trim().to_string(), v.trim().to_string()));
			}
		}
		f.run(e);
		app.find = Some(f);
	}
}

fn enter_window_options(
	persist_window: bool,
	persistence_path: Option<PathBuf>,
) -> eframe::NativeOptions {
	eframe::NativeOptions {
		viewport: epi_ui::viewport()
			.with_title("Enter — Epi Info Sieben")
			.with_inner_size([1280.0, 800.0])
			.with_min_inner_size([700.0, 500.0]),
		clipboard_shortcuts: false, // Route canvas keys before native text clipboard handling.
		persist_window,
		persistence_path,
		..epi_ui::lifecycle::native_options()
	}
}

fn main() -> eframe::Result {
	// portable (portable.txt beside the program): everything in Data/
	let portable = epi_ui::portable::setup();
	// a stop on a bug is written to logs/enter.log in the settings folder
	epi_ui::crash::install("enter");
	let mut args = std::env::args().skip(1);
	let (mut file, mut form, mut shot, mut theme, mut design, mut page) =
		(None, None, None, None, false, 1usize);
	let mut find_q: Option<String> = None;
	let mut pin_at: Option<String> = None;
	let (mut tab_order, mut field_picker, mut check_code) = (false, false, false);
	let mut demo = false;
	let mut import: Option<String> = None;
	let mut select: Option<String> = None;
	let mut format: Option<String> = None;
	let mut preview_to: Option<String> = None;
	let mut preview_import: Option<String> = None;
	while let Some(a) = args.next() {
		match a.as_str() {
			"--form" => form = args.next(),
			"--design" => design = true,
			"--tab-order" => tab_order = true,
			"--field-picker" => field_picker = true,
			"--check-code" => check_code = true,
			// --select A,B: those fields selected on the canvas (for screenshots)
			"--select" => select = args.next(),
			// the start window's "Try the sample project"
			"--demo" => demo = true,
			// --format grid|page|background|font: that Format dialog open (for screenshots)
			"--format" => format = args.next(),
			// --preview-to OUT.html: write the page's browser preview and stop (for checks)
			"--preview-to" => preview_to = args.next(),
			"--preview-import" => preview_import = args.next(),
			// --find NAME=VALUE: open Find with this search (for screenshots)
			"--find" => find_q = args.next(),
			// --pin LAT,LON: the pin picker there with the street map (for screenshots)
			"--pin" => pin_at = args.next(),
			// --import old.mdb: bring an Epi Info 7 project in, as Import does
			"--import" => import = args.next(),
			"--page" => page = args.next().and_then(|p| p.parse().ok()).unwrap_or(1),
			"--screenshot" => shot = args.next().map(PathBuf::from),
			"--theme" => {
				theme = match args.next().as_deref() {
					Some("light") => Some(egui::ThemePreference::Light),
					Some("dark") => Some(egui::ThemePreference::Dark),
					_ => None,
				}
			}
			f => file = Some(f.to_string()),
		}
	}
	if let (Some(out), Some(f)) = (&preview_to, &file) {
		return write_preview(f, form.as_deref(), page, out)
			.map_err(|e| eframe::Error::AppCreation(e.into()));
	}
	let options = enter_window_options(
		shot.is_none(),
		epi_ui::portable::settings(&portable, "enter"),
	);
	eframe::run_native(
		"EpiInfoEnter",
		options,
		Box::new(move |cc| {
			epi_ui::fonts::install_for_forms(&cc.egui_ctx);
			epi_ui::lifecycle::started(&cc.egui_ctx);
			icons::install(&cc.egui_ctx);
			if let Some(t) = theme {
				cc.egui_ctx.set_theme(t);
			}
			let shooting = shot.is_some();
			let mut app = App::new(file, form.clone(), shot);
			// the offer is shown in screenshots too (their settings folder
			// is their own); copies are only kept when someone is typing
			app.offer = recovery::waiting();
			app.recover_on = !shooting;
			if let Some(m) = import {
				app.import_from = m;
				app.import_project();
				if let (Some(f), Some(_)) = (&form, &app.entry) {
					app.open_project(Some(f));
				}
			}
			if demo {
				app.open_demo();
			}
			start_page(&mut app, page, design || check_code, tab_order, field_picker);
			open_check_code(&mut app, check_code);
			screenshot_state(
				&mut app,
				select.as_deref(),
				format.as_deref(),
				preview_import.as_deref().map(Path::new),
			);
			screenshot_find(&mut app, find_q.as_deref());
			let at = pin_at.as_deref().and_then(|p| p.split_once(','));
			if let Some((lat, lon)) = at
				.and_then(|(a, b)| a.trim().parse().ok().zip(b.trim().parse().ok()))
			{
				let countries = std::path::Path::new(epi_map::COUNTRIES);
				app.pin = pin::Picker::open(countries, (0, 0), Some((lat, lon)))
					.ok()
					.map(pin::Picker::with_street);
			}
			Ok(Box::new(app))
		}),
	)?;
	epi_ui::report::clean_exit("enter");
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn ui_texts(draw: impl FnMut(&mut egui::Ui)) -> Vec<String> {
		let ctx = egui::Context::default();
		let mut out = ctx.run_ui(Default::default(), draw);
		out.textures_delta.clear();
		out.shapes
			.into_iter()
			.filter_map(|s| match s.shape {
				egui::Shape::Text(t) => Some(t.galley.text().to_string()),
				_ => None,
			})
			.collect()
	}

	#[test]
	fn start_page_honors_design_without_a_project() {
		let mut app = App::new(None, None, None);
		for (design, tab_order, field_picker) in
			[(true, false, false), (false, true, false), (false, false, true)]
		{
			app.mode = Mode::Enter;
			start_page(&mut app, 1, design, tab_order, field_picker);
			assert_eq!(app.mode, Mode::Design);
			assert!(ui_texts(|ui| app.design_view(ui)).contains(&"New project".into()));
		}
	}

	#[test]
	fn enter_start_only_opens_existing_projects() {
		let mut app = App::new(None, None, None);
		app.recent.clear();
		let texts = ui_texts(|ui| app.welcome(ui));
		for wanted in ["Recent projects", "Open a shared project on a server (PostgreSQL)"]
		{
			assert!(texts.contains(&wanted.into()), "{wanted}: {texts:?}");
		}
		for unwanted in ["New project", "Blank form", "Clinic", "Make a new project there"]
		{
			assert!(!texts.contains(&unwanted.into()), "{unwanted}: {texts:?}");
		}
	}

	#[test]
	fn designer_start_makes_local_and_shared_projects() {
		let mut app = App::new(None, None, None);
		let texts = ui_texts(|ui| app.design_view(ui));
		for wanted in ["New project", "Blank form", "Clinic", "Create"] {
			assert!(texts.contains(&wanted.into()), "{wanted}: {texts:?}");
		}
		let texts = ui_texts(|ui| app.server_panel(ui, true));
		assert!(texts.contains(&"Make a new project there".into()), "{texts:?}");
	}

	#[test]
	fn switching_among_many_forms_restores_each_layout() {
		let path = std::env::temp_dir()
			.join(format!("sieben-forms-{}.db", std::process::id()));
		let mut project = Project::create(&path, "Study").unwrap();
		for n in 0..48 {
			let mut form = project.add_form(&format!("Visit{n:02}")).unwrap();
			if n == 47 {
				project.set_paper(&mut form, (780, 1104), true).unwrap();
			}
		}
		drop(project);
		let mut app =
			App::new(Some(path.display().to_string()), Some("Visit47".into()), None);
		app.mode = Mode::Design;
		assert_eq!(app.forms.len(), 48);
		app.designer.new_position = Some((1, egui::Pos2::ZERO));
		for name in ["Visit00", "Visit24", "Visit47"] {
			app.open_project(Some(name));
			let form = &app.entry.as_ref().unwrap().form;
			assert_eq!(form.name, name);
			assert_eq!(form.landscape, name == "Visit47");
			assert_eq!(
				form.paper,
				if name == "Visit47" { (780, 1104) } else { (780, 1016) }
			);
			assert!(app.designer.new_position.is_none());
		}
		drop(app);
		std::fs::remove_file(path).unwrap();
	}

	// RunTimeView.NextRecord loads before running Record Before; Assign
	// marks the view dirty and UnRollRecord saves it on departure.
	#[test]
	fn record_before_assignment_on_an_existing_record_is_saved_on_departure() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let file = dir.join("before-existing.db");
		let _ = std::fs::remove_file(&file);
		model::create_demo(&file).unwrap();
		let mut app =
			App::new(Some(file.display().to_string()), Some("Outbreak".into()), None);
		let e = app.entry.as_mut().unwrap();
		let id = e.form.fields.iter().position(|f| f.def.name == "CaseID").unwrap();
		let name = e.form.fields.iter().position(|f| f.def.name == "Name").unwrap();
		e.buf[id] = "A1".into();
		assert!(e.save().unwrap());
		let gid = e.current_id().unwrap();
		e.cc = checkcode::parse(
			"Record\nBefore\nASSIGN Name = \"visited\"\nEnd-Before\nEnd-Record",
			"Outbreak",
		);
		assert!(e.go(Position::Record(0)).unwrap());
		let ctx = egui::Context::default();
		ctx.run_ui(Default::default(), |_| app.cc_events(&ctx)).textures_delta.clear();
		let e = app.entry.as_mut().unwrap();
		assert!(e.changed());
		assert!(e.go(Position::New).unwrap());
		assert_eq!(model::load(&e.project, &e.form, &gid).unwrap()[name], "visited");
	}

	#[test]
	fn dialog_needs_a_new_keypress() {
		let mut app = App::new(None, None, None);
		let ctx = egui::Context::default();
		app.cc_dialogs.push((String::new(), "Check this value".into()));
		for (key, remaining) in [(egui::Key::Enter, 1), (egui::Key::Escape, 0)] {
			let event = egui::Event::Key {
				key,
				physical_key: Some(key),
				pressed: true,
				repeat: false,
				modifiers: egui::Modifiers::NONE,
			};
			let input = egui::RawInput { events: vec![event], ..Default::default() };
			ctx.run_ui(input, |_| {
				if key == egui::Key::Enter {
					app.cc_dialog_frame = ctx.cumulative_frame_nr();
				}
				app.cc_dialog_window(&ctx);
			})
			.textures_delta
			.clear();
			assert_eq!(app.cc_dialogs.len(), remaining);
		}
	}

	/// A message with GOTO, as CDC's samples write them: the message shows
	/// once; nothing runs while it is open; after OK the cursor is back in
	/// the field and the message does not come back by itself. A GOTO to a
	/// field on another page runs that page's Before.
	#[test]
	fn a_refused_save_names_the_field_and_goes_to_its_page() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let p = dir.join("refused.db");
		let _ = std::fs::remove_file(&p);
		model::create_demo(&p).unwrap();
		let mut app =
			App::new(Some(p.display().to_string()), Some("Outbreak".into()), None);
		let e = app.entry.as_mut().unwrap();
		let first = e.form.fields.iter().position(|f| f.page_id == e.form.pages[0].page_id);
		let first = first.unwrap();
		e.page = e.form.pages.len() - 1;
		e.errors = vec![(first, "Name is required".into())];
		let note = app.not_saved();
		assert!(note.contains("Name is required"), "{note}");
		let ctx = egui::Context::default();
		ctx.run_ui(Default::default(), |ui| app.jump_to_problem(ui.ctx()))
			.textures_delta
			.clear();
		assert_eq!(app.entry.as_ref().unwrap().page, 0);
		assert!(app.jump.is_none());
	}

	/// Type a project's path, Return, click a question once, Ctrl/Cmd+D.
	#[test]
	fn the_first_duplicate_key_works_after_typing_a_path() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let p = dir.join("typed-path.db");
		let _ = std::fs::remove_file(&p);
		model::create_demo(&p).unwrap();
		let mut app = App::new(None, None, None);
		app.mode = Mode::Design;
		app.path.clear();
		let ctx = egui::Context::default();
		epi_ui::fonts::install_for_forms(&ctx);
		let mut time = 0.0;
		let mut frame = |app: &mut App, events: Vec<egui::Event>| {
			time += 0.05;
			let mut input = egui::RawInput {
				events,
				time: Some(time),
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(1280.0, 800.0),
				)),
				..Default::default()
			};
			canvas::route_text_clipboard(&ctx, &mut input);
			let mut out = ctx.run_ui(input, |ui| app.frame_body(ui));
			out.textures_delta.clear();
			out.shapes
		};
		let key = |key, modifiers, pressed| egui::Event::Key {
			key,
			physical_key: None,
			pressed,
			repeat: false,
			modifiers,
		};
		let press = |pos, pressed| egui::Event::PointerButton {
			pos,
			button: egui::PointerButton::Primary,
			pressed,
			modifiers: Default::default(),
		};
		let place = |shapes: &[egui::epaint::ClippedShape], text: &str| {
			shapes.iter().find_map(|s| match &s.shape {
				egui::Shape::Text(t) if t.galley.text().contains(text) => {
					Some(t.pos + t.galley.size() / 2.0)
				}
				_ => None,
			})
		};
		frame(&mut app, vec![]);
		let shapes = frame(&mut app, vec![]);
		let at = place(&shapes, "or type a path").expect("the path box");
		frame(&mut app, vec![egui::Event::PointerMoved(at), press(at, true)]);
		frame(&mut app, vec![press(at, false)]);
		// a tool typed the path, and the key-up of its "d" never came
		frame(
			&mut app,
			vec![
				key(egui::Key::D, Default::default(), true),
				egui::Event::Text(p.display().to_string()),
			],
		);
		frame(&mut app, vec![key(egui::Key::Enter, Default::default(), true)]);
		frame(&mut app, vec![key(egui::Key::Enter, Default::default(), false)]);
		frame(&mut app, vec![]);
		let shapes = frame(&mut app, vec![]);
		let before = app.entry.as_ref().expect("opened").form.fields.len();
		let page = app.entry.as_ref().unwrap().form.pages[0].page_id;
		let prompt = app.entry.as_ref().unwrap().form.fields.iter()
			.find(|f| f.page_id == page && f.def.name == "Age").unwrap().def.prompt.clone();
		let at = place(&shapes, &prompt).expect("the question");
		frame(&mut app, vec![egui::Event::PointerMoved(at)]);
		frame(&mut app, vec![press(at, true)]);
		frame(&mut app, vec![press(at, false)]);
		frame(&mut app, vec![]);
		frame(&mut app, vec![key(egui::Key::D, egui::Modifiers::COMMAND, true)]);
		frame(&mut app, vec![key(egui::Key::D, egui::Modifiers::COMMAND, false)]);
		assert_eq!(app.entry.as_ref().unwrap().form.fields.len(), before + 1);
	}

	#[test]
	fn message_then_goto_is_modal_and_does_not_loop() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let p = dir.join("modal.db");
		let _ = std::fs::remove_file(&p);
		model::create_demo(&p).unwrap();
		let app = App::new(Some(p.display().to_string()), Some("Outbreak".into()), None);
		let page2 = app.entry.as_ref().unwrap().form.pages[1].name.clone();
		let code = format!("Field Age\n\tAfter\n\t\tIF Age > 100 THEN\n\t\t\tDIALOG \"Check the age\"\n\t\t\tGOTO Age\n\t\tEND\n\tEnd-After\nEnd-Field\nField Name\n\tAfter\n\t\tGOTO Onset\n\tEnd-After\nEnd-Field\nPage [{page2}]\n\tBefore\n\t\tASSIGN Name = \"page 2 seen\"\n\tEnd-Before\nEnd-Page");
		let db = epi_data::db::Db::open(&p.display().to_string()).unwrap();
		db.exec(
			"UPDATE metaViews SET CheckCode = ?1 WHERE Name = 'Outbreak'",
			&[epi_data::db::Val::Text(code)],
		)
		.unwrap();
		drop(db);
		let mut app =
			App::new(Some(p.display().to_string()), Some("Outbreak".into()), None);
		let ctx = egui::Context::default();
		// a frame: the Age box drawn (as the form page draws it), then the
		// events, as in the app
		let frame = |app: &mut App, ctx: &egui::Context| {
			let mut out = ctx.run_ui(Default::default(), |ui| {
				let i = app
					.entry
					.as_ref()
					.unwrap()
					.form
					.fields
					.iter()
					.position(|f| f.def.name == "Age")
					.unwrap();
				let mut t = app.entry.as_ref().unwrap().buf[i].clone();
				ui.add(egui::TextEdit::singleline(&mut t)
					.id(egui::Id::unique(("field", "fields", i))));
				app.cc_events(&ui.ctx().clone());
			});
			out.textures_delta.clear();
		};
		frame(&mut app, &ctx); // record and page Before
		let idx = |app: &App, n: &str| {
			app.entry
				.as_ref()
				.unwrap()
				.form
				.fields
				.iter()
				.position(|f| f.def.name == n)
				.unwrap()
		};
		let (age, name) = (idx(&app, "Age"), idx(&app, "Name"));
		app.entry.as_mut().unwrap().buf[age] = "150".into();
		app.cc_focus = Some(age); // the cursor leaves Age (no field focused now)
		frame(&mut app, &ctx);
		assert_eq!(app.cc_dialogs.len(), 1);
		assert_eq!(app.cc_goto.as_deref(), Some("Age"));
		let visit = app.entry.as_ref().unwrap().shown;
		app.act("New", |e| e.go(Position::New));
		assert_eq!(app.entry.as_ref().unwrap().shown, visit);
		assert!(!app.save_current());
		frame(&mut app, &ctx);
		frame(&mut app, &ctx);
		assert_eq!(app.cc_dialogs.len(), 1, "modal: nothing more while it is open");
		app.cc_dialogs.clear(); // OK
		frame(&mut app, &ctx); // the GOTO: focus asked for Age
		assert_eq!(app.cc_wait, Some(age));
		frame(&mut app, &ctx); // focus is in Age now: no After, no loop
		frame(&mut app, &ctx);
		assert_eq!(app.cc_focus, Some(age), "the cursor is back in Age");
		assert!(app.cc_dialogs.is_empty(), "the message must not come back by itself");
		// GOTO onto page 2 runs its Before
		app.entry.as_mut().unwrap().buf[age] = "30".into();
		app.cc_focus = Some(name);
		ctx.memory_mut(|m| m.surrender_focus(egui::Id::unique(("field", "fields", age))));
		let mut out = ctx.run_ui(Default::default(), |ui| {
			let ctx = ui.ctx().clone();
			ctx.memory_mut(|m| m.stop_text_input());
			app.cc_events(&ctx);
		});
		out.textures_delta.clear();
		let e = app.entry.as_ref().unwrap();
		assert_eq!(e.page, 1);
		assert_eq!(e.buf[name], "page 2 seen");
	}

	/// `GOTO +1` / `GOTO -1` move relative to the current page and stay
	/// put when there is no page beyond the first/last, as CDC does.
	#[test]
	fn goto_relative_page_offsets() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let p = dir.join("goto-relative.db");
		let _ = std::fs::remove_file(&p);
		model::create_demo(&p).unwrap();

		// `Name` is on page 1, `Onset` on page 2; leaving the field runs
		// its After block and the GOTO it contains.
		let drive = |goto: &str, from: &str| {
			let code = format!("Field Name\n\tAfter\n\t\tGOTO {goto}\n\tEnd-After\nEnd-Field\nField Onset\n\tAfter\n\t\tGOTO {goto}\n\tEnd-After\nEnd-Field");
			let db = epi_data::db::Db::open(&p.display().to_string()).unwrap();
			db.exec(
				"UPDATE metaViews SET CheckCode = ?1 WHERE Name = 'Outbreak'",
				&[epi_data::db::Val::Text(code)],
			)
			.unwrap();
			drop(db);
			let mut app = App::new(
				Some(p.display().to_string()),
				Some("Outbreak".into()),
				None,
			);
			let ctx = egui::Context::default();
			let i = app
				.entry
				.as_ref()
				.unwrap()
				.form
				.fields
				.iter()
				.position(|f| f.def.name == from)
				.unwrap();
			let page = app.entry.as_ref().unwrap().form.fields[i].page_id;
			let field_page = app
				.entry
				.as_ref()
				.unwrap()
				.form
				.pages
				.iter()
				.position(|p| p.page_id == page)
				.unwrap();
			app.entry.as_mut().unwrap().page = field_page;
			let run = |app: &mut App, ctx: &egui::Context| {
				let mut out = ctx.run_ui(Default::default(), |ui| {
					let ctx = ui.ctx().clone();
					app.cc_events(&ctx);
				});
				out.textures_delta.clear();
			};
			run(&mut app, &ctx); // record and page Before
			app.cc_focus = Some(i); // the cursor leaves `from`
			run(&mut app, &ctx); // its After runs the GOTO
			app.entry.as_ref().unwrap().page
		};

		assert_eq!(drive("+1", "Name"), 1, "+1 from page 1 goes to page 2");
		assert_eq!(drive("+1", "Onset"), 1, "+1 past the last page stays there");
		assert_eq!(drive("-1", "Onset"), 0, "-1 from page 2 goes to page 1");
		assert_eq!(drive("-1", "Name"), 0, "-1 before the first page stays there");
	}

	/// Save right after typing: the field's After block runs first, so its
	/// value is saved with the record; a block that shows a message keeps
	/// the record where it is.
	#[test]
	fn field_after_runs_before_save() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let p = dir.join("flush.db");
		let _ = std::fs::remove_file(&p);
		model::create_demo(&p).unwrap();
		let code = "Field Age\n\tAfter\n\t\tIF Age > 100 THEN\n\t\t\tDIALOG \"Check the age\"\n\t\tELSE\n\t\t\tASSIGN Name = \"aged \" & Age\n\t\tEND\n\tEnd-After\nEnd-Field";
		let db = epi_data::db::Db::open(&p.display().to_string()).unwrap();
		db.exec(
			"UPDATE metaViews SET CheckCode = ?1 WHERE Name = 'Outbreak'",
			&[epi_data::db::Val::Text(code.into())],
		)
		.unwrap();
		drop(db);
		let mut app =
			App::new(Some(p.display().to_string()), Some("Outbreak".into()), None);
		let idx = |app: &App, n: &str| {
			app.entry
				.as_ref()
				.unwrap()
				.form
				.fields
				.iter()
				.position(|f| f.def.name == n)
				.unwrap()
		};
		let (age, name, id) = (idx(&app, "Age"), idx(&app, "Name"), idx(&app, "CaseID"));
		let e = app.entry.as_mut().unwrap();
		e.buf[id] = "A1".into();
		e.buf[age] = "40".into();
		app.cc_focus = Some(age); // the cursor is still in Age
		app.act("Saved", Entry::save);
		let e = app.entry.as_ref().unwrap();
		assert_eq!(e.records.len(), 1, "{}", app.status);
		let stored = model::load(&e.project, &e.form, &e.records[0].global_id).unwrap();
		assert_eq!(stored[name], "aged 40");
		// a message: the save waits
		let e = app.entry.as_mut().unwrap();
		e.buf[age] = "101".into();
		app.cc_focus = Some(age);
		app.toggle_find();
		assert!(app.find.is_none());
		let e = app.entry.as_ref().unwrap();
		assert_eq!(
			model::load(&e.project, &e.form, &e.records[0].global_id).unwrap()[age],
			"40"
		);
		assert_eq!(e.cc_out.dialogs.len(), 1);
	}

	#[test]
	fn invalid_record_survives_form_switch_and_find() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join("failed-switch.db");
		let _ = std::fs::remove_file(&path);
		model::create_demo(&path).unwrap();
		let mut app =
			App::new(Some(path.display().to_string()), Some("Outbreak".into()), None);
		let entry = app.entry.as_mut().unwrap();
		let name = entry.form.fields.iter().position(|f| f.def.name == "Name").unwrap();
		entry.buf[name] = "unsaved name".into(); // CaseID is required
		app.path = "another.mdb".into();
		app.open_project(None);
		app.toggle_find();
		assert!(app.find.is_none());
		assert_eq!(app.path, path.display().to_string());
		let entry = app.entry.as_ref().unwrap();
		assert_eq!(entry.buf[name], "unsaved name");
		assert!(!entry.errors.is_empty());
	}

	/// A required field's message goes once the field is filled in, and
	/// opening the Dashboard with unsaved typing asks instead of saving.
	#[test]
	fn fixed_field_loses_its_message_and_leaving_asks() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join("fixed-message.db");
		let _ = std::fs::remove_file(&path);
		model::create_demo(&path).unwrap();
		let mut app =
			App::new(Some(path.display().to_string()), Some("Outbreak".into()), None);
		let e = app.entry.as_mut().unwrap();
		let before = e.records.len();
		e.go(Position::New).unwrap();
		let idx = |e: &Entry, n: &str| {
			e.form.fields.iter().position(|f| f.def.name == n).unwrap()
		};
		let (name, case) = (idx(e, "Name"), idx(e, "CaseID"));
		e.buf[name] = "half typed".into(); // CaseID is required
		assert!(!app.save_current());
		let e = app.entry.as_mut().unwrap();
		assert!(e.errors.iter().any(|(i, _)| *i == case));
		e.buf[case] = "z9".into();
		e.drop_fixed_errors();
		assert!(!e.errors.iter().any(|(i, _)| *i == case));
		// More → Dashboard: nothing saved, the question is asked
		app.open_in("Dashboard", &[]);
		assert!(matches!(app.leaving, Some(Leave::Open(..))));
		assert_eq!(app.entry.as_ref().unwrap().records.len(), before);
	}

	/// Back up, then Excel with labels: both say what they did; the backup
	/// reminder goes once there is a backup.
	#[test]
	fn backup_and_excel_export() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests/keep");
		let _ = std::fs::remove_dir_all(&dir);
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join("keep.db");
		model::create_demo(&path).unwrap();
		let mut app =
			App::new(Some(path.display().to_string()), Some("Outbreak".into()), None);
		let age = |app: &App| app.entry.as_ref().unwrap().project.last_backup().unwrap();
		assert!(age(&app).is_none());
		let copy = dir.join("keep-backup.db");
		app.backup_to(&copy);
		assert!(copy.is_file() && age(&app).is_some(), "{:?}", app.notice);
		assert_eq!(app.backup_age, Some(Some(0)));
		let xlsx = dir.join("Outbreak.xlsx");
		app.export_excel(&xlsx);
		assert!(
			app.notice.as_deref().unwrap().contains("record(s) of Outbreak"),
			"{:?}",
			app.notice
		);
		let back = epi_data::open(&xlsx, None).unwrap();
		let n = app.entry.as_ref().unwrap().records.len();
		assert_eq!(back.rows(), n);
		let ill = back.column("Ill").unwrap();
		assert!((0..n).all(|i| matches!(
			ill.data.display(i).as_deref(),
			Some("Yes") | Some("No") | None
		)));
	}

	/// Last time's unsaved typing comes back on the right record, not yet
	/// saved; if that record was removed meanwhile, as a new record.
	#[test]
	fn restore_brings_the_typing_back() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let p = dir.join("restore.db");
		let _ = std::fs::remove_file(&p);
		model::create_demo(&p).unwrap();
		let mut app =
			App::new(Some(p.display().to_string()), Some("Outbreak".into()), None);
		let e = app.entry.as_mut().unwrap();
		let name = e.form.fields.iter().position(|f| f.def.name == "Name").unwrap();
		let id = e.form.fields.iter().position(|f| f.def.name == "CaseID").unwrap();
		e.go(Position::New).unwrap();
		e.buf[id] = "A1".into();
		e.buf[name] = "Aye Aye".into();
		assert!(e.save().unwrap());
		let gid = e.records[0].global_id.clone();

		let typed = |n: &str| {
			vec![
				("CaseID".to_string(), "A1".to_string()),
				("Name".to_string(), n.to_string()),
			]
		};
		app.offer = Some(recovery::Pending {
			project: p.display().to_string(),
			form: "Outbreak".into(),
			record: Some(gid.clone()),
			values: typed("Aye Aye Myint"),
		});
		app.restore();
		let e = app.entry.as_ref().unwrap();
		assert_eq!(e.at, Position::Record(0));
		assert_eq!(e.buf[name], "Aye Aye Myint");
		assert!(e.changed(), "restored, not saved yet");
		assert!(app.offer.is_none());

		// the record gone: the typing becomes a new record
		app.offer = Some(recovery::Pending {
			project: p.display().to_string(),
			form: "Outbreak".into(),
			record: Some("no-such-record".into()),
			values: typed("Ba Ba"),
		});
		app.restore();
		let e = app.entry.as_ref().unwrap();
		assert_eq!(e.at, Position::New);
		assert_eq!(e.buf[name], "Ba Ba");
		assert!(app.status.contains("new record"), "{}", app.status);
	}

	/// The crash of 2026-11-30: a field added while drawing (the preview
	/// below the editor) left fewer values than fields. Drawing such a page
	/// must not panic; the new field simply waits for the next frame.
	/// Create refuses an existing file and a bad form name, says so by the
	/// button, and never leaves a half-made file behind.
	#[test]
	fn create_explains_and_leaves_nothing_half_made() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let p = dir.join("made.db");
		let _ = std::fs::remove_file(&p);
		let mut app = App::new(None, None, None);
		app.create_project(&p.display().to_string(), "bad name");
		assert!(app.designer.create_error.as_deref().unwrap().contains("Form name"));
		assert!(!p.exists());
		app.create_project(&p.display().to_string(), "Cases");
		assert!(p.exists() && app.entry.is_some() && app.mode == Mode::Design);
		let mut again = App::new(None, None, None);
		again.create_project(&p.display().to_string(), "Cases");
		assert!(again.designer.create_error.as_deref().unwrap().contains("already exists"));
		assert_eq!(
			again.designer.existing.as_deref(),
			Some(p.display().to_string().as_str())
		);
	}

	#[test]
	fn legacy_project_restores_labels_and_groups_on_the_canvas() {
		let dir = tempfile::tempdir_in(std::env::temp_dir()).unwrap();
		let file = dir.path().join("legacy.db");
		let mut project = Project::create(&file, "Study").unwrap();
		let page = project.add_form("Cases").unwrap().pages[0].page_id;
		for (name, kind, top) in [
			("Title", FieldType::Label, 0.1),
			("Symptoms", FieldType::Group, 0.3),
			("Onset", FieldType::Date, 0.4),
		] {
			let mut field = epi_data::project::FieldDef::new(name, name, kind);
			field.prompt_position = Some((0.1, top));
			field.left = 0.2;
			field.top = top;
			project.add_field("Cases", page, &field).unwrap();
		}
		let db = epi_data::db::Db::sqlite(&file).unwrap();
		// These fields have only a control position in the older project.
		db.batch("UPDATE metaFields SET PromptLeftPositionPercentage = NULL,
		          PromptTopPositionPercentage = NULL WHERE Name IN ('Title', 'Symptoms')")
			.unwrap();
		let before = canvas::page_layout(&project.form("Cases").unwrap(), page).1;
		drop(project);
		db.batch("ALTER TABLE metaFields DROP COLUMN LayoutIndex;
		          ALTER TABLE metaFields DROP COLUMN ManualPlacement")
			.unwrap();
		let project = Project::open(&file).unwrap();
		let form = project.form("Cases").unwrap();
		let after = canvas::page_layout(&form, page).1;
		assert_eq!(after.len(), 3);
		for (before, after) in before.iter().zip(&after) {
			assert!(form.fields[after.index].def.prompt_position.is_some());
			assert_eq!(after.prompt, before.prompt);
			assert_eq!(after.control, before.control);
			assert_eq!(after.single, before.single);
		}
		assert!(after[0].single && after[1].single);

		db.batch("UPDATE metaFields SET ManualPlacement = 0 WHERE Name = 'Onset'").unwrap();
		let form = Project::open(&file).unwrap().form("Cases").unwrap();
		assert!(form.field("Onset").unwrap().def.prompt_position.is_none());
	}

	#[test]
	fn impossible_date_shows_on_leaving_the_box_in_both_layouts() {
		use epi_data::{project::FieldDef, DateOrder};

		let dir = tempfile::tempdir_in(std::env::temp_dir()).unwrap();
		let mut project = Project::create(&dir.path().join("dates.db"), "Study").unwrap();
		for placed in [false, true] {
			let name = if placed { "Canvas" } else { "Grid" };
			let page = project.add_form(name).unwrap().pages[0].page_id;
			let mut date = FieldDef::new("DOB", "DOB", FieldType::Date);
			date.prompt_position = placed.then_some((0.05, 0.05));
			date.left = 0.15;
			date.top = 0.05;
			project.add_field(name, page, &date).unwrap();
			let mut name_field = FieldDef::new("Name", "Name", FieldType::Text);
			name_field.prompt_position = placed.then_some((0.05, 0.2));
			name_field.left = 0.15;
			name_field.top = 0.2;
			project.add_field(name, page, &name_field).unwrap();
			let form = project.form(name).unwrap();

			for (order, typed) in [
				(DateOrder::DayMonthYear, "31/02/2020"),
				(DateOrder::MonthDayYear, "31/02/2020"),
				(DateOrder::MonthDayYear, "02/31/2020"),
			] {
				check_date_warning(&form, page, placed, order, typed);
			}
		}
	}

	/// At the normal window size "Design form" is whole, not under Help.
	#[test]
	fn design_form_is_not_under_the_menus() {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("outbreak.db");
		model::create_demo(&path).unwrap();
		let mut app = App::new(Some(path.display().to_string()), None, None);
		app.forms.push("A second form".into()); // so the form list is there too
		// the last two: Large and Larger text in that window
		for wide in [1280.0, 1100.0, 1066.0, 914.0] {
			let ctx = egui::Context::default();
			epi_ui::fonts::install_for_forms(&ctx);
			ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
			let mut at = std::collections::HashMap::new();
			for _ in 0..4 {
				let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(wide, 800.0));
				let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
				let mut out = ctx.run_ui(input, |ui| app.top_bar(ui));
				out.textures_delta.clear();
				at.extend(out.shapes.iter().filter_map(|s| match &s.shape {
					egui::Shape::Text(t) => {
						Some((t.galley.text().to_owned(), t.visual_bounding_rect()))
					}
					_ => None,
				}));
			}
			let (design, help) = (at[tr("Design form")], at[tr("Help")]);
			let apart = design.right() + 8.0 < help.left() || design.bottom() < help.top();
			assert!(apart && design.right() < wide, "{wide}: {design:?} {help:?}");
		}
	}

	/// At the normal window size the page stays beside Properties, and a copy
	/// of Age keeps clear of the CDC logo in the page's picture.
	#[test]
	fn the_ecoli_page_leaves_properties_and_the_logo_clear() {
		let Some(samples) = std::env::var_os("EPI_SAMPLES") else { return };
		let dir = tempfile::tempdir().unwrap();
		let mdb = std::path::Path::new(&samples).join("EColi/EColi.mdb");
		let path = dir.path().join("e.db");
		drop(Project::import_mdb(&mdb, &path).unwrap());
		let mut app =
			App::new(Some(path.display().to_string()), Some("FoodHistory".into()), None);
		app.mode = Mode::Design;
		app.designer.arrange = true;
		let text = |s: &egui::epaint::ClippedShape, words: &str| {
			matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == words)
		};
		// 1280 points, and what is left of them with larger text
		for wide in [1280.0, 1120.0, 1000.0] {
			let ctx = egui::Context::default();
			epi_ui::fonts::install_for_forms(&ctx);
			ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
			app.designer.panel = false;
			let mut shapes = Vec::new();
			for n in 0..40 {
				if n == 4 {
					app.designer.panel = true; // Properties clicked
				}
				let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(wide, 800.0));
				let input = egui::RawInput {
					screen_rect: Some(screen),
					time: Some(f64::from(n) / 60.0),
					..Default::default()
				};
				let mut out = ctx.run_ui(input, |ui| app.design_view(ui));
				out.textures_delta.clear();
				shapes = out.shapes;
			}
			let panel = shapes.iter().rfind(|s| text(s, tr("Properties"))).unwrap();
			let egui::Shape::Text(heading) = &panel.shape else { unreachable!() };
			let page = shapes.iter().find(|s| text(s, "First Name")).unwrap();
			let (page, left) = (page.clip_rect, heading.pos.x);
			assert!(page.right() <= left, "{wide}: {page:?} covers Properties at {left}");
		}

		let e = app.entry.as_mut().unwrap();
		let age = e.form.field("Age").unwrap();
		let page_id = age.page_id;
		app.designer.selected = vec![age.field_id];
		canvas::duplicate(e, &mut app.designer, page_id).unwrap();
		let copy = app.designer.selected[0];
		assert!(!canvas::covers_picture(&e.form, page_id, copy), "the logo is covered");
	}

	/// CDC's E. coli form (EPI_SAMPLES) is tight round its DOB: the message
	/// covers no other question's name or box there.
	#[test]
	fn a_date_warning_covers_nothing_on_cdcs_ecoli_form() {
		let Some(samples) = std::env::var_os("EPI_SAMPLES") else { return };
		let dir = tempfile::tempdir().unwrap();
		let mdb = std::path::Path::new(&samples).join("EColi/EColi.mdb");
		let project = Project::import_mdb(&mdb, &dir.path().join("e.db")).unwrap();
		let form = project.form("FoodHistory").unwrap();
		let dob = form.fields.iter().position(|f| f.def.name == "DOB").unwrap();
		let page = form.fields[dob].page_id;
		let ctx = egui::Context::default();
		ctx.data_mut(|d| {
			d.insert_temp(egui::Id::unique("date-order"), epi_data::DateOrder::DayMonthYear);
		});
		let mut buf = vec![String::new(); form.fields.len()];
		buf[dob] = "31/02/2020".into();
		let extra = Extra::default();
		let mut shapes = Vec::new();
		for _ in 0..3 {
			let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0));
			let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
			let mut out = ctx.run_ui(input, |ui| {
				fields_grid(ui, "fields", &form, Some(page), &mut buf, &extra);
			});
			out.textures_delta.clear();
			shapes = out.shapes;
		}
		let texts: Vec<(String, egui::Rect)> = shapes
			.iter()
			.filter_map(|s| match &s.shape {
				egui::Shape::Text(t) => {
					let at = egui::Rect::from_min_size(t.pos, t.galley.size());
					Some((t.galley.text().to_owned(), at.intersect(s.clip_rect)))
				}
				_ => None,
			})
			.filter(|(text, _)| !text.trim().is_empty())
			.collect();
		let note = texts.iter().find(|(t, _)| t.starts_with("Not a real date"));
		let (words, note) = note.expect("the message is shown");
		for (text, at) in texts.iter().filter(|(t, _)| t != words) {
			let over = at.intersect(*note);
			assert!(
				!over.is_positive() || over.height() < 2.0,
				"{words:?} {note:?} covers {text:?} {at:?}"
			);
		}
	}

	fn check_date_warning(
		form: &epi_data::project::Form,
		page: i64,
		placed: bool,
		order: epi_data::DateOrder,
		typed: &str,
	) {
		let ctx = egui::Context::default();
		ctx.data_mut(|d| d.insert_temp(egui::Id::unique("date-order"), order));
		let mut buf = vec![String::new(); form.fields.len()];
		let mut frame = |events| {
			let input = egui::RawInput { events, ..Default::default() };
			let mut out = ctx.run_ui(input, |ui| {
				fields_grid(
					ui,
					"fields",
					form,
					Some(page),
					&mut buf,
					&Extra::default(),
				);
			});
			out.textures_delta.clear();
			out.shapes.iter().any(|s| {
				matches!(&s.shape, egui::Shape::Text(t) if t.galley.text()
					== tr("Not a real date: check the day and month") && s.clip_rect.contains(t.pos))
			})
		};
		assert!(!frame(vec![]));
		ctx.memory_mut(|m| m.request_focus(field_id(0)));
		assert!(!frame(vec![egui::Event::Text(typed.into())]));
		let tab = egui::Event::Key {
			key: egui::Key::Tab,
			physical_key: None,
			pressed: true,
			repeat: false,
			modifiers: Default::default(),
		};
		assert!(frame(vec![tab]), "{placed} {order:?} {typed}");
		assert!(frame(vec![]));

		ctx.memory_mut(|m| m.request_focus(field_id(0)));
		assert!(!frame(vec![]));
		let pos = ctx.read_response(field_id(1)).unwrap().rect.center();
		let click = |pressed| egui::Event::PointerButton {
			pos,
			button: egui::PointerButton::Primary,
			pressed,
			modifiers: Default::default(),
		};
		frame(vec![egui::Event::PointerMoved(pos), click(true)]);
		frame(vec![click(false)]);
		assert!(frame(vec![]), "click: {placed} {order:?} {typed}");
	}

	#[test]
	fn positioned_fields_keep_date_and_calculation_notes_off_the_page() {
		let file = std::env::temp_dir()
			.join(format!("sieben-dense-{}.db", std::process::id()));
		let mut project = Project::create(&file, "Study").unwrap();
		let form = project.add_form("Cases").unwrap();
		let page = form.pages[0].page_id;
		for (name, kind, x) in [
			("Date", FieldType::Date, 0.1),
			("Age", FieldType::Number, 0.4),
			("Notes", FieldType::Multiline, 0.7),
		] {
			let mut d = epi_data::project::FieldDef::new(name, name, kind);
			d.prompt_position = Some((x, 0.1));
			d.left = x;
			d.top = 0.2;
			d.width = if name == "Age" { 0.04 } else { 0.14 };
			d.height = if name == "Notes" { 0.12 } else { 0.08 };
			project.add_field("Cases", page, &d).unwrap();
		}
		let form = project.form("Cases").unwrap();
		let mut buf = vec!["1970-02-03".into(), "35".into(), "top line".into()];
		let ctx = egui::Context::default();
		let mut out = ctx.run_ui(Default::default(), |ui| {
			fields_grid(
				ui,
				"fields",
				&form,
				Some(page),
				&mut buf,
				&Extra { calc: &[false, true, false], ..Default::default() },
			);
		});
		out.textures_delta.clear();
		let texts: Vec<_> = out
			.shapes
			.iter()
			.filter_map(|s| match &s.shape {
				egui::Shape::Text(t) => Some(t.galley.text()),
				_ => None,
			})
			.collect();
		assert!(texts.contains(&"35"), "{texts:?}");
		assert!(!texts
			.iter()
			.any(|t| t.contains("calculated")
				|| t.contains("Today") || t.contains("Feb")));
		// the date shows in the Display order (the settings' own)
		let shown = local_date("1970-02-03", epi_ui::fonts::date_order(&ctx));
		for (value, i) in [(shown.as_str(), 0), ("35", 1)] {
			let text = out
				.shapes
				.iter()
				.find_map(|s| match &s.shape {
					egui::Shape::Text(t) if t.galley.text() == value => Some(t),
					_ => None,
				})
				.unwrap();
			let rect = ctx.read_response(field_id(i)).unwrap().rect;
			let middle = text.pos.y + text.galley.size().y / 2.0;
			assert!(
				(middle - rect.center().y).abs() < 2.0,
				"{value}: {middle} vs {rect:?}"
			);
		}
		let notes = out
			.shapes
			.iter()
			.find_map(|s| match &s.shape {
				egui::Shape::Text(t) if t.galley.text() == "top line" => Some(t),
				_ => None,
			})
			.unwrap();
		let notes_box = ctx.read_response(field_id(2)).unwrap().rect;
		assert!(notes.pos.y - notes_box.top() < 8.0, "multiline stays at the top");
		let age = ctx.read_response(field_id(1)).unwrap();
		assert!(age.rect.width() < 45.0, "{:?}", age.rect);
		std::fs::remove_file(file).unwrap();
	}

	#[test]
	fn save_state_names_the_first_field_to_fix() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join("save-state-demo.db");
		let _ = std::fs::remove_file(&path);
		model::create_demo(&path).unwrap();
		let project = Project::open(&path).unwrap();
		let mut e = Entry::open(project, "Outbreak").unwrap();
		assert!(matches!(save_state_text(&e, false), SaveState::None));
		assert!(matches!(save_state_text(&e, true), SaveState::Plain(t) if t == "Not saved yet"));
		let i = e.form.fields.iter().position(|f| f.def.name == "Village").unwrap();
		let prompt = e.form.fields[i].def.prompt.trim().trim_end_matches(['?', ':', '*']).trim().to_string();
		e.errors = vec![(i, "required".into())];
		match save_state_text(&e, true) {
			SaveState::Fix(at, text) => {
				assert_eq!(at, i);
				assert!(text.ends_with(&prompt) && text.starts_with("Not saved: fix"), "{text}");
			}
			_ => panic!("expected a field to fix"),
		}
	}

	#[test]
	fn tab_and_type_in_demo_lists() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join("type-in-demo.db");
		let _ = std::fs::remove_file(&path);
		model::create_demo(&path).unwrap();
		let form = Project::open(&path).unwrap().form("Outbreak").unwrap();
		for (name, letter, want) in [
			("Village", "d", "Demoso"),
			("Sex", "f", "2- Female"),
			("Outcome", "r", "0"),
		] {
			let def = &form.fields.iter().find(|f| f.def.name == name).unwrap().def;
			let ctx = egui::Context::default();
			let mut value = String::new();
			let tab = egui::Event::Key {
				key: egui::Key::Tab,
				physical_key: None,
				pressed: true,
				repeat: false,
				modifiers: Default::default(),
			};
			for events in [vec![], vec![tab], vec![egui::Event::Text(letter.into())]] {
				let input = egui::RawInput { events, ..Default::default() };
				let mut output = ctx.run_ui(input, |ui| {
					field_widget(
						ui,
						("field", 0),
						def,
						&mut value,
						false,
						None,
					);
				});
				output.textures_delta.clear();
			}
			assert_eq!(value, want, "{name}");
		}
	}

	#[test]
	fn repeated_initial_wraps() {
		let names = ["Aye", "Bo", "Aung"];
		for (current, want) in [(None, 0), (Some(0), 2), (Some(2), 0)] {
			assert_eq!(
				next_choice(names.into_iter().enumerate(), current, 'a', false),
				Some(want)
			);
		}
	}

	#[test]
	fn fewer_values_than_fields_does_not_crash() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let p = dir.join("grid.db");
		let _ = std::fs::remove_file(&p);
		model::create_demo(&p).unwrap();
		let form = Project::open(&p).unwrap().form("Outbreak").unwrap();
		let page = Some(form.pages[0].page_id);
		let ctx = egui::Context::default();
		for len in [0, 2, form.fields.len()] {
			let mut buf = vec![String::new(); len];
			let mut out = ctx.run_ui(Default::default(), |ui| {
				egui::CentralPanel::default().show(ui, |ui| {
					fields_grid(
						ui,
						"t",
						&form,
						page,
						&mut buf,
						&Extra::default(),
					);
				});
			});
			out.textures_delta.clear(); // headless: nothing uploads the fonts
		}
	}

	#[test]
	fn server_addresses() {
		let sv = Server {
			host: "10.0.0.5".into(),
			port: "5432".into(),
			database: "survey".into(),
			user: "mya".into(),
			..Default::default()
		};
		assert_eq!(sv.url(), "postgresql://mya@10.0.0.5:5432/survey?sslmode=require");
		assert_eq!(
			Server { database: "survey".into(), ..Default::default() }.url(),
			"postgresql:///survey?sslmode=disable"
		);
		let full = with_password(&sv.url(), "p@ss word");
		assert_eq!(
			full,
			"postgresql://mya:p%40ss%20word@10.0.0.5:5432/survey?sslmode=require"
		);
		assert_eq!(epi_data::postgres_security::saved_address(&full), sv.url());
		assert_eq!(epi_data::postgres_security::saved_address("survey.db"), "survey.db");
	}

	/// Enter on a PostgreSQL server (runs when EPI_PG names one, e.g.
	/// postgresql:///): make a project there, enter, reopen.
	#[test]
	fn project_on_a_server() {
		let Ok(server) = std::env::var("EPI_PG") else { return };
		let admin = epi_data::db::Db::postgres(&format!("{server}postgres")).unwrap();
		admin.batch("DROP DATABASE IF EXISTS epitest_enter WITH (FORCE)").unwrap();
		admin.batch("CREATE DATABASE epitest_enter").unwrap();
		let mut app = App::new(None, None, None);
		app.path = format!("{server}epitest_enter");
		let full = app.resolved().display().to_string();
		app.create_project(&full, "Cases");
		assert!(app.designer.create_error.is_none(), "{:?}", app.designer.create_error);
		assert!(app.entry.is_some() && app.mode == Mode::Design);
		let e = app.entry.as_mut().unwrap();
		let page = e.form.pages[0].page_id;
		e.project
			.add_field(
				"Cases",
				page,
				&epi_data::project::FieldDef::new("Name", "Name", FieldType::Text),
			)
			.unwrap();
		e.reload().unwrap();
		e.buf[0] = "Ma Hla".into();
		assert!(e.save().unwrap());
		// someone else opens the same project
		let other = Project::open(std::path::Path::new(&format!("{server}epitest_enter")))
			.unwrap();
		let f = other.form("Cases").unwrap();
		assert_eq!(other.records(&f).unwrap().len(), 1);
		// making it again is refused: it is there already
		let mut again = App::new(None, None, None);
		again.create_project(&format!("{server}epitest_enter"), "Cases");
		assert!(again.designer.create_error.unwrap().contains("already holds"));
	}

	#[test]
	fn designer_with_templates_and_a_sheet_draws() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let p = dir.join("draw.db");
		let _ = std::fs::remove_file(&p);
		model::create_demo(&p).unwrap();
		let mut app = App::new(Some(p.display().to_string()), None, None);
		app.mode = Mode::Design;
		app.designer.templates_open = true;
		let csv = dir.join("draw.csv");
		std::fs::write(&csv, "Name,Age\nMya,3\nHla,40\n").unwrap();
		app.sheet_chosen(&csv);
		let ctx = egui::Context::default();
		for w in [800.0, 1600.0] {
			let input = egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(w, 900.0),
				)),
				..Default::default()
			};
			let mut out = ctx.run_ui(input, |ui| app.design_view(ui));
			out.textures_delta.clear();
		}
		assert!(app.designer.sheet.is_some());
	}
}
