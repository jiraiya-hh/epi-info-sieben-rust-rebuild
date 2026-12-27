//! CHECKS=ON as text: what a method assumes, and what to use instead.

use super::*;
use crate::checks::{Adjusted, GroupChecks, PairChecks, RegressChecks, SlopeCheck, TermCheck};
use epi_stats::checks::{FTest, Pair, RobustTerm};
use epi_stats::normality::Shapiro;

const HEAD: &str = "\n  Checks: look at the plots below first, then at these numbers";
const FOOT: &str = "\n  A large p does not prove that an assumption holds. Small samples miss
  problems, and large samples find small ones that do not matter.";
/// How to read the pictures, in the order they are drawn.
const PLOTS: &str = "\n  The six plots (R: plot(model, which = 1:6))
  1  Residuals vs fitted: the red line should be nearly level. A curve means
     that a straight line does not fit.
  2  Normal Q-Q: the points should follow the line.
  3  Scale-Location: the red line should be nearly level. A slope means that
     the spread grows or shrinks.
  4  Cook's distance: how much each record moves the result. Look at the ones
     that stand far above the others.
  5  Residuals vs leverage: a point beyond a dashed line moves the result a lot.
  6  Cook's distance vs leverage: shows why. Far right: unusual values. Above
     the dashed line for 2 or 3: far from its fitted value.
  Look up a record that stands out before you change anything. The numbers
  beside points are record numbers, in the data as it is now.";

/// One check on a line: its name, its statistic, its p-value.
fn line(o: &mut String, name: &str, statistic: &str, pv: f64) {
	let shown = p(pv);
	let sign = if shown.starts_with('<') { "p" } else { "p =" };
	// a long name takes a line of its own, so that the numbers stay in line
	if name.chars().count() > 44 {
		writeln!(o, "  {name}\n  {:<44} {statistic:<28} {sign} {shown}", "").unwrap();
	} else {
		writeln!(o, "  {name:<44} {statistic:<28} {sign} {shown}").unwrap();
	}
}

/// A test that could not be made says so.
fn none(o: &mut String, name: &str) {
	writeln!(o, "  {name:<44} could not be calculated").unwrap();
}

fn df(v: f64) -> String {
	if v.fract() == 0.0 {
		format!("{v:.0}")
	} else {
		format!("{v:.2}")
	}
}

fn f_line(o: &mut String, name: &str, test: Option<FTest>) {
	let Some(t) = test else { return none(o, name) };
	let statistic = format!("F({}, {}) = {}", df(t.df1), df(t.df2), num(t.f));
	line(o, name, &statistic, t.p);
}

fn normality(o: &mut String, what: &str, test: Option<Shapiro>) {
	let name = format!("Normal {what}, Shapiro–Wilk");
	match test {
		Some(s) => line(o, &name, &format!("W = {:.4}", s.w), s.p),
		None => none(o, &name),
	}
}

fn pair_table(o: &mut String, levels: &[String], pairs: &[Pair], pct: &str) {
	let name = |c: &Pair| format!("{} - {}", levels[c.second], levels[c.first]);
	let w = pairs.iter().map(|c| name(c).chars().count()).max().unwrap_or(0).max(12) + 2;
	writeln!(
		o,
		"  {:<w$} {:>11} {:>11} {:>11} {:>13}",
		"Comparison",
		"Difference",
		format!("{pct} LCL"),
		format!("{pct} UCL"),
		"Adjusted p"
	)
	.unwrap();
	for c in pairs {
		writeln!(
			o,
			"  {:<w$} {:>11.4} {:>11.4} {:>11.4} {:>13}",
			name(c),
			c.diff,
			c.lower,
			c.upper,
			p(c.p)
		)
		.unwrap();
	}
}

/// MEANS … CHECKS=ON.
pub fn group_checks(c: &GroupChecks) -> String {
	let mut o = format!("{HEAD}\n");
	f_line(&mut o, "Equal spread, Levene (from the medians)", c.levene);
	normality(&mut o, "residuals", c.normality);
	writeln!(o, "\n  If the spreads differ, use these instead").unwrap();
	f_line(&mut o, "Welch's ANOVA", c.welch);
	if let Some(pairs) = &c.pairs {
		writeln!(o, "\n  Games–Howell pairwise comparisons").unwrap();
		pair_table(&mut o, &c.groups, pairs, "95%");
	}
	writeln!(o, "\n  If the values are far from normal, use the test on ranks above.").unwrap();
	writeln!(o, "{FOOT}").unwrap();
	o
}

/// TTEST … CHECKS=ON.
pub fn pair_checks(c: &PairChecks) -> String {
	let mut o = format!("{HEAD}\n");
	normality(&mut o, "differences", c.normality);
	writeln!(o, "\n  If the differences are far from normal, use this instead").unwrap();
	let name = "Wilcoxon signed-rank test";
	match c.signed_rank {
		Some(s) => {
			let how = if s.exact { "exact" } else { "approximate" };
			line(&mut o, name, &format!("V = {} ({how})", num(s.v)), s.p);
			if s.zeros > 0 {
				writeln!(o, "  ({} pairs without a difference left out)", s.zeros)
					.unwrap();
			}
		}
		None => none(&mut o, name),
	}
	writeln!(o, "{FOOT}").unwrap();
	o
}

/// REGRESS … CHECKS=ON.
pub fn regress_checks(c: &RegressChecks, confidence: f64) -> String {
	let pct = format!("{:.0}%", confidence * 100.0);
	let mut o = format!("{HEAD}\n");
	normality(&mut o, "residuals", c.normality);
	let spread = "Even spread, Breusch–Pagan";
	match c.model.as_ref().and_then(|m| m.breusch_pagan) {
		Some(t) => {
			let statistic = format!("chi-square({}) = {}", df(t.df), num(t.chi2));
			line(&mut o, spread, &statistic, t.p);
		}
		None => none(&mut o, spread),
	}
	slopes(&mut o, &c.slopes);
	influential(&mut o, &c.influential);
	term_table(&mut o, &c.terms);
	for a in &c.adjusted {
		adjusted(&mut o, a, &pct);
	}
	if let Some(robust) = c.model.as_ref().and_then(|m| m.robust.as_ref()) {
		robust_table(&mut o, robust, &pct);
	}
	writeln!(o, "{PLOTS}").unwrap();
	writeln!(o, "{FOOT}").unwrap();
	o
}

fn slopes(o: &mut String, slopes: &[SlopeCheck]) {
	if slopes.is_empty() {
		return;
	}
	writeln!(o, "\n  Does each number act alike in every group?").unwrap();
	for s in slopes {
		let name = format!("{} * {}", s.group, s.number);
		let test = s.test.as_ref().map(|t| FTest {
			f: t.f,
			df1: t.df,
			df2: s.residual_df,
			p: t.p,
		});
		f_line(o, &name, test);
	}
	writeln!(o, "  (a small p: the difference between the groups depends on that number)")
		.unwrap();
}

fn influential(o: &mut String, records: &[(usize, f64)]) {
	if records.is_empty() {
		return;
	}
	let list: Vec<String> =
		records.iter().map(|(row, cook)| format!("{row} ({cook:.4})")).collect();
	writeln!(o, "\n  Records that move the result most (Cook's distance): {}", list.join(", "))
		.unwrap();
}

fn term_table(o: &mut String, terms: &[TermCheck]) {
	if terms.is_empty() {
		return;
	}
	let w = terms.iter().map(|t| t.name.chars().count()).max().unwrap_or(0).max(8) + 2;
	writeln!(
		o,
		"\n  {:<w$} {:>4} {:>11} {:>13} {:>13} {:>10}",
		"Each term, given the others",
		"df",
		"F",
		"P-Value",
		"Partial η²",
		"Overlap",
		w = w.max(29)
	)
	.unwrap();
	for t in terms {
		writeln!(
			o,
			"  {:<w$} {:>4.0} {:>11} {:>13} {:>13.4} {:>10}",
			t.name,
			t.test.df,
			num(t.test.f),
			p(t.test.p),
			t.partial_eta,
			t.inflation.map_or("—".into(), |v| format!("{v:.2}")),
			w = w.max(29)
		)
		.unwrap();
	}
	if terms.iter().any(|t| t.inflation.is_some()) {
		writeln!(o, "  (Overlap 1 = none; above 2 the terms are hard to tell apart; R: car::vif, GVIF^(1/(2*Df)))")
			.unwrap();
	}
}

fn adjusted(o: &mut String, a: &Adjusted, pct: &str) {
	writeln!(o, "\n  Adjusted means of {} (other terms at their average)", a.variable).unwrap();
	let w = a.levels.iter().map(|l| l.chars().count()).max().unwrap_or(0).max(12) + 2;
	writeln!(
		o,
		"  {:<w$} {:>11} {:>11} {:>11} {:>13}",
		"",
		"Mean",
		format!("{pct} LCL"),
		format!("{pct} UCL"),
		"Std Error"
	)
	.unwrap();
	for (level, m) in a.levels.iter().zip(&a.means) {
		writeln!(
			o,
			"  {level:<w$} {:>11.4} {:>11.4} {:>11.4} {:>13.4}",
			m.mean, m.lower, m.upper, m.se
		)
		.unwrap();
	}
	writeln!(o).unwrap();
	pair_table(o, &a.levels, &a.pairs, pct);
}

fn robust_table(o: &mut String, terms: &[RobustTerm], pct: &str) {
	writeln!(o, "\n  If the spread is uneven, use these limits instead (HC3 standard errors)")
		.unwrap();
	let w = terms.iter().map(|t| t.name.chars().count()).max().unwrap_or(0).max(8) + 2;
	writeln!(
		o,
		"  {:<w$} {:>12} {:>11} {:>11} {:>11} {:>13}",
		"Variable",
		"Coefficient",
		format!("{pct} LCL"),
		format!("{pct} UCL"),
		"Std Error",
		"P-Value"
	)
	.unwrap();
	for t in terms {
		writeln!(
			o,
			"  {:<w$} {:>12} {:>11} {:>11} {:>11} {:>13}",
			t.name,
			num(t.coef),
			num(t.lower),
			num(t.upper),
			num(t.se),
			p(t.p)
		)
		.unwrap();
	}
}
