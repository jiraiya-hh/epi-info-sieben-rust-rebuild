//! The SVG drawing: structure, legend rule, empty bins, escaping, themes.

use epi_graph::{nice_axis, svg, Chart, Kind, Series, StepSeries, Theme};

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
    let one =
        svg(&chart(Kind::Pie { slices: vec![("All".into(), 5.0)] }), Theme::Light, 900.0, 480.0);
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
        &chart(Kind::Scatter { points: vec![(-2.0, 5.0), (3.0, 7.5)] }),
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
