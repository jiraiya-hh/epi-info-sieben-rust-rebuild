//! Saving before going on, and the questions asked when that cannot be done.

use super::*;

impl App {
	/// Leave the Form Designer's current field: save it if it changed.
	/// false: it cannot be saved yet (the designer says why); stay.
	pub(super) fn leave_design(&mut self) -> bool {
		match &mut self.entry {
			Some(e) if self.mode == Mode::Design => {
				design::leave(e, &mut self.designer)
			}
			_ => true,
		}
	}

	pub(super) fn save_current(&mut self) -> bool {
		if !self.cc_flush() {
			return false;
		}
		if let Some(e) = &mut self.entry {
			match e.save() {
				Ok(true) => {
					// an old "Not saved: …" is no longer true
					if self.status.starts_with("Not saved")
						|| self.status.starts_with("Could not save")
					{
						self.status.clear();
					}
					self.refresh_offline();
					return true;
				}
				Ok(false) => self.status = self.not_saved(),
				Err(err) => self.status = format!("Could not save: {err}"),
			}
			return false;
		}
		true
	}

	/// Run a move/save and report.
	pub(super) fn act(
		&mut self,
		what: &'static str,
		f: impl FnOnce(&mut Entry) -> Result<bool, epi_data::DataError>,
	) {
		// the field being typed in is finished first (its After block), as
		// Epi Info leaves the field before it saves or moves
		if !self.cc_flush() {
			return;
		}
		let Some(e) = &mut self.entry else { return };
		let changed = e.changed();
		self.status = match f(e) {
			Ok(true) => format!("{}. {}", tr(what), e.position_text()),
			Ok(false) => self.not_saved(),
			Err(err) => format!("Problem: {err}"),
		};
		if changed {
			self.refresh_offline();
		}
	}

	/// A new record starts at its first question, wherever the cursor was.
	pub(super) fn new_record(&mut self) {
		self.act("New record", |e| e.go(Position::New));
		let Some(e) = self.entry.as_ref().filter(|e| e.at == Position::New) else { return };
		let page = e.form.pages.get(e.page).map(|page| page.page_id);
		self.jump = e.form.fields.iter().position(|field| {
			Some(field.page_id) == page
				&& field.def.kind.has_data() && !field.def.read_only
		});
	}

	/// Ctrl+S. On an empty new record nothing is saved, and it says so.
	pub(super) fn save_key(&mut self) {
		let empty = |e: &Entry| e.at == Position::New && !e.changed();
		if self.entry.as_ref().is_some_and(empty) {
			self.status = tr("Nothing to save yet").into();
		} else {
			self.act("Saved", Entry::save);
		}
	}

	/// A save was refused: say which fields and why, and go to the first one
	/// (it may be on another page), so the form never just seems stuck.
	pub(super) fn not_saved(&mut self) -> String {
		let Some(e) = &self.entry else { return String::new() };
		let Some(&(first, _)) = e.errors.first() else {
			return "Not saved: fix the fields marked in red.".into();
		};
		self.jump = Some(first);
		let mut why: Vec<&str> = e.errors.iter().map(|(_, m)| m.as_str()).collect();
		let more = why.len().saturating_sub(3);
		why.truncate(3);
		let more = if more > 0 { format!(" (and {more} more)") } else { String::new() };
		format!("Not saved: {}{more}. Fix the field marked in red.", why.join("; "))
	}

	/// At the end of the bar, in plain words: saved, not saved yet, or the
	/// first field to fix (a click goes to it). The status line keeps the full
	/// summary. Without room, "saved" and "not saved yet" are left to the
	/// colour of Save: a new row would push the form down while someone types.
	pub(super) fn save_state(&mut self, ui: &mut egui::Ui, changed: bool) {
		let Some(e) = &self.entry else { return };
		match save_state_text(e, changed) {
			SaveState::Fix(i, text) => {
				let warn = epi_ui::fonts::palette(ui.visuals()).warn;
				if ui.add(egui::Button::new(egui::RichText::new(text).color(warn))
					.frame(false))
					.on_hover_text(tr("Go to the field"))
					.clicked()
				{
					self.jump = Some(i);
				}
			}
			SaveState::Plain(text) => {
				let label = egui::RichText::new(text).weak();
				let words = egui::WidgetText::from(label).into_galley(
					ui,
					Some(egui::TextWrapMode::Extend),
					f32::INFINITY,
					egui::TextStyle::Body,
				);
				if words.size().x < ui.available_size_before_wrap().x {
					ui.label(words);
				}
			}
			SaveState::None => {}
		}
	}

	/// Show the page of the field a failed save pointed to, cursor in it.
	pub(super) fn jump_to_problem(&mut self, ctx: &egui::Context) {
		let Some(i) = self.jump.take() else { return };
		let Some(e) = self.entry.as_mut() else { return };
		let Some(f) = e.form.fields.get(i) else { return };
		if let Some(pg) = e.form.pages.iter().position(|p| p.page_id == f.page_id) {
			e.page = pg;
		}
		ctx.memory_mut(|m| m.request_focus(field_id(i)));
	}

	/// Leaving a record that is not saved: Save, Don't save, or Cancel.
	pub(super) fn leave_window(&mut self, ctx: &egui::Context) {
		let Some(to) = self.leaving.clone() else { return };
		let where_to = match &to {
			Leave::Open(what, _) => format!("opening the {what}"),
			Leave::Design => "designing the form".to_string(),
		};
		let (mut save, mut drop, mut cancel) = (false, false, false);
		epi_ui::dialog(ctx, "This record is not saved", |ui| {
			ui.set_max_width(440.0);
			ui.label(format!("Save this record before {where_to}?"));
			if self.status.starts_with("Not saved")
				|| self.status.starts_with("Could not save")
			{
				ui.colored_label(ui.visuals().error_fg_color, &self.status);
			}
			ui.add_space(8.0);
			ui.horizontal(|ui| {
				save = ui.button(tr("Save")).clicked();
				drop = ui
					.button(tr("Don't save"))
					.on_hover_text("Leave the record as it was last saved")
					.clicked();
				cancel = ui.button(tr("Cancel")).clicked()
					|| ui.input(|i| i.key_pressed(egui::Key::Escape));
			});
		});
		if cancel {
			self.leaving = None;
			return;
		}
		if save && !self.save_current() {
			return; // the window stays and shows why
		}
		if drop {
			if let Some(e) = &mut self.entry {
				let at = e.at;
				if let Err(err) = e.show_record(at) {
					self.status = format!("Problem: {err}");
				}
			}
		}
		if save || drop {
			self.leaving = None;
			match to {
				Leave::Open(what, extra) => self.launch_in(&what, &extra),
				Leave::Design => {
					if !self.start_form_leave(form_after::Destination::Design) {
						self.mode = Mode::Design;
						self.reload_entry();
					}
				}
			}
		}
	}

	/// The confirmation box for a permanent removal.
	pub(super) fn confirm_window(&mut self, ctx: &egui::Context) {
		let Some(c) = self.confirm.clone() else { return };
		let (mut yes, mut no) = (false, false);
		let unsaved = matches!(c, Confirm::Unsaved(_));
		epi_ui::dialog(ctx, if unsaved { "Not saved" } else { "Delete for good?" }, |ui| {
			ui.set_max_width(420.0);
			ui.label(c.text());
			ui.add_space(8.0);
			ui.horizontal(|ui| {
				if ui.button(egui::RichText::new(if unsaved {
					"Close without saving"
				} else {
					"Delete for good"
				})
				.color(ui.visuals().error_fg_color))
					.clicked()
				{
					yes = true;
				}
				if ui.button(if unsaved { "Keep editing" } else { "Cancel" })
					.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape))
				{
					no = true;
				}
			});
		});
		if no {
			self.confirm = None;
		}
		if !yes {
			return;
		}
		self.confirm = None;
		if unsaved {
			// the person chose to lose the edit: forget it and close
			self.designer.original = None;
			self.designer.open(design::Draft::new_field());
			ctx.send_viewport_cmd(egui::ViewportCommand::Close);
			return;
		}
		let Some(e) = &mut self.entry else { return };
		let form_def = e.form.clone();
		let result = match &c {
			Confirm::Record => match e.at {
				Position::Record(i) => {
					let g = e.records[i].global_id.clone();
					e.project
						.purge_record(&form_def, &g)
						.map(|_| "Record removed for good".to_string())
				}
				Position::New => Ok(String::new()),
			},
			Confirm::AllDeleted(_) => e
				.project
				.purge_deleted(&form_def)
				.map(|n| format!("{n} deleted record(s) removed for good")),
			Confirm::FieldData(id, name, _) => {
				e.project.delete_field_and_data(&form_def, *id).map(|_| {
					self.designer.open(design::Draft::new_field());
					format!("Field {name} and its data removed")
				})
			}
			Confirm::Form(_) => e
				.project
				.delete_form(&form_def)
				.map(|_| format!("Form {} removed", form_def.name)),
			Confirm::Unsaved(_) => Ok(String::new()),
		};
		match result {
			Ok(m) => {
				self.status = m.clone();
				self.designer.message = m;
				if matches!(c, Confirm::Form(_)) {
					// open another form of the project, if any
					self.open_project(None);
				} else {
					self.reload_entry();
				}
			}
			Err(err) => self.status = format!("Problem: {err}"),
		}
	}

	/// Closing saves the field being designed, as moving on does; if it cannot
	/// be saved, ask before losing it. Open Check Code asks its own question.
	pub(super) fn close_requested(&mut self, ctx: &egui::Context) {
		if self.form_closed || self.form_leave.is_some() {
			return;
		}
		let check_code_unsaved = self.mode == Mode::Design
			&& self.designer.check_code.as_ref().is_some_and(|editor| editor.changed());
		if ctx.input(|i| i.viewport().close_requested()) && check_code_unsaved {
			ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
			if let Some(editor) = &mut self.designer.check_code {
				editor.ask_close = true;
			}
		}
		if !ctx.input(|i| i.viewport().close_requested()) || check_code_unsaved {
			return;
		}
		if self.confirm.is_some() || !self.save_current() {
			ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
		} else if self.start_form_leave(form_after::Destination::Window)
			|| !self.leave_design()
		{
			ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
			if self.form_leave.is_some() {
				return;
			}
			let why = self
				.designer
				.message
				.trim_start_matches("Not saved yet: ")
				.split(". Finish it")
				.next()
				.unwrap_or_default()
				.to_string();
			self.confirm = Some(Confirm::Unsaved(why));
		}
	}
}
