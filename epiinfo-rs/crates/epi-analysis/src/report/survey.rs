//! Complex-sample results as text.

use super::*;

/// The design line shown with complex-sample results.
pub(super) fn design_line(o: &mut String, d: &DesignInfo, confidence: f64) {
	let mut parts = vec![format!("PSU = {}", d.spec.psu)];
	if let Some(s) = &d.spec.strata {
		parts.push(format!("strata = {s}"));
	}
	if let Some(w) = &d.spec.weight {
		parts.push(format!("weight = {w}"));
	}
	writeln!(
		o,
		"  Design: {}; {} records, {} PSUs, {} strata; df = {}, {:.0}% limits use {:.4}",
		parts.join(", "),
		d.records,
		d.psus,
		d.strata,
		d.df,
		confidence * 100.0,
		d.multiplier
	)
	.unwrap();
	if d.excluded > 0 {
		writeln!(
			o,
			"  ({} records left out: PSU, stratum or weight missing, or weight not above 0)",
			d.excluded
		)
		.unwrap();
	}
}

/// FREQ ... PSUVAR=: weighted percents with SE, limits and design effect.
pub fn cs_freq(r: &CsFreq, confidence: f64) -> String {
	let mut o = String::new();
	let pct = format!("{:.0}%", confidence * 100.0);
	writeln!(o, "\n  Complex sample frequencies: {}", r.variable).unwrap();
	design_line(&mut o, &r.design, confidence);
	let w =
		r.rows.iter()
			.map(|(l, _)| l.chars().count())
			.max()
			.unwrap_or(5)
			.max(r.variable.chars().count())
			.max(5) + 2;
	writeln!(
		o,
		"\n  {:<w$}{:>8}{:>20}{:>10}{:>10}{:>10}{:>10}{:>9}",
		r.variable,
		"Count",
		"Weighted",
		"Percent",
		"Std Err",
		format!("{pct} LCL"),
		format!("{pct} UCL"),
		"Deff"
	)
	.unwrap();
	for (l, f) in &r.rows {
		writeln!(
			o,
			"  {:<w$}{:>8}{:>20.2}{:>10.4}{:>10.4}{:>10.4}{:>10.4}{:>9}",
			l,
			f.count,
			f.weighted,
			f.percent.value,
			f.percent.se,
			f.percent.lower,
			f.percent.upper,
			if f.deff.is_nan() { "-".into() } else { format!("{:.4}", f.deff) }
		)
		.unwrap();
	}
	let (n, tw): (usize, f64) =
		r.rows.iter().fold((0, 0.0), |(n, t), (_, f)| (n + f.count, t + f.weighted));
	writeln!(o, "  {:<w$}{:>8}{:>20.2}{:>10.4}", "Total", n, tw, 100.0).unwrap();
	if r.missing > 0 {
		writeln!(o, "  ({} records with {} missing left out)", r.missing, r.variable)
			.unwrap();
	}
	o.push('\n');
	o
}

/// TABLES ... PSUVAR=: row percents by exposure with SE and limits, then
/// OR, RR and RD for a 2 x 2 table.
pub fn cs_tables(r: &CsTables, confidence: f64) -> String {
	let mut o = String::new();
	let pct = format!("{:.0}%", confidence * 100.0);
	writeln!(o, "\n  Complex sample tables: {} by {}", r.exposure, r.outcome).unwrap();
	design_line(&mut o, &r.design, confidence);
	let lw =
		r.rows.iter()
			.map(|(l, _)| l.chars().count())
			.max()
			.unwrap_or(5)
			.max(r.exposure.chars().count())
			.max(8) + 2;
	let cw = r.outcome_levels.iter().map(|l| l.chars().count()).max().unwrap_or(5).max(10) + 2;
	write!(o, "\n  {:<lw$}{:<10}", r.exposure, "").unwrap();
	for l in &r.outcome_levels {
		write!(o, "{l:>cw$}").unwrap();
	}
	writeln!(o, "{:>cw$}", "Total").unwrap();
	for (label, cells) in &r.rows {
		let total: usize = cells.iter().map(|c| c.count).sum();
		let line = |o: &mut String,
		            name: &str,
		            f: &dyn Fn(&epi_stats::survey::FreqRow) -> String,
		            tot: String| {
			write!(
				o,
				"  {:<lw$}{:<10}",
				if name == "Count" { label.as_str() } else { "" },
				name
			)
			.unwrap();
			for c in cells {
				write!(o, "{:>cw$}", f(c)).unwrap();
			}
			writeln!(o, "{tot:>cw$}").unwrap();
		};
		line(&mut o, "Count", &|c| c.count.to_string(), total.to_string());
		line(&mut o, "Row %", &|c| format!("{:.3}", c.percent.value), "100.000".into());
		line(&mut o, "SE %", &|c| format!("{:.3}", c.percent.se), String::new());
		line(
			&mut o,
			&format!("{pct} LCL"),
			&|c| format!("{:.3}", c.percent.lower),
			String::new(),
		);
		line(
			&mut o,
			&format!("{pct} UCL"),
			&|c| format!("{:.3}", c.percent.upper),
			String::new(),
		);
		line(
			&mut o,
			"Deff",
			&|c| if c.deff.is_nan() { "-".into() } else { format!("{:.3}", c.deff) },
			String::new(),
		);
		o.push('\n');
	}
	if let Some(t) = &r.two_by_two {
		writeln!(
			o,
			"  {:<28}{:>12}{:>12}{:>12}{:>12}",
			"",
			"Estimate",
			"Std Err",
			format!("{pct} LCL"),
			format!("{pct} UCL")
		)
		.unwrap();
		for (name, e) in [
			("Odds ratio (OR)", t.odds_ratio),
			("Risk ratio (RR)", t.risk_ratio),
			("Risk difference (RD%)", t.risk_difference),
		] {
			match e {
				Some(e) => writeln!(
					o,
					"  {:<28}{:>12.4}{:>12.4}{:>12.4}{:>12.4}",
					name, e.value, e.se, e.lower, e.upper
				)
				.unwrap(),
				None => writeln!(o, "  {:<28}{:>12}", name, "Undefined").unwrap(),
			}
		}
		writeln!(
			o,
			"  (exposed = {} {}, ill = {} {})",
			r.exposure, r.rows[0].0, r.outcome, r.outcome_levels[0]
		)
		.unwrap();
	}
	if r.missing > 0 {
		writeln!(o, "  ({} records with a missing value left out)", r.missing).unwrap();
	}
	o.push('\n');
	o
}

/// MEANS ... PSUVAR=: weighted means with SE and limits, by group, and the
/// difference of two groups.
pub fn cs_means(r: &CsMeans, confidence: f64) -> String {
	let mut o = String::new();
	let pct = format!("{:.0}%", confidence * 100.0);
	let title = match &r.by {
		Some(b) => format!("{} by {b}", r.variable),
		None => r.variable.clone(),
	};
	writeln!(o, "\n  Complex sample means: {title}").unwrap();
	design_line(&mut o, &r.design, confidence);
	let w = r.rows.iter().map(|x| x.label.chars().count()).max().unwrap_or(5).max(10) + 2;
	writeln!(
		o,
		"\n  {:<w$}{:>8}{:>12}{:>11}{:>11}{:>11}{:>11}{:>11}",
		r.by.as_deref().unwrap_or(""),
		"Count",
		"Mean",
		"Std Err",
		format!("{pct} LCL"),
		format!("{pct} UCL"),
		"Min",
		"Max"
	)
	.unwrap();
	for x in &r.rows {
		writeln!(
			o,
			"  {:<w$}{:>8}{:>12.4}{:>11.4}{:>11.4}{:>11.4}{:>11}{:>11}",
			x.label,
			x.count,
			x.mean.value,
			x.mean.se,
			x.mean.lower,
			x.mean.upper,
			x.min,
			x.max
		)
		.unwrap();
	}
	if let Some(e) = r.difference {
		writeln!(
			o,
			"  {:<w$}{:>8}{:>12.4}{:>11.4}{:>11.4}{:>11.4}",
			"Difference", "", e.value, e.se, e.lower, e.upper
		)
		.unwrap();
	}
	if r.missing > 0 {
		writeln!(o, "  ({} records with a missing value left out)", r.missing).unwrap();
	}
	o.push('\n');
	o
}
