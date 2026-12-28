//! The panels around the program: commands, files and variables.

use super::*;

/// The command a dialog writes, or what is still to choose.
fn written_command(ui: &mut egui::Ui, command: &Result<String, String>, steady: bool) {
	const ROOM: f32 = 72.0;
	let top = ui.cursor().top();
	match command {
		Ok(command) => {
			egui::ScrollArea::vertical()
				.id_salt("dialog-command")
				.max_height(ROOM)
				.show(ui, |ui| {
					ui.label(egui::RichText::new(command).monospace());
				});
		}
		Err(e) => {
			ui.label(egui::RichText::new(format!("To finish: {e}")).weak());
		}
	}
	// where each correction adds a line, room is kept for them, so that the
	// buttons above stay under the mouse
	let used = ui.cursor().top() - top;
	ui.add_space(6.0 + if steady { (ROOM - used).max(0.0) } else { 0.0 });
}

impl App {
	pub(super) fn preview_read(&mut self, ctx: &egui::Context, r: &dialogs::ReadD) {
		let path = epi_data::resolve(&self.base_dir(), &r.path);
		let part = r.part.clone();
		let heading = r.heading.chosen();
		let (tx, rx) = channel();
		let wake = ctx.clone();
		let order = epi_ui::fonts::date_order(ctx);
		std::thread::spawn(move || {
			let what = (!part.is_empty()).then_some(part);
			let preview = ReadPreview::open(path.clone(), what, heading, order)
				.map(|preview| {
					let data = &preview.data;
					let status = format!(
						"{}: {} records, {} variables",
						path.display(),
						data.rows(),
						data.columns.len()
					);
					(vars_of(data, &vec![true; data.rows()]), status, preview)
				})
				.map_err(|e| format!("Could not read it: {e}"));
			let _ = tx.send(preview);
			wake.request_repaint();
		});
		self.read_preview = None;
		self.preview = Some(rx);
		self.status = "Reading variables…".into();
	}

	/// The open command dialog: fields, the command it writes, and Insert /
	/// Insert & Run / Cancel.
	pub(super) fn dialog_window(&mut self, ctx: &egui::Context) {
		let Some(mut d) = self.dialog.take() else { return };
		let (mut keep, mut insert, mut run) = (true, false, false);
		egui::Window::new(tr(d.title()))
			.collapsible(false)
			.resizable(false)
			.anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
			.show(ctx, |ui| {
				if self.vars.list.is_empty() && d.needs_data() {
					ui.label(
						egui::RichText::new(
							tr("No data yet: READ a file and run, or type variable names."),
						)
						.weak(),
					);
					ui.add_space(4.0);
				}
				let base = self.base_dir();
				match &mut d {
					Dialog::Change(change) => {
						change.ui(ui, self.session.as_ref())
					}
					Dialog::CleanText(text) => {
						text.ui(ui, self.session.as_ref())
					}
					Dialog::Trim(trim) => trim.ui(ui, self.session.as_ref()),
					Dialog::Join(join) => join.ui(ui, &base, &self.vars),
					Dialog::Stack(stack) => {
						// OK stays on screen however long the lists are
						let room = ctx.content_rect().height() - 260.0;
						egui::ScrollArea::vertical()
							.id_salt("combine-body")
							.max_height(room.max(160.0))
							.show(ui, |ui| {
								stack.ui(ui, &mut self.files, &base)
							});
					}
					_ => d.ui(ui, &self.vars),
				}
				self.dialog_picker(ui.ctx(), &mut d);
				ui.add_space(8.0);
				ui.separator();
				let cmd = d.command();
				written_command(
					ui,
					&cmd,
					matches!(d, Dialog::CleanText(_) | Dialog::Trim(_))
						|| d.title() == dialogs::variables::CHANGE_TYPE,
				);
				ui.horizontal(|ui| {
					let ok = cmd.is_ok();
					let stack = matches!(d, Dialog::Stack(_));
					if !stack
						&& ui.add_enabled(ok, egui::Button::new("Insert"))
							.clicked()
					{
						insert = true;
					}
					let action = if stack { tr("OK") } else { "Insert & Run" };
					if ui.add_enabled(ok, egui::Button::new(action)).clicked() {
						insert = true;
						run = true;
					}
					if ui.button(tr("Cancel")).clicked()
						|| ui.input(|i| i.key_pressed(egui::Key::Escape))
					{
						keep = false;
					}
				});
			});
		if matches!(&d, Dialog::Read(read) if read.several) {
			self.dialog = Dialog::for_command(stack_dialog::LABEL);
			return;
		}
		self.number_records(ctx, &mut d);
		if insert {
			if let Ok(c) = d.command() {
				match &d {
					Dialog::Read(r) if !run => self.preview_read(ctx, r),
					_ => {}
				}
				let line = self.insert(ctx, &c, true);
				if run {
					self.run_inserted(line);
				}
			}
			keep = false;
		}
		if keep {
			self.dialog = Some(d);
		}
	}

	/// "Change a value" asked for record numbers: add and run them, with the
	/// window left open to use them.
	fn number_records(&mut self, ctx: &egui::Context, d: &mut Dialog) {
		let Dialog::Change(change) = d else { return };
		if let Some(command) = change.take_number() {
			let line = self.insert(ctx, &command, true);
			self.run_inserted(line);
		}
	}

	/// Open the file window a command dialog asked for. The chosen file comes back
	/// through `take_file_choice`.
	pub(super) fn dialog_picker(&mut self, ctx: &egui::Context, d: &mut Dialog) {
		if let Dialog::Vars(v) = d {
			if let Some((title, kinds)) = v.0.take_browse() {
				self.files.show(
					ctx,
					"vars-file",
					tr(title),
					self.base_dir(),
					kinds,
					None,
				);
			}
			return;
		}
		match d {
			Dialog::Read(r) if r.browse => {
				r.browse = false;
				self.files.show(
					ctx,
					"read",
					"Choose the data",
					epi_ui::files::start_dir(&r.path),
					epi_ui::files::DATA,
					None,
				);
			}
			Dialog::Join(join) if join.browse => {
				join.browse = false;
				let base = self.base_dir();
				self.files.show(
					ctx,
					"join",
					tr("Choose the other file"),
					base,
					epi_ui::files::DATA,
					None,
				);
			}
			Dialog::CleanText(text) => {
				if text.take_browse() {
					self.files.show(
						ctx,
						"standard-list",
						tr("Choose the standard list"),
						self.base_dir(),
						epi_ui::files::DATA,
						None,
					);
				}
			}
			Dialog::Write(w) if w.browse => {
				w.browse = false;
				let name = epi_ui::files::file_name(&w.path, "out.csv");
				self.files.show(
					ctx,
					"write",
					"Write the data to",
					epi_ui::files::start_dir(&w.path),
					epi_ui::files::OUTPUT,
					Some(&name),
				);
			}
			Dialog::RunPgm { path, browse } if *browse => {
				*browse = false;
				self.files.show(
					ctx,
					"run-program",
					tr("Run another program"),
					epi_ui::files::start_dir(path),
					("Analysis program (.pgm, .pgm7)", &["pgm", "pgm7"]),
					None,
				);
			}
			_ => {}
		}
	}
}

/// A column's first 30 distinct values (as labels), sorted.
pub(super) fn first_values(c: &epi_data::Column, rows: usize) -> Vec<String> {
	let mut v: Vec<String> = Vec::new();
	for l in (0..rows).filter_map(|i| c.label(i)) {
		if v.contains(&l) {
			continue;
		}
		v.push(l);
		if v.len() >= dialogs::MOST_VALUES {
			break;
		}
	}
	v.sort();
	v
}

/// Variables and their first distinct values, for the dialogs. The groups to
/// compare with come from the `selected` records only, as in the model.
pub(super) fn vars_of(d: &epi_data::Dataset, selected: &[bool]) -> Vars {
	let rows: Vec<usize> = (0..d.rows()).filter(|&i| selected[i]).collect();
	let mut vars = Vars { partial: rows.len() != d.rows(), ..Default::default() };
	for c in &d.columns {
		if let Some(preview) = dialogs::variables::Preview::new(c, &rows) {
			vars.previews.insert(c.name.clone(), preview);
		}
		vars.list.push(variable_of(c));
		vars.values.push((c.name.clone(), first_values(c, d.rows())));
		if matches!(c.data, epi_data::ColumnData::Text(_) | epi_data::ColumnData::Number(_))
		{
			let groups = epi_analysis::model::comparison_groups(
				c,
				&rows,
				dialogs::MOST_VALUES,
			);
			if groups.len() >= 2 {
				vars.groups.insert(c.name.clone(), groups);
			}
		}
		if let Some(codes) = epi_analysis::codes::values(c) {
			let codes = codes.iter().map(ToString::to_string).collect();
			vars.codes.insert(c.name.clone(), codes);
		}
		if let Some(values) = recode_values(c) {
			vars.recode.insert(c.name.clone(), values);
		}
	}
	vars
}

/// Every value of a variable that has few of them, for Recode to list. None
/// when ranges suit it better, such as an age, or when its values have labels.
fn recode_values(c: &epi_data::Column) -> Option<Vec<String>> {
	use epi_data::ColumnData::*;
	let mut values = Vec::new();
	match &c.data {
		Number(v) if c.labels.is_none() => {
			let mut numbers = Vec::new();
			for &n in v.iter().flatten() {
				if !numbers.contains(&n) {
					numbers.push(n);
				}
				if numbers.len() > dialogs::MOST_NUMBERS || !n.is_finite() {
					return None;
				}
			}
			numbers.sort_by(f64::total_cmp);
			values = numbers.iter().map(ToString::to_string).collect();
		}
		Text(_) | YesNo(_) => {
			for value in (0..c.data.len()).filter_map(|i| c.data.display(i)) {
				if !values.contains(&value) {
					values.push(value);
				}
				if values.len() >= dialogs::MOST_VALUES {
					return None;
				}
			}
			if c.text_order.is_some() {
				values.sort_by(|a, b| c.compare_text(a, b));
			} else {
				values.sort();
			}
		}
		_ => return None,
	}
	(!values.is_empty()).then_some(values)
}

pub(super) fn variable_of(column: &epi_data::Column) -> Variable {
	Variable {
		name: column.name.clone(),
		kind: kind_name(&column.data),
		prompt: column
			.prompt
			.as_deref()
			.map(str::trim)
			.filter(|p| !p.is_empty())
			.map(str::to_owned),
	}
}

pub(super) fn kind_name(d: &epi_data::ColumnData) -> &'static str {
	use epi_data::ColumnData::*;
	match d {
		Number(_) => "number",
		Text(_) => "text",
		YesNo(_) => "yes/no",
		Date(_) => "date",
		DateTime(_) => "date-time",
	}
}

impl App {
	pub(super) fn take_file_choice(&mut self) {
		if let Some((tag, paths)) = self.files.take_paths() {
			if tag.starts_with("stack-") {
				if let Some(Dialog::Stack(d)) = &mut self.dialog {
					d.accept(&tag, paths);
				}
			} else if let Some(path) = paths.into_iter().next() {
				self.file_chosen(tag, path);
			}
		}
	}

	/// A file was chosen in the file window; `tag` says what for.
	pub(super) fn file_chosen(&mut self, tag: String, p: PathBuf) {
		let path = p.display().to_string();
		match tag.as_str() {
			"open" if is_data_file(&p) => {
				if let Some(Dialog::Read(mut read)) = Dialog::for_command("READ") {
					read.path = path;
					read.from_program_picker = true;
					read.look();
					self.dialog = Some(Dialog::Read(read));
				}
			}
			"open" => {
				self.preview = None;
				self.read_preview = None;
				self.path = path;
				self.open();
			}
			"save" => {
				self.path = if p.extension().is_none() {
					format!("{path}.pgm")
				} else {
					path
				};
				if self.save() && std::mem::take(&mut self.close_after_save) {
					if let Some(ctx) = self.ctx.clone() {
						self.close_now(&ctx);
					}
				}
			}
			"read" => {
				if let Some(Dialog::Read(r)) = &mut self.dialog {
					r.path = path;
					r.look();
				}
			}
			"standard-list" => {
				if let Some(Dialog::CleanText(text)) = &mut self.dialog {
					text.set_list(std::path::Path::new(&path));
				}
			}
			"join" => {
				let base = self.base_dir();
				if let Some(Dialog::Join(join)) = &mut self.dialog {
					join.path = path;
					join.look(&base);
				}
			}
			"write" => {
				if let Some(Dialog::Write(w)) = &mut self.dialog {
					w.path = path;
					w.follow_ending();
				}
			}
			"report" => self.report_file_chosen(path),
			"run-program" => {
				if let Some(Dialog::RunPgm { path: chosen, .. }) = &mut self.dialog
				{
					*chosen = path;
				}
			}
			"vars-file" => {
				if let Some(Dialog::Vars(d)) = &mut self.dialog {
					d.0.set_file(path);
				}
			}
			"dialog" => {
				if let Some(a) = &mut self.asking {
					a.answer = path;
				}
			}
			_ => {}
		}
	}

	/// Top: Read and the command menus, in a row that wraps when narrow.
	pub(super) fn command_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
		egui::Panel::top("command-bar").show(ui, |ui| {
			ui.add_space(epi_ui::fonts::SPACE_S);
			let mut insert = None;
			let was_open = self.dialog.is_some();
			ui.horizontal_wrapped(|ui| {
				command_menus(ui, &mut self.dialog, &mut insert)
			});
			if !was_open {
				self.start_read_from_last();
			}
			if let Some((t, own_line)) = insert {
				self.insert(ctx, &t, own_line);
			}
			ui.add_space(epi_ui::fonts::SPACE_S);
		});
	}

	/// Left: the dataset's variables, the whole height. ◂ folds them to a
	/// thin strip so wide output gets the room (remembered); ▸ opens again.
	pub(super) fn variables_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
		let fold_id = egui::Id::unique("fields-folded");
		let folded = ctx.data_mut(|d| *d.get_persisted_mut_or_default::<bool>(fold_id));
		let mut toggle = false;
		if folded {
			egui::Panel::left("fields-strip").resizable(false).exact_size(28.0).show(
				ui,
				|ui| {
					ui.add_space(8.0);
					toggle = ui
						.add(egui::Button::new("▸").frame(false))
						.on_hover_text(tr("Show the variables"))
						.clicked();
				},
			);
		} else {
			egui::Panel::left("commands").resizable(true).default_size(240.0).show(
				ui,
				|ui| {
					ui.add_space(4.0);
					ui.with_layout(
						egui::Layout::right_to_left(egui::Align::Min),
						|ui| {
							toggle = ui
								.add(egui::Button::new("◂")
									.frame(false))
								.on_hover_text(tr(
									"Fold the variables away",
								))
								.clicked();
						},
					);
					if let Some((name, own_line)) = self.variables_list(ui) {
						self.insert(ctx, &name, own_line);
					}
				},
			);
		}
		if toggle {
			ctx.data_mut(|d| d.insert_persisted(fold_id, !folded));
		}
	}

	pub(super) fn clear_program(&mut self) {
		self.cleared =
			Some((std::mem::take(&mut self.program), std::mem::take(&mut self.path)));
		self.preview = None;
		self.read_preview = None;
	}

	pub(super) fn undo_clear(&mut self) {
		if let Some(saved) = self.cleared.take() {
			(self.program, self.path) = saved;
		}
	}

	/// The program's file and editing buttons.
	pub(super) fn file_buttons(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
		if ui.button(tr("Open program…"))
			.on_hover_text(tr(
				"Open a saved program (.pgm): commands you saved to run again",
			))
			.clicked()
		{
			self.files.show(
				ctx,
				"open",
				tr("Open program…"),
				epi_ui::files::start_dir(&self.path),
				epi_ui::files::PROGRAM,
				None,
			);
		}
		if ui.button(tr("Save"))
			.on_hover_text(if self.path.trim().is_empty() {
				"Choose where to save".to_string()
			} else {
				format!("Save to {}", self.path.trim())
			})
			.clicked()
		{
			self.close_after_save = false;
			if self.path.trim().is_empty() {
				self.files.show(
					ctx,
					"save",
					"Save the program",
					epi_ui::files::start_dir(""),
					epi_ui::files::PROGRAM,
					Some("analysis.pgm"),
				);
			} else {
				self.save();
			}
		}
		if ui.add_enabled(
			!self.program.trim().is_empty(),
			egui::Button::new(tr("Print Program")),
		)
		.on_hover_text(tr("Print the current editor text in your browser"))
		.clicked()
		{
			match program_print_page(&program_for_storage(&self.program), &self.path) {
				Ok(page) => {
					self.status = open_with_desktop(&page);
					self.print_pages.push(page);
				}
				Err(e) => {
					self.status = format!(
						"Could not prepare the program for printing: {e}"
					)
				}
			}
		}
		if ui.add_enabled(!self.program.is_empty(), egui::Button::new(tr("Clear")))
			.on_hover_text(tr("Empty the program (Undo brings it back)"))
			.clicked()
		{
			self.clear_program();
		}
		ui.menu_button(tr("More"), |ui| {
			if ui.button(tr("Save as…")).clicked() {
				let name = epi_ui::files::file_name(&self.path, "analysis.pgm");
				self.files.show(
					ctx,
					"save",
					"Save the program",
					epi_ui::files::start_dir(&self.path),
					epi_ui::files::PROGRAM,
					Some(&name),
				);
			}
			ui.add(egui::TextEdit::singleline(&mut self.path)
				.hint_text(tr("no file yet"))
				.desired_width(220.0));
		});
	}

	pub(super) fn program_status(&mut self, ui: &mut egui::Ui) {
		if let Some(run) = &self.running {
			ui.label(egui::RichText::new(run.status()).weak());
			let can_stop = !run.progress.stop.load(Ordering::Relaxed);
			if ui.add_enabled(can_stop, egui::Button::new(tr("Stop"))).clicked() {
				run.progress.stop.store(true, Ordering::Relaxed);
			}
		} else if self.cleared.is_some() {
			ui.label(egui::RichText::new(tr("Program cleared.")).small().weak());
			if ui.link(tr("Undo")).clicked() {
				self.undo_clear();
			}
		} else {
			ui.label(egui::RichText::new(&self.status).weak());
		}
	}

	/// Bottom: the toolbar and the program editor.
	pub(super) fn editor_panel(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
		// folded: just the Program bar, so Output gets the room (remembered)
		let fold_id = egui::Id::unique("program-folded");
		let mut folded = ctx.data_mut(|d| *d.get_persisted_mut_or_default::<bool>(fold_id));
		let panel = if folded {
			egui::Panel::bottom("editor-folded").resizable(false)
		} else {
			egui::Panel::bottom("editor").resizable(true).default_size(260.0)
		};
		panel.show(ui, |ui| {
			ui.add_space(6.0);
			ui.horizontal_wrapped(|ui| {
				let arrow = if folded { "▸" } else { "▾" };
				if ui.add(egui::Button::new(arrow).frame(false))
					.on_hover_text(if folded {
						tr("Show the program")
					} else {
						tr("Fold the program away")
					})
					.clicked()
				{
					folded = !folded;
					ctx.data_mut(|d| d.insert_persisted(fold_id, folded));
				}
				epi_ui::section(ui, tr("Program"));
				if ui.add(icons::button(ui, Icon::Play, tr("Run all")))
					.on_hover_text(if cfg!(target_os = "macos") {
						"Run the whole program (⌘+Return)"
					} else {
						"Run the whole program (Ctrl+Enter)"
					})
					.clicked()
				{
					self.run();
				}
				if ui.add(icons::button(
					ui,
					Icon::TextCursorInput,
					tr("Run selection"),
				))
				.on_hover_text(if cfg!(target_os = "macos") {
					"Run the selection or current line (⌘+Shift+Return)"
				} else {
					"Run the selection or current line (Ctrl+Shift+Enter)"
				})
				.clicked()
				{
					self.run_selection(ctx);
				}
				ui.separator();
				self.file_buttons(ui, ctx);
			});
			if folded {
				ui.add_space(4.0);
				return;
			}
			ui.horizontal_wrapped(|ui| self.program_status(ui));
			ui.add_space(4.0);
			egui::ScrollArea::vertical().id_salt("editor-scroll").show(ui, |ui| {
				if ui.add(egui::TextEdit::multiline(&mut self.program)
					.id(editor_id())
					.code_editor()
					.desired_width(f32::INFINITY)
					.desired_rows(10)
					.hint_text(
						"READ {oswego.csv}\nFREQ ILL\nTABLES VANILLA ILL",
					))
				.changed()
				{
					self.cleared = None;
				}
			});
		});
	}

	/// The dataset's variables; returns the one clicked, to insert.
	pub(super) fn variables_list(&mut self, ui: &mut egui::Ui) -> Option<(String, bool)> {
		let mut insert = None;
		// the dataset's variables first: what the commands work on
		if let Some((summary, vars)) = &self.dataset {
			ui.add_space(8.0);
			egui::CollapsingHeader::new(
				egui::RichText::new(
					tr("Fields ({n})").replace("{n}", &vars.len().to_string()),
				)
				.strong(),
			)
			.id_salt("vars")
			.default_open(true)
			.show(ui, |ui| {
				ui.label(egui::RichText::new(summary).small().weak());
				if vars.len() > 12 {
					ui.add(egui::TextEdit::singleline(&mut self.var_filter)
						.hint_text(tr("find a variable"))
						.desired_width(f32::INFINITY));
				}
				let f = self.var_filter.to_lowercase();
				insert = egui::ScrollArea::vertical()
					.id_salt("vars-scroll")
					.max_height(ui.available_height())
					.show(ui, |ui| variable_rows(ui, vars, &f))
					.inner
					.map(|name| (name, false));
			});
		} else {
			ui.add_space(8.0);
			ui.label(egui::RichText::new(tr(
				"No data yet. Use Read data… to open a file; its variables appear here.",
			))
			.small()
			.weak());
			ui.add_space(epi_ui::fonts::SPACE);
			if ui.button(tr("Read data…")).clicked() {
				self.dialog = Dialog::for_command("READ");
				self.start_read_from_last();
			}
		}
		insert
	}
}

/// The command bar: Read first (every analysis starts with it), then the
/// commands most people need (Common), then one menu per Epi Info 7 command folder, named in words (Frequencies, Linear
/// Regression…). Graphs has a menu of its own, one entry per chart type;
/// Clean and Maps gather commands Sieben adds. The commands themselves stay
/// in capitals, in the dialogs and the program.
pub(super) fn command_menus(
	ui: &mut egui::Ui,
	dialog: &mut Option<Dialog>,
	insert: &mut Option<(String, bool)>,
) {
	if epi_ui::primary_button(ui, tr("Read data…"))
		.on_hover_text(tr("Open a data file (READ). Ctrl+O"))
		.clicked() || (dialog.is_none()
		&& ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::O)))
	{
		*dialog = Dialog::for_command("READ");
	}
	ui.add_space(epi_ui::fonts::SPACE_S);
	ui.menu_button(tr("Common"), |ui| {
		command_group(ui, (&common_commands(), COMMON_BREAKS), dialog, insert);
	});
	for (group, cmds) in COMMANDS.iter().filter(|(g, _)| !MORE_GROUPS.contains(g)) {
		let breaks = match *group {
			"Statistics" => STATISTICS_BREAKS,
			"Variables" => VARIABLES_BREAKS,
			_ => &[],
		};
		ui.menu_button(tr(group), |ui| {
			command_group(ui, (cmds, breaks), dialog, insert);
		});
	}
	ui.menu_button(tr("More"), |ui| {
		for (i, (group, cmds)) in
			COMMANDS.iter().filter(|(g, _)| MORE_GROUPS.contains(g)).enumerate()
		{
			if i > 0 {
				ui.separator();
			}
			ui.label(egui::RichText::new(tr(group)).strong());
			command_group(ui, (cmds, &[]), dialog, insert);
		}
	});
}

/// What Epi Info 7's command tree calls a command (user guide ch. 9).
pub(super) fn tree_name(label: &str) -> &str {
	match label {
		"READ" => "Read",
		"RELATE" => "Relate",
		"WRITE" => "Write (Export)",
		"MERGE" => "Merge",
		"DELETE" => "Delete Records",
		"UNDELETE" => "Undelete Records",
		"DEFINE" => "Define",
		"UNDEFINE" => "Undefine",
		"ASSIGN" => "Assign",
		"RECODE" => "Recode",
		"DISPLAY" => "Display",
		"DESCRIBE" => "Describe",
		"TABLE1" => "Table 1",
		"HIDE" => "Hide",
		"UNHIDE" => "Unhide",
		"SELECT" => "Select",
		"IF" => "If",
		"SORT" => "Sort",
		"CANCEL SORT" => "Cancel Sort",
		"LIST" => "List",
		"FREQ" => "Frequencies",
		"TABLES" => "Tables",
		"MEANS" => "Means",
		"TTEST" => "T-Test",
		"CORRELATE" => "Correlation",
		"REMOVE EMPTY" => "Remove empty records and variables",
		"DUPLICATES" => "Find duplicates",
		"CLEANNAMES" => "Clean names",
		"CLEANAGE" => "Clean ages",
		"CLEANDATE" => "Clean dates",
		"CLEANTEXT" => "Clean text",
		"RESHAPE" => "Reshape",
		"KEEP" => "Keep variables",
		"DROP" => "Drop variables",
		"RENAME" => "Rename variable",
		"SUMMARIZE" => "Summarize",
		"MATCH" => "Match",
		"MAP (areas)" => "Map (Areas)",
		"MAP (points)" => "Map (Points)",
		"NEAREST" => "Nearest",
		"CLUSTERS" => "Space-time clusters",
		"LOGISTIC" => "Logistic Regression",
		"LOGISTIC (matched)" => "Logistic Regression (Matched)",
		"REGRESS" => "Linear Regression",
		"KMSURVIVAL" => "Kaplan-Meier Survival",
		"COXPH" => "Cox Proportional Hazards",
		"HEADER" => "Heading",
		"TYPEOUT" => "Note",
		"RUNPGM" => "Run another program",
		"DIALOG" => "Ask a question",
		"SET" => "Settings",
		// "GRAPH Epi Curve" → "Epi Curve"
		other => other.strip_prefix("GRAPH ").unwrap_or(other),
	}
}

/// Is the command in the menus? These still work in a program and are in the
/// command reference, but there is an easier way in the window: Save report
/// above Output, and Run selection.
pub(super) fn in_menu(label: &str) -> bool {
	!matches!(label, "ROUTEOUT" | "CLOSEOUT" | "QUIT")
}

/// One command menu: a click opens the command's dialog, or inserts its
/// template when it has none. A thin line stands above each of `breaks`.
/// Commands Sieben adds carry a NEW mark; Epi Info 7 commands Sieben extends
/// say so in their hover help.
pub(super) fn command_group(
	ui: &mut egui::Ui,
	(cmds, breaks): (&[Command<'_>], &[&str]),
	dialog: &mut Option<Dialog>,
	insert: &mut Option<(String, bool)>,
) {
	ui.set_min_width(240.0);
	for (label, help, example, template) in cmds.iter().filter(|c| in_menu(c.0)) {
		if breaks.contains(label) {
			ui.separator();
		}
		let name = tree_name(label);
		let note = NOT_IN_EPI_INFO_7.iter().find(|(n, _)| *n == name).map(|(_, h)| *h);
		let added = note.is_some_and(|h| h.starts_with(ADDED_IN_SIEBEN));
		let row = ui
			.add(egui::Button::selectable(
				false,
				menu_label(ui, tr(name), purpose(label), added),
			))
			.on_hover_ui(|ui| {
				ui.label(tr(help));
				ui.monospace(*example);
				if let Some(note) = note {
					ui.label(egui::RichText::new(tr(note)).small().weak());
				}
			});
		if row.clicked() {
			match Dialog::for_command(label) {
				Some(d) => *dialog = Some(d),
				None => *insert = Some((template.to_string(), true)),
			}
			ui.close();
		}
	}
}

/// A few words after a command's name in its menu, where the name does not say
/// what it does.
fn purpose(label: &str) -> &'static str {
	match label {
		"DESCRIBE" => tr("overview, missing values"),
		"TABLES" => tr("exposure and outcome"),
		"MATCH" => tr("matched case-control"),
		"MEANS" => tr("compare groups, ANOVA"),
		"TTEST" => tr("two groups, or paired"),
		"CORRELATE" => tr("two or more numbers"),
		"REGRESS" => tr("number outcome"),
		"LOGISTIC" => tr("yes/no outcome"),
		"RELATE" => tr("add columns"),
		"MERGE" => tr("add or update records"),
		"HEADER" => tr("title of a part"),
		"TYPEOUT" => tr("your own text"),
		"HIDE" => tr("leave out of lists"),
		"UNHIDE" => tr("show in lists again"),
		"UNDEFINE" => tr("remove a variable you made"),
		"RUNPGM" => tr("inside this one"),
		"DIALOG" => tr("and use the answer"),
		"SET" => tr("percents, missing, statistics"),
		_ => "",
	}
}

/// A menu row's text: the name, what it is for in grey, and a small NEW mark
/// after commands Sieben adds.
pub(super) fn menu_label(
	ui: &egui::Ui,
	name: &str,
	purpose: &str,
	added: bool,
) -> egui::text::LayoutJob {
	let mut job = egui::text::LayoutJob::default();
	let body = egui::TextStyle::Body.resolve(ui.style());
	job.append(name, 0.0, egui::TextFormat::simple(body.clone(), ui.visuals().text_color()));
	if !purpose.is_empty() {
		let grey = egui::TextFormat::simple(body.clone(), ui.visuals().weak_text_color());
		job.append(purpose, epi_ui::fonts::SPACE_S, grey);
	}
	if added {
		let mut font = body;
		font.size *= 0.75;
		font.family = egui::FontFamily::Name(epi_ui::fonts::BOLD.into());
		let format = egui::TextFormat {
			valign: egui::Align::Center,
			..egui::TextFormat::simple(font, ui.visuals().hyperlink_color)
		};
		job.append(tr("NEW"), epi_ui::fonts::SPACE_S, format);
	}
	job
}

/// The fields matching the search, one per row. Returns the name clicked.
pub(super) fn variable_rows(ui: &mut egui::Ui, vars: &[Variable], filter: &str) -> Option<String> {
	let mut clicked = None;
	ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
	for var in vars.iter().filter(|v| v.matches(filter)) {
		let label = var.label(ui);
		let r = ui.selectable_label(false, label).on_hover_text(
			var.prompt.as_ref().map_or_else(
				|| format!("{} — click to insert", var.kind),
				|prompt| format!("{prompt}\n{} — click to insert", var.kind),
			),
		);
		if r.clicked() {
			clicked = Some(var.name.clone());
		}
	}
	clicked
}
