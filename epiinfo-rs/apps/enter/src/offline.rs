mod asking;
mod clinic_file;
mod conflicts;
mod files;
mod many;
mod spare;
mod words;

pub(crate) use spare::For;

use super::{record_import, tr, App};
use crate::computers::firewall::not_found_hint;
use crate::computers::line::OLD_KEY;
use eframe::egui;
use epi_data::project::base::BaseAddress;
use epi_data::project::offline::{
	LocalCopy, OfflineSource, OfflineStatus, SendCounts, SendOutcome, SendPreview,
};
use epi_data::DataError;
use std::path::Path;

type Outcome<T> = Result<SendOutcome<T>, DataError>;

#[derive(Default)]
pub struct Offline {
	pub source: Option<OfflineSource>,
	counts: OfflineStatus,
	review: conflicts::Review,
	dialog: Option<Dialog>,
	choice: Option<LocalCopy>,
	clinic_file: Option<clinic_file::ClinicFile>,
	password: String,
	unreachable: bool,
	message: String,
	/// The base's key, when it is on the same Wi-Fi.
	line_words: Option<String>,
	/// This copy can make files for the base.
	by_file: bool,
	file: Option<files::Step>,
	/// The place for its project is being chosen.
	becoming: Option<spare::Become>,
	/// A question to a base that is reached with a key.
	asked: Option<asking::Asked>,
}

/// What the base is asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Next {
	Preview,
	Update,
}

enum Dialog {
	Copy(LocalCopy),
	Password { update: bool },
	Update,
	Preview(SendPreview),
	Conflicts(conflicts::Reports),
	Hours(String),
	ClinicFile(clinic_file::ClinicFile),
	Address(BaseAddress),
	Name(String),
	Choose(spare::Choose),
	Become(spare::Become),
	SendAgain,
}

impl Offline {
	pub fn dialog_open(&self) -> bool {
		self.dialog.is_some() || self.asked.is_some() || self.file.is_some()
	}

	/// Read again how the base is found.
	pub fn forget_way(&mut self) {
		self.line_words = None;
		self.unreachable = false;
		self.message.clear();
	}

	fn receive<T>(
		&mut self,
		outcome: Result<SendOutcome<T>, DataError>,
		update: bool,
	) -> Option<T> {
		self.message.clear();
		self.unreachable = false;
		match outcome {
			Ok(SendOutcome::Ready(value)) => return Some(value),
			Ok(SendOutcome::NotReachable) => self.unreachable = true,
			Ok(SendOutcome::PasswordRequired) => self.dialog = Some(Dialog::Password { update }),
			Ok(SendOutcome::FormChanged) => self.message = tr("The form changed at the base. Click Update the local form, then send again.").into(),
			Ok(SendOutcome::IncompatibleForm(field)) => self.message = tr("A change to {field} could alter saved answers. Ask the base for help.").replace("{field}", &field),
			Ok(SendOutcome::LocalFormChanged) => self.message = tr("The local form has changed.").into(),
			Ok(SendOutcome::PreviewChanged) => self.message =
				tr("Records changed since the preview. Preview them again before sending.").into(),
			Err(error) => self.message = offline_error(&error),
		}
		None
	}
}

impl App {
	pub(super) fn refresh_offline(&mut self) {
		let Some(entry) = &self.entry else { return };
		match entry.project.offline_source() {
			Ok(source) => self.offline.source = source,
			Err(error) => self.offline.message = error.to_string(),
		}
		if self.offline.source.is_some() && self.offline.line_words.is_none() {
			match entry.project.offline_line() {
				Ok(words) => self.offline.line_words = words,
				Err(error) => self.offline.message = error.to_string(),
			}
		}
		if self.offline.source.is_some() && self.offline.password.is_empty() {
			match entry.project.offline_password() {
				Ok(password) => {
					self.offline.password = password.unwrap_or_default()
				}
				Err(error) => self.offline.message = error.to_string(),
			}
		}
		if self.offline.source.is_some() {
			match entry.project.can_make_file() {
				Ok(can) => self.offline.by_file = can,
				Err(error) => self.offline.message = error.to_string(),
			}
			match entry.project.offline_status() {
				Ok(counts) => self.offline.counts = counts,
				Err(error) => self.offline.message = error.to_string(),
			}
		}
	}

	/// For a project on a server: the button to take a local copy. For a local
	/// copy: how many records wait to be sent, and the button to send them.
	pub(super) fn offline_bar(&mut self, ui: &mut egui::Ui) {
		let Some(entry) = &self.entry else { return };
		if entry.project.is_shared() {
			ui.horizontal_wrapped(|ui| {
				if ui.small_button(tr("Take a local copy")).clicked() {
					self.offline.dialog =
						Some(Dialog::Copy(LocalCopy::default()));
				}
				self.base_offline_bar(ui);
			});
			if !self.offline.message.is_empty() {
				ui.label(&self.offline.message);
			}
			return;
		}
		if self.offline.source.is_none() {
			self.computers_bar(ui);
			return;
		}
		self.sending_bar(ui);
		self.sending_state(ui);
	}

	/// At a copy: what the base does not have yet, and the ways to send it.
	fn sending_bar(&mut self, ui: &mut egui::Ui) {
		let count = self.offline.counts.pending;
		let some = count != 0 || self.entry.as_ref().is_some_and(super::Entry::changed);
		let by_key = self.offline.key().is_some();
		let source = self.offline.source.as_ref();
		let by_server = source.is_some_and(|s| !s.address.is_empty());
		let hours = source.and_then(|s| s.sending_hours.clone());
		ui.horizontal_wrapped(|ui| {
			if count == 0 {
				ui.label(tr("The base has confirmed all records."));
			} else {
				ui.label(with_count("Not confirmed by the base: {count}", count));
			}
			let send = if by_key { "Send on this Wi-Fi" } else { "Send to the base" };
			if (by_key || by_server)
				&& ui.add_enabled(some, egui::Button::new(tr(send))).clicked()
			{
				self.preview_offline_send();
			}
			if self.offline.by_file {
				self.file_items(ui, some);
			}
			if (by_key || by_server)
				&& ui.small_button(tr("Update the local form")).clicked()
			{
				self.offline.dialog = Some(Dialog::Update);
			}
			if let Some(hours) = hours {
				ui.label(tr("Sending hours: {hours}").replace("{hours}", &hours));
			}
			let checks = self.offline.counts.needs_check;
			if checks != 0 {
				ui.label(with_count(
					"{count} records need the base's check",
					checks,
				));
			}
		});
	}

	/// Why the last try did not work, and what to do now.
	fn sending_state(&mut self, ui: &mut egui::Ui) {
		let count = self.offline.counts.pending;
		if self.offline.unreachable && self.offline.key().is_some() {
			ui.label(with_count("The base was not found on this Wi-Fi. Are both computers on the same Wi-Fi, and is the Receive window open there? Your {count} records are safe on this computer.", count));
			ui.label(not_found_hint());
			ui.horizontal(|ui| self.new_key_button(ui));
			if self.offline.by_file {
				ui.label(tr("Are you far away? Click Make a file for the base… instead."));
			}
		} else if self.offline.unreachable {
			ui.label(with_count("The base isn't reachable now. Your {count} records are safe on this computer; send them later.", count));
		} else if !self.offline.message.is_empty() {
			ui.label(&self.offline.message);
			if self.offline.message == tr(OLD_KEY) {
				self.new_key_button(ui);
			}
		}
	}

	/// The records that both the base and someone else changed.
	fn conflicts_window(&mut self, ctx: &egui::Context, mut reports: conflicts::Reports) {
		let modal = egui::Modal::new(egui::Id::unique("offline-conflicts"))
			.show(ctx, |ui| conflicts::show(ui, &mut reports, &self.offline.message));
		if modal.should_close() {
			return;
		}
		match modal.inner {
			conflicts::Decision::Close => {}
			conflicts::Decision::Wait => {
				self.offline.dialog = Some(Dialog::Conflicts(reports));
			}
			conflicts::Decision::Resolve(index, use_clinic) => {
				self.resolve_report(reports.row(index), use_clinic);
			}
		}
	}

	/// The open window about working offline, and what follows from its answer.
	pub(super) fn offline_window(&mut self, ctx: &egui::Context) {
		self.asking_window(ctx);
		self.file_window(ctx);
		let Some(mut dialog) = self.offline.dialog.take() else { return };
		if let Dialog::Conflicts(reports) = dialog {
			return self.conflicts_window(ctx, reports);
		}
		let modal = egui::Modal::new(egui::Id::unique("offline-copy-and-send")).show(
			ctx,
			|ui| {
				egui::Frame::new()
					.inner_margin(16)
					.show(ui, |ui| {
						ui.set_width(440.0);
						match &mut dialog {
							Dialog::Copy(choice) => {
								copy_dialog(ui, choice)
							}
							Dialog::Password { update } => {
								password_dialog(
									ui,
									&mut self.offline.password,
									*update,
								)
							}
							Dialog::Update => update_dialog(ui),
							Dialog::Hours(hours) => hours_dialog(
								ui,
								hours,
								&self.offline.message,
							),
							Dialog::Preview(preview) => {
								send_dialog(ui, preview)
							}
							Dialog::ClinicFile(file) => {
								clinic_file::file_dialog(
									ui,
									file,
									&self.offline.message,
								)
							}
							Dialog::Address(base) => {
								clinic_file::address_dialog(
									ui, base,
								)
							}
							Dialog::Choose(choose) => {
								spare::choose_dialog(ui, choose)
							}
							Dialog::Become(base) => {
								spare::become_dialog(ui, base)
							}
							Dialog::SendAgain => {
								spare::again_dialog(ui)
							}
							Dialog::Name(name) => {
								clinic_file::name_dialog(ui, name)
							}
							Dialog::Conflicts(_) => unreachable!(),
						}
					})
					.inner
			},
		);
		// a click beside the window must not lose what was typed; Escape closes it
		if modal.should_close() && !modal.backdrop_response.clicked() {
			return;
		}
		match modal.inner {
			record_import::Action::Cancel => {}
			record_import::Action::KeepOpen => self.offline.dialog = Some(dialog),
			record_import::Action::Apply => match dialog {
				Dialog::Copy(choice) => self.choose_copy_file(ctx, choice),
				Dialog::Password { update: false } => self.preview_offline_send(),
				Dialog::Password { update: true } | Dialog::Update => {
					self.update_offline_form()
				}
				Dialog::Preview(preview) if self.offline.key().is_some() => {
					self.send_by_key(preview)
				}
				Dialog::Preview(preview) => self.apply_offline_send(&preview),
				Dialog::ClinicFile(file) => self.choose_clinic_file(ctx, file),
				Dialog::Name(name) => self.name_clinic(name),
				Dialog::Address(_) => {}
				Dialog::Choose(choose) => self.words_chosen(ctx, choose),
				Dialog::Become(base) => self.choose_new_base(ctx, base),
				Dialog::SendAgain => self.send_again(ctx),
				Dialog::Hours(hours) => {
					let Some(entry) = &self.entry else { return };
					match entry.project.set_sending_hours(&hours) {
						Ok(()) => self.offline.message.clear(),
						Err(error) => {
							self.offline.message =
								tr(&error.to_string()).to_owned();
							self.offline.dialog =
								Some(Dialog::Hours(hours));
						}
					}
				}
				Dialog::Conflicts(_) => unreachable!(),
			},
		}
	}

	fn choose_copy_file(&mut self, ctx: &egui::Context, choice: LocalCopy) {
		if !self.save_current() {
			return;
		}
		let Some(entry) = &self.entry else { return };
		let suggested = format!("{}-local.db", entry.form.name);
		self.offline.choice = Some(choice);
		self.files.show(
			ctx,
			"offline-copy",
			tr("Take a local copy"),
			epi_ui::files::start_dir(""),
			epi_ui::files::PROJECT,
			Some(&suggested),
		);
	}

	pub(super) fn save_local_copy(&mut self, path: &Path) {
		let Some(choice) = self.offline.choice.take() else { return };
		let Some(entry) = &self.entry else { return };
		let result = entry.project.take_local_copy(&entry.form.name, path, choice);
		match result {
			Ok(copy) => {
				drop(copy);
				let password = self.secret.clone();
				self.path = path.display().to_string();
				self.open_project(None);
				self.after_project_open(move |app| {
					app.offline.password = password.unwrap_or_default()
				});
			}
			Err(error) => self.notice = Some(offline_error(&error)),
		}
	}

	fn preview_offline_send(&mut self) {
		if self.ask_clinic_name() || !self.save_current() {
			return;
		}
		if self.offline.key().is_some() {
			return self.ask_base(Next::Preview);
		}
		let Some(entry) = &self.entry else { return };
		let result = entry.project.preview_send(Some(&self.offline.password));
		self.show_preview(result);
	}

	fn show_preview(&mut self, result: Outcome<SendPreview>) {
		self.refresh_offline();
		if let Some(preview) = self.offline.receive(result, false) {
			self.offline.dialog = Some(Dialog::Preview(preview));
		}
	}

	/// Preview and send, as the two buttons do.
	#[cfg(test)]
	pub(super) fn send_for_test(&mut self) {
		self.preview_offline_send();
		let Some(Dialog::Preview(preview)) = self.offline.dialog.take() else {
			panic!("no preview: {}", self.offline.message)
		};
		assert_eq!(preview.counts().new, 1);
		self.apply_offline_send(&preview);
	}

	fn update_offline_form(&mut self) {
		if !self.save_current() {
			return;
		}
		if self.offline.key().is_some() {
			return self.ask_base(Next::Update);
		}
		let backup = record_import::backup_path(
			&self.backup_dir(),
			&self.dated_name("before-form-update"),
		);
		let Some(entry) = &self.entry else { return };
		let result =
			entry.project.update_offline_form(Some(&self.offline.password), &backup);
		if backup.is_file() {
			self.backup_age = Some(Some(0));
		}
		let result = self.after_update(result);
		self.show_updated(result);
	}

	/// With a new design in the file, read the form again.
	fn after_update(&mut self, result: Outcome<bool>) -> Outcome<bool> {
		let outcome = result?;
		if let (SendOutcome::Ready(true), Some(entry)) = (&outcome, &mut self.entry) {
			entry.reload()?;
		}
		Ok(outcome)
	}

	fn show_updated(&mut self, result: Outcome<bool>) {
		self.refresh_offline();
		if let Some(updated) = self.offline.receive(result, true) {
			self.offline.message = tr(if updated {
				"The local form was updated."
			} else {
				"The local form is up to date."
			})
			.into();
		}
	}

	fn apply_offline_send(&mut self, preview: &SendPreview) {
		let backup = record_import::backup_path(
			&self.backup_dir(),
			&self.dated_name("before-send"),
		);
		let Some(entry) = &self.entry else { return };
		let password = Some(self.offline.password.as_str());
		let result = entry.project.send_offline(preview, password, &backup);
		if backup.is_file() {
			self.backup_age = Some(Some(0));
		}
		let result = self.after_sending(result);
		self.show_sent(result);
	}

	/// What the base decided about a record may have changed it here.
	fn after_sending(&mut self, result: Outcome<SendCounts>) -> Outcome<SendCounts> {
		let outcome = result?;
		let decided = matches!(&outcome, SendOutcome::Ready(counts) if counts.already_received > 0);
		if let (true, Some(entry)) = (decided, &mut self.entry) {
			entry.reload()?;
		}
		Ok(outcome)
	}

	fn show_sent(&mut self, result: Outcome<SendCounts>) {
		self.refresh_offline();
		if let Some(counts) = self.offline.receive(result, false) {
			self.offline.message =
				with_count("Records sent: {count}", counts.new + counts.changed);
		}
	}
}

pub fn offline_error(error: &DataError) -> String {
	match error {
		DataError::ServerNotReachable => {
			let wifi = tr("The base was not found on this Wi-Fi. Are both computers on the same Wi-Fi, and is the Receive window open there?");
			format!("{wifi}\n\n{}", not_found_hint())
		}
		DataError::GridTableMissing(grid) => {
			tr(DataError::GRID_TABLE_MISSING).replace("{grid}", grid)
		}
		_ => tr(&error.to_string()).into(),
	}
}

fn with_count(label: &str, count: usize) -> String {
	tr(label).replace("{count}", &count.to_string())
}

fn copy_dialog(ui: &mut egui::Ui, choice: &mut LocalCopy) -> record_import::Action {
	ui.heading(tr("Take a local copy"));
	ui.radio_value(choice, LocalCopy::FormOnly, tr("Form only"));
	ui.radio_value(choice, LocalCopy::FormAndRecords, tr("Form and records"));
	ui.horizontal(|ui| record_import::apply_buttons(ui, true, tr("Choose where to save…")))
		.inner
}

fn hours_dialog(ui: &mut egui::Ui, hours: &mut String, message: &str) -> record_import::Action {
	ui.heading(tr("Edit sending hours"));
	ui.label(tr("Leave blank to hide the sending hours."));
	ui.text_edit_singleline(hours);
	if !message.is_empty() {
		ui.label(message);
	}
	ui.horizontal(|ui| record_import::apply_buttons(ui, true, tr("Save"))).inner
}

fn update_dialog(ui: &mut egui::Ui) -> record_import::Action {
	ui.heading(tr("Update the local form"));
	ui.label(tr("Updating first makes a backup and keeps your records."));
	ui.horizontal(|ui| record_import::apply_buttons(ui, true, tr("Back up and update"))).inner
}

fn password_dialog(
	ui: &mut egui::Ui,
	password: &mut String,
	update: bool,
) -> record_import::Action {
	let (title, prompt, action) = if update {
		(
			"Update the local form",
			"Enter the server password to update the form.",
			"Back up and update",
		)
	} else {
		("Send to the base", "Enter the server password to preview the send.", "Preview")
	};
	ui.heading(tr(title));
	ui.label(tr(prompt));
	let field = ui.add(egui::TextEdit::singleline(password).password(true));
	if ui.memory(|m| m.focused().is_none()) {
		field.request_focus();
	}
	let enabled = !password.is_empty();
	if enabled && field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
		return record_import::Action::Apply;
	}
	ui.horizontal(|ui| record_import::apply_buttons(ui, enabled, tr(action))).inner
}

fn send_dialog(ui: &mut egui::Ui, preview: &SendPreview) -> record_import::Action {
	ui.heading(tr("Send to the base"));
	let counts = preview.counts();
	ui.strong(tr("New: {new} · Changed: {changed} · Conflicts: {conflicts}")
		.replace("{new}", &counts.new.to_string())
		.replace("{changed}", &counts.changed.to_string())
		.replace("{conflicts}", &counts.conflicts.to_string()));
	if counts.already_received != 0 {
		ui.label(with_count(
			"{count} records already received by the base",
			counts.already_received,
		));
	}
	ui.label(tr("Sending first makes a backup of this project."));
	let enabled = counts.new + counts.changed + counts.conflicts + counts.already_received != 0;
	ui.horizontal(|ui| record_import::apply_buttons(ui, enabled, tr("Back up and send"))).inner
}
