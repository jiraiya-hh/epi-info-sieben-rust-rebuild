//! Text output for Analysis results, laid out as Epi Info prints them. Used
//! by the `epi` command line and by programs run with the command language.

mod attack;
mod checks;
pub(crate) mod correlate;
mod frequency;
mod mean_tables;
mod models;
mod pairs;
mod survey;
#[cfg(test)]
mod tests;
mod two_by_two;

pub use attack::*;
pub use checks::*;
pub use frequency::*;
pub use mean_tables::*;
pub use models::*;
pub use pairs::*;
pub use survey::*;
pub use two_by_two::*;

use crate::complex::{CsFreq, CsMeans, CsTables, DesignInfo};
use crate::coxph::CoxResult;
use crate::kmsurvival::KmResult;
use crate::logistic::LogisticResult;
use crate::means::{MeansResult, PairedMeans};
use crate::regress::RegressResult;
use crate::tables::{CrossTab, StratifiedTables, TableStats};
use crate::FreqTable;
use epi_stats::table2x2::Estimate;
use std::fmt::Write;

/// The detail levels of `SET STATISTICS`, as CDC names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatisticsLevel {
	None,
	Minimal,
	Intermediate,
	Complete,
}

impl StatisticsLevel {
	/// Whether FREQ limits and TABLES statistics are shown at all.
	pub fn enabled(self) -> bool {
		self != StatisticsLevel::None
	}

	/// The command spelling.
	pub fn name(self) -> &'static str {
		match self {
			StatisticsLevel::None => "NONE",
			StatisticsLevel::Minimal => "MINIMAL",
			StatisticsLevel::Intermediate => "INTERMEDIATE",
			StatisticsLevel::Complete => "COMPLETE",
		}
	}
}

/// How tables are printed (Analysis SET PERCENTS / STATISTICS).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Show {
	/// Row and column percents, in blocks below the counts.
	pub percents: bool,
	/// Confidence limits and tests (STATISTICS=NONE leaves them out).
	pub statistics: bool,
	/// How much 2 x 2 detail to show (the SET STATISTICS level).
	pub level: StatisticsLevel,
}

impl Default for Show {
	fn default() -> Show {
		Show { percents: false, statistics: true, level: StatisticsLevel::Complete }
	}
}

/// A number with 4 decimals; Infinity / Undefined.
pub fn num(v: f64) -> String {
	if v.is_infinite() {
		"Infinity".into()
	} else if v.is_nan() {
		"Undefined".into()
	} else {
		format!("{v:.4}")
	}
}

/// A value from the data, or between two of them: at most 4 decimals and no
/// zeros at the end, so 34 stays 34 and 0.4166666666666667 is 0.4167. A value
/// too small for that keeps 4 digits rather than showing as 0.
pub fn short(v: f64) -> String {
	if !v.is_finite() {
		return num(v);
	}
	if v != 0.0 && v.abs() < 0.001 {
		return format!("{v:.3e}")
			.parse::<f64>()
			.map_or_else(|_| num(v), |v| format!("{v}"));
	}
	let shown = format!("{v:.4}");
	let shown = shown.trim_end_matches('0').trim_end_matches('.');
	if shown == "-0" {
		"0".into()
	} else {
		shown.into()
	}
}

/// A p-value with 10 decimals (scientific below 1e-10); Undefined for NaN.
pub fn p(v: f64) -> String {
	epi_stats::format_p(v)
}

#[cfg(test)]
mod short_tests {
	use super::short;

	#[test]
	fn values_are_short_but_never_lost() {
		for (value, shown) in [
			(5.0 / 12.0, "0.4167"),
			(34.0, "34"),
			(100.0, "100"),
			(2.5, "2.5"),
			(-0.0, "0"),
			(0.000034567, "0.00003457"),
			(12345.678901, "12345.6789"),
		] {
			assert_eq!(short(value), shown);
		}
	}
}
