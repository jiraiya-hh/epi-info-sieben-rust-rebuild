#[test]
fn epi_curve_card_is_a_daily_chart_of_the_date() {
	let mut c = Card::new(Kind::Chart);
	epi_curve_card(&mut c, Some("Onset".into()));
	assert_eq!(
		(c.chart.as_str(), c.interval.as_str(), c.a.as_str()),
		("Epi Curve", "1 day", "Onset")
	);
	let mut c = Card::new(Kind::Chart);
	epi_curve_card(&mut c, None);
	assert!(c.a.is_empty());
}

use super::*;

#[test]
fn canvas_menu_offers_every_gadget_once() {
	let mut listed: Vec<Kind> = GADGETS.iter().flat_map(|(_, k)| k.iter().copied()).collect();
	assert_eq!(listed.len(), Kind::ALL.len());
	listed.dedup();
	for k in Kind::ALL {
		assert!(listed.contains(&k), "{k:?} missing");
	}
}

#[test]
fn opening_an_old_map_requires_a_fresh_choice_for_tiles() {
	let dir = tempfile::tempdir().unwrap();
	let file = dir.path().join("old.pgm");
	std::fs::write(&file, "READ {cases.csv}\nMAP POINTS LAT LON BACKGROUND=STREETS\n").unwrap();
	std::fs::write(dir.path().join("cases.csv"), "LAT,LON\n16,97\n").unwrap();
	let mut app = App::new(Some(file.display().to_string()), None);
	assert!(!app.dash.cards[0].background);
	app.refresh();
	assert!(app.results.as_ref().unwrap().cards[0].error.is_none());
	assert!(!app.dash.to_program().contains("BACKGROUND=STREETS"));
}

#[test]
fn opening_a_map7_switches_save_to_a_neighbouring_pgm() {
	let dir = tempfile::tempdir().unwrap();
	let file = dir.path().join("outbreak.map7");
	std::fs::write(
			&file,
			r#"<Layers baseMapType="blank"><dataLayer layerType="EpiDashboard.Mapping.ClusterLayerProperties"><latitude>LAT</latitude><longitude>LON</longitude><dashboardHelper /></dataLayer></Layers>"#,
		)
		.unwrap();
	let app = App::new(Some(file.display().to_string()), None);
	assert_eq!(app.file, file.with_extension("pgm").display().to_string());
	assert_eq!(app.dash.cards.len(), 1);
	assert!(app.dash.cards[0].cluster);
	assert!(!app.dash.cards[0].background);
}

#[test]
fn web_page_has_every_card() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/epi-analysis/tests");
	let mut chart = Card::new(Kind::Chart);
	chart.a = "VILLAGE".into();
	chart.place = Some(Place { col: 7, row: 0, w: 5, h: 6 });
	let d = Dashboard {
		source: "cases.csv".into(),
		cards: vec![Card { a: "ILL".into(), ..Card::new(Kind::Frequency) }, chart],
		..Default::default()
	};
	let r = d.run(&dir).unwrap();
	let html = page_html(&d, &r);
	assert!(html.starts_with("<!doctype html>")
		&& html.contains("<h2>Frequency of ILL</h2>")
		&& html.contains("<figure><svg"));
	assert!(html.contains("grid-template-columns: repeat(12, 1fr)"));
	assert!(html.contains("grid-column: 8 / span 5"));
	assert!(html.contains("@media print, (max-width: 899px)"));
	assert!(html.contains("4 of 4 records"));
	assert!(html.contains("class=\"chart\""));
	assert!(html.contains("section.chart { break-inside:avoid"));
}

#[test]
fn web_line_list_limits_records_and_escapes_cells() {
	let dir = tempfile::tempdir_in(std::env::temp_dir()).unwrap();
	let csv = (1..=360).fold(String::from("Label,Number\n"), |mut csv, i| {
		use std::fmt::Write as _;
		writeln!(csv, "\"A  <&>\nB\",{i}").unwrap();
		csv
	});
	std::fs::write(dir.path().join("list.csv"), csv).unwrap();
	let d = Dashboard {
		source: "list.csv".into(),
		cards: vec![Card { a: "*".into(), ..Card::new(Kind::List) }],
		..Default::default()
	};
	let r = d.run(dir.path()).unwrap();
	assert!(r.cards[0].text.contains("360"));
	let html = page_html(&d, &r);
	assert_eq!(html.matches("<td>A  &lt;&amp;&gt;\nB</td>").count(), 50);
	assert!(html.contains("<td>50</td>") && !html.contains("<td>51</td>"));
	assert!(html.contains("…and 310 more"));
}

#[test]
fn web_frequency_uses_the_cards_exact_limits_above_the_classic_cutoff() {
	let dir = tempfile::tempdir_in(std::env::temp_dir()).unwrap();
	let csv = format!("Sex\nF\n{}", "M\n".repeat(299));
	std::fs::write(dir.path().join("cases.csv"), csv).unwrap();
	let d = Dashboard {
		source: "cases.csv".into(),
		cards: vec![Card { a: "Sex".into(), ..Card::new(Kind::Frequency) }],
		..Default::default()
	};
	let r = d.run(dir.path()).unwrap();
	let table = &r.cards[0].frequencies[0];
	assert_eq!(table.rows[0][4..], ["Exact 95% lower", "Exact 95% upper"]);
	assert_eq!(table.rows[1][0], "F");
	assert_eq!(table.rows[1][4..], ["0.01%", "1.84%"]);

	let html = page_html(&d, &r);
	assert!(html.contains("<th>Exact 95% lower</th><th>Exact 95% upper</th>"));
	assert!(html.contains("<td>0.01%</td><td>1.84%</td></tr>"));
	assert!(!html.contains("Wilson"));
}

#[test]
fn toolbar_controls_and_count_fit_at_narrow_and_medium_widths() {
	fn has_text(shape: &egui::Shape, clip: egui::Rect, label: &str) -> bool {
		match shape {
			egui::Shape::Text(text) => {
				text.galley.text() == label
					&& clip.contains_rect(text.visual_bounding_rect())
			}
			egui::Shape::Vec(shapes) => {
				shapes.iter().any(|shape| has_text(shape, clip, label))
			}
			_ => false,
		}
	}

	let mut app = App::new(None, None);
	app.parts = vec!["FoodHistory".into()];
	app.dash.form = app.parts[0].clone();
	app.results = Some(Results { total: 360, shown: 360, ..Default::default() });
	for width in [420.0, 760.0] {
		let ctx = egui::Context::default();
		let frame = || egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(width, 600.0),
			)),
			..Default::default()
		};
		let mut draw = |ui: &mut egui::Ui| app.top(ui);
		ctx.run_ui(frame(), &mut draw).textures_delta.clear();
		let mut out = ctx.run_ui(frame(), &mut draw);
		out.textures_delta.clear();
		for label in ["Tools", "Help", "Display", "Filters", "Refresh", "360 records"] {
			assert!(
				out.shapes.iter().any(|s| has_text(&s.shape, s.clip_rect, label)),
				"{label} is clipped at {width} points"
			);
		}
	}
}

#[test]
fn cards_draw_without_crashing() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/epi-analysis/tests");
	let mut app = App::new(None, None);
	app.file = dir.join("dash.pgm").display().to_string();
	app.dash.source = "cases.csv".into();
	for k in Kind::ALL {
		app.dash.cards.push(Card { a: "AGE".into(), b: "ILL".into(), ..Card::new(k) });
	}
	app.editing = Some(1);
	app.refresh();
	assert!(app.error.is_none() && app.results.as_ref().unwrap().cards.len() == Kind::ALL.len());
	let ctx = egui::Context::default();
	for w in [700.0, 1300.0, 2000.0] {
		let input = egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(w, 900.0),
			)),
			..Default::default()
		};
		let mut out = ctx.run_ui(input, |ui| {
			egui::CentralPanel::default().show(ui, |ui| app.cards(ui));
		});
		out.textures_delta.clear();
	}
}

/// Run `closing` once as if the person pressed the window's ✕; true when the
/// window is held open.
fn press_close(app: &mut App, ctx: &egui::Context) -> bool {
	let mut input = egui::RawInput::default();
	let root = input.viewports.entry(egui::ViewportId::ROOT).or_default();
	root.events.push(egui::ViewportEvent::Close);
	let mut out = ctx.run_ui(input, |ui| app.closing(ui.ctx()));
	out.textures_delta.clear();
	out.viewport_output[&egui::ViewportId::ROOT]
		.commands
		.contains(&egui::ViewportCommand::CancelClose)
}

#[test]
fn closing_asks_only_when_work_would_be_lost() {
	let dir = tempfile::tempdir().unwrap();
	let file = dir.path().join("weekly.pgm");
	std::fs::write(&file, "READ {cases.csv}\nFREQ ILL\nFREQ AGE\n").unwrap();
	std::fs::write(dir.path().join("cases.csv"), "ILL,AGE\n1,5\n0,7\n").unwrap();
	let ctx = egui::Context::default();

	// data looked at, no cards
	let mut app = App::new(Some(dir.path().join("cases.csv").display().to_string()), None);
	app.refresh();
	assert!(!press_close(&mut app, &ctx));

	// a saved dashboard opened and run: cards get places, nothing is lost
	let mut app = App::new(Some(file.display().to_string()), None);
	app.refresh();
	assert!(app.dash.cards.iter().all(|c| c.place.is_some()));
	assert!(!press_close(&mut app, &ctx));

	// a card added: ask, and Cancel keeps it
	app.dash.cards.push(Card { a: "ILL".into(), ..Card::new(Kind::Frequency) });
	assert!(press_close(&mut app, &ctx));
	app.answer(&ctx, Leaving::Close, Answer::Cancel);
	assert!(app.leaving.is_none() && !app.may_close && app.unsaved());

	// Save writes the file and lets the window close
	app.answer(&ctx, Leaving::Close, Answer::Save);
	assert!(app.may_close && !app.unsaved());
	assert_eq!(std::fs::read_to_string(&file).unwrap().matches("FREQ").count(), 3);
	assert!(!press_close(&mut app, &ctx));

	// Don't save lets it close too
	let mut app = App::new(Some(file.display().to_string()), None);
	app.dash.cards.clear();
	app.dash.cards.push(Card::new(Kind::Means));
	assert!(press_close(&mut app, &ctx));
	app.answer(&ctx, Leaving::Close, Answer::DontSave);
	assert!(!press_close(&mut app, &ctx));
	assert_eq!(std::fs::read_to_string(&file).unwrap().matches("FREQ").count(), 3);
}

#[test]
fn a_failed_save_keeps_the_dashboard_open() {
	let dir = tempfile::tempdir().unwrap();
	let ctx = egui::Context::default();
	let mut app = App::new(None, None);
	app.dash.source = "cases.csv".into();
	app.dash.cards.push(Card { a: "ILL".into(), ..Card::new(Kind::Frequency) });
	app.after_save = Some(Leaving::Close);
	// a file stands where the folder should be
	std::fs::write(dir.path().join("in-the-way"), "").unwrap();
	app.save_to(&ctx, &dir.path().join("in-the-way").join("weekly.pgm"));
	assert!(app.status.starts_with("Could not save"), "{}", app.status);
	assert!(app.unsaved() && !app.may_close && !app.named);

	app.after_save = Some(Leaving::Close);
	app.save_to(&ctx, &dir.path().join("weekly.pgm"));
	assert!(!app.unsaved() && app.may_close && app.named);
}

/// Create Maps on this data, after the first run.
fn big_map(csv: &str) -> (tempfile::TempDir, App) {
	let dir = tempfile::tempdir().unwrap();
	let file = dir.path().join("cases.csv");
	std::fs::write(&file, csv).unwrap();
	let args = Args { file: Some(file.display().to_string()), map: true, ..Default::default() };
	let mut app = args.app();
	app.refresh();
	(dir, app)
}

/// Draw the window until its map is ready, or a few times when it has none. A
/// busy computer may need many seconds for the first picture.
fn frames(app: &mut App) {
	let ctx = egui::Context::default();
	for frame in 0..6000 {
		let input = egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(1000.0, 700.0),
			)),
			..Default::default()
		};
		let mut drawn = ctx.run_ui(input, |ui| {
			app.live_settings(ui);
			egui::CentralPanel::default().show(ui, |ui| app.live_map(ui));
		});
		drawn.textures_delta.clear(); // there is no screen to give them to
		if app.dirty {
			app.refresh();
		}
		let waiting = app.live.as_ref().is_some_and(LiveMap::is_drawing);
		if frame > 20 && !waiting {
			break;
		}
		std::thread::sleep(Duration::from_millis(10));
	}
}

#[test]
fn create_maps_finds_the_coordinates_and_saves_a_picture() {
	let (dir, mut app) = big_map("ID,Lat,Long\n1,16.8,96.1\n2,16.9,96.2\n3,,\n");
	frames(&mut app);
	let card = &app.dash.cards[0];
	assert_eq!((card.a.as_str(), card.b.as_str()), ("Lat", "Long"));
	assert_eq!((card.chart.as_str(), card.cluster), ("Points", true));
	assert!(!app.unsaved(), "what the program filled in is not the person's work");
	app.save_picture(&dir.path().join("map"));
	assert!(app.status.starts_with("Saved the picture"), "{}", app.status);
	let png = image::open(dir.path().join("map.png")).unwrap();
	assert!(png.width() > 800, "twice the size on the screen: {}", png.width());
}

#[test]
fn a_map_without_coordinates_waits_for_its_settings() {
	let (_dir, mut app) = big_map("ID,Village\n1,North\n2,South\n");
	frames(&mut app);
	assert!(app.dash.cards[0].a.is_empty());
	assert!(app.live.is_some());
	app.save_picture(&PathBuf::from("/nowhere/map"));
	assert!(app.status.starts_with("Could not save"), "{}", app.status);
}

#[test]
fn a_saved_map_opens_big_and_other_dashboards_do_not() {
	let dir = tempfile::tempdir().unwrap();
	std::fs::write(dir.path().join("cases.csv"), "LAT,LON\n16,97\n").unwrap();
	let open = |text: &str| {
		let file = dir.path().join("saved.pgm");
		std::fs::write(&file, text).unwrap();
		App::new(Some(file.display().to_string()), None).live.is_some()
	};
	assert!(open("READ {cases.csv}\nMAP POINTS LAT LON\n"));
	assert!(!open("READ {cases.csv}\nMAP POINTS LAT LON\nFREQ LAT\n"));
	assert!(!open("READ {cases.csv}\nFREQ LAT\n"));
}
