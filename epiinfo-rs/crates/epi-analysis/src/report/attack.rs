//! The attack-rate table as text.

/// One exposure's line in the attack-rate table: the 2x2 counts and the
/// same risk ratio and p-value TABLES shows for it.
#[derive(Debug, Clone, PartialEq)]
pub struct AttackRow {
	pub exposure: String,
	/// The exposed row's and the ill column's labels ("Yes").
	pub exposed: String,
	pub ill_exposed: u64,
	pub total_exposed: u64,
	pub ill_unexposed: u64,
	pub total_unexposed: u64,
	pub risk_ratio: epi_stats::table2x2::Estimate,
	/// Fisher exact two-tailed (chi-square when there is no exact test).
	pub p: f64,
}

/// The food-specific attack-rate table: one line per exposure, exposed
/// and not exposed side by side, sorted as given. `left_out`: exposures
/// without exactly two values.
pub fn attack_rates(
	outcome: &str,
	ill: &str,
	rows: &[AttackRow],
	left_out: &[String],
	confidence: f64,
) -> String {
	let rate = |i: u64, n: u64| {
		if n == 0 {
			"-".to_string()
		} else {
			format!("{:.1}", 100.0 * i as f64 / n as f64)
		}
	};
	let ci = |e: &epi_stats::table2x2::Estimate| match (e.lower, e.upper) {
		(Some(l), Some(u)) => format!("{l:.2} - {u:.2}"),
		_ => "-".into(),
	};
	let pct = format!("{:.0}% C.I.", confidence * 100.0);
	let head: Vec<String> = [
		"Exposure",
		"Ill",
		"Total",
		"Attack %",
		"Ill",
		"Total",
		"Attack %",
		"Risk ratio",
		&pct,
		"p (exact)",
	]
	.iter()
	.map(|x| x.to_string())
	.collect();
	let cells: Vec<Vec<String>> = rows
		.iter()
		.map(|r| {
			vec![
				r.exposure.clone(),
				r.ill_exposed.to_string(),
				r.total_exposed.to_string(),
				rate(r.ill_exposed, r.total_exposed),
				r.ill_unexposed.to_string(),
				r.total_unexposed.to_string(),
				rate(r.ill_unexposed, r.total_unexposed),
				r.risk_ratio.value.map_or("-".into(), |v| format!("{v:.2}")),
				ci(&r.risk_ratio),
				if r.p.is_nan() { "-".into() } else { epi_stats::format_p(r.p) },
			]
		})
		.collect();
	let w: Vec<usize> = (0..head.len())
		.map(|c| {
			cells.iter()
				.map(|r| r[c].chars().count())
				.chain([head[c].chars().count()])
				.max()
				.unwrap_or(0) + 2
		})
		.collect();
	let line = |r: &[String]| {
		let mut l = String::from("  ");
		for (c, x) in r.iter().enumerate() {
			l += &if c == 0 {
				format!("{x:<0$}", w[0])
			} else {
				format!("{x:>0$}", w[c])
			};
		}
		l.truncate(l.trim_end().len());
		l + "\n"
	};
	let exposed_w: usize = w[1..4].iter().sum();
	let mut o = format!("\n  Attack rates: {outcome} = {ill}, by exposure\n\n");
	let groups = format!(
		"  {:<1$}{2:^3$}{4:^5$}",
		"", w[0], "Exposed", exposed_w, "Not exposed", exposed_w
	);
	o += groups.trim_end();
	o.push('\n');
	o += &line(&head);
	for r in &cells {
		o += &line(r);
	}
	if let Some(r) = rows.first() {
		o += &format!("\n  Exposed: the exposure is {}. Risk ratio: attack rate exposed / not exposed.\n", r.exposed);
	}
	if !left_out.is_empty() {
		o += &format!("  Left out (not two values): {}\n", left_out.join(", "));
	}
	o
}
