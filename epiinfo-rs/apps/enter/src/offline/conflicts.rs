use super::{tr, with_count, App, Dialog};
use eframe::egui;
use epi_data::project::offline::Conflict;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Review {
	count: usize,
	pub(super) can_manage: bool,
	checked_at: Option<Instant>,
}

pub(super) struct Reports {
	rows: Vec<Conflict>,
	selected: Option<usize>,
}

pub(super) enum Decision {
	Close,
	Wait,
	Resolve(usize, bool),
}

impl App {
	/// For the person in charge of the base: sending hours, and how many records
	/// from others need checking. The server is asked every 5 seconds.
	pub(super) fn base_offline_bar(&mut self, ui: &mut egui::Ui) {
		let Some(entry) = &self.entry else { return };
		let interval = Duration::from_secs(5);
		if self.offline.review.checked_at.is_none_or(|at| at.elapsed() >= interval) {
			self.offline.review.checked_at = Some(Instant::now());
			let found = entry.project.can_manage_offline().and_then(|manage| {
				let count =
					if manage { entry.project.conflict_count()? } else { 0 };
				Ok((manage, count))
			});
			// after an error: as it was at the last check
			match found {
				Ok((manage, count)) => {
					self.offline.review.can_manage = manage;
					self.offline.review.count = count;
				}
				Err(err) => {
					self.status = format!(
					"The server could not be checked for conflicts: {err}"
				)
				}
			}
		}
		ui.ctx().request_repaint_after(interval);
		if !self.offline.review.can_manage {
			return;
		}
		self.receive_bar(ui);
		let Some(entry) = &self.entry else { return };
		if ui.small_button(tr("Edit sending hours")).clicked() {
			match entry.project.sending_hours() {
				Ok(hours) => {
					self.offline.message.clear();
					self.offline.dialog =
						Some(Dialog::Hours(hours.unwrap_or_default()));
				}
				Err(error) => {
					self.offline.message = tr(&error.to_string()).to_owned()
				}
			}
		}
		self.conflict_button(ui);
	}

	/// For a base that is a project file: count after something changed.
	pub(crate) fn count_conflicts(&mut self) {
		let Some(entry) = &self.entry else { return };
		match entry.project.conflict_count() {
			Ok(count) => self.offline.review.count = count,
			Err(why) => self.status = why.to_string(),
		}
	}

	/// Only when something waits for a decision.
	pub(crate) fn conflict_button(&mut self, ui: &mut egui::Ui) {
		if self.offline.review.count > 0
			&& ui.small_button(with_count(
				"{count} records from others need checking",
				self.offline.review.count,
			))
			.clicked() && self.save_current()
		{
			self.open_conflicts();
		}
	}

	fn open_conflicts(&mut self) {
		let Some(entry) = &self.entry else { return };
		match entry.project.conflicts() {
			Ok(rows) => {
				self.offline.review.count = rows.len();
				self.offline.dialog =
					Some(Dialog::Conflicts(Reports { rows, selected: None }));
			}
			Err(error) => self.offline.message = tr(&error.to_string()).to_owned(),
		}
	}

	pub(super) fn resolve_report(&mut self, report: &Conflict, use_clinic: bool) {
		let Some(entry) = &mut self.entry else { return };
		let result = entry
			.project
			.resolve_conflict(report, use_clinic)
			.and_then(|()| entry.reload());
		self.offline.message = result
			.err()
			.map_or_else(String::new, |error| tr(&error.to_string()).to_owned());
		self.open_conflicts();
	}
}

/// The records changed both at a clinic and at the base: the list, or one
/// record with both versions side by side to choose from.
pub(super) fn show(ui: &mut egui::Ui, reports: &mut Reports, message: &str) -> Decision {
	ui.heading(tr("Checking records from others"));
	if !message.is_empty() {
		ui.label(message);
	}
	if let Some(index) = reports.selected {
		let report = &reports.rows[index];
		ui.label(title(report));
		if report.parent_missing {
			ui.label(tr("The record it belongs to is deleted or missing at the base. To keep this one, restore that record first."));
		}
		compare(ui, report);
		return ui
			.horizontal_wrapped(|ui| {
				if ui.button(tr("Keep the base's version")).clicked() {
					Decision::Resolve(index, false)
				} else if ui.button(tr("Use their version")).clicked() {
					Decision::Resolve(index, true)
				} else {
					if ui.button(tr("Back")).clicked() {
						reports.selected = None;
					}
					Decision::Wait
				}
			})
			.inner;
	}
	ui.label(with_count("{count} records from others need checking", reports.rows.len()));
	egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
		for (index, report) in reports.rows.iter().enumerate() {
			if ui.button(title(report)).clicked() {
				reports.selected = Some(index);
			}
		}
	});
	if ui.button(tr("Close")).clicked() {
		Decision::Close
	} else {
		Decision::Wait
	}
}

impl Reports {
	pub(super) fn row(&self, index: usize) -> &Conflict {
		&self.rows[index]
	}
}

fn title(report: &Conflict) -> String {
	format!("{} · {} · {} · {}", report.form, report.clinic, report.reported_at, report.id)
}

fn compare(ui: &mut egui::Ui, report: &Conflict) {
	egui::ScrollArea::both().max_height(350.0).show(ui, |ui| {
		egui::Grid::new("clinic-record-comparison").striped(true).show(ui, |ui| {
			ui.strong(tr("Field"));
			ui.strong(tr("Base version"));
			ui.strong(tr("Their version"));
			ui.end_row();
			ui.label(tr("Record"));
			ui.label(match report.base_deleted() {
				None => tr("Record missing"),
				Some(true) => tr("Record deleted"),
				Some(false) => tr("Record active"),
			});
			ui.label(tr("Record active"));
			ui.end_row();
			for (field, base, clinic) in report.fields() {
				ui.label(field);
				ui.add_sized(
					[170.0, 0.0],
					egui::Label::new(base.as_deref().unwrap_or("—")).wrap(),
				);
				ui.add_sized(
					[170.0, 0.0],
					egui::Label::new(clinic.as_deref().unwrap_or("—")).wrap(),
				);
				ui.end_row();
			}
		});
	});
}
