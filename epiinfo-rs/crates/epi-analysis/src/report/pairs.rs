//! Matched-pair results as text.

use super::*;

/// MATCH 1:1: the pair table, McNemar and the pair odds ratio.
pub(super) fn matched_pairs(
	o: &mut String,
	t: &[u64; 4],
	a: &Option<epi_stats::matched::MatchedResult>,
) {
	let g = |v: f64| if v.is_finite() { num(v) } else { "Undefined".into() };
	writeln!(o, "\n  {:<22}{:>18}{:>20}", "", "Control exposed", "Control unexposed").unwrap();
	writeln!(o, "  {:<22}{:>18}{:>20}", "Case exposed", t[0], t[1]).unwrap();
	writeln!(o, "  {:<22}{:>18}{:>20}", "Case unexposed", t[2], t[3]).unwrap();
	match a {
		Some(a) => {
			writeln!(
				o,
				"\n  {:<34}{:>10}  {:>10}  {:>10}",
				"", "Estimate", "Lower", "Upper"
			)
			.unwrap();
			let (tl, tu) = a.taylor.map_or(
				("Undefined".to_string(), "Undefined".to_string()),
				|(l, u)| (num(l), num(u)),
			);
			writeln!(
				o,
				"  {:<34}{:>10}  {:>10}  {:>10}  (Taylor)",
				"Odds ratio (pairs X / Y)",
				g(a.odds_ratio),
				tl,
				tu
			)
			.unwrap();
			writeln!(
				o,
				"  {:<34}{:>10}  {:>10}  {:>10}  (exact)",
				"",
				"",
				g(a.exact.0),
				g(a.exact.1)
			)
			.unwrap();
			writeln!(o, "\n  {:<34}{:>10}  {:>12}", "", "Chi-square", "p").unwrap();
			writeln!(
				o,
				"  {:<34}{:>10}  {:>12}",
				"McNemar, uncorrected",
				num(a.mcnemar),
				p(a.mcnemar_p)
			)
			.unwrap();
			writeln!(
				o,
				"  {:<34}{:>10}  {:>12}",
				"McNemar, corrected",
				num(a.mcnemar_corrected),
				p(a.mcnemar_corrected_p)
			)
			.unwrap();
			writeln!(
				o,
				"  {:<34}{:>10}  {:>12}",
				"Fisher exact",
				"",
				p(a.exact_p_two_tailed)
			)
			.unwrap();
			writeln!(
				o,
				"  {:<34}{:>10}  {:>12}",
				"Mid-p exact",
				"",
				p(a.mid_p_two_tailed)
			)
			.unwrap();
		}
		None => writeln!(o, "\n  No discordant pairs: nothing to estimate.").unwrap(),
	}
}

/// MATCH: the sets, the pair table (1:1), MH and conditional odds ratios.
pub fn matched(r: &crate::matched::MatchResult) -> String {
	let mut o = String::new();
	writeln!(
		o,
		"\n  MATCHED ANALYSIS  exposure {}, outcome {} (cases = Yes), sets by {}",
		r.exposure,
		r.outcome,
		r.match_vars.join(", ")
	)
	.unwrap();
	writeln!(
		o,
		"  {} matched sets: {} cases, {} controls; matching {}",
		r.sets, r.cases, r.controls, r.ratio
	)
	.unwrap();
	if r.uninformative > 0 {
		writeln!(
			o,
			"  ({} set(s) with only cases or only controls left out)",
			r.uninformative
		)
		.unwrap();
	}
	if r.missing > 0 {
		writeln!(o, "  ({} record(s) with a missing value left out)", r.missing).unwrap();
	}
	let g = |v: f64| if v.is_finite() { num(v) } else { "Undefined".into() };
	if let Some((t, a)) = &r.pairs {
		matched_pairs(&mut o, t, a);
	}
	writeln!(o, "\n  {:<34}{:>10}  {:>10}  {:>10}", "", "Estimate", "Lower", "Upper").unwrap();
	match &r.mh {
		Some((or, ci)) => {
			let (l, u) = ci.map_or(
				("Undefined".to_string(), "Undefined".to_string()),
				|(l, u)| (num(l), num(u)),
			);
			writeln!(
				o,
				"  {:<34}{:>10}  {:>10}  {:>10}",
				"Mantel-Haenszel odds ratio",
				g(*or),
				l,
				u
			)
			.unwrap();
		}
		None => writeln!(o, "  Mantel-Haenszel odds ratio: {}", crate::matched::ONE_WAY)
			.unwrap(),
	}
	match &r.conditional {
		Ok(t) => writeln!(
			o,
			"  {:<34}{:>10}  {:>10}  {:>10}  p = {}",
			"Conditional MLE odds ratio",
			g(t.odds_ratio),
			g(t.lower),
			g(t.upper),
			p(t.p)
		)
		.unwrap(),
		Err(e) => writeln!(o, "  Conditional MLE odds ratio: {e}").unwrap(),
	}
	writeln!(o).unwrap();
	o
}
