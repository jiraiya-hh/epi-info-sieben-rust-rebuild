//! When the base computer is lost. The base chooses words when it saves a
//! form file; with that file and the words, another computer is the base; and
//! the others send all their records again.

use super::{offline_error, tr, with_count, words, App, Dialog};
use crate::record_import::Action;
use eframe::egui;
use epi_data::project::offline::{long_enough, new_base};
use std::path::Path;

/// Whom the form file is for.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum For {
	Computers,
	Phones,
}

/// At the base: the words that open the spare.
pub(super) struct Choose {
	words: String,
	to: For,
	/// Another password, in place of the one they had.
	again: bool,
	message: String,
}

/// At another computer: become the base.
pub(super) struct Become {
	spare: String,
	words: String,
	from_phone: bool,
	message: String,
}

#[cfg(test)]
impl Become {
	pub(super) fn typed(spare: String, words: &str) -> Become {
		Become { spare, words: words.into(), from_phone: false, message: String::new() }
	}
}

impl App {
	/// The words first, once; then where to save the form file.
	pub(crate) fn ask_form_file_for(&mut self, ctx: &egui::Context, to: For) {
		let Some(entry) = &self.entry else { return };
		match entry.project.base_password_made() {
			// the forms on a server have their own way back: its backups
			Ok(None) if !entry.project.is_shared() => self.choose_words(to, false),
			Ok(_) => self.save_for(ctx, to),
			Err(why) => self.notice = Some(offline_error(&why)),
		}
	}

	pub(crate) fn choose_words(&mut self, to: For, again: bool) {
		match words::five() {
			Ok(words) => {
				let choose = Choose { words, to, again, message: String::new() };
				self.offline.dialog = Some(Dialog::Choose(choose));
			}
			Err(why) => self.notice = Some(why),
		}
	}

	fn save_for(&mut self, ctx: &egui::Context, to: For) {
		match to {
			For::Computers => self.ask_form_file(ctx),
			For::Phones => self.ask_phone_form(ctx),
		}
	}

	pub(super) fn words_chosen(&mut self, ctx: &egui::Context, mut choose: Choose) {
		let Some(entry) = &self.entry else { return };
		// empty: they do not want a spare
		if !choose.words.trim().is_empty() {
			if let Err(why) = entry.project.set_base_password(&choose.words) {
				choose.message = offline_error(&why);
				self.offline.dialog = Some(Dialog::Choose(choose));
				return;
			}
		}
		self.save_for(ctx, choose.to);
	}

	/// In the Share menu of a copy.
	pub(crate) fn lost_base_items(&mut self, ui: &mut egui::Ui) {
		if !self.offline.by_file {
			return;
		}
		ui.separator();
		if ui.button(tr("Send everything again…"))
			.on_hover_text(tr("When the base lost its records and asks for them"))
			.clicked()
		{
			ui.close();
			if !self.ask_clinic_name() && self.save_current() {
				self.offline.dialog = Some(Dialog::SendAgain);
			}
		}
		let Some(entry) = &self.entry else { return };
		if ui.button(tr("Make this computer the base…"))
			.on_hover_text(tr(
				"When the base computer is lost, and you have its password",
			))
			.clicked()
		{
			ui.close();
			match entry.project.spare() {
				Ok(Some(spare)) => self.ask_to_become(spare, false),
				Ok(None) => self.notice = Some(tr("This file has no spare of the base. Ask for a newer form file, or for a backup of the base's project.").into()),
				Err(why) => self.notice = Some(offline_error(&why)),
			}
		}
	}

	pub(super) fn ask_to_become(&mut self, spare: String, from_phone: bool) {
		let message = String::new();
		let become_base = Become { spare, words: String::new(), from_phone, message };
		self.offline.dialog = Some(Dialog::Become(become_base));
	}

	pub(super) fn choose_new_base(&mut self, ctx: &egui::Context, become_base: Become) {
		self.offline.becoming = Some(become_base);
		self.files.show(
			ctx,
			"new-base",
			tr("Where to save the base's project"),
			epi_ui::files::start_dir(""),
			epi_ui::files::PROJECT,
			Some("base.db"),
		);
	}

	pub(crate) fn make_new_base(&mut self, to: &Path) {
		let Some(mut become_base) = self.offline.becoming.take() else { return };
		match new_base(&become_base.spare, &become_base.words, to) {
			Ok(project) => {
				drop(project);
				self.path = to.display().to_string();
				self.open_project(None);
				self.notice = Some(tr("This computer is the base now. It has no records yet. In each copy, also your own, choose Share, then Send everything again…. Open the files here with Open a received file….").into());
			}
			Err(why) => {
				become_base.message = offline_error(&why);
				self.offline.dialog = Some(Dialog::Become(become_base));
			}
		}
	}

	pub(super) fn send_again(&mut self, ctx: &egui::Context) {
		let Some(entry) = &self.entry else { return };
		let again = entry.project.send_all_again();
		self.refresh_offline();
		match again {
			Ok(0) => {
				self.notice = Some(tr("There are no records here to send.").into())
			}
			Ok(count) => {
				self.offline.message =
					with_count("Waiting to be sent again: {count}", count);
				self.ask_records_file(ctx);
			}
			Err(why) => self.notice = Some(offline_error(&why)),
		}
	}
}

pub(super) fn choose_dialog(ui: &mut egui::Ui, choose: &mut Choose) -> Action {
	ui.heading(tr("If this computer breaks one day"));
	ui.add_space(8.0);
	ui.label(tr("The form file can carry a locked spare of this base. With the file and this password, another computer can go on in its place."));
	ui.add_space(12.0);
	ui.add(egui::TextEdit::singleline(&mut choose.words)
		.desired_width(f32::INFINITY)
		.font(egui::TextStyle::Monospace));
	let ready = long_enough(&choose.words);
	if !ready {
		ui.colored_label(ui.visuals().error_fg_color, tr("Use 12 letters or more."));
	}
	ui.add_space(8.0);
	ui.strong(tr("Write the password on paper now. Keep the paper away from this computer."));
	ui.label(tr("Sieben cannot show it again. Do not send it with the form file."));
	message(ui, &choose.message);
	ui.add_space(16.0);
	let mut action = Action::KeepOpen;
	ui.horizontal(|ui| {
		let written = egui::Button::new(tr("I wrote it down"));
		if ui.add_enabled(ready, written).clicked() {
			action = Action::Apply;
		}
		let without =
			tr("Then only a backup of the project helps when this computer breaks.");
		if !choose.again
			&& ui.button(tr("Without a spare")).on_hover_text(without).clicked()
		{
			choose.words.clear();
			action = Action::Apply;
		}
		if ui.button(tr("Cancel")).clicked() {
			action = Action::Cancel;
		}
	});
	action
}

pub(super) fn become_dialog(ui: &mut egui::Ui, become_base: &mut Become) -> Action {
	ui.heading(tr("Make this computer the base"));
	ui.add_space(8.0);
	if become_base.from_phone {
		ui.label(tr("This is a form file for phones. A phone opens it with the app EpiInfoSieben Collect."));
		ui.add_space(8.0);
	}
	ui.label(tr("Is the base computer lost? Type the password that was written down there. This computer then collects the records."));
	ui.add_space(12.0);
	let field = ui.add(egui::TextEdit::singleline(&mut become_base.words)
		.desired_width(f32::INFINITY)
		.hint_text(tr("The password from the paper")));
	let ready = long_enough(&become_base.words);
	if ready && field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
		return Action::Apply;
	}
	if ui.memory(|m| m.focused().is_none()) {
		field.request_focus();
	}
	message(ui, &become_base.message);
	ui.add_space(8.0);
	ui.label(egui::RichText::new(tr("Is the old base still working? Then cancel: two bases would each have only a part of the records.")).small().weak());
	ui.add_space(16.0);
	ui.horizontal(|ui| {
		crate::record_import::apply_buttons(ui, ready, tr("Choose where to save…"))
	})
	.inner
}

pub(super) fn again_dialog(ui: &mut egui::Ui) -> Action {
	ui.heading(tr("Send everything again"));
	ui.add_space(8.0);
	ui.label(tr("Only when the base asks for it, because it lost its records. All records on this computer then wait to be sent. Nothing here is changed."));
	ui.add_space(16.0);
	ui.horizontal(|ui| {
		crate::record_import::apply_buttons(ui, true, tr("Send everything again"))
	})
	.inner
}

fn message(ui: &mut egui::Ui, text: &str) {
	if !text.is_empty() {
		ui.add_space(8.0);
		ui.colored_label(ui.visuals().error_fg_color, text);
	}
}
