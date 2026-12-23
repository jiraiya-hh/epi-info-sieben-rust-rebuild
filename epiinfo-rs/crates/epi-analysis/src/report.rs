//! Text output for Analysis results, laid out as Epi Info prints them. Used
//! by the `epi` command line and by programs run with the command language.

mod attack;
mod frequency;
mod mean_tables;
mod models;
mod pairs;
mod survey;
#[cfg(test)]
mod tests;
mod two_by_two;

pub use attack::*;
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

/// A p-value with 10 decimals (scientific below 1e-10); Undefined for NaN.
pub fn p(v: f64) -> String {
	epi_stats::format_p(v)
}
