//! Running a program and taking its results.

use super::*;

/// Room for a program whose IFs and brackets go as deep as the parser allows.
/// A thread has 2 MB unless told otherwise, too little for that.
const STACK: usize = 16 << 20;

impl App {
	/// Run the whole program in a fresh session (output cleared).
	pub(super) fn run(&mut self) {
		let opens = self
			.last_full_run
			.as_deref()
			.and_then(|old| first_new_line(old, &self.program))
			.map_or(Opens::Top, Opens::AtLine);
		self.run_all(opens);
	}

	/// Run the whole program and show the result of the command on `line`.
	pub(super) fn run_inserted(&mut self, line: usize) {
		self.run_all(Opens::AtLine(line));
	}

	fn run_all(&mut self, opens: Opens) {
		let src = self.program.clone();
		if self.running.is_none() {
			self.last_full_run = Some(src.clone());
		}
		self.execute(&src, opens, None);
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
		let added = Opens::AtBlock(self.output.len());
		let needs_read = self.session.as_ref().is_none_or(|s| s.data.is_none())
			&& parse(&src)
				.is_ok_and(|p| p.first().is_some_and(|cmd| needs_data(&cmd.stmt)));
		if needs_read {
			if let Some(read) = self.program.lines().find(|l| parse(l).is_ok_and(|p| matches!(p.as_slice(), [cmd] if matches!(cmd.stmt, epi_analysis::program::Stmt::Read { .. } | epi_analysis::program::Stmt::ReadStack(_))))) {
				self.execute(&format!("{read}\n{src}"), added, Some(format!("the first READ, then {label}")));
				return;
			}
		}
		self.execute(&src, added, Some(label));
	}

	/// Remember the source even when a syntax error stops the run before it starts.
	fn start_run(
		&mut self,
		src: &str,
		started: Instant,
	) -> Option<Vec<epi_analysis::program::Located>> {
		let program = parse(src);
		self.latest_run = Some(RunInfo {
			id: self.run_id,
			started: epi_data::DateTime::local_now(),
			did: what_it_did(src, program.as_deref().unwrap_or_default()),
			source: program_for_storage(src),
		});
		match program {
			Ok(p) => Some(p),
			Err(e) => {
				self.show_error(
					(e.line, e.line),
					format!("{e}. No commands ran in this run."),
				);
				self.status = tr("Syntax error after {seconds} s. See Output.")
					.replace(
						"{seconds}",
						&format!("{:.2}", started.elapsed().as_secs_f64()),
					);
				None
			}
		}
	}

	/// Run `src`: a selection adds to the results already there, anything
	/// else starts afresh. `opens` says which result to show at the end.
	pub(super) fn execute(&mut self, src: &str, opens: Opens, label: Option<String>) {
		if self.running.is_some() {
			self.status = "Still running the last program…".into();
			return;
		}
		let fresh = !matches!(opens, Opens::AtBlock(_));
		let started = Instant::now();
		self.preview = None;
		self.archive_output(!fresh);
		if fresh {
			self.session = None;
			self.vars_from_session = false;
		}
		self.run_id += 1;
		let Some(program) = self.start_run(src, started) else { return };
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
						| Stmt::Sort { .. } | Stmt::Tables(
						epi_analysis::program::TablesSpec { .. }
					) | Stmt::Means { .. }
				)
			});
		let cached = reuse_vars.then(|| self.vars.clone());
		let progress = Arc::new(Progress::default());
		session.set_progress(progress.clone());
		let work = move || {
			let result = session.run(&program);
			let elapsed = started.elapsed();
			let vars = cached.or_else(|| {
				let data = session.data.as_ref()?;
				Some(vars_of(data, &session.selection()))
			});
			let failed_lines =
				result.as_ref().err().filter(|e| !e.is_stopped()).map(|error| {
					let top = session
						.command_output
						.as_deref()
						.and_then(|v| v.last());
					let line = top.map_or(error.line, |&(_, line)| line);
					failed_command(&program, line, error.line)
				});
			let _ = dtx.send(RunResult {
				session,
				result,
				failed_lines,
				vars,
				elapsed,
			});
			if let Some(c) = wake {
				c.request_repaint();
			}
		};
		std::thread::Builder::new()
			.stack_size(STACK)
			.spawn(work)
			.expect("the system could not start a thread");
		self.running = Some(Running {
			opens,
			done: drx,
			questions: qrx,
			before,
			progress,
			started,
		});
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
		epi_ui::dialog(ctx, a.ask.title.clone(), |ui| {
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
		let RunResult { mut session, result, failed_lines, vars, .. } = result;
		self.vars_from_session = vars.is_some();
		if let Some(vars) = vars {
			self.vars = vars;
		}
		session.asker = None;
		self.collect_output(&mut session, run.before, run.opens, failed_lines);
		self.graphs = session.graphs.clone();
		self.dataset = session.data.as_ref().map(|d| {
			let vars = d.columns.iter().map(variable_of).collect();
			let records = match &session.selected {
				Some(mask) => format!(
					"{} of {} records selected",
					mask.iter().filter(|v| **v).count(),
					d.rows()
				),
				None => match session.selection().iter().filter(|v| **v).count() {
					n if n < d.rows() => format!(
						"{n} of {} records, the others deleted",
						d.rows()
					),
					n => format!("{n} records"),
				},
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
		if let (Err(error), Some(lines)) = (result, failed_lines) {
			self.show_error(lines, error.to_string());
		}
		self.session = Some(session);
	}

	fn collect_output(
		&mut self,
		session: &mut Session,
		before: usize,
		opens: Opens,
		failed_lines: Option<(usize, usize)>,
	) {
		// "[graph n: title]" lines mark where each graph goes; FREQ, MEANS and
		// TYPEOUT ranges carry their own richer pieces, in the order they ran.
		let mut start = before;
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
		let source = self.latest_run.as_ref().map_or("", |r| r.source.as_str());
		pieces.extend(command_headings(
			&session.output,
			start,
			&session.command_output.take().unwrap_or_default(),
			source,
		)
		.into_iter()
		// A command can print partial results before it fails.
		.filter(|(_, line, _)| failed_lines.is_none_or(|(first, _)| first != *line))
		.map(|(at, line, text)| (at..at, Piece::Heading(line, text))));
		// a heading comes before anything else starting at the same place
		pieces.sort_by_key(|a| (a.0.start, !matches!(a.1, Piece::Heading(..))));
		// where each command's result starts: its line and its block
		let mut results: Vec<(usize, usize)> = Vec::new();
		for (range, piece) in pieces {
			append_output(&mut self.output, &session.output[start..range.start]);
			match piece {
				Piece::Heading(line, text) => {
					results.push((line, self.output.len()));
					self.output.push(Block::Heading(text));
				}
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
		self.jump_to = block_to_show(opens, &results);
	}

	fn show_error(&mut self, (first, last): (usize, usize), message: String) {
		self.jump_to = Some(self.output.len());
		if let Some(run) = &self.latest_run {
			let command = run
				.source
				.lines()
				.skip(first.saturating_sub(1))
				.take(last - first + 1)
				.collect::<Vec<_>>()
				.join("\n");
			if !command.trim().is_empty() {
				self.output.push(Block::Heading(command.trim().to_owned()));
			}
		}
		self.output.push(Block::Error(message));
	}
}

/// An IF reports its own line for a bad condition, or a line in one of its branches.
fn failed_command(
	program: &[epi_analysis::program::Located],
	start: usize,
	line: usize,
) -> (usize, usize) {
	let Some(command) = program.iter().find(|c| c.line == start) else { return (start, start) };
	if let Stmt::If { then, otherwise, .. } = &command.stmt {
		for branch in [then, otherwise] {
			let inner = branch
				.iter()
				.find(|c| c.line > start && (c.line..=c.end_line).contains(&line));
			if let Some(inner) = inner {
				return failed_command(branch, inner.line, line);
			}
		}
	}
	(start, command.end_line)
}

/// What a run did, to know it again in History: its commands without READ,
/// which most runs begin with. A run that only reads is named by that.
pub(super) fn what_it_did(src: &str, program: &[epi_analysis::program::Located]) -> String {
	use epi_analysis::program::Stmt;
	/// So many commands are named; more become a number.
	const NAMED: usize = 2;
	// a name is shown on the screen, so no password of a database in it
	let short = |line: &str| -> String {
		program_for_storage(line).trim().chars().take(60).collect()
	};
	let line = |cmd: &epi_analysis::program::Located| {
		short(src.lines().nth(cmd.line.saturating_sub(1)).unwrap_or_default())
	};
	let reads = |s: &Stmt| matches!(s, Stmt::Read { .. } | Stmt::ReadStack(_));
	let did: Vec<String> = program.iter().filter(|c| !reads(&c.stmt)).map(line).collect();
	if did.is_empty() {
		let written = || src.lines().find(|line| !line.trim().is_empty()).map(short);
		let first = program.first().map(line).or_else(written);
		return first.unwrap_or_else(|| "Empty program".into());
	}
	let mut text = did[..did.len().min(NAMED)].join(", ");
	if did.len() > NAMED {
		text += &tr(" and {n} more").replace("{n}", &(did.len() - NAMED).to_string());
	}
	text
}

/// The first line (from 1) where `new` differs from `old`; `None` when
/// nothing was changed or added.
pub(super) fn first_new_line(old: &str, new: &str) -> Option<usize> {
	let mut before = old.trim_end().lines();
	new.trim_end().lines().position(|line| before.next() != Some(line)).map(|n| n + 1)
}

/// The block to scroll to. A command that prints nothing, such as DEFINE,
/// shows the next result, or the last one when none follows.
pub(super) fn block_to_show(opens: Opens, results: &[(usize, usize)]) -> Option<usize> {
	match opens {
		// a new page opens at its top by itself
		Opens::Top | Opens::AtLine(1) => None,
		Opens::AtBlock(block) => Some(block),
		Opens::AtLine(line) => results
			.iter()
			.find(|(at, _)| *at >= line)
			.or_else(|| results.last())
			.map(|(_, block)| *block),
	}
}
