//! Regression and survival results as text.

use super::*;
use epi_stats::correlation::Method;

/// LOGISTIC output: the odds-ratio table, convergence, and the score and
/// likelihood-ratio tests, as in Epi Info's "Unconditional Logistic Regression".
pub fn logistic(r: &LogisticResult, confidence: f64) -> String {
	let title = match &r.matched {
		Some(m) => format!(
			"Conditional Logistic Regression: {} (matched sets: {m})",
			r.outcome
		),
		None => format!("Unconditional Logistic Regression: {}", r.outcome),
	};
	let mut notes = Vec::new();
	if r.matched.is_some() {
		notes.push("(records in matched sets with both cases and controls)".to_string());
	}
	ratio_fit(&title, "Odds Ratio", &r.fit, confidence, &notes, r.missing, r.note.as_deref())
}

/// COXPH output, as Epi Info's: hazard ratios, convergence, and the score
/// and likelihood-ratio tests.
pub fn coxph(r: &CoxResult, confidence: f64) -> String {
	let mut title = format!("Cox Proportional Hazards: {} * {}", r.time, r.status);
	if !r.strata.is_empty() {
		title.push_str(&format!(" (stratified by {})", r.strata.join(", ")));
	}
	let notes = vec![format!("Failures: {}", r.failures), "(ties: Breslow)".to_string()];
	ratio_fit(&title, "Hazard Ratio", &r.fit, confidence, &notes, r.missing, None)
}

/// The table shared by LOGISTIC and COXPH: ratio with limits, coefficient,
/// S.E., Z and p per term; convergence; score and likelihood-ratio tests.
pub(super) fn ratio_fit(
	title: &str,
	ratio: &str,
	f: &epi_stats::logistic::LogisticFit,
	confidence: f64,
	notes: &[String],
	missing: u64,
	note: Option<&str>,
) -> String {
	let mut o = String::new();
	let pct = format!("{:.0}%", confidence * 100.0);
	writeln!(o, "\n  {title}").unwrap();
	// each column as wide as its widest value, so a huge odds ratio never
	// runs into its confidence limits
	let or = |v: f64| if v.is_nan() { "*".to_string() } else { num(v) };
	let head: Vec<String> = [
		"Term",
		ratio,
		&format!("{pct} C.I."),
		"",
		"Coefficient",
		"S. E.",
		"Z-Statistic",
		"P-Value",
	]
	.iter()
	.map(|s| s.to_string())
	.collect();
	let rows: Vec<Vec<String>> =
		f.terms.iter()
			.map(|t| {
				vec![
					t.name.clone(),
					or(t.odds_ratio),
					or(t.lower),
					or(t.upper),
					num(t.coef),
					num(t.se),
					num(t.z),
					p(t.p),
				]
			})
			.collect();
	let min = [10, 13, 11, 11, 13, 10, 13, 14];
	let w: Vec<usize> = (0..head.len())
		.map(|c| {
			let widest = rows.iter().map(|r| r[c].chars().count()).max().unwrap_or(0);
			min[c].max(widest.max(head[c].chars().count()) + 2)
		})
		.collect();
	o.push('\n');
	for r in std::iter::once(&head).chain(&rows) {
		o.push_str("  ");
		for (c, cell) in r.iter().enumerate() {
			if c == 0 {
				o.push_str(&format!("{cell:<0$}", w[0]));
			} else {
				o.push_str(&format!(" {cell:>0$}", w[c] - 1));
			}
		}
		o.push('\n');
	}
	if let Some(n) = note {
		writeln!(o, "  {n}").unwrap();
	}
	writeln!(
		o,
		"\n  {:<26}{}",
		"Convergence:",
		if f.converged {
			"Converged"
		} else {
			"Not converged (estimates are unreliable: check for a term that predicts the outcome perfectly)"
		}
	)
	.unwrap();
	writeln!(o, "  {:<26}{}", "Iterations:", f.iterations).unwrap();
	writeln!(o, "  {:<26}{}", "Final -2*Log-Likelihood:", num(-2.0 * f.log_likelihood))
		.unwrap();
	writeln!(o, "  {:<26}{}", "Cases included:", f.n).unwrap();
	for n in notes {
		writeln!(o, "  {n}").unwrap();
	}
	if missing > 0 {
		writeln!(o, "  ({missing} records with a missing value left out)").unwrap();
	}
	writeln!(o, "\n  {:<20} {:>11} {:>5} {:>13}", "Test", "Statistic", "D.F.", "P-Value")
		.unwrap();
	for (name, (s, df, pv)) in [("Score", f.score), ("Likelihood Ratio", f.likelihood_ratio)] {
		writeln!(o, "  {:<20} {:>11} {:>5} {:>13}", name, num(s), df, p(pv)).unwrap();
	}
	o.push('\n');
	o
}

pub(super) fn regress_partial_f(o: &mut String, r: &RegressResult) {
	if r.partial_f.is_empty() {
		return;
	}
	writeln!(o, "\n  Partial F-tests for categorical predictors (R: anova(reduced, full))")
		.unwrap();
	writeln!(
		o,
		"  {:<20} {:>7} {:>17} {:>13} {:>13}",
		"Predictor", "df", "Sum of Squares", "F-statistic", "P-Value"
	)
	.unwrap();
	for (name, test) in &r.partial_f {
		writeln!(
			o,
			"  {:<20} {:>7.0} {:>17.4} {:>13} {:>13}",
			name,
			test.df,
			test.ss,
			num(test.f),
			p(test.p)
		)
		.unwrap();
	}
}

/// REGRESS output, as Epi Info's "Linear Regression": coefficients, r²,
/// nested-model F-tests, the ANOVA table, and correlations for one predictor.
pub fn regress(r: &RegressResult, confidence: f64) -> String {
	let mut o = String::new();
	let f = &r.fit;
	let w = f.terms.iter().map(|t| t.name.chars().count()).max().unwrap_or(4).max(8) + 2;
	let pct = format!("{:.0}%", confidence * 100.0);
	writeln!(o, "\n  Linear Regression: {}", r.outcome).unwrap();
	writeln!(
		o,
		"\n  {:<w$} {:>12} {:>11} {:>11} {:>11} {:>11} {:>13}",
		"Variable",
		"Coefficient",
		format!("{pct} LCL"),
		format!("{pct} UCL"),
		"Std Error",
		"F-test",
		"P-Value"
	)
	.unwrap();
	for t in &f.terms {
		writeln!(
			o,
			"  {:<w$} {:>12} {:>11} {:>11} {:>11} {:>11} {:>13}",
			t.name,
			num(t.coef),
			num(t.lower),
			num(t.upper),
			num(t.se),
			num(t.f),
			p(t.p)
		)
		.unwrap();
	}
	if let Some(n) = &r.note {
		writeln!(o, "  {n}").unwrap();
	}
	// both sums of squares over their df, as summary(lm())$adj.r.squared
	let adjusted = 1.0 - f.residual_ms / (f.total_ss / f.total_df);
	writeln!(o, "\n  R-squared = {:.4}   Adjusted = {adjusted:.4}", f.r_squared).unwrap();
	writeln!(
		o,
		"\n  {:<12} {:>5} {:>17} {:>15} {:>13} {:>13}",
		"Source", "df", "Sum of Squares", "Mean Square", "F-statistic", "P-Value"
	)
	.unwrap();
	writeln!(
		o,
		"  {:<12} {:>5} {:>17.4} {:>15.4} {:>13} {:>13}",
		"Regression",
		f.regression_df,
		f.regression_ss,
		f.regression_ms,
		num(f.f),
		p(f.f_p)
	)
	.unwrap();
	writeln!(
		o,
		"  {:<12} {:>5} {:>17.4} {:>15.4}",
		"Residuals", f.residual_df, f.residual_ss, f.residual_ms
	)
	.unwrap();
	writeln!(o, "  {:<12} {:>5} {:>17.4}", "Total", f.total_df, f.total_ss).unwrap();
	regress_partial_f(&mut o, r);
	correlations(&mut o, r, confidence);
	writeln!(o, "\n  Cases included: {}", f.n).unwrap();
	if r.missing > 0 {
		writeln!(o, "  ({} records with a missing value left out)", r.missing).unwrap();
	}
	o.push('\n');
	o
}

/// How the outcome and a single predictor go together.
fn correlations(o: &mut String, r: &RegressResult, confidence: f64) {
	let f = &r.fit;
	let pct = format!("{:.0}%", confidence * 100.0);
	if let (Some(pe), Some(sp)) = (f.pearson, f.spearman) {
		writeln!(
			o,
			"\n  {:<30} {:>11} {:>11} {:>13}",
			"Correlation", "Coefficient", "t", "P-Value"
		)
		.unwrap();
		for (name, c) in [("Pearson", pe), ("Spearman (ranks)", sp)] {
			writeln!(
				o,
				"  {:<30} {:>11} {:>11} {:>13}",
				name,
				num(c.r),
				num(c.t),
				p(c.p)
			)
			.unwrap();
		}
		// without ties p does not come from the t beside it
		o.push_str(match sp.method {
			Method::Exact => "  (Spearman's p is exact, not from t. R: cor.test)\n",
			Method::Series => {
				"  (Spearman's p is nearly exact, not from t. R: cor.test)\n"
			}
			Method::T => "",
		});
	}
	let limits = f.pearson.and_then(|c| {
		// total df is one less than the (weighted) number of records
		epi_stats::checks::pearson_interval(c.r, f.total_df + 1.0, confidence)
	});
	if let Some((lower, upper)) = limits {
		writeln!(o, "\n  Pearson {pct} CI: {lower:.4} - {upper:.4}").unwrap();
	}
	if let Some(b) = r.spearman_bootstrap {
		writeln!(
			o,
			"\n  Spearman bootstrap {pct} percentile CI: {:.4} - {:.4}",
			b.lower, b.upper
		)
		.unwrap();
		writeln!(o, "  {} resamples, seed {}", b.resamples, b.seed).unwrap();
	} else if f.spearman.is_some() && f.n > crate::regress::SPEARMAN_MAX_RECORDS {
		writeln!(o, "\n  Spearman bootstrap CI left out: more than 20,000 records")
			.unwrap();
	}
}

pub(crate) fn singleton_note(group: &str) -> String {
	format!("\n  Note: Each group has only one record. Is {group} an ID?\n  \
		 Choose the variable that names the groups, such as which treatment people had.\n")
}

/// Zero weights remove rows in Kaplan-Meier but only remove their weight in Cox.
pub fn event_weight_note(status: &str, weight: Option<&str>, cox: bool) -> Option<String> {
	if !weight?.eq_ignore_ascii_case(status) {
		return None;
	}
	let zero = if cox {
		"Records with 0 have no weight in the fit."
	} else {
		"Records with 0 are left out."
	};
	Some(format!("\n  Note: {status} is both the event and the weight. {zero}\n  \
		 If 0 means censored and 1 means the event, no censored records count.\n  \
		 Take the weight away unless you mean it.\n"))
}

/// KMSURVIVAL output: a survival table per group, median survival, then the
/// log-rank and Wilcoxon tests.
pub fn kmsurvival(r: &KmResult, confidence: f64) -> String {
	let mut o = String::new();
	let pct = format!("{:.0}%", confidence * 100.0);
	if let Some(group) = &r.group {
		if r.groups.len() >= 3 && r.groups.iter().all(|(_, curve)| curve.n == 1.0) {
			o.push_str(&singleton_note(group));
		}
	}
	let by = r.group.as_deref().map(|g| format!(" by {g}")).unwrap_or_default();
	writeln!(o, "\n  Kaplan-Meier Survival: {}{by}", r.time).unwrap();
	let f = |v: f64| if v.is_nan() { "-".to_string() } else { format!("{v:.4}") };
	for (label, c) in &r.groups {
		if let Some(g) = &r.group {
			writeln!(o, "\n  {g} = {label}").unwrap();
		}
		writeln!(
			o,
			"\n  {:>10}{:>9}{:>10}{:>10}{:>10}{:>10}{:>10}",
			"Time",
			"At risk",
			"Failures",
			"Censored",
			"Survival",
			format!("{pct} LCL"),
			format!("{pct} UCL")
		)
		.unwrap();
		for k in &c.rows {
			writeln!(
				o,
				"  {:>10}{:>9}{:>10}{:>10}{:>10}{:>10}{:>10}",
				k.time,
				k.at_risk,
				k.failures,
				k.censored,
				f(k.survival),
				f(k.lower),
				f(k.upper)
			)
			.unwrap();
		}
		let med = c.median.map_or("not reached".to_string(), |m| m.to_string());
		writeln!(o, "  {} records, {} failures; median survival {med}", c.n, c.failures)
			.unwrap();
	}
	if r.missing > 0 {
		writeln!(o, "  ({} records with a missing value left out)", r.missing).unwrap();
	}
	if let Some((lr, wil)) = r.tests {
		writeln!(o, "\n  {:<20}{:>12}{:>6}{:>14}", "Test", "Statistic", "D.F.", "P-Value")
			.unwrap();
		for (name, t) in [("Log-Rank", lr), ("Wilcoxon", wil)] {
			writeln!(
				o,
				"  {:<20}{:>12}{:>6}{:>14}",
				name,
				num(t.statistic),
				t.df,
				p(t.p)
			)
			.unwrap();
		}
	}
	o.push('\n');
	o
}
