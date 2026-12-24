//! GRAPH counting: epidemic-curve intervals (empty ones kept), stacks,
//! columns, intervals as written in commands.

use epi_analysis::graph::{columns, epi_curve, Interval, Unit};
use epi_graph::Kind;
use std::path::PathBuf;

fn series(g: &epi_analysis::graph::Graph) -> Vec<(String, Vec<f64>)> {
	match &g.chart.kind {
		Kind::EpiCurve { series, .. } | Kind::Columns { series, .. } => {
			series.iter().map(|s| (s.name.clone(), s.values.clone())).collect()
		}
		_ => vec![],
	}
}

#[test]
fn intervals_parse() {
	assert_eq!(Interval::parse("6 Hours"), Some(Interval { count: 6, unit: Unit::Hours }));
	assert_eq!(Interval::parse("1 day"), Some(Interval { count: 1, unit: Unit::Days }));
	assert_eq!(Interval::parse("weeks"), Some(Interval { count: 1, unit: Unit::Weeks }));
	assert_eq!(Interval::parse("10").map(|i| i.count), Some(10));
	assert_eq!(Interval::parse("3 fortnights"), None);
}

#[test]
fn numeric_bins_and_columns_on_fixture() {
	let d = epi_data::open(
		&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/km_data.csv"),
		None,
	)
	.unwrap();
	// SURVTIME 1..35 in bins of 10 from 0
	let g = epi_curve(&d, "SURVTIME", None, Interval::parse("10"), None).unwrap();
	assert_eq!(g.labels, ["0–10", "10–20", "20–30", "30–40"]);
	assert_eq!(g.missing, 1);
	assert_eq!(series(&g)[0].1.iter().sum::<f64>(), 41.0);
	let c = columns(&d, "TREATMENT", Some("RELAPSE"), false).unwrap();
	assert_eq!(c.labels, ["6-MP", "Placebo"]);
	let s = series(&c);
	assert_eq!(s[0].0, "Yes"); // Yes first, as in TABLES
	assert_eq!(s[0].1, [9.0, 21.0]);
	assert_eq!(s[1].1, [12.0, 0.0]);
	assert!(epi_analysis::graph::table(&c).contains("Total"));
}

/// Oswego: onsets by hour from 15:00 on 18 April to 10:00 on 19 April —
/// 46 cases, peak 10 at 01:00, the quiet hours kept as zeros.
#[test]
fn oswego_hourly_curve() {
	let Some(dir) = std::env::var_os("EPI_SAMPLES").map(PathBuf::from) else { return };
	let d = epi_data::open(&dir.join("Sample/Sample.mdb"), Some("Oswego")).unwrap();
	let g = epi_curve(&d, "DATEONSET", None, None, None).unwrap();
	assert_eq!(g.labels.first().unwrap(), "04-18 15:00");
	assert_eq!(g.labels.len(), 20);
	let v = &series(&g)[0].1;
	assert_eq!(v.iter().sum::<f64>(), 46.0);
	assert_eq!(v[10], 10.0); // 01:00
	assert_eq!(v[1], 0.0);
	// 2-hour intervals stacked by sex
	let g = epi_curve(&d, "DATEONSET", Some("SEX"), Interval::parse("2 hours"), None).unwrap();
	let s = series(&g);
	assert_eq!(s.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["Female", "Male"]);
	assert_eq!(s.iter().map(|x| x.1.iter().sum::<f64>()).sum::<f64>(), 46.0);
}

#[test]
fn count_chart_kinds_and_scatter() {
	use epi_analysis::graph::{counts, scatter, CountChart};
	let d = epi_data::open(
		&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/km_data.csv"),
		None,
	)
	.unwrap();
	let pie = counts(&d, "TREATMENT", Some("RELAPSE"), CountChart::Pie).unwrap();
	let Kind::Pie { slices } = &pie.chart.kind else { panic!() };
	assert_eq!(slices, &[("6-MP".to_string(), 21.0), ("Placebo".to_string(), 21.0)]);
	assert!(epi_analysis::graph::table(&pie).contains("50.0%"));
	assert!(matches!(
		counts(&d, "TREATMENT", None, CountChart::Bar).unwrap().chart.kind,
		Kind::Bars { .. }
	));
	assert!(matches!(
		counts(&d, "TREATMENT", None, CountChart::Area).unwrap().chart.kind,
		Kind::Lines { area: true, .. }
	));
	let (sc, missing) = scatter(&d, "SURVTIME", "CENSORED").unwrap();
	assert_eq!(missing, 1);
	let Kind::Scatter { points, .. } = sc.kind else { panic!() };
	assert_eq!(points.len(), 41);
	assert!(scatter(&d, "TREATMENT", "SURVTIME").is_err());
}

#[test]
fn weekly_bars_can_start_on_the_epi_week() {
	// Wednesday 7, Sunday 11 and Monday 12 August 2024
	let d = epi_data::csv_reader::read_csv(&b"Seen\n2024-08-07\n2024-08-11\n2024-08-12\n"[..])
		.unwrap();
	let curve = |start| epi_curve(&d, "Seen", None, Interval::parse("1 week"), start);
	let bars = |start| {
		let g = curve(start).unwrap();
		(g.labels.clone(), series(&g)[0].1.to_vec())
	};
	let labels = |a: &str, b: &str| vec![a.to_string(), b.to_string()];
	// Epi Info 7: from the first record
	assert_eq!(bars(None).0, ["2024-08-07"]);
	assert_eq!(bars(Some("Monday")), (labels("2024-08-05", "2024-08-12"), vec![2.0, 1.0]));
	assert_eq!(bars(Some("sunday")), (labels("2024-08-04", "2024-08-11"), vec![1.0, 2.0]));
	let title = |start| curve(start).unwrap().chart.x_title;
	assert_eq!(title(Some("Monday")), "Seen (per week, from Monday)");
	assert_eq!(title(None), "Seen (per week, from Wednesday)");
	assert!(curve(Some("Mondy")).unwrap_err().to_string().contains("weekday such as Monday"));
}

/// The week numbers on the axis are those of EPIWEEK(), 1990 to 2040.
#[test]
fn axis_weeks_agree_with_epiweek() {
	use epi_analysis::program::{parse, Session};
	let first = epi_data::Date::parse("1990-01-01").unwrap().days; // a Monday
	let mut csv = String::from("Mon,Sun\n");
	for week in 0..2660 {
		let day = |shift| epi_data::Date { days: first + 7 * week + shift };
		csv += &format!("{},{}\n", day(0), day(-1));
	}
	let dir = tempfile::tempdir().unwrap();
	std::fs::write(dir.path().join("w.csv"), csv).unwrap();
	let mut s = Session::new(dir.path());
	s.run(&parse("READ {w.csv}\nDEFINE A TEXTINPUT\nDEFINE B TEXTINPUT\nASSIGN A = EPIYEARWEEK(Mon, 2)\nASSIGN B = EPIYEARWEEK(Sun, 1)").unwrap()).unwrap();
	let d = s.data.as_ref().unwrap();
	let text = |name: &str, i| d.column(name).unwrap().data.display(i).unwrap();
	for i in 0..d.rows() {
		for (day, week) in [("Mon", "A"), ("Sun", "B")] {
			let (y, w) = epi_graph::epi_week(&text(day, i)).unwrap();
			assert_eq!(format!("{y}:{w:02}"), text(week, i), "{}", text(day, i));
		}
	}
}
