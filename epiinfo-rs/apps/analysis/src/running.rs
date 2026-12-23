//! Running a program and taking its results.

use super::*;

impl App {
	/// Run the whole program in a fresh session (output cleared).
	pub(super) fn run(&mut self) {
		let src = self.program.clone();
		self.execute(&src, true, None);
	}

	/// Run a small, non-interactive program for the history example.
	pub(super) fn run_history_example(&mut self, source: &str) {
		self.program = source.into();
		self.run();
		let worker = self.running.take().expect("example program started");
		let result = worker.done.recv().expect("example program finished");
		self.finish(worker, result);
	}

	/// Run the selected lines (or the cursor's line) in the current session,
	/// adding to the output. The lines keep their numbers in error messages.
	pub(super) fn run_selection(&mut self, ctx: &egui::Context) {
		let chars = self.program.chars().count();
		let (a, b) = egui::text_edit::TextEditState::load(ctx, editor_id())
			.and_then(|s| s.cursor.char_range())
			.map(|r| {
				let (x, y) = (
					r.primary.index.0.min(chars),
					r.secondary.index.0.min(chars),
				);
				(x.min(y), x.max(y))
			})
			.unwrap_or((chars, chars));
		let Some((src, label)) = selected_lines(&self.program, a, b) else {
			self.status = "Nothing to run on this line; select some commands.".into();
			return;
		};
		let needs_read = self.session.as_ref().is_none_or(|s| s.data.is_none())
			&& parse(&src)
				.is_ok_and(|p| p.first().is_some_and(|cmd| needs_data(&cmd.stmt)));
		if needs_read {
			if let Some(read) = self.program.lines().find(|l| parse(l).is_ok_and(|p| matches!(p.as_slice(), [cmd] if matches!(cmd.stmt, epi_analysis::program::Stmt::Read { .. } | epi_analysis::program::Stmt::ReadStack(_))))) {
				self.execute(&format!("{read}\n{src}"), false, Some(format!("the first READ, then {label}")));
				return;
			}
		}
		self.execute(&src, false, Some(label));
	}

	pub(super) fn execute(&mut self, src: &str, fresh: bool, label: Option<String>) {
		if self.running.is_some() {
			self.status = "Still running the last program…".into();
			return;
		}
		let started = Instant::now();
		self.preview = None;
		self.archive_output(!fresh);
		if fresh {
			self.session = None;
			self.vars_from_session = false;
		}
		self.run_id += 1;
		let program = parse(src);
		let first_line = program
			.as_ref()
			.ok()
			.and_then(|commands| commands.first())
			.and_then(|command| src.lines().nth(command.line.saturating_sub(1)))
			.or_else(|| src.lines().find(|line| !line.trim().is_empty()));
		self.latest_run = Some(RunInfo {
			id: self.run_id,
			started: epi_data::DateTime::local_now(),
			first_command: first_line.map_or_else(
				|| "Empty program".into(),
				|line| program_for_storage(line).trim().chars().take(100).collect(),
			),
			source: program_for_storage(src),
		});
		let program = match program {
			Ok(p) => p,
			Err(e) => {
				self.output.push(Block::Error(format!(
					"{e}. No commands ran in this run."
				)));
				self.status = tr("Syntax error after {seconds} s. See Output.")
					.replace(
						"{seconds}",
						&format!("{:.2}", started.elapsed().as_secs_f64()),
					);
				return;
			}
		};
		let base = self.base_dir();
		let mut session = self.session.take().unwrap_or_else(|| new_session(base));
		if let Some(ctx) = &self.ctx {
			session.display_date_order = epi_ui::fonts::date_order(ctx);
		}
		if let Some(l) = &label {
			self.output.push(Block::Note(format!("Ran {l}")));
		}
		session.read_preview = self.read_preview.take();
		session.command_context = Some(epi_ui::crash::replace_command);
		session.frequency_output = Some(Vec::new());
		session.typeout_output = Some(Vec::new());
		session.timing_output = Some(Vec::new());
		session.command_output = Some(Vec::new());
		let before = session.output.len();
		// DIALOG questions come to the window; the program waits for the answer
		let (qtx, qrx) = channel::<(Ask, Sender<Option<String>>)>();
		let wake = self.ctx.clone();
		session.asker = Some(Asker(Box::new(move |q: &Ask| {
			let (tx, rx) = channel();
			qtx.send((q.clone(), tx)).ok()?;
			if let Some(c) = &wake {
				c.request_repaint();
			}
			rx.recv().ok().flatten()
		})));
		let (dtx, drx) = channel();
		let wake = self.ctx.clone();
		// These commands leave column names, types and source values unchanged.
		let reuse_vars = self.vars_from_session
			&& program.iter().all(|cmd| {
				matches!(
					cmd.stmt,
					Stmt::Freq { .. }
						| Stmt::Select(_) | Stmt::Sort { .. } | Stmt::Tables(
						epi_analysis::program::TablesSpec { .. }
					) | Stmt::Means { .. }
				)
			});
		let cached = reuse_vars.then(|| self.vars.clone());
		let progress = Arc::new(Progress::default());
		session.set_progress(progress.clone());
		std::thread::spawn(move || {
			let result = session.run(&program);
			let elapsed = started.elapsed();
			let vars = cached.or_else(|| session.data.as_ref().map(vars_of));
			let _ = dtx.send(RunResult { session, result, vars, elapsed });
			if let Some(c) = wake {
				c.request_repaint();
			}
		});
		self.running =
			Some(Running { done: drx, questions: qrx, before, progress, started });
	}

	/// Pick up a question or the end of the running program.
	pub(super) fn poll_run(&mut self) {
		let Some(run) = &self.running else { return };
		if self.asking.is_none() {
			if let Ok((ask, reply)) = run.questions.try_recv() {
				let answer = match &ask.kind {
					AskKind::Choice(c) => {
						c.first().cloned().unwrap_or_default()
					}
					_ => String::new(),
				};
				self.asking = Some(Asking { ask, reply, answer });
			}
		}
		let Ok(result) = run.done.try_recv() else { return };
		// the file read: offered next time, and on the start window's list
		if let Some(f) = result.session.source_file() {
			self.last_read =
				epi_data::postgres_security::stored_address(&f.to_string_lossy());
			if !cfg!(test) {
				epi_ui::recent::add(f);
			}
		}
		let run = self.running.take().expect("running");
		self.asking = None;
		self.finish(run, result);
	}

	pub(super) fn stop_shortcut(&self, ctx: &egui::Context) {
		let Some(run) = &self.running else { return };
		if self.asking.is_some()
			|| self.dialog.is_some()
			|| self.ask_close || self.save_as.is_some()
			|| self.files.is_open()
			|| epi_ui::options::windows_open(ctx)
			|| egui::Popup::is_any_open(ctx)
		{
			return;
		}
		if ctx.input_mut(|i| {
			i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
				|| i.consume_key(egui::Modifiers::CTRL, egui::Key::Period)
		}) {
			run.progress.stop.store(true, Ordering::Relaxed);
		}
	}

	/// The DIALOG box.
	pub(super) fn dialog_box(&mut self, ctx: &egui::Context) {
		let Some(a) = &mut self.asking else { return };
		let mut done: Option<Option<String>> = None;
		egui::Window::new(a.ask.title.clone())
			.collapsible(false)
			.resizable(false)
			.anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
			.show(ctx, |ui| {
				ui.label(&a.ask.prompt);
				ui.add_space(6.0);
				let (answered, enter) = ask_body(ui, a, &mut self.files);
				if answered.is_some() {
					done = answered;
				}
				ui.add_space(6.0);
				ui.horizontal(|ui| {
					if !matches!(a.ask.kind, AskKind::YesNo)
						&& (ui.button(tr("OK")).clicked() || enter)
					{
						done = Some(Some(a.answer.clone()));
					}
					if !matches!(a.ask.kind, AskKind::Message)
						&& ui.button(tr("Cancel")).clicked()
					{
						done = Some(None);
					}
				});
			});
		if let Some(answer) = done {
			let a = self.asking.take().expect("asking");
			let _ = a.reply.send(answer);
		}
	}

	/// Show what a finished run printed and drew.
	pub(super) fn finish(&mut self, run: Running, result: RunResult) {
		self.status = run.final_status(&result);
		let RunResult { mut session, result, vars, .. } = result;
		self.vars_from_session = vars.is_some();
		if let Some(vars) = vars {
			self.vars = vars;
		}
		session.asker = None;
		// "[graph n: title]" lines mark where each graph goes; FREQ, MEANS and
		// TYPEOUT ranges carry their own richer pieces, in the order they ran.
		let mut start = run.before;
		let mut pieces: Vec<(std::ops::Range<usize>, Piece)> = Vec::new();
		for table in session.frequency_output.take().unwrap_or_default() {
			let range = table.range.clone();
			pieces.push((range, Piece::Freq(table)));
		}
		for typed in session.typeout_output.take().unwrap_or_default() {
			let range = typed.range.clone();
			pieces.push((range, Piece::Typeout(typed.html)));
		}
		pieces.extend(session
			.timing_output
			.take()
			.unwrap_or_default()
			.into_iter()
			.map(|range| (range, Piece::Timing)));
		let source = self.latest_run.as_ref().map(|r| r.source.clone()).unwrap_or_default();
		pieces.extend(
			command_headings(&session.output, start, &session.command_output.take().unwrap_or_default(), &source)
				.into_iter()
				.map(|(at, text)| (at..at, Piece::Heading(text))),
		);
		// a heading comes before anything else starting at the same place
		pieces.sort_by_key(|a| (a.0.start, !matches!(a.1, Piece::Heading(_))));
		for (range, piece) in pieces {
			append_output(&mut self.output, &session.output[start..range.start]);
			match piece {
				Piece::Heading(text) => self.output.push(Block::Heading(text)),
				Piece::Freq(table) => {
					let plain = session.output[range.clone()].to_owned();
					self.output.push(Block::Frequency(table, plain));
				}
				Piece::Timing => self.output.push(Block::Timing(
					session.output[range.clone()].to_owned(),
				)),
				Piece::Typeout(html) => {
					let plain = session.output[range.clone()].to_owned();
					self.output.push(Block::Typeout { html, plain });
				}
			}
			start = range.end;
		}
		append_output(&mut self.output, &session.output[start..]);
		self.graphs = session.graphs.clone();
		self.dataset = session.data.as_ref().map(|d| {
			let vars = d
				.columns
				.iter()
				.map(variable_of)
				.collect();
			let records = match &session.selected {
				Some(mask) => format!(
					"{} of {} records selected",
					mask.iter().filter(|v| **v).count(),
					d.rows()
				),
				None => format!("{} records", d.rows()),
			};
			(
				format!(
					"{}{records}, {} variables",
					session.data_name
						.as_ref()
						.map(|s| format!("{s} · "))
						.unwrap_or_default(),
					d.columns.len()
				),
				vars,
			)
		});
		if let Err(error) = result {
			if !error.is_stopped() {
				self.output.push(Block::Error(error.to_string()));
			}
		}
		self.session = Some(session);
	}
}
