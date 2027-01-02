use super::running::{block_to_show, first_new_line};
use super::*;

#[test]
fn statistics_menu_follows_the_work_and_new_badges_match_tree_rows() {
	let menu = |name: &str| COMMANDS.iter().find(|(group, _)| *group == name).unwrap().1;
	let labels: Vec<&str> = menu("Statistics").iter().map(|c| c.0).collect();
	// describe, compare proportions, compare means, then relate numbers
	let describe = ["LIST", "FREQ", "DESCRIBE", "TABLE1", "SUMMARIZE"];
	let compare = ["TABLES", "MATCH", "MEANS", "TTEST", "CORRELATE"];
	assert_eq!(labels, [&describe[..], &compare[..]].concat());
	assert!(STATISTICS_BREAKS.iter().all(|b| labels.contains(b)));
	let variables: Vec<_> = menu("Variables").iter().map(|c| c.0).collect();
	assert_eq!(
		variables,
		["DISPLAY", "Change type", "RECODE", "DEFINE", "ASSIGN", "RENAME", "KEEP", "DROP"]
	);
	assert_eq!(VARIABLES_BREAKS, &["DEFINE", "RENAME"]);
	assert!(COMMON_BREAKS.iter().all(|b| COMMON.contains(b)));
	for (label, _) in NOT_IN_EPI_INFO_7 {
		assert_eq!(
			COMMANDS.iter()
				.flat_map(|(_, commands)| commands.iter())
				.filter(|command| tree_name(command.0) == *label)
				.count(),
			1,
			"{label}"
		);
	}
}

#[test]
fn headings_only_for_commands_that_printed() {
	let source = "READ {a.csv}\nDEFINE X NUMERIC\nFREQ ILL\n";
	let output = "old run\nREAD a.csv: 4 records\nILL counts\n";
	let from = "old run\n".len();
	let read = from;
	let define = output.find("ILL").unwrap();
	let starts = [(0, 1), (read, 1), (define, 2), (define, 3)];
	let got = command_headings(output, from, &starts, source);
	assert_eq!(
		got,
		vec![(read, 1, "READ {a.csv}".to_string()), (define, 3, "FREQ ILL".to_string())]
	);
}

#[test]
fn giving_up_a_program_removes_its_recovery_file() {
	let mut app = App::new(None, None);
	app.program = "READ {a.csv}".into();
	assert!(app.autosave_due(), "typed text is kept");
	app.autosaved.clone_from(&app.program);
	app.owns_recovery = true;
	assert!(!app.autosave_due(), "nothing new to keep");
	// what "Don't save" and Save do
	app.saved_program.clone_from(&app.program);
	assert!(app.autosave_due() && !app.keeps_recovery());
}

#[test]
fn typed_program_counts_as_unsaved_until_saved() {
	let mut app = App::new(None, None);
	assert!(!app.unsaved());
	app.program = "FREQ ILL".into();
	assert!(app.unsaved());
	let dir = tempfile::tempdir().unwrap();
	app.path = dir.path().join("p.pgm").display().to_string();
	assert!(app.save());
	assert!(!app.unsaved());
}

#[test]
fn output_history_keeps_prior_runs_when_browsing_and_running_again() {
	let mut app = App::new(None, None);
	app.run_history_example("TYPEOUT \"First report\"");
	app.run_history_example("TYPEOUT \"Second report\"");
	assert_eq!(app.history.len(), 1);
	assert_eq!(app.viewed_run, 1);
	app.viewed_run = 0;
	let (blocks, _, run) = app.viewed_output();
	assert!(matches!(blocks, [Block::Heading(h), Block::Typeout { plain, .. }]
				if h == "TYPEOUT \"First report\"" && plain.contains("First report")));
	assert_eq!(run.unwrap().did, "TYPEOUT \"First report\"");
	app.run_history_example("TYPEOUT \"Third report\"");
	assert_eq!(app.viewed_run, 2);
	assert_eq!(app.history[1].run.source, "TYPEOUT \"Second report\"");
	assert_eq!(app.viewed_output().2.unwrap().source, app.program);
}

#[test]
fn output_header_draws_a_bookmark_label() {
	let mut app = App::new(None, None);
	app.run_history_example("TYPEOUT \"Report\"");
	let ctx = egui::Context::default();
	epi_ui::fonts::install(&ctx);
	let mut out = ctx.run_ui(Default::default(), |ui| app.output_header(ui));
	assert!(out.shapes.iter().any(|shape| {
		matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == "Bookmark")
	}));
	out.textures_delta.clear();
}

#[test]
fn a_run_is_named_by_what_it_did_and_never_shows_a_password() {
	let name = |src: &str| {
		let program = epi_analysis::program::parse(src);
		crate::running::what_it_did(src, program.as_deref().unwrap_or_default())
	};
	assert_eq!(name("READ {a.csv}\nFREQ ILL"), "FREQ ILL");
	assert_eq!(name("READ {a.csv}"), "READ {a.csv}");
	assert_eq!(name(""), "Empty program");
	let read = "READ {postgres://ana:secret@host/db}:cases";
	for src in [read.to_string(), format!("FREQ ILL\n{}", read.replace("READ", "MERGE"))] {
		assert!(!name(&src).contains("secret"), "{}", name(&src));
	}
}

/// Every text drawn.
fn texts(out: &egui::FullOutput) -> Vec<String> {
	out.shapes
		.iter()
		.filter_map(|s| match &s.shape {
			egui::Shape::Text(t) => Some(t.galley.text().to_string()),
			_ => None,
		})
		.collect()
}

#[test]
fn a_bookmark_has_a_name_and_stands_first_in_history() {
	let mut app = App::new(None, None);
	app.run_history_example("TYPEOUT \"First\"\nTYPEOUT \"b\"\nTYPEOUT \"c\"");
	app.run_history_example("TYPEOUT \"Second\"");
	assert_eq!(app.history[0].run.did, "TYPEOUT \"First\", TYPEOUT \"b\" and 1 more");
	app.viewed_run = 0;
	let ctx = egui::Context::default();
	epi_ui::fonts::install(&ctx);
	let frame = |app: &mut App, events: Vec<egui::Event>| {
		let input = egui::RawInput { events, ..Default::default() };
		let mut out = ctx.run_ui(input, |ui| {
			ui.horizontal(|ui| app.output_header(ui));
		});
		out.textures_delta.clear();
		out
	};
	let out = frame(&mut app, vec![]);
	let at = out.shapes.iter().find_map(|s| match &s.shape {
		egui::Shape::Text(t) if t.galley.text() == "Bookmark" => {
			Some(t.visual_bounding_rect().center())
		}
		_ => None,
	});
	let click = |pressed| egui::Event::PointerButton {
		pos: at.unwrap(),
		button: egui::PointerButton::Primary,
		pressed,
		modifiers: Default::default(),
	};
	frame(&mut app, vec![egui::Event::PointerMoved(at.unwrap()), click(true)]);
	frame(&mut app, vec![click(false)]);
	frame(&mut app, vec![]);
	// typing replaces the name offered
	frame(&mut app, vec![egui::Event::Text("Final table".into())]);
	assert_eq!(app.bookmarks.values().collect::<Vec<_>>(), ["Final table"]);

	let mut out = ctx.run_ui(Default::default(), |ui| app.history_items(ui));
	out.textures_delta.clear();
	let listed = texts(&out);
	assert_eq!(listed[0], "Final table", "{listed:?}");
	assert!(listed[1].ends_with("TYPEOUT \"Second\""), "{listed:?}");
}

#[test]
fn graphs_grow_to_the_chosen_size_and_never_past_the_pane() {
	let widths = |pane| [0, 1, 2, 3].map(|size| graph_width(pane, size));
	assert_eq!(widths(2324.0), [600.0, 900.0, 1400.0, 2300.0]);
	assert_eq!(widths(824.0), [600.0, 800.0, 800.0, 800.0]);
	assert_eq!(widths(100.0), [240.0; 4]);
}

#[test]
fn undo_clear_restores_program_and_path() {
	let mut app = App::new(None, None);
	app.program = "LIST AGE".into();
	app.path = "survey.pgm".into();
	app.clear_program();
	assert!(app.program.is_empty() && app.path.is_empty());
	app.undo_clear();
	assert_eq!(app.program, "LIST AGE");
	assert_eq!(app.path, "survey.pgm");
	assert!(app.cleared.is_none());
}

#[test]
fn tree_uses_epi_info_7_names_and_graph_opens_its_dialog() {
	for (group, commands) in COMMANDS.iter().filter(|(g, _)| *g != "Graphs") {
		for (label, ..) in commands.iter().filter(|c| in_menu(c.0)) {
			let name = tree_name(label);
			assert!(
				name != *label || !label.chars().all(|c| !c.is_lowercase()),
				"{group}: {label} has no Epi Info 7 name"
			);
		}
	}
	assert_eq!(tree_name("FREQ"), "Frequencies");
	assert_eq!(tree_name("REGRESS"), "Linear Regression");
	let (_, graphs) = COMMANDS.iter().find(|(g, _)| *g == "Graphs").unwrap();
	for (label, ..) in *graphs {
		assert!(Dialog::for_command(label).is_some(), "{label}");
		assert!(!tree_name(label).starts_with("GRAPH"), "{label}");
	}
	assert_eq!(tree_name("GRAPH Box Plot"), "Box Plot");
}

/// A label that is not a command would silently leave the Common menu.
#[test]
fn every_common_command_has_a_dialog() {
	let commands = common_commands();
	assert_eq!(commands.len(), COMMON.len());
	for (label, ..) in commands {
		assert!(Dialog::for_command(label).is_some(), "{label}");
	}
}

#[test]
fn help_examples_parse() {
	for (_, commands) in COMMANDS {
		for (label, _, example, _) in *commands {
			parse(example).unwrap_or_else(|e| panic!("{label}: {e:?}"));
		}
	}
}

const PROG: &str = "READ {a.csv}\nFREQ ILL\nTABLES A B\n\nMEANS AGE";

#[test]
fn cursor_runs_its_line() {
	// cursor inside "FREQ ILL" (line 2), no selection
	let at = PROG.find("ILL").unwrap();
	let (src, label) = selected_lines(PROG, at, at).unwrap();
	assert_eq!(label, "line 2");
	assert_eq!(src, "\nFREQ ILL");
}

#[test]
fn selection_widens_to_whole_lines() {
	let a = PROG.find("ILL").unwrap();
	let b = PROG.find(" B").unwrap();
	let (src, label) = selected_lines(PROG, b, a).unwrap(); // either direction
	assert_eq!(label, "lines 2–3");
	assert_eq!(src, "\nFREQ ILL\nTABLES A B");
	// parsed, the commands keep the editor's line numbers
	let p = epi_analysis::program::parse(&src).unwrap();
	assert_eq!(p.iter().map(|l| l.line).collect::<Vec<_>>(), [2, 3]);
}

/// A command clicked on the left goes after the cursor's line, not
/// into the middle of a word.
#[test]
fn command_goes_after_the_cursor_line() {
	let ctx = egui::Context::default();
	let mut app = App::new(None, None);
	app.program = "DEFINE ratio NUMERIC\nLIST".into();
	let mut s = egui::text_edit::TextEditState::default();
	s.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(9))));
	s.store(&ctx, editor_id());
	app.insert(&ctx, "TYPEOUT \"Note\"", true);
	assert_eq!(app.program, "DEFINE ratio NUMERIC\nTYPEOUT \"Note\"\nLIST");
	// at the very end, without a final newline
	app.program = "FREQ ILL".into();
	app.insert(&ctx, "LIST", true);
	assert!(app.program.starts_with("FREQ ILL\nLIST"), "{:?}", app.program);
}

#[test]
fn selection_ending_at_a_line_start_stops_before_it() {
	let a = 0;
	let b = PROG.find("FREQ").unwrap(); // start of line 2
	assert_eq!(selected_lines(PROG, a, b).unwrap().1, "line 1");
}

#[test]
fn blank_line_runs_nothing() {
	let at = PROG.find("\n\n").unwrap() + 1;
	assert!(selected_lines(PROG, at, at).is_none());
}

#[test]
fn output_file_names() {
	let base = std::path::Path::new("/work");
	let file = |path: &str| {
		let format = super::report::Format::WebPage;
		let report = super::report::SaveReport {
			format,
			path: path.into(),
			..Default::default()
		};
		report.file(base)
	};
	assert_eq!(file("report"), PathBuf::from("/work/report.html"));
	assert_eq!(file("out/Oswego.HTML"), PathBuf::from("/work/out/Oswego.HTML"));
	let home = epi_data::home().unwrap();
	assert_eq!(file("~/Documents/EpiInfo/a"), home.join("Documents/EpiInfo/a.html"));
}

#[test]
fn print_page_preserves_the_current_program_as_literal_text() {
	let program = "\n  TYPEOUT \"</code><script>& é\"\n\tFREQ Age\n";
	let page = program_print_page(program, "Cases & visits.pgm").unwrap();
	let html = std::fs::read_to_string(&page).unwrap();
	assert!(html.contains("<title>Cases &amp; visits.pgm</title>"));
	assert!(html.contains("<pre><code>\n  TYPEOUT \"&lt;/code&gt;&lt;script&gt;&amp; é\"\n\tFREQ Age\n</code></pre>"));
	assert!(html.contains("window.print()"));
}

#[test]
fn output_page_has_results_graphs_and_program() {
	let chart = epi_graph::Chart {
		title: "Onset".into(),
		x_title: String::new(),
		y_title: String::new(),
		kind: epi_graph::Kind::Pie { slices: vec![("A".into(), 1.0)] },
	};
	let blocks = [
		Block::Note("Ran line 2".into()),
		Block::Text("ILL  <Yes>\n".into()),
		Block::Graph(0),
		Block::Error("x".into()),
	];
	let html = output_html("oswego", &blocks, &[chart], "FREQ ILL");
	assert!(html.starts_with("<!doctype html>"));
	assert!(html.contains("<pre>ILL  &lt;Yes&gt;</pre>"));
	assert!(html.contains("<figure><svg"));
	assert!(html.contains("<p class=\"error\">Error: x</p>"));
	assert!(html.contains("<summary>Program</summary><pre>FREQ ILL</pre>"));
}

#[test]
fn stopping_keeps_completed_output() {
	let mut app = App::new(None, None);
	app.program =
		"TYPEOUT \"Kept\"\nDIALOG \"Continue?\" TARGET TEXTINPUT\nTYPEOUT \"Skipped\""
			.into();
	app.run();
	let run = app.running.take().unwrap();
	let (_, reply) = run.questions.recv_timeout(Duration::from_secs(5)).unwrap();
	assert!(run.status().starts_with("Running DIALOG (line 2)… "));
	run.progress.stop.store(true, Ordering::Relaxed);
	reply.send(Some("yes".into())).unwrap();
	let result = run.done.recv_timeout(Duration::from_secs(5)).unwrap();
	app.finish(run, result);
	assert!(app.status.starts_with("Stopped after 2 of 3 commands, "));
	let html = output_html("Stopped", &app.output, &[], "");
	assert!(html.contains("Kept"));
	assert!(!html.contains("Skipped"));
}

#[test]
fn timing_is_kept_in_saved_output() {
	let mut app = App::new(None, None);
	app.run_history_example("SET TIMING = ON\nTYPEOUT \"Summary\"");
	assert!(app.status.starts_with("Ran 2 commands in "));
	let html = output_html("Timing", &app.output, &[], "");
	assert_eq!(html.matches("<pre class=\"timing\">  (").count(), 2);
}

#[test]
fn output_page_keeps_typeout_styling() {
	let blocks = [Block::Typeout {
		html: "<FONT SIZE=\"12\" COLOR=\"RED\"><B>Hi</B></FONT><BR/>".into(),
		plain: "Hi".into(),
	}];
	let html = output_html("t", &blocks, &[], "");
	assert!(html.contains("<FONT SIZE=\"12\" COLOR=\"RED\"><B>Hi</B></FONT><BR/>"), "{html}");
}

#[test]
fn table1_output_page_uses_a_table() {
	let cases = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
		.join("../../crates/epi-analysis/tests/cases.csv");
	let mut app = App::new(None, None);
	app.run_history_example(&format!(
		"READ {{{}}}\nSELECT AGE >= 18\nTABLE1 VILLAGE BY ILL PVALUE",
		cases.display()
	));
	let html = output_html("Table 1", &app.output, &[], "");
	assert!(html.contains("<table><tr><th>Variable</th>"), "{html}");
	assert!(html.contains("<th>Overall</th><th>p-value</th>"), "{html}");
	assert!(html.contains("<tr><td>VILLAGE</td>"), "{html}");
	assert!(html.contains("<tr><td>N</td><td>1</td><td>2</td><td>3</td>"), "{html}");
}

#[test]
fn output_page_keeps_means_as_plain_text() {
	let table = epi_analysis::report::FrequencyOutput {
		range: 0..0,
		rows: Vec::new(),
		header_rows: Vec::new(),
		missing: 0,
		tail: String::new(),
		statistic: String::new(),
		web_table: false,
	};
	let blocks = [Block::Frequency(table, "AGE\n  Mean < 40\n".into())];
	let html = output_html("t", &blocks, &[], "");
	assert!(html.contains("<pre>AGE\n  Mean &lt; 40</pre>"), "{html}");
	assert!(!html.contains("<table>"));
}

#[test]
fn dialog_waits_for_the_answer() {
	let cases = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
		.join("../../crates/epi-analysis/tests/cases.csv");
	let mut app = App::new(None, None);
	app.program = format!("READ {{{}}}\nDIALOG \"Which village?\" V DBVALUES cases VILLAGE\nSELECT VILLAGE = V\nLIST NAME\n", cases.display());
	let ctx = egui::Context::default();
	let frame = |app: &mut App| {
		let mut out = ctx.run_ui(Default::default(), |ui| {
			app.ctx = Some(ui.ctx().clone());
			app.poll_run();
			app.dialog_box(ui.ctx());
		});
		out.textures_delta.clear();
	};
	let wait_for = |app: &mut App, ready: fn(&App) -> bool, message: &str| {
		let deadline = Instant::now() + Duration::from_secs(10);
		while !ready(app) {
			assert!(Instant::now() < deadline, "{message}");
			frame(app);
			if !ready(app) {
				std::thread::sleep(Duration::from_millis(5));
			}
		}
	};
	app.run();
	wait_for(&mut app, |app| app.asking.is_some(), "the dialog did not appear");
	let a = app.asking.as_ref().unwrap();
	assert_eq!(a.ask.kind, AskKind::Choice(vec!["Demoso".into(), "Loikaw".into()]));
	// The program stays suspended across frames and until we send a reply.
	for _ in 0..30 {
		frame(&mut app);
	}
	assert!(app.asking.is_some() && app.running.is_some());
	assert!(matches!(
		app.running.as_ref().unwrap().done.recv_timeout(Duration::from_millis(150)),
		Err(std::sync::mpsc::RecvTimeoutError::Timeout)
	));
	let a = app.asking.take().unwrap();
	a.reply.send(Some("Loikaw".into())).unwrap();
	wait_for(&mut app, |app| app.running.is_none(), "the program did not finish");
	let text: String = app
		.output
		.iter()
		.filter_map(|b| if let Block::Text(t) = b { Some(t.as_str()) } else { None })
		.collect();
	assert!(
		text.contains("V = Loikaw")
			&& text.contains("Daw Mya")
			&& !text.contains("Ko Aung"),
		"{text}"
	);
	// the session goes on: running a selection uses V
	assert!(app.session.as_ref().unwrap().data.as_ref().unwrap().column("V").is_some());
}

/// Draw Output and say how far down the window `text` is.
fn height_of(ctx: &egui::Context, app: &mut App, text: &str) -> Option<f32> {
	fn find(shape: &egui::Shape, text: &str) -> Option<f32> {
		match shape {
			egui::Shape::Text(t) if t.galley.text().contains(text) => Some(t.pos.y),
			egui::Shape::Vec(all) => all.iter().find_map(|s| find(s, text)),
			_ => None,
		}
	}
	let mut found = None;
	for frame in 0..40 {
		let input = egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(1000.0, 600.0),
			)),
			time: Some(ctx.input(|i| i.time) + f64::from(frame.min(1)) * 0.1),
			..Default::default()
		};
		let mut out = ctx.run_ui(input, |ui| app.output_panel(ui));
		out.textures_delta.clear();
		found = out.shapes.iter().find_map(|s| find(&s.shape, text));
	}
	found.filter(|y| (0.0..600.0).contains(y))
}

fn finish_run(app: &mut App) {
	let worker = app.running.take().expect("a run started");
	let result = worker.done.recv_timeout(Duration::from_secs(20)).expect("it ended");
	app.finish(worker, result);
}

#[test]
fn output_opens_at_the_new_result() {
	let cases = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
		.join("../../crates/epi-analysis/tests/cases.csv");
	let ctx = egui::Context::default();
	let mut app = App::new(None, None);
	let long = "FREQ AGE\nMEANS AGE ILL\n".repeat(6);
	app.program = format!("READ {{{}}}\n{long}", cases.display());
	app.run();
	finish_run(&mut app);
	// a first run opens at its top
	assert!(height_of(&ctx, &mut app, "READ {").is_some());

	// Insert & Run, in the middle of the program
	let mut state = egui::text_edit::TextEditState::default();
	let at = app.program.find("FREQ").unwrap();
	let after = app.program[..at + long.len() / 2].chars().count() - 2;
	state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(
		after,
	))));
	state.clone().store(&ctx, editor_id());
	let line = app.insert(&ctx, "TABLES VILLAGE ILL", true);
	assert_eq!(app.program.lines().nth(line - 1), Some("TABLES VILLAGE ILL"));
	app.run_inserted(line);
	finish_run(&mut app);
	let y = height_of(&ctx, &mut app, "TABLES VILLAGE ILL").expect("the new result shows");
	assert!(y < 150.0, "at the top of Output, not at {y}");

	// a line typed at the end, then Run all
	app.program.push_str("FREQ VILLAGE\nMEANS AGE VILLAGE\nMEANS AGE\n");
	app.run();
	finish_run(&mut app);
	assert!(height_of(&ctx, &mut app, "FREQ VILLAGE").is_some());

	// Run selection adds to the results and shows what it added
	let last = app.program.trim_end().chars().count();
	state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(
		last,
	))));
	state.clone().store(&ctx, editor_id());
	app.run_selection(&ctx);
	finish_run(&mut app);
	assert!(height_of(&ctx, &mut app, "Ran ").is_some());

	// an error is shown, not left below the fold
	app.program.push_str("FREQ NOTHERE\n");
	app.run();
	finish_run(&mut app);
	assert!(height_of(&ctx, &mut app, "Error: ").is_some());
}

#[test]
fn a_changed_program_opens_at_its_first_new_line() {
	assert_eq!(first_new_line("A\nB\n", "A\nB\nC\n"), Some(3));
	assert_eq!(first_new_line("A\nB\n", "A\nX\nB\n"), Some(2));
	assert_eq!(first_new_line("A\nB", "A\nB\n\n"), None);
	let results = [(1, 0), (4, 6)];
	assert_eq!(block_to_show(Opens::AtLine(2), &results), Some(6));
	assert_eq!(block_to_show(Opens::AtLine(9), &results), Some(6));
	assert_eq!(block_to_show(Opens::Top, &results), None);
}

/// How far the wide result has moved to the left, frame by frame.
fn wide_positions(
	ctx: &egui::Context,
	app: &mut App,
	clock: &mut f64,
	steps: &[Vec<egui::Event>],
) -> Vec<f32> {
	fn left(shape: &egui::Shape) -> Option<f32> {
		match shape {
			egui::Shape::Text(t) if t.galley.text().contains("WIDE1") => Some(t.pos.x),
			egui::Shape::Vec(all) => all.iter().find_map(left),
			_ => None,
		}
	}
	let mut at = Vec::new();
	for events in steps {
		*clock += 0.02;
		let input = egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(1000.0, 600.0),
			)),
			time: Some(*clock),
			events: events.clone(),
			..Default::default()
		};
		let mut out = ctx.run_ui(input, |ui| app.output_panel(ui));
		out.textures_delta.clear();
		at.extend(out.shapes.iter().find_map(|s| left(&s.shape)));
	}
	at
}

/// A result of 60 lines and 39 columns, or longer.
fn wide_app(lines: usize) -> App {
	let mut text = String::new();
	for r in 0..lines {
		for c in 1..40 {
			let cell = if r == 0 { format!("WIDE{c}") } else { format!("{r}.{c}") };
			text += &format!("{cell:<12}");
		}
		text.push('\n');
	}
	let mut app = App::new(None, None);
	app.output.push(Block::Text(text));
	app
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
	egui::Event::PointerButton {
		pos,
		button: egui::PointerButton::Primary,
		pressed,
		modifiers: egui::Modifiers::NONE,
	}
}

/// It is drawn in every frame and only ever goes further to the left.
fn slides(at: &[f32], frames: usize) {
	assert_eq!(at.len(), frames, "gone from some frames: {at:?}");
	assert!(at.windows(2).all(|w| w[1] <= w[0] + 0.5), "it jumps back: {at:?}");
	assert!(at[0] - at[at.len() - 1] > 100.0, "it does not move: {at:?}");
}

#[test]
fn a_wide_result_follows_the_mouse() {
	use egui::Event::PointerMoved;
	// drawn whole, in parts, and in parts of which some are off screen
	for lines in [20, 60, 900] {
		let (ctx, mut app, mut clock) = (egui::Context::default(), wide_app(lines), 0.0);
		wide_positions(&ctx, &mut app, &mut clock, &vec![vec![]; 5]);
		let from = egui::pos2(700.0, 150.0);
		let mut steps = vec![
			vec![PointerMoved(from)],
			vec![PointerMoved(from)],
			vec![button(from, true)],
		];
		steps.extend((1..=40)
			.map(|k| vec![PointerMoved(from - egui::vec2(15.0 * k as f32, 0.0))]));
		let at = wide_positions(&ctx, &mut app, &mut clock, &steps);
		slides(&at, steps.len());
		let moved = at[0] - at[at.len() - 1];
		assert!((moved - 600.0).abs() < 20.0, "600 to the left, not {moved}");
	}
}

#[test]
fn a_wide_result_follows_shift_and_wheel() {
	for lines in [20, 60, 900] {
		let (ctx, mut app, mut clock) = (egui::Context::default(), wide_app(lines), 0.0);
		let mut steps = vec![vec![egui::Event::PointerMoved(egui::pos2(500.0, 150.0))]; 5];
		for _ in 0..8 {
			steps.push(vec![egui::Event::MouseWheel {
				unit: egui::MouseWheelUnit::Line,
				delta: egui::vec2(0.0, -1.0),
				phase: egui::TouchPhase::Move,
				source: egui::MouseWheelSource::Wheel,
				modifiers: egui::Modifiers::SHIFT,
			}]);
			steps.extend(vec![vec![]; 3]);
		}
		slides(&wide_positions(&ctx, &mut app, &mut clock, &steps), steps.len());
	}
}

/// The bar under the result: found by trying, as its place depends on the style.
#[test]
fn a_wide_result_follows_its_scroll_bar() {
	use egui::Event::PointerMoved;
	let moves = (330..800).step_by(4).any(|y| {
		let (ctx, mut app, mut clock) = (egui::Context::default(), wide_app(60), 0.0);
		wide_positions(&ctx, &mut app, &mut clock, &vec![vec![]; 5]);
		let from = egui::pos2(80.0, y as f32);
		let mut steps = vec![
			vec![PointerMoved(from)],
			vec![PointerMoved(from)],
			vec![button(from, true)],
		];
		steps.extend((1..=20)
			.map(|k| vec![PointerMoved(from + egui::vec2(10.0 * k as f32, 0.0))]));
		let at = wide_positions(&ctx, &mut app, &mut clock, &steps);
		// to the right on the bar, so the result goes to the left
		let bar = at.last().is_some_and(|last| at[0] - last > 100.0);
		if bar {
			slides(&at, steps.len());
		}
		bar
	});
	assert!(moves, "no scroll bar found under the result");
}

#[test]
fn reshape_centres_after_the_grid_has_measured_its_columns() {
	let ctx = egui::Context::default();
	epi_ui::fonts::install(&ctx);
	ctx.set_zoom_factor(1.0);
	let mut app = App::new(None, None);
	let names = ["Site", "Day1", "Day2", "Day3", "Day4", "Day5", "Day6"];
	for name in names {
		app.vars.list.push(dialogs::Variable {
			name: name.into(),
			kind: "number",
			prompt: None,
		});
	}
	app.dialog = Dialog::for_command("RESHAPE");
	let id = egui::Id::unique(("dialog", tr("Reshape")));
	let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0));
	let target = screen.center() - egui::vec2(0.0, 40.0);
	for frame in 0..6 {
		let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
		let mut out = ctx.run_ui(input, |ui| app.dialog_window(ui.ctx()));
		out.textures_delta.clear();
		if frame >= 3 {
			let rect = ctx.memory(|m| m.area_rect(id)).unwrap();
			assert!(rect.center().distance(target) < 2.0, "frame {frame}: {rect:?}");
		}
	}
	let small = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 500.0));
	for frame in 0..6 {
		let input = egui::RawInput { screen_rect: Some(small), ..Default::default() };
		let mut out = ctx.run_ui(input, |ui| app.dialog_window(ui.ctx()));
		out.textures_delta.clear();
		if frame >= 3 {
			assert_eq!(out.platform_output.num_completed_passes, 1);
		}
	}
}

/// "Number the records" adds the numbers, runs, and leaves the window open.
#[test]
fn change_a_value_can_number_the_records() {
	let dir = tempfile::tempdir().unwrap();
	let file = dir.path().join("a.csv");
	std::fs::write(&file, "Village,Age\nV1,34\nV1,34\n").unwrap();
	let mut app = App::new(None, None);
	let read = format!("READ {{{}}}\n", file.display());
	app.run_history_example(&read);
	let mut change = crate::dialogs::change::Change::default();
	change.press_number();
	app.dialog = Some(Dialog::Change(Box::new(change)));
	let ctx = egui::Context::default();
	let mut out = ctx.run_ui(Default::default(), |ui| app.dialog_window(ui.ctx()));
	out.textures_delta.clear();
	assert_eq!(
		app.program,
		format!("{read}DEFINE RecordNo NUMERIC\nASSIGN RecordNo = GROUPROWINDEX()\n")
	);
	let worker = app.running.take().expect("the program is running");
	let result = worker.done.recv().unwrap();
	app.finish(worker, result);
	assert!(matches!(app.dialog, Some(Dialog::Change(_))));
	let data = app.session.as_ref().unwrap().data.as_ref().unwrap();
	assert_eq!(data.names(), ["Village", "Age", "RecordNo"]);
}

/// A wide LIST that starts near the bottom of the pane was two rows high.
#[test]
fn a_wide_list_is_high_enough_wherever_it_starts() {
	let ctx = egui::Context::default();
	let line = "a value ".repeat(60);
	let height = |rows: usize, above: f32| {
		let text = vec![line.as_str(); rows].join("\n");
		let mut height = 0.0;
		for _ in 0..3 {
			let screen = egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(900.0, 500.0),
			);
			let input =
				egui::RawInput { screen_rect: Some(screen), ..Default::default() };
			let mut out = ctx.run_ui(input, |ui| {
				egui::ScrollArea::both().auto_shrink(false).show(ui, |ui| {
					ui.add_space(above);
					let top = ui.cursor().min.y;
					results::wide_or_plain_text(ui, &text);
					height = ui.cursor().min.y - top;
				});
			});
			out.textures_delta.clear();
		}
		height
	};
	assert!(height(600, 0.0) > 350.0);
	assert!(height(600, 450.0) > 350.0, "{}", height(600, 450.0));
	assert!(height(600, 0.0) <= 500.0, "the whole box fits the pane");
	assert!(height(3, 450.0) < 150.0, "a short one stays short");
}

#[test]
fn commands_left_out_of_the_menus_still_run() {
	let dir = tempfile::tempdir().unwrap();
	let page = dir.path().join("old.html");
	let mut app = App::new(None, None);
	app.run_history_example(&format!(
		"ROUTEOUT {{{}}} REPLACE\nTYPEOUT \"In the file\"\nCLOSEOUT\nTYPEOUT \"Shown\"\nQUIT\nTYPEOUT \"Not run\"",
		page.display()
	));
	let shown = output_html("t", &app.output, &[], "");
	assert!(shown.contains("Shown") && !shown.contains("Not run"));
	let saved = std::fs::read_to_string(&page).unwrap();
	assert!(saved.contains("In the file") && !saved.contains("Shown"));
	assert!(!in_menu("QUIT") && in_menu("DIALOG"));
}
