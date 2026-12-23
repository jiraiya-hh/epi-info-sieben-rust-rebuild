//! Dialogs for maps, nearest facilities and clusters.

use super::*;

/// MAP over areas: records counted by district, ward…
#[derive(Debug, Clone, Default)]
pub struct MapAreas {
	pub(super) area: String,
	pub(super) file: String,
	pub(super) key: String,
	pub(super) browse: bool,
}

impl CommandForm for MapAreas {
	fn title(&self) -> &'static str {
		"Map (Areas)"
	}

	fn command(&self, _known: &[String]) -> Result<String, String> {
		let Self { area, file, key, .. } = self;
		let area = need(area, "Choose the area variable (district, ward…)")?;
		let file = need(file, "Choose the boundary file")?;
		let key = need(key, "Type the area name field in the boundary file")?;
		Ok(format!("MAP COUNT({a}) {a} :: {{{file}}} : {}", q(&key), a = q(&area)))
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { area, file, key, browse } = self;
		ui.label(tr("Area"));
		variable_combo(ui, "map-area", area, &vars.names(any), false);
		ui.end_row();
		file_row(ui, file, browse, "Boundary file");
		ui.label(tr("Name field in the file"));
		ui.add(egui::TextEdit::singleline(key).hint_text("Name"));
		ui.end_row();
		hint(ui, "Shades each area by its number of records. The name field holds the same area names as your data.");
	}

	fn take_browse(&mut self) -> Option<Browse> {
		std::mem::take(&mut self.browse)
			.then_some(("Choose the boundary file", epi_ui::files::MAPS))
	}

	fn set_file(&mut self, path: String) {
		self.file = path;
	}
}

/// MAP of points: one per record.
#[derive(Debug, Clone, Default)]
pub struct MapPoints {
	pub(super) lat: String,
	pub(super) lon: String,
	pub(super) group: String,
}

impl CommandForm for MapPoints {
	fn title(&self) -> &'static str {
		"Map (Points)"
	}

	fn command(&self, _known: &[String]) -> Result<String, String> {
		let Self { lat, lon, group } = self;
		let lat = need(lat, "Choose the latitude")?;
		let lon = need(lon, "Choose the longitude")?;
		let mut c = format!("MAP POINTS {} {}", q(&lat), q(&lon));
		if !group.trim().is_empty() {
			c.push_str(&format!(" * {}", q(group.trim())));
		}
		Ok(c)
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { lat, lon, group } = self;
		ui.label(tr("Latitude"));
		variable_combo(ui, "pts-lat", lat, &vars.names(numeric_like), false);
		ui.end_row();
		ui.label(tr("Longitude"));
		variable_combo(ui, "pts-lon", lon, &vars.names(numeric_like), false);
		ui.end_row();
		ui.label(tr("Colour by"));
		variable_combo(ui, "pts-group", group, &vars.names(any), true);
		ui.end_row();
	}
}

/// NEAREST: the closest facility and how far it is.
#[derive(Debug, Clone, Default)]
pub struct Nearest {
	pub(super) lat: String,
	pub(super) lon: String,
	pub(super) file: String,
	pub(super) distance: String,
	pub(super) place: String,
	pub(super) field: String,
	pub(super) browse: bool,
}

impl CommandForm for Nearest {
	fn title(&self) -> &'static str {
		"Nearest"
	}

	fn command(&self, known: &[String]) -> Result<String, String> {
		let Self { lat, lon, file, distance, place, field, .. } = self;
		let lat = need(lat, "Choose the latitude")?;
		let lon = need(lon, "Choose the longitude")?;
		let file = need(file, "Choose the facilities file")?;
		let distance = need(distance, "Type a name for the distance variable")?;
		exists(known, &distance)?;
		let mut c = format!("NEAREST {}", q(&distance));
		if !place.trim().is_empty() {
			exists(known, place.trim())?;
			c.push_str(&format!(" {}", q(place.trim())));
		}
		c.push_str(&format!(" = {} {} :: {{{file}}}", q(&lat), q(&lon)));
		if !field.trim().is_empty() {
			c.push_str(&format!(" FACILITYNAME=\"{}\"", field.trim()));
		}
		Ok(c)
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { lat, lon, file, distance, place, field, browse } = self;
		ui.label(tr("Latitude"));
		variable_combo(ui, "near-lat", lat, &vars.names(numeric_like), false);
		ui.end_row();
		ui.label(tr("Longitude"));
		variable_combo(ui, "near-lon", lon, &vars.names(numeric_like), false);
		ui.end_row();
		file_row(ui, file, browse, "Facilities file");
		ui.label(tr("Facility name column"));
		ui.add(egui::TextEdit::singleline(field).hint_text("name"));
		ui.end_row();
		ui.label(tr("New: distance (km)"));
		ui.text_edit_singleline(distance);
		ui.end_row();
		ui.label(tr("New: nearest facility"));
		ui.add(egui::TextEdit::singleline(place).hint_text(tr("(optional)")));
		ui.end_row();
	}

	fn take_browse(&mut self) -> Option<Browse> {
		std::mem::take(&mut self.browse)
			.then_some(("Choose the facilities file", epi_ui::files::DATA))
	}

	fn set_file(&mut self, path: String) {
		self.file = path;
	}
}

/// CLUSTERS: cases near each other in place and time.
#[derive(Debug, Clone, Default)]
pub struct Clusters {
	pub(super) lat: String,
	pub(super) lon: String,
	pub(super) date: String,
	pub(super) result: String,
	pub(super) km: String,
	pub(super) days: String,
	pub(super) least: String,
}

impl CommandForm for Clusters {
	fn title(&self) -> &'static str {
		"Space-time clusters"
	}

	fn command(&self, known: &[String]) -> Result<String, String> {
		let Self { lat, lon, date, result, km, days, least } = self;
		let lat = need(lat, "Choose the latitude")?;
		let lon = need(lon, "Choose the longitude")?;
		let date = need(date, "Choose the date (onset)")?;
		let result = need(result, "Type a name for the new variable")?;
		exists(known, &result)?;
		let num = |s: &str, what: &str| {
			s.trim().parse::<f64>()
				.ok()
				.filter(|n| *n > 0.0)
				.map(|_| s.trim().to_string())
				.ok_or_else(|| tr(what).to_string())
		};
		let km = num(km, "Distance in km must be a number above 0")?;
		let days = num(days, "Days must be a number above 0")?;
		let mut c = format!(
			"CLUSTERS {} = {} {} {} KM={km} DAYS={days}",
			q(&result),
			q(&lat),
			q(&lon),
			q(&date)
		);
		if !least.trim().is_empty() {
			c.push_str(&format!(
				" MINCASES={}",
				num(least, "Smallest cluster must be a number above 0")?
			));
		}
		Ok(c)
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { lat, lon, date, result, km, days, least } = self;
		ui.label(tr("Latitude"));
		variable_combo(ui, "cl-lat", lat, &vars.names(numeric_like), false);
		ui.end_row();
		ui.label(tr("Longitude"));
		variable_combo(ui, "cl-lon", lon, &vars.names(numeric_like), false);
		ui.end_row();
		ui.label(tr("Date"));
		variable_combo(ui, "cl-date", date, &vars.names(any), false);
		ui.end_row();
		ui.label(tr("Linked within"));
		ui.horizontal(|ui| {
			ui.add(egui::TextEdit::singleline(km).desired_width(50.0));
			ui.label(tr("km and"));
			ui.add(egui::TextEdit::singleline(days).desired_width(50.0));
			ui.label(tr("days"));
		});
		ui.end_row();
		ui.label(tr("Smallest cluster"));
		ui.add(egui::TextEdit::singleline(least)
			.hint_text(tr("cases (optional)"))
			.desired_width(150.0));
		ui.end_row();
		ui.label(tr("New variable"));
		ui.text_edit_singleline(result);
		ui.end_row();
	}
}

/// Latitude/longitude pickers: numbers (and text that may hold numbers).
fn numeric_like(k: &str) -> bool {
	matches!(k, "number" | "text")
}

/// A file path with Choose… (the app opens its file window).
fn file_row(ui: &mut egui::Ui, file: &mut String, browse: &mut bool, label: &str) {
	ui.label(tr(label));
	ui.horizontal(|ui| {
		if ui.button(tr("Choose…")).clicked() {
			*browse = true;
		}
		ui.add(egui::TextEdit::singleline(file).desired_width(260.0));
	});
	ui.end_row();
}
