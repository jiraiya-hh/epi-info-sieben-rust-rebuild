//! What a form's check code asks of the window: messages, questions, moves and programs to run.

use super::*;

impl App {
	/// Epi Info's check code: run the blocks for what happened since the
	/// last frame (a form, record or page opened; the cursor left a field;
	/// a box or list was chosen), then do what they asked. A message is
	/// modal: nothing runs until OK, and then the GOTO that came with it.
	/// What happened is remembered before the blocks' wishes are carried
	/// out, because those may pause for a match or an external program.
	pub(super) fn cc_events(&mut self, ctx: &egui::Context) {
		let entering = self.cc_entering();
		let Some(e) = self.entry.as_mut().filter(|e| entering && !e.cc.blocks.is_empty())
		else {
			self.cc_focus = None;
			return;
		};
		if self.form_leave.is_some() || !self.cc_dialogs.is_empty() {
			return;
		}
		if let Some(t) = self.cc_goto.take() {
			e.cc_out.goto = Some(t);
		}
		let prev = self.cc_key;
		// `opened` is a fresh number for each Entry, so a change of form or
		// project shows here
		let form_changed = self.cc_form_seen != Some(e.opened);
		let record_changed = form_changed || prev.is_none_or(|k| k.0 != e.shown);
		let n = e.form.fields.len();
		let focused = ctx.memory(|m| m.focused());
		let now = focused.and_then(|f| (0..n).find(|&i| field_id(i) == f));
		if record_changed {
			self.cc_focus = None;
			self.cc_wait = None;
			if let Some(note) = cc_new_record(e, form_changed) {
				self.status = note;
			}
		} else {
			let left = self.cc_focus.filter(|&a| Some(a) != now && a < n);
			let chosen = self.cc_choice.take().filter(|&i| i < n);
			let entered = now.filter(|&b| Some(b) != self.cc_focus);
			cc_moved(e, prev.map(|k| k.1), left, chosen, entered);
		}
		self.cc_key = Some((e.shown, e.page));
		self.cc_form_seen = Some(e.opened);
		self.cc_follow_cursor(now);
		self.cc_apply(ctx);
	}

	/// Is a record being entered? Find, a confirmation or the list of
	/// duplicates only cover the record for a while: coming back is not a new
	/// record, so nothing runs again.
	fn cc_entering(&self) -> bool {
		self.mode == Mode::Enter
			&& self.find.is_none()
			&& self.confirm.is_none()
			&& self.duplicates.is_empty()
	}

	/// Remember which field has the cursor. After a GOTO, the field counts
	/// only once the cursor is really in it.
	fn cc_follow_cursor(&mut self, now: Option<usize>) {
		if self.cc_wait.is_some() && self.cc_wait != now {
			self.cc_focus = None;
			return;
		}
		self.cc_wait = None;
		self.cc_focus = now;
	}

	/// Do what the check code asked for: messages, sounds, searches,
	/// GOTO, saving, a new record or another form.
	pub(super) fn cc_apply(&mut self, ctx: &egui::Context) {
		use checkcode::{Scope, When};
		let Some(e) = self.entry.as_mut() else { return };
		// what the blocks asked for
		if !e.cc_out.launches.is_empty() {
			self.cc_focus = None;
			return;
		}
		let mut out = std::mem::take(&mut e.cc_out);
		// a DIALOG question stays with the record until it is answered
		e.cc_out.pending = out.pending.take();
		if std::mem::take(&mut out.quit) {
			// QUIT closes the form as the window's close does: saved first
			ctx.send_viewport_cmd(egui::ViewportCommand::Close);
		}
		if std::mem::take(&mut out.beep) {
			if let Err(err) = epi_analysis::desktop::beep() {
				out.notes.push(format!("BEEP: {err}"));
			}
		}
		if let Some(args) = out.auto_search.take() {
			match find::duplicates(e, &args) {
				Ok(hits) if !hits.is_empty() => {
					self.duplicates = hits;
					e.cc_out = out;
					self.cc_focus = None;
					return;
				}
				Err(err) => out.problems.push(err),
				_ => {}
			}
		}
		if !out.dialogs.is_empty() {
			self.cc_dialog_frame = ctx.cumulative_frame_nr();
			// the field was left; its After has run. Where to go next waits
			// for OK, so acknowledging does not leave the field again
			self.cc_focus = None;
			ctx.memory_mut(|m| m.stop_text_input());
		}
		self.cc_dialogs.extend(out.dialogs);
		let goto = if self.cc_dialogs.is_empty() {
			out.goto
		} else {
			self.cc_goto = out.goto.or(self.cc_goto.take());
			None
		};
		if let Some(p) = out.problems.first().or(out.notes.first()) {
			self.status = format!("Check code: {p}");
		}
		if let Some(t) = goto {
			let (field, target_page) = goto_target(e, &t);
			// another page: leave this one and enter that one, as moving does
			if let Some(pg) = target_page.filter(|&pg| pg != e.page) {
				e.cc_run(&Scope::Page(page_name(e, e.page)), When::After);
				e.page = pg;
				e.cc_run(&Scope::Page(page_name(e, pg)), When::Before);
				if !e.cc_out.dialogs.is_empty() {
					self.cc_dialog_frame = ctx.cumulative_frame_nr();
				}
				self.cc_dialogs.append(&mut e.cc_out.dialogs);
				ctx.request_repaint();
			}
			if let Some(i) = field {
				ctx.memory_mut(|m| m.request_focus(field_id(i)));
				self.cc_focus = None;
				self.cc_wait = Some(i);
			}
		}
		self.cc_choice = None;
		self.cc_key = Some((e.shown, e.page));
		if !self.cc_dialogs.is_empty() {
			e.cc_out.new_record |= out.new_record;
			e.cc_out.save_record |= out.save_record;
			if out.goto_form.is_some() {
				e.cc_out.goto_form = out.goto_form;
			}
			return;
		}
		if out.save_record {
			self.act("Saved", Entry::save);
		}
		if out.new_record {
			self.act("New record", |e| e.go(Position::New));
		}
		if let Some(f) = out.goto_form {
			if self.forms.iter().any(|x| x.eq_ignore_ascii_case(&f)) {
				self.open_project(Some(&f));
			} else {
				self.status =
					format!("Check code: no form called {f} in this project");
			}
		}
	}

	/// Run the After block of the field with the cursor, now (before a
	/// save or a move). false: the block asked to stay (a message or a
	/// GOTO), so the save or move waits.
	pub(super) fn cc_flush(&mut self) -> bool {
		if !self.duplicates.is_empty()
			|| !self.cc_dialogs.is_empty()
			|| self.cc_goto.is_some()
		{
			return false;
		}
		if self.entry.as_ref().is_some_and(|e| {
			!e.cc_out.dialogs.is_empty()
				|| e.cc_out.goto.is_some() || !e.cc_out.launches.is_empty()
				|| e.cc_out.auto_search.is_some()
		}) {
			return false;
		}
		let Some(a) = self.cc_focus.take() else { return true };
		let Some(e) = self.entry.as_mut().filter(|e| {
			self.mode == Mode::Enter
				&& !e.cc.blocks.is_empty() && a < e.form.fields.len()
		}) else {
			return true;
		};
		e.cc_run(
			&checkcode::Scope::Field(e.form.fields[a].def.name.clone()),
			checkcode::When::After,
		);
		if let Some(args) = e.cc_out.auto_search.take() {
			match find::duplicates(e, &args) {
				Ok(hits) => self.duplicates = hits,
				Err(err) => e.cc_out.problems.push(err),
			}
		}
		let stay = !self.duplicates.is_empty()
			|| !e.cc_out.dialogs.is_empty()
			|| e.cc_out.goto.is_some()
			|| !e.cc_out.launches.is_empty();
		if stay {
			// shown and acted on by the next frame's events
			self.status = "Check the message, then try again.".into();
		}
		!stay
	}

	/// A check-code DIALOG question (after any messages): the answer goes in
	/// its field or variable and the rest of the block runs.
	pub(super) fn cc_ask_window(&mut self, ctx: &egui::Context) {
		if !self.cc_dialogs.is_empty() {
			return;
		}
		let Some(ask) = self
			.entry
			.as_ref()
			.and_then(|e| e.cc_out.pending.as_ref())
			.map(|p| p.ask.clone())
		else {
			return;
		};
		use checkcode::AskKind;
		let mut done: Option<Option<String>> = None;
		let mut problem = String::new();
		// a typed answer: Enter pressed in the box, and the answer if valid
		let (mut typed, mut answer): (Option<bool>, Option<String>) = (None, None);
		egui::Modal::new(egui::Id::unique("check-code-question")).show(ctx, |ui| {
			ui.set_max_width(420.0);
			ui.heading(if ask.title.is_empty() { "Question" } else { &ask.title });
			ui.label(&ask.prompt);
			ui.add_space(8.0);
			match &ask.kind {
				AskKind::YesNo => {
					let yes_no = ["Yes".to_string(), "No".to_string()];
					if let Some(v) = ui
						.horizontal(|ui| choice_buttons(ui, &yes_no))
						.inner
					{
						done = Some(Some(v));
					}
				}
				AskKind::Choice(items) => {
					if let Some(v) = choice_buttons(ui, items) {
						done = Some(Some(v));
					}
				}
				kind => {
					let r = ui.text_edit_singleline(&mut self.cc_answer);
					r.request_focus();
					typed = Some(r.lost_focus()
						&& ui.input(|i| i.key_pressed(egui::Key::Enter)));
					let text = self.cc_answer.trim().to_string();
					match answer_problem(kind, &text) {
						Some(p) => problem = p.into(),
						None => answer = Some(text),
					}
				}
			}
			if !problem.is_empty() {
				ui.colored_label(ui.visuals().error_fg_color, &problem);
			}
			ui.add_space(4.0);
			// OK and Cancel side by side, OK first
			ui.horizontal(|ui| {
				let ok = typed.is_some_and(|enter| {
					ui.button(tr("OK")).clicked() || enter
				});
				if ok && answer.is_some() {
					done = Some(answer.take());
				}
				if ui.button(tr("Cancel")).clicked() {
					done = Some(None);
				}
			});
			if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
				done = Some(None);
			}
		});
		if let Some(answer) = done {
			self.cc_answer.clear();
			if let Some(e) = &mut self.entry {
				e.cc_answer(answer);
			}
			ctx.request_repaint();
		}
	}

	/// Check code's DIALOG messages, one at a time.
	pub(super) fn cc_dialog_window(&mut self, ctx: &egui::Context) {
		let Some((title, text)) = self.cc_dialogs.first().cloned() else { return };
		let mut ok = false;
		egui::Modal::new(egui::Id::unique("check-code-dialog")).show(ctx, |ui| {
			ui.set_max_width(420.0);
			ui.heading(if title.is_empty() { "Message" } else { &title });
			ui.label(text);
			ui.add_space(8.0);
			// the key that brought the message up does not close it
			let fresh = ctx.cumulative_frame_nr() <= self.cc_dialog_frame;
			ok = ui.button(tr("OK")).clicked()
				|| (!fresh
					&& ui.input(|i| {
						i.key_pressed(egui::Key::Enter)
							|| i.key_pressed(egui::Key::Escape)
					}));
		});
		if ok {
			self.cc_dialogs.remove(0);
			self.cc_dialog_frame = ctx.cumulative_frame_nr();
			ctx.request_repaint();
		}
	}
}

/// Check code for a record just shown: Form Before (a newly opened form),
/// Record Before, Page Before. Returns a note when some code is skipped.
pub(super) fn cc_new_record(e: &mut Entry, form_changed: bool) -> Option<String> {
	use checkcode::{Scope, When};
	e.cc_reset();
	let mut note = None;
	if form_changed {
		e.cc_run(&Scope::Form, When::Before);
		let skipped = e.cc.skipped();
		if !skipped.is_empty() {
			note = Some(format!(
				"This form's check code runs here, except: {}.",
				skipped.join(", ")
			));
		}
	}
	let fresh = e.at == Position::New && !e.changed();
	e.cc_run(&Scope::Record, When::Before);
	e.cc_run(&Scope::Page(page_name(e, e.page)), When::Before);
	if fresh {
		// starting values, as defaults: not typing
		e.saved = e.buf.clone();
	}
	note
}

/// Check code while moving within a record, in Epi Info's order: page
/// changed, field left, box/option/list chosen, field entered.
pub(super) fn cc_moved(
	e: &mut Entry,
	prev_page: Option<usize>,
	left: Option<usize>,
	chosen: Option<usize>,
	entered: Option<usize>,
) {
	use checkcode::{Scope, When};
	if let Some(k) = prev_page.filter(|&k| k != e.page) {
		e.cc_run(&Scope::Page(page_name(e, k)), When::After);
		e.cc_run(&Scope::Page(page_name(e, e.page)), When::Before);
	}
	// the cursor left a field
	if let Some(a) = left {
		e.cc_run(&Scope::Field(e.form.fields[a].def.name.clone()), When::After);
	}
	// a box, option or list chosen
	if let Some(i) = chosen {
		let field = Scope::Field(e.form.fields[i].def.name.clone());
		e.cc_run(&field, When::Click);
		e.cc_run(&field, When::After);
	}
	if let Some(b) = entered {
		e.cc_run(&Scope::Field(e.form.fields[b].def.name.clone()), When::Before);
	}
}

/// Where a GOTO points: (field, page). A field name, a page name, a
/// relative page (+1, -1) or a page number.
pub(super) fn goto_target(e: &Entry, t: &str) -> (Option<usize>, Option<usize>) {
	let field = e.form.fields.iter().position(|f| f.def.name.eq_ignore_ascii_case(t));
	let target_page = match field {
		Some(i) => e.form.pages.iter().position(|p| p.page_id == e.form.fields[i].page_id),
		None => {
			e.form.pages
				.iter()
				.position(|p| p.name.eq_ignore_ascii_case(t))
				.or_else(|| goto_relative_page(e.form.pages.len(), e.page, t))
				.or_else(|| {
					// a signed offset that lands outside the form stays put
					if t.starts_with('+') || t.starts_with('-') {
						return None;
					}
					t.parse::<usize>()
						.ok()
						.and_then(|k| k.checked_sub(1))
						.filter(|&k| k < e.form.pages.len())
				})
		}
	};
	(field, target_page)
}

impl App {
	/// While an external program runs, wait for it.
	pub(super) fn running_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) -> bool {
		let Some(child) = &mut self.running else {
			return false;
		};
		match child.try_wait() {
			Ok(Some(status)) => {
				self.status = format!("Program exited with {status}");
				self.running = None;
			}
			Err(err) => {
				self.status = err.to_string();
				self.running = None;
			}
			Ok(None) => {
				egui::CentralPanel::default().show(ui, |ui| {
					ui.label(tr("Waiting for the external program to close."));
				});
				ctx.request_repaint_after(std::time::Duration::from_millis(250));
				ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
				self.track_recovery();
				return true;
			}
		}
		false
	}

	/// Check code asked to run a program: ask first.
	pub(super) fn launch_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) -> bool {
		let Some(launch) =
			self.entry.as_ref().and_then(|e| e.cc_out.launches.first()).cloned()
		else {
			return false;
		};
		let mut run = false;
		let mut skip = false;
		egui::CentralPanel::default().show(ui, |ui| {
			ui.heading("Run external program?");
			ui.label(launch.description());
			skip = ui.button(tr("Skip")).clicked()
				|| ui.input(|i| i.key_pressed(egui::Key::Escape));
			run = ui.button(tr("Run")).clicked();
		});
		if run {
			let path = if let Some(e) =
				self.entry.as_ref().filter(|_| self.form_leave.is_some())
			{
				e.project.path.clone()
			} else {
				self.resolved()
			};
			let base = path
				.parent()
				.filter(|p| p.is_dir())
				.unwrap_or(std::path::Path::new("."));
			match launch.spawn(base) {
				Ok(child) if launch.wait => self.running = Some(child),
				Ok(mut child) => {
					std::thread::spawn(move || {
						epi_data::files::report(
							"wait for the program",
							child.wait(),
						);
					});
				}
				Err(err) if self.form_leave.is_some() => {
					if let Some(e) = &mut self.entry {
						e.cc_out.problems.push(format!("EXECUTE: {err}"));
					}
				}
				Err(err) => self.status = format!("EXECUTE: {err}"),
			}
		}
		if run || skip {
			self.entry.as_mut().unwrap().cc_out.launches.remove(0);
			ctx.request_repaint();
		}
		ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
		self.track_recovery();
		true
	}
}
