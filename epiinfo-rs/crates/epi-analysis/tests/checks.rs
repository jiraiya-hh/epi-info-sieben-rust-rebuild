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
	assert!(parse("LOGISTIC Fever = Age CHECKS=MAYBE").is_err());
}

#[test]
fn leverage_one_only_excludes_the_record_from_plots_that_divide_by_one_minus_h() {
	let csv = "y,g\n2,A\n5,A\n3,A\n4,B\n7,B\n5,B\n8,C\n";
	let data = epi_data::csv_reader::read_csv(csv.as_bytes()).unwrap();
	let terms = [TermSpec::parse("g")];
	let fit = regress(&data, "y", &terms, 0.95).unwrap();
	let c = regress_checks(&data, "y", &terms, &fit, 0.95).unwrap();
	let m = c.model.as_ref().unwrap();
	// hatvalues, rstandard and cooks.distance of lm(y ~ g) in R.
	let z = [-1.0690449676496983, 1.336306209562122, -0.2672612419124242];
	let cook = [0.1904761904761908, 0.2976190476190475, 0.01190476190476188];
	for i in 0..6 {
		assert!((m.leverage[i] - 1. / 3.).abs() < 1e-12);
		assert!((m.standardized[i] - z[i % 3]).abs() < 1e-12);
		assert!((m.cooks[i] - cook[i % 3]).abs() < 1e-12);
	}
	assert_eq!(c.plots.len(), 6);
	for (i, chart) in c.plots.iter().enumerate() {
		let Kind::Residuals { points, .. } = &chart.kind else { panic!() };
		assert_eq!(points.len(), if i == 0 { 7 } else { 6 });
	}
	assert!(epi_analysis::report::regress_checks(&c, 0.95).contains("leverage 1 (7)"));
}

#[test]
fn logistic_checks_are_optional_and_leave_the_fit_alone() {
	let base = "LOGISTIC Fever = Age Clinic";
	let plain = session("plain_logit", base);
	let off = session("plain_logit", &format!("{base} CHECKS=OFF"));
	assert_eq!(plain.output, off.output);
	assert!(off.graphs.is_empty());
	let on = session("plain_logit", &format!("{base} CHECKS=ON"));
	assert!(on.output.starts_with(&plain.output), "{}", on.output);
	for label in [
		"per coefficient",
		"Straight line",
		"GVIF",
		"Highest leverage",
		"Cook's distance",
		"Hosmer–Lemeshow",
		"ROC curve",
	] {
		assert!(on.output.contains(label), "{label}\n{}", on.output);
	}
	assert_eq!(on.output.matches("chi-square(1) =").count(), 1);
	assert_eq!(on.graphs.len(), 2);
	for chart in &on.graphs {
		let svg = epi_graph::svg(chart, epi_graph::Theme::Light, 700., 420.);
		assert!(!svg.contains("NaN"));
	}
}

#[test]
fn logistic_warns_about_perfect_splits_and_small_counts() {
	let mut s = Session::default();
	let csv = "y,x\n0,0\n0,0\n1,1\n0,0\n1,1\n1,1\n";
	s.data = Some(epi_data::csv_reader::read_csv(csv.as_bytes()).unwrap());
	s.run(&parse("LOGISTIC y = x CHECKS=ON").unwrap()).unwrap();
	assert!(s.output.contains("Below 10"), "{}", s.output);
	assert!(s.output.contains("Separation: x"), "{}", s.output);
	assert!(!s.output.contains("adding a square"));
	assert!(s.output.contains("Hosmer–Lemeshow unavailable"));
}

#[test]
fn no_ordinary_checks_for_matching_or_weights() {
	let mut s = Session::new(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests"));
	let cmd = "READ {matched_data.csv}\nLOGISTIC CASE = DIET WEIGHT MATCHVAR=PAIR CHECKS=ON";
	s.run(&parse(cmd).unwrap()).unwrap();
	let w = session("weighted_logit", "LOGISTIC Fever = Age WEIGHTVAR=Age CHECKS=ON");
	for run in [s, w] {
		assert!(run.output.contains("ordinary logistic regression"), "{}", run.output);
		assert!(run.output.contains("Odds Ratio") && run.graphs.is_empty());
	}
	assert!(parse("LOGISTIC y = x PSUVAR=site CHECKS=ON").is_err());
}
