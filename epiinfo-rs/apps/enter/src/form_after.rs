//! Finish a form's check code before carrying out the move that closed it.

use super::*;
use checkcode::{Scope, When};

/// Where to go once Form After is done.
pub(super) enum Destination {
	Window,
	Project(Box<projects::OpenProject>),
	Back,
	Design,
}

impl Destination {
	/// Closing the window or the project also closes the forms this one was
	/// opened from; their After blocks run too.
	fn closes_parents(&self) -> bool {
		matches!(self, Self::Window | Self::Project(_))
	}
}

/// Work that waits until the next project is open.
type AfterOpening = Box<dyn FnOnce(&mut App)>;

/// A close in progress, kept while check code waits for an answer.
pub(super) struct Closing {
	to: Destination,
	/// Field changes are visible inside the block, including after a DIALOG.
	/// Restore the record when the block ends. The save has already happened.
	before: Option<Vec<String>>,
	/// GLOBAL values gathered from the forms closed so far, for their parents.
	globals: Vec<(String, String)>,
	after_opening: Option<AfterOpening>,
}

impl Closing {
	/// Keep the form's GLOBAL values, also those the form that opened it does
	/// not declare: a form further out may.
	fn gather_globals(&mut self, e: &Entry) {
		for (name, value) in e.globals() {
			let known = self
				.globals
				.iter_mut()
				.find(|(n, _)| n.eq_ignore_ascii_case(&name));
			match known {
				Some(slot) => slot.1 = value,
				None => self.globals.push((name, value)),
			}
		}
	}
}

/// Check whether the form has an After block of its own.
pub(super) fn has_after(entry: &Entry) -> bool {
	entry.cc.blocks.iter().any(|b| b.scope == Scope::Form && b.when == When::After)
}

impl App {
	/// Use the close screen only if a form being left has Form After.
	pub(super) fn needs_form_after(&self, parents: bool) -> bool {
		self.mode == Mode::Enter
			&& (self.entry.as_ref().is_some_and(has_after)
				|| parents && self.trail.iter().any(|b| b.has_after))
	}

	/// The caller has finished saving or the user has chosen to discard edits.
	pub(super) fn start_form_leave(&mut self, to: Destination) -> bool {
		if self.form_leave.is_some() {
			return true;
		}
		if !self.needs_form_after(to.closes_parents()) {
			return false;
		}
		self.form_leave = Some(Closing {
			to,
			before: None,
			globals: Vec::new(),
			after_opening: None,
		});
		self.cc_focus = None;
		self.cc_goto = None;
		true
	}

	/// Some callers have work that needs the newly opened project.
	pub(super) fn after_project_open(&mut self, finish: impl FnOnce(&mut App) + 'static) {
		if let Some(closing) = &mut self.form_leave {
			closing.after_opening = Some(Box::new(finish));
		} else {
			finish(self);
		}
	}

	/// The normal editors stay out of the way while close dialogs are up.
	pub(super) fn form_leave_screen(&mut self, ctx: &egui::Context) -> bool {
		let Some(mut closing) = self.form_leave.take() else { return false };
		if ctx.input(|i| i.viewport().close_requested()) {
			ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
		}
		loop {
			if self.form_leave_messages(ctx) {
				self.form_leave = Some(closing);
				break;
			}
			if let Some(e) = &mut self.entry {
				if let Some(before) = closing.before.take() {
					e.buf = before;
				} else if has_after(e) {
					closing.before = Some(e.buf.clone());
					e.cc_run(&Scope::Form, When::After);
					continue;
				}
				closing.gather_globals(e);
			}
			if closing.to.closes_parents() && self.trail.iter().any(|b| b.has_after) {
				self.return_to_parent(&closing.globals);
			} else {
				self.finish_form_leave(ctx, closing);
				break;
			}
		}
		true
	}

	/// Show messages and questions while keeping navigation out of the close.
	fn form_leave_messages(&mut self, ctx: &egui::Context) -> bool {
		if let Some(e) = &mut self.entry {
			if !e.cc_out.launches.is_empty() || self.running.is_some() {
				// The existing launch and wait screens run before this one.
				ctx.request_repaint();
				return true;
			}
			let out = &mut e.cc_out;
			out.quit = false;
			out.goto = None;
			out.goto_form = None;
			out.new_record = false;
			out.save_record = false;
			out.auto_search = None;
			if !out.problems.is_empty() {
				out.dialogs.push((
					tr("Check code error").into(),
					std::mem::take(&mut out.problems).join("\n"),
				));
			}
		}
		self.cc_apply(ctx);
		if self.cc_dialogs.is_empty()
			&& !self.entry.as_ref().is_some_and(|e| e.cc_out.pending.is_some())
		{
			return false;
		}
		if self.cc_dialogs.is_empty() {
			self.cc_ask_window(ctx);
		} else {
			self.cc_dialog_window(ctx);
		}
		true
	}

	/// Carry out the move the user asked for once check code is done.
	fn finish_form_leave(&mut self, ctx: &egui::Context, closing: Closing) {
		match closing.to {
			Destination::Window => {
				self.form_closed = true;
				ctx.send_viewport_cmd(egui::ViewportCommand::Close);
			}
			Destination::Project(opened) => {
				self.install_project(*opened);
				// The old Form After may have saved permanent values since this form was read.
				if let Some(e) = &mut self.entry {
					e.load_permanent_values();
				}
				if let Some(finish) = closing.after_opening {
					finish(self);
				}
			}
			Destination::Back => self.return_to_parent(&closing.globals),
			Destination::Design => {
				self.mode = Mode::Design;
				self.reload_entry();
			}
		}
		self.cc_key = None;
		self.cc_wait = None;
		self.cc_choice = None;
		ctx.memory_mut(|m| m.stop_text_input());
		ctx.request_repaint();
	}
}
