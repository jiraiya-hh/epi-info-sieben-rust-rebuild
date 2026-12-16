//! Package for transport: some or all of a form's records as an encrypted
//! Epi Info 7 data package (.edp7), with fields left out as chosen.

use crate::record_import::Lock;
use eframe::egui;
use epi_data::project::{FieldType, Form, PackageChoice, Project};
use epi_ui::lang::tr;
use std::path::Path;

pub struct PackageExport {
	/// The record shown when the window opened (None: a new, unsaved one).
	current: Option<String>,
	only_current: bool,
	/// Fields and grid columns ("Grid.Column") ticked to leave out.
	leave_out: Vec<String>,
	lock: Lock,
	confirm: String,
	error: Option<String>,
}

pub enum Action {
	KeepOpen,
	Cancel,
	/// The settings are good: ask where to save.
	Save,
}

impl PackageExport {
	pub fn new(current: Option<String>) -> Self {
		Self {
			current,
			only_current: false,
			leave_out: Vec::new(),
			lock: Lock::new(),
			confirm: String::new(),
			error: None,
		}
	}

	/// Why the package cannot be made yet, if it cannot.
	fn problem(&self) -> Option<String> {
		if self.lock.password.is_empty() {
			return Some(tr("Type a password.").into());
		}
		if self.lock.password != self.confirm {
			return Some(tr("The two passwords are not the same.").into());
		}
		self.lock.options().err()
	}

	/// Build and write the package; the password is forgotten either way.
	pub fn write(
		&mut self,
		project: &Project,
		form: &Form,
		to: &Path,
	) -> Result<usize, String> {
		let only = self.current.clone().into_iter().collect::<Vec<_>>();
		let name = to.file_stem().map_or(form.name.clone(), |s| s.to_string_lossy().into());
		let choice = PackageChoice {
			name: &name,
			records: self.only_current.then_some(only.as_slice()),
			leave_out: &self.leave_out,
		};
		let result = (|| {
			let options = self.lock.options()?;
			let package =
				project.package_form(form, &choice).map_err(|e| e.to_string())?;
			let n = package.forms.first().map_or(0, |f| f.records.len());
			epi_data::edp7::write(to, &package, &self.lock.password, options)
				.map_err(|e| e.to_string())?;
			Ok(n)
		})();
		self.lock.password.clear();
		self.confirm.clear();
		result
	}

	pub fn ui(&mut self, ctx: &egui::Context, form: &Form) -> Action {
		let mut action = Action::KeepOpen;
		let modal = egui::Modal::new(egui::Id::unique("package-export")).show(ctx, |ui| {
			ui.set_width(460.0);
			ui.heading(tr("Package for transport"));
			ui.label(tr("Records of {form}, encrypted, for another Epi Info office.")
				.replace("{form}", &form.name));
			ui.horizontal(|ui| {
				ui.radio_value(&mut self.only_current, false, tr("All records"));
				ui.add_enabled_ui(self.current.is_some(), |ui| {
					ui.radio_value(
						&mut self.only_current,
						true,
						tr("This record only"),
					);
				});
			});
			ui.label(tr("Tick what to leave out (e.g. names, phone numbers):"));
			egui::ScrollArea::vertical()
				.max_height(220.0)
				.show(ui, |ui| self.fields_ui(ui, form));
			self.password_ui(ui);
			if let Some(e) = &self.error {
				ui.label(egui::RichText::new(e).color(ui.visuals().error_fg_color));
			}
			self.buttons_ui(ui, &mut action);
		});
		if modal.should_close() {
			Action::Cancel
		} else {
			action
		}
	}

	fn buttons_ui(&mut self, ui: &mut egui::Ui, action: &mut Action) {
		ui.horizontal(|ui| {
			if ui.button(tr("Save package…")).clicked() {
				self.error = self.problem();
				if self.error.is_none() {
					*action = Action::Save;
				}
			}
			if ui.button(tr("Cancel")).clicked() {
				*action = Action::Cancel;
			}
		});
	}

	fn tick(&mut self, ui: &mut egui::Ui, key: String, label: &str) {
		let mut out = self.leave_out.contains(&key);
		if ui.checkbox(&mut out, label).changed() {
			self.leave_out.retain(|k| *k != key);
			if out {
				self.leave_out.push(key);
			}
		}
	}

	/// Every data field, and each grid's columns under it.
	fn fields_ui(&mut self, ui: &mut egui::Ui, form: &Form) {
		for f in &form.fields {
			let label =
				if f.def.prompt.is_empty() { &f.def.name } else { &f.def.prompt };
			if f.def.kind == FieldType::Grid {
				self.tick(ui, f.def.name.clone(), label);
				ui.indent(("grid", &f.def.name), |ui| self.columns_ui(ui, f));
			} else if f.def.kind.has_data() {
				self.tick(ui, f.def.name.clone(), label);
			}
		}
	}

	fn columns_ui(&mut self, ui: &mut egui::Ui, f: &epi_data::project::StoredField) {
		for c in &f.def.grid {
			self.tick(ui, format!("{}.{}", f.def.name, c.name), &c.text);
		}
	}

	fn password_ui(&mut self, ui: &mut egui::Ui) {
		egui::Grid::new("package-password").num_columns(2).show(ui, |ui| {
			ui.label(tr("Password"));
			ui.add(egui::TextEdit::singleline(&mut self.lock.password).password(true));
			ui.end_row();
			ui.label(tr("Again"));
			ui.add(egui::TextEdit::singleline(&mut self.confirm).password(true));
			ui.end_row();
		});
		ui.label(tr(
			"The receiver needs this password. Send it another way, not with the file.",
		));
		self.lock.advanced_ui(ui);
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_package_needs_the_same_password_twice() {
		let mut p = PackageExport::new(None);
		assert!(p.problem().is_some());
		p.lock.password = "secret".into();
		p.confirm = "secreT".into();
		assert_eq!(p.problem().as_deref(), Some("The two passwords are not the same."));
		p.confirm = "secret".into();
		assert_eq!(p.problem(), None);
	}
}
