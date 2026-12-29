use super::*;

/// If the canvas filter cannot come back after a card with its own
/// filter, the refresh fails: the next cards would count every record.
#[test]
fn a_filter_that_cannot_return_stops_the_refresh() {
	let dir = tempfile::tempdir().unwrap();
	std::fs::write(dir.path().join("a.csv"), "Age\n1\n20\n30\n").unwrap();
	let mut s = Session::new(dir.path());
	s.run(&parse("READ {a.csv}").unwrap()).unwrap();
	select(&mut s, "Age > 25").unwrap();
	restore_filter(&mut s, "Age > 15").unwrap();
	assert_eq!(s.selected, Some(vec![false, true, true]));
	let err = restore_filter(&mut s, "NoSuch > 1").unwrap_err();
	assert!(err.starts_with("Filter: "), "{err}");
}

fn tests_dir() -> PathBuf {
	PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/epi-analysis/tests")
}

#[test]
fn refresh_reads_a_changed_source() {
	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("cases.csv");
	std::fs::write(&path, "Age\n10\n").unwrap();
	let dash = Dashboard::from_program("READ {cases.csv}\nMEANS Age").unwrap();
	let mut cache = None;
	let run = |cache: &mut _| {
		dash.run_cached(dir.path(), cache, epi_data::DateOrder::default()).unwrap()
	};
	let first = run(&mut cache);
	assert_eq!(run(&mut cache).cards[0].text, first.cards[0].text);
	std::fs::write(&path, "Age\n10\n20\n").unwrap();
	std::fs::File::options()
		.write(true)
		.open(&path)
		.unwrap()
		.set_modified(std::time::UNIX_EPOCH)
		.unwrap();
	assert_eq!(run(&mut cache).total, 2);
}

#[test]
fn time_playback_steps_filters_and_round_trips() {
	let mut c = Card::new(Kind::Map);
	c.chart = "Points".into();
	(c.a, c.b) = ("Lat".into(), "Lon".into());
	c.time_field = "Onset".into();
	c.time_step = "Week".into();
	let d = |y, m, day| Date::from_ymd(y, m, day).unwrap();
	// weeks start on Monday: 2026-12-16 is a Wednesday
	assert_eq!(c.period_start(d(2026, 12, 16)), d(2026, 12, 14));
	assert_eq!(c.time_periods(&[d(2026, 12, 16), d(2026, 12, 29)]).len(), 3);
	assert_eq!(c.time_filter(d(2026, 12, 14)), r#"Onset < TXTTODATE("2026-12-21")"#);
	c.time_cumulative = false;
	c.filter = "Ill = (+)".into();
	assert_eq!(
		c.time_filter(d(2026, 12, 14)),
		r#"(Ill = (+)) AND (Onset >= TXTTODATE("2026-12-14") AND Onset < TXTTODATE("2026-12-21"))"#
	);
	c.time_step = "Month".into();
	assert_eq!(c.time_periods(&[d(2026, 11, 30), d(2027, 1, 2)]).len(), 3, "Nov, Dec, Jan");
	let dash =
		Dashboard { source: "x.csv".into(), cards: vec![c.clone()], ..Default::default() };
	let again = Dashboard::from_program(&dash.to_program()).unwrap();
	let back = &again.cards[0];
	assert_eq!(
		(back.time_field.as_str(), back.time_step.as_str(), back.time_cumulative),
		("Onset", "Month", false)
	);
}

#[test]
fn a_growth_chart_keeps_the_child_name() {
	let source = r#"READ {visits.csv}
GRAPH Months Kg GRAPHTYPE="Growth chart" IDFIELD="FKEY" CHILD="g1" REFERENCE="WHO 2006" INDICATOR="Weight (kg)" SEX="Girls" CHILDNAME="Ada""#;
	let d = Dashboard::from_program(source).unwrap();
	assert_eq!(d.cards[0].title(), "Growth chart · Ada");
	let again = Dashboard::from_program(&d.to_program()).unwrap();
	assert_eq!(again.cards[0].growth.name, "Ada");
	assert_eq!(again.cards[0].growth.child, "g1");
}

#[test]
fn growth_chart_reopens_and_plots_only_the_selected_child() {
	let dir = tempfile::tempdir().unwrap();
	std::fs::write(dir.path().join("visits.csv"),
			"Child,Months,Kg,Cm\nAda,8,8.2,70\nBen,3,6.1,63\nAda,2,5.3,56\nAda,90,20,120\nAda,4,,63\n").unwrap();
	let source = r#"READ {visits.csv}
GRAPH Months Kg GRAPHTYPE="Growth chart" IDFIELD="Child" CHILD="Ada" REFERENCE="CDC 2000" INDICATOR="Infant weight (kg)" SEX="Girls""#;
	let dashboard = Dashboard::from_program(source).unwrap();
	let path = dir.path().join("visits.pgm");
	dashboard.save(&path).unwrap();
	let reopened = Dashboard::from_program(&std::fs::read_to_string(path).unwrap()).unwrap();
	assert_eq!(dashboard.cards, reopened.cards);
	let result = reopened.run(dir.path()).unwrap();
	let card = &result.cards[0];
	assert_eq!(card.children, ["Ada", "Ben"]);
	assert!(card.text.contains("2 omitted"), "{}", card.text);
	let chart = &card.graphs[0];
	let epi_graph::Kind::Growth { points, .. } = &chart.kind else { panic!() };
	assert_eq!(points, &[(2., 5.3), (8., 8.2)]);
	let by_size = source
		.replace("Months Kg ", "Months Kg Cm ")
		.replace("Infant weight (kg)", "Weight for length (kg)");
	let size_dashboard = Dashboard::from_program(&by_size).unwrap();
	let size_dashboard = Dashboard::from_program(&size_dashboard.to_program()).unwrap();
	let size_result = size_dashboard.run(dir.path()).unwrap();
	let size_chart = &size_result.cards[0].graphs[0];
	assert_eq!(size_chart.x_title, "Recumbent length (cm)");
	let epi_graph::Kind::Growth { points, .. } = &size_chart.kind else { panic!() };
	assert_eq!(points, &[(56., 5.3), (70., 8.2)]);
	for theme in [epi_graph::Theme::Light, epi_graph::Theme::Dark] {
		let svg = epi_graph::svg(chart, theme, 900., 480.);
		for text in [
			"5th percentile",
			"Median",
			"95th percentile",
			"Age (months)",
			"Infant weight (kg)",
		] {
			assert!(svg.contains(text));
		}
		assert_eq!(svg.matches("<polyline").count(), 4);
	}
}

fn sample() -> Dashboard {
	let mut chart = Card::new(Kind::Chart);
	(chart.a, chart.chart) = ("ONSET".into(), "Epi Curve".into());
	Dashboard {
		source: "cases.csv".into(),
		form: String::new(),
		heading: None,
		recodes: Vec::new(),
		filter: "AGE > 10".into(),
		cards: vec![
			Card { a: "ILL".into(), ..Card::new(Kind::Frequency) },
			Card { a: "VILLAGE".into(), b: "ILL".into(), ..Card::new(Kind::Table) },
			Card { a: "AGE".into(), b: "ILL".into(), ..Card::new(Kind::Means) },
			chart,
			Card { a: "NAME AGE".into(), ..Card::new(Kind::List) },
			Card::new(Kind::Frequency), // not filled in yet
		],
	}
}

#[test]
fn fractional_ranges_classify_decimal_boundaries() {
	let mut r = Recode { source: "Value".into(), name: "Bucket".into(), ..Default::default() };
	r.fill_ranges(0.0, 0.4, 0.1).unwrap();
	assert_eq!(r.rows[2].1, "0.3");
	assert_eq!(r.rows[3], ("0.3".into(), "0.4".into(), "0.3 to < 0.4".into()));
	// CDC Rule_Recode.cs visits every matching numeric row; the last wins.
	r.rows.push(("0.35".into(), "0.4".into(), "overlap".into()));
	let dir = tempfile::tempdir().unwrap();
	std::fs::write(dir.path().join("edges.csv"), "Value\n0.299999999999\n0.3\n0.36\n0.4\n")
		.unwrap();
	let d = Dashboard { source: "edges.csv".into(), recodes: vec![r], ..Default::default() };
	let mut session = Session::new(dir.path().to_owned());
	session.run(&parse(&d.to_program()).unwrap()).unwrap();
	let data = session.data.unwrap();
	let bucket = &data.column("Bucket").unwrap().data;
	for (i, expected) in ["0.2 to < 0.3", "0.3 to < 0.4", "overlap", "0.4+"].iter().enumerate()
	{
		assert_eq!(bucket.display(i).as_deref(), Some(*expected));
	}
}

#[test]
fn unused_marked_filter_expires_after_one_command() {
	for command in ["SELECT", "DEFINE EXTRA NUMERIC"] {
		let p = format!(
				"READ {{cases.csv}}\n{CARD_FILTER_MARK}\nSELECT AGE > 50\n{command}\nFREQ ILL\n"
			);
		let d = Dashboard::from_program(&p).unwrap();
		assert_eq!(d.cards.len(), 1);
		assert!(d.cards[0].filter.is_empty());
		let results = d.run(&tests_dir()).unwrap();
		assert!(
			results.cards[0].text.contains("Total          4"),
			"{}",
			results.cards[0].text
		);
	}
}

#[test]
fn bad_filter_preserves_saved_dashboard_and_draft() {
	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("dashboard.pgm");
	let mut d = Dashboard { source: "cases.csv".into(), ..Default::default() };
	d.save(&path).unwrap();
	let before = std::fs::read(&path).unwrap();
	d.filter = "AGE >".into();
	assert!(d.save(&path).unwrap_err().contains("Dashboard filter"));
	assert_eq!(d.filter, "AGE >");
	d.filter.clear();
	let mut card = Card::new(Kind::Map);
	card.filter = "AGE >".into();
	d.cards.push(card);
	assert!(d.save(&path).unwrap_err().contains("Card 1 filter"));
	assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn runs_every_card_on_the_filtered_records() {
	let r = sample().run(&tests_dir()).unwrap();
	assert_eq!((r.total, r.shown), (4, 3)); // Ko Aung (8) filtered out
	assert_eq!(r.cards.len(), 6);
	assert!(r.cards[0].text.contains("Yes") && r.cards[0].error.is_none(), "{:?}", r.cards[0]);
	assert!(r.cards[1].text.contains("Loikaw"));
	assert!(
		r.cards[2].text.contains("AGE") || r.cards[2].text.contains("Mean"),
		"{}",
		r.cards[2].text
	);
	assert_eq!(r.cards[3].graphs.len(), 1);
	assert!(!r.cards[3].text.contains("[graph"));
	assert!(r.cards[4].text.contains("Daw Mya") && !r.cards[4].text.contains("Ko Aung"));
	assert!(r.cards[5].error.as_deref().unwrap().contains("choose a variable"));
}

#[test]
fn a_bad_card_or_filter_is_explained() {
	let mut d = sample();
	d.cards[0].a = "NOPE".into();
	let r = d.run(&tests_dir()).unwrap();
	assert!(r.cards[0].error.as_deref().unwrap().contains("NOPE"));
	assert!(r.cards[1].error.is_none()); // the others still show
	d.filter = "AGE >".into();
	assert!(d.run(&tests_dir()).unwrap_err().starts_with("Filter"));
	d.source = "nowhere.csv".into();
	assert!(d.run(&tests_dir()).is_err());
}

#[test]
fn saved_as_an_analysis_program_and_read_back() {
	let mut d = sample();
	d.cards.pop();
	let p = d.to_program();
	assert!(p.contains("READ {cases.csv}\nSELECT AGE > 10\nFREQ ILL\nTABLES VILLAGE ILL\nMEANS AGE ILL\nGRAPH ONSET GRAPHTYPE=\"Epi Curve\"\nLIST NAME AGE\n"), "{p}");
	let back = Dashboard::from_program(&p).unwrap();
	assert_eq!(back, d);
	// Analysis runs it as it is
	let mut s = Session::new(tests_dir());
	s.run(&parse(&p).unwrap()).unwrap();
	assert!(Dashboard::from_program("FREQ ILL\n").is_err());
}

/// A program's HEADER= is kept when the dashboard is saved, and used.
#[test]
fn the_heading_row_is_kept() {
	let dir = tempfile::tempdir().unwrap();
	std::fs::write(dir.path().join("a.csv"), "Clinic A,\nill,age\n1,34\n0,40\n").unwrap();
	let d = Dashboard::from_program("READ {a.csv} HEADER=2\nFREQ ill\n").unwrap();
	assert_eq!(d.heading, Some(2));
	assert!(d.to_program().contains("READ {a.csv} HEADER=2\n"), "{}", d.to_program());
	assert_eq!(d.run(dir.path()).unwrap().total, 2);
}

#[test]
fn table_card_with_text_answers_matches_the_cli_table() {
	let dir = tests_dir().join("fixtures");
	let data = epi_data::open(&dir.join("yes_no.csv"), None).unwrap();
	let mut table = epi_analysis::crosstab(&data, "Ate", "Ill", None).unwrap();
	table.exposure = "Food".into();
	table.outcome = "Sick".into();
	let text = |name: &str, expr: &str| Recode {
		name: name.into(),
		how: How::Expression,
		expr: expr.into(),
		numeric: false,
		..Default::default()
	};
	let dash = Dashboard {
		source: "yes_no.csv".into(),
		recodes: vec![text("Food", "Ate"), text("Sick", "Ill")],
		cards: vec![Card { a: "Food".into(), b: "Sick".into(), ..Card::new(Kind::Table) }],
		..Default::default()
	};
	let result = dash.run(&dir).unwrap();
	assert_eq!(result.recode_errors, [None, None]);
	let show = epi_analysis::report::Show { percents: true, ..Default::default() };
	let expected = epi_analysis::report::crosstab_with(&table, show);
	assert_eq!(result.cards[0].text, expected.trim_matches('\n'));
}
