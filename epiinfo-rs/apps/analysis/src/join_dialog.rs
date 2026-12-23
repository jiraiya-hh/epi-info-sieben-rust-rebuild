use std::path::Path;

use eframe::egui;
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
	other_fields: Vec<Variable>,
	keys: Vec<(String, String)>,
	mode: Mode,
	unique: bool,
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
			other_fields: Vec::new(),
			keys: vec![(String::new(), String::new())],
			mode: if merge { Mode::Both } else { Mode::All },
			unique: false,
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
		match epi_data::open(&path, what) {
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
		if self.unique {
			command += " UNIQUE";
		}
		Ok(command)
	}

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
			ui.checkbox(&mut self.unique, tr("Stop if a lookup key repeats"));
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

	#[test]
	fn dialogs_write_keys_and_mode() {
		for (merge, mode, unique, expected) in [
			(
				true,
				Mode::Append,
				false,
				"MERGE {lookup.xlsx}:Cases PatientID::[Case ID] APPEND",
			),
			(
				false,
				Mode::Matching,
				true,
				"RELATE {lookup.xlsx}:Cases PatientID::[Case ID] MATCHING UNIQUE",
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
				unique,
				..JoinDialog::new(merge)
			};
			assert_eq!(d.command().unwrap(), expected);
			assert!(epi_analysis::program::parse(expected).is_ok());
		}
	}
}
