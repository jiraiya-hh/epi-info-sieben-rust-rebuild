//! Bring records into the open form from one Epi Info 7 form: an Epi Info 7
//! project (.mdb) or an encrypted data package (.edp7).

use eframe::egui;
use epi_data::edp7::{self, CryptoOptions, DataPackage};
use epi_data::project::{FormMerge, ImportRules, Project};
use epi_data::DataError;
use epi_ui::lang::tr;
use std::path::{Path, PathBuf};

/// Where the records come from.
enum Source {
	Project {
		db: Project,
		_scratch: tempfile::TempDir,
	},
	/// A package: locked until the password opens it.
	Package {
		package: Option<DataPackage>,
		lock: Lock,
	},
}

/// What the password window holds. Nothing here is written to disk.
#[derive(Default)]
pub struct Lock {
	pub password: String,
	salt: String,
	init_vector: String,
	iterations: String,
}

/// A typed setting, or `None` (Epi Info 7's default) when left empty.
fn some(s: &str) -> Option<&str> {
	(!s.trim().is_empty()).then_some(s.trim())
}

impl Lock {
	/// A lock with Epi Info 7's defaults (4 iterations).
	pub fn new() -> Self {
		Self { iterations: "4".into(), ..Self::default() }
	}

	/// CDC's advanced settings, folded: only if the sender changed them.
	pub fn advanced_ui(&mut self, ui: &mut egui::Ui) {
		let lock = self;
		egui::CollapsingHeader::new(tr("Advanced")).default_open(false).show(ui, |ui| {
			ui.label(tr("Only if both offices set their own in Epi Info 7."));
			egui::Grid::new("package-advanced").num_columns(2).show(ui, |ui| {
				ui.label(tr("Salt (32 characters)"));
				ui.text_edit_singleline(&mut lock.salt);
				ui.end_row();
				ui.label(tr("Init vector (16 characters)"));
				ui.text_edit_singleline(&mut lock.init_vector);
				ui.end_row();
				ui.label(tr("Iterations (1–100)"));
				ui.text_edit_singleline(&mut lock.iterations);
				ui.end_row();
			});
		});
	}

	pub fn options(&self) -> Result<CryptoOptions<'_>, String> {
		let iterations = match self.iterations.trim() {
			"" => 4,
			t => t.parse()
				.map_err(|_| tr("Iterations must be a number from 1 to 100."))?,
		};
		Ok(CryptoOptions {
			salt: some(&self.salt),
			init_vector: some(&self.init_vector),
			iterations,
		})
	}
}

pub struct RecordImport {
	source: Source,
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
		let db = Project::import_mdb(path, &scratch.path().join("source.db"))?;
		let forms = db.form_names()?;
		if forms.is_empty() {
			return Err(DataError::Format(
				tr("The source project has no forms.").into(),
			));
		}
		let mut import = Self::new(Source::Project { db, _scratch: scratch }, path, target);
		import.set_forms(forms);
		Ok(import)
	}

	/// A data package: the password is asked in the window.
	pub fn package(path: &Path, target: &str) -> Self {
		Self::new(Source::Package { package: None, lock: Lock::new() }, path, target)
	}

	fn new(source: Source, path: &Path, target: &str) -> Self {
		Self {
			source,
			path: path.to_owned(),
			forms: Vec::new(),
			selected: 0,
			target: target.into(),
			rules: ImportRules { update_matches: true, append_new: true },
			preview: None,
			error: None,
		}
	}

	fn set_forms(&mut self, forms: Vec<String>) {
		self.selected = forms
			.iter()
			.position(|f| f.eq_ignore_ascii_case(&self.target))
			.unwrap_or(0);
		self.forms = forms;
	}

	/// Open the package with the typed password; the error stays in the window.
	fn unlock(&mut self) {
		let Source::Package { package, lock } = &mut self.source else { return };
		let read = lock.options().and_then(|o| {
			edp7::read(&self.path, &lock.password, o).map_err(|e| e.to_string())
		});
		match read {
			Ok(p) if p.forms.is_empty() => {
				self.error = Some(tr("The package has no forms.").into())
			}
			Ok(p) => {
				let forms = p.forms.iter().map(|f| f.name.clone()).collect();
				*package = Some(p);
				lock.password.clear();
				self.error = None;
				self.set_forms(forms);
			}
			Err(e) => self.error = Some(e),
		}
	}

	pub fn preview(&mut self, dest: &Project) {
		self.preview = None;
		self.error = None;
		let form = &self.forms[self.selected];
		let report = match &self.source {
			Source::Project { db, .. } => {
				dest.preview_import(&self.target, db, form, self.rules)
			}
			Source::Package { package: Some(p), .. } => dest.preview_package(
				&self.target,
				&p.forms[self.selected],
				self.rules,
			),
			Source::Package { package: None, .. } => return,
		};
		match report {
			Ok(report) => self.preview = Some(report),
			Err(err) => {
				self.error = Some(tr("Could not preview the import: {error}")
					.replace("{error}", &err.to_string()))
			}
		}
	}

	pub fn apply(&mut self, dest: &Project, backup: &Path) -> Result<FormMerge, DataError> {
		let preview = self
			.preview
			.take()
			.ok_or_else(|| DataError::Format(tr("Preview the import first.").into()))?;
		match &self.source {
			Source::Project { db, .. } => dest.apply_import(
				db,
				&self.forms[self.selected],
				self.rules,
				&preview,
				backup,
			),
			Source::Package { package: Some(p), .. } => dest.apply_package(
				&p.forms[self.selected],
				self.rules,
				&preview,
				backup,
			),
			Source::Package { package: None, .. } => {
				Err(DataError::Format(tr("Open the package first.").into()))
			}
		}
	}

	fn locked(&self) -> bool {
		matches!(self.source, Source::Package { package: None, .. })
	}

	pub fn ui(&mut self, ctx: &egui::Context, dest: &Project) -> Action {
		let mut action = Action::KeepOpen;
		let modal = egui::Modal::new(egui::Id::unique("record-import")).show(ctx, |ui| {
			ui.set_width(440.0);
			ui.heading(match self.source {
				Source::Project { .. } => tr("Import records from Epi Info 7"),
				Source::Package { .. } => tr("Receive a data package"),
			});
			let file = self.path.file_name().unwrap_or(self.path.as_os_str());
			ui.label(tr("From {file}").replace("{file}", &file.to_string_lossy()))
				.on_hover_text(self.path.display().to_string());
			ui.label(tr("Into {form}").replace("{form}", &self.target));
			if self.locked() {
				self.lock_ui(ui, &mut action);
			} else {
				self.merge_ui(ui, dest, &mut action);
			}
		});
		if modal.should_close() {
			Action::Cancel
		} else {
			action
		}
	}

	/// The package's password (and, folded, CDC's advanced settings).
	fn lock_ui(&mut self, ui: &mut egui::Ui, action: &mut Action) {
		let Source::Package { lock, .. } = &mut self.source else { return };
		ui.label(tr("Password"));
		let field = ui.add(egui::TextEdit::singleline(&mut lock.password).password(true));
		// the cursor starts in the password, but may move to Advanced
		if ui.memory(|m| m.focused().is_none()) {
			field.request_focus();
		}
		let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
		lock.advanced_ui(ui);
		self.error_ui(ui);
		ui.horizontal(|ui| {
			if ui.button(tr("Open")).clicked() || entered {
				self.unlock();
			}
			if ui.button(tr("Cancel")).clicked() {
				*action = Action::Cancel;
			}
		});
	}

	fn error_ui(&self, ui: &mut egui::Ui) {
		if let Some(error) = &self.error {
			ui.label(egui::RichText::new(error).color(ui.visuals().error_fg_color));
		}
	}

	/// Which form, the rules, the preview and the import.
	fn merge_ui(&mut self, ui: &mut egui::Ui, dest: &Project, action: &mut Action) {
		let previous = (self.selected, self.rules);
		egui::ComboBox::from_id_salt("source-form")
			.selected_text(&self.forms[self.selected])
			.show_ui(ui, |ui| {
				for (i, name) in self.forms.iter().enumerate() {
					ui.selectable_value(&mut self.selected, i, name);
				}
			});
		ui.label(tr("Records match by GlobalRecordId."));
		egui::Grid::new("import-rules").show(ui, |ui| {
			ui.label(tr("Matching records"));
			ui.radio_value(&mut self.rules.update_matches, true, tr("Update"));
			ui.radio_value(&mut self.rules.update_matches, false, tr("Skip"));
			ui.end_row();
			ui.label(tr("New records"));
			ui.radio_value(&mut self.rules.append_new, true, tr("Append"));
			ui.radio_value(&mut self.rules.append_new, false, tr("Skip"));
			ui.end_row();
		});
		if previous != (self.selected, self.rules) {
			self.preview = None;
			self.error = None;
		}
		self.preview_ui(ui);
		self.error_ui(ui);
		ui.horizontal(|ui| {
			if ui.button(tr("Preview")).clicked() {
				self.preview(dest);
			}
			let changes =
				self.preview.as_ref().is_some_and(|p| p.added + p.updated > 0);
			*action = apply_buttons(ui, changes, tr("Back up and import"));
		});
	}

	fn preview_ui(&self, ui: &mut egui::Ui) {
		let Some(p) = &self.preview else { return };
		ui.strong(tr("Will add {added}, update {updated}, skip {skipped}.")
			.replace("{added}", &p.added.to_string())
			.replace("{updated}", &p.updated.to_string())
			.replace("{skipped}", &p.skipped().to_string()));
		if !p.fields_left_out.is_empty() {
			ui.label(tr("Fields left out: {fields}")
				.replace("{fields}", &p.fields_left_out.join(", ")));
		}
		if !p.clashes.is_empty() {
			ui.label(
				tr("{count} record(s) skipped because a unique field value is already used.")
					.replace("{count}", &p.clashes.len().to_string()),
			);
		}
		if matches!(self.source, Source::Package { .. }) {
			ui.label(tr("Values the package leaves empty do not change what is here."));
		}
		ui.label(tr("Import first makes a backup of this project."));
	}
}

/// Choose a free name for the dated copy made before changing records.
pub fn backup_path(dir: &Path, name: &str) -> PathBuf {
	let stem = name.trim_end_matches(".db");
	let mut path = dir.join(name);
	for n in 2.. {
		if !path.exists() {
			break;
		}
		path = dir.join(format!("{stem}-{n}.db"));
	}
	path
}

pub fn apply_buttons(ui: &mut egui::Ui, enabled: bool, label: &str) -> Action {
	if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
		Action::Apply
	} else if ui.button(tr("Cancel")).clicked() {
		Action::Cancel
	} else {
		Action::KeepOpen
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn advanced_settings_default_to_epi_info_7s() {
		let lock = Lock { iterations: String::new(), ..Lock::default() };
		let o = lock.options().unwrap();
		assert_eq!((o.salt, o.init_vector, o.iterations), (None, None, 4));
		let lock = Lock { iterations: "many".into(), ..Lock::default() };
		assert!(lock.options().is_err());
	}
}
