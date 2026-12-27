//! Cross-tables, 2 x 2 results and strata as text.

use super::*;

pub fn cells(
	row_var: &str,
	col_var: &str,
	rows: &[String],
	cols: &[String],
	counts: &[Vec<u64>],
) -> String {
	cells_with(row_var, col_var, rows, cols, counts, false)
}

/// [`cells`], then the row percents and the column percents, if asked.
pub fn cells_with(
	row_var: &str,
	col_var: &str,
	rows: &[String],
	cols: &[String],
	counts: &[Vec<u64>],
	percents: bool,
) -> String {
	let mut o = String::new();
	let w0 =
		rows.iter().map(|r| r.chars().count()).max().unwrap_or(0).max(row_var.len()).max(5)
			+ 2;
	let wc = cols.iter().map(|c| c.chars().count()).max().unwrap_or(0).max(6) + 2;
	writeln!(o).unwrap();
	writeln!(o, "  {:<w0$}{}", "", col_var).unwrap();
	write!(o, "  {:<w0$}", row_var).unwrap();
	for c in cols {
		write!(o, "{c:>wc$}").unwrap();
	}
	writeln!(o, "{:>wc$}", "Total").unwrap();
	let mut col_tot = vec![0u64; cols.len()];
	for (r, row) in rows.iter().zip(counts) {
		write!(o, "  {:<w0$}", r).unwrap();
		for (j, x) in row.iter().enumerate() {
			write!(o, "{x:>wc$}").unwrap();
			col_tot[j] += x;
		}
		writeln!(o, "{:>wc$}", row.iter().sum::<u64>()).unwrap();
	}
	write!(o, "  {:<w0$}", "Total").unwrap();
	for x in &col_tot {
		write!(o, "{x:>wc$}").unwrap();
	}
	let all: u64 = col_tot.iter().sum();
	writeln!(o, "{all:>wc$}").unwrap();
	writeln!(o).unwrap();
	if percents {
		let row_tot: Vec<u64> = counts.iter().map(|r| r.iter().sum()).collect();
		let mut block = |title: String, whole: &dyn Fn(usize, usize) -> u64| {
			writeln!(o, "  {title}").unwrap();
			for (i, (r, row)) in rows.iter().zip(counts).enumerate() {
				write!(o, "  {r:<w0$}").unwrap();
				for (j, x) in row.iter().chain([&row_tot[i]]).enumerate() {
					write!(o, "{:>wc$}", percent_of(*x, whole(i, j))).unwrap();
				}
				writeln!(o).unwrap();
			}
			writeln!(o).unwrap();
		};
		block(format!("Row % (each {row_var} row adds up to 100)"), &|i, _| row_tot[i]);
		// past the last column stands the total of all
		block(format!("Col % (each {col_var} column adds up to 100)"), &|_, j| {
			col_tot.get(j).copied().unwrap_or(all)
		});
	}
	o
}

/// `part` as a percent of `whole`, "-" when there is nothing to divide by.
fn percent_of(part: u64, whole: u64) -> String {
	if whole == 0 {
		return "-".into();
	}
	format!("{:.2}", 100.0 * part as f64 / whole as f64)
}

pub fn two_by_two(r: &epi_stats::TwoByTwoResults) -> String {
	two_by_two_with(r, StatisticsLevel::Complete)
}

/// 2 x 2 estimates (risk and odds ratios ...) for this statistics level.
pub(super) fn two_by_two_estimates(
	o: &mut String,
	r: &epi_stats::TwoByTwoResults,
	level: StatisticsLevel,
) {
	match level {
		StatisticsLevel::Minimal => {
			row(o, "Odds ratio (cross product)", &r.odds_ratio, "T");
			row(o, "Risk ratio (RR)", &r.risk_ratio, "T");
		}
		StatisticsLevel::Intermediate => {
			row(o, "Odds ratio (cross product)", &r.odds_ratio, "T");
			row(o, "Risk ratio (RR)", &r.risk_ratio, "T");
			row(o, "Risk difference (RD%)", &r.risk_difference, "T");
		}
		StatisticsLevel::Complete => {
			row(o, "Odds ratio (cross product)", &r.odds_ratio, "T");
			if let Some(e) = r.exact {
				row(
					o,
					"Odds ratio (MLE)",
					&Estimate {
						value: Some(e.cmle),
						lower: Some(e.midp_lower),
						upper: Some(e.midp_upper),
					},
					"M",
				);
				row(
					o,
					"",
					&Estimate {
						value: None,
						lower: Some(e.fisher_lower),
						upper: Some(e.fisher_upper),
					},
					"F",
				);
			}
			row(o, "Risk ratio (RR)", &r.risk_ratio, "T");
			row(o, "Risk difference (RD%)", &r.risk_difference, "T");
			writeln!(o, "  (T = Taylor series; M = mid-p; F = Fisher exact)").unwrap();
			if r.odds_ratio.value.is_none_or(|v| !v.is_finite() || v == 0.0) {
				writeln!(
					o,
					"  (A cell is 0: the cross product divides by 0, so it is Undefined;\n   the MLE odds ratio is 0 or Infinity, and its exact limits still hold.)"
				)
				.unwrap();
			}
		}
		StatisticsLevel::None => {}
	}
}

/// 2 x 2 tests (chi-squares, Fisher ...) for this statistics level.
pub(super) fn two_by_two_tests(
	o: &mut String,
	r: &epi_stats::TwoByTwoResults,
	level: StatisticsLevel,
) {
	match level {
		StatisticsLevel::Minimal => {
			writeln!(
				o,
				"  {:<32}{:>10}  {:>12}  {:>12}",
				"Chi-square, Mantel-Haenszel",
				num(r.chi_mantel_haenszel.value),
				"",
				p(r.chi_mantel_haenszel.p)
			)
			.unwrap();
			fisher_row(o, r);
		}
		StatisticsLevel::Intermediate => {
			for (name, x) in [
				("Chi-square, uncorrected", r.chi_uncorrected),
				("Chi-square, Mantel-Haenszel", r.chi_mantel_haenszel),
				("Chi-square, corrected (Yates)", r.chi_yates),
			] {
				writeln!(
					o,
					"  {:<32}{:>10}  {:>12}  {:>12}",
					name,
					num(x.value),
					"",
					p(x.p)
				)
				.unwrap();
			}
			fisher_row(o, r);
		}
		StatisticsLevel::Complete => {
			for (name, x) in [
				("Chi-square, uncorrected", r.chi_uncorrected),
				("Chi-square, Mantel-Haenszel", r.chi_mantel_haenszel),
				("Chi-square, corrected (Yates)", r.chi_yates),
			] {
				writeln!(
					o,
					"  {:<32}{:>10}  {:>12}  {:>12}",
					name,
					num(x.value),
					"",
					p(x.p)
				)
				.unwrap();
			}
			if let Some(e) = r.exact {
				writeln!(
					o,
					"  {:<32}{:>10}  {:>12}  {:>12}",
					"Mid-p exact",
					"",
					p(e.midp_one_tailed()),
					""
				)
				.unwrap();
				writeln!(
					o,
					"  {:<32}{:>10}  {:>12}  {:>12}",
					"Fisher exact",
					"",
					p(e.fisher_p_one_tailed()),
					p(e.fisher_p_two_tailed)
				)
				.unwrap();
			} else {
				writeln!(
					o,
					"  Exact tests: not computed (a row or column is empty)"
				)
				.unwrap();
			}
		}
		StatisticsLevel::None => {}
	}
}

pub(super) fn two_by_two_with(r: &epi_stats::TwoByTwoResults, level: StatisticsLevel) -> String {
	let mut o = String::new();
	let pct = (r.confidence * 100.0).round();
	writeln!(o, "  {:<32}{:>10}  {:>10}  {:>10}", "", "Estimate", "Lower", "Upper").unwrap();
	writeln!(o, "  {:<32}{:>34}", "", format!("{pct}% confidence interval")).unwrap();
	two_by_two_estimates(&mut o, r, level);
	writeln!(o).unwrap();
	writeln!(
		o,
		"  {:<32}{:>10}  {:>12}  {:>12}",
		"Statistical tests", "Chi-square", "1-tailed p", "2-tailed p"
	)
	.unwrap();
	two_by_two_tests(&mut o, r, level);
	if r.lowest_expected < 5.0 {
		writeln!(o).unwrap();
		writeln!(
			o,
			"  Note: an expected cell count is {:.2} (< 5); use the exact results.",
			r.lowest_expected
		)
		.unwrap();
	}
	writeln!(o).unwrap();
	o
}

pub(super) fn fisher_row(o: &mut String, r: &epi_stats::TwoByTwoResults) {
	if let Some(e) = r.exact {
		writeln!(
			o,
			"  {:<32}{:>10}  {:>12}  {:>12}",
			"Fisher exact",
			"",
			p(e.fisher_p_one_tailed()),
			p(e.fisher_p_two_tailed)
		)
		.unwrap();
	} else {
		writeln!(o, "  Exact tests: not computed (a row or column is empty)").unwrap();
	}
}

pub fn crosstab(t: &CrossTab) -> String {
	crosstab_with(t, Show::default())
}

/// TABLES as text: the counts, then the statistics for a 2 x 2 or larger table.
pub fn crosstab_with(t: &CrossTab, show: Show) -> String {
	let mut o = String::new();
	o.push_str(&cells_with(
		&t.exposure,
		&t.outcome,
		&t.row_labels,
		&t.col_labels,
		&t.counts,
		show.percents,
	));
	if t.missing > 0 {
		writeln!(o, "  ({} records with a missing value left out)\n", t.missing).unwrap();
	}
	if !show.statistics {
		return o;
	}
	match t.stats(0.95) {
		Ok(TableStats::TwoByTwo(r)) => o.push_str(&two_by_two_with(&r, show.level)),
		Ok(TableStats::Larger { pearson, fisher }) => {
			writeln!(o, "  {:<24}{:>10}  {:>4}  {:>12}", "", "Chi-square", "df", "p")
				.unwrap();
			writeln!(
				o,
				"  {:<24}{:>10}  {:>4}  {:>12}",
				"Pearson chi-square",
				num(pearson.chi_square),
				pearson.df,
				p(pearson.p)
			)
			.unwrap();
			let how = match fisher.method {
				epi_stats::mxn::FisherMethod::Exact => "Fisher exact".to_string(),
				epi_stats::mxn::FisherMethod::Simulated { tables } => {
					format!("Fisher (simulated, {tables} tables)")
				}
			};
			writeln!(o, "  {:<24}{:>10}  {:>4}  {:>12}", how, "", "", p(fisher.p))
				.unwrap();
			writeln!(o, "  Smallest expected count = {}", num(pearson.min_expected))
				.unwrap();
			if pearson.min_expected < 5.0 {
				writeln!(
					o,
					"\n  An expected value is < {}. Chi-square may not be a valid test.",
					if pearson.min_expected < 1.0 { 1 } else { 5 }
				)
				.unwrap();
			}
			writeln!(o).unwrap();
		}
		Err(e) => writeln!(o, "  {e}").unwrap(),
	}
	if t.counts.len() >= 2 && t.counts[0].len() >= 2 {
		writeln!(o, "  Cramér's V = {}\n", num(t.cramers_v())).unwrap();
	}
	o
}

pub fn strata(st: &StratifiedTables) -> String {
	strata_with(st, Show::default())
}

/// "value (lower - upper)", or that a zero cell leaves nothing to divide by.
pub(super) fn estimate_text(e: &Estimate) -> String {
	let Some(value) = e.value.filter(|v| v.is_finite()) else {
		return "cannot be calculated (a cell is 0)".into();
	};
	match (e.lower, e.upper) {
		(Some(lower), Some(upper)) => {
			format!("{} ({} - {})", num(value), num(lower), num(upper))
		}
		_ => format!("{} (no limits: a cell is 0)", num(value)),
	}
}

pub fn strata_with(st: &StratifiedTables, show: Show) -> String {
	strata_with_exact(st, show, false)
}

/// TABLES with STRATAVAR as text: each stratum, then the summary over them.
/// `force_exact` works out exact limits for large tables too, which is slow.
pub(crate) fn strata_with_exact(st: &StratifiedTables, show: Show, force_exact: bool) -> String {
	let mut o = String::new();
	for (label, t) in &st.strata {
		if epi_stats::cancel::requested() {
			return String::new();
		}
		writeln!(o, "\n  {} = {}", st.strata_var, label).unwrap();
		o.push_str(&cells_with(
			&t.exposure,
			&t.outcome,
			&t.row_labels,
			&t.col_labels,
			&t.counts,
			show.percents,
		));
		if show.statistics {
			if let Some(r) = t.two_by_two_stats(0.95, false) {
				let f = estimate_text;
				writeln!(
					o,
					"  Odds ratio: {}\n  Risk ratio: {}",
					f(&r.odds_ratio),
					f(&r.risk_ratio)
				)
				.unwrap();
			}
		}
	}
	if st.strata_missing > 0 {
		writeln!(
			o,
			"\n  ({} records with {} missing left out)",
			st.strata_missing, st.strata_var
		)
		.unwrap();
	}
	if !show.statistics {
		return o;
	}
	let Some(r) = st.summary_for_report(0.95, force_exact) else {
		writeln!(o, "\n  (Summary statistics need every stratum to be 2 x 2.)\n").unwrap();
		return o;
	};
	writeln!(o, "\n  SUMMARY: crude and adjusted ({} strata)", st.strata.len()).unwrap();
	writeln!(o, "  {:<34}{:>10}  {:>10}  {:>10}", "", "Estimate", "Lower", "Upper").unwrap();
	row(&mut o, "Crude odds ratio (cross product)", &r.crude.odds_ratio, "T");
	row(&mut o, "Adjusted odds ratio (MH)", &r.mh_odds_ratio, "RGB");
	if let Some(e) = r.exact {
		row(
			&mut o,
			"Adjusted odds ratio (MLE)",
			&Estimate {
				value: Some(e.cmle),
				lower: Some(e.fisher_lower),
				upper: Some(e.fisher_upper),
			},
			"exact",
		);
	}
	row(&mut o, "Crude risk ratio", &r.crude.risk_ratio, "T");
	row(&mut o, "Adjusted risk ratio (MH)", &r.mh_risk_ratio, "GR");
	writeln!(o, "\n  {:<44}{:>10}  {:>3}  {:>12}", "", "Chi-square", "df", "p").unwrap();
	writeln!(
		o,
		"  {:<44}{:>10}  {:>3}  {:>12}",
		"Mantel-Haenszel summary, uncorrected",
		num(r.mh_chi.value),
		1,
		p(r.mh_chi.p)
	)
	.unwrap();
	writeln!(
		o,
		"  {:<44}{:>10}  {:>3}  {:>12}",
		"Mantel-Haenszel summary, corrected",
		num(r.mh_chi_corrected.value),
		1,
		p(r.mh_chi_corrected.p)
	)
	.unwrap();
	let h = &r.homogeneity;
	for (name, x) in [
		("Homogeneity of OR: Breslow-Day-Tarone", h.breslow_day),
		("Homogeneity of OR: Woolf", h.woolf_odds_ratio),
		("Homogeneity of RR: Woolf", h.woolf_risk_ratio),
	] {
		writeln!(o, "  {:<44}{:>10}  {:>3}  {:>12}", name, num(x.value), x.df, p(x.p))
			.unwrap();
	}
	if r.exact_skipped {
		writeln!(o, "  Exact limits not computed for large tables (set EXACT=ON to force)")
			.unwrap();
	}
	writeln!(o).unwrap();
	o
}

pub(super) fn row(o: &mut String, name: &str, e: &Estimate, method: &str) {
	let f = |v: Option<f64>| v.map(num).unwrap_or_else(|| "Undefined".into());
	let value = if name.is_empty() { String::new() } else { f(e.value) };
	writeln!(
		*o,
		"  {:<32}{:>10}  {:>10}  {:>10}  ({method})",
		name,
		value,
		f(e.lower),
		f(e.upper)
	)
	.unwrap();
}
