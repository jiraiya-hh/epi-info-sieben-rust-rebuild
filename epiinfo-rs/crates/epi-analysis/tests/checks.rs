//! CHECKS=ON against R (oracle/check_commands.R), and what it refuses.

use epi_analysis::checks::{regress_checks, RegressChecks};
use epi_analysis::program::{parse, Session};
use epi_analysis::{regress, TermSpec};
use epi_graph::Kind;

const DATA: &str = include_str!("fixtures/check_commands.csv");
const REFERENCE: &str = include_str!("fixtures/check_commands_r.txt");

fn session(name: &str, commands: &str) -> Session {
	let dir = std::env::temp_dir().join(format!("epi-checks-{}-{name}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(dir.join("data.csv"), DATA).unwrap();
	let mut session = Session::new(dir);
	session.run(&parse(&format!("READ {{data.csv}}\n{commands}\n")).unwrap()).unwrap();
	session
}

fn model(terms: &[&str]) -> RegressChecks {
	let data = epi_data::csv_reader::read_csv(DATA.as_bytes()).unwrap();
	let terms: Vec<TermSpec> = terms.iter().map(|t| TermSpec::parse(t)).collect();
	let fit = regress(&data, "Days", &terms, 0.95).unwrap();
	regress_checks(&data, "Days", &terms, &fit, 0.95).unwrap()
}

/// R's numbers on the line with this name.
fn reference(name: &str) -> Vec<f64> {
	let line = REFERENCE
		.lines()
		.find(|l| l.split('|').next() == Some(name))
		.unwrap_or_else(|| panic!("no {name} from R"));
	line.split('|').skip(1).map(|v| v.parse().unwrap()).collect()
}

fn close(got: &[f64], name: &str) {
	let want = reference(name);
	assert_eq!(got.len(), want.len(), "{name}");
	for (g, w) in got.iter().zip(&want) {
		assert!((g - w).abs() <= 2e-7 * w.abs().max(1.0), "{name}: {got:?}, R {want:?}");
	}
}

#[test]
fn regression_checks_match_r() {
	let c = model(&["Clinic", "Fever", "Age", "Weight"]);
	assert_eq!(c.slopes.len(), 4);
	for s in &c.slopes {
		let t = s.test.as_ref().unwrap();
		close(&[t.f, t.df, s.residual_df, t.p], &format!("slope {} {}", s.group, s.number));
	}
	assert_eq!(c.terms.len(), 4);
	for t in &c.terms {
		let got = [t.test.f, t.test.p, t.partial_eta, t.inflation.unwrap()];
		close(&got, &format!("term {}", t.name));
	}
	assert_eq!(c.adjusted.len(), 2);
	for a in &c.adjusted {
		for (level, m) in a.levels.iter().zip(&a.means) {
			let name = format!("mean {} {level}", a.variable);
			close(&[m.mean, m.lower, m.upper, m.se], &name);
		}
		for p in &a.pairs {
			let (first, second) = (&a.levels[p.first], &a.levels[p.second]);
			let name = format!("pair {} {second} - {first}", a.variable);
			close(&[p.diff, p.lower, p.upper, p.p], &name);
		}
	}
	for (record, distance) in &c.influential {
		close(&[*distance], &format!("cook {record}"));
	}
}

#[test]
fn the_plots_hold_the_values_of_r() {
	let c = model(&["Clinic", "Fever", "Age", "Weight"]);
	let rows: Vec<Vec<f64>> = REFERENCE
		.lines()
		.filter_map(|l| l.strip_prefix("plot|"))
		.map(|l| l.split('|').map(|v| v.parse().unwrap()).collect())
		.collect();
	let points = |i: usize| match &c.plots[i].kind {
		Kind::Residuals { points, marks, .. } => (points, marks),
		_ => panic!("plot {i}"),
	};
	assert_eq!(c.plots.len(), 6);
	for (i, r) in rows.iter().enumerate() {
		let ratio = r[3] / (1.0 - r[3]);
		let want = [
			(r[0], r[1]),
			(r[0], r[2].abs().sqrt()),
			((i + 1) as f64, r[4]),
			(r[3], r[2]),
			(ratio, r[4]),
		];
		for (plot, (x, y)) in [0, 2, 3, 4, 5].into_iter().zip(want) {
			let got = points(plot).0[i];
			assert!((got.0 - x).abs() < 1e-8 && (got.1 - y).abs() < 1e-8, "{plot} {i}");
		}
	}
	let mut sorted: Vec<f64> = rows.iter().map(|r| r[2]).collect();
	sorted.sort_by(f64::total_cmp);
	for (got, want) in points(1).0.iter().zip(sorted) {
		assert!((got.1 - want).abs() < 1e-8);
	}
	assert_eq!((points(4).1.limits.len(), points(5).1.limits.len()), (4, 3));
	assert!(points(3).1.stems);
	assert!(points(0).1.smooth.len() > 2);
	for (i, chart) in c.plots.iter().enumerate() {
		let svg = epi_graph::svg(chart, epi_graph::Theme::Light, 700.0, 420.0);
		assert_eq!(svg.contains("stroke-dasharray"), i >= 4, "plot {i}");
		assert!(!svg.contains("NaN"), "plot {i}: {svg}");
	}
}

#[test]
fn a_product_in_the_model_leaves_out_what_would_mislead() {
	let c = model(&["Clinic", "Age", "Clinic*Age"]);
	assert!(c.slopes.is_empty(), "the product is there already");
	assert!(c.terms.is_empty() && c.adjusted.is_empty());
	assert_eq!(c.plots.len(), 6);
}

#[test]
fn checks_are_offered_without_a_verdict() {
	let s = session("words", "MEANS Days Clinic CHECKS=ON\nMEANS Days Fever CHECKS=ON");
	for want in ["Levene", "Welch's ANOVA", "Games–Howell", "Cohen's d"] {
		assert!(s.output.contains(want), "{want}\n{}", s.output);
	}
	assert_eq!(s.graphs.len(), 4);
	assert_eq!(s.output.matches("Games–Howell").count(), 1, "two groups need no pairs");
	let s = session("pairs", "TTEST Age Weight CHECKS=ON");
	assert!(s.output.contains("Wilcoxon signed-rank"), "{}", s.output);
	assert_eq!(s.graphs.len(), 1);
	let s = session("off", "MEANS Days Clinic CHECKS=OFF\nTTEST Age Weight");
	assert!(!s.output.contains("Checks") && s.graphs.is_empty());
}

#[test]
fn checks_say_when_they_do_not_work() {
	let s = session("weights", "REGRESS Days = Age WEIGHTVAR=Age CHECKS=ON");
	assert!(s.output.contains("does not work with WEIGHTVAR"), "{}", s.output);
	assert!(parse("MEANS Age CHECKS=ON").is_err(), "needs groups");
	assert!(parse("MEANS Age Sex PSUVAR=Village CHECKS=ON").is_err());
	assert!(parse("REGRESS Y = X CHECKS=MAYBE").is_err());
	// LOGISTIC names an option it does not know, instead of running without it
	let s = session("logistic", "LOGISTIC Fever = Age CHECKS=ON");
	assert!(s.output.contains("CHECKS"), "{}", s.output);
}
