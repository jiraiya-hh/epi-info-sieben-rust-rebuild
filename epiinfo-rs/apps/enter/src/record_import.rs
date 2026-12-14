//! Import records from one Epi Info 7 form into the open form.

use eframe::egui;
use epi_data::project::{FormMerge, ImportRules, Project};
use epi_data::DataError;
use std::path::{Path, PathBuf};

pub struct RecordImport {
	source: Project,
	_scratch: tempfile::TempDir,
	path: PathBuf,
	forms: Vec<String>,
	selected: usize,
	target: String,
	rules: ImportRules,
	pub preview: Option<FormMerge>,
	error: Option<String>,
}

pub enum Action {
	KeepOpen,
	Cancel,
	Apply,
}

impl RecordImport {
	pub fn open(path: &Path, target: &str) -> Result<Self, DataError> {
		let scratch =
			tempfile::tempdir().map_err(|err| DataError::Format(err.to_string()))?;
		let source = Project::import_mdb(path, &scratch.path().join("source.db"))?;
		let forms = source.form_names()?;
		if forms.is_empty() {
			return Err(DataError::Format("The source project has no forms.".into()));
		}
		let selected =
			forms.iter().position(|f| f.eq_ignore_ascii_case(target)).unwrap_or(0);
		Ok(Self {
			source,
			_scratch: scratch,
			path: path.to_owned(),
			forms,
			selected,
			target: target.into(),
			rules: ImportRules { update_matches: true, append_new: true },
			preview: None,
			error: None,
		})
	}

	pub fn preview(&mut self, dest: &Project) {
		self.preview = None;
		self.error = None;
		match dest.preview_import(
			&self.target,
			&self.source,
			&self.forms[self.selected],
			self.rules,
		) {
			Ok(report) => self.preview = Some(report),
			Err(err) => {
				self.error = Some(format!("Could not preview the import: {err}"))
			}
		}
	}

	pub fn apply(&mut self, dest: &Project, backup: &Path) -> Result<FormMerge, DataError> {
		let preview = self
			.preview
			.take()
			.ok_or_else(|| DataError::Format("Preview the import first.".into()))?;
		dest.apply_import(
			&self.source,
			&self.forms[self.selected],
			self.rules,
			&preview,
			backup,
		)
	}

	pub fn ui(&mut self, ctx: &egui::Context, dest: &Project) -> Action {
		let mut action = Action::KeepOpen;
		let modal = egui::Modal::new(egui::Id::unique("record-import")).show(ctx, |ui| {
			ui.set_width(440.0);
			ui.heading("Import records from Epi Info 7");
			let file = self.path.file_name().unwrap_or(self.path.as_os_str());
			ui.label(format!("From {}", file.to_string_lossy())).on_hover_text(self.path.display().to_string());
			ui.label(format!("Into {}", self.target));
			let previous = (self.selected, self.rules);
			egui::ComboBox::from_id_salt("source-form")
				.selected_text(&self.forms[self.selected])
				.show_ui(ui, |ui| {
					for (i, name) in self.forms.iter().enumerate() {
						ui.selectable_value(&mut self.selected, i, name);
					}
				});
			ui.label("Records match by GlobalRecordId.");
			egui::Grid::new("import-rules").show(ui, |ui| {
				ui.label("Matching records");
				ui.radio_value(&mut self.rules.update_matches, true, "Update");
				ui.radio_value(&mut self.rules.update_matches, false, "Skip");
				ui.end_row();
				ui.label("New records");
				ui.radio_value(&mut self.rules.append_new, true, "Append");
				ui.radio_value(&mut self.rules.append_new, false, "Skip");
				ui.end_row();
			});
			if previous != (self.selected, self.rules) {
				self.preview = None;
				self.error = None;
			}
			if let Some(p) = &self.preview {
				ui.strong(format!("Will add {}, update {}, skip {}.", p.added, p.updated, p.skipped()));
				if !p.fields_left_out.is_empty() {
					ui.label(format!("Fields left out: {}", p.fields_left_out.join(", ")));
				}
				if !p.clashes.is_empty() {
					ui.label(format!("{} record(s) skipped because a unique field value is already used.", p.clashes.len()));
				}
				ui.label("Import first makes a backup of this project.");
			}
			if let Some(error) = &self.error {
				ui.label(egui::RichText::new(error).color(ui.visuals().error_fg_color));
			}
			ui.horizontal(|ui| {
				if ui.button("Preview").clicked() {
					self.preview(dest);
				}
				let changes = self.preview.as_ref().is_some_and(|p| p.added + p.updated > 0);
				if ui.add_enabled(changes, egui::Button::new("Back up and import")).clicked() {
					action = Action::Apply;
				}
				if ui.button("Cancel").clicked() {
					action = Action::Cancel;
				}
			});
		});
		if modal.should_close() {
			Action::Cancel
		} else {
			action
		}
	}
}
