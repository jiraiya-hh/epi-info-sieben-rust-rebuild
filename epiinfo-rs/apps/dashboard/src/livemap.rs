//! The big map: one map card filling the window, to move, zoom and point at.
//! Create Maps opens it; every map card has a button for it.

use super::*;
use epi_graph::{Chart, Look, MapTile};
use epi_map::tiles::Loader;
use std::sync::mpsc;

/// Cases closer than this on the screen share one circle.
const CLUSTER_PIXELS: f64 = 24.0;

/// Everything the picture on the screen depends on.
#[derive(Clone, Copy, PartialEq)]
struct Key {
	run: u64,
	look: Option<Look>,
	size: (f64, f64),
	scale: f32,
	dark: bool,
	tiles: u32,
}

pub(super) struct LiveMap {
	/// The map card shown.
	pub card: usize,
	/// The settings are open beside the map.
	pub settings: bool,
	/// Only the map and its buttons, on the whole screen.
	pub full: bool,
	/// Go to where most cases are, once the map is there.
	to_cases: bool,
	/// The last scrolling was two fingers on a touchpad, not a wheel.
	fingers: bool,
	/// How many cases the part shown leaves out.
	outside: usize,
	/// Latitude and longitude were already looked for in this data.
	pub offered: bool,
	/// The part shown; `None`: the whole map.
	look: Option<Look>,
	/// The card's map, with the run it is from.
	chart: Option<(u64, Chart)>,
	shown: Option<(Key, egui::TextureHandle)>,
	drawing: Option<(Key, mpsc::Receiver<Result<egui::ColorImage, String>>)>,
	streets: Loader,
	/// Counts the street maps received, so a new one is drawn.
	tiles: u32,
	/// Why there is no street map, or the picture could not be drawn.
	problem: String,
	/// When the map was last moved: streets are fetched once it rests.
	moved: Instant,
}

impl LiveMap {
	pub fn new(card: usize, settings: bool) -> Self {
		Self {
			card,
			settings,
			full: false,
			to_cases: true,
			fingers: false,
			outside: 0,
			offered: false,
			look: None,
			chart: None,
			shown: None,
			drawing: None,
			streets: Loader::default(),
			tiles: 0,
			problem: String::new(),
			moved: Instant::now(),
		}
	}

	/// Show the whole map again.
	pub fn whole(&mut self) {
		self.look = None;
		self.to_cases = false;
	}

	/// Zoom by `factor` (over 1: closer), keeping the place at `at` where it is.
	/// `at` counts pixels right of and below the middle of the map.
	fn zoom(&mut self, whole: Look, factor: f64, at: (f64, f64)) {
		let old = self.look.unwrap_or(whole);
		let per_pixel = (old.per_pixel / factor)
			.clamp(whole.per_pixel / 50_000.0, whole.per_pixel * 4.0);
		let step = old.per_pixel - per_pixel;
		let centre = (old.centre.0 + at.0 * step, old.centre.1 - at.1 * step);
		self.look = Some(Look { centre, per_pixel });
		self.moved = Instant::now();
	}

	/// Move the map by so many pixels.
	fn drag(&mut self, whole: Look, by: egui::Vec2) {
		let old = self.look.unwrap_or(whole);
		let centre = (
			old.centre.0 - f64::from(by.x) * old.per_pixel,
			old.centre.1 + f64::from(by.y) * old.per_pixel,
		);
		self.look = Some(Look { centre, ..old });
		self.moved = Instant::now();
	}

	/// Take the card's map after each run. Its streets, if any, are left to
	/// `street_map`, which follows the part shown.
	fn take_chart(&mut self, run: u64, chart: &Chart) {
		if self.chart.as_ref().is_some_and(|(r, _)| *r == run) {
			return;
		}
		let mut chart = chart.clone();
		if let (epi_graph::Kind::Map(new), Some((_, old))) =
			(&mut chart.kind, &mut self.chart)
		{
			if let epi_graph::Kind::Map(old) = &mut old.kind {
				new.background = std::mem::take(&mut old.background);
				new.credit = std::mem::take(&mut old.credit);
			}
		}
		self.chart = Some((run, chart));
	}

	/// The streets under the part shown, fetched when the map rests.
	fn street_map(&mut self, ctx: &egui::Context, on: bool, look: Look, size: (f64, f64)) {
		let Some((_, chart)) = &mut self.chart else { return };
		let Some([left, top, right, bottom]) = epi_graph::map_frame(chart, size) else {
			return;
		};
		let epi_graph::Kind::Map(plot) = &mut chart.kind else { return };
		if !on || !plot.geo {
			if !plot.background.is_empty() {
				plot.background.clear();
				self.tiles += 1;
			}
			if !self.streets.unused() {
				self.streets = Loader::default();
				self.problem.clear();
			}
			return;
		}
		let rested = Duration::from_millis(300);
		if self.moved.elapsed() >= rested {
			let (w, h) = (right - left, bottom - top);
			let (dx, dy) = (w / 2.0 * look.per_pixel, h / 2.0 * look.per_pixel);
			let (x, y) = look.centre;
			self.streets.ask([x - dx, y - dy, x + dx, y + dy], w);
		} else {
			ctx.request_repaint_after(rested);
		}
		if self.streets.waiting() {
			ctx.request_repaint_after(Duration::from_millis(100));
		}
		match self.streets.receive() {
			Some(Ok(tiles)) => {
				plot.background = tiles
					.into_iter()
					.map(|t| MapTile {
						x0: t.x0,
						y0: t.y0,
						x1: t.x1,
						y1: t.y1,
						png: t.png,
					})
					.collect();
				plot.credit = epi_map::tiles::ATTRIBUTION.into();
				self.tiles += 1;
				self.problem.clear();
			}
			Some(Err(e)) => self.problem = format!("No street map: {e}"),
			None => {}
		}
	}

	/// Count the cases beyond the edges, before `group` leaves them out.
	fn count_outside(&mut self, look: Look, size: egui::Vec2) {
		let Some((_, Chart { kind: epi_graph::Kind::Map(plot), .. })) = &self.chart else {
			return;
		};
		let all = if plot.singles.is_empty() { &plot.points } else { &plot.singles };
		let half = size * 0.5;
		let (dx, dy) =
			(f64::from(half.x) * look.per_pixel, f64::from(half.y) * look.per_pixel);
		let seen = |q: &epi_graph::MapPoint| {
			(q.x - look.centre.0).abs() <= dx && (q.y - look.centre.1).abs() <= dy
		};
		self.outside = all.iter().filter(|q| !seen(q)).map(|q| q.count.max(1)).sum();
	}

	/// Group the cases in view into circles for this zoom.
	fn group(&mut self, look: Look, size: (f64, f64)) {
		let Some((_, Chart { kind: epi_graph::Kind::Map(plot), .. })) = &mut self.chart
		else {
			return;
		};
		if plot.singles.is_empty() {
			return;
		}
		let reach = |pixels: f64| (pixels / 2.0 + CLUSTER_PIXELS) * look.per_pixel;
		let (dx, dy) = (reach(size.0), reach(size.1));
		let seen = plot.singles.iter().filter(|q| {
			(q.x - look.centre.0).abs() <= dx && (q.y - look.centre.1).abs() <= dy
		});
		plot.points = epi_analysis::map::clusters_within(
			seen.cloned().collect(),
			CLUSTER_PIXELS * look.per_pixel,
		);
	}

	/// Have the picture drawn when it is out of date. That runs beside the
	/// window, one picture at a time, so a large map never holds up the mouse.
	fn draw(&mut self, ctx: &egui::Context, key: Key) {
		if let Some((drawn, rx)) = &self.drawing {
			match rx.try_recv() {
				Ok(Ok(image)) => {
					let texture = ctx.load_texture(
						"big-map",
						image,
						Default::default(),
					);
					self.shown = Some((*drawn, texture));
				}
				Ok(Err(e)) => self.problem = e,
				Err(mpsc::TryRecvError::Empty) => return,
				Err(mpsc::TryRecvError::Disconnected) => {
					self.problem = "The map could not be drawn.".into();
				}
			}
			self.drawing = None;
		}
		let current = self.shown.as_ref().is_some_and(|(k, _)| *k == key);
		let Some((_, chart)) = self.chart.as_ref().filter(|_| !current) else { return };
		let theme = if key.dark { epi_graph::Theme::Dark } else { epi_graph::Theme::Light };
		let svg = epi_graph::svg_look(chart, theme, key.size.0, key.size.1, key.look);
		let (tx, rx) = mpsc::channel();
		let window = ctx.clone();
		std::thread::spawn(move || {
			// fails only when the map was closed meanwhile: nobody is waiting
			tx.send(epi_ui::picture::pixels(&svg, key.scale)).ok();
			window.request_repaint();
		});
		self.drawing = Some((key, rx));
	}

	/// Put the last picture on the screen. Until the next one is ready its
	/// map part is moved and stretched to where it belongs now.
	fn paint(&self, ui: &egui::Ui, rect: egui::Rect, frame: Option<egui::Rect>, key: Key) {
		let Some((drawn, texture)) = &self.shown else { return };
		let all = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
		let painter = ui.painter_at(rect);
		painter.image(texture.id(), rect, all, egui::Color32::WHITE);
		let (Some(frame), Some(old), Some(new)) = (frame, drawn.look, key.look) else {
			return;
		};
		if old == new || drawn.size != key.size {
			return;
		}
		let factor = (old.per_pixel / new.per_pixel) as f32;
		let shift = egui::vec2(
			((old.centre.0 - new.centre.0) / new.per_pixel) as f32,
			((new.centre.1 - old.centre.1) / new.per_pixel) as f32,
		);
		let part = |p: egui::Pos2| ((p - rect.min) / rect.size()).to_pos2();
		let uv = egui::Rect::from_min_max(part(frame.min), part(frame.max));
		let moved =
			egui::Rect::from_center_size(frame.center() + shift, frame.size() * factor);
		let painter = ui.painter_at(frame);
		painter.rect_filled(frame, 0.0, ui.visuals().extreme_bg_color);
		painter.image(texture.id(), moved, uv, egui::Color32::WHITE);
	}

	/// The map in the space given: drag to move, wheel to zoom, point to read.
	/// With `hold` the first view stays while the records change, so a map
	/// played through time does not jump.
	fn show(&mut self, ui: &mut egui::Ui, size: egui::Vec2, streets: bool, hold: bool) {
		let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
		let size = (f64::from(rect.width()), f64::from(rect.height()));
		let Some((run, chart)) = &self.chart else { return };
		let run = *run;
		let whole = epi_graph::whole_map(chart, size);
		let frame = epi_graph::map_frame(chart, size).map(|f| {
			let [l, t, r, b] = f.map(|v| v as f32);
			egui::Rect::from_min_max(egui::pos2(l, t), egui::pos2(r, b))
				.translate(rect.min.to_vec2())
		});
		if let (Some(whole), Some(frame)) = (whole, frame) {
			if std::mem::take(&mut self.to_cases) {
				self.look = self
					.chart
					.as_ref()
					.and_then(|c| epi_graph::most_cases(&c.1, size));
				self.moved = Instant::now();
			}
			if hold && self.look.is_none() {
				self.look = Some(whole);
			}
			self.moves(ui, &response, whole, frame);
			let look = self.look.unwrap_or(whole);
			self.street_map(ui.ctx(), streets, look, size);
			self.count_outside(look, frame.size());
			self.group(look, size);
		}
		let key = Key {
			run,
			look: self.look.or(whole),
			size,
			scale: ui.ctx().pixels_per_point(),
			dark: ui.visuals().dark_mode,
			tiles: self.tiles,
		};
		self.draw(ui.ctx(), key);
		self.paint(ui, rect, frame, key);
		let Some(p) = response.hover_pos().filter(|_| !response.dragged()) else { return };
		let p = (f64::from(p.x - rect.left()), f64::from(p.y - rect.top()));
		let text = self
			.chart
			.as_ref()
			.and_then(|(_, chart)| epi_graph::at_point(chart, size, p, key.look));
		if let Some(text) = text {
			response.on_hover_text_at_pointer(text);
		}
	}

	/// Follow the mouse: drag, wheel or pinch, double-click. Two fingers on a
	/// touchpad move the map, as the arrow keys do.
	fn moves(
		&mut self,
		ui: &egui::Ui,
		response: &egui::Response,
		whole: Look,
		frame: egui::Rect,
	) {
		if response.dragged() {
			self.drag(whole, response.drag_delta());
		}
		self.keys(ui, whole);
		let Some(pointer) = response.hover_pos() else { return };
		let from_middle = pointer - frame.center();
		let at = (f64::from(from_middle.x), f64::from(from_middle.y));
		let (slide, pinch, fingers) = ui.input(|i| {
			let last = i.events.iter().rev().find_map(by_fingers);
			(i.smooth_scroll_delta(), i.zoom_delta(), last)
		});
		self.fingers = fingers.unwrap_or(self.fingers);
		let (by, wheel) = if self.fingers {
			(slide, 0.0)
		} else {
			(egui::vec2(slide.x, 0.0), slide.y)
		};
		if by != egui::Vec2::ZERO {
			self.drag(whole, by);
		}
		let mut factor = (f64::from(wheel) / 200.0).exp() * f64::from(pinch);
		if response.double_clicked() {
			factor *= 2.0;
		}
		if factor != 1.0 {
			self.zoom(whole, factor, at);
		}
	}

	/// The arrow keys move the map, + and − zoom, unless a box has the keyboard.
	fn keys(&mut self, ui: &egui::Ui, whole: Look) {
		/// How far one press goes, in points.
		const STEP: f32 = 80.0;
		if ui.memory(|m| m.focused()).is_some() || egui::Popup::is_any_open(ui.ctx()) {
			return;
		}
		use egui::Key;
		for (key, x, y) in [
			(Key::ArrowLeft, STEP, 0.0),
			(Key::ArrowRight, -STEP, 0.0),
			(Key::ArrowUp, 0.0, STEP),
			(Key::ArrowDown, 0.0, -STEP),
		] {
			let n = ui
				.input_mut(|i| i.count_and_consume_key(egui::Modifiers::NONE, key));
			if n > 0 {
				self.drag(whole, egui::vec2(x, y) * n as f32);
			}
		}
		for (key, factor) in [(Key::Plus, 1.5), (Key::Equals, 1.5), (Key::Minus, 1.0 / 1.5)]
		{
			if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key)) {
				self.zoom(whole, factor, (0.0, 0.0));
			}
		}
	}

	/// Whether a picture is still being made.
	#[cfg(test)]
	pub fn is_drawing(&self) -> bool {
		self.drawing.is_some()
	}

	/// The part shown as a PNG file, in light colours for paper.
	pub fn save_picture(&self, file: &std::path::Path) -> Result<(), String> {
		let (Some((_, chart)), Some((key, _))) = (&self.chart, &self.shown) else {
			return Err("there is no map yet".into());
		};
		let light = epi_graph::Theme::Light;
		let svg = epi_graph::svg_look(chart, light, key.size.0, key.size.1, key.look);
		let png = epi_ui::picture::png(&svg, 2.0)?;
		std::fs::write(file, png).map_err(|e| e.to_string())
	}
}

/// Whether a scroll came from two fingers on a touchpad. Linux does not say so,
/// but a wheel counts in lines there, and a touchpad in points.
fn by_fingers(event: &egui::Event) -> Option<bool> {
	let egui::Event::MouseWheel { unit, source, .. } = event else { return None };
	let points = *unit == egui::MouseWheelUnit::Point;
	Some(points && *source != egui::MouseWheelSource::Wheel)
}

/// The variables that hold latitude and longitude, by their usual names.
pub(super) fn coordinates(vars: &[String]) -> Option<(String, String)> {
	let find = |long: &str, short: &[&str]| {
		vars.iter()
			.find(|v| short.iter().any(|s| v.eq_ignore_ascii_case(s)))
			.or_else(|| vars.iter().find(|v| v.to_lowercase().contains(long)))
			.cloned()
	};
	find("latitude", &["latitude", "lat"])
		.zip(find("longitude", &["longitude", "lon", "long", "lng"]))
		.or_else(|| coordinate_pair(vars))
}

/// Two names that differ only in the word: `GPS Lat` and `GPS Long`.
fn coordinate_pair(vars: &[String]) -> Option<(String, String)> {
	let words = |name: &str| -> Vec<String> {
		name.to_lowercase()
			.split(|c: char| !c.is_alphanumeric())
			.map(String::from)
			.collect()
	};
	vars.iter().find_map(|lat| {
		let lat_words = words(lat);
		let at = lat_words.iter().position(|w| w == "lat")?;
		let lon = vars.iter().find(|v| {
			let mut other = words(v);
			other.get(at).is_some_and(|w| ["lon", "long", "lng"].contains(&w.as_str()))
				&& {
					other[at] = "lat".into();
					other == lat_words
				}
		})?;
		Some((lat.clone(), lon.clone()))
	})
}

impl App {
	/// Show a map card as the big map.
	pub(super) fn open_live(&mut self, i: usize) {
		self.editing = None;
		// its own street map would be fetched for nothing
		self.dirty |= self.dash.cards[i].background;
		self.live = Some(LiveMap::new(i, false));
	}

	/// Back to the page of cards.
	fn close_live(&mut self) {
		if let Some(card) = self.live.take().and_then(|l| self.dash.cards.get(l.card)) {
			self.dirty |= card.background;
		}
	}

	/// A saved map opens as the big map: that is all there is on the page.
	pub(super) fn live_if_only_map(&mut self) {
		self.live = match self.dash.cards.as_slice() {
			[card] if card.kind == Kind::Map => Some(LiveMap::new(0, false)),
			_ => None,
		};
	}

	/// For a map not yet set up: put latitude and longitude in their boxes when
	/// the data has them, over the built-in countries. The person sees this in
	/// the settings and can change it.
	fn offer_coordinates(&mut self) {
		let (Some(live), Some(results)) = (&mut self.live, &self.results) else { return };
		if live.offered || self.dirty || results.vars.is_empty() {
			return;
		}
		live.offered = true;
		let i = live.card;
		let Some(card) = self.dash.cards.get(i) else { return };
		let empty = Card { place: card.place, ..Card::new(Kind::Map) };
		let Some((lat, lon)) = coordinates(&results.vars).filter(|_| *card == empty) else {
			return;
		};
		let saved = !self.unsaved();
		let card = &mut self.dash.cards[i];
		card.chart = "Points".into();
		card.cluster = true;
		card.file = epi_map::COUNTRIES.into();
		(card.a, card.b) = (lat, lon);
		if saved {
			self.saved_dash.clone_from(&self.dash);
		}
		self.dirty = true;
	}

	/// The map's settings beside it.
	pub(super) fn live_settings(&mut self, ui: &mut egui::Ui) {
		self.offer_coordinates();
		let Some(i) = self.live.as_ref().filter(|l| l.settings).map(|l| l.card) else {
			return;
		};
		if self.dash.source.trim().is_empty() || i >= self.dash.cards.len() {
			return;
		}
		let place = |c: &Card| {
			let [a, b, file, chart, lat, lon] =
				[&c.a, &c.b, &c.file, &c.chart, &c.lat, &c.lon].map(String::clone);
			(a, b, file, chart, lat, lon)
		};
		let before = place(&self.dash.cards[i]);
		let mut action = None;
		egui::Panel::left("map-settings").resizable(true).default_size(500.0).show(
			ui,
			|ui| {
				egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
					epi_ui::section(ui, tr("Map settings"));
					action = self.card_settings(ui, i);
				});
			},
		);
		if place(&self.dash.cards[i]) != before {
			if let Some(live) = &mut self.live {
				live.to_cases = true;
			}
		}
		if let Some((i, what)) = action {
			self.card_action(ui, i, what);
		}
	}

	/// The big map with its buttons, and the time slider when it has one.
	pub(super) fn live_map(&mut self, ui: &mut egui::Ui) {
		if self.dash.source.trim().is_empty() {
			self.empty_page(ui);
			return;
		}
		let Some(mut live) = self.live.take() else { return };
		let i = live.card;
		if self.live_tools(ui, &mut live) {
			self.live = Some(live);
			self.close_live();
			return;
		}
		if let Some(e) = &self.error {
			ui.label(egui::RichText::new(e).color(ui.visuals().error_fg_color));
		}
		let out = self.results.as_ref().and_then(|r| r.cards.get(i));
		if let Some(e) = out.and_then(|o| o.error.as_ref()) {
			ui.label(egui::RichText::new(e).color(ui.visuals().warn_fg_color));
		}
		let Some(card) = self.dash.cards.get(i) else { return };
		let timed = card.chart == "Points" && !card.time_field.trim().is_empty();
		let below = if timed { 40.0 } else { 0.0 };
		let streets = card.background;
		if let Some(chart) = out.and_then(|o| o.graphs.first()) {
			live.take_chart(self.run_id, chart);
			let mut size = ui.available_size();
			size.y = (size.y - below).max(120.0);
			live.show(ui, size, streets, timed);
		}
		self.live = Some(live);
		self.time_controls(ui, i);
	}

	/// The buttons above the big map. True: go back to the cards.
	fn live_tools(&mut self, ui: &mut egui::Ui, live: &mut LiveMap) -> bool {
		let mut back = false;
		ui.horizontal_wrapped(|ui| {
			let icon = icons::image(ui, Icon::ArrowLeft, icons::Size::Small);
			if !live.full {
				back = ui.button((icon, tr("All cards"))).clicked();
				ui.separator();
			}
			if ui.selectable_label(live.settings, tr("Map settings")).clicked() {
				live.settings = !live.settings;
			}
			ui.separator();
			self.view_buttons(ui, live);
			full_button(ui, live);
			ui.separator();
			let ready = live.shown.is_some();
			if ui.add_enabled(ready, egui::Button::new(tr("Save picture…")))
				.on_hover_text(tr("The map as you see it now, for a report"))
				.clicked()
			{
				let ctx = ui.ctx().clone();
				self.files.show(
					&ctx,
					"picture",
					"Save the map as a picture",
					epi_ui::files::start_dir(&self.file),
					epi_ui::files::PICTURE,
					Some(&epi_ui::files::dated("map", "png")),
				);
			}
			if live.outside > 0 {
				let text = tr("{n} cases outside this view");
				let text = text.replace("{n}", &live.outside.to_string());
				ui.label(egui::RichText::new(text).weak());
			}
			if !live.problem.is_empty() {
				ui.label(egui::RichText::new(&live.problem)
					.color(ui.visuals().warn_fg_color));
			}
		});
		back
	}

	/// Zoom, the whole map, and streets under it.
	fn view_buttons(&mut self, ui: &mut egui::Ui, live: &mut LiveMap) {
		let whole = live.chart.as_ref().zip(live.shown.as_ref());
		let whole = whole.and_then(|((_, c), (key, _))| epi_graph::whole_map(c, key.size));
		for (label, factor, hint) in [
			("−", 0.5, tr("See more (or turn the wheel)")),
			("+", 2.0, tr("Closer (or turn the wheel)")),
		] {
			let button = ui.add_enabled(whole.is_some(), egui::Button::new(label));
			if let Some(whole) = whole.filter(|_| button.on_hover_text(hint).clicked())
			{
				live.zoom(whole, factor, (0.0, 0.0));
			}
		}
		if ui.button(tr("Whole map")).clicked() {
			live.whole();
		}
		let cases = live.chart.as_ref().is_some_and(|(_, c)| {
			matches!(&c.kind, epi_graph::Kind::Map(m) if m.geo && !(m.singles.is_empty() && m.points.is_empty()))
		});
		if cases && ui
			.button(tr("Most cases"))
			.on_hover_text(tr("Go to where most of the cases are"))
			.clicked()
		{
			live.to_cases = true;
		}
		if let Some(card) = self.dash.cards.get_mut(live.card) {
			ui.checkbox(&mut card.background, tr("Street map")).on_hover_text(tr(
				"Streets from OpenStreetMap. Needs the internet the first time; kept for 30 days. The map site sees which area you look at.",
			));
		}
	}

	/// Write the picture where the person chose, and say how it went.
	pub(super) fn save_picture(&mut self, file: &std::path::Path) {
		let file = file.with_extension("png");
		let Some(live) = &self.live else { return };
		self.status = match live.save_picture(&file) {
			Ok(()) => {
				self.status_file = Some((file.clone(), StatusFile::Saved));
				format!("Saved the picture {}", file.display())
			}
			Err(e) => format!("Could not save {}: {e}", file.display()),
		};
	}
}

/// The map on the whole screen, and back: the button, F11, and Esc.
fn full_button(ui: &mut egui::Ui, live: &mut LiveMap) {
	let (label, hint) = if live.full {
		("Leave full screen", "Back to the window (Esc or F11)")
	} else {
		("Full screen", "Only the map and its buttons, on the whole screen (F11)")
	};
	let clicked = ui.button(tr(label)).on_hover_text(tr(hint)).clicked();
	let typing = ui.memory(|m| m.focused()).is_some() || egui::Popup::is_any_open(ui.ctx());
	let keys = ui.input_mut(|i| {
		i.consume_key(egui::Modifiers::NONE, egui::Key::F11)
			|| (live.full && !typing && i.key_pressed(egui::Key::Escape))
	});
	if clicked || keys {
		live.full = !live.full;
		ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(live.full));
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	const WHOLE: Look = Look { centre: (0.0, 0.0), per_pixel: 100.0 };

	#[test]
	fn zooming_keeps_the_place_under_the_pointer() {
		let mut live = LiveMap::new(0, false);
		// 30 px right and 20 px below the middle: 3000 east, 2000 south
		live.zoom(WHOLE, 4.0, (30.0, 20.0));
		let look = live.look.unwrap();
		assert_eq!(look.per_pixel, 25.0);
		assert_eq!(look.centre.0 + 30.0 * look.per_pixel, 3000.0);
		assert_eq!(look.centre.1 - 20.0 * look.per_pixel, -2000.0);
		live.drag(WHOLE, egui::vec2(10.0, 0.0));
		assert_eq!(live.look.unwrap().centre.0, look.centre.0 - 250.0);
		live.whole();
		assert!(live.look.is_none());
	}

	#[test]
	fn fingers_and_arrow_keys_move_the_map_and_a_wheel_zooms() {
		let ctx = egui::Context::default();
		let room = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0));
		let wheel = |unit| egui::Event::MouseWheel {
			unit,
			delta: egui::vec2(30.0, 50.0),
			phase: egui::TouchPhase::Move,
			modifiers: egui::Modifiers::NONE,
			source: egui::MouseWheelSource::Unknown,
		};
		let arrow = egui::Event::Key {
			key: egui::Key::ArrowRight,
			physical_key: None,
			pressed: true,
			repeat: false,
			modifiers: egui::Modifiers::NONE,
		};
		let after = |event: egui::Event| {
			let mut live = LiveMap::new(0, false);
			for n in 0..40 {
				let mut events = vec![egui::Event::PointerMoved(room.center())];
				events.extend((n == 2).then(|| event.clone()));
				let input = egui::RawInput {
					screen_rect: Some(room),
					events,
					..Default::default()
				};
				ctx.run_ui(input, |ui| {
					let sense = egui::Sense::click_and_drag();
					let (_, response) =
						ui.allocate_exact_size(room.size(), sense);
					live.moves(ui, &response, WHOLE, room);
				})
				.textures_delta
				.clear();
			}
			live.look.unwrap()
		};
		let slid = after(wheel(egui::MouseWheelUnit::Point));
		assert_eq!(slid.per_pixel, WHOLE.per_pixel);
		assert!(slid.centre.0 < -2000.0 && slid.centre.1 > 4000.0, "{slid:?}");
		assert!(after(wheel(egui::MouseWheelUnit::Line)).per_pixel < WHOLE.per_pixel);
		let pressed = after(arrow);
		assert_eq!(pressed, Look { centre: (8000.0, 0.0), ..WHOLE });
	}

	#[test]
	fn latitude_and_longitude_are_known_by_their_usual_names() {
		let vars = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
		let found = |v: &[&str]| coordinates(&vars(v));
		assert_eq!(found(&["ID", "LAT", "Long"]), Some(("LAT".into(), "Long".into())));
		assert_eq!(
			found(&["GPSLatitude", "GPSLongitude"]),
			Some(("GPSLatitude".into(), "GPSLongitude".into()))
		);
		assert_eq!(
			found(&["How long ill", "GPS Lat", "gps_long"]),
			Some(("GPS Lat".into(), "gps_long".into()))
		);
		// "Plate" and "LengthOfStay" are not coordinates
		assert_eq!(found(&["Plate", "LengthOfStay", "Latency"]), None);
		assert_eq!(found(&["GPS Lat", "How long ill"]), None);
	}
}
