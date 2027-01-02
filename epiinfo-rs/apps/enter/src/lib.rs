//! Epi Info Enter, rebuilt in Rust with egui: simple, fast data entry.
//!
//! Open a project (.db), pick a form, type. One clean column per page;
//! Tab moves between fields; moving to another record saves this one.
//! Keys: Ctrl+S save, Ctrl+N new record, Page Up / Page Down previous /
//! next record. Errors show in red under their field and stop the save.
//! What is entered reads straight into Analysis (READ {file.db}:Form).
//!
//!   epi-info epi-enter [project.db] [--form NAME] [--page N]
//!                      [--design | --tab-order] [--theme light|dark] [--screenshot out.png]

mod bars;
mod check_code_run;
mod form_after;
mod form_view;
mod leaving;
mod paper;
mod projects;
mod restore;
mod server;
mod transfer;
mod widgets;

use form_view::*;
use projects::*;
use transfer::*;
use widgets::*;

use eframe::egui;
use epi_data::project::{comment_code, FieldType, Project};
use epi_ui::icons::{self, Icon};
use epi_ui::lang::tr;
use std::path::{Path, PathBuf};

mod base_setup;
mod canvas;
mod checkcode;
mod checkcode_commands;
mod checkcode_edit;
mod checkcode_window;
mod clinic;
mod computers;
mod design;
mod dictionary;
mod ei7_template;
mod find;
mod growth;
mod list_import;
mod model;
mod offline;
mod package_export;
mod phone;
mod phone_window;
mod pin;
mod preview;
mod printform;
mod record_import;
mod recovery;
mod templates;
use design::{Action, Ask, Designer};
use model::{Entry, Position};
use offline::offline_error as offline_text;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
	Enter,
	Design,
}

impl Mode {
	/// The tool this mode is, for the window's name and the dock.
	fn tool(self) -> epi_ui::dock::Tool {
		match self {
			Self::Enter => epi_ui::dock::Tool::Enter,
			Self::Design => epi_ui::dock::Tool::Forms,
		}
	}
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
	titled_mode: Option<Mode>,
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
	/// A form waiting for its closing check code to finish.
	form_leave: Option<form_after::Closing>,
	/// The window has been cleared to close, even if another close event arrives.
	form_closed: bool,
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
	/// Collecting with other computers, at the base and at the others.
	computers: computers::base::Computers,
	/// The shown record's ID and who saved it first.
	sender: Option<(String, String)>,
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
	/// Collect with phones: its window, and the server while it runs.
	phones: Option<phone_window::Phones>,
	shot: Option<epi_ui::shot::Shot>,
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
	/// Open project was clicked: with the address, or with its parts.
	connecting: Option<bool>,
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
	/// The form has a Form After, to run if everything closes from below it.
	has_after: bool,
	/// Its GLOBAL values, given back when it opens again.
	globals: Vec<(String, String)>,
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
	/// Start with the project and form given, or with nothing open.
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
			titled_mode: None,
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
			form_leave: None,
			form_closed: false,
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
			computers: Default::default(),
			sender: None,
			secret: None,
			pending: None,
			import_from: String::new(),
			import_error: None,
			record_import: None,
			offline: offline::Offline::default(),
			merge_ask: None,
			package_export: None,
			phones: None,
			shot: shot.map(epi_ui::shot::Shot::new),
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

	fn screenshot_step(&mut self, ctx: &egui::Context) {
		// a street map still downloading: wait for it (at most ~300 frames)
		let downloading = self.pin.as_ref().is_some_and(pin::Picker::loading);
		if let Some(shot) = &mut self.shot {
			let ready = !downloading || shot.frames() >= 300;
			shot.step(ctx, 8, ready);
		}
	}

	/// The designer: the outline on the left, and the page, the field editor or the
	/// preview beside it.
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
				d.message =
					format!("The project's forms could not be listed: {err}")
			}
		}
		// one side panel at a time: while Properties is open the page gets
		// the outline's room (the canvas is where the work is)
		let properties_open = d.panel && d.arrange && !d.show_preview;
		egui::Panel::left("design-outline")
			.resizable(true)
			.default_size(250.0)
			.show_collapsible(ui, &mut !(properties_open || d.full), |ui| {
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

/// Save: the window's one filled (primary) button while the record has
/// unsaved changes, a plain one otherwise.
enum SaveState {
	/// The first field to fix (its index) and the words to show.
	Fix(usize, String),
	Plain(String),
	None,
}

/// The name of page `k` ("" if there is none).
fn page_name(e: &Entry, k: usize) -> String {
	e.form.pages.get(k).map(|p| p.name.clone()).unwrap_or_default()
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

	/// Keyboard shortcuts: save, new, next, previous, find.
	fn keys(&mut self, ctx: &egui::Context, message_open: bool) {
		full_screen_key(ctx);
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
			self.save_key();
		}
		if !message_open && new {
			self.new_record();
		}
		if !message_open && next {
			self.act("Next record", Entry::next);
		}
		if !message_open && prev {
			self.act("Previous record", Entry::previous);
		}
	}
}

/// Ctrl+Cmd+F is the Mac's own key for full screen, not Find.
fn full_screen_key(ctx: &egui::Context) {
	let keys = egui::Modifiers::MAC_CMD | egui::Modifiers::CTRL;
	if cfg!(target_os = "macos") && ctx.input_mut(|i| i.consume_key(keys, egui::Key::F)) {
		let now = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
		ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!now));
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
		if self.titled_mode.replace(self.mode) != Some(self.mode) {
			ui.ctx().send_viewport_cmd(egui::ViewportCommand::Title(
				self.mode.tool().title().into(),
			));
		}
	}

	/// Save the record being edited when the window closes.
	fn on_exit(&mut self) {
		if !self.form_closed {
			self.save_current();
		}
		// saved: no copy needed; not saved (errors marked): keep it to offer
		self.track_recovery();
	}
}

impl App {
	/// The windows over the form, each only while it is open.
	fn windows(&mut self, ctx: &egui::Context) {
		self.confirm_window(ctx);
		self.leave_window(ctx);
		self.notice_window(ctx);
		self.merge_window(ctx);
		self.record_import_window(ctx);
		self.offline_window(ctx);
		self.base_setup_window(ctx);
		self.computers_window(ctx);
		self.join_window(ctx);
		self.package_export_window(ctx);
		self.phones_window(ctx);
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
		self.close_requested(&ctx);
		if self.form_leave_screen(&ctx) {
			// an empty page: with nothing drawn the window would turn black
			egui::CentralPanel::default().show(ui, |_| {});
			return;
		}
		let message_open = !self.cc_dialogs.is_empty()
			|| self.record_import.is_some()
			|| self.offline.dialog_open()
			|| self.computers.joining.is_some()
			|| self.base_setup.is_some();
		if message_open {
			ui.disable();
		}
		if let Some((tag, paths)) = self.files.take_paths() {
			self.files_chosen(tag, paths);
		}
		if self.form_leave.is_some() {
			ctx.request_repaint();
			return;
		}
		self.keys(&ctx, message_open);
		self.dropped_picture(&ctx, message_open);

		if self.full_page(&ctx) {
			self.form_frame(ui, &ctx);
			return;
		}
		epi_ui::strip::show(ui, egui::Panel::top("top"), |ui| {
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
		self.form_frame(ui, &ctx);
	}

	/// Is the designer's page on the whole screen, without the bars? Without a
	/// page to show, the window comes back as it was.
	fn full_page(&mut self, ctx: &egui::Context) -> bool {
		let d = &mut self.designer;
		if !d.full {
			return false;
		}
		let page = self.mode == Mode::Design && self.entry.is_some();
		if !page || !d.arrange || d.show_preview {
			d.full = false;
			ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
		}
		d.full
	}

	/// The form, its windows and its check code. Any of them can start to
	/// close the form; the rest then waits, so nothing acts on a form being left.
	fn form_frame(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
		if self.form_leave.is_some() {
			ctx.request_repaint();
			return;
		}
		let problems = self
			.entry
			.as_mut()
			.map(|e| std::mem::take(&mut e.problems))
			.unwrap_or_default();
		for problem in problems {
			self.add_status(&problem);
		}
		if !self.designer.full {
			epi_ui::strip::show(ui, egui::Panel::bottom("status"), |ui| {
				ui.label(egui::RichText::new(&self.status).weak());
			});
		}
		if let Some(a) = self.designer.ask.take() {
			self.confirm = Some(match a {
				Ask::DeleteFieldData(id, name, n) => {
					Confirm::FieldData(id, name, n)
				}
				Ask::DeleteForm(f) => Confirm::Form(f),
			});
		}
		self.windows(ctx);
		if self.form_leave.is_some() {
			ctx.request_repaint();
			return;
		}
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
			checkcode_window::show(ctx, e, &mut self.designer);
		}
		// first, so that a GOTO in the check code has the last word
		self.jump_to_problem(ctx);
		if self.form_leave.is_some() {
			ctx.request_repaint();
			return;
		}
		self.cc_events(ctx);
		if self.form_leave.is_some() {
			ctx.request_repaint();
			return;
		}
		self.cc_dialog_window(ctx);
		self.cc_ask_window(ctx);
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
	tool: epi_ui::dock::Tool,
	persist_window: bool,
	persistence_path: Option<PathBuf>,
) -> eframe::NativeOptions {
	eframe::NativeOptions {
		viewport: epi_ui::dock::viewport(tool)
			.with_title(tool.title())
			.with_inner_size([1280.0, 800.0])
			.with_min_inner_size([700.0, 500.0]),
		clipboard_shortcuts: false, // Route canvas keys before native text clipboard handling.
		persist_window,
		persistence_path,
		..epi_ui::lifecycle::native_options()
	}
}

/// What Enter was started with. Most options put it in a given state for a
/// screenshot or a check.
#[derive(Default)]
struct Args {
	file: Option<String>,
	form: Option<String>,
	/// `--page N`: counted from 1.
	page: Option<usize>,
	theme: Option<egui::ThemePreference>,
	/// Save a picture of the window here, then stop.
	screenshot: Option<PathBuf>,
	/// `--receiver`: the Receive window instead of Enter.
	receiver: bool,
	design: bool,
	tab_order: bool,
	field_picker: bool,
	check_code: bool,
	/// The start window's "Try the sample project".
	demo: bool,
	/// `--phones`: Collect with phones open.
	phones: bool,
	/// `--receive`: and receiving at once.
	receive: bool,
	/// `--import old.mdb`: bring an Epi Info 7 project in, as Import does.
	import: Option<String>,
	/// `--select A,B`: those fields selected on the canvas.
	select: Option<String>,
	/// `--format grid|page|background|font`: that Format dialog open.
	format: Option<String>,
	/// `--preview-to OUT.html`: write the page's browser preview and stop.
	preview_to: Option<String>,
	preview_import: Option<String>,
	/// `--received FILE`: a file from others, opened as from the Share menu.
	received: Option<String>,
	/// `--find NAME=VALUE`: Find open with this search.
	find: Option<String>,
	/// `--pin LAT,LON`: the pin picker there with the street map.
	pin: Option<String>,
}

impl Args {
	/// Read the command line; anything that is not an option is the file.
	fn read(mut args: impl Iterator<Item = String>) -> Self {
		let mut o = Self::default();
		while let Some(a) = args.next() {
			match a.as_str() {
				"--form" => o.form = args.next(),
				"--receiver" => o.receiver = true,
				"--design" => o.design = true,
				"--tab-order" => o.tab_order = true,
				"--field-picker" => o.field_picker = true,
				"--check-code" => o.check_code = true,
				"--select" => o.select = args.next(),
				"--demo" => o.demo = true,
				"--phones" => o.phones = true,
				"--receive" => (o.phones, o.receive) = (true, true),
				"--format" => o.format = args.next(),
				"--preview-to" => o.preview_to = args.next(),
				"--preview-import" => o.preview_import = args.next(),
				"--received" => o.received = args.next(),
				"--find" => o.find = args.next(),
				"--pin" => o.pin = args.next(),
				"--import" => o.import = args.next(),
				"--page" => o.page = args.next().and_then(|p| p.parse().ok()),
				"--screenshot" => o.screenshot = args.next().map(PathBuf::from),
				"--theme" => {
					o.theme =
						epi_ui::fonts::theme_option(args.next().as_deref())
				}
				_ => o.file = Some(a),
			}
		}
		o
	}

	/// The window as these options ask for it. A record left unsaved last
	/// time is offered in screenshots too (their settings folder is their
	/// own), but copies are only kept when someone is typing.
	fn app(self) -> App {
		let shooting = self.screenshot.is_some();
		let mut app = App::new(self.file, self.form.clone(), self.screenshot);
		app.offer = recovery::waiting();
		app.recover_on = !shooting;
		if let Some(m) = self.import {
			app.import_from = m;
			app.import_project();
			if let (Some(f), Some(_)) = (&self.form, &app.entry) {
				app.open_project(Some(f));
			}
		}
		if self.demo {
			app.open_demo();
		}
		start_page(
			&mut app,
			self.page.unwrap_or(1),
			self.design || self.check_code,
			self.tab_order,
			self.field_picker,
		);
		open_check_code(&mut app, self.check_code);
		if self.phones {
			app.open_phones();
			if let Some(phones) = &mut app.phones {
				phones.start_now = self.receive;
			}
		}
		if let Some(file) = &self.received {
			app.open_received(Path::new(file));
		}
		screenshot_state(
			&mut app,
			self.select.as_deref(),
			self.format.as_deref(),
			self.preview_import.as_deref().map(Path::new),
		);
		screenshot_find(&mut app, self.find.as_deref());
		if let Some(at) = self.pin {
			screenshot_pin(&mut app, &at);
		}
		app
	}
}

/// The pin picker open at "LAT,LON", with the street map.
fn screenshot_pin(app: &mut App, at: &str) {
	let place = at
		.split_once(',')
		.and_then(|(a, b)| a.trim().parse().ok().zip(b.trim().parse().ok()));
	if let Some(place) = place {
		let countries = std::path::Path::new(epi_map::COUNTRIES);
		app.pin = pin::Picker::open(countries, (0, 0), Some(place))
			.ok()
			.map(pin::Picker::with_street);
	}
}

pub fn run(args: impl Iterator<Item = String>) -> eframe::Result {
	let portable = epi_ui::portable::setup();
	epi_ui::crash::install("enter");
	let args = Args::read(args);
	if let (Some(out), Some(f)) = (&args.preview_to, &args.file) {
		return write_preview(f, args.form.as_deref(), args.page.unwrap_or(1), out)
			.map_err(|e| eframe::Error::AppCreation(e.into()));
	}
	if args.receiver {
		return computers::receive::run(args.theme, args.screenshot);
	}
	let tool = if args.design || args.check_code { Mode::Design } else { Mode::Enter }.tool();
	let options = enter_window_options(
		tool,
		args.screenshot.is_none(),
		epi_ui::portable::settings(&portable, "enter"),
	);
	eframe::run_native(
		"EpiInfoEnter",
		options,
		Box::new(move |cc| {
			epi_ui::fonts::install_for_forms(&cc.egui_ctx);
			epi_ui::lifecycle::started(&cc.egui_ctx);
			epi_ui::lifecycle::keep_on_screen(&cc.egui_ctx);
			epi_ui::pinch::listen(cc);
			icons::install(&cc.egui_ctx);
			if let Some(t) = args.theme {
				cc.egui_ctx.set_theme(t);
			}
			Ok(Box::new(args.app()))
		}),
	)?;
	epi_ui::report::clean_exit("enter");
	Ok(())
}

#[cfg(test)]
mod tests;
