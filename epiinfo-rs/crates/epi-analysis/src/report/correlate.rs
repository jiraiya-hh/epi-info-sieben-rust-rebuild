//! CORRELATE as text: one line for each pair, then how to read it.

use super::{num, p};
use crate::correlate::Row;
use epi_stats::correlation::Reason;
use std::fmt::Write;

/// `records` is the number of selected records, complete or not.
pub(crate) fn correlate(rows: &[Row], records: usize) -> String {
	let mut out = String::from("\n  Correlation\n\n");
	let width = rows.iter().map(|r| r.label.chars().count()).max().unwrap_or(4).max(4);
	writeln!(
		out,
		"  {:<width$} {:>8} {:>10} {:>9} {:>9} {:>12} {:>12} {:>12}",
		"Pair",
		"N",
		"Pearson r",
		"95% LCL",
		"95% UCL",
		"P-Value",
		"Spearman rho",
		"P-Value"
	)
	.unwrap();
	for row in rows {
		write!(out, "  {:<width$} {:>8} ", row.label, row.pair.n).unwrap();
		match &row.pair.estimates {
			Ok(e) => {
				let (lo, hi) = e
					.interval
					.map(|(l, h)| (num(l), num(h)))
					.unwrap_or_default();
				writeln!(
					out,
					"{:>10} {:>9} {:>9} {:>12} {:>12} {:>12}",
					num(e.pearson.r),
					lo,
					hi,
					p(e.pearson.p),
					num(e.spearman.r),
					p(e.spearman.p)
				)
				.unwrap();
			}
			Err(Reason::Constant) => out.push_str("A variable does not vary.\n"),
			Err(Reason::TooFew) => out.push_str("Fewer than 3 records.\n"),
		}
	}
	notes(&mut out, rows, records);
	out
}

/// How to read the table. It gives no verdict such as "weak" or "strong".
fn notes(out: &mut String, rows: &[Row], records: usize) {
	let several = rows.len() > 1;
	out.push_str("\n  Pearson measures a straight line. Spearman compares ranks.\n");
	out.push_str(if several {
		"  Draw a scatter plot of each pair first (Graphs > Scatter):\n"
	} else {
		"  Look at the scatter plot first:\n"
	});
	out.push_str("  a curve or a few extreme values can mislead.\n");
	out.push_str("  Correlation does not show cause, or that two measurements agree.\n");
	if several {
		let n = rows.len();
		writeln!(
			out,
			"  {n} pairs: the p-values are not adjusted for the number of pairs."
		)
		.unwrap();
	}
	if rows.iter().any(|r| r.pair.n < records) {
		out.push_str("  Each pair uses the records that have both values.\n");
	}
	out.push_str("  (R: cor.test, also with method = \"spearman\")\n");
}
