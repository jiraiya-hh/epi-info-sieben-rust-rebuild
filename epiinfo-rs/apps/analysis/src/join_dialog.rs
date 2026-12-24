use std::path::Path;

use eframe::egui;
use epi_analysis::combine::Repeats;
use epi_ui::lang::tr;

use super::dialogs::{combo, q, variable_combo, Variable, Vars};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
	Both,
	Append,
	Update,
	All,
	Matching,
}

#[derive(Debug, Clone)]
pub struct JoinDialog {
	merge: bool,
	pub path: String,
	pub browse: bool,
	parts: Vec<String>,
	part: String,
	heading: epi_ui::heading::HeadingRow,
	/// The heading row `other_fields` were read with.
	read_from: Option<usize>,
	other_fields: Vec<Variable>,
	keys: Vec<(String, String)>,
	mode: Mode,
	repeats: Repeats,
	/// The new Yes/No variable: was the key found?
	found: String,
	note: String,
}

impl JoinDialog {
	pub fn new(merge: bool) -> Self {
		Self {
			merge,
			path: String::new(),
			browse: false,
			parts: Vec::new(),
			part: String::new(),
			heading: Default::default(),
			read_from: None,
			other_fields: Vec::new(),
			keys: vec![(String::new(), String::new())],
			mode: if merge { Mode::Both } else { Mode::All },
			repeats: Repeats::Once,
			found: String::new(),
			note: String::new(),
		}
	}

	pub fn title(&self) -> &'static str {
		if self.merge {
			"MERGE: add or update records"
		} else {
			"RELATE: look up records"
		}
	}

	pub fn look(&mut self, base: &Path) {
		let path = epi_data::resolve(base, &self.path);
		match epi_data::parts(&path) {
			Ok(parts) => {
				if !parts.contains(&self.part) {
					self.part = parts.first().cloned().unwrap_or_default();
				}
				self.parts = parts;
				self.fields(base);
			}
			Err(error) => {
				self.parts.clear();
				self.part.clear();
				self.other_fields.clear();
				self.note = error.to_string();
			}
		}
	}

	fn fields(&mut self, base: &Path) {
		let path = epi_data::resolve(base, &self.path);
		let what = (!self.part.is_empty()).then_some(self.part.as_str());
		self.read_from = self.heading.chosen();
		let data = match self.read_from {
			Some(row) => epi_data::heading::open_from(&path, what, row),
			None => epi_data::open(&path, what),
		};
		match data {
			Ok(data) => {
				self.note.clear();
				self.other_fields =
					data.columns.iter().map(super::variable_of).collect();
				for (_, other) in &mut self.keys {
					if !self.other_fields.iter().any(|v| v.name == *other) {
						other.clear();
					}
				}
			}
			Err(error) => {
				self.other_fields.clear();
				self.note = error.to_string();
			}
		}
	}

	/// The RELATE or MERGE line for what was chosen, or what is still missing.
	pub fn command(&self) -> Result<String, String> {
		if self.path.is_empty() || self.path.contains(['{', '}', '\r', '\n']) {
			return Err(tr("Choose the other file").into());
		}
		let mut command = format!(
			"{} {{{}}}",
			if self.merge { "MERGE" } else { "RELATE" },
			self.path
		);
		if !self.part.is_empty() {
			command += &format!(":{}", q(&self.part));
		}
		command += &self.heading.option()?;
		for (i, (current, other)) in self.keys.iter().enumerate() {
			if current.is_empty() || !self.other_fields.iter().any(|v| v.name == *other)
			{
				return Err(tr("Choose a key from each file").into());
			}
			let separator = if i == 0 { " " } else { " AND " };
			command += &format!("{separator}{}::{}", q(current), q(other));
		}
		command += match self.mode {
			Mode::Both | Mode::All => "",
			Mode::Append => " APPEND",
			Mode::Update => " UPDATE",
			Mode::Matching => " MATCHING",
		};
		if self.merge {
			return Ok(command);
		}
		command += match self.repeats {
			Repeats::Once => " ONCE",
			Repeats::Stop => " UNIQUE",
			Repeats::Repeat => "",
		};
		if !self.found.trim().is_empty() {
			command += &format!(" FOUND={}", q(self.found.trim()));
		}
		Ok(command)
	}

	/// The dialog: the other file and its sheet, the pairs of keys, which records
	/// to keep, and an optional variable that tells which were found.
	pub fn ui(&mut self, ui: &mut egui::Ui, base: &Path, vars: &Vars) {
		ui.horizontal(|ui| {
			ui.label(tr("Other file"));
			if ui.button(tr("Choose…")).clicked() {
				self.browse = true;
			}
			ui.label(&self.path);
		});
		if !self.parts.is_empty() {
			let old = self.part.clone();
			ui.horizontal(|ui| {
				ui.label(tr("Form, table or sheet"));
				combo(ui, "join-part", &mut self.part, &self.parts, false);
			});
			if old != self.part {
				self.fields(base);
			}
		}
		if !self.path.is_empty() {
			let file = epi_data::resolve(base, &self.path).display().to_string();
			egui::Grid::new("join-heading").show(ui, |ui| {
				self.heading.rows(ui, &file, &self.part);
			});
			// read again once the row is settled, not at each step of a drag
			let settled = !ui.input(|i| i.pointer.any_down());
			if settled && self.heading.chosen() != self.read_from {
				self.fields(base);
			}
		}
		if !self.note.is_empty() {
			ui.label(&self.note);
		}
		self.key_rows(ui, vars);
		if self.merge {
			ui.radio_value(
				&mut self.mode,
				Mode::Both,
				tr("Update matches and add new records"),
			);
			ui.radio_value(&mut self.mode, Mode::Append, tr("Append new records"));
			ui.radio_value(&mut self.mode, Mode::Update, tr("Update matching records"));
		} else {
			ui.radio_value(&mut self.mode, Mode::All, tr("Keep all current records"));
			ui.radio_value(&mut self.mode, Mode::Matching, tr("Keep matching records"));
			ui.add_space(6.0);
			ui.label(tr("If the other file has a key more than once"));
			for (repeats, label) in [
				(Repeats::Once, "Link each record once; leave out what differs"),
				(Repeats::Repeat, "Repeat the record for each row"),
				(Repeats::Stop, "Stop and show the key"),
			] {
				ui.radio_value(&mut self.repeats, repeats, tr(label));
			}
			ui.add_space(6.0);
			ui.label(tr("Mark who was found in a new Yes/No variable"));
			ui.add(egui::TextEdit::singleline(&mut self.found)
				.hint_text(tr("optional, e.g. Covered"))
				.desired_width(260.0));
		}
	}

	fn key_rows(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let current_fields: Vec<_> = vars.list.iter().collect();
		let other_fields: Vec<_> = self.other_fields.iter().collect();
		egui::Grid::new("join-keys").show(ui, |ui| {
			ui.label(tr("Key in current data"));
			ui.label(tr("Key in other file"));
			ui.end_row();
			let mut remove = None;
			let multiple = self.keys.len() > 1;
			for (i, (current, other)) in self.keys.iter_mut().enumerate() {
				variable_combo(
					ui,
					&format!("join-left-{i}"),
					current,
					&current_fields,
					false,
				);
				variable_combo(
					ui,
					&format!("join-right-{i}"),
					other,
					&other_fields,
					false,
				);
				if multiple && ui.button(tr("Remove")).clicked() {
					remove = Some(i);
				}
				ui.end_row();
			}
			if let Some(i) = remove {
				self.keys.remove(i);
			}
		});
		if ui.button(tr("Add another key")).clicked() {
			self.keys.push((String::new(), String::new()));
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A title above the lookup table: its names come from the row chosen.
	#[test]
	fn the_heading_row_gives_the_other_fields() {
		let dir = tempfile::tempdir().unwrap();
		std::fs::write(dir.path().join("v.csv"), "Villages,\nCode,Covered\n1,Yes\n")
			.unwrap();
		let mut d = JoinDialog { path: "v.csv".into(), ..JoinDialog::new(false) };
		d.heading.set(Some(epi_data::heading::Top {
			rows: Vec::new(),
			first: 1,
			likely: 2,
		}));
		d.look(dir.path());
		d.keys = vec![("Village".into(), "Code".into())];
		let command = d.command().unwrap();
		assert_eq!(command, "RELATE {v.csv} HEADER=2 Village::Code ONCE");
		epi_analysis::program::parse(&command).unwrap();
	}

	#[test]
	fn dialogs_write_keys_and_mode() {
		for (merge, mode, repeats, found, expected) in [
			(
				true,
				Mode::Append,
				Repeats::Once,
				"",
				"MERGE {lookup.xlsx}:Cases PatientID::[Case ID] APPEND",
			),
			(
				false,
				Mode::Matching,
				Repeats::Stop,
				"",
				"RELATE {lookup.xlsx}:Cases PatientID::[Case ID] MATCHING UNIQUE",
			),
			(
				false,
				Mode::All,
				Repeats::Once,
				"Covered",
				"RELATE {lookup.xlsx}:Cases PatientID::[Case ID] ONCE FOUND=Covered",
			),
		] {
			let d = JoinDialog {
				path: "lookup.xlsx".into(),
				part: "Cases".into(),
				other_fields: vec![Variable {
					name: "Case ID".into(),
					kind: "text",
					prompt: None,
				}],
				keys: vec![("PatientID".into(), "Case ID".into())],
				mode,
				repeats,
				found: found.into(),
				..JoinDialog::new(merge)
			};
			assert_eq!(d.command().unwrap(), expected);
			assert!(epi_analysis::program::parse(expected).is_ok());
		}
	}
}
