//! The program being written: opening, saving and its recovery copy.

use super::*;

/// Keep credentials out of saved and recovery programs. READ and the other
/// file commands accept addresses in braces or double quotes.
pub(super) fn program_for_storage(program: &str) -> String {
	let mut saved = String::new();
	let mut rest = program;
	while let Some(start) = rest.find(['{', '"']) {
		let close = if rest.as_bytes()[start] == b'{' { '}' } else { '"' };
		saved.push_str(&rest[..=start]);
		rest = &rest[start + 1..];
		if !epi_data::db::is_url(rest) {
			continue;
		}
		let end = rest.find([close, '\r', '\n']).unwrap_or(rest.len());
		saved.push_str(&epi_data::postgres_security::stored_address(&rest[..end]));
		rest = &rest[end..];
	}
	saved.push_str(rest);
	saved
}

impl App {
	pub(super) fn base_dir(&self) -> PathBuf {
		let p = PathBuf::from(self.path.trim());
		match p.parent() {
			Some(d) if !self.path.trim().is_empty() && !d.as_os_str().is_empty() => {
				d.to_path_buf()
			}
			_ => std::env::current_dir().unwrap_or_default(),
		}
	}

	pub(super) fn open(&mut self) {
		match std::fs::read_to_string(self.path.trim()) {
			Ok(s) => {
				self.cleared = None;
				self.saved_program.clone_from(&s);
				self.program = s;
				self.last_full_run = None;
				self.status = format!("Opened {}", self.path.trim());
			}
			Err(e) => self.status = format!("Could not open {}: {e}", self.path.trim()),
		}
	}

	pub(super) fn save(&mut self) -> bool {
		if self.path.trim().is_empty() {
			self.status =
				"Type a file name (e.g. outbreak.pgm) in the box first.".into();
			return false;
		}
		match std::fs::write(self.path.trim(), program_for_storage(&self.program)) {
			Ok(()) => {
				self.status = format!("Saved {}", self.path.trim());
				self.saved_program.clone_from(&self.program);
				true
			}
			Err(e) => {
				self.status = format!("Could not save {}: {e}", self.path.trim());
				false
			}
		}
	}

	/// Typed work not yet saved to a file.
	pub(super) fn unsaved(&self) -> bool {
		self.program.trim() != self.saved_program.trim()
	}

	/// The recovery file: unsaved work is kept here as it is typed, so a
	/// crash or a hasty close loses nothing.
	pub(super) fn recovery_file() -> Option<PathBuf> {
		epi_ui::settings::dir().map(|d| d.join("analysis-unsaved.pgm7"))
	}

	pub(super) fn keeps_recovery(&self) -> bool {
		self.unsaved() && !self.program.trim().is_empty()
	}

	/// The text changed, or it was saved or given up ("Don't save") since the
	/// recovery file was written.
	pub(super) fn autosave_due(&self) -> bool {
		self.autosaved != self.program || (self.owns_recovery && !self.keeps_recovery())
	}

	/// Keep the recovery file in step with the editor (none when saved).
	pub(super) fn autosave(&mut self) {
		if cfg!(test) || self.shot.is_some() || !self.autosave_due() {
			return;
		}
		self.autosaved.clone_from(&self.program);
		let Some(file) = Self::recovery_file() else { return };
		if self.keeps_recovery() {
			if let Some(dir) = file.parent() {
				let made = std::fs::create_dir_all(dir);
				epi_data::files::report(
					"make the folder for the recovery copy",
					made,
				);
			}
			let written = std::fs::write(&file, program_for_storage(&self.program));
			self.owns_recovery = written.is_ok();
			if let Err(e) = written {
				self.status = format!("Could not keep a recovery copy: {e}. Save the program yourself.");
			}
		} else if std::mem::take(&mut self.owns_recovery) {
			epi_data::files::report(
				"remove the recovery copy",
				std::fs::remove_file(&file),
			);
		}
	}

	/// The program left unsaved last time, put back in the editor.
	pub(super) fn recover(&mut self) {
		let Some(text) = Self::recovery_file()
			.and_then(|f| std::fs::read_to_string(f).ok())
			.filter(|t| !t.trim().is_empty())
		else {
			return;
		};
		self.program = text;
		self.last_full_run = None;
		self.autosaved.clone_from(&self.program);
		self.owns_recovery = true;
		self.status =
			tr("Your unsaved program from last time is back. Save it, or Clear it.")
				.into();
	}

	/// Close asked: with unsaved work, ask first.
	pub(super) fn closing(&mut self, ctx: &egui::Context) {
		if self.shot.is_none()
			&& ctx.input(|i| i.viewport().close_requested())
			&& self.unsaved() && !self.program.trim().is_empty()
		{
			ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
			self.ask_close = true;
		}
		if !self.ask_close {
			return;
		}
		let mut answer = None;
		egui::Modal::new(egui::Id::unique("analysis-close")).show(ctx, |ui| {
			ui.heading(tr("Save changes to the program?"));
			ui.label(tr(
				"If you don't save, the program is gone when Analysis closes.",
			));
			ui.add_space(8.0);
			ui.horizontal(|ui| {
				if ui.button(tr("Save")).clicked() {
					answer = Some(1);
				}
				if ui.button(tr("Don't save")).clicked() {
					answer = Some(2);
				}
				if ui.button(tr("Cancel")).clicked()
					|| ui.input(|i| i.key_pressed(egui::Key::Escape))
				{
					answer = Some(0);
				}
			});
		});
		match answer {
			Some(1) => {
				self.ask_close = false;
				if self.path.trim().is_empty() {
					self.close_after_save = true;
					self.files.show(
						ctx,
						"save",
						"Save the program",
						epi_ui::files::start_dir(""),
						epi_ui::files::PROGRAM,
						Some("analysis.pgm"),
					);
				} else if self.save() {
					self.close_now(ctx);
				}
			}
			Some(2) => {
				self.ask_close = false;
				self.saved_program.clone_from(&self.program);
				self.autosave();
				self.close_now(ctx);
			}
			Some(_) => self.ask_close = false,
			None => {}
		}
	}

	pub(super) fn close_now(&mut self, ctx: &egui::Context) {
		self.saved_program.clone_from(&self.program);
		self.autosave();
		ctx.send_viewport_cmd(egui::ViewportCommand::Close);
	}

	/// The "Save as web page" box: an editable file name, Save / Cancel.
	pub(super) fn save_window(&mut self, ctx: &egui::Context) {
		let Some(mut written) = self.save_as.take() else { return };
		let (mut keep, mut save) = (true, false);
		egui::Window::new(tr("Save as web page"))
			.collapsible(false)
			.resizable(false)
			.min_width(520.0)
			.anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
			.show(ctx, |ui| {
				ui.label(tr(
					"File name (results, graphs and the program in one .html):",
				));
				let r = ui.add(egui::TextEdit::singleline(&mut written)
					.desired_width(500.0));
				if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
					save = true;
				}
				let file = output_file(&self.base_dir(), &written);
				ui.label(egui::RichText::new(format!(
					"Saves to {}",
					file.display()
				))
				.small()
				.weak());
				if file.exists() {
					ui.label(
						egui::RichText::new(tr("A file with this name exists and will be replaced."))
							.small()
							.color(ui.visuals().warn_fg_color),
					);
				}
				ui.add_space(6.0);
				ui.horizontal(|ui| {
					if ui.add_enabled(
						!written.trim().is_empty(),
						egui::Button::new("Save"),
					)
					.clicked()
					{
						save = true;
					}
					if ui.button(tr("Cancel")).clicked()
						|| ui.input(|i| i.key_pressed(egui::Key::Escape))
					{
						keep = false;
					}
				});
			});
		if save && !written.trim().is_empty() {
			keep = !self.save_output_to(&written); // stay open if it failed
		}
		if keep {
			self.save_as = Some(written);
		}
	}

	/// Insert text at the editor's cursor (or at the end); a command on a
	/// line of its own after the cursor's line. Returns the line it is on.
	pub(super) fn insert(&mut self, ctx: &egui::Context, text: &str, own_line: bool) -> usize {
		// a command added from a menu shows the program it went into
		ctx.data_mut(|d| d.insert_persisted(egui::Id::unique("program-folded"), false));
		let id = editor_id();
		let state = egui::text_edit::TextEditState::load(ctx, id);
		let at = state
			.as_ref()
			.and_then(|s| s.cursor.char_range())
			.map_or(self.program.chars().count(), |r| {
				r.primary.index.0.min(self.program.chars().count())
			});
		let mut byte =
			self.program.char_indices().nth(at).map_or(self.program.len(), |(b, _)| b);
		// a command goes after the cursor's line, never splitting a word
		if own_line {
			byte = self.program[byte..]
				.find('\n')
				.map_or(self.program.len(), |n| byte + n + 1);
		}
		let at = self.program[..byte].chars().count();
		let mut piece = text.to_string();
		if own_line {
			if byte > 0 && !self.program[..byte].ends_with('\n') {
				piece.insert(0, '\n');
			}
			piece.push('\n');
		}
		self.cleared = None;
		self.program.insert_str(byte, &piece);
		if let Some(mut s) = state {
			let new = at + piece.chars().count();
			s.cursor.set_char_range(Some(egui::text::CCursorRange::one(
				egui::text::CCursor::new(new),
			)));
			s.store(ctx, id);
		}
		ctx.memory_mut(|m| m.request_focus(id));
		let inside = piece.len() - piece.trim_start_matches('\n').len();
		self.program[..byte + inside].matches('\n').count() + 1
	}

	/// A new READ dialog starts from the last file read.
	pub(super) fn start_read_from_last(&mut self) {
		if let Some(Dialog::Read(r)) = &mut self.dialog {
			if r.path.is_empty() {
				r.path.clone_from(&self.last_read);
			}
		}
	}
}
