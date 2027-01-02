//! Dashboard: one data source, a filter, and cards (frequency, table,
//! means, chart, line list), each an Analysis command. Refresh re-reads
//! the data, so a dashboard follows data entry as it happens.
//!
//!   epi-info epi-dashboard [dashboard.pgm] [--theme light|dark] [--screenshot out.png]

mod cards;
mod edit;
mod livemap;
mod recodes;
mod report;
mod saving;

use cards::*;
use edit::*;
use livemap::LiveMap;
use recodes::*;
use report::*;
use saving::*;

mod cvs7;
mod map7;
mod model;
mod surveillance;

use eframe::egui;
use epi_ui::icons::{self, Icon};
use epi_ui::lang::tr;
use model::{Card, Dashboard, Kind, Place, Results, AGGS, CHARTS, MAPS};
use std::path::PathBuf;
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
	/// The dashboard as last opened or saved.
	saved_dash: Dashboard,
	/// `file` is one the person opened or chose, so Save may write to it.
	named: bool,
	/// Waiting for an answer to "Save changes to the dashboard?".
	leaving: Option<Leaving>,
	/// What to do once the file chosen in the Save window is written.
	after_save: Option<Leaving>,
	/// The question is answered: let the window close.
	may_close: bool,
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
	heading: epi_ui::heading::HeadingRow,
	/// Card being edited.
	editing: Option<usize>,
	/// The map filling the window, instead of the page of cards.
	live: Option<LiveMap>,
	auto: bool,
	time_index: std::collections::HashMap<usize, usize>,
	playing: Option<usize>,
	last_time_step: Instant,
	/// The recoded-variables panel is open; Fill ranges boxes per recode.
	recoding: bool,
	filtering: bool,
	/// The notes on how the file was read are shown.
	notes_open: bool,
	fill: std::collections::HashMap<usize, (String, String, String)>,
	last_run: Instant,
	/// Bumped on every run so graph images are redrawn.
	run_id: u64,
	/// Set while a dashboard file is opened; prepended to the next status.
	opened: Option<String>,
	/// Hold the loading frame for a screenshot.
	loading_example: bool,
	dirty: bool,
	shot: Option<epi_ui::shot::Shot>,
	/// The system's Open / Save window.
	files: epi_ui::files::FileWindow,
	/// Map files' attribute names (or why they could not be read), by path.
	map_attrs: std::collections::HashMap<String, Result<Vec<String>, String>>,
}

/// What Open dashboard… offers: our own, and Epi Info 7's dashboards and maps.
const DASHBOARDS: (&str, &[&str]) =
	("Dashboard (.pgm, Epi Info 7 .cvs7, .map7)", &["pgm", "cvs7", "map7"]);

impl App {
	/// Start with the file given: a saved dashboard is opened, anything else is
	/// taken as the data.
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
			saved_dash: Dashboard::default(),
			named: false,
			leaving: None,
			after_save: None,
			may_close: false,
			read_cache: None,
			file: file.clone().unwrap_or_else(|| DEFAULT_FILE.into()),
			results: None,
			error: None,
			status_file: None,
			status:
				"Press Open… to choose the data (CSV, Excel, Epi Info project); then add cards."
					.into(),
			parts: Vec::new(),
			heading: Default::default(),
			editing: None,
			live: None,
			auto: false,
			time_index: Default::default(),
			playing: None,
			last_time_step: Instant::now(),
			recoding: false,
			filtering: false,
			notes_open: false,
			fill: Default::default(),
			last_run: Instant::now(),
			run_id: 0,
			opened: None,
			loading_example: false,
			dirty: false,
			files: Default::default(),
			map_attrs: Default::default(),
			recent: if cfg!(test) { Vec::new() } else { epi_ui::recent::list() },
			shot: shot.map(epi_ui::shot::Shot::new),
		};
		if file.is_some() {
			app.open_file();
		}
		if let Some(d) = data {
			app.dash.source = d;
			app.open_data();
		}
		app.saved_dash.clone_from(&app.dash);
		app
	}

	fn choose(&mut self, ctx: &egui::Context, what: &'static str) {
		use epi_ui::files::{start_dir, DATA, PROGRAM};
		self.after_save = None;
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

	/// Use the file chosen in the file window. The tag says what it was for: the
	/// data, a dashboard to open, a map file of a card or variable, or where to
	/// save.
	fn take_picked(&mut self, ctx: &egui::Context) {
		let Some((tag, f)) = self.files.take() else { return };
		match tag.as_str() {
			"data" => {
				self.dash.source = f.display().to_string();
				self.dash.heading = None; // it was the other one's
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
			"picture" => self.save_picture(&f),
			_ => self.save_to(ctx, &f),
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
		// the big map fetches streets itself, for the part shown
		if let Some(card) = self.live.as_ref().and_then(|l| d.cards.get_mut(l.card)) {
			card.background = false;
		}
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

	/// The slider and play button under a map of points that has a time variable.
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
			if self.live.is_some() {
				ui.spacing_mut().slider_width =
					(ui.available_width() - 200.0).max(100.0);
			}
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
		if let Some(live) = &mut self.live {
			live.offered = false;
			live.whole();
		}
		self.status =
			format!("Reading {}…", epi_ui::files::file_name(&self.dash.source, "data"));
		self.dirty = true;
	}

	/// Which row holds the headings, for CSV and Excel.
	fn heading_row(&mut self, ui: &mut egui::Ui) {
		let file = self.data_path().display().to_string();
		if self.heading.bar(ui, (&file, &self.dash.form), &mut self.dash.heading) {
			self.time_index.clear();
			self.playing = None;
			self.dirty = true;
		}
	}

	/// Open a saved dashboard, or an Epi Info 7 canvas or map. Those two are only
	/// read: Save writes a new file beside them.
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
				self.live_if_only_map();
				self.open_data();
				self.named = !ei7;
				self.saved_dash.clone_from(&self.dash);
			}
			Err(e) => {
				let program = e == model::NOT_A_DASHBOARD;
				self.status_file =
					program.then(|| (p.clone(), StatusFile::Program));
				self.status = format!("Could not open {}: {e}", p.display());
			}
		}
	}

	fn save_page(&mut self) {
		let p = epi_data::resolve(
			&std::env::current_dir().unwrap_or_default(),
			self.file.trim(),
		);
		let stem = p.file_stem().unwrap_or_default().to_string_lossy();
		let p = p.with_file_name(epi_ui::files::dated(&stem, "html"));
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
			let name = if self.live.is_some() { "Maps" } else { "Dashboard" };
			epi_ui::app_bar_with_tools(ui, name, |_| {}, |_| {});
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

	/// The first row of the toolbar: the data file, its form or sheet, the filter,
	/// Refresh and the number of records. A server adds how the connection is
	/// protected.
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
			if r.changed() {
				self.dash.heading = None; // it was the other one's
			}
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
					self.dash.heading = None; // it was the other one's
					self.time_index.clear();
					self.playing = None;
					self.dirty = true;
				}
			}
			self.heading_row(ui);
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
				// one note is a line; more wait behind their number
				let n = r.date_notes.len();
				if n > 1 {
					let notes = tr("{n} notes").replace("{n}", &n.to_string());
					ui.toggle_value(&mut self.notes_open, notes).on_hover_text(
						tr("How dates and letters in this file were read"),
					);
				}
			}
		});
		let notes = self.results.as_ref().filter(|_| self.error.is_none());
		if let Some(r) = notes.filter(|r| self.notes_open || r.date_notes.len() == 1) {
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

	/// The second row of the toolbar: add a card, define variables, open and save.
	fn card_tools(&mut self, ui: &mut egui::Ui) {
		// wraps on a narrow window rather than running off the edge
		ui.horizontal_wrapped(|ui| {
			// one menu instead of a row of eight buttons; right-click adds too
			if self.live.is_none() {
			ui.menu_button((icons::image(ui, Icon::Plus, icons::Size::Small), tr("Add card")), |ui| {
				self.add_card_menu(ui);
			})
			.response
			.on_hover_text(tr("Add a card (or right-click the page)"));
			}
			let n = self.dash.recodes.len();
			let label = if n == 0 { "Defined variables".to_string() } else { format!("Defined variables ({n})") };
			if ui.selectable_label(self.recoding, label).on_hover_text(tr("New variables made from others, such as age groups (Epi Info's Defined Variables)")).clicked() {
				self.recoding = !self.recoding;
			}
			ui.separator();
			let hint = if self.named {
				format!("Save to {} (it also runs in Analysis)", self.file)
			} else {
				tr("Choose where to save it (it also runs in Analysis)").to_string()
			};
			if ui.button(tr("Save")).on_hover_text(hint).clicked() {
				let ctx = ui.ctx().clone();
				self.save(&ctx);
			}
			ui.menu_button(tr("More"), |ui| {
				if ui.button(tr("Open dashboard…")).on_hover_text(tr("Open a saved dashboard (.pgm), or an Epi Info 7 one (.cvs7, .map7)")).clicked() {
					let ctx = ui.ctx().clone();
					self.leave(&ctx, Leaving::Open);
					ui.close();
				}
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
	) -> (Option<CardAction>, Option<egui::Response>) {
		use epi_ui::fonts::SPACE;

		let frame = egui::Frame::group(ui.style()).corner_radius(8.0).inner_margin(SPACE);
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
				.show(ui, |ui| self.card_body(ui, i))
				.inner;
			(action.or(body), title)
		})
		.inner
	}

	/// A card's settings while it is edited, and its result. Returns what was asked
	/// of the card.
	fn card_body(&mut self, ui: &mut egui::Ui, i: usize) -> Option<CardAction> {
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
		let action = (self.editing == Some(i)).then(|| self.card_settings(ui, i)).flatten();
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
					epi_ui::map::chart_hover(response, chart);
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
			"big-map" => self.open_live(i),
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
		if !matches!(what, "edit" | "map-file" | "facility-file" | "big-map") {
			self.time_index.clear();
			self.playing = None;
			self.dirty = true;
		}
	}

	fn add_card(&mut self, kind: Kind) {
		self.live = None;
		self.dash.cards.push(Card::new(kind));
		self.editing = self.dash.place_cards();
		self.time_index.clear();
		self.playing = None;
		self.dirty = true;
	}

	/// The toolbar's Add card menu: every card type, one click, with the
	/// epi curve (a Chart setting) listed on its own so it can be found.
	fn add_card_menu(&mut self, ui: &mut egui::Ui) {
		if ui.button(tr("Epi curve")).on_hover_text(tr("Cases by date of onset")).clicked()
		{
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
					self.dash.heading = None; // it was the other one's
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
				let title = if self.live.is_some() {
					tr("Put your cases on a map")
				} else {
					tr("No cards yet")
				};
				ui.label(egui::RichText::new(title).heading());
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

	/// The page of cards on its grid, where they can be dragged and resized. On a
	/// narrow window they stand in one column and stay in place.
	fn cards(&mut self, ui: &mut egui::Ui) {
		if let Some(e) = &self.error {
			ui.label(egui::RichText::new(e).color(ui.visuals().error_fg_color));
		}
		if self.dash.cards.is_empty() {
			self.empty_page(ui);
			return;
		}
		self.dash.place_cards();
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
			let (clicked, title) = self.card(&mut child, i, movable);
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
		if let Some(shot) = &mut self.shot {
			shot.step(ctx, 12, true);
		}
	}
}

/// A card’s title bar with its move area and action buttons.
#[derive(Clone, Copy, PartialEq, Debug)]
enum StatusFile {
	Saved,
	Program,
}

impl eframe::App for App {
	fn persist_egui_memory(&self) -> bool {
		self.shot.is_none()
	}

	#[cfg(target_os = "macos")]
	fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
		epi_ui::lifecycle::close_shortcuts(ctx);
	}

	/// One frame of the window: the toolbar, the side panels and the cards. The
	/// cards are run again after the frame when something changed.
	fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
		epi_ui::options::windows(ui.ctx(), true);
		epi_ui::report::bar(ui, "dashboard");
		self.files.set_parent(frame);
		let ctx = ui.ctx().clone();
		self.screenshot_step(&ctx);
		self.closing(&ctx);
		self.take_picked(&ctx);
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
		let full = self.live.as_ref().is_some_and(|live| live.full);
		if !full {
			self.top(ui);
		}
		egui::Panel::bottom("status").show_collapsible(ui, &mut !full, |ui| {
			ui.horizontal_wrapped(|ui| {
				ui.label(egui::RichText::new(&self.status).small());
				if let Some(note) =
					status_file_button(ui, self.status_file.as_ref())
				{
					self.status = note;
				}
			});
		});
		if self.recoding && !full {
			egui::Panel::left("defined-variables")
				.resizable(true)
				.default_size(400.0)
				.show(ui, |ui| {
					egui::ScrollArea::both().show(ui, |ui| self.recodes(ui));
				});
		}
		if self.filtering && !full {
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
		self.live_settings(ui);
		egui::CentralPanel::default().show(ui, |ui| {
			// a map already drawn stays on the screen while it is run again
			if self.live.is_some() && (self.results.is_some() || !self.dirty) {
				self.live_map(ui);
			} else if self.dirty && !self.dash.source.trim().is_empty() {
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

/// What Dashboard was started with.
#[derive(Default)]
struct Args {
	file: Option<String>,
	form: Option<String>,
	theme: Option<egui::ThemePreference>,
	/// Save a picture of the window here, then stop.
	screenshot: Option<PathBuf>,
	/// The start window's Create maps: open with a map card ready.
	map: bool,
	/// From Enter's toolbar: a line list of the records.
	list: bool,
	/// From Enter's toolbar: the form's GPS fields, for a map of the records.
	points: Option<(String, String)>,
	/// Open the Recode panel (for screenshots).
	recoding: bool,
	/// Hold the loading spinner (for screenshots).
	loading_example: bool,
}

impl Args {
	/// Read the command line; anything that is not an option is the file.
	fn read(mut args: impl Iterator<Item = String>) -> Self {
		let mut o = Self::default();
		while let Some(a) = args.next() {
			match a.as_str() {
				"--map" => o.map = true,
				"--recoding" => o.recoding = true,
				"--loading-example" => o.loading_example = true,
				"--form" => o.form = args.next(),
				"--list" => o.list = true,
				"--points" => {
					o.points = args.next().and_then(|p| {
						let (lat, lon) = p.split_once(',')?;
						Some((
							lat.trim().to_string(),
							lon.trim().to_string(),
						))
					})
				}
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

	/// The window as these options ask for it. Cards made here are not the
	/// person's work, so closing does not ask about them.
	fn app(self) -> App {
		let mut app = App::new(self.file, self.screenshot);
		app.recoding = self.recoding;
		app.loading_example = self.loading_example;
		if let Some(f) =
			self.form.filter(|f| app.parts.iter().any(|p| p.eq_ignore_ascii_case(f)))
		{
			app.dash.form = f;
			app.refresh();
		}
		if self.list {
			app.dash.cards.push(Card { a: "*".into(), ..Card::new(Kind::List) });
			app.dirty = true;
		}
		if self.map {
			add_first_map(&mut app, self.points);
		}
		app.saved_dash.clone_from(&app.dash);
		app
	}
}

/// The big map: of the records when their GPS fields are known, else with its
/// settings open.
fn add_first_map(app: &mut App, points: Option<(String, String)>) {
	let Some((lat, lon)) = points else {
		app.dash.cards.push(Card::new(Kind::Map));
		app.live = Some(LiveMap::new(app.dash.cards.len() - 1, true));
		if app.dash.source.is_empty() {
			app.status.clear(); // it speaks of cards
		}
		return;
	};
	app.dash.cards.push(Card {
		a: lat,
		b: lon,
		chart: "Points".into(),
		background: false,
		cluster: true,
		file: epi_map::COUNTRIES.into(),
		..Card::new(Kind::Map)
	});
	app.live = Some(LiveMap::new(app.dash.cards.len() - 1, false));
	app.dirty = true;
}

pub fn run(args: impl Iterator<Item = String>) -> eframe::Result {
	let portable = epi_ui::portable::setup();
	epi_ui::crash::install("dashboard");
	let args = Args::read(args);
	let tool = if args.map { epi_ui::dock::Tool::Maps } else { epi_ui::dock::Tool::Dashboard };
	let options = eframe::NativeOptions {
		viewport: epi_ui::dock::viewport(tool)
			.with_title(tool.title())
			.with_inner_size([1280.0, 800.0])
			.with_min_inner_size([700.0, 500.0]),
		persist_window: args.screenshot.is_none(),
		persistence_path: epi_ui::portable::settings(&portable, "dashboard"),
		..epi_ui::lifecycle::native_options()
	};
	eframe::run_native(
		"EpiInfoDashboard",
		options,
		Box::new(move |cc| {
			epi_ui::fonts::install(&cc.egui_ctx);
			epi_ui::lifecycle::started(&cc.egui_ctx);
			epi_ui::lifecycle::keep_on_screen(&cc.egui_ctx);
			epi_ui::pinch::listen(cc);
			egui_extras::install_image_loaders(&cc.egui_ctx);
			if let Some(t) = args.theme {
				cc.egui_ctx.set_theme(t);
			}
			Ok(Box::new(args.app()))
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

#[cfg(test)]
mod tests;
