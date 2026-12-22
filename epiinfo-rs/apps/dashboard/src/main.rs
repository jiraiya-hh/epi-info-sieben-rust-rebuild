// a window program on Windows: no console window beside it
#![cfg_attr(windows, windows_subsystem = "windows")]
//! Dashboard: one data source, a filter, and cards (frequency, table,
//! means, chart, line list), each an Analysis command. Refresh re-reads
//! the data, so a dashboard follows data entry as it happens.
//!
//!   epi-dashboard [dashboard.pgm] [--theme light|dark] [--screenshot out.png]

mod cvs7;
mod map7;
mod model;
mod surveillance;

use eframe::egui;
use epi_ui::icons::{self, Icon};
use epi_ui::lang::tr;
use model::{Card, Dashboard, Kind, Place, Results, AGGS, CHARTS, MAPS};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const DEFAULT_FILE: &str = "~/Documents/EpiInfo/dashboard.pgm";

const GRID_ROW: f32 = 40.0;
const GRID_GAP: f32 = epi_ui::fonts::SPACE_L;

type CardAction = (usize, &'static str);

fn grid_rect(origin: egui::Pos2, step: f32, p: Place) -> egui::Rect {
	egui::Rect::from_min_size(
		origin + egui::vec2(f32::from(p.col) * step, f32::from(p.row) * GRID_ROW),
		egui::vec2(f32::from(p.w) * step - GRID_GAP, f32::from(p.h) * GRID_ROW - GRID_GAP),
	)
}

fn dragged_place(r: &egui::Response, step: f32, p: Place, resize: bool) -> Option<Place> {
	if r.drag_started() {
		let origin = r.ctx.input(|i| i.pointer.press_origin())?;
		r.ctx.data_mut(|d| d.insert_temp(r.id, origin));
	}
	if !r.dragged() && !r.drag_stopped() {
		return None;
	}
	let origin: egui::Pos2 = r.ctx.data_mut(|d| d.get_temp(r.id))?;
	let delta = r.interact_pointer_pos()? - origin;
	let dx = (delta.x / step).round();
	let dy = (delta.y / GRID_ROW).round();
	Some(if resize {
		Place {
			w: (f32::from(p.w) + dx).clamp(3.0, f32::from(12 - p.col)) as u8,
			h: (f32::from(p.h) + dy).clamp(4.0, f32::from(u16::MAX - p.row).max(4.0))
				as u16,
			..p
		}
	} else {
		Place {
			col: (f32::from(p.col) + dx).clamp(0.0, f32::from(12 - p.w)) as u8,
			row: (f32::from(p.row) + dy).clamp(0.0, f32::from(u16::MAX - p.h)) as u16,
			..p
		}
	})
}

fn resize_grip(ui: &egui::Ui, rect: egui::Rect) -> egui::Response {
	let grip = egui::Rect::from_min_max(rect.max - egui::vec2(14.0, 14.0), rect.max);
	let ink = ui.visuals().weak_text_color();
	for len in [6.0, 10.0] {
		ui.painter().line_segment(
			[grip.max - egui::vec2(len, 3.0), grip.max - egui::vec2(3.0, len)],
			egui::Stroke::new(1.0, ink),
		);
	}
	ui.interact(grip, ui.scope_id().with("resize"), egui::Sense::drag())
		.on_hover_and_drag_cursor(egui::CursorIcon::ResizeNwSe)
		.on_hover_text(tr("Drag to resize"))
}

struct App {
	dash: Dashboard,
	date_order: epi_data::DateOrder,
	#[cfg(target_os = "macos")]
	saved_dash: Dashboard,
	#[cfg(target_os = "macos")]
	ask_close: bool,
	/// Files opened lately in any Sieben tool (Recent ▾), read at start,
	/// after opening data and when the window comes to the front.
	recent: Vec<PathBuf>,
	read_cache: Option<epi_analysis::program::interp::ReadPreview>,
	/// The dashboard file (open / save), as typed.
	file: String,
	results: Option<Results>,
	/// Problem reading the data or the filter.
	error: Option<String>,
	status: String,
	/// A file the status line is about, with a button for it: the saved
	/// dashboard (Show folder) or an Analysis program (Open in Analysis).
	status_file: Option<(PathBuf, StatusFile)>,
	/// Forms/tables/sheets of the data file.
	parts: Vec<String>,
	/// Card being edited.
	editing: Option<usize>,
	auto: bool,
	time_index: std::collections::HashMap<usize, usize>,
	playing: Option<usize>,
	last_time_step: Instant,
	/// The recoded-variables panel is open; Fill ranges boxes per recode.
	recoding: bool,
	filtering: bool,
	fill: std::collections::HashMap<usize, (String, String, String)>,
	last_run: Instant,
	/// Bumped on every run so graph images are redrawn.
	run_id: u64,
	/// Set while a dashboard file is opened; prepended to the next status.
	opened: Option<String>,
	/// Hold the loading frame for a screenshot.
	loading_example: bool,
	dirty: bool,
	shot: Option<Shot>,
	/// The system's Open / Save window.
	files: epi_ui::files::FileWindow,
	/// Map files' attribute names (or why they could not be read), by path.
	map_attrs: std::collections::HashMap<String, Result<Vec<String>, String>>,
}

/// What Open dashboard… offers: our own, and Epi Info 7's dashboards and maps.
const DASHBOARDS: (&str, &[&str]) =
	("Dashboard (.pgm, Epi Info 7 .cvs7, .map7)", &["pgm", "cvs7", "map7"]);

struct Shot {
	path: PathBuf,
	frames: u32,
	requested: bool,
	done: Arc<AtomicBool>,
}

impl App {
	fn new(file: Option<String>, shot: Option<PathBuf>) -> App {
		// a project or data file (from the start window) is the data, not
		// a saved dashboard
		let data = file.clone().filter(|f| {
			let f = f.to_ascii_lowercase();
			!f.ends_with(".pgm") && !f.ends_with(".cvs7") && !f.ends_with(".map7")
		});
		let file = if data.is_some() { None } else { file };
		let mut app = App {
			dash: Dashboard::default(),
			date_order: epi_data::DateOrder::default(),
			#[cfg(target_os = "macos")]
			saved_dash: Dashboard::default(),
			#[cfg(target_os = "macos")]
			ask_close: false,
			read_cache: None,
			file: file.clone().unwrap_or_else(|| DEFAULT_FILE.into()),
			results: None,
			error: None,
			status_file: None,
			status:
				"Press Open… to choose the data (CSV, Excel, Epi Info project); then add cards."
					.into(),
			parts: Vec::new(),
			editing: None,
			auto: false,
			time_index: Default::default(),
			playing: None,
			last_time_step: Instant::now(),
			recoding: false,
			filtering: false,
			fill: Default::default(),
			last_run: Instant::now(),
			run_id: 0,
			opened: None,
			loading_example: false,
			dirty: false,
			files: Default::default(),
			map_attrs: Default::default(),
			recent: if cfg!(test) { Vec::new() } else { epi_ui::recent::list() },
			shot: shot.map(|path| Shot {
				path,
				frames: 0,
				requested: false,
				done: Arc::new(AtomicBool::new(false)),
			}),
		};
		if file.is_some() {
			app.open_file();
		}
		if let Some(d) = data {
			app.dash.source = d;
			app.open_data();
		}
		#[cfg(target_os = "macos")]
		app.saved_dash.clone_from(&app.dash);
		app
	}

	fn choose(&mut self, ctx: &egui::Context, what: &'static str) {
		use epi_ui::files::{start_dir, DATA, PROGRAM};
		let data = epi_data::resolve(&self.base(), self.dash.source.trim())
			.display()
			.to_string();
		match what {
			"data" => self.files.show(
				ctx,
				"data",
				"Choose the data",
				start_dir(if self.dash.source.trim().is_empty() {
					""
				} else {
					&data
				}),
				DATA,
				None,
			),
			"open" => self.files.show(
				ctx,
				"open",
				"Open a dashboard",
				start_dir(&self.file),
				DASHBOARDS,
				None,
			),
			_ => self.files.show(
				ctx,
				"save",
				"Save the dashboard",
				start_dir(&self.file),
				PROGRAM,
				Some(&epi_ui::files::file_name(&self.file, "dashboard.pgm")),
			),
		}
	}

	fn take_picked(&mut self) {
		let Some((tag, f)) = self.files.take() else { return };
		match tag.as_str() {
			"data" => {
				self.dash.source = f.display().to_string();
				self.dash.form.clear();
				self.open_data();
			}
			"open" => {
				self.file = f.display().to_string();
				self.open_file();
			}
			t if t.starts_with("nearest:") => {
				if let Some(r) = t[8..]
					.parse::<usize>()
					.ok()
					.and_then(|i| self.dash.recodes.get_mut(i))
				{
					r.nearest.file = f.display().to_string();
					r.nearest.name_field.clear();
					self.dirty = true;
				}
			}
			t if t.starts_with("facility:") => {
				if let Some(card) = t[9..]
					.parse::<usize>()
					.ok()
					.and_then(|i| self.dash.cards.get_mut(i))
				{
					card.facilities = f.display().to_string();
					card.facility_name.clear();
					self.dirty = true;
				}
			}
			t if t.starts_with("map:") => {
				if let Some(c) = t[4..]
					.parse::<usize>()
					.ok()
					.and_then(|i| self.dash.cards.get_mut(i))
				{
					c.file = f.display().to_string();
					c.c.clear();
					c.population.clear();
					self.dirty = true;
				}
			}
			_ => {
				self.file = f.with_extension("pgm").display().to_string();
				self.save_file();
			}
		}
	}

	/// A map file's attributes, read once.
	fn attrs(&mut self, file: &str) -> Result<Vec<String>, String> {
		if file == epi_map::COUNTRIES {
			return Ok(vec!["country".into()]);
		}
		let path = epi_data::resolve(&self.base(), file.trim());
		let key = path.display().to_string();
		self.map_attrs
			.entry(key)
			.or_insert_with(|| {
				if path.extension()
					.is_some_and(|ext| ext.eq_ignore_ascii_case("csv"))
				{
					epi_data::csv_reader::read_csv_path(&path)
						.map(|data| {
							data.columns
								.into_iter()
								.map(|col| col.name)
								.collect()
						})
						.map_err(|err| err.to_string())
				} else {
					epi_map::read(&path).map(|f| epi_map::attribute_names(&f))
				}
			})
			.clone()
	}

	fn base(&self) -> PathBuf {
		model::base_of(&self.file)
	}

	fn data_path(&self) -> PathBuf {
		epi_data::resolve(&self.base(), self.dash.source.trim())
	}

	fn card_periods(&self, i: usize) -> Vec<epi_data::Date> {
		let Some(c) = self.dash.cards.get(i) else { return Vec::new() };
		let dates = self
			.results
			.as_ref()
			.and_then(|r| r.cards.get(i))
			.map_or(&[][..], |o| o.times.as_slice());
		c.time_periods(dates)
	}

	fn playback_dashboard(&self) -> Dashboard {
		let mut d = self.dash.clone();
		for (i, c) in d.cards.iter_mut().enumerate() {
			let Some(&position) = self.time_index.get(&i) else { continue };
			if let Some(&start) = self.card_periods(i).get(position) {
				c.filter = c.time_filter(start);
			}
			if self.playing == Some(i) {
				c.background = false;
			}
		}
		d
	}

	fn time_controls(&mut self, ui: &mut egui::Ui, i: usize) {
		if self.dash.cards.get(i).is_none_or(|c| {
			c.kind != Kind::Map || c.chart != "Points" || c.time_field.trim().is_empty()
		}) {
			return;
		}
		let periods = self.card_periods(i);
		if periods.is_empty() {
			self.time_index.remove(&i);
			if self.playing == Some(i) {
				self.playing = None;
			}
			return;
		}
		let last = periods.len() - 1;
		let mut position = self.time_index.get(&i).copied().unwrap_or(last).min(last);
		if !self.time_index.contains_key(&i) {
			self.dirty = true;
		}
		let was_playing = self.playing == Some(i);
		let mut toggle = false;
		ui.horizontal(|ui| {
			if ui.add(egui::Slider::new(&mut position, 0..=last).show_value(false))
				.changed()
			{
				self.playing = None;
				self.dirty = true;
			}
			ui.label(periods[position].to_string());
			if ui.button(if was_playing { "❚❚" } else { "▶" }).clicked() {
				toggle = true;
			}
		});
		if toggle {
			self.playing = if was_playing { None } else { Some(i) };
			self.last_time_step = Instant::now();
			if !was_playing && position == last {
				position = 0;
				self.dirty = true;
			}
		}
		self.time_index.insert(i, position);
	}

	fn advance_playback(&mut self) {
		if self.last_time_step.elapsed() < Duration::from_secs(1) {
			return;
		}
		self.last_time_step = Instant::now();
		let Some(i) = self.playing else { return };
		let next = self.time_index.get(&i).map_or(0, |p| p + 1);
		if next < self.card_periods(i).len() {
			self.time_index.insert(i, next);
			self.dirty = true;
		} else {
			self.playing = None;
		}
	}

	/// Run every card (after any change, Refresh, or the timer).
	fn refresh(&mut self) {
		self.dash.place_cards();
		self.dirty = false;
		self.last_run = Instant::now();
		self.run_id += 1;
		if self.dash.source.trim().is_empty() {
			return;
		}
		match self.playback_dashboard().run_cached(
			&self.base(),
			&mut self.read_cache,
			self.date_order,
		) {
			Ok(r) => {
				let opened = self.opened.take().unwrap_or_default();
				self.status = format!(
					"{opened}{} of {} records{}. Updated {}.",
					r.shown,
					r.total,
					if self.dash.filter.trim().is_empty() {
						""
					} else {
						" (filtered)"
					},
					clock()
				);
				self.results = Some(r);
				self.error = None;
			}
			Err(e) => {
				self.opened = None;
				self.error = Some(e);
			}
		}
	}

	fn open_data(&mut self) {
		self.parts = epi_data::parts(&self.data_path()).unwrap_or_default();
		if !self.parts.is_empty() && !cfg!(test) {
			epi_ui::recent::add(&self.data_path());
			self.recent = epi_ui::recent::list();
		}
		if !self.parts.is_empty()
			&& !self.parts.iter().any(|p| p.eq_ignore_ascii_case(self.dash.form.trim()))
		{
			self.dash.form = self.parts[0].clone();
		}
		if self.parts.is_empty() {
			self.dash.form.clear();
		}
		self.time_index.clear();
		self.playing = None;
		self.status =
			format!("Reading {}…", epi_ui::files::file_name(&self.dash.source, "data"));
		self.dirty = true;
	}

	fn open_file(&mut self) {
		let p = epi_data::resolve(
			&std::env::current_dir().unwrap_or_default(),
			self.file.trim(),
		);
		let cvs7 = p.extension().is_some_and(|x| x.eq_ignore_ascii_case("cvs7"));
		let map7 = p.extension().is_some_and(|x| x.eq_ignore_ascii_case("map7"));
		let ei7 = cvs7 || map7;
		let mut left_out = Vec::new();
		match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| {
			if !ei7 {
				return Dashboard::from_program(&t);
			}
			// an Epi Info 7 file: read it, save as our own beside it
			let r = if cvs7 { cvs7::read(&t, &p)? } else { map7::read(&t, &p)? };
			left_out = r.left_out;
			Ok(r.dash)
		}) {
			Ok(mut d) => {
				// Older saved cards defaulted to online tiles. Opening a file
				// does not grant permission to send its map bounds.
				for card in &mut d.cards {
					card.background = false;
				}
				self.dash = d;
				self.editing = None;
				let name = p.file_name().map_or_else(
					|| p.display().to_string(),
					|n| n.to_string_lossy().into_owned(),
				);
				self.opened = Some(format!("Opened {name}. "));
				if ei7 {
					self.file = p.with_extension("pgm").display().to_string();
					self.opened = Some(format!(
						"Opened {name} (Epi Info 7); Save keeps it as {}. {} ",
						epi_ui::files::file_name(&self.file, "dashboard.pgm"),
						left_out.join(" ")
					));
				}
				self.open_data();
				#[cfg(target_os = "macos")]
				self.saved_dash.clone_from(&self.dash);
			}
			Err(e) => {
				let program = e.to_string() == model::NOT_A_DASHBOARD;
				self.status_file = program.then(|| (p.clone(), StatusFile::Program));
				self.status = format!("Could not open {}: {e}", p.display());
			}
		}
	}

	fn save_file(&mut self) {
		let p = epi_data::resolve(
			&std::env::current_dir().unwrap_or_default(),
			self.file.trim(),
		);
		self.status = match self.dash.save(&p) {
			Ok(()) => {
				#[cfg(target_os = "macos")]
				self.saved_dash.clone_from(&self.dash);
				self.status_file = Some((p.clone(), StatusFile::Saved));
				format!("Saved to {} (it also runs in Analysis)", p.display())
			}
			Err(e) => {
				self.status_file = None;
				format!("Could not save {}: {e}", p.display())
			}
		};
	}

	#[cfg(target_os = "macos")]
	fn closing(&mut self, ctx: &egui::Context) {
		if self.shot.is_none()
			&& ctx.input(|i| i.viewport().close_requested())
			&& self.dash != self.saved_dash
		{
			ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
			self.ask_close = true;
		}
		if !self.ask_close {
			return;
		}
		let response = egui::Modal::new(egui::Id::new("dashboard-close")).show(ctx, |ui| {
			ui.heading(tr("Save changes"));
			ui.horizontal(|ui| {
				if ui.button(tr("Save")).clicked() {
					self.save_file();
					self.ask_close = false;
					if self.dash == self.saved_dash {
						ctx.send_viewport_cmd(egui::ViewportCommand::Close);
					}
				}
				if ui.button(tr("Don't save")).clicked() {
					self.saved_dash.clone_from(&self.dash);
					self.ask_close = false;
					ctx.send_viewport_cmd(egui::ViewportCommand::Close);
				}
				if ui.button(tr("Cancel")).clicked() {
					self.ask_close = false;
				}
			});
		});
		if response.should_close() {
			self.ask_close = false;
		}
	}

	fn save_page(&mut self) {
		let p = epi_data::resolve(
			&std::env::current_dir().unwrap_or_default(),
			self.file.trim(),
		)
		.with_extension("html");
		let Some(r) = &self.results else {
			self.status = "Nothing to save yet.".into();
			return;
		};
		let html = page_html(&self.dash, r);
		self.status = match std::fs::write(&p, html) {
			Ok(()) => format!("Saved the web page {}", p.display()),
			Err(e) => format!("Could not save {}: {e}", p.display()),
		};
	}

	fn top(&mut self, ui: &mut egui::Ui) {
		egui::Panel::top("app-bar").show(ui, |ui| {
			ui.add_space(6.0);
			epi_ui::app_bar_with_tools(ui, "Dashboard", |_| {}, |_| {});
			ui.add_space(4.0);
		});
		egui::Panel::top("top").show(ui, |ui| {
			let button_height = ui.text_style_height(&egui::TextStyle::Button)
				+ 2.0 * ui.spacing().button_padding.y;
			let interact_height = ui.spacing().interact_size.y;
			ui.spacing_mut().interact_size.y = interact_height.max(button_height);
			self.data_tools(ui);
			self.card_tools(ui);
			ui.add_space(4.0);
		});
	}

	fn data_tools(&mut self, ui: &mut egui::Ui) {
		ui.horizontal_wrapped(|ui| {
			ui.label(tr("Data"));
			if ui
				.button(tr("Open…"))
				.on_hover_text(tr("Choose a data file: CSV, Excel, Epi Info project (.db, .mdb)"))
				.clicked()
			{
				let ctx = ui.ctx().clone();
				self.choose(&ctx, "data");
			}
			self.recent_menu(ui);
			let r = epi_ui::files::project_path(ui, &mut self.dash.source, 220.0);
			if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
				self.open_data();
			}
			if !self.parts.is_empty() {
				let before = self.dash.form.clone();
				egui::ComboBox::from_id_salt("form")
					.selected_text(&self.dash.form)
					.show_ui(ui, |ui| {
						choose_text(ui, &mut self.dash.form, &self.parts)
					});
				if self.dash.form != before {
					self.time_index.clear();
					self.playing = None;
					self.dirty = true;
				}
			}
			ui.separator();
			let filter_label = if self.dash.filter.trim().is_empty() {
				"Filters"
			} else {
				"Filters · 1"
			};
			ui.toggle_value(
				&mut self.filtering,
				(icons::image(ui, Icon::Filter, icons::Size::Small), filter_label),
			);
			ui.separator();
			if ui.add(icons::button(ui, Icon::Refresh, tr("Refresh")))
				.on_hover_text(tr(
					"Read the data again (new records from Enter appear)",
				))
				.clicked()
			{
				self.dirty = true;
			}
			ui.checkbox(&mut self.auto, tr("every 30 s"));
			// the data's record count, as Epi Info 7's Data Source strip
			if let Some(r) = self.results.as_ref().filter(|_| self.error.is_none()) {
				ui.separator();
				ui.label(if r.shown == r.total {
					format!("{} records", r.total)
				} else {
					format!("{} of {} records (filtered)", r.shown, r.total)
				});
			}
		});
		if let Some(r) = self.results.as_ref().filter(|_| self.error.is_none()) {
			for note in &r.date_notes {
				ui.add(egui::Label::new(egui::RichText::new(note).weak()).wrap());
			}
		}
		if epi_data::db::is_url(&self.dash.source) {
			let before = self.dash.source.clone();
			epi_ui::postgres::edit(ui, &mut self.dash.source);
			if self.dash.source != before {
				self.open_data();
			}
		}
	}

	fn card_tools(&mut self, ui: &mut egui::Ui) {
		// wraps on a narrow window rather than running off the edge
		ui.horizontal_wrapped(|ui| {
			// one menu instead of a row of eight buttons; right-click adds too
			ui.menu_button((icons::image(ui, Icon::Plus, icons::Size::Small), tr("Add card")), |ui| {
				self.add_card_menu(ui);
			})
			.response
			.on_hover_text(tr("Add a card (or right-click the page)"));
			let n = self.dash.recodes.len();
			let label = if n == 0 { "Defined variables".to_string() } else { format!("Defined variables ({n})") };
			if ui.selectable_label(self.recoding, label).on_hover_text(tr("New variables made from others, such as age groups (Epi Info's Defined Variables)")).clicked() {
				self.recoding = !self.recoding;
			}
			ui.separator();
			if ui.button(tr("Open dashboard…")).on_hover_text(tr("Open a saved dashboard (.pgm), or an Epi Info 7 one (.cvs7, .map7)")).clicked() {
				let ctx = ui.ctx().clone();
				self.choose(&ctx, "open");
			}
			if ui.button(tr("Save")).on_hover_text(format!("Save to {} (it also runs in Analysis)", self.file)).clicked() {
				self.save_file();
			}
			ui.menu_button(tr("More"), |ui| {
				if ui.button(tr("Auto-arrange")).clicked() {
					self.dash.reset_places();
					ui.close();
				}
				if ui.button(tr("Save as…")).clicked() {
					let ctx = ui.ctx().clone();
					self.choose(&ctx, "save");
				}
				if ui.button(tr("Save as web page")).clicked() {
					self.save_page();
				}
			});
		});
	}

	/// Recoded variables: a new variable from ranges or values of another
	/// (as Epi Info's "With Recoded Value"), e.g. age groups.
	fn recodes(&mut self, ui: &mut egui::Ui) {
		let vars: Vec<String> =
			self.results.as_ref().map(|r| r.vars.clone()).unwrap_or_default();
		let errors: Vec<Option<String>> =
			self.results.as_ref().map(|r| r.recode_errors.clone()).unwrap_or_default();
		let mut changed = false;
		let mut remove = None;
		let mut browse = None;
		let files: Vec<_> =
			self.dash.recodes.iter().map(|r| r.nearest.file.clone()).collect();
		let attrs: Vec<_> = files
			.iter()
			.map(|file| (!file.is_empty()).then(|| self.attrs(file)))
			.collect();
		egui::Frame::group(ui.style()).corner_radius(8.0).inner_margin(12.0).show(ui, |ui| {
			epi_ui::section(ui, tr("Recoded variables"));
			ui.label(egui::RichText::new(tr("A new variable from another: a range runs From up to, not including, To (LOVALUE / HIVALUE for no limit); leave To empty for one value. Use it in any card.")).small().weak());
			ui.add_space(6.0);
			for (k, r) in self.dash.recodes.iter_mut().enumerate() {
				let (edited, delete) = recode_header(ui, k, r, &vars);
				changed |= edited;
				if delete {
					remove = Some(k);
				}
				let problem = r.problem().or_else(|| errors.get(k).cloned().flatten());
				if let Some(p) = problem {
					ui.label(egui::RichText::new(tr(&p)).small().color(ui.visuals().warn_fg_color));
				}
				if r.how == model::How::Clusters {
					changed |= cluster_rows(ui, k, &mut r.clusters, &vars);
					ui.separator();
					continue;
				}
				if r.how == model::How::Nearest {
					let (edited, pick_file) = nearest_rows(ui, k, &mut r.nearest, &vars, attrs[k].as_ref());
					changed |= edited;
					browse = pick_file.then_some(k).or(browse);
					ui.separator();
					continue;
				}
				if r.how == model::How::Expression {
					changed |= expression_row(ui, r);
					ui.separator();
					continue;
				}
				if r.how == model::How::Conditional {
					changed |= conditional_rows(ui, k, r);
					ui.separator();
					continue;
				}
				changed |= range_rows(ui, k, r, &mut self.fill, &mut self.status);
				ui.separator();
			}
			if ui.button(tr("+ New recoded variable")).clicked() {
				self.dash.recodes.push(model::Recode { rows: vec![Default::default()], ..Default::default() });
			}
		});
		if let Some(k) = browse {
			self.pick_facilities(ui, &format!("nearest:{k}"), &files[k]);
		}
		if let Some(k) = remove {
			self.dash.recodes.remove(k);
			if let Some(results) = &mut self.results {
				if k < results.recode_errors.len() {
					results.recode_errors.remove(k);
				}
			}
			self.fill.clear();
			changed = true;
		}
		if changed {
			self.dirty = true;
		}
		ui.add_space(8.0);
	}

	/// One card in its grid cell. Returns the action and the drag handle.
	fn card(
		&mut self,
		ui: &mut egui::Ui,
		i: usize,
		movable: bool,
		vars: &[String],
		map_attrs: &std::collections::HashMap<usize, Result<Vec<String>, String>>,
	) -> (Option<CardAction>, Option<egui::Response>) {
		use epi_ui::fonts::SPACE;

		let frame = egui::Frame::group(ui.style())
			.corner_radius(8.0)
			.inner_margin(SPACE);
		frame.show(ui, |ui| {
			ui.set_width(ui.available_width());
			ui.spacing_mut().item_spacing.y = SPACE;
			let (action, title) = card_header(ui, &self.dash.cards[i], i, movable);
			// Reserve room for scrollbars so overflow is visible without a hover.
			ui.spacing_mut().scroll = egui::style::ScrollStyle {
				bar_width: SPACE,
				..egui::style::ScrollStyle::solid()
			};
			let body = egui::ScrollArea::both()
				.id_salt(("card", i))
				.max_height(ui.available_height().max(0.0))
				.min_scrolled_height(0.0)
				.min_scrolled_width(0.0)
				.auto_shrink(false)
				.show(ui, |ui| self.card_body(ui, i, vars, map_attrs))
				.inner;
			(action.or(body), title)
		})
		.inner
	}

	fn card_body(
		&mut self,
		ui: &mut egui::Ui,
		i: usize,
		vars: &[String],
		map_attrs: &std::collections::HashMap<usize, Result<Vec<String>, String>>,
	) -> Option<CardAction> {
		let mut action = None;
		let facilities = self.dash.cards[i].facilities.clone();
		let site_attrs = (self.editing == Some(i) && !facilities.is_empty())
			.then(|| self.attrs(&facilities));
		let card = &mut self.dash.cards[i];
		if card.kind == Kind::Map
			&& ui.checkbox(
				&mut card.background,
				tr("Show street background (OpenStreetMap, uses internet)"),
			)
			.on_hover_text(tr(
				"Downloads tiles for this map area. Tiles stay cached for 30 days.",
			))
			.changed()
		{
			self.dirty = true;
		}
		if self.editing == Some(i) {
			let attrs = if card.kind == Kind::Map
				&& card.chart != "Points" && !card.file.trim().is_empty()
			{
				Some(map_attrs.get(&i).cloned().unwrap_or(Ok(Vec::new())))
			} else {
				None
			};
			let out = self.results.as_ref().and_then(|r| r.cards.get(i));
			let children = out.map_or(&[][..], |o| o.children.as_slice());
			let groups = out.map_or(&[][..], |o| o.groups.as_slice());
			let dates =
				self.results.as_ref().map_or(&[][..], |r| r.date_vars.as_slice());
			let (changed, browse) = edit_card(
				ui,
				i,
				card,
				vars,
				(children, groups, dates),
				attrs.as_ref(),
			);
			if changed {
				self.time_index.remove(&i);
				if self.playing == Some(i) {
					self.playing = None;
				}
				self.dirty = true;
			}
			if card.kind == Kind::Map {
				let (changed, pick_file) = facility_settings(
					ui,
					i,
					&mut card.facilities,
					&mut card.facility_name,
					site_attrs.as_ref(),
				);
				self.dirty |= changed;
				if pick_file {
					action = Some((i, "facility-file"));
				}
			}
			if browse {
				action = Some((i, "map-file"));
			}
		}
		self.card_output(ui, i);
		self.time_controls(ui, i);
		action
	}

	/// A card's result: its graphs, or its tables and text.
	fn card_output(&self, ui: &mut egui::Ui, i: usize) {
		let width = ui.available_width();
		let out = self.results.as_ref().and_then(|r| r.cards.get(i));
		match out {
			Some(o) => {
				if let Some(e) = &o.error {
					ui.label(egui::RichText::new(e)
						.color(ui.visuals().warn_fg_color));
				}
				let dark = ui.visuals().dark_mode;
				for (g, chart) in o.graphs.iter().enumerate() {
					let theme = if dark {
						epi_graph::Theme::Dark
					} else {
						epi_graph::Theme::Light
					};
					let uri = format!(
						"bytes://dash-{}-{i}-{g}-{}.svg",
						self.run_id,
						if dark { "d" } else { "l" }
					);
					// built once per run: a map with its street tiles is large
					let img = if ui.ctx().try_load_bytes(&uri).is_ok() {
						egui::Image::new(uri)
					} else {
						egui::Image::from_bytes(
							uri,
							epi_graph::svg(chart, theme, 900.0, 480.0)
								.into_bytes(),
						)
					};
					let response = ui.add(img.max_width(width));
					epi_ui::map::facility_hover(response, chart);
				}
				if (o.graphs.is_empty()
					|| self.dash
						.cards
						.get(i)
						.is_some_and(Card::shows_graph_text))
					&& !o.text.is_empty()
				{
					card_text(ui, o);
				}
			}
			None => {
				ui.label(egui::RichText::new(tr("Open data to see this card."))
					.weak());
			}
		}
	}

	fn pick_facilities(&mut self, ui: &egui::Ui, tag: &str, file: &str) {
		let path = epi_data::resolve(&self.base(), file);
		self.files.show(
			ui.ctx(),
			tag,
			tr("Facilities file"),
			epi_ui::files::start_dir(&path.to_string_lossy()),
			(tr("Facilities file"), &["csv", "shp", "geojson", "kml"]),
			None,
		);
	}

	/// Remove or edit a card, or choose its map file.
	fn card_action(&mut self, ui: &mut egui::Ui, i: usize, what: &str) {
		match what {
			"remove" => {
				self.dash.cards.remove(i);
				self.editing = None;
			}
			"facility-file" => {
				let file = self.dash.cards[i].facilities.clone();
				self.pick_facilities(ui, &format!("facility:{i}"), &file);
			}
			"map-file" => {
				let start = epi_ui::files::start_dir(
					&epi_data::resolve(
						&self.base(),
						self.dash.cards[i].file.trim(),
					)
					.display()
					.to_string(),
				);
				let ctx = ui.ctx().clone();
				self.files.show(
					&ctx,
					&format!("map:{i}"),
					"Choose the map (boundaries)",
					start,
					epi_ui::files::MAPS,
					None,
				);
			}
			_ => self.editing = if self.editing == Some(i) { None } else { Some(i) },
		}
		if !matches!(what, "edit" | "map-file" | "facility-file") {
			self.time_index.clear();
			self.playing = None;
			self.dirty = true;
		}
	}

	fn add_card(&mut self, kind: Kind) {
		self.dash.cards.push(Card::new(kind));
		self.editing = self.dash.place_cards();
		self.time_index.clear();
		self.playing = None;
		self.dirty = true;
	}

	/// The toolbar's Add card menu: every card type, one click, with the
	/// epi curve (a Chart setting) listed on its own so it can be found.
	fn add_card_menu(&mut self, ui: &mut egui::Ui) {
		if ui.button(tr("Epi curve")).on_hover_text(tr("Cases by date of onset")).clicked() {
			self.add_epi_curve();
			ui.close();
			return;
		}
		ui.separator();
		let Some(k) = Kind::ALL.into_iter().find(|k| ui.button(k.label()).clicked()) else {
			return;
		};
		self.add_card(k);
		ui.close();
	}

	/// A Chart card set to Epi Curve by day on the first date variable.
	fn add_epi_curve(&mut self) {
		let date = self.results.as_ref().and_then(|r| r.date_vars.first().cloned());
		self.add_card(Kind::Chart);
		if let Some(c) = self.dash.cards.last_mut() {
			epi_curve_card(c, date);
		}
	}

	/// Epi Info 7's canvas menu: right-click the dashboard to add a gadget,
	/// grouped as there.
	fn gadget_menu(&mut self, ui: &mut egui::Ui) {
		ui.label(egui::RichText::new(tr("Add Analysis Gadget")).strong());
		let mut chosen = None;
		for &(group, kinds) in GADGETS {
			ui.menu_button(group, |ui| {
				chosen = kinds
					.iter()
					.copied()
					.find(|k| ui.button(k.label()).clicked())
					.or(chosen);
			});
		}
		if let Some(k) = chosen {
			self.add_card(k);
			ui.close();
		}
	}

	/// Recent ▾: files opened lately in any Sieben tool (EI7's "Recent data
	/// sources"); a menu, so it takes no room on the bar.
	fn recent_menu(&mut self, ui: &mut egui::Ui) {
		let recent = self.recent.clone();
		if recent.is_empty() {
			return;
		}
		ui.menu_button(tr("Recent"), |ui| {
			for p in &recent {
				let name =
					epi_ui::files::file_name(&p.display().to_string(), "data");
				if ui.button(name).on_hover_text(p.display().to_string()).clicked()
				{
					self.dash.source = p.display().to_string();
					self.open_data();
					ui.close();
				}
			}
		})
		.response
		.on_hover_text(tr("Data files opened lately"));
	}

	/// No cards yet: what to do next, with Open data… when there is no data.
	fn empty_page(&mut self, ui: &mut egui::Ui) {
		let loaded = self.results.is_some()
			&& self.error.is_none()
			&& !self.dash.source.trim().is_empty();
		ui.add_space(30.0);
		let open = ui
			.vertical_centered(|ui| {
				ui.label(egui::RichText::new(tr("No cards yet")).heading());
				if loaded {
					ui.label(tr("Use Add card above, or right-click here."));
					return false;
				}
				ui.label(tr(
					"Choose the data first: CSV, Excel or an Epi Info project.",
				));
				ui.add_space(epi_ui::fonts::SPACE);
				epi_ui::primary_button(ui, tr("Open data…")).clicked()
			})
			.inner;
		if open {
			let ctx = ui.ctx().clone();
			self.choose(&ctx, "data");
		}
	}

	fn cards(&mut self, ui: &mut egui::Ui) {
		if let Some(e) = &self.error {
			ui.label(egui::RichText::new(e).color(ui.visuals().error_fg_color));
		}
		if self.dash.cards.is_empty() {
			self.empty_page(ui);
			return;
		}
		let vars = self.results.as_ref().map(|r| r.vars.clone()).unwrap_or_default();
		self.dash.place_cards();
		// attributes of the map files of the card being edited
		let mut map_attrs = std::collections::HashMap::new();
		if let Some(i) = self.editing {
			if let Some(f) = self
				.dash
				.cards
				.get(i)
				.filter(|c| c.kind == Kind::Map && !c.file.trim().is_empty())
				.map(|c| c.file.clone())
			{
				map_attrs.insert(i, self.attrs(&f));
			}
		}
		let width = ui.available_width();
		let movable = width >= 700.0;
		let step = (width + GRID_GAP) / 12.0;
		let origin = ui.next_widget_position();
		let mut bottom = 0.0_f32;
		let mut action = None;
		let mut drag = None;
		for i in 0..self.dash.cards.len() {
			let Some(p) = self.dash.cards[i].place else { continue };
			let pos = if movable { p } else { Place { col: 0, row: 0, w: 12, ..p } };
			let start = origin + egui::vec2(0.0, if movable { 0.0 } else { bottom });
			let rect = grid_rect(start, step, pos);
			bottom = bottom.max(rect.bottom() - origin.y + GRID_GAP);
			let mut child =
				ui.new_child(egui::UiBuilder::new().id_salt(i).max_rect(rect));
			child.set_clip_rect(ui.clip_rect().intersect(rect));
			let (clicked, title) = self.card(&mut child, i, movable, &vars, &map_attrs);
			action = clicked.or(action);
			if let Some(title) = title {
				let grip = resize_grip(&child, rect);
				drag = drag.or([(&title, false), (&grip, true)]
					.into_iter()
					.find_map(|(r, resize)| {
						dragged_place(r, step, p, resize)
							.map(|place| (i, place, r.drag_stopped()))
					}));
			}
		}
		ui.allocate_space(egui::vec2(width, bottom + GRID_ROW));
		if let Some((i, place, released)) = drag {
			if released
				&& self.dash.cards[i].place != Some(place)
				&& self.dash.settle_places(Some((i, place)))
			{
				self.editing = None;
				self.time_index.clear();
				self.playing = None;
				self.dirty = true;
			} else if !released {
				ui.painter().rect_stroke(
					grid_rect(origin, step, place),
					8.0,
					egui::Stroke::new(
						2.0,
						ui.visuals()
							.selection
							.stroke
							.color
							.gamma_multiply(0.5),
					),
					egui::StrokeKind::Inside,
				);
			}
		} else if let Some((i, what)) = action {
			self.card_action(ui, i, what);
		}
	}

	fn screenshot_step(&mut self, ctx: &egui::Context) {
		let Some(shot) = &mut self.shot else { return };
		if shot.done.load(Ordering::SeqCst) {
			ctx.send_viewport_cmd(egui::ViewportCommand::Close);
			return;
		}
		shot.frames += 1;
		if shot.frames >= 12 && !shot.requested {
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
}

/// A variable picker; `optional` adds "(none)". True if changed.
fn pick(
	ui: &mut egui::Ui,
	id: (usize, &str),
	value: &mut String,
	vars: &[String],
	optional: bool,
) -> bool {
	let before = value.clone();
	let shown = if value.is_empty() {
		if optional { "(none)" } else { "choose…" }.to_string()
	} else {
		value.clone()
	};
	// a search line on top for long lists; typing goes straight into it
	let find_id = egui::Id::unique((id.0, id.1, "find"));
	egui::ComboBox::from_id_salt(id).width(170.0).height(420.0).selected_text(shown).show_ui(
		ui,
		|ui| {
			let mut find: String =
				ui.data_mut(|d| d.get_temp(find_id).unwrap_or_default());
			if vars.len() > 8 {
				let r = ui.add(egui::TextEdit::singleline(&mut find)
					.hint_text(tr("Find a variable"))
					.desired_width(160.0));
				if !r.has_focus() && find.is_empty() {
					r.request_focus();
				}
				ui.data_mut(|d| d.insert_temp(find_id, find.clone()));
			}
			let find = find.to_lowercase();
			if optional && find.is_empty() {
				ui.selectable_value(value, String::new(), "(none)");
			}
			for v in vars.iter().filter(|v| v.to_lowercase().contains(&find)) {
				ui.selectable_value(value, v.clone(), v);
			}
		},
	);
	if *value != before {
		ui.data_mut(|d| d.remove::<String>(find_id));
	}
	*value != before
}

/// A card's text result, with its frequency and means tables drawn as tables.
fn card_text(ui: &mut egui::Ui, o: &model::CardOut) {
	ui.vertical(|ui| {
		let mut start = 0;
		for table in &o.frequencies {
			let prefix = o.text[start..table.range.start].trim();
			if !prefix.is_empty() {
				ui.monospace(prefix);
			}
			ui.push_id(table.range.start, |ui| {
				epi_ui::report(
					ui,
					&table.rows,
					table.missing,
					&o.text[table.range.clone()],
					&table.header_rows,
					&table.tail,
					&table.statistic,
				)
			});
			start = table.range.end;
		}
		let tail = o.text[start..].trim();
		if !tail.is_empty() {
			ui.add(egui::Label::new(egui::RichText::new(tail).monospace()).extend());
		}
	});
}

/// A card’s title bar with its move area and action buttons.
#[derive(Clone, Copy, PartialEq, Debug)]
enum StatusFile {
	Saved,
	Program,
}

/// The status line's button for its file; returns a new status on error.
fn status_file_button(ui: &mut egui::Ui, file: Option<&(PathBuf, StatusFile)>) -> Option<String> {
	let (path, kind) = file?;
	match kind {
		StatusFile::Saved => {
			let folder = path.parent()?;
			ui.small_button(tr("Show folder"))
				.clicked()
				.then(|| epi_ui::files::open_with_desktop(folder))
				.filter(|m| !m.is_empty())
		}
		StatusFile::Program => {
			if !ui.small_button(tr("Open in Analysis")).clicked() {
				return None;
			}
			let args = [path.display().to_string()];
			epi_ui::launch::launch("epi-analysis", "Epi Info Analysis", &args).err()
		}
	}
}

/// Turn a new Chart card into a daily epi curve of `date`, if known.
fn epi_curve_card(c: &mut Card, date: Option<String>) {
	c.chart = "Epi Curve".into();
	c.interval = "1 day".into();
	if let Some(d) = date {
		c.a = d;
	}
}

fn card_header(
	ui: &mut egui::Ui,
	card: &Card,
	i: usize,
	movable: bool,
) -> (Option<CardAction>, Option<egui::Response>) {
	let mut action = None;
	let mut handle = None;
	ui.horizontal(|ui| {
		let title = epi_ui::section(ui, card.title());
		if movable {
			handle = Some(title
				.interact(egui::Sense::drag())
				.on_hover_and_drag_cursor(egui::CursorIcon::Grab)
				.on_hover_text(tr("Drag to move")));
		}
		if !card.filter.trim().is_empty() {
			ui.label(egui::RichText::new(format!("where {}", card.filter.trim()))
				.small()
				.weak());
		}
		ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
			if ui.add(icons::icon_button(ui, Icon::X))
				.on_hover_text(tr("Remove the card"))
				.clicked()
			{
				action = Some((i, "remove"));
			}
			if ui.add(egui::Button::new((
					icons::image(ui, Icon::Pencil, icons::Size::Small),
					tr("Edit"),
				))
				.small())
				.on_hover_text(tr("Change the card"))
				.clicked()
			{
				action = Some((i, "edit"));
			}
		});
	});
	(action, handle)
}

fn time_settings(ui: &mut egui::Ui, i: usize, c: &mut Card, dates: &[String]) -> bool {
	ui.label(tr("Time field"));
	let mut changed = pick(ui, (i, "time_field"), &mut c.time_field, dates, true);
	ui.end_row();
	if !c.time_field.is_empty() {
		ui.label(tr("Time step"));
		let before = c.time_step.clone();
		egui::ComboBox::from_id_salt((i, "time_step")).selected_text(&c.time_step).show_ui(
			ui,
			|ui| {
				for step in ["Day", "Week", "Month"] {
					ui.selectable_value(&mut c.time_step, step.into(), step);
				}
			},
		);
		changed |= c.time_step != before;
		ui.end_row();
		ui.label(tr("Show"));
		changed |= ui
			.selectable_value(&mut c.time_cumulative, true, "Up to this date")
			.changed();
		changed |= ui
			.selectable_value(&mut c.time_cumulative, false, "This period only")
			.changed();
		ui.end_row();
	}
	changed
}

/// Map card: coordinates, colour, clusters and distance rings.
fn map_point_rows(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut Card,
	vars: &[String],
	groups: &[String],
) -> bool {
	let mut changed = false;
	ui.label(tr("Latitude"));
	changed |= pick(ui, (i, "a"), &mut c.a, vars, false);
	ui.end_row();
	ui.label(tr("Longitude"));
	changed |= pick(ui, (i, "b"), &mut c.b, vars, false);
	ui.end_row();
	ui.label(tr("Colour by"));
	if pick(ui, (i, "c"), &mut c.c, vars, true) {
		c.radius_group.clear();
		changed = true;
	}
	ui.end_row();
	ui.label(tr("Rings"));
	changed |= ui
		.add_enabled(
			!c.c.trim().is_empty(),
			egui::Checkbox::new(&mut c.group_rings, tr("Ring each group")),
		)
		.changed();
	ui.end_row();
	ui.label(tr("Clusters"));
	changed |= ui
		.checkbox(
			&mut c.cluster,
			tr("records close together as one circle with their number"),
		)
		.changed();
	ui.end_row();
	ui.label(tr("Rings (km)"));
	changed |= ui
		.add(egui::DragValue::new(&mut c.radius).range(0.0..=1_000_000.0).speed(0.1))
		.on_hover_text(tr("0 draws no rings"))
		.changed();
	ui.end_row();
	if c.radius > 0.0 && c.facilities.trim().is_empty() && !c.c.is_empty() {
		ui.label(tr("Ring centre group"));
		changed |= pick(ui, (i, "radius_group"), &mut c.radius_group, groups, true);
		ui.end_row();
	}
	changed
}

/// Map card: area values or dot density, and records on top.
fn map_area_rows(ui: &mut egui::Ui, i: usize, c: &mut Card, vars: &[String]) -> bool {
	let mut changed = false;
	let dots = c.chart == "Dot density";
	if !dots {
		changed |= map_shade_row(ui, i, c);
	}
	ui.label(if dots { tr("Count") } else { tr("Variable") });
	changed |= pick(ui, (i, "a"), &mut c.a, vars, false);
	ui.end_row();
	if dots {
		ui.label(tr("One dot ="));
		ui.horizontal(|ui| {
			changed |= ui
				.add(egui::DragValue::new(&mut c.dot_value).range(1..=1_000_000))
				.changed();
			ui.label(tr("records"));
		});
		ui.end_row();
	}
	ui.label(tr("Area variable"));
	changed |= pick(ui, (i, "b"), &mut c.b, vars, false);
	ui.end_row();
	ui.label(tr("Records on top"));
	ui.horizontal(|ui| {
		changed |= pick(ui, (i, "lat"), &mut c.lat, vars, true);
		changed |= pick(ui, (i, "lon"), &mut c.lon, vars, true);
	})
	.response
	.on_hover_text(tr("Latitude and longitude: the records as points over the shaded areas"));
	ui.end_row();
	if !c.lat.is_empty() && !c.lon.is_empty() {
		ui.label(tr("Colour points by"));
		changed |= pick(ui, (i, "point_group"), &mut c.point_group, vars, true);
		ui.end_row();
	}
	changed
}

fn map_shade_row(ui: &mut egui::Ui, i: usize, c: &mut Card) -> bool {
	ui.label(tr("Shade by"));
	let selected = if c.population_rate {
		tr("Rate per population")
	} else if c.agg == "COUNT" {
		tr("Count")
	} else {
		&c.agg
	};
	let mut changed = false;
	egui::ComboBox::from_id_salt((i, "agg")).selected_text(selected).show_ui(ui, |ui| {
		for agg in AGGS {
			let label = if agg == "COUNT" { tr("Count") } else { agg };
			if ui.selectable_label(!c.population_rate && c.agg == agg, label).clicked()
			{
				changed |= c.population_rate || c.agg != agg;
				c.population_rate = false;
				c.agg = agg.into();
			}
		}
		if ui.selectable_label(c.population_rate, tr("Rate per population")).clicked() {
			changed |= !c.population_rate;
			c.population_rate = true;
			if c.agg != "COUNT" && c.agg != "SUM" {
				c.agg = "COUNT".into();
			}
		}
	});
	ui.end_row();
	changed
}

fn population_rows(ui: &mut egui::Ui, i: usize, c: &mut Card, attrs: &[String]) -> bool {
	ui.label(tr("Population attribute"));
	let mut changed = pick(ui, (i, "population"), &mut c.population, attrs, false);
	ui.end_row();
	ui.label(tr("Per"));
	let scales = [(100, "100"), (1000, "1,000"), (10000, "10,000"), (100000, "100,000")];
	let current =
		scales.iter().find(|&&(per, _)| per == c.per).map_or("1,000", |&(_, label)| label);
	egui::ComboBox::from_id_salt((i, "per")).selected_text(current).show_ui(ui, |ui| {
		for (per, label) in scales {
			changed |= ui.selectable_value(&mut c.per, per, label).changed();
		}
	});
	ui.end_row();
	ui.label("");
	changed |= ui.checkbox(&mut c.smooth, tr("Smooth small areas (empirical Bayes)")).changed();
	ui.end_row();
	changed
}

fn facility_settings(
	ui: &mut egui::Ui,
	i: usize,
	file: &mut String,
	name: &mut String,
	attrs: Option<&Result<Vec<String>, String>>,
) -> (bool, bool) {
	let mut changed = false;
	let mut browse = false;
	ui.horizontal(|ui| {
		ui.label(tr("Facilities file"));
		browse = ui.button(tr("Choose…")).clicked();
		if let Some(filename) = std::path::Path::new(file).file_name() {
			ui.label(filename.to_string_lossy());
			if ui.add(icons::icon_button(ui, Icon::X)).clicked() {
				file.clear();
				name.clear();
				changed = true;
			}
		}
	});
	if !file.is_empty() {
		match attrs {
			Some(Ok(fields)) => {
				ui.horizontal(|ui| {
					ui.label(tr("Facility name"));
					changed |=
						pick(ui, (i, "facility-name"), name, fields, true);
				});
			}
			Some(Err(err)) => {
				ui.label(err);
			}
			None => {}
		}
	}
	(changed, browse)
}

/// Map card: the map file; returns (changed, Choose… clicked).
fn map_file_row(ui: &mut egui::Ui, c: &mut Card, points: bool) -> (bool, bool) {
	let mut changed = false;
	let mut browse = false;
	ui.label(if points { "Areas under (optional)" } else { "Map file" });
	ui.horizontal(|ui| {
		browse = ui
			.button(tr("Choose…"))
			.on_hover_text(tr("A .kml, .geojson or .shp file of the areas"))
			.clicked();
		if ui.button(tr("Built-in countries")).clicked() {
			c.file = epi_map::COUNTRIES.into();
			c.population.clear();
			if !points {
				c.c = "country".into();
			}
			changed = true;
		}
		let name = std::path::Path::new(c.file.trim())
			.file_name()
			.map(|n| n.to_string_lossy().to_string())
			.unwrap_or_default();
		ui.label(if name.is_empty() { "none".to_string() } else { name });
		if points && !c.file.is_empty() && ui.add(icons::icon_button(ui, Icon::X)).clicked()
		{
			c.file.clear();
			changed = true;
		}
	});
	ui.end_row();
	(changed, browse)
}

/// Map card: the map's attribute that matches the area variable.
fn map_match_row(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut Card,
	attrs: Option<&Result<Vec<String>, String>>,
) -> bool {
	let mut changed = false;
	ui.label(tr("Matches the map's"));
	match attrs {
		Some(Ok(a)) if !a.is_empty() => changed |= pick(ui, (i, "c"), &mut c.c, a, false),
		Some(Err(e)) => {
			ui.label(egui::RichText::new(e).color(ui.visuals().warn_fg_color));
		}
		_ => {
			ui.label(egui::RichText::new(tr("choose the map file first")).weak());
		}
	}
	ui.end_row();
	changed
}

/// Map card settings; returns (changed, Choose… clicked).
fn edit_map(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut Card,
	vars: &[String],
	groups: &[String],
	attrs: Option<&Result<Vec<String>, String>>,
) -> (bool, bool) {
	let mut changed = false;
	ui.label(tr("Map"));
	ui.horizontal(|ui| {
		for m in MAPS {
			if ui.selectable_label(c.chart == m, m).clicked() && c.chart != m {
				c.chart = m.to_string();
				(c.a, c.b, c.c) = (String::new(), String::new(), String::new());
				changed = true;
			}
		}
	});
	ui.end_row();
	let points = c.chart == "Points";
	if points {
		changed |= map_point_rows(ui, i, c, vars, groups);
	} else {
		changed |= map_area_rows(ui, i, c, vars);
	}
	let (ch, browse) = map_file_row(ui, c, points);
	changed |= ch;
	if !points {
		changed |= map_match_row(ui, i, c, attrs);
		if c.chart == "Shaded areas" {
			ui.label("");
			changed |= ui
				.checkbox(&mut c.hotspots, tr("Show hotspots (Getis-Ord Gi*)"))
				.changed();
			ui.end_row();
		}
		if c.chart == "Shaded areas" && c.population_rate {
			let names = attrs
				.and_then(|result| result.as_ref().ok())
				.map_or(&[][..], Vec::as_slice);
			changed |= population_rows(ui, i, c, names);
		}
	}
	(changed, browse)
}

/// Chart card settings; returns (changed, stop: growth charts end the
/// card's settings there, without the card filter).
fn edit_chart(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut Card,
	vars: &[String],
	children: &[String],
) -> (bool, bool) {
	let mut changed = false;
	ui.label(tr("Chart"));
	let before = c.chart.clone();
	egui::ComboBox::from_id_salt((i, "chart")).selected_text(&c.chart).show_ui(ui, |ui| {
		for k in CHARTS {
			ui.selectable_value(&mut c.chart, k.to_string(), k);
		}
	});
	changed |= c.chart != before;
	ui.end_row();
	if c.chart == "Growth chart" {
		use epi_analysis::graph::{indicators, REFERENCES};
		let g = &mut c.growth;
		if !REFERENCES.contains(&g.reference.as_str()) {
			g.reference = REFERENCES[0].into();
		}
		let mut menu =
			|ui: &mut egui::Ui, label: &str, value: &mut String, options: &[&str]| {
				ui.label(label);
				egui::ComboBox::from_id_salt((i, label))
					.selected_text(if value.is_empty() {
						"Choose…"
					} else {
						value.as_str()
					})
					.show_ui(ui, |ui| {
						for &option in options {
							changed |= ui
								.selectable_value(
									value,
									option.to_owned(),
									option,
								)
								.changed();
						}
					});
				ui.end_row();
			};
		menu(ui, "Reference", &mut g.reference, &REFERENCES);
		let options = indicators(&g.reference);
		if !options.contains(&g.indicator.as_str()) {
			g.indicator = options[0].into();
		}
		menu(ui, "Indicator", &mut g.indicator, options);
		menu(ui, "Reference sex", &mut g.sex, &["Boys", "Girls"]);
		for (label, field) in [
			("Age (months)", &mut c.a),
			("Measurement", &mut c.b),
			("Child ID field", &mut g.id_field),
		] {
			ui.label(label);
			if pick(ui, (i, label), field, vars, false) {
				changed = true;
				if label == "Child ID field" {
					g.child.clear();
					g.name.clear();
				}
			}
			ui.end_row();
		}
		if let Some(label) = epi_analysis::graph::size_axis(&g.indicator) {
			ui.label(label);
			changed |= pick(ui, (i, "size"), &mut c.c, vars, false);
			ui.end_row();
		}
		ui.label(tr("Child ID"));
		if pick(ui, (i, "child"), &mut g.child, children, false) {
			// another child: the name no longer fits
			g.name.clear();
			changed = true;
		}
		ui.end_row();
		return (changed, true);
	}
	ui.label(match c.chart.as_str() {
		"Epi Curve" => "Date",
		"Scatter" => "Across (a number)",
		_ => "Variable",
	});
	changed |= pick(ui, (i, "a"), &mut c.a, vars, false);
	ui.end_row();
	let scatter = c.chart == "Scatter";
	ui.label(if scatter { "Up the side (a number)" } else { "Split by" });
	changed |= pick(ui, (i, "b"), &mut c.b, vars, !scatter);
	ui.end_row();
	if c.chart == "Epi Curve" {
		ui.label(tr("Interval"));
		let r = ui.add(egui::TextEdit::singleline(&mut c.interval)
			.hint_text(tr("1 day, 1 week, 2 hours"))
			.desired_width(120.0));
		changed |= r.lost_focus();
		ui.end_row();
	}
	(changed, false)
}

/// The card's settings: (something changed, Choose… pressed for a map file).
fn edit_card(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut Card,
	vars: &[String],
	(children, groups, dates): (&[String], &[String], &[String]),
	attrs: Option<&Result<Vec<String>, String>>,
) -> (bool, bool) {
	let mut changed = false;
	let mut browse = false;
	egui::Grid::new(("edit", i)).num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
		match c.kind {
			Kind::Frequency => {
				ui.label(tr("Variable"));
				changed |= pick(ui, (i, "a"), &mut c.a, vars, false);
				ui.end_row();
			}
			Kind::CombinedFrequency | Kind::Rates | Kind::Aberration => {
				changed |= surveillance_settings(ui, i, c, vars, dates);
			}
			Kind::Table => {
				ui.label(tr("Exposure (rows)"));
				changed |= pick(ui, (i, "a"), &mut c.a, vars, false);
				ui.end_row();
				ui.label(tr("Outcome (columns)"));
				changed |= pick(ui, (i, "b"), &mut c.b, vars, false);
				ui.end_row();
			}
			Kind::Means => {
				ui.label(tr("Number variable"));
				changed |= pick(ui, (i, "a"), &mut c.a, vars, false);
				ui.end_row();
				ui.label(tr("By group"));
				changed |= pick(ui, (i, "b"), &mut c.b, vars, true);
				ui.end_row();
			}
			Kind::Chart => {
				let (ch, stop) = edit_chart(ui, i, c, vars, children);
				changed |= ch;
				if stop {
					return;
				}
			}
			Kind::Map => {
				let (ch, br) = edit_map(ui, i, c, vars, groups, attrs);
				changed |= ch;
				browse = br;
				if c.chart == "Points" {
					changed |= time_settings(ui, i, c, dates);
				}
			}
			Kind::Logistic | Kind::Linear => {
				ui.label(if c.kind == Kind::Logistic {
					"Outcome (yes/no)"
				} else {
					"Outcome (a number)"
				});
				changed |= pick(ui, (i, "a"), &mut c.a, vars, false);
				ui.end_row();
				ui.label(tr("Exposures"));
				ui.vertical(|ui| {
					let r = ui.add(egui::TextEdit::singleline(&mut c.b)
						.hint_text(tr("names; (GROUP) for categories"))
						.desired_width(260.0));
					changed |= r.lost_focus();
					let mut add = String::new();
					if pick(ui, (i, "addx"), &mut add, vars, false) {
						c.b = format!("{} {add}", c.b.trim())
							.trim()
							.to_string();
						changed = true;
					}
				});
				ui.end_row();
			}
			Kind::List => {
				ui.label(tr("Variables"));
				ui.vertical(|ui| {
					let r = ui.add(egui::TextEdit::singleline(&mut c.a)
						.hint_text(tr("* for all, or names"))
						.desired_width(260.0));
					changed |= r.lost_focus();
					let mut add = String::new();
					if pick(ui, (i, "add"), &mut add, vars, false) {
						c.a = format!("{} {add}", c.a.trim())
							.trim()
							.to_string();
						changed = true;
					}
				});
				ui.end_row();
			}
		}
		// every card: its own filter, added to the dashboard's
		ui.label(tr("Only where"));
		let r = ui.add(egui::TextEdit::singleline(&mut c.filter)
			.hint_text(tr("this card only, e.g. ILL = (+)"))
			.desired_width(220.0));
		changed |= r.lost_focus();
		ui.end_row();
	});
	(changed, browse)
}

fn surveillance_settings(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut Card,
	vars: &[String],
	dates: &[String],
) -> bool {
	match c.kind {
		Kind::CombinedFrequency => combined_settings(ui, i, c, vars),
		Kind::Rates => rate_settings(ui, i, c, vars),
		Kind::Aberration => aberration_settings(ui, i, c, vars, dates),
		_ => false,
	}
}

fn aberration_settings(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut Card,
	vars: &[String],
	dates: &[String],
) -> bool {
	let settings = &mut c.surveillance;
	ui.label(tr("Date field"));
	let mut changed = pick(ui, (i, "aberration_date"), &mut settings.date_field, dates, false);
	ui.end_row();
	ui.label(tr("Count field"));
	changed |= pick(ui, (i, "aberration_count"), &mut settings.count_field, vars, true);
	ui.end_row();
	ui.label(tr("Lag (days)"));
	changed |= ui.add(egui::DragValue::new(&mut settings.lag).range(0..=365)).changed();
	ui.end_row();
	ui.label(tr("Baseline (days)"));
	changed |= ui.add(egui::DragValue::new(&mut settings.baseline).range(2..=3650)).changed();
	ui.end_row();
	changed
}

fn aggregate_settings(
	ui: &mut egui::Ui,
	i: usize,
	label: &str,
	spec: &mut surveillance::Aggregate,
	vars: &[String],
) -> bool {
	let mut changed = false;
	ui.label(format!("{label} field"));
	changed |= pick(ui, (i, label), &mut spec.field, vars, false);
	ui.end_row();
	ui.label(format!("{label} aggregation"));
	ui.horizontal(|ui| {
		changed |= ui.selectable_value(&mut spec.sum, false, "COUNT").changed();
		changed |= ui.selectable_value(&mut spec.sum, true, "SUM").changed();
	});
	ui.end_row();
	ui.label(format!("{label} only where"));
	changed |= ui
		.add(egui::TextEdit::singleline(&mut spec.condition).desired_width(220.0))
		.lost_focus();
	ui.end_row();
	changed
}

fn rate_settings(ui: &mut egui::Ui, i: usize, c: &mut Card, vars: &[String]) -> bool {
	let settings = &mut c.surveillance;
	let mut changed = aggregate_settings(ui, i, "Numerator", &mut settings.numerator, vars);
	changed |= aggregate_settings(ui, i, "Denominator", &mut settings.denominator, vars);
	ui.label(tr("Multiplier"));
	let before = settings.multiplier;
	egui::ComboBox::from_id_salt((i, "multiplier"))
		.selected_text(epi_data::number_text(before))
		.show_ui(ui, |ui| {
			for value in [100.0, 1_000.0, 100_000.0] {
				ui.selectable_value(
					&mut settings.multiplier,
					value,
					epi_data::number_text(value),
				);
			}
		});
	changed |= settings.multiplier != before;
	ui.end_row();
	ui.label(tr("By group"));
	changed |= pick(ui, (i, "rate_group"), &mut settings.group, vars, true);
	ui.end_row();
	changed
}

fn toggle_field(fields: &mut Vec<String>, var: &str, chosen: bool) {
	if chosen {
		fields.push(var.into());
	} else {
		fields.retain(|field| field != var);
	}
}

fn field_menu(ui: &mut egui::Ui, fields: &mut Vec<String>, vars: &[String]) -> bool {
	let mut changed = false;
	ui.menu_button(tr("Choose fields…"), |ui| {
		for var in vars {
			let mut chosen = fields.contains(var);
			if ui.checkbox(&mut chosen, var).changed() {
				toggle_field(fields, var, chosen);
				changed = true;
			}
		}
	});
	changed
}

fn combined_settings(ui: &mut egui::Ui, i: usize, c: &mut Card, vars: &[String]) -> bool {
	let mut changed = false;
	ui.label(tr("Fields"));
	ui.vertical(|ui| {
		let fields = &mut c.surveillance.fields;
		let menu = ui.push_id(("combined", i), |ui| field_menu(ui, fields, vars));
		changed |= menu.inner;
		ui.label(if fields.is_empty() {
			"None selected".into()
		} else {
			fields.join(", ")
		});
		changed |= ui
			.checkbox(&mut c.surveillance.high_to_low, tr("Highest count first"))
			.changed();
	});
	ui.end_row();
	changed
}

/// The time of day now, in the computer's own time zone.
fn clock() -> String {
	let t = epi_data::DateTime::local_now().to_string();
	t.split(' ').nth(1).unwrap_or(&t).to_string()
}

/// Keep surrounding report text while rendering frequency tables from their cells.
fn card_report_html(out: &model::CardOut, esc: impl Fn(&str) -> String) -> String {
	use std::fmt::Write as _;

	let mut html = String::new();
	let mut start = 0;
	for table in out.frequencies.iter().filter(|table| table.web_table) {
		let prefix = &out.text[start..table.range.start];
		if !prefix.trim().is_empty() {
			write!(html, "<pre>{}</pre>", esc(prefix)).unwrap();
		}
		html.push_str(&table.html_table());
		start = table.range.end;
	}
	let tail = &out.text[start..];
	if !tail.trim().is_empty() {
		write!(html, "<pre>{}</pre>", esc(tail)).unwrap();
	}
	html
}

fn line_list_html(
	list: &epi_analysis::program::interp::ListOutput,
	esc: impl Fn(&str) -> String,
) -> String {
	use std::fmt::Write as _;

	let mut html = String::from("<table class=\"line-list\"><thead><tr>");
	for heading in &list.headings {
		write!(html, "<th>{}</th>", esc(heading)).unwrap();
	}
	html.push_str("</tr></thead><tbody>");
	for row in &list.rows {
		html.push_str("<tr>");
		for cell in row {
			write!(html, "<td>{}</td>", esc(cell)).unwrap();
		}
		html.push_str("</tr>");
	}
	html.push_str("</tbody></table>");
	if list.omitted > 0 {
		let note = tr("…and {n} more").replace("{n}", &list.omitted.to_string());
		write!(html, "<p>{}</p>", esc(&note)).unwrap();
	}
	html
}

/// The dashboard as one web page: cards in a grid, charts as pictures.
fn page_html(d: &Dashboard, r: &Results) -> String {
	let esc = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
	let mut body = String::new();
	for (c, o) in d.cards.iter().zip(&r.cards) {
		let (col, w) = c.place.map_or((1, 6), |p| (p.col + 1, p.w));
		body.push_str(&format!(
			"<section{class} style=\"grid-column: {col} / span {w}\"><h2>{}</h2>",
			esc(&c.title()),
			class = if o.graphs.is_empty() { "" } else { " class=\"chart\"" }
		));
		if !c.filter.trim().is_empty() {
			body.push_str(&format!(
				"<p class=\"meta\">where {}</p>",
				esc(c.filter.trim())
			));
		}
		if let Some(e) = &o.error {
			body.push_str(&format!("<p class=\"error\">{}</p>", esc(e)));
		}
		for g in &o.graphs {
			body.push_str(&format!(
				"<figure>{}</figure>",
				epi_graph::svg(g, epi_graph::Theme::Light, 900.0, 480.0)
			));
		}
		if let Some(list) = &o.list {
			body.push_str(&line_list_html(list, esc));
		} else if (o.graphs.is_empty() || c.shows_graph_text()) && !o.text.is_empty() {
			body.push_str(&card_report_html(o, esc));
		}
		body.push_str("</section>\n");
	}
	let source = epi_data::postgres_security::saved_address(&d.source);
	// the page is shared: the file's name, not the folders of this computer
	let source = if source.contains("://") {
		source
	} else {
		source.rsplit(['/', '\\']).next().unwrap_or_default().to_string()
	};
	let source = if d.form.is_empty() { source } else { format!("{source}:{}", d.form) };
	let filter = if d.filter.trim().is_empty() {
		String::new()
	} else {
		format!(" · filter: {}", esc(d.filter.trim()))
	};
	format!(
		"<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Dashboard</title>\n<style>\nbody {{ background:#fcfcfb; color:#0b0b0b; font-family: 'Noto Sans', sans-serif; margin: 24px auto; padding: 0 16px; max-width: 1400px; }}\nh1 {{ font-family: 'Noto Sans', sans-serif; font-weight:600; font-size: 22px; margin-bottom: 4px; }}\n.meta {{ color:#52514e; font-size: 13px; margin-bottom: 18px; }}\n.grid {{ display:grid; grid-template-columns: repeat(12, 1fr); gap: 16px; }}\n@media print, (max-width: 899px) {{ .grid {{ grid-template-columns: 1fr; }} .grid section {{ grid-column: 1 !important; }} }}\nsection {{ border: 1px solid #e1e0d9; border-radius: 8px; padding: 12px 14px; background: #fff; overflow-x: auto; }}\n@media print {{ .grid {{ display:block; }} section {{ overflow:visible; margin-bottom:16px; }} section.chart {{ break-inside:avoid; page-break-inside:avoid; }} figure svg {{ max-height:18cm; }} tr {{ break-inside:avoid; }} }}\n.line-list {{ table-layout:fixed; }}\n.line-list th, .line-list td {{ text-align:left; overflow-wrap:anywhere; white-space:pre-wrap; }}\nh2 {{ font-size: 15px; margin: 0 0 8px; }}\npre {{ font-size: 12px; line-height: 1.35; margin: 0; }}\ntable {{ border-collapse: collapse; width: 100%; font-size: 13px; }}\nth, td {{ padding: 4px 8px; border-bottom: 1px solid #e1e0d9; text-align: right; }}\nth:first-child, td:first-child {{ text-align: left; }}\nfigure {{ margin: 0; }} figure svg {{ max-width: 100%; height: auto; }}\n.error {{ color:#c0392b; }}\n</style></head><body>\n<h1>Dashboard</h1>\n<p class=\"meta\">{} · {} of {} records{} · {}</p>\n<div class=\"grid\">\n{body}</div>\n</body></html>\n",
		esc(&source),
		r.shown,
		r.total,
		filter,
		clock()
	)
}

impl eframe::App for App {
	fn persist_egui_memory(&self) -> bool {
		self.shot.is_none()
	}

	#[cfg(target_os = "macos")]
	fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
		epi_ui::lifecycle::close_shortcuts(ctx);
	}

	fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
		epi_ui::options::windows(ui.ctx(), true);
		epi_ui::report::bar(ui, "dashboard");
		self.files.set_parent(frame);
		let ctx = ui.ctx().clone();
		self.screenshot_step(&ctx);
		#[cfg(target_os = "macos")]
		self.closing(&ctx);
		self.take_picked();
		if !cfg!(test)
			&& ctx.input(|i| {
				i.events.iter()
					.any(|e| matches!(e, egui::Event::WindowFocused(true)))
			}) {
			self.recent = epi_ui::recent::list();
		}
		if self.auto {
			if self.last_run.elapsed() >= Duration::from_secs(30) {
				self.dirty = true;
			}
			ctx.request_repaint_after(Duration::from_secs(1));
		}
		// time playback: one step a second while ▶ is on
		if self.playing.is_some() {
			self.advance_playback();
			ctx.request_repaint_after(Duration::from_millis(250));
		}
		self.top(ui);
		egui::Panel::bottom("status").show(ui, |ui| {
			ui.horizontal_wrapped(|ui| {
				ui.label(egui::RichText::new(&self.status).small());
				if let Some(note) = status_file_button(ui, self.status_file.as_ref()) {
					self.status = note;
				}
			});
		});
		if self.recoding {
			egui::Panel::left("defined-variables")
				.resizable(true)
				.default_size(400.0)
				.show(ui, |ui| {
					egui::ScrollArea::both().show(ui, |ui| self.recodes(ui));
				});
		}
		if self.filtering {
			egui::Panel::right("data-filters")
				.resizable(true)
				.default_size(240.0)
				.show(ui, |ui| {
					ui.heading(tr("Data filters"));
					let r = ui.add(egui::TextEdit::singleline(
						&mut self.dash.filter,
					)
					.hint_text(tr("e.g. AGE >= 15 AND ILL = (+)"))
					.desired_width(f32::INFINITY));
					if r.lost_focus()
						&& ui.input(|i| i.key_pressed(egui::Key::Enter))
					{
						self.dirty = true;
					}
					if ui.button(tr("Apply")).clicked() {
						self.dirty = true;
					}
				});
		}
		egui::CentralPanel::default().show(ui, |ui| {
			if self.dirty && !self.dash.source.trim().is_empty() {
				let name = epi_ui::files::file_name(&self.dash.source, "data");
				loading(ui, &name);
			} else {
				// the empty canvas answers a right-click (cards above it win)
				let canvas = ui.interact(
					ui.max_rect(),
					ui.scope_id().with("canvas"),
					egui::Sense::click(),
				);
				canvas.context_menu(|ui| self.gadget_menu(ui));
				egui::ScrollArea::vertical()
					.auto_shrink(false)
					.show(ui, |ui| self.cards(ui));
			}
		});
		let date_order = epi_ui::fonts::date_order(&ctx);
		if date_order != self.date_order {
			self.date_order = date_order;
			self.dirty = true;
		}
		if self.dirty {
			ctx.request_repaint();
			if !self.loading_example {
				self.refresh();
			}
		}
	}
}

fn loading(ui: &mut egui::Ui, name: &str) {
	let height = ui.available_height();
	ui.vertical_centered(|ui| {
		ui.add_space(height / 3.0);
		ui.spinner();
		ui.label(format!("Reading {name}…"));
	});
}

/// The canvas menu's groups, as Epi Info 7's Visual Dashboard has them.
const GADGETS: &[(&str, &[Kind])] = &[
	("Statistics", &[Kind::Frequency, Kind::Means]),
	("Tables", &[Kind::Table, Kind::CombinedFrequency, Kind::Rates, Kind::List]),
	("Advanced Statistics", &[Kind::Logistic, Kind::Linear]),
	("Charts", &[Kind::Chart, Kind::Aberration]),
	("Maps", &[Kind::Map]),
];

fn main() -> eframe::Result {
	// portable (portable.txt beside the program): everything in Data/
	let portable = epi_ui::portable::setup();
	// a stop on a bug is written to logs/dashboard.log in the settings folder
	epi_ui::crash::install("dashboard");
	let mut args = std::env::args().skip(1);
	let (mut file, mut shot, mut theme, mut map) = (None, None, None, false);
	let (mut form, mut list, mut points): (Option<String>, bool, Option<(String, String)>) =
		(None, false, None);
	let mut recoding = false;
	let mut loading_example = false;
	while let Some(a) = args.next() {
		match a.as_str() {
			// the start window's Create maps: open with a map card ready
			"--map" => map = true,
			// open the Recode panel (for screenshots)
			"--recoding" => recoding = true,
			// hold the loading spinner (for screenshots)
			"--loading-example" => loading_example = true,
			// from Enter's toolbar: which form, a line list, GPS fields
			"--form" => form = args.next(),
			"--list" => list = true,
			"--points" => {
				points = args.next().and_then(|p| {
					p.split_once(',').map(|(a, b)| {
						(a.trim().to_string(), b.trim().to_string())
					})
				})
			}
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
	let options = eframe::NativeOptions {
		viewport: epi_ui::viewport()
			.with_title("Dashboard — Epi Info Sieben")
			.with_inner_size([1280.0, 800.0])
			.with_min_inner_size([700.0, 500.0]),
		persist_window: shot.is_none(),
		persistence_path: epi_ui::portable::settings(&portable, "dashboard"),
		..epi_ui::lifecycle::native_options()
	};
	eframe::run_native(
		"EpiInfoDashboard",
		options,
		Box::new(move |cc| {
			epi_ui::fonts::install(&cc.egui_ctx);
			epi_ui::lifecycle::started(&cc.egui_ctx);
			egui_extras::install_image_loaders(&cc.egui_ctx);
			if let Some(t) = theme {
				cc.egui_ctx.set_theme(t);
			}
			let mut app = App::new(file, shot);
			app.recoding = recoding;
			app.loading_example = loading_example;
			if let Some(f) =
				form.filter(|f| app.parts.iter().any(|p| p.eq_ignore_ascii_case(f)))
			{
				app.dash.form = f;
				app.refresh();
			}
			if list {
				app.dash.cards
					.push(Card { a: "*".into(), ..Card::new(Kind::List) });
				app.dirty = true;
			}
			if map {
				let card = match &points {
					// the form's GPS fields: a map of the records
					Some((lat, lon)) => Card {
						a: lat.clone(),
						b: lon.clone(),
						chart: "Points".into(),
						background: false,
						..Card::new(Kind::Map)
					},
					None => Card::new(Kind::Map),
				};
				let ready = points.is_some();
				app.dash.cards.push(card);
				if ready {
					app.dirty = true;
				} else {
					app.editing = Some(app.dash.cards.len() - 1);
				}
			}
			Ok(Box::new(app))
		}),
	)?;
	epi_ui::report::clean_exit("dashboard");
	Ok(())
}

/// The options of a drop-down list, one per line.
fn choose_text(ui: &mut egui::Ui, value: &mut String, options: &[String]) {
	for f in options {
		ui.selectable_value(value, f.clone(), f);
	}
}

/// An expression recode's "= expression" box; true when it was edited.
fn expression_row(ui: &mut egui::Ui, r: &mut model::Recode) -> bool {
	ui.horizontal(|ui| {
		ui.label("=");
		ui.add(egui::TextEdit::singleline(&mut r.expr)
			.hint_text("AGE, AGE * 12, YEARS(DOB, VISITDATE), FIRST & \" \" & LAST")
			.desired_width(420.0))
			.lost_focus()
	})
	.inner
}

/// A recoded variable's first row: its name, how it is made, its source
/// A recoded variable's first rows: its name and Delete, how it is made,
/// then its source and "holds numbers". Short rows, so they fit the side
/// panel. Returns (changed, Delete clicked).
fn recode_header(
	ui: &mut egui::Ui,
	k: usize,
	r: &mut model::Recode,
	vars: &[String],
) -> (bool, bool) {
	let mut changed = false;
	let mut delete = false;
	ui.horizontal(|ui| {
		ui.label(tr("New variable"));
		changed |= ui
			.add(egui::TextEdit::singleline(&mut r.name)
				.hint_text(tr("e.g. AgeGroup"))
				.desired_width(130.0))
			.lost_focus();
		delete = ui.small_button(tr("Delete")).clicked();
	});
	let mut how = r.how;
	ui.horizontal_wrapped(|ui| {
		for h in model::How::ALL {
			ui.selectable_value(&mut how, h, tr(h.label()));
		}
	});
	if how != r.how {
		r.how = how;
		changed = true;
		if how == model::How::Clusters && r.name.is_empty() {
			r.name = "ClusterID".into();
		}
		if how == model::How::Nearest && r.name.is_empty() {
			r.name = "DistKm".into();
		}
		if how == model::How::Nearest && r.nearest == model::Nearest::default() {
			r.nearest.name_variable = "NearestFacility".into();
		}
	}
	ui.horizontal(|ui| {
		if r.how == model::How::Ranges {
			ui.label(tr("from"));
			let own: Vec<String> = vars
				.iter()
				.filter(|v| !v.eq_ignore_ascii_case(&r.name))
				.cloned()
				.collect();
			changed |= pick(ui, (k, "recode-src"), &mut r.source, &own, false);
		}
		if !matches!(r.how, model::How::Nearest | model::How::Clusters) {
			changed |= ui.checkbox(&mut r.numeric, tr("holds numbers")).changed();
		}
	});
	(changed, delete)
}

fn cluster_rows(
	ui: &mut egui::Ui,
	i: usize,
	c: &mut model::ClusterFields,
	vars: &[String],
) -> bool {
	let mut changed = false;
	egui::Grid::new(("cluster_fields", i)).show(ui, |ui| {
		for (key, field) in [
			("Latitude", &mut c.lat),
			("Longitude", &mut c.lon),
			("Date field", &mut c.date),
		] {
			ui.label(tr(key));
			changed |= pick(ui, (i, key), field, vars, false);
			ui.end_row();
		}
		ui.label(tr("Distance (km)"));
		changed |= ui
			.add(egui::DragValue::new(&mut c.km).speed(0.1).range(0.0..=f64::MAX))
			.changed();
		ui.end_row();
		ui.label(tr("Days"));
		changed |= ui.add(egui::DragValue::new(&mut c.days)).changed();
		ui.end_row();
		ui.label(tr("Minimum cases"));
		changed |= ui
			.add(egui::DragValue::new(&mut c.min_cases).range(1..=u32::MAX))
			.changed();
		ui.end_row();
	});
	changed
}

fn nearest_rows(
	ui: &mut egui::Ui,
	i: usize,
	n: &mut model::Nearest,
	vars: &[String],
	attrs: Option<&Result<Vec<String>, String>>,
) -> (bool, bool) {
	let mut changed = false;
	ui.label(tr("Straight-line distance in km"));
	egui::Grid::new(("nearest_coordinates", i)).show(ui, |ui| {
		ui.label(tr("Latitude"));
		changed |= pick(ui, (i, "nearest-lat"), &mut n.lat, vars, false);
		ui.end_row();
		ui.label(tr("Longitude"));
		changed |= pick(ui, (i, "nearest-lon"), &mut n.lon, vars, false);
		ui.end_row();
	});
	let (edited, browse) = ui
		.push_id("nearest", |ui| {
			facility_settings(ui, i, &mut n.file, &mut n.name_field, attrs)
		})
		.inner;
	changed |= edited;
	ui.horizontal(|ui| {
		ui.label(tr("Name variable (optional)"));
		changed |= ui.text_edit_singleline(&mut n.name_variable).lost_focus();
	});
	(changed, browse)
}

/// A recode row's new value with its ✕ beside it, in one grid cell.
/// Returns (value edited, ✕ clicked).
fn value_and_drop(ui: &mut egui::Ui, v: &mut String, width: f32) -> (bool, bool) {
	ui.horizontal(|ui| {
		let edited =
			ui.add(egui::TextEdit::singleline(v).desired_width(width)).lost_focus();
		(edited, ui.add(icons::icon_button(ui, Icon::X)).clicked())
	})
	.inner
}

/// A conditional recode's rows: the first condition that holds gives the value.
fn conditional_rows(ui: &mut egui::Ui, k: usize, r: &mut model::Recode) -> bool {
	let mut changed = false;
	let mut drop_row = None;
	egui::Grid::new(("cond-rows", k)).num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
		ui.label(egui::RichText::new(tr("When (the first that holds)")).weak());
		ui.label(egui::RichText::new(tr("Value")).weak());
		ui.end_row();
		for (j, (c, _, v)) in r.rows.iter_mut().enumerate() {
			changed |= ui
				.add(egui::TextEdit::singleline(c)
					.hint_text(tr("e.g. AGE < 5 AND ILL = (+)"))
					.desired_width(220.0))
				.lost_focus();
			let (edited, drop) = value_and_drop(ui, v, 120.0);
			changed |= edited;
			if drop {
				drop_row = Some(j);
			}
			ui.end_row();
		}
	});
	if let Some(j) = drop_row {
		r.rows.remove(j);
		changed = true;
	}
	ui.horizontal(|ui| {
		if ui.small_button(tr("+ Condition")).clicked() {
			r.rows.push(Default::default());
		}
		ui.label(tr("Otherwise"));
		changed |= ui
			.add(egui::TextEdit::singleline(&mut r.otherwise)
				.hint_text(tr("(left empty)"))
				.desired_width(140.0))
			.lost_focus();
	});
	changed
}

/// A range recode's rows, the "Fill ranges" helper and the value for anything else.
fn range_rows(
	ui: &mut egui::Ui,
	k: usize,
	r: &mut model::Recode,
	fill: &mut std::collections::HashMap<usize, (String, String, String)>,
	status: &mut String,
) -> bool {
	let mut changed = false;
	let mut drop_row = None;
	egui::Grid::new(("recode-rows", k))
		.num_columns(3)
		.spacing([8.0, 4.0])
		.min_col_width(80.0)
		.show(ui, |ui| {
			ui.label(egui::RichText::new(tr("From")).weak());
			ui.label(egui::RichText::new(tr("To (not included)")).weak());
			ui.label(egui::RichText::new(tr("New value")).weak());
			ui.end_row();
			for (j, (f, t, v)) in r.rows.iter_mut().enumerate() {
				changed |= ui
					.add(egui::TextEdit::singleline(f).desired_width(80.0))
					.lost_focus();
				changed |= ui
					.add(egui::TextEdit::singleline(t).desired_width(90.0))
					.lost_focus();
				let (edited, drop) = value_and_drop(ui, v, 90.0);
				changed |= edited;
				if drop {
					drop_row = Some(j);
				}
				ui.end_row();
			}
		});
	if let Some(j) = drop_row {
		r.rows.remove(j);
		changed = true;
	}
	if ui.small_button(tr("+ Row")).clicked() {
		r.rows.push(Default::default());
	}
	ui.horizontal(|ui| {
		let (a, b, c) =
			fill.entry(k).or_insert_with(|| ("0".into(), "65".into(), "5".into()));
		ui.label(tr("Fill ranges from"));
		ui.add(egui::TextEdit::singleline(a).desired_width(44.0));
		ui.label(tr("to"));
		ui.add(egui::TextEdit::singleline(b).desired_width(44.0));
		ui.label(tr("by"));
		ui.add(egui::TextEdit::singleline(c).desired_width(36.0));
		if ui.small_button(tr("Fill"))
			.on_hover_text(tr("Rows 0-4, 5-9, … and one for the rest (65+)"))
			.clicked()
		{
			match (
				a.trim().parse::<f64>(),
				b.trim().parse::<f64>(),
				c.trim().parse::<f64>(),
			) {
				(Ok(x), Ok(y), Ok(z)) => match r.fill_ranges(x, y, z) {
					Ok(()) => changed = true,
					Err(e) => *status = e,
				},
				_ => *status = "Fill ranges needs three numbers.".into(),
			}
		}
	});
	ui.horizontal(|ui| {
		ui.label(tr("Any other value becomes"));
		changed |= ui
			.add(egui::TextEdit::singleline(&mut r.otherwise)
				.hint_text(tr("(left empty)"))
				.desired_width(140.0))
			.lost_focus();
	});
	changed
}

#[cfg(test)]
mod tests {
	#[test]
	fn epi_curve_card_is_a_daily_chart_of_the_date() {
		let mut c = Card::new(Kind::Chart);
		epi_curve_card(&mut c, Some("Onset".into()));
		assert_eq!((c.chart.as_str(), c.interval.as_str(), c.a.as_str()), ("Epi Curve", "1 day", "Onset"));
		let mut c = Card::new(Kind::Chart);
		epi_curve_card(&mut c, None);
		assert!(c.a.is_empty());
	}

	use super::*;

	#[test]
	fn canvas_menu_offers_every_gadget_once() {
		let mut listed: Vec<Kind> =
			GADGETS.iter().flat_map(|(_, k)| k.iter().copied()).collect();
		assert_eq!(listed.len(), Kind::ALL.len());
		listed.dedup();
		for k in Kind::ALL {
			assert!(listed.contains(&k), "{k:?} missing");
		}
	}

	#[test]
	fn opening_an_old_map_requires_a_fresh_choice_for_tiles() {
		let dir = tempfile::tempdir().unwrap();
		let file = dir.path().join("old.pgm");
		std::fs::write(&file, "READ {cases.csv}\nMAP POINTS LAT LON BACKGROUND=STREETS\n")
			.unwrap();
		std::fs::write(dir.path().join("cases.csv"), "LAT,LON\n16,97\n").unwrap();
		let mut app = App::new(Some(file.display().to_string()), None);
		assert!(!app.dash.cards[0].background);
		app.refresh();
		assert!(app.results.as_ref().unwrap().cards[0].error.is_none());
		assert!(!app.dash.to_program().contains("BACKGROUND=STREETS"));
	}

	#[test]
	fn opening_a_map7_switches_save_to_a_neighbouring_pgm() {
		let dir = tempfile::tempdir().unwrap();
		let file = dir.path().join("outbreak.map7");
		std::fs::write(
			&file,
			r#"<Layers baseMapType="blank"><dataLayer layerType="EpiDashboard.Mapping.ClusterLayerProperties"><latitude>LAT</latitude><longitude>LON</longitude><dashboardHelper /></dataLayer></Layers>"#,
		)
		.unwrap();
		let app = App::new(Some(file.display().to_string()), None);
		assert_eq!(app.file, file.with_extension("pgm").display().to_string());
		assert_eq!(app.dash.cards.len(), 1);
		assert!(app.dash.cards[0].cluster);
		assert!(!app.dash.cards[0].background);
	}

	#[test]
	fn web_page_has_every_card() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../crates/epi-analysis/tests");
		let mut chart = Card::new(Kind::Chart);
		chart.a = "VILLAGE".into();
		chart.place = Some(Place { col: 7, row: 0, w: 5, h: 6 });
		let d = Dashboard {
			source: "cases.csv".into(),
			cards: vec![Card { a: "ILL".into(), ..Card::new(Kind::Frequency) }, chart],
			..Default::default()
		};
		let r = d.run(&dir).unwrap();
		let html = page_html(&d, &r);
		assert!(html.starts_with("<!doctype html>")
			&& html.contains("<h2>Frequency of ILL</h2>")
			&& html.contains("<figure><svg"));
		assert!(html.contains("grid-template-columns: repeat(12, 1fr)"));
		assert!(html.contains("grid-column: 8 / span 5"));
		assert!(html.contains("@media print, (max-width: 899px)"));
		assert!(html.contains("4 of 4 records"));
		assert!(html.contains("class=\"chart\""));
		assert!(html.contains("section.chart { break-inside:avoid"));
	}

	#[test]
	fn web_line_list_limits_records_and_escapes_cells() {
		let dir = tempfile::tempdir_in(std::env::temp_dir()).unwrap();
		let csv = (1..=360).fold(String::from("Label,Number\n"), |mut csv, i| {
			use std::fmt::Write as _;
			writeln!(csv, "\"A  <&>\nB\",{i}").unwrap();
			csv
		});
		std::fs::write(dir.path().join("list.csv"), csv).unwrap();
		let d = Dashboard {
			source: "list.csv".into(),
			cards: vec![Card { a: "*".into(), ..Card::new(Kind::List) }],
			..Default::default()
		};
		let r = d.run(dir.path()).unwrap();
		assert!(r.cards[0].text.contains("360"));
		let html = page_html(&d, &r);
		assert_eq!(html.matches("<td>A  &lt;&amp;&gt;\nB</td>").count(), 50);
		assert!(html.contains("<td>50</td>") && !html.contains("<td>51</td>"));
		assert!(html.contains("…and 310 more"));
	}

	#[test]
	fn web_frequency_uses_the_cards_exact_limits_above_the_classic_cutoff() {
		let dir = tempfile::tempdir_in(std::env::temp_dir()).unwrap();
		let csv = format!("Sex\nF\n{}", "M\n".repeat(299));
		std::fs::write(dir.path().join("cases.csv"), csv).unwrap();
		let d = Dashboard {
			source: "cases.csv".into(),
			cards: vec![Card { a: "Sex".into(), ..Card::new(Kind::Frequency) }],
			..Default::default()
		};
		let r = d.run(dir.path()).unwrap();
		let table = &r.cards[0].frequencies[0];
		assert_eq!(table.rows[0][4..], ["Exact 95% lower", "Exact 95% upper"]);
		assert_eq!(table.rows[1][0], "F");
		assert_eq!(table.rows[1][4..], ["0.01%", "1.84%"]);

		let html = page_html(&d, &r);
		assert!(html.contains("<th>Exact 95% lower</th><th>Exact 95% upper</th>"));
		assert!(html.contains("<td>0.01%</td><td>1.84%</td></tr>"));
		assert!(!html.contains("Wilson"));
	}

	#[test]
	fn toolbar_controls_and_count_fit_at_narrow_and_medium_widths() {
		fn has_text(shape: &egui::Shape, clip: egui::Rect, label: &str) -> bool {
			match shape {
				egui::Shape::Text(text) => {
					text.galley.text() == label
						&& clip.contains_rect(text.visual_bounding_rect())
				}
				egui::Shape::Vec(shapes) => {
					shapes.iter().any(|shape| has_text(shape, clip, label))
				}
				_ => false,
			}
		}

		let mut app = App::new(None, None);
		app.parts = vec!["FoodHistory".into()];
		app.dash.form = app.parts[0].clone();
		app.results = Some(Results { total: 360, shown: 360, ..Default::default() });
		for width in [420.0, 760.0] {
			let ctx = egui::Context::default();
			let frame = || egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(width, 600.0),
				)),
				..Default::default()
			};
			let mut draw = |ui: &mut egui::Ui| app.top(ui);
			ctx.run_ui(frame(), &mut draw).textures_delta.clear();
			let mut out = ctx.run_ui(frame(), &mut draw);
			out.textures_delta.clear();
			for label in
				["Tools", "Help", "Display", "Filters", "Refresh", "360 records"]
			{
				assert!(
					out.shapes.iter().any(|s| has_text(
						&s.shape,
						s.clip_rect,
						label
					)),
					"{label} is clipped at {width} points"
				);
			}
		}
	}

	#[test]
	fn cards_draw_without_crashing() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../crates/epi-analysis/tests");
		let mut app = App::new(None, None);
		app.file = dir.join("dash.pgm").display().to_string();
		app.dash.source = "cases.csv".into();
		for k in Kind::ALL {
			app.dash.cards.push(Card {
				a: "AGE".into(),
				b: "ILL".into(),
				..Card::new(k)
			});
		}
		app.editing = Some(1);
		app.refresh();
		assert!(app.error.is_none()
			&& app.results.as_ref().unwrap().cards.len() == Kind::ALL.len());
		let ctx = egui::Context::default();
		for w in [700.0, 1300.0, 2000.0] {
			let input = egui::RawInput {
				screen_rect: Some(egui::Rect::from_min_size(
					egui::Pos2::ZERO,
					egui::vec2(w, 900.0),
				)),
				..Default::default()
			};
			let mut out = ctx.run_ui(input, |ui| {
				egui::CentralPanel::default().show(ui, |ui| app.cards(ui));
			});
			out.textures_delta.clear();
		}
	}
}
