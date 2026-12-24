//! "Clean dates": the column as written, a new name, and the later date to
//! check it with.

use super::*;
use epi_data::DateTime;

#[derive(Debug, Clone)]
pub struct CleanDate {
	pub(super) source: String,
	pub(super) result: String,
	/// The name proposed for `result`, replaced while nobody has typed one.
	proposed: String,
	pub(super) before: String,
	/// Read years of two digits, as one of the hundred from `first_year`.
	pub(super) short_years: bool,
	pub(super) first_year: i32,
	pub(super) at_most: bool,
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
			short_years: false,
			// up to this year: 26 is 2026 in 2026, and 27 is 1927
			first_year: DateTime::local_now().date().ymd().0 - 99,
			// on: an onset a year too early must not pass unseen
			at_most: true,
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
		if self.short_years {
			command += &format!(" FIRSTYEAR={}", self.first_year);
		}
		if !self.before.is_empty() {
			command += &format!(" BEFORE={}", q(&self.before));
			if self.at_most {
				command += &format!(" DAYS={}", self.days);
			}
			if self.swap {
				command += " SWAP";
			}
		}
		Ok(command)
	}

	/// The rows of the dialog: the variable as written, the new variable, and how
	/// to read years with two digits and swapped days and months.
	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		ui.label(tr("Date as written"));
		variable_combo(ui, "date-source", &mut self.source, &vars.names(any), false);
		ui.end_row();
		propose(&mut self.result, &mut self.proposed, &self.source, "Clean");
		ui.label(tr("New variable"));
		ui.text_edit_singleline(&mut self.result);
		ui.end_row();
		hint(ui, "Reads 25/12/2024, 2024-12-25, 18-Dec-17, December 25, 2024 and Excel day numbers such as 45545, also when they are mixed. What it cannot read becomes missing and is listed.");
		ui.label("");
		ui.checkbox(&mut self.short_years, tr("Read years with two digits (09-28-93)"));
		ui.end_row();
		if self.short_years {
			ui.label(tr("Years from"));
			ui.horizontal(|ui| {
				let first = egui::DragValue::new(&mut self.first_year);
				// a year, not 1,927
				ui.add(first
					.range(1800..=2100)
					.custom_formatter(|n, _| format!("{n:.0}")));
				ui.label(format!("{} {}", tr("to"), self.first_year + 99));
			});
			ui.end_row();
			hint(ui, "Two digits can mean two years: 26 is 1926 or 2026. Look at the oldest and newest dates afterwards.");
		}
		ui.label(tr("Must not be after"));
		let is_date = |kind: &str| kind.starts_with("date");
		variable_combo(ui, "date-before", &mut self.before, &vars.names(is_date), true);
		ui.end_row();
		if vars.names(is_date).is_empty() {
			hint(ui, "To check the date beside a later one, such as the visit, clean that date first.");
			return;
		}
		if self.before.is_empty() {
			hint(ui, "Optional. For an onset date, choose the visit date; for a birth date, the registration: each record is then marked OK or with what is wrong.");
			return;
		}
		ui.checkbox(&mut self.at_most, tr("At most"));
		ui.add_enabled_ui(self.at_most, |ui| {
			ui.horizontal(|ui| {
				ui.add(egui::DragValue::new(&mut self.days).range(0..=3650));
				ui.label(tr("days before"));
			})
		});
		ui.end_row();
		if self.at_most {
			hint(ui, "For a birth date, untick this.");
		}
		ui.label("");
		ui.checkbox(&mut self.swap, tr("Swap day and month where only that fits"));
		ui.end_row();
	}
}
