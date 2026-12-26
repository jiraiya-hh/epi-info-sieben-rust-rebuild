//! The file the base sends to clinics: the form and the way to the base in one.
//! A clinic opens it, says which clinic it is, and enters records.

use super::{tr, App, Dialog};
use crate::{base_setup, record_import};
use eframe::egui;
use epi_data::project::base::BaseAddress;
use epi_data::project::offline::WayToBase;
use std::path::Path;

pub(super) struct ClinicFile {
	base: BaseAddress,
	password: String,
	/// Clinics find the base from any network; None when they cannot.
	far: Option<bool>,
}

impl App {
	/// In the Share menu of a shared project: the file others work with.
	/// Only the base's own sign-in can make one.
	pub(crate) fn clinic_file_item(&mut self, ui: &mut egui::Ui) {
		let can = self.offline.review.can_manage;
		if ui.add_enabled(can, egui::Button::new(tr("Save a file for others…")))
			.on_hover_text(tr(
				"They open it in Enter, enter records, and send them here",
			))
			.clicked()
		{
			ui.close();
			self.ask_clinic_file(String::new());
		}
	}

	/// Ask for the clinic password, then where to save the file.
	pub(crate) fn ask_clinic_file(&mut self, password: String) {
		let Some(entry) = &self.entry else { return };
		self.offline.message = match entry.project.clinic_address() {
			Ok(Some(base)) => {
				let far = self.can_receive().then_some(true);
				let file = ClinicFile { base, password, far };
				self.offline.dialog = Some(Dialog::ClinicFile(file));
				String::new()
			}
			Ok(None) => tr(
				"This shared project was not set up as a base for other computers.",
			)
			.into(),
			Err(error) => tr(&error.to_string()).into(),
		};
	}

	pub(super) fn choose_clinic_file(&mut self, ctx: &egui::Context, file: ClinicFile) {
		if !self.save_current() {
			return;
		}
		let Some(entry) = &self.entry else { return };
		if !file.password.is_empty() {
			if let Err(error) = entry.project.check_clinic_password(&file.password) {
				self.offline.message = tr(&error.to_string()).into();
				self.offline.dialog = Some(Dialog::ClinicFile(file));
				return;
			}
		}
		self.offline.message.clear();
		let suggested = format!("{}-for-others.db", entry.form.name);
		self.offline.clinic_file = Some(file);
		self.files.show(
			ctx,
			"clinic-file",
			tr("Save a file for others"),
			epi_ui::files::start_dir(""),
			epi_ui::files::PROJECT,
			Some(&suggested),
		);
	}

	pub(crate) fn save_clinic_file(&mut self, path: &Path) {
		let Some(file) = self.offline.clinic_file.take() else { return };
		let far = file.far == Some(true);
		let saved = self.write_clinic_file(path, &file, far);
		let done = saved.is_ok();
		self.notice = Some(match saved {
			Ok(()) => tr("Saved: {file}. Send a copy of it to everyone who enters records. They open it in Enter.")
				.replace("{file}", &path.display().to_string()),
			Err(error) => tr(&error).into(),
		});
		if done && far && self.clinics.is_none() {
			self.receive_from_clinics(true);
		}
	}

	fn write_clinic_file(
		&self,
		path: &Path,
		file: &ClinicFile,
		far: bool,
	) -> Result<(), String> {
		let entry = self.entry.as_ref().ok_or("No project is open")?;
		let line = far.then(|| self.words_for_clinics()).transpose()?;
		let way = WayToBase {
			address: &file.base.address,
			password: &file.password,
			line: line.as_deref(),
		};
		let saved = entry.project.save_clinic_file(&entry.form.name, path, &way);
		saved.map_err(|e| super::offline_error(&e))
	}

	/// A clinic file just opened: ask which clinic this is, once.
	pub(crate) fn ask_clinic_name(&mut self) -> bool {
		let unnamed = self.offline.source.as_ref().is_some_and(|s| s.copy_name.is_empty());
		if unnamed {
			self.offline.dialog = Some(Dialog::Name(String::new()));
		}
		unnamed
	}

	pub(super) fn name_clinic(&mut self, name: String) {
		let Some(entry) = &self.entry else { return };
		if let Err(error) = entry.project.name_copy(&name) {
			self.offline.message = tr(&error.to_string()).into();
			self.offline.dialog = Some(Dialog::Name(name));
			return;
		}
		self.refresh_offline();
	}
}

pub(super) fn file_dialog(
	ui: &mut egui::Ui,
	file: &mut ClinicFile,
	message: &str,
) -> record_import::Action {
	ui.heading(tr("Save a file for others"));
	ui.add_space(8.0);
	ui.label(tr("One file for everyone. It holds this form and the way to this base. They open it in Enter, enter records, and click Send to the server."));
	ui.add_space(16.0);
	ui.horizontal(|ui| {
		ui.label(tr("Password for others"));
		ui.add(egui::TextEdit::singleline(&mut file.password).password(true));
	});
	ui.label(egui::RichText::new(tr("With the password in the file, nobody has to type it. But whoever has the file can then read this base: send it privately. Leave it empty, and each person types it when sending.")).small().weak());
	if !message.is_empty() {
		ui.add_space(8.0);
		ui.colored_label(ui.visuals().error_fg_color, message);
	}
	ui.add_space(16.0);
	if let Some(far) = &mut file.far {
		ui.radio_value(far, true, tr("They send from any network (on trial)"));
		ui.label(egui::RichText::new(tr("Both computers need the internet while records are sent, and this shared project must be open here and receiving. The records are encrypted on the way. If there is no direct way, they pass, still encrypted, through a public relay of the iroh project.")).small().weak());
		ui.add_space(8.0);
		ui.radio_value(
			far,
			false,
			tr("They are on this network or in the same Tailscale network"),
		);
	}
	let far = file.far == Some(true);
	if !far {
		ui.add_space(8.0);
		base_setup::show_address(ui, &file.base);
	}
	ui.add_space(16.0);
	let ready = far || file.base.has_network_address;
	ui.horizontal(|ui| record_import::apply_buttons(ui, ready, tr("Choose where to save…")))
		.inner
}

pub(super) fn name_dialog(ui: &mut egui::Ui, name: &mut String) -> record_import::Action {
	ui.heading(tr("What is the name of this place?"));
	ui.add_space(8.0);
	ui.label(tr("The base sees this name on the records you send. You type it once."));
	ui.add_space(8.0);
	let field = ui.text_edit_singleline(name);
	if ui.memory(|m| m.focused().is_none()) {
		field.request_focus();
	}
	ui.add_space(16.0);
	let ready = !name.trim().is_empty();
	if ready && field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
		return record_import::Action::Apply;
	}
	ui.horizontal(|ui| record_import::apply_buttons(ui, ready, tr("Save"))).inner
}
