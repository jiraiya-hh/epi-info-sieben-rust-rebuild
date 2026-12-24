//! The SVG drawing: structure, legend rule, empty bins, escaping, themes.

use epi_graph::{bar_at, nice_axis, svg, Chart, Kind, Series, StepSeries, Theme};

fn curve(series: Vec<Series>) -> Chart {
	Chart {
		title: "A & B <test>".into(),
		x_title: "Onset".into(),
		y_title: "Count".into(),
		kind: Kind::EpiCurve { bins: vec!["d1".into(), "d2".into(), "d3".into()], series },
	}
}

#[test]
fn epi_curve_marks_and_tooltips() {
	let s = svg(
		&curve(vec![Series { name: "Ill".into(), values: vec![2.0, 0.0, 5.0] }]),
		Theme::Light,
		600.0,
		300.0,
	);
	assert!(s.starts_with("<svg") && s.trim_end().ends_with("</svg>"));
	// two bars (the empty interval draws nothing but keeps its slot), each with a tooltip
	assert_eq!(s.matches("<path").count(), 2);
	assert!(s.contains("<title>d3: 5</title>"));
	// one series: no legend swatch; title escaped
	assert!(!s.contains(r#"rx="3""#));
	assert!(s.contains("A &amp; B &lt;test&gt;"));
	assert!(s.contains("#fcfcfb") && s.contains("#2a78d6"));
}

#[test]
fn stacked_series_get_legend_and_fixed_colours() {
	let c = curve(vec![
		Series { name: "F".into(), values: vec![1.0, 2.0, 3.0] },
		Series { name: "M".into(), values: vec![1.0, 0.0, 1.0] },
	]);
	let light = svg(&c, Theme::Light, 600.0, 300.0);
	assert_eq!(light.matches(r#"rx="3""#).count(), 2); // legend swatches
	assert!(light.contains("#eb6834")); // slot 2
	let dark = svg(&c, Theme::Dark, 600.0, 300.0);
	assert!(dark.contains("#1a1a19") && dark.contains("#3987e5") && !dark.contains("#2a78d6"));
}

#[test]
fn steps_draw_curve_and_censor_ticks() {
	let c = Chart {
		title: "S".into(),
		x_title: "t".into(),
		y_title: "S(t)".into(),
		kind: Kind::Steps {
			series: vec![StepSeries {
				name: "g".into(),
				points: vec![(0.0, 1.0), (3.0, 0.5)],
				marks: vec![(4.0, 0.5)],
			}],
			y_max: Some(1.0),
		},
	};
	let s = svg(&c, Theme::Light, 600.0, 300.0);
	assert!(s.contains(r#"fill="none""#) && s.contains("censored at 4"));
	assert!(s.contains(">100%<") && s.contains(">50%<"));
}

#[test]
fn nice_axes() {
	assert_eq!(nice_axis(10.0, 6), (2.0, 10.0));
	assert_eq!(nice_axis(46.0, 6), (10.0, 50.0));
	assert_eq!(nice_axis(0.0, 6), (1.0, 1.0));
}

fn chart(kind: Kind) -> Chart {
	Chart { title: "T".into(), x_title: "x".into(), y_title: "y".into(), kind }
}

#[test]
fn pie_ring_shares_and_legend() {
	let s = svg(
		&chart(Kind::Pie { slices: vec![("Female".into(), 44.0), ("Male".into(), 31.0)] }),
		Theme::Light,
		900.0,
		480.0,
	);
	assert!(s.contains("Female: 44 (58.7%)") && s.contains("Male: 31 (41.3%)"));
	assert!(s.contains(">75<")); // total in the middle
			      // the larger slice takes the long way round
	assert!(s.contains(" 0 1 1 "));
	// a single slice is a full ring, not a degenerate arc
	let one = svg(
		&chart(Kind::Pie { slices: vec![("All".into(), 5.0)] }),
		Theme::Light,
		900.0,
		480.0,
	);
	assert!(one.contains("<circle") && one.contains("All: 5 (100.0%)"));
}

#[test]
fn bars_lines_area_scatter() {
	let cats = vec!["a".to_string(), "b".to_string()];
	let two = vec![
		Series { name: "s1".into(), values: vec![3.0, 1.0] },
		Series { name: "s2".into(), values: vec![2.0, 2.0] },
	];
	let bars = svg(
		&chart(Kind::Bars { categories: cats.clone(), series: two.clone() }),
		Theme::Light,
		900.0,
		480.0,
	);
	assert_eq!(bars.matches("<path").count(), 4);
	assert!(bars.contains("a · s1: 3"));
	let line = svg(
		&chart(Kind::Lines { categories: cats.clone(), series: two.clone(), area: false }),
		Theme::Light,
		900.0,
		480.0,
	);
	assert_eq!(line.matches("<circle").count(), 4);
	assert!(!line.contains("fill-opacity"));
	let area = svg(
		&chart(Kind::Lines { categories: cats, series: two, area: true }),
		Theme::Light,
		900.0,
		480.0,
	);
	assert_eq!(area.matches(r#"fill-opacity="0.85""#).count(), 2); // stacked areas
	let sc = svg(
		&chart(Kind::Scatter { points: vec![(-2.0, 5.0), (3.0, 7.5)], line: None }),
		Theme::Dark,
		900.0,
		480.0,
	);
	assert!(sc.contains("<title>(-2, 5)</title>") && sc.contains("#1a1a19"));
}

#[test]
fn nice_ranges() {
	assert_eq!(epi_graph::nice_range(-2.0, 3.0, 5), (-2.0, 1.0, 3.0));
	assert_eq!(epi_graph::nice_range(21.0, 89.0, 6), (20.0, 20.0, 100.0));
}

/// `n` months from December 2017, one more case each month.
fn months(n: usize) -> Chart {
	let bins = (11..11 + n).map(|m| format!("{}-{:02}", 2017 + m / 12, m % 12 + 1)).collect();
	let values = (1..=n).map(|v| v as f64).collect();
	let mut chart = curve(vec![]);
	chart.kind = Kind::EpiCurve { bins, series: vec![Series { name: "n".into(), values }] };
	chart
}

#[test]
fn every_month_of_a_long_curve_is_named() {
	let s = svg(&months(69), Theme::Light, 900.0, 480.0);
	assert_eq!(s.matches(">D</text>").count(), 6, "December 2017 to 2022");
	assert_eq!(s.matches(">F</text>").count(), 6, "February 2018 to 2023");
	for year in 2018..=2023 {
		assert_eq!(s.matches(&format!(">{year}</text>")).count(), 1, "{year}");
	}
	// a short curve has room for whole labels, a very long one for quarters
	assert!(svg(&months(8), Theme::Light, 900.0, 480.0).contains(">2018-03</text>"));
	let s = svg(&months(130), Theme::Light, 900.0, 480.0);
	assert!(s.contains(">O</text>") && !s.contains(">D</text>"));
	assert!(svg(&months(24), Theme::Light, 900.0, 480.0).contains(">Feb</text>"));
}

#[test]
fn pointing_at_a_bar_names_it() {
	let c = months(69);
	let size = (900.0, 480.0);
	let texts: Vec<String> =
		(0..900).filter_map(|x| bar_at(&c, size, (f64::from(x), 300.0))).collect();
	assert_eq!(texts.first().unwrap(), "2017-12: 1");
	assert_eq!(texts.last().unwrap(), "2023-08: 69");
	assert_eq!(bar_at(&c, size, (5.0, 300.0)), None);
	// the place agrees with the drawing: the middle of the axis letter
	let s = svg(&c, Theme::Light, 900.0, 480.0);
	let first = s.split(">D</text>").next().unwrap().rsplit("<text x=\"").next().unwrap();
	let x: f64 = first.split('"').next().unwrap().parse().unwrap();
	assert_eq!(bar_at(&c, size, (x, 300.0)).unwrap(), "2017-12: 1");
}

#[test]
fn a_long_weekly_curve_shows_epi_weeks_only_when_they_are() {
	let mut chart = months(1);
	let mut weekly = |first: u32| {
		// 26 weeks from November 2022
		let day = |i: u32| {
			let mut d = first + 7 * i;
			for (year, month, days) in [
				(2022, 11, 30),
				(2022, 12, 31),
				(2023, 1, 31),
				(2023, 2, 28),
				(2023, 3, 31),
				(2023, 4, 30),
			] {
				if d <= days {
					return format!("{year}-{month:02}-{d:02}");
				}
				d -= days;
			}
			unreachable!()
		};
		let series = vec![Series { name: "n".into(), values: vec![1.0; 25] }];
		chart.kind = Kind::EpiCurve { bins: (0..25).map(day).collect(), series };
		svg(&chart, Theme::Light, 900.0, 480.0)
	};
	// Monday 7 November 2022 starts week 45
	let s = weekly(7);
	assert!(s.contains(">Week</text>")
		&& s.contains(">45</text>")
		&& s.contains(">2023</text>"));
	assert!(s.contains("<title>Week 45 of 2022, 2022-11-07 to 2022-11-13: 1</title>"));
	// from a Wednesday: dates, as before
	let s = weekly(2);
	assert!(!s.contains(">Week</text>") && s.contains(">2022-11-02</text>"));
}
