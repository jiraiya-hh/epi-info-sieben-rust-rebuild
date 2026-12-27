//! Means, their tests and paired comparisons as text.

use super::*;

/// MEANS tests: t-tests (two groups), ANOVA, Bartlett and Kruskal-Wallis.
pub(super) fn means_tests(o: &mut String, m: &MeansResult, t: &epi_stats::means::GroupTests) {
	if let Some((pooled, welch)) = t.t_tests {
		let name = |i: usize| m.groups.get(i).map_or("", |(l, _)| l.as_str());
		writeln!(o, "\n  T-test (difference in means: {} minus {})", name(0), name(1))
			.unwrap();
		writeln!(
			o,
			"  {:<15} {:>9} {:>11} {:>11} {:>9} {:>8} {:>13}",
			"Method", "Mean", "LCL 95%", "UCL 95%", "t", "df", "p"
		)
		.unwrap();
		for (name, x) in [("Pooled", pooled), ("Satterthwaite", welch)] {
			writeln!(
				o,
				"  {:<15} {:>9.4} {:>11.4} {:>11.4} {:>9.4} {:>8.2} {:>13}",
				name,
				x.diff,
				x.lower,
				x.upper,
				x.t,
				x.df,
				p(x.p)
			)
			.unwrap();
		}
		// the pooled standard deviation is the root of the ANOVA's within MS
		if t.anova.ms_within > 0.0 {
			let d = pooled.diff / t.anova.ms_within.sqrt();
			writeln!(o, "  Cohen's d = {}", num(d)).unwrap();
		}
	}
	let a = t.anova;
	writeln!(o, "\n  ANOVA, a parametric test for inequality of population means").unwrap();
	writeln!(
		o,
		"  {:<10} {:>13} {:>5} {:>13} {:>11} {:>13}",
		"Variation", "SS", "df", "MS", "F", "p"
	)
	.unwrap();
	writeln!(
		o,
		"  {:<10} {:>13.4} {:>5} {:>13.4} {:>11.4} {:>13}",
		"Between",
		a.ss_between,
		a.df_between,
		a.ms_between,
		a.f,
		p(a.p)
	)
	.unwrap();
	writeln!(
		o,
		"  {:<10} {:>13.4} {:>5} {:>13.4}",
		"Within", a.ss_within, a.df_within, a.ms_within
	)
	.unwrap();
	writeln!(
		o,
		"  {:<10} {:>13.4} {:>5}",
		"Total",
		a.ss_between + a.ss_within,
		a.df_between + a.df_within
	)
	.unwrap();
	writeln!(o, "\n  Eta-squared (η²) = {:.4}", a.eta_squared).unwrap();
	writeln!(o, "\n  Bartlett's test for inequality of population variances").unwrap();
	writeln!(
		o,
		"  chi-square = {}, df = {}, p = {}",
		num(t.bartlett.statistic),
		t.bartlett.df,
		p(t.bartlett.p)
	)
	.unwrap();
	let kw = if m.groups.len() == 2 {
		"Mann-Whitney/Wilcoxon two-sample test (Kruskal-Wallis for two groups)"
	} else {
		"Kruskal-Wallis test (compares the ranks of the groups, not their means)"
	};
	writeln!(o, "\n  {kw}").unwrap();
	writeln!(
		o,
		"  H = {}, df = {}, p = {}\n",
		num(t.kruskal_wallis.statistic),
		t.kruskal_wallis.df,
		p(t.kruskal_wallis.p)
	)
	.unwrap();
}

/// Shapiro–Wilk W and p for each MEANS group, as R's `shapiro.test`.
/// The 95% confidence interval of a group's mean (t, n − 1 df), as R's
/// t.test(x)$conf.int; none for fewer than two values.
pub(super) fn mean_ci(d: &epi_stats::means::Descriptives) -> Option<(f64, f64)> {
	if d.obs < 2.0 || !d.std_err.is_finite() {
		return None;
	}
	let t = epi_stats::dist::t_quantile_upper(0.025, d.obs - 1.0);
	Some((d.mean - t * d.std_err, d.mean + t * d.std_err))
}

/// The 95% limits of a mean as text, "—" when there are none.
pub(super) fn mean_limits(d: &epi_stats::means::Descriptives) -> (String, String) {
	mean_ci(d).map_or(("—".into(), "—".into()), |(a, b)| (num(a), num(b)))
}

/// Each group on one line: how many, the mean, its spread and its limits.
fn means_summary(o: &mut String, m: &MeansResult, head: &str, w: usize) {
	writeln!(
		o,
		"\n  {head:<w$} {:>7} {:>12} {:>12} {:>12} {:>12}",
		"Obs", "Mean", "Std Dev", "LCL 95%", "UCL 95%"
	)
	.unwrap();
	for (label, d) in &m.groups {
		let (lower, upper) = mean_limits(d);
		writeln!(
			o,
			"  {label:<w$} {:>7} {:>12} {:>12} {lower:>12} {upper:>12}",
			d.obs,
			num(d.mean),
			num(d.std_dev)
		)
		.unwrap();
	}
	writeln!(o, "  (limits of the mean; R: t.test(x)$conf.int)").unwrap();
}

/// Each group's total and variance.
fn means_totals(o: &mut String, m: &MeansResult, head: &str, w: usize) {
	writeln!(o, "\n  {head:<w$} {:>12} {:>12}", "Total", "Variance").unwrap();
	for (label, d) in &m.groups {
		writeln!(o, "  {label:<w$} {:>12} {:>12}", num(d.total), num(d.variance)).unwrap();
	}
}

pub(super) fn means_shapiro(o: &mut String, m: &MeansResult, w: usize) {
	writeln!(o, "\n  Shapiro–Wilk normality test (R: shapiro.test)").unwrap();
	writeln!(o, "  {:<w$} {:>11} {:>13}", m.by.as_deref().unwrap_or(""), "W", "p").unwrap();
	for (label, d) in &m.groups {
		match d.shapiro {
			Some(s) => {
				writeln!(o, "  {:<w$} {:>11.4} {:>13}", label, s.w, p(s.p)).unwrap()
			}
			None => writeln!(o, "  {:<w$} {:>11} {:>13}", label, "—", "—").unwrap(),
		}
	}
	if m.groups.iter().any(|(_, d)| d.shapiro.is_none()) {
		writeln!(o, "  (W needs 3–5000 values with some variation)").unwrap();
	}
}

pub(super) fn means_tukey_rows(
	rows: &mut Vec<Vec<String>>,
	headers: &mut Vec<usize>,
	m: &MeansResult,
) {
	// two groups: the t-test above already compares them
	let Some(comparisons) =
		m.tests.as_ref()
			.and_then(|t| t.tukey_hsd.as_deref())
			.filter(|_| m.groups.len() > 2)
	else {
		return;
	};
	headers.push(rows.len());
	rows.push(vec![
		"Comparison".into(),
		"Difference".into(),
		"95% LCL".into(),
		"95% UCL".into(),
		"Adjusted p".into(),
	]);
	for c in comparisons {
		rows.push(vec![
			format!("{} - {}", m.groups[c.second].0, m.groups[c.first].0),
			format!("{:.4}", c.diff),
			format!("{:.4}", c.lower),
			format!("{:.4}", c.upper),
			p(c.p),
		]);
	}
}

pub(super) fn means_tukey(
	o: &mut String,
	m: &MeansResult,
	comparisons: &[epi_stats::means::TukeyHsd],
) {
	writeln!(o, "\n  Tukey HSD pairwise comparisons (R: TukeyHSD(aov()))").unwrap();
	writeln!(
		o,
		"  {:<20} {:>11} {:>11} {:>11} {:>13}",
		"Comparison", "Difference", "95% LCL", "95% UCL", "Adjusted p"
	)
	.unwrap();
	for c in comparisons {
		let pair = format!("{} - {}", m.groups[c.second].0, m.groups[c.first].0);
		writeln!(
			o,
			"  {:<20} {:>11.4} {:>11.4} {:>11.4} {:>13}",
			pair,
			c.diff,
			c.lower,
			c.upper,
			p(c.p)
		)
		.unwrap();
	}
}

/// Paired TTEST output: mean difference interval, t-test and standardized effect.
pub fn paired_ttest(paired: &PairedMeans) -> String {
	let r = paired.result;
	let mut o = String::new();
	writeln!(o, "\n  Paired T-test: {} minus {}", paired.first, paired.second).unwrap();
	writeln!(o, "  Complete pairs: {}", r.n).unwrap();
	writeln!(
		o,
		"\n  {:<18} {:>11} {:>11} {:>11} {:>9} {:>6} {:>13}",
		"Mean difference", "Std Dev", "LCL 95%", "UCL 95%", "t", "df", "p"
	)
	.unwrap();
	writeln!(
		o,
		"  {:<18.4} {:>11.4} {:>11.4} {:>11.4} {:>9.4} {:>6.0} {:>13}",
		r.mean,
		r.std_dev,
		r.lower,
		r.upper,
		r.t,
		r.df,
		p(r.p)
	)
	.unwrap();
	writeln!(o, "\n  Cohen's dz = {}", num(r.cohens_d)).unwrap();
	if paired.missing > 0 {
		writeln!(o, "  ({} records with a missing value left out)", paired.missing)
			.unwrap();
	}
	o.push('\n');
	o
}

/// MEANS as text: the summary, the quartiles and the tests between groups.
pub fn means(m: &MeansResult) -> String {
	let mut o = String::new();
	let w =
		m.groups.iter()
			.map(|(l, _)| l.chars().count())
			.max()
			.unwrap_or(0)
			.max(m.by.as_deref().unwrap_or("").len())
			.max(4) + 2;
	let head = m.by.clone().unwrap_or_default();
	writeln!(
		o,
		"\n  {} {}",
		m.variable,
		m.by.as_deref().map(|b| format!("by {b}")).unwrap_or_default()
	)
	.unwrap();
	means_summary(&mut o, m, &head, w);
	writeln!(
		o,
		"\n  {:<w$} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9}",
		head, "Minimum", "25%", "Median", "75%", "Maximum", "Mode"
	)
	.unwrap();
	for (l, d) in &m.groups {
		let tie = if d.mode_tied { " (multiple)" } else { "" };
		writeln!(
			o,
			"  {:<w$} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9}{tie}",
			l,
			short(d.min),
			short(d.p25),
			short(d.median),
			short(d.p75),
			short(d.max),
			short(d.mode)
		)
		.unwrap();
	}
	means_totals(&mut o, m, &head, w);
	means_shapiro(&mut o, m, w);
	if m.missing > 0 {
		writeln!(o, "  ({} records with a missing value left out)", m.missing).unwrap();
	}
	let Some(t) = &m.tests else {
		let d = &m.groups[0].1;
		writeln!(
			o,
			"\n  T statistic (mean = 0) = {}, df = {}, p = {}\n",
			num(d.t_zero),
			d.obs - 1.0,
			p(d.t_zero_p)
		)
		.unwrap();
		return o;
	};
	means_tests(&mut o, m, t);
	if let Some(comparisons) = t.tukey_hsd.as_ref().filter(|_| m.groups.len() > 2) {
		means_tukey(&mut o, m, comparisons);
	}
	o
}
