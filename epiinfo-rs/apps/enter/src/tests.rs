use super::*;

fn ui_texts(draw: impl FnMut(&mut egui::Ui)) -> Vec<String> {
	let ctx = egui::Context::default();
	let mut out = ctx.run_ui(Default::default(), draw);
	out.textures_delta.clear();
	out.shapes
		.into_iter()
		.filter_map(|s| match s.shape {
			egui::Shape::Text(t) => Some(t.galley.text().to_string()),
			_ => None,
		})
		.collect()
}

#[test]
fn start_page_honors_design_without_a_project() {
	let mut app = App::new(None, None, None);
	for (design, tab_order, field_picker) in
		[(true, false, false), (false, true, false), (false, false, true)]
	{
		app.mode = Mode::Enter;
		start_page(&mut app, 1, design, tab_order, field_picker);
		assert_eq!(app.mode, Mode::Design);
		assert!(ui_texts(|ui| app.design_view(ui)).contains(&"New project".into()));
	}
}

#[test]
fn enter_start_only_opens_existing_projects() {
	let mut app = App::new(None, None, None);
	app.recent.clear();
	let texts = ui_texts(|ui| app.welcome(ui));
	for wanted in ["Recent projects", "Open a shared project on a server (PostgreSQL)"] {
		assert!(texts.contains(&wanted.into()), "{wanted}: {texts:?}");
	}
	for unwanted in ["New project", "Blank form", "Clinic", "Make a new project there"] {
		assert!(!texts.contains(&unwanted.into()), "{unwanted}: {texts:?}");
	}
}

/// Analysis puts data files in the shared recent list; Enter cannot open them.
#[test]
fn enter_start_lists_projects_only() {
	let mut app = App::new(None, None, None);
	app.recent = ["/x/cases.csv", "/x/survey.DB", "postgresql://me@base/clinic"]
		.map(PathBuf::from)
		.to_vec();
	let texts = ui_texts(|ui| app.welcome(ui));
	assert!(!texts.contains(&"cases.csv".into()), "{texts:?}");
	for wanted in ["survey.DB", "clinic"] {
		assert!(texts.contains(&wanted.into()), "{wanted}: {texts:?}");
	}
}

/// Beside the projects in a wide window, below them in a narrow one. The
/// server is folded away in both: most people have a key.
#[test]
fn the_way_to_a_base_has_its_own_column_in_a_wide_window() {
	for (width, shown) in [(1280.0, true), (800.0, false)] {
		let mut app = App::new(None, None, None);
		app.recent.clear();
		let ctx = egui::Context::default();
		let size = egui::vec2(width, 700.0);
		let input = egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
			..Default::default()
		};
		let mut out = ctx.run_ui(input, |ui| app.welcome(ui));
		out.textures_delta.clear();
		let left = |text: &str| {
			out.shapes.iter().find_map(|s| match &s.shape {
				egui::Shape::Text(t) if t.galley.text() == text => Some(t.pos.x),
				_ => None,
			})
		};
		let beside = left("Get a form over this Wi-Fi…").unwrap() > width / 2.0;
		assert_eq!(beside, shown, "width {width}");
		assert_eq!(left("Project address"), None, "width {width}");
	}
}

#[test]
fn designer_start_makes_project_files_only() {
	let mut app = App::new(None, None, None);
	let texts = ui_texts(|ui| app.design_view(ui));
	for wanted in ["New project", "Blank form", "Clinic", "Create"] {
		assert!(texts.contains(&wanted.into()), "{wanted}: {texts:?}");
	}
	let server = |t: &String| t.contains("server") || t.contains("PostgreSQL");
	assert!(!texts.iter().any(server), "{texts:?}");
}

/// One way to add a field and one Preview; Demo project is for the first look.
#[test]
fn each_button_is_there_once() {
	let mut app = App::new(None, None, None);
	assert!(ui_texts(|ui| app.top_bar(ui)).contains(&"Demo project".into()));

	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("once.db");
	Project::create(&path, "Study").unwrap().add_form("Case").unwrap();
	let mut app = App::new(Some(path.display().to_string()), Some("Case".into()), None);
	assert!(!ui_texts(|ui| app.top_bar(ui)).contains(&"Demo project".into()));
	app.mode = Mode::Design;
	let texts = ui_texts(|ui| app.design_view(ui));
	for (button, times) in [("+ Add field", 1), ("Preview", 1), ("Tabs", 0)] {
		let n = texts.iter().filter(|t| *t == button).count();
		assert_eq!(n, times, "{button}: {texts:?}");
	}
}

#[test]
fn switching_among_many_forms_restores_each_layout() {
	let path = std::env::temp_dir().join(format!("sieben-forms-{}.db", std::process::id()));
	let mut project = Project::create(&path, "Study").unwrap();
	for n in 0..48 {
		let mut form = project.add_form(&format!("Visit{n:02}")).unwrap();
		if n == 47 {
			project.set_paper(&mut form, (780, 1104), true).unwrap();
		}
	}
	drop(project);
	let mut app = App::new(Some(path.display().to_string()), Some("Visit47".into()), None);
	app.mode = Mode::Design;
	assert_eq!(app.forms.len(), 48);
	app.designer.new_position = Some((1, egui::Pos2::ZERO));
	for name in ["Visit00", "Visit24", "Visit47"] {
		app.open_project(Some(name));
		let form = &app.entry.as_ref().unwrap().form;
		assert_eq!(form.name, name);
		assert_eq!(form.landscape, name == "Visit47");
		assert_eq!(form.paper, if name == "Visit47" { (780, 1104) } else { (780, 1016) });
		assert!(app.designer.new_position.is_none());
	}
	drop(app);
	std::fs::remove_file(path).unwrap();
}

// RunTimeView.NextRecord loads before running Record Before; Assign
// marks the view dirty and UnRollRecord saves it on departure.
#[test]
fn record_before_assignment_on_an_existing_record_is_saved_on_departure() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let file = dir.join("before-existing.db");
	let _ = std::fs::remove_file(&file);
	model::create_demo(&file).unwrap();
	let mut app = App::new(Some(file.display().to_string()), Some("Outbreak".into()), None);
	let e = app.entry.as_mut().unwrap();
	let id = e.form.fields.iter().position(|f| f.def.name == "CaseID").unwrap();
	let name = e.form.fields.iter().position(|f| f.def.name == "Name").unwrap();
	e.buf[id] = "A1".into();
	assert!(e.save().unwrap());
	let gid = e.current_id().unwrap();
	e.cc = checkcode::parse(
		"Record\nBefore\nASSIGN Name = \"visited\"\nEnd-Before\nEnd-Record",
		"Outbreak",
	);
	assert!(e.go(Position::Record(0)).unwrap());
	let ctx = egui::Context::default();
	ctx.run_ui(Default::default(), |_| app.cc_events(&ctx)).textures_delta.clear();
	let e = app.entry.as_mut().unwrap();
	assert!(e.changed());
	assert!(e.go(Position::New).unwrap());
	assert_eq!(model::load(&e.project, &e.form, &gid).unwrap()[name], "visited");
}

#[test]
fn dialog_needs_a_new_keypress() {
	let mut app = App::new(None, None, None);
	let ctx = egui::Context::default();
	app.cc_dialogs.push((String::new(), "Check this value".into()));
	for (key, remaining) in [(egui::Key::Enter, 1), (egui::Key::Escape, 0)] {
		let event = egui::Event::Key {
			key,
			physical_key: Some(key),
			pressed: true,
			repeat: false,
			modifiers: egui::Modifiers::NONE,
		};
		let input = egui::RawInput { events: vec![event], ..Default::default() };
		ctx.run_ui(input, |_| {
			if key == egui::Key::Enter {
				app.cc_dialog_frame = ctx.cumulative_frame_nr();
			}
			app.cc_dialog_window(&ctx);
		})
		.textures_delta
		.clear();
		assert_eq!(app.cc_dialogs.len(), remaining);
	}
}

/// A message with GOTO, as CDC's samples write them: the message shows
/// once; nothing runs while it is open; after OK the cursor is back in
/// the field and the message does not come back by itself. A GOTO to a
/// field on another page runs that page's Before.
#[test]
fn a_refused_save_names_the_field_and_goes_to_its_page() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let p = dir.join("refused.db");
	let _ = std::fs::remove_file(&p);
	model::create_demo(&p).unwrap();
	let mut app = App::new(Some(p.display().to_string()), Some("Outbreak".into()), None);
	let e = app.entry.as_mut().unwrap();
	let first = e.form.fields.iter().position(|f| f.page_id == e.form.pages[0].page_id);
	let first = first.unwrap();
	e.page = e.form.pages.len() - 1;
	e.errors = vec![(first, "Name is required".into())];
	let note = app.not_saved();
	assert!(note.contains("Name is required"), "{note}");
	let ctx = egui::Context::default();
	ctx.run_ui(Default::default(), |ui| app.jump_to_problem(ui.ctx())).textures_delta.clear();
	assert_eq!(app.entry.as_ref().unwrap().page, 0);
	assert!(app.jump.is_none());
}

/// Type a project's path, Return, click a question once, Ctrl/Cmd+D.
#[test]
fn the_first_duplicate_key_works_after_typing_a_path() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let p = dir.join("typed-path.db");
	let _ = std::fs::remove_file(&p);
	model::create_demo(&p).unwrap();
	let mut app = App::new(None, None, None);
	app.mode = Mode::Design;
	app.path.clear();
	let ctx = egui::Context::default();
	epi_ui::fonts::install_for_forms(&ctx);
	let mut time = 0.0;
	let mut frame = |app: &mut App, events: Vec<egui::Event>| {
		time += 0.05;
		let mut input = egui::RawInput {
			events,
			time: Some(time),
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(1280.0, 800.0),
			)),
			..Default::default()
		};
		canvas::route_text_clipboard(&ctx, &mut input);
		let mut out = ctx.run_ui(input, |ui| app.frame_body(ui));
		out.textures_delta.clear();
		out.shapes
	};
	let key = |key, modifiers, pressed| egui::Event::Key {
		key,
		physical_key: None,
		pressed,
		repeat: false,
		modifiers,
	};
	let press = |pos, pressed| egui::Event::PointerButton {
		pos,
		button: egui::PointerButton::Primary,
		pressed,
		modifiers: Default::default(),
	};
	let place = |shapes: &[egui::epaint::ClippedShape], text: &str| {
		shapes.iter().find_map(|s| match &s.shape {
			egui::Shape::Text(t) if t.galley.text().contains(text) => {
				Some(t.pos + t.galley.size() / 2.0)
			}
			_ => None,
		})
	};
	frame(&mut app, vec![]);
	let shapes = frame(&mut app, vec![]);
	let at = place(&shapes, "or type a path").expect("the path box");
	frame(&mut app, vec![egui::Event::PointerMoved(at), press(at, true)]);
	frame(&mut app, vec![press(at, false)]);
	// a tool typed the path, and the key-up of its "d" never came
	frame(
		&mut app,
		vec![
			key(egui::Key::D, Default::default(), true),
			egui::Event::Text(p.display().to_string()),
		],
	);
	frame(&mut app, vec![key(egui::Key::Enter, Default::default(), true)]);
	frame(&mut app, vec![key(egui::Key::Enter, Default::default(), false)]);
	frame(&mut app, vec![]);
	let shapes = frame(&mut app, vec![]);
	let before = app.entry.as_ref().expect("opened").form.fields.len();
	let page = app.entry.as_ref().unwrap().form.pages[0].page_id;
	let prompt = app
		.entry
		.as_ref()
		.unwrap()
		.form
		.fields
		.iter()
		.find(|f| f.page_id == page && f.def.name == "Age")
		.unwrap()
		.def
		.prompt
		.clone();
	let at = place(&shapes, &prompt).expect("the question");
	frame(&mut app, vec![egui::Event::PointerMoved(at)]);
	frame(&mut app, vec![press(at, true)]);
	frame(&mut app, vec![press(at, false)]);
	frame(&mut app, vec![]);
	frame(&mut app, vec![key(egui::Key::D, egui::Modifiers::COMMAND, true)]);
	frame(&mut app, vec![key(egui::Key::D, egui::Modifiers::COMMAND, false)]);
	assert_eq!(app.entry.as_ref().unwrap().form.fields.len(), before + 1);
}

#[test]
fn message_then_goto_is_modal_and_does_not_loop() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let p = dir.join("modal.db");
	let _ = std::fs::remove_file(&p);
	model::create_demo(&p).unwrap();
	let app = App::new(Some(p.display().to_string()), Some("Outbreak".into()), None);
	let page2 = app.entry.as_ref().unwrap().form.pages[1].name.clone();
	let code = format!("Field Age\n\tAfter\n\t\tIF Age > 100 THEN\n\t\t\tDIALOG \"Check the age\"\n\t\t\tGOTO Age\n\t\tEND\n\tEnd-After\nEnd-Field\nField Name\n\tAfter\n\t\tGOTO Onset\n\tEnd-After\nEnd-Field\nPage [{page2}]\n\tBefore\n\t\tASSIGN Name = \"page 2 seen\"\n\tEnd-Before\nEnd-Page");
	let db = epi_data::db::Db::open(&p.display().to_string()).unwrap();
	db.exec(
		"UPDATE metaViews SET CheckCode = ?1 WHERE Name = 'Outbreak'",
		&[epi_data::db::Val::Text(code)],
	)
	.unwrap();
	drop(db);
	let mut app = App::new(Some(p.display().to_string()), Some("Outbreak".into()), None);
	let ctx = egui::Context::default();
	// a frame: the Age box drawn (as the form page draws it), then the
	// events, as in the app
	let frame = |app: &mut App, ctx: &egui::Context| {
		let mut out = ctx.run_ui(Default::default(), |ui| {
			let i = app
				.entry
				.as_ref()
				.unwrap()
				.form
				.fields
				.iter()
				.position(|f| f.def.name == "Age")
				.unwrap();
			let mut t = app.entry.as_ref().unwrap().buf[i].clone();
			ui.add(egui::TextEdit::singleline(&mut t)
				.id(egui::Id::unique(("field", "fields", i))));
			app.cc_events(&ui.ctx().clone());
		});
		out.textures_delta.clear();
	};
	frame(&mut app, &ctx); // record and page Before
	let idx = |app: &App, n: &str| {
		app.entry
			.as_ref()
			.unwrap()
			.form
			.fields
			.iter()
			.position(|f| f.def.name == n)
			.unwrap()
	};
	let (age, name) = (idx(&app, "Age"), idx(&app, "Name"));
	app.entry.as_mut().unwrap().buf[age] = "150".into();
	app.cc_focus = Some(age); // the cursor leaves Age (no field focused now)
	frame(&mut app, &ctx);
	assert_eq!(app.cc_dialogs.len(), 1);
	assert_eq!(app.cc_goto.as_deref(), Some("Age"));
	let visit = app.entry.as_ref().unwrap().shown;
	app.act("New", |e| e.go(Position::New));
	assert_eq!(app.entry.as_ref().unwrap().shown, visit);
	assert!(!app.save_current());
	frame(&mut app, &ctx);
	frame(&mut app, &ctx);
	assert_eq!(app.cc_dialogs.len(), 1, "modal: nothing more while it is open");
	app.cc_dialogs.clear(); // OK
	frame(&mut app, &ctx); // the GOTO: focus asked for Age
	assert_eq!(app.cc_wait, Some(age));
	frame(&mut app, &ctx); // focus is in Age now: no After, no loop
	frame(&mut app, &ctx);
	assert_eq!(app.cc_focus, Some(age), "the cursor is back in Age");
	assert!(app.cc_dialogs.is_empty(), "the message must not come back by itself");
	// GOTO onto page 2 runs its Before
	app.entry.as_mut().unwrap().buf[age] = "30".into();
	app.cc_focus = Some(name);
	ctx.memory_mut(|m| m.surrender_focus(egui::Id::unique(("field", "fields", age))));
	let mut out = ctx.run_ui(Default::default(), |ui| {
		let ctx = ui.ctx().clone();
		ctx.memory_mut(|m| m.stop_text_input());
		app.cc_events(&ctx);
	});
	out.textures_delta.clear();
	let e = app.entry.as_ref().unwrap();
	assert_eq!(e.page, 1);
	assert_eq!(e.buf[name], "page 2 seen");
}

/// `GOTO +1` / `GOTO -1` move relative to the current page and stay
/// put when there is no page beyond the first/last, as CDC does.
#[test]
fn goto_relative_page_offsets() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let p = dir.join("goto-relative.db");
	let _ = std::fs::remove_file(&p);
	model::create_demo(&p).unwrap();

	// `Name` is on page 1, `Onset` on page 2; leaving the field runs
	// its After block and the GOTO it contains.
	let drive = |goto: &str, from: &str| {
		let code = format!("Field Name\n\tAfter\n\t\tGOTO {goto}\n\tEnd-After\nEnd-Field\nField Onset\n\tAfter\n\t\tGOTO {goto}\n\tEnd-After\nEnd-Field");
		let db = epi_data::db::Db::open(&p.display().to_string()).unwrap();
		db.exec(
			"UPDATE metaViews SET CheckCode = ?1 WHERE Name = 'Outbreak'",
			&[epi_data::db::Val::Text(code)],
		)
		.unwrap();
		drop(db);
		let mut app =
			App::new(Some(p.display().to_string()), Some("Outbreak".into()), None);
		let ctx = egui::Context::default();
		let i = app
			.entry
			.as_ref()
			.unwrap()
			.form
			.fields
			.iter()
			.position(|f| f.def.name == from)
			.unwrap();
		let page = app.entry.as_ref().unwrap().form.fields[i].page_id;
		let field_page = app
			.entry
			.as_ref()
			.unwrap()
			.form
			.pages
			.iter()
			.position(|p| p.page_id == page)
			.unwrap();
		app.entry.as_mut().unwrap().page = field_page;
		let run = |app: &mut App, ctx: &egui::Context| {
			let mut out = ctx.run_ui(Default::default(), |ui| {
				let ctx = ui.ctx().clone();
				app.cc_events(&ctx);
			});
			out.textures_delta.clear();
		};
		run(&mut app, &ctx); // record and page Before
		app.cc_focus = Some(i); // the cursor leaves `from`
		run(&mut app, &ctx); // its After runs the GOTO
		app.entry.as_ref().unwrap().page
	};

	assert_eq!(drive("+1", "Name"), 1, "+1 from page 1 goes to page 2");
	assert_eq!(drive("+1", "Onset"), 1, "+1 past the last page stays there");
	assert_eq!(drive("-1", "Onset"), 0, "-1 from page 2 goes to page 1");
	assert_eq!(drive("-1", "Name"), 0, "-1 before the first page stays there");
}

/// Save right after typing: the field's After block runs first, so its
/// value is saved with the record; a block that shows a message keeps
/// the record where it is.
#[test]
fn field_after_runs_before_save() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let p = dir.join("flush.db");
	let _ = std::fs::remove_file(&p);
	model::create_demo(&p).unwrap();
	let code = "Field Age\n\tAfter\n\t\tIF Age > 100 THEN\n\t\t\tDIALOG \"Check the age\"\n\t\tELSE\n\t\t\tASSIGN Name = \"aged \" & Age\n\t\tEND\n\tEnd-After\nEnd-Field";
	let db = epi_data::db::Db::open(&p.display().to_string()).unwrap();
	db.exec(
		"UPDATE metaViews SET CheckCode = ?1 WHERE Name = 'Outbreak'",
		&[epi_data::db::Val::Text(code.into())],
	)
	.unwrap();
	drop(db);
	let mut app = App::new(Some(p.display().to_string()), Some("Outbreak".into()), None);
	let idx = |app: &App, n: &str| {
		app.entry
			.as_ref()
			.unwrap()
			.form
			.fields
			.iter()
			.position(|f| f.def.name == n)
			.unwrap()
	};
	let (age, name, id) = (idx(&app, "Age"), idx(&app, "Name"), idx(&app, "CaseID"));
	let e = app.entry.as_mut().unwrap();
	e.buf[id] = "A1".into();
	e.buf[age] = "40".into();
	app.cc_focus = Some(age); // the cursor is still in Age
	app.act("Saved", Entry::save);
	let e = app.entry.as_ref().unwrap();
	assert_eq!(e.records.len(), 1, "{}", app.status);
	let stored = model::load(&e.project, &e.form, &e.records[0].global_id).unwrap();
	assert_eq!(stored[name], "aged 40");
	// a message: the save waits
	let e = app.entry.as_mut().unwrap();
	e.buf[age] = "101".into();
	app.cc_focus = Some(age);
	app.toggle_find();
	assert!(app.find.is_none());
	let e = app.entry.as_ref().unwrap();
	assert_eq!(model::load(&e.project, &e.form, &e.records[0].global_id).unwrap()[age], "40");
	assert_eq!(e.cc_out.dialogs.len(), 1);
}

#[test]
fn invalid_record_survives_form_switch_and_find() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let path = dir.join("failed-switch.db");
	let _ = std::fs::remove_file(&path);
	model::create_demo(&path).unwrap();
	let mut app = App::new(Some(path.display().to_string()), Some("Outbreak".into()), None);
	let entry = app.entry.as_mut().unwrap();
	let name = entry.form.fields.iter().position(|f| f.def.name == "Name").unwrap();
	entry.buf[name] = "unsaved name".into(); // CaseID is required
	app.path = "another.mdb".into();
	app.open_project(None);
	app.toggle_find();
	assert!(app.find.is_none());
	assert_eq!(app.path, path.display().to_string());
	let entry = app.entry.as_ref().unwrap();
	assert_eq!(entry.buf[name], "unsaved name");
	assert!(!entry.errors.is_empty());
}

/// A required field's message goes once the field is filled in, and
/// opening the Dashboard with unsaved typing asks instead of saving.
#[test]
fn fixed_field_loses_its_message_and_leaving_asks() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let path = dir.join("fixed-message.db");
	let _ = std::fs::remove_file(&path);
	model::create_demo(&path).unwrap();
	let mut app = App::new(Some(path.display().to_string()), Some("Outbreak".into()), None);
	let e = app.entry.as_mut().unwrap();
	let before = e.records.len();
	e.go(Position::New).unwrap();
	let idx = |e: &Entry, n: &str| e.form.fields.iter().position(|f| f.def.name == n).unwrap();
	let (name, case) = (idx(e, "Name"), idx(e, "CaseID"));
	e.buf[name] = "half typed".into(); // CaseID is required
	assert!(!app.save_current());
	let e = app.entry.as_mut().unwrap();
	assert!(e.errors.iter().any(|(i, _)| *i == case));
	e.buf[case] = "z9".into();
	e.drop_fixed_errors();
	assert!(!e.errors.iter().any(|(i, _)| *i == case));
	// More → Dashboard: nothing saved, the question is asked
	app.open_in("Dashboard", &[]);
	assert!(matches!(app.leaving, Some(Leave::Open(..))));
	assert_eq!(app.entry.as_ref().unwrap().records.len(), before);
}

/// Back up, then Excel with labels: both say what they did; the backup
/// reminder goes once there is a backup.
#[test]
fn backup_and_excel_export() {
	let dir =
		PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests/keep");
	let _ = std::fs::remove_dir_all(&dir);
	std::fs::create_dir_all(&dir).unwrap();
	let path = dir.join("keep.db");
	model::create_demo(&path).unwrap();
	let mut app = App::new(Some(path.display().to_string()), Some("Outbreak".into()), None);
	let age = |app: &App| app.entry.as_ref().unwrap().project.last_backup().unwrap();
	assert!(age(&app).is_none());
	let copy = dir.join("keep-backup.db");
	app.backup_to(&copy);
	assert!(copy.is_file() && age(&app).is_some(), "{:?}", app.notice);
	assert_eq!(app.backup_age, Some(Some(0)));
	let xlsx = dir.join("Outbreak.xlsx");
	app.export_excel(&xlsx);
	assert!(
		app.notice.as_deref().unwrap().contains("record(s) of Outbreak"),
		"{:?}",
		app.notice
	);
	let back = epi_data::open(&xlsx, None).unwrap();
	let n = app.entry.as_ref().unwrap().records.len();
	assert_eq!(back.rows(), n);
	let ill = back.column("Ill").unwrap();
	assert!((0..n).all(|i| matches!(
		ill.data.display(i).as_deref(),
		Some("Yes") | Some("No") | None
	)));
}

/// Last time's unsaved typing comes back on the right record, not yet
/// saved; if that record was removed meanwhile, as a new record.
#[test]
fn restore_brings_the_typing_back() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let p = dir.join("restore.db");
	let _ = std::fs::remove_file(&p);
	model::create_demo(&p).unwrap();
	let mut app = App::new(Some(p.display().to_string()), Some("Outbreak".into()), None);
	let e = app.entry.as_mut().unwrap();
	let name = e.form.fields.iter().position(|f| f.def.name == "Name").unwrap();
	let id = e.form.fields.iter().position(|f| f.def.name == "CaseID").unwrap();
	e.go(Position::New).unwrap();
	e.buf[id] = "A1".into();
	e.buf[name] = "Aye Aye".into();
	assert!(e.save().unwrap());
	let gid = e.records[0].global_id.clone();

	let typed = |n: &str| {
		vec![("CaseID".to_string(), "A1".to_string()), ("Name".to_string(), n.to_string())]
	};
	app.offer = Some(recovery::Pending {
		project: p.display().to_string(),
		form: "Outbreak".into(),
		record: Some(gid.clone()),
		values: typed("Aye Aye Myint"),
	});
	app.restore();
	let e = app.entry.as_ref().unwrap();
	assert_eq!(e.at, Position::Record(0));
	assert_eq!(e.buf[name], "Aye Aye Myint");
	assert!(e.changed(), "restored, not saved yet");
	assert!(app.offer.is_none());

	// the record gone: the typing becomes a new record
	app.offer = Some(recovery::Pending {
		project: p.display().to_string(),
		form: "Outbreak".into(),
		record: Some("no-such-record".into()),
		values: typed("Ba Ba"),
	});
	app.restore();
	let e = app.entry.as_ref().unwrap();
	assert_eq!(e.at, Position::New);
	assert_eq!(e.buf[name], "Ba Ba");
	assert!(app.status.contains("new record"), "{}", app.status);
}

/// The crash of 2026-11-30: a field added while drawing (the preview
/// below the editor) left fewer values than fields. Drawing such a page
/// must not panic; the new field simply waits for the next frame.
/// Create refuses an existing file and a bad form name, says so by the
/// button, and never leaves a half-made file behind.
#[test]
fn create_explains_and_leaves_nothing_half_made() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let p = dir.join("made.db");
	let _ = std::fs::remove_file(&p);
	let mut app = App::new(None, None, None);
	app.create_project(&p.display().to_string(), "bad name");
	assert!(app.designer.create_error.as_deref().unwrap().contains("Form name"));
	assert!(!p.exists());
	app.create_project(&p.display().to_string(), "Cases");
	assert!(p.exists() && app.entry.is_some() && app.mode == Mode::Design);
	let mut again = App::new(None, None, None);
	again.create_project(&p.display().to_string(), "Cases");
	assert!(again.designer.create_error.as_deref().unwrap().contains("already exists"));
	assert_eq!(again.designer.existing.map(PathBuf::from), Some(p));
}

#[test]
fn legacy_project_restores_labels_and_groups_on_the_canvas() {
	let dir = tempfile::tempdir_in(std::env::temp_dir()).unwrap();
	let file = dir.path().join("legacy.db");
	let mut project = Project::create(&file, "Study").unwrap();
	let page = project.add_form("Cases").unwrap().pages[0].page_id;
	for (name, kind, top) in [
		("Title", FieldType::Label, 0.1),
		("Symptoms", FieldType::Group, 0.3),
		("Onset", FieldType::Date, 0.4),
	] {
		let mut field = epi_data::project::FieldDef::new(name, name, kind);
		field.prompt_position = Some((0.1, top));
		field.left = 0.2;
		field.top = top;
		project.add_field("Cases", page, &field).unwrap();
	}
	let db = epi_data::db::Db::sqlite(&file).unwrap();
	// These fields have only a control position in the older project.
	db.batch("UPDATE metaFields SET PromptLeftPositionPercentage = NULL,
		          PromptTopPositionPercentage = NULL WHERE Name IN ('Title', 'Symptoms')")
		.unwrap();
	let before = canvas::page_layout(&project.form("Cases").unwrap(), page).1;
	drop(project);
	db.batch("ALTER TABLE metaFields DROP COLUMN LayoutIndex;
		          ALTER TABLE metaFields DROP COLUMN ManualPlacement")
		.unwrap();
	let project = Project::open(&file).unwrap();
	let form = project.form("Cases").unwrap();
	let after = canvas::page_layout(&form, page).1;
	assert_eq!(after.len(), 3);
	for (before, after) in before.iter().zip(&after) {
		assert!(form.fields[after.index].def.prompt_position.is_some());
		assert_eq!(after.prompt, before.prompt);
		assert_eq!(after.control, before.control);
		assert_eq!(after.single, before.single);
	}
	assert!(after[0].single && after[1].single);

	db.batch("UPDATE metaFields SET ManualPlacement = 0 WHERE Name = 'Onset'").unwrap();
	let form = Project::open(&file).unwrap().form("Cases").unwrap();
	assert!(form.field("Onset").unwrap().def.prompt_position.is_none());
}

#[test]
fn impossible_date_shows_on_leaving_the_box_in_both_layouts() {
	use epi_data::{project::FieldDef, DateOrder};

	let dir = tempfile::tempdir_in(std::env::temp_dir()).unwrap();
	let mut project = Project::create(&dir.path().join("dates.db"), "Study").unwrap();
	for placed in [false, true] {
		let name = if placed { "Canvas" } else { "Grid" };
		let page = project.add_form(name).unwrap().pages[0].page_id;
		let mut date = FieldDef::new("DOB", "DOB", FieldType::Date);
		date.prompt_position = placed.then_some((0.05, 0.05));
		date.left = 0.15;
		date.top = 0.05;
		project.add_field(name, page, &date).unwrap();
		let mut name_field = FieldDef::new("Name", "Name", FieldType::Text);
		name_field.prompt_position = placed.then_some((0.05, 0.2));
		name_field.left = 0.15;
		name_field.top = 0.2;
		project.add_field(name, page, &name_field).unwrap();
		let form = project.form(name).unwrap();

		for (order, typed) in [
			(DateOrder::DayMonthYear, "31/02/2020"),
			(DateOrder::MonthDayYear, "31/02/2020"),
			(DateOrder::MonthDayYear, "02/31/2020"),
		] {
			check_date_warning(&form, page, placed, order, typed);
		}
	}
}

/// At the normal window size "Design form" is whole, not under Help.
#[test]
fn design_form_is_not_under_the_menus() {
	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("outbreak.db");
	model::create_demo(&path).unwrap();
	let mut app = App::new(Some(path.display().to_string()), None, None);
	app.forms.push("A second form".into()); // so the form list is there too
					 // the last two: Large and Larger text in that window
	for wide in [1280.0, 1100.0, 1066.0, 914.0] {
		let ctx = egui::Context::default();
		epi_ui::fonts::install_for_forms(&ctx);
		ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
		let mut at = std::collections::HashMap::new();
		for _ in 0..4 {
			let screen = egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(wide, 800.0),
			);
			let input =
				egui::RawInput { screen_rect: Some(screen), ..Default::default() };
			let mut out = ctx.run_ui(input, |ui| app.top_bar(ui));
			out.textures_delta.clear();
			at.extend(out.shapes.iter().filter_map(|s| match &s.shape {
				egui::Shape::Text(t) => {
					Some((t.galley.text().to_owned(), t.visual_bounding_rect()))
				}
				_ => None,
			}));
		}
		let (design, help) = (at[tr("Design form")], at[tr("Help")]);
		let apart = design.right() + 8.0 < help.left() || design.bottom() < help.top();
		assert!(apart && design.right() < wide, "{wide}: {design:?} {help:?}");
	}
}

/// At the normal window size the page stays beside Properties, and a copy
/// of Age keeps clear of the CDC logo in the page's picture.
#[test]
fn the_ecoli_page_leaves_properties_and_the_logo_clear() {
	let Some(samples) = std::env::var_os("EPI_SAMPLES") else { return };
	let dir = tempfile::tempdir().unwrap();
	let mdb = std::path::Path::new(&samples).join("EColi/EColi.mdb");
	let path = dir.path().join("e.db");
	drop(Project::import_mdb(&mdb, &path).unwrap());
	let mut app = App::new(Some(path.display().to_string()), Some("FoodHistory".into()), None);
	app.mode = Mode::Design;
	app.designer.arrange = true;
	let text = |s: &egui::epaint::ClippedShape, words: &str| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == words);
	// 1280 points, and what is left of them with larger text
	for wide in [1280.0, 1120.0, 1000.0] {
		let ctx = egui::Context::default();
		epi_ui::fonts::install_for_forms(&ctx);
		ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
		app.designer.panel = false;
		let mut shapes = Vec::new();
		for n in 0..40 {
			if n == 4 {
				app.designer.panel = true; // Properties clicked
			}
			let screen = egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(wide, 800.0),
			);
			let input = egui::RawInput {
				screen_rect: Some(screen),
				time: Some(f64::from(n) / 60.0),
				..Default::default()
			};
			let mut out = ctx.run_ui(input, |ui| app.design_view(ui));
			out.textures_delta.clear();
			shapes = out.shapes;
		}
		let panel = shapes.iter().rfind(|s| text(s, tr("Properties"))).unwrap();
		let egui::Shape::Text(heading) = &panel.shape else { unreachable!() };
		let page = shapes.iter().find(|s| text(s, "First Name")).unwrap();
		let (page, left) = (page.clip_rect, heading.pos.x);
		assert!(page.right() <= left, "{wide}: {page:?} covers Properties at {left}");
	}

	let e = app.entry.as_mut().unwrap();
	let age = e.form.field("Age").unwrap();
	let page_id = age.page_id;
	app.designer.selected = vec![age.field_id];
	canvas::duplicate(e, &mut app.designer, page_id).unwrap();
	let copy = app.designer.selected[0];
	assert!(!canvas::covers_picture(&e.form, page_id, copy), "the logo is covered");
}

/// CDC's E. coli form (EPI_SAMPLES) is tight round its DOB: the message
/// covers no other question's name or box there.
#[test]
fn a_date_warning_covers_nothing_on_cdcs_ecoli_form() {
	let Some(samples) = std::env::var_os("EPI_SAMPLES") else { return };
	let dir = tempfile::tempdir().unwrap();
	let mdb = std::path::Path::new(&samples).join("EColi/EColi.mdb");
	let project = Project::import_mdb(&mdb, &dir.path().join("e.db")).unwrap();
	let form = project.form("FoodHistory").unwrap();
	let dob = form.fields.iter().position(|f| f.def.name == "DOB").unwrap();
	let page = form.fields[dob].page_id;
	let ctx = egui::Context::default();
	ctx.data_mut(|d| {
		d.insert_temp(egui::Id::unique("date-order"), epi_data::DateOrder::DayMonthYear);
	});
	let mut buf = vec![String::new(); form.fields.len()];
	buf[dob] = "31/02/2020".into();
	let extra = Extra::default();
	let mut shapes = Vec::new();
	for _ in 0..3 {
		let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0));
		let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
		let mut out = ctx.run_ui(input, |ui| {
			fields_grid(ui, "fields", &form, Some(page), &mut buf, &extra);
		});
		out.textures_delta.clear();
		shapes = out.shapes;
	}
	let texts: Vec<(String, egui::Rect)> = shapes
		.iter()
		.filter_map(|s| match &s.shape {
			egui::Shape::Text(t) => {
				let at = egui::Rect::from_min_size(t.pos, t.galley.size());
				Some((t.galley.text().to_owned(), at.intersect(s.clip_rect)))
			}
			_ => None,
		})
		.filter(|(text, _)| !text.trim().is_empty())
		.collect();
	let note = texts.iter().find(|(t, _)| t.starts_with("Not a real date"));
	let (words, note) = note.expect("the message is shown");
	for (text, at) in texts.iter().filter(|(t, _)| t != words) {
		let over = at.intersect(*note);
		assert!(
			!over.is_positive() || over.height() < 2.0,
			"{words:?} {note:?} covers {text:?} {at:?}"
		);
	}
}

fn check_date_warning(
	form: &epi_data::project::Form,
	page: i64,
	placed: bool,
	order: epi_data::DateOrder,
	typed: &str,
) {
	let ctx = egui::Context::default();
	ctx.data_mut(|d| d.insert_temp(egui::Id::unique("date-order"), order));
	let mut buf = vec![String::new(); form.fields.len()];
	let mut frame = |events| {
		let input = egui::RawInput { events, ..Default::default() };
		let mut out = ctx.run_ui(input, |ui| {
			fields_grid(ui, "fields", form, Some(page), &mut buf, &Extra::default());
		});
		out.textures_delta.clear();
		out.shapes.iter().any(|s| {
			matches!(&s.shape, egui::Shape::Text(t) if t.galley.text()
					== tr("Not a real date: check the day and month") && s.clip_rect.contains(t.pos))
		})
	};
	assert!(!frame(vec![]));
	ctx.memory_mut(|m| m.request_focus(field_id(0)));
	assert!(!frame(vec![egui::Event::Text(typed.into())]));
	let tab = egui::Event::Key {
		key: egui::Key::Tab,
		physical_key: None,
		pressed: true,
		repeat: false,
		modifiers: Default::default(),
	};
	assert!(frame(vec![tab]), "{placed} {order:?} {typed}");
	assert!(frame(vec![]));

	ctx.memory_mut(|m| m.request_focus(field_id(0)));
	assert!(!frame(vec![]));
	let pos = ctx.read_response(field_id(1)).unwrap().rect.center();
	let click = |pressed| egui::Event::PointerButton {
		pos,
		button: egui::PointerButton::Primary,
		pressed,
		modifiers: Default::default(),
	};
	frame(vec![egui::Event::PointerMoved(pos), click(true)]);
	frame(vec![click(false)]);
	assert!(frame(vec![]), "click: {placed} {order:?} {typed}");
}

#[test]
fn positioned_fields_keep_date_and_calculation_notes_off_the_page() {
	let file = std::env::temp_dir().join(format!("sieben-dense-{}.db", std::process::id()));
	let mut project = Project::create(&file, "Study").unwrap();
	let form = project.add_form("Cases").unwrap();
	let page = form.pages[0].page_id;
	for (name, kind, x) in [
		("Date", FieldType::Date, 0.1),
		("Age", FieldType::Number, 0.4),
		("Notes", FieldType::Multiline, 0.7),
	] {
		let mut d = epi_data::project::FieldDef::new(name, name, kind);
		d.prompt_position = Some((x, 0.1));
		d.left = x;
		d.top = 0.2;
		d.width = if name == "Age" { 0.04 } else { 0.14 };
		d.height = if name == "Notes" { 0.12 } else { 0.08 };
		project.add_field("Cases", page, &d).unwrap();
	}
	let form = project.form("Cases").unwrap();
	let mut buf = vec!["1970-02-03".into(), "35".into(), "top line".into()];
	let ctx = egui::Context::default();
	let mut out = ctx.run_ui(Default::default(), |ui| {
		fields_grid(
			ui,
			"fields",
			&form,
			Some(page),
			&mut buf,
			&Extra { calc: &[false, true, false], ..Default::default() },
		);
	});
	out.textures_delta.clear();
	let texts: Vec<_> = out
		.shapes
		.iter()
		.filter_map(|s| match &s.shape {
			egui::Shape::Text(t) => Some(t.galley.text()),
			_ => None,
		})
		.collect();
	assert!(texts.contains(&"35"), "{texts:?}");
	assert!(!texts
		.iter()
		.any(|t| t.contains("calculated") || t.contains("Today") || t.contains("Feb")));
	// the date shows in the Display order (the settings' own)
	let shown = local_date("1970-02-03", epi_ui::fonts::date_order(&ctx));
	for (value, i) in [(shown.as_str(), 0), ("35", 1)] {
		let text = out
			.shapes
			.iter()
			.find_map(|s| match &s.shape {
				egui::Shape::Text(t) if t.galley.text() == value => Some(t),
				_ => None,
			})
			.unwrap();
		let rect = ctx.read_response(field_id(i)).unwrap().rect;
		let middle = text.pos.y + text.galley.size().y / 2.0;
		assert!((middle - rect.center().y).abs() < 2.0, "{value}: {middle} vs {rect:?}");
	}
	let notes = out
		.shapes
		.iter()
		.find_map(|s| match &s.shape {
			egui::Shape::Text(t) if t.galley.text() == "top line" => Some(t),
			_ => None,
		})
		.unwrap();
	let notes_box = ctx.read_response(field_id(2)).unwrap().rect;
	assert!(notes.pos.y - notes_box.top() < 8.0, "multiline stays at the top");
	let age = ctx.read_response(field_id(1)).unwrap();
	assert!(age.rect.width() < 45.0, "{:?}", age.rect);
	drop(project);
	std::fs::remove_file(file).unwrap();
}

#[test]
fn save_state_names_the_first_field_to_fix() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let path = dir.join("save-state-demo.db");
	let _ = std::fs::remove_file(&path);
	model::create_demo(&path).unwrap();
	let project = Project::open(&path).unwrap();
	let mut e = Entry::open(project, "Outbreak").unwrap();
	assert!(matches!(save_state_text(&e, false), SaveState::None));
	assert!(matches!(save_state_text(&e, true), SaveState::Plain(t) if t == "Not saved yet"));
	let i = e.form.fields.iter().position(|f| f.def.name == "Village").unwrap();
	let prompt = e.form.fields[i]
		.def
		.prompt
		.trim()
		.trim_end_matches(['?', ':', '*'])
		.trim()
		.to_string();
	e.errors = vec![(i, "required".into())];
	match save_state_text(&e, true) {
		SaveState::Fix(at, text) => {
			assert_eq!(at, i);
			assert!(
				text.ends_with(&prompt) && text.starts_with("Not saved: fix"),
				"{text}"
			);
		}
		_ => panic!("expected a field to fix"),
	}
}

#[test]
fn tab_and_type_in_demo_lists() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let path = dir.join("type-in-demo.db");
	let _ = std::fs::remove_file(&path);
	model::create_demo(&path).unwrap();
	let form = Project::open(&path).unwrap().form("Outbreak").unwrap();
	for (name, letter, want) in
		[("Village", "d", "Demoso"), ("Sex", "f", "2- Female"), ("Outcome", "r", "0")]
	{
		let def = &form.fields.iter().find(|f| f.def.name == name).unwrap().def;
		let ctx = egui::Context::default();
		let mut value = String::new();
		let tab = egui::Event::Key {
			key: egui::Key::Tab,
			physical_key: None,
			pressed: true,
			repeat: false,
			modifiers: Default::default(),
		};
		for events in [vec![], vec![tab], vec![egui::Event::Text(letter.into())]] {
			let input = egui::RawInput { events, ..Default::default() };
			let mut output = ctx.run_ui(input, |ui| {
				field_widget(ui, ("field", 0), def, &mut value, false, None);
			});
			output.textures_delta.clear();
		}
		assert_eq!(value, want, "{name}");
	}
}

#[test]
fn repeated_initial_wraps() {
	let names = ["Aye", "Bo", "Aung"];
	for (current, want) in [(None, 0), (Some(0), 2), (Some(2), 0)] {
		assert_eq!(
			next_choice(names.into_iter().enumerate(), current, 'a', false),
			Some(want)
		);
	}
}

#[test]
fn fewer_values_than_fields_does_not_crash() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let p = dir.join("grid.db");
	let _ = std::fs::remove_file(&p);
	model::create_demo(&p).unwrap();
	let form = Project::open(&p).unwrap().form("Outbreak").unwrap();
	let page = Some(form.pages[0].page_id);
	let ctx = egui::Context::default();
	for len in [0, 2, form.fields.len()] {
		let mut buf = vec![String::new(); len];
		let mut out = ctx.run_ui(Default::default(), |ui| {
			egui::CentralPanel::default().show(ui, |ui| {
				fields_grid(ui, "t", &form, page, &mut buf, &Extra::default());
			});
		});
		out.textures_delta.clear(); // headless: nothing uploads the fonts
	}
}

#[test]
fn server_addresses() {
	let sv = Server {
		host: "10.0.0.5".into(),
		port: "5432".into(),
		database: "survey".into(),
		user: "mya".into(),
		..Default::default()
	};
	assert_eq!(sv.url(), "postgresql://mya@10.0.0.5:5432/survey?sslmode=require");
	assert_eq!(
		Server { database: "survey".into(), ..Default::default() }.url(),
		"postgresql:///survey?sslmode=disable"
	);
	let full = with_password(&sv.url(), "p@ss word");
	assert_eq!(full, "postgresql://mya:p%40ss%20word@10.0.0.5:5432/survey?sslmode=require");
	assert_eq!(epi_data::postgres_security::saved_address(&full), sv.url());
	assert_eq!(epi_data::postgres_security::saved_address("survey.db"), "survey.db");
}

/// Enter on a PostgreSQL server (runs when EPI_PG names one, e.g.
/// postgresql:///): make a project there, enter, reopen.
#[test]
fn project_on_a_server() {
	let Ok(server) = std::env::var("EPI_PG") else { return };
	let admin = epi_data::db::Db::postgres(&format!("{server}postgres")).unwrap();
	admin.batch("DROP DATABASE IF EXISTS epitest_enter WITH (FORCE)").unwrap();
	admin.batch("CREATE DATABASE epitest_enter").unwrap();
	let mut app = App::new(None, None, None);
	app.path = format!("{server}epitest_enter");
	let full = app.resolved().display().to_string();
	app.create_project(&full, "Cases");
	assert!(app.designer.create_error.is_none(), "{:?}", app.designer.create_error);
	assert!(app.entry.is_some() && app.mode == Mode::Design);
	let e = app.entry.as_mut().unwrap();
	let page = e.form.pages[0].page_id;
	e.project
		.add_field(
			"Cases",
			page,
			&epi_data::project::FieldDef::new("Name", "Name", FieldType::Text),
		)
		.unwrap();
	e.reload().unwrap();
	e.buf[0] = "Ma Hla".into();
	assert!(e.save().unwrap());
	// someone else opens the same project
	let other = Project::open(std::path::Path::new(&format!("{server}epitest_enter"))).unwrap();
	let f = other.form("Cases").unwrap();
	assert_eq!(other.records(&f).unwrap().len(), 1);
	// making it again is refused: it is there already
	let mut again = App::new(None, None, None);
	again.create_project(&format!("{server}epitest_enter"), "Cases");
	assert!(again.designer.create_error.unwrap().contains("already holds"));
}

#[test]
fn designer_with_templates_and_a_sheet_draws() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let p = dir.join("draw.db");
	let _ = std::fs::remove_file(&p);
	model::create_demo(&p).unwrap();
	let mut app = App::new(Some(p.display().to_string()), None, None);
	app.mode = Mode::Design;
	app.designer.templates_open = true;
	let csv = dir.join("draw.csv");
	std::fs::write(&csv, "Name,Age\nMya,3\nHla,40\n").unwrap();
	app.sheet_chosen(&csv);
	let ctx = egui::Context::default();
	for w in [800.0, 1600.0] {
		let input = egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(w, 900.0),
			)),
			..Default::default()
		};
		let mut out = ctx.run_ui(input, |ui| app.design_view(ui));
		out.textures_delta.clear();
	}
	assert!(app.designer.sheet.is_some());
}

/// From the Mac tester's report on 0.12.0: a new record starts at the first
/// question, and an empty one is not "saved".
#[test]
fn a_new_record_starts_at_the_first_question() {
	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("demo.db");
	model::create_demo(&path).unwrap();
	let mut app = App::new(Some(path.display().to_string()), Some("Outbreak".into()), None);
	app.new_record();
	let first = app.jump.expect("the cursor goes to a question");
	let form = &app.entry.as_ref().unwrap().form;
	let asks = |i: usize| form.fields[i].def.kind.has_data() && !form.fields[i].def.read_only;
	assert!(asks(first) && !(0..first).any(asks));
	app.save_key();
	assert_eq!(app.status, "Nothing to save yet");
}

fn form_after_app(body: &str) -> App {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let file = dir.join(format!("form-after-{}.db", epi_data::project::new_guid()));
	model::create_demo(&file).unwrap();
	let mut app = App::new(Some(file.display().to_string()), Some("Outbreak".into()), None);
	if !body.is_empty() {
		app.entry.as_mut().unwrap().cc = checkcode::parse(
			&format!("Form\nAfter\n{body}\nEnd-After\nEnd-Form"),
			"Outbreak",
		);
	}
	app
}

fn form_after_frame(
	app: &mut App,
	ctx: &egui::Context,
	close: bool,
	key: Option<egui::Key>,
) -> Vec<egui::ViewportCommand> {
	let mut input = egui::RawInput::default();
	if close {
		input.viewports
			.get_mut(&egui::ViewportId::ROOT)
			.unwrap()
			.events
			.push(egui::ViewportEvent::Close);
	}
	if let Some(key) = key {
		input.events.push(egui::Event::Key {
			key,
			physical_key: Some(key),
			pressed: true,
			repeat: false,
			modifiers: egui::Modifiers::NONE,
		});
	}
	let mut out = ctx.run_ui(input, |ui| app.frame_body(ui));
	out.textures_delta.clear();
	std::mem::take(&mut out.viewport_output.get_mut(&egui::ViewportId::ROOT).unwrap().commands)
}

#[test]
fn form_after_saves_first_and_waits_once_for_dialog() {
	use egui::{Key, ViewportCommand};
	let mut app = form_after_app("IF Name = \"saved name\" THEN\nDIALOG \"saved name\"\nEND-IF\nASSIGN Name = \"temporary\"");
	let e = app.entry.as_mut().unwrap();
	let field = |name| e.form.fields.iter().position(|f| f.def.name == name).unwrap();
	let (id, name) = (field("CaseID"), field("Name"));
	e.buf[id] = "1".into();
	e.buf[name] = "saved name".into();
	let ctx = egui::Context::default();
	for _ in 0..2 {
		let commands = form_after_frame(&mut app, &ctx, true, None);
		assert!(commands.contains(&ViewportCommand::CancelClose));
		assert!(!commands.contains(&ViewportCommand::Close));
		assert_eq!(app.cc_dialogs.len(), 1);
		let e = app.entry.as_ref().unwrap();
		assert_eq!(
			model::load(&e.project, &e.form, &e.current_id().unwrap()).unwrap()[name],
			"saved name"
		);
	}
	assert!(app.cc_dialogs[0].1.contains("saved name"));
	form_after_frame(&mut app, &ctx, false, Some(Key::Enter));
	assert!(form_after_frame(&mut app, &ctx, false, None).contains(&ViewportCommand::Close));
	assert!(app.cc_dialogs.is_empty());
	assert_eq!(app.entry.as_ref().unwrap().buf[name], "saved name");
	assert!(!form_after_frame(&mut app, &ctx, true, None)
		.contains(&ViewportCommand::CancelClose));
	assert!(app.cc_dialogs.is_empty());
}

#[test]
fn form_after_does_not_run_if_save_refuses_close() {
	let mut app = form_after_app("DIALOG \"Leaving\"");
	let e = app.entry.as_mut().unwrap();
	let name = e.form.fields.iter().position(|f| f.def.name == "Name").unwrap();
	e.buf[name] = "Name without the required case ID".into();
	let ctx = egui::Context::default();
	let commands = form_after_frame(&mut app, &ctx, true, None);
	assert!(commands.contains(&egui::ViewportCommand::CancelClose));
	assert!(app.form_leave.is_none());
	assert!(app.cc_dialogs.is_empty());
}

#[test]
fn form_after_quit_finishes_and_no_block_closes_at_once() {
	use egui::ViewportCommand;
	for body in ["QUIT\nDIALOG \"Unreachable\"", ""] {
		let mut app = form_after_app(body);
		let ctx = egui::Context::default();
		let commands = form_after_frame(&mut app, &ctx, true, None);
		assert!(app.cc_dialogs.is_empty());
		if body.is_empty() {
			assert!(!commands.contains(&ViewportCommand::CancelClose));
		} else {
			assert!(commands.contains(&ViewportCommand::Close));
		}
		assert!(app.form_leave.is_none());
	}
}

#[test]
fn form_after_error_can_be_acknowledged_and_closed() {
	use egui::{Key, ViewportCommand};
	let mut app = form_after_app("ASSIGN UnknownField = 1");
	let ctx = egui::Context::default();
	let commands = form_after_frame(&mut app, &ctx, true, None);
	assert!(!commands.contains(&ViewportCommand::Close));
	assert_eq!(app.cc_dialogs[0].0, tr("Check code error"));
	form_after_frame(&mut app, &ctx, false, Some(Key::Escape));
	assert!(form_after_frame(&mut app, &ctx, false, None).contains(&ViewportCommand::Close));
}

#[test]
fn form_after_runs_before_the_next_forms_before() {
	let mut app = form_after_app("DIALOG \"Old form After\"");
	let e = app.entry.as_mut().unwrap();
	let next = e.project.add_form("Contacts").unwrap();
	e.project
		.write_foreign_check_code(
			&next,
			"Form\nBefore\nDIALOG \"New form Before\"\nEnd-Before\nEnd-Form",
		)
		.unwrap();
	app.open_project(Some("Contacts"));
	let ctx = egui::Context::default();
	form_after_frame(&mut app, &ctx, false, None);
	assert_eq!(app.entry.as_ref().unwrap().form.name, "Outbreak");
	assert_eq!(app.cc_dialogs.len(), 1);
	assert_eq!(app.cc_dialogs[0].1, "Old form After");

	form_after_frame(&mut app, &ctx, false, Some(egui::Key::Enter));
	form_after_frame(&mut app, &ctx, false, None);
	assert_eq!(app.entry.as_ref().unwrap().form.name, "Contacts");
	form_after_frame(&mut app, &ctx, false, None);
	assert_eq!(app.cc_dialogs.len(), 1);
	assert_eq!(app.cc_dialogs[0].1, "New form Before");
}

#[test]
fn form_after_back_restores_parent_form_before() {
	use epi_data::project::FieldDef;
	let mut app = form_after_app("");
	let e = app.entry.as_mut().unwrap();
	e.project.add_form("Contacts").unwrap();
	let mut link = FieldDef::new("ContactList", "Contacts", FieldType::Related);
	link.related = Some("Contacts".into());
	e.project.add_field("Outbreak", e.form.pages[0].page_id, &link).unwrap();
	e.project
		.write_foreign_check_code(&e.form, "Form\nBefore\nHIDE Name\nEnd-Before\nEnd-Form")
		.unwrap();
	e.reload().unwrap();
	let field = |name: &str| e.form.fields.iter().position(|f| f.def.name == name).unwrap();
	let (name, link, case_id) = (field("Name"), field("ContactList"), field("CaseID"));
	e.buf[case_id] = "C1".into();
	let ctx = egui::Context::default();
	form_after_frame(&mut app, &ctx, false, None);
	assert!(app.entry.as_ref().unwrap().cc_hidden[name]);
	app.open_related(link);
	assert_eq!(app.entry.as_ref().unwrap().form.name, "Contacts");
	form_after_frame(&mut app, &ctx, false, None);
	app.go_back();
	assert_eq!(app.entry.as_ref().unwrap().form.name, "Outbreak");
	form_after_frame(&mut app, &ctx, false, None);
	assert!(app.entry.as_ref().unwrap().cc_hidden[name]);
}

#[test]
fn form_after_waits_for_a_dialog_answer_and_resumes() {
	use egui::ViewportCommand;
	let mut app = form_after_app(
		"DIALOG \"What is your name?\" Name TEXTINPUT\nIF Name = \"Answer\" THEN\nDIALOG \"Received\"\nEND-IF",
	);
	let ctx = egui::Context::default();
	assert!(!form_after_frame(&mut app, &ctx, true, None).contains(&ViewportCommand::Close));
	let e = app.entry.as_mut().unwrap();
	assert_eq!(e.cc_out.pending.as_ref().unwrap().ask.prompt, "What is your name?");
	e.cc_answer(Some("Answer".into()));
	assert!(!form_after_frame(&mut app, &ctx, false, None).contains(&ViewportCommand::Close));
	assert_eq!(app.cc_dialogs[0].1, "Received");
	form_after_frame(&mut app, &ctx, false, Some(egui::Key::Enter));
	assert!(form_after_frame(&mut app, &ctx, false, None).contains(&ViewportCommand::Close));
	assert!(!app.entry.as_ref().unwrap().changed());
}

#[test]
fn cancelling_design_keeps_the_form_open_without_form_after() {
	let mut app = form_after_app("DIALOG \"Leaving\"");
	let e = app.entry.as_mut().unwrap();
	let name = e.form.fields.iter().position(|f| f.def.name == "Name").unwrap();
	e.buf[name] = "Typing".into();
	app.edit_form();
	assert_eq!(app.leaving, Some(Leave::Design));
	let ctx = egui::Context::default();
	form_after_frame(&mut app, &ctx, false, Some(egui::Key::Escape));
	assert!(app.leaving.is_none());
	assert!(app.form_leave.is_none());
	assert!(app.cc_dialogs.is_empty());
	assert!(app.mode == Mode::Enter);
	assert_eq!(app.entry.as_ref().unwrap().buf[name], "Typing");
}
