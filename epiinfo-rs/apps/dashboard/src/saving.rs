//! Saving the dashboard, and asking first when unsaved work would be lost.

use super::*;

/// What the person wants to do that would lose unsaved work.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Leaving {
	Close,
	/// Open another dashboard in place of this one.
	Open,
}

/// The answer to "Save changes to the dashboard?".
#[derive(Clone, Copy)]
pub(super) enum Answer {
	Save,
	DontSave,
	Cancel,
}

impl App {
	/// Would work be lost? Choosing the data is quickly done again, so only
	/// cards, defined variables and a filter count; so does no change the
	/// program makes by itself, such as finding a place for a card.
	pub(super) fn unsaved(&self) -> bool {
		let made = !self.dash.cards.is_empty()
			|| !self.dash.recodes.is_empty()
			|| !self.dash.filter.trim().is_empty();
		made && settled(&self.dash) != settled(&self.saved_dash)
	}

	/// The Save button. A dashboard not yet saved or opened as a file asks
	/// where to: the usual name may belong to an earlier dashboard.
	pub(super) fn save(&mut self, ctx: &egui::Context) {
		if self.named {
			self.save_file();
		} else {
			self.choose(ctx, "save");
		}
	}

	/// Write the dashboard to its file.
	pub(super) fn save_file(&mut self) {
		let p = epi_data::resolve(
			&std::env::current_dir().unwrap_or_default(),
			self.file.trim(),
		);
		self.status = match self.dash.save(&p) {
			Ok(()) => {
				self.named = true;
				self.saved_dash.clone_from(&self.dash);
				self.status_file = Some((p.clone(), StatusFile::Saved));
				format!("Saved to {} (it also runs in Analysis)", p.display())
			}
			Err(e) => {
				self.status_file = None;
				format!("Could not save {}: {e}", p.display())
			}
		};
	}

	/// A file was chosen in the Save window: save, then go on with what was
	/// waiting for it.
	pub(super) fn save_to(&mut self, ctx: &egui::Context, file: &std::path::Path) {
		self.file = file.with_extension("pgm").display().to_string();
		let next = self.after_save.take();
		self.save_file();
		if let Some(to) = next.filter(|_| !self.unsaved()) {
			self.go(ctx, to);
		}
	}

	/// Do it now, or ask first when work would be lost.
	pub(super) fn leave(&mut self, ctx: &egui::Context, to: Leaving) {
		if self.unsaved() {
			self.leaving = Some(to);
		} else {
			self.go(ctx, to);
		}
	}

	fn go(&mut self, ctx: &egui::Context, to: Leaving) {
		match to {
			Leaving::Close => {
				self.may_close = true;
				ctx.send_viewport_cmd(egui::ViewportCommand::Close);
			}
			Leaving::Open => self.choose(ctx, "open"),
		}
	}

	/// Hold the window open when closing it would lose work, and ask.
	pub(super) fn closing(&mut self, ctx: &egui::Context) {
		if self.shot.is_none()
			&& !self.may_close && ctx.input(|i| i.viewport().close_requested())
			&& self.unsaved()
		{
			ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
			self.leaving = Some(Leaving::Close);
		}
		if let Some(to) = self.leaving {
			if let Some(answer) = ask(ctx) {
				self.answer(ctx, to, answer);
			}
		}
	}

	/// Carry out the answer. When saving fails the dashboard stays open, and
	/// the status line says why.
	pub(super) fn answer(&mut self, ctx: &egui::Context, to: Leaving, answer: Answer) {
		self.leaving = None;
		match answer {
			Answer::Cancel => {}
			Answer::DontSave => self.go(ctx, to),
			Answer::Save if self.named => {
				self.save_file();
				if !self.unsaved() {
					self.go(ctx, to);
				}
			}
			Answer::Save => {
				self.choose(ctx, "save");
				self.after_save = Some(to);
			}
		}
	}
}

/// The dashboard with every card in the place it would be drawn.
fn settled(dash: &Dashboard) -> Dashboard {
	let mut dash = dash.clone();
	dash.place_cards();
	dash
}

/// The question itself; `None` until it is answered.
fn ask(ctx: &egui::Context) -> Option<Answer> {
	let mut answer = None;
	let shown = egui::Modal::new(egui::Id::unique("dashboard-save")).show(ctx, |ui| {
		ui.heading(tr("Save changes to the dashboard?"));
		ui.label(tr("If you don't save, the cards you made or changed are gone."));
		ui.add_space(8.0);
		ui.horizontal(|ui| {
			if ui.button(tr("Save")).clicked() {
				answer = Some(Answer::Save);
			}
			if ui.button(tr("Don't save")).clicked() {
				answer = Some(Answer::DontSave);
			}
			if ui.button(tr("Cancel")).clicked() {
				answer = Some(Answer::Cancel);
			}
		});
	});
	answer.or_else(|| shown.should_close().then_some(Answer::Cancel))
}
