//! TABLES: cross-tabulate an exposure (rows) by an outcome (columns), and
//! analyse the table: a 2 x 2 table gets the full single-table statistics,
//! anything larger gets Pearson chi-square and Fisher's exact test.
//!
//! Replaces the counting and ordering in `Epi.Analysis.Statistics/Tables.cs`
//! (the statistics themselves are `epi_stats`). As in Epi Info: records
//! missing either variable are left out; in a 2 x 2 table a yes/no (or 0/1)
//! variable is ordered Yes first, so cell a = exposed with the outcome;
//! otherwise values are in ascending order. Value labels are shown.

use crate::values::{key, yes_first, Key};
use epi_data::Dataset;
use epi_stats::cancel;
use epi_stats::mxn::{fisher, pearson, FisherResult, PearsonResult};
use epi_stats::{TwoByTwo, TwoByTwoResults};

#[derive(Debug, Clone, PartialEq)]
pub struct CrossTab {
	pub exposure: String,
	pub outcome: String,
	pub row_labels: Vec<String>,
	pub col_labels: Vec<String>,
	/// counts[row][col]
	pub counts: Vec<Vec<u64>>,
	/// Records left out because the exposure or outcome is missing.
	pub missing: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TableStats {
	TwoByTwo(Box<TwoByTwoResults>),
	Larger { pearson: PearsonResult, fisher: FisherResult },
}

#[derive(Debug, Clone, PartialEq)]
pub enum TablesError {
	Stopped,
	NoSuchVariable(String),
	TooFewValues(String),
}

impl std::fmt::Display for TablesError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			TablesError::Stopped => write!(f, "Stopped"),
			TablesError::NoSuchVariable(v) => {
				write!(f, "there is no variable called \"{v}\"")
			}
			TablesError::TooFewValues(v) => {
				write!(f, "\"{v}\" needs at least two different values")
			}
		}
	}
}

impl std::error::Error for TablesError {}

/// Distinct values of a column among `rows`, in table order, with labels.
fn levels(data: &Dataset, var: &str, rows: &[usize]) -> Vec<(Key, String)> {
	let col = data.column(var).expect("checked");
	let mut out: Vec<(Key, String)> = Vec::new();
	for (n, &i) in rows.iter().enumerate() {
		if cancel::checkpoint(n) {
			break;
		}
		let k = key(&col.data, i);
		if !out.iter().any(|(o, _)| *o == k) {
			out.push((k, col.label(i).unwrap_or_default()));
		}
	}
	out.sort_by(|a, b| crate::values::compare(col, &a.0, &b.0));
	out
}

/// Cross-tabulate `exposure` by `outcome` over the records in `rows` (all
/// records if `None`).
pub fn crosstab(
	data: &Dataset,
	exposure: &str,
	outcome: &str,
	rows: Option<&[usize]>,
) -> Result<CrossTab, TablesError> {
	let all: Vec<usize> = (0..data.rows()).collect();
	let rows = rows.unwrap_or(&all);
	let complete = complete_rows(data, exposure, outcome, rows)?;
	let (e, o) = table_levels(data, exposure, outcome, &complete);
	Ok(count(data, exposure, outcome, &complete, (rows.len() - complete.len()) as u64, &e, &o))
}

/// Records in `rows` with both variables present.
fn complete_rows(
	data: &Dataset,
	exposure: &str,
	outcome: &str,
	rows: &[usize],
) -> Result<Vec<usize>, TablesError> {
	let ecol = data
		.column(exposure)
		.ok_or_else(|| TablesError::NoSuchVariable(exposure.into()))?;
	let ocol =
		data.column(outcome).ok_or_else(|| TablesError::NoSuchVariable(outcome.into()))?;
	Ok(rows.iter()
		.copied()
		.enumerate()
		.take_while(|(n, _)| !cancel::checkpoint(*n))
		.map(|(_, i)| i)
		.filter(|&i| !ecol.data.is_missing(i) && !ocol.data.is_missing(i))
		.collect())
}

/// A variable's levels in order: the key and its label.
type Levels = Vec<(Key, String)>;

/// Row and column values in table order: Yes first only when the table is 2 x 2.
fn table_levels(
	data: &Dataset,
	exposure: &str,
	outcome: &str,
	complete: &[usize],
) -> (Levels, Levels) {
	let mut e_asc = levels(data, exposure, complete);
	let mut o_asc = levels(data, outcome, complete);
	let two_by_two = e_asc.len() == 2 && o_asc.len() == 2;
	// Changing either axis of a 2 by 2 table can reverse a risk or odds ratio.
	if two_by_two {
		e_asc.sort_by(|a, b| a.0.cmp(&b.0));
		o_asc.sort_by(|a, b| a.0.cmp(&b.0));
	}
	if two_by_two && yes_first(&data.column(exposure).expect("checked").data) {
		e_asc.reverse();
	}
	if two_by_two && yes_first(&data.column(outcome).expect("checked").data) {
		o_asc.reverse();
	}
	(e_asc, o_asc)
}

fn count(
	data: &Dataset,
	exposure: &str,
	outcome: &str,
	complete: &[usize],
	missing: u64,
	e: &[(Key, String)],
	o: &[(Key, String)],
) -> CrossTab {
	let ecol = data.column(exposure).expect("checked");
	let ocol = data.column(outcome).expect("checked");
	let mut counts = vec![vec![0u64; o.len()]; e.len()];
	for (n, &i) in complete.iter().enumerate() {
		if cancel::checkpoint(n) {
			break;
		}
		let (ek, ok) = (key(&ecol.data, i), key(&ocol.data, i));
		if let (Some(r), Some(c)) =
			(e.iter().position(|(k, _)| *k == ek), o.iter().position(|(k, _)| *k == ok))
		{
			counts[r][c] += 1;
		}
	}
	CrossTab {
		exposure: ecol.name.clone(),
		outcome: ocol.name.clone(),
		row_labels: e.iter().map(|(_, l)| l.clone()).collect(),
		col_labels: o.iter().map(|(_, l)| l.clone()).collect(),
		counts,
		missing,
	}
}

/// TABLES with a stratifying variable: one table per stratum, all with the
/// same rows and columns (taken from the whole dataset).
#[derive(Debug, Clone, PartialEq)]
pub struct StratifiedTables {
	pub strata_var: String,
	/// (stratum label, its table)
	pub strata: Vec<(String, CrossTab)>,
	/// Records left out because the stratifying variable is missing.
	pub strata_missing: u64,
}

/// TABLES with STRATAVAR: one table for each stratum, all with the same rows and
/// columns so that they can be combined.
pub fn crosstab_strata(
	data: &Dataset,
	exposure: &str,
	outcome: &str,
	strata_var: &str,
) -> Result<StratifiedTables, TablesError> {
	let scol = data
		.column(strata_var)
		.ok_or_else(|| TablesError::NoSuchVariable(strata_var.into()))?;
	let with_stratum: Vec<usize> = (0..data.rows())
		.take_while(|&i| !cancel::checkpoint(i))
		.filter(|&i| !scol.data.is_missing(i))
		.collect();
	let strata_missing = (data.rows() - with_stratum.len()) as u64;
	let complete = complete_rows(data, exposure, outcome, &with_stratum)?;
	let (e, o) = table_levels(data, exposure, outcome, &complete);
	let mut is_complete = vec![false; data.rows()];
	for i in complete {
		is_complete[i] = true;
	}
	let mut strata = Vec::new();
	for (sk, label) in levels(data, strata_var, &with_stratum) {
		if cancel::requested() {
			return Err(TablesError::Stopped);
		}
		let in_stratum: Vec<usize> = with_stratum
			.iter()
			.copied()
			.enumerate()
			.take_while(|(n, _)| !cancel::checkpoint(*n))
			.map(|(_, i)| i)
			.filter(|&i| key(&scol.data, i) == sk)
			.collect();
		let comp: Vec<usize> =
			in_stratum.iter().copied().filter(|&i| is_complete[i]).collect();
		let missing = (in_stratum.len() - comp.len()) as u64;
		strata.push((label, count(data, exposure, outcome, &comp, missing, &e, &o)));
	}
	if cancel::requested() {
		return Err(TablesError::Stopped);
	}
	Ok(StratifiedTables { strata_var: scol.name.clone(), strata, strata_missing })
}

impl StratifiedTables {
	/// Crude and adjusted statistics when every stratum is 2 x 2.
	pub fn summary(&self, confidence: f64) -> Option<epi_stats::stratified::StratifiedResults> {
		Some(epi_stats::stratified::analyze(&self.two_by_two()?, confidence))
	}

	pub(crate) fn summary_for_report(
		&self,
		confidence: f64,
		force_exact: bool,
	) -> Option<epi_stats::stratified::StratifiedResults> {
		Some(epi_stats::stratified::analyze_for_report(
			&self.two_by_two()?,
			confidence,
			force_exact,
		))
	}

	fn two_by_two(&self) -> Option<Vec<TwoByTwo>> {
		if self.strata.is_empty() || !self.strata.iter().all(|(_, t)| t.is_two_by_two()) {
			return None;
		}
		Some(self
			.strata
			.iter()
			.map(|(_, t)| {
				let c = &t.counts;
				TwoByTwo::new(
					c[0][0] as f64,
					c[0][1] as f64,
					c[1][0] as f64,
					c[1][1] as f64,
				)
			})
			.collect())
	}
}

impl CrossTab {
	pub fn is_two_by_two(&self) -> bool {
		self.counts.len() == 2 && self.counts[0].len() == 2
	}

	pub fn cramers_v(&self) -> f64 {
		let counts: Vec<Vec<f64>> =
			self.counts.iter().map(|r| r.iter().map(|&x| x as f64).collect()).collect();
		pearson(&counts).cramers_v
	}

	/// The statistics Epi Info shows for this table.
	pub fn stats(&self, confidence: f64) -> Result<TableStats, TablesError> {
		if self.counts.len() < 2 {
			return Err(TablesError::TooFewValues(self.exposure.clone()));
		}
		if self.counts[0].len() < 2 {
			return Err(TablesError::TooFewValues(self.outcome.clone()));
		}
		if let Some(r) = self.two_by_two_stats(confidence, true) {
			return Ok(TableStats::TwoByTwo(Box::new(r)));
		}
		let f: Vec<Vec<f64>> =
			self.counts.iter().map(|r| r.iter().map(|&x| x as f64).collect()).collect();
		Ok(TableStats::Larger { pearson: pearson(&f), fisher: fisher(&self.counts) })
	}

	pub(crate) fn two_by_two_stats(
		&self,
		confidence: f64,
		exact: bool,
	) -> Option<TwoByTwoResults> {
		if !self.is_two_by_two() {
			return None;
		}
		let c = &self.counts;
		let t = TwoByTwo::new(
			c[0][0] as f64,
			c[0][1] as f64,
			c[1][0] as f64,
			c[1][1] as f64,
		);
		Some(t.analyze_with_exact(confidence, exact))
	}
}
