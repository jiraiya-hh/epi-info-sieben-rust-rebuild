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
		if ui.add_enabled(can, egui::Button::new(tr("Address for others…")))
			.on_hover_text(tr(
				"For someone with a steady connection, who types straight into this project",
			))
			.clicked()
		{
			ui.close();
			self.ask_address();
		}
	}

	/// The open project's address for others, or why there is none.
	fn base_address(&mut self) -> Option<BaseAddress> {
		let entry = self.entry.as_ref()?;
		let (base, message) = match entry.project.clinic_address() {
			Ok(Some(base)) => (Some(base), String::new()),
			Ok(None) => {
				let why = "This shared project was not set up as a base for other computers.";
				(None, tr(why).into())
			}
			Err(error) => (None, tr(&error.to_string()).into()),
		};
		self.offline.message = message;
		base
	}

	fn ask_address(&mut self) {
		if let Some(base) = self.base_address() {
			self.offline.dialog = Some(Dialog::Address(base));
		}
	}

	/// Ask for the clinic password, then where to save the file.
	pub(crate) fn ask_clinic_file(&mut self, password: String) {
		if let Some(base) = self.base_address() {
			let file = ClinicFile { base, password };
			self.offline.dialog = Some(Dialog::ClinicFile(file));
		}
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
		let saved = self.write_clinic_file(path, &file);
		self.notice = Some(match saved {
			Ok(()) => tr("Saved: {file}. Send a copy of it to everyone who enters records. They open it in Enter.")
				.replace("{file}", &path.display().to_string()),
			Err(error) => tr(&error).into(),
		});
	}

	fn write_clinic_file(&self, path: &Path, file: &ClinicFile) -> Result<(), String> {
		let entry = self.entry.as_ref().ok_or("No project is open")?;
		let way = WayToBase { address: &file.base.address, password: &file.password };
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
	ui.label(tr("One file for everyone. It holds this form and the way to this base. They open it in Enter, enter records, and click Send to the base."));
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
	base_setup::show_address(ui, &mut file.base);
	ui.add_space(16.0);
	let ready = !file.base.ways.is_empty();
	ui.horizontal(|ui| record_import::apply_buttons(ui, ready, tr("Choose where to save…")))
		.inner
}

pub(super) fn address_dialog(ui: &mut egui::Ui, base: &mut BaseAddress) -> record_import::Action {
	ui.heading(tr("Address for others"));
	ui.add_space(8.0);
	ui.label(tr("In Enter, they open “Open a shared project on a server”, paste this address and type the password for others."));
	ui.add_space(16.0);
	base_setup::show_address(ui, base);
	ui.add_space(8.0);
	ui.label(egui::RichText::new(tr("The password for others is the one you chose when you set up the base. Sieben cannot show it again.")).small().weak());
	ui.add_space(16.0);
	match ui.button(tr("Close")).clicked() {
		true => record_import::Action::Cancel,
		false => record_import::Action::KeepOpen,
	}
}

pub(super) fn name_dialog(ui: &mut egui::Ui, name: &mut String) -> record_import::Action {
	ui.heading(tr("What is the name of this place?"));
	ui.add_space(8.0);
	ui.label(tr("The base sees this name on the records you send. You type it once."));
	ui.add_space(8.0);
	let field = ui.text_edit_singleline(name);
	let ready = !name.trim().is_empty();
	// before the field takes the cursor back, which forgets that it left
	if ready && field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
		return record_import::Action::Apply;
	}
	if ui.memory(|m| m.focused().is_none()) {
		field.request_focus();
	}
	ui.add_space(16.0);
	ui.horizontal(|ui| record_import::apply_buttons(ui, ready, tr("Save"))).inner
}
