//! "Clean dates": the column as written, a new name, and the later date to
//! check it with.

use super::*;

#[derive(Debug, Clone)]
pub struct CleanDate {
	pub(super) source: String,
	pub(super) result: String,
	/// The name proposed for `result`, replaced while nobody has typed one.
	proposed: String,
	pub(super) before: String,
	pub(super) days: u32,
	pub(super) swap: bool,
}

impl Default for CleanDate {
	fn default() -> Self {
		Self {
			source: String::new(),
			result: String::new(),
			proposed: String::new(),
			before: String::new(),
			days: 14,
			swap: false,
		}
	}
}

impl CommandForm for CleanDate {
	fn title(&self) -> &'static str {
		"Clean dates"
	}

	fn command(&self, known: &[String]) -> Result<String, String> {
		let source = need(&self.source, "Choose the date as written")?;
		let result = need(&self.result, "Type a name for the new variable")?;
		exists(known, &result)?;
		let mut command = format!("CLEANDATE {} TO {}", q(&source), q(&result));
		if !self.before.is_empty() {
			command += &format!(" BEFORE={} DAYS={}", q(&self.before), self.days);
			if self.swap {
				command += " SWAP";
			}
		}
		Ok(command)
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		ui.label(tr("Date as written"));
		variable_combo(ui, "date-source", &mut self.source, &vars.names(any), false);
		ui.end_row();
		propose(&mut self.result, &mut self.proposed, &self.source, "Clean");
		ui.label(tr("New variable"));
		ui.text_edit_singleline(&mut self.result);
		ui.end_row();
		hint(ui, "Reads 25/12/2024, 2024-12-25, 18-Dec-17 and Excel day numbers such as 45545, also when they are mixed. What it cannot read becomes missing and is listed.");
		ui.label(tr("Must not be after"));
		let is_date = |kind: &str| kind.starts_with("date");
		variable_combo(ui, "date-before", &mut self.before, &vars.names(is_date), true);
		ui.end_row();
		if vars.names(is_date).is_empty() {
			hint(ui, "To check the date beside a later one, such as the visit, clean that date first.");
			return;
		}
		if self.before.is_empty() {
			hint(ui, "Optional. For an onset date, choose the visit date: each record is then marked OK or with what is wrong.");
			return;
		}
		ui.label(tr("At most"));
		ui.horizontal(|ui| {
			ui.add(egui::DragValue::new(&mut self.days).range(0..=3650));
			ui.label(tr("days before"));
		});
		ui.end_row();
		ui.label("");
		ui.checkbox(&mut self.swap, tr("Swap day and month where only that fits"));
		ui.end_row();
	}
}
