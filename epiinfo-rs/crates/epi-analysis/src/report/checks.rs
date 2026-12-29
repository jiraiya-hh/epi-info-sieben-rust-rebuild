//! CHECKS=ON as text: what a method assumes, and what to use instead.

use super::*;
use crate::checks::{Adjusted, GroupChecks, PairChecks, RegressChecks, SlopeCheck, TermCheck};
use crate::logistic_checks::LogisticChecks;
use epi_stats::checks::{ChiTest, FTest, Gvif, Pair, RobustTerm};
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
	if c.plots.len() == 6 {
		writeln!(o, "{PLOTS}").unwrap();
	} else {
		writeln!(o, "\n  Plots available: {}", c.plots.len()).unwrap();
	}
	if !c.unit_leverage.is_empty() {
		let rows: Vec<_> = c.unit_leverage.iter().map(usize::to_string).collect();
		writeln!(
			o,
			"  Records with leverage 1 ({}) are left out of plots 2 to 6\n  \
			because they determine their own fitted values.",
			rows.join(", ")
		)
		.unwrap();
	}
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

/// LOGISTIC … CHECKS=ON.
pub fn logistic_checks(c: &LogisticChecks) -> String {
	let s = &c.stats;
	let mut o = String::from("\n  Checks for logistic regression\n");
	let other = s.fitted.len() - s.events;
	writeln!(
		o,
		"\n  {} events, {other} non-events, {} coefficients without the constant.",
		s.events, s.coefficients
	)
	.unwrap();
	writeln!(
		o,
		"  Events per coefficient (using the smaller count) = {}",
		num(s.per_coefficient)
	)
	.unwrap();
	if s.per_coefficient < 10. {
		writeln!(o, "  Below 10, estimates can be unstable. Consider fewer terms.")
			.unwrap();
	}
	writeln!(o, "  Ten per coefficient is a guide, not a rule.").unwrap();
	if let Some(j) = s.separator {
		writeln!(o, "\n  Separation: {} splits the outcomes perfectly.", c.columns[j])
			.unwrap();
	} else if s.separated {
		writeln!(o, "\n  Separation: the model splits the outcomes perfectly.").unwrap();
	} else {
		writeln!(o, "\n  No perfect split found.").unwrap();
	}
	if s.extreme {
		writeln!(o, "  Some fitted probabilities are numerically 0 or 1.").unwrap();
	}
	if !s.converged {
		writeln!(o, "  The fit used for these checks did not converge.").unwrap();
	}
	if s.separated || s.extreme || !s.converged {
		writeln!(o, "  Odds ratios may be unreliable. Check the coding and sparse groups.")
			.unwrap();
	}
	logit_terms(&mut o, c);
	if c.cooks.is_empty() {
		none(&mut o, "Cook's distance");
	} else {
		influential(&mut o, &c.cooks);
	}
	let list: Vec<_> = c.leverage.iter().map(|(i, h)| format!("{i} ({h:.4})")).collect();
	writeln!(o, "  Highest leverage (unusual predictors): {}", list.join(", ")).unwrap();
	writeln!(o, "  Check records that stand far above the rest before changing anything.")
		.unwrap();
	logit_fit(&mut o, s);
	o
}

fn logit_terms(o: &mut String, c: &LogisticChecks) {
	let s = &c.stats;
	curvature(o, "log odds", &c.columns, &s.curvature);
	vifs(o, &c.terms, s.inflation.as_deref(), c.intercept);
}

fn curvature(o: &mut String, scale: &str, columns: &[String], tests: &[(usize, Option<ChiTest>)]) {
	if tests.is_empty() {
		return;
	}
	writeln!(o, "\n  Straight line on the {scale}, test of adding a square").unwrap();
	for &(j, t) in tests {
		chi_line(o, &columns[j], t);
	}
	writeln!(o, "  A small p suggests a bend. Try groups with RECODE or add a square.")
		.unwrap();
}

fn chi_line(o: &mut String, name: &str, t: Option<ChiTest>) {
	let Some(t) = t else { return none(o, name) };
	line(o, name, &format!("chi-square({}) = {}", df(t.df), num(t.chi2)), t.p);
}

fn vifs(o: &mut String, terms: &[String], vif: Option<&[Gvif]>, intercept: bool) {
	if terms.len() < 2 {
		return;
	}
	let Some(vif) = vif else { return none(o, "VIF") };
	let groups = vif.iter().any(|g| g.df > 1);
	writeln!(o, "\n  Do predictors say the same thing?").unwrap();
	for g in vif {
		let name = &terms[g.term];
		if groups {
			let adjusted = g.gvif.powf(0.5 / g.df as f64);
			writeln!(
				o,
				"  {name}   GVIF = {:.4}   df = {}   \
				GVIF^(1/(2 df)) = {adjusted:.4}",
				g.gvif, g.df
			)
			.unwrap();
		} else {
			writeln!(o, "  {name}   VIF = {:.4}", g.gvif).unwrap();
		}
	}
	if !intercept {
		writeln!(o, "  Without a constant these values can mislead.").unwrap();
	}
	writeln!(o, "  Large values mean less precise estimates. Check for overlapping terms.")
		.unwrap();
}

fn logit_fit(o: &mut String, s: &epi_stats::logistic_checks::Checks) {
	writeln!(o, "\n  Do fitted probabilities agree with what happened?").unwrap();
	if let Some(t) = s.calibration {
		let stat = format!("chi-square({}) = {}", df(t.df), num(t.chi2));
		line(o, &format!("Hosmer–Lemeshow ({} groups)", df(t.df + 2.)), &stat, t.p);
		writeln!(
			o,
			"  A small p suggests a poor fit. The test is weak in small samples\n  \
			and can be too strict in very large ones."
		)
		.unwrap();
	} else {
		writeln!(
			o,
			"  Hosmer–Lemeshow unavailable with so few distinct probability groups."
		)
		.unwrap();
	}
	writeln!(o, "  If mean residuals show a pattern away from zero, review the model.")
		.unwrap();
	writeln!(o, "  Area under the ROC curve = {}", num(s.auc)).unwrap();
	writeln!(o, "  Near 0.5 the model barely tells the outcomes apart. Review the predictors.")
		.unwrap();
	writeln!(
		o,
		"  (R: glm, car::residualPlots, car::vif, cooks.distance, hatvalues, pROC::auc)"
	)
	.unwrap();
}

/// COXPH … CHECKS=ON. A factor has one score test but several DFBETAS.
pub(crate) fn cox_checks(
	s: &epi_stats::survival::cox_checks::Checks,
	terms: &[String],
	d: &crate::model::Design<'_>,
) -> String {
	let mut o = String::from("\n  Checks for Cox regression\n");
	writeln!(
		o,
		"\n  {} events, {} coefficients. Events per coefficient = {}",
		s.events,
		d.names.len(),
		num(s.per_coefficient)
	)
	.unwrap();
	if s.per_coefficient < 10. {
		writeln!(o, "  Below 10, estimates can be unstable. Consider fewer terms.")
			.unwrap();
	}
	writeln!(o, "  Ten per coefficient is a guide, not a rule.").unwrap();
	writeln!(o, "\n  Proportional hazards (R: survival::cox.zph, KM time, Breslow ties)")
		.unwrap();
	for (i, &test) in s.proportional.iter().enumerate() {
		let name = terms.get(i).map_or("GLOBAL", String::as_str);
		chi_line(&mut o, name, test);
	}
	writeln!(
		o,
		"  A small p suggests that the effect changes over time. If the variable\n  \
		is not the exposure, try STRATAVAR. To model a change over time, add\n  \
		a term such as Age :LN(Days): when Days is the time variable."
	)
	.unwrap();
	curvature(&mut o, "log hazard", &d.names, &s.curvature);
	vifs(&mut o, terms, s.vif.as_deref(), false);
	writeln!(o, "\n  Records that move a coefficient most (DFBETAS)").unwrap();
	for &(i, j, change) in &s.influence {
		writeln!(o, "  Record {}   {}   {change:.4}", d.rows[i] + 1, d.names[j]).unwrap();
	}
	writeln!(
		o,
		"  A large change in either direction calls for checking the record and\n  \
		comparing the fit with and without it."
	)
	.unwrap();
	let limit = epi_stats::survival::cox_checks::MAX_PLOTS;
	if !s.plots.is_empty() {
		writeln!(
			o,
			"\n  A level red line suggests a steady effect. Check any trend over time."
		)
		.unwrap();
	}
	if terms.len() > limit {
		writeln!(o, "  Plots are limited to the first {limit} terms.").unwrap();
	}
	for (i, name) in terms.iter().take(limit).enumerate() {
		if !s.plots.iter().any(|(j, _)| *j == i) {
			writeln!(o, "  Could not fit the smooth line for {name}. Plot omitted.")
				.unwrap();
		}
	}
	o
}
