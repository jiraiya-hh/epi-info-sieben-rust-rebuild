//! REGRESS: linear regression on a dataset.
//!
//! Replaces the data handling of `StatisticsRepository/EILinearRegression.vb`;
//! terms are coded by [`crate::model`], the fitting is `epi_stats::linear`.
//! The outcome is a number (Yes/No counts as 1/0).

use crate::model::{design_full, is_categorical, row_weights, Design, ModelError, TermSpec};
use epi_data::{ColumnData, Dataset};
use epi_stats::linear::{partial_f, spearman_bootstrap, LinearFit, PartialF, SpearmanBootstrap};

const SPEARMAN_RESAMPLES: u32 = 2_000;
/// Above this many records the bootstrap interval is left out (minutes of
/// work for an interval that is already very narrow); the report says so.
pub const SPEARMAN_MAX_RECORDS: usize = 20_000;
const SPEARMAN_SEED: u64 = 20_261_215;

#[derive(Debug, Clone, PartialEq)]
pub struct RegressResult {
	pub outcome: String,
	pub fit: LinearFit,
	/// One nested-model test for each single-variable categorical term.
	pub partial_f: Vec<(String, PartialF)>,
	pub fitted: Vec<f64>,
	pub residuals: Vec<f64>,
	/// Seeded paired-resampling interval for an unweighted single predictor.
	pub spearman_bootstrap: Option<SpearmanBootstrap>,
	/// Records left out because a value is missing.
	pub missing: u64,
	/// Set when NOINTERCEPT coded the first categorical term with every level.
	pub note: Option<String>,
}

pub fn regress(
	data: &epi_data::Dataset,
	outcome: &str,
	terms: &[TermSpec],
	confidence: f64,
) -> Result<RegressResult, ModelError> {
	regress_weighted(data, outcome, terms, None, confidence)
}

/// REGRESS ... WEIGHTVAR=: frequency weights (residual df = Σw − terms).
pub fn regress_weighted(
	data: &epi_data::Dataset,
	outcome: &str,
	terms: &[TermSpec],
	weight: Option<&str>,
	confidence: f64,
) -> Result<RegressResult, ModelError> {
	fit(data, outcome, terms, weight, confidence, true)
}

/// REGRESS … NOINTERCEPT: as [`regress_weighted`] without the constant.
pub fn regress_no_intercept(
	data: &epi_data::Dataset,
	outcome: &str,
	terms: &[TermSpec],
	weight: Option<&str>,
	confidence: f64,
) -> Result<RegressResult, ModelError> {
	fit(data, outcome, terms, weight, confidence, false)
}

fn reduced_fit(
	omit: usize,
	d: &Design,
	y: &[f64],
	weights: Option<&[f64]>,
	intercept: bool,
) -> Result<LinearFit, ModelError> {
	let names: Vec<String> =
		d.names.iter()
			.zip(&d.term_of)
			.filter(|(_, term)| **term != omit)
			.map(|(name, _)| name.clone())
			.collect();
	let x: Vec<Vec<f64>> =
		d.x.iter()
			.map(|row| {
				row.iter()
					.zip(&d.term_of)
					.filter(|(_, term)| **term != omit)
					.map(|(value, _)| *value)
					.collect()
			})
			.collect();
	epi_stats::linear::linear_fit(y, &x, weights, &names, 0.95, intercept || names.is_empty())
		.map_err(ModelError::Linear)
}

fn categorical_tests(
	data: &Dataset,
	terms: &[TermSpec],
	d: &Design,
	y: &[f64],
	weights: Option<&[f64]>,
	intercept: bool,
	full: &LinearFit,
) -> Result<Vec<(String, PartialF)>, ModelError> {
	let mut tests = Vec::new();
	for (index, term) in terms.iter().enumerate() {
		if term.vars.len() != 1 {
			continue;
		}
		let (name, discrete) = &term.vars[0];
		let column = data.column(name).expect("design checked");
		if !is_categorical(column, &d.rows, *discrete) {
			continue;
		}
		let reduced = reduced_fit(index, d, y, weights, intercept)?;
		tests.push((column.name.clone(), partial_f(&reduced, full)));
	}
	Ok(tests)
}

/// Linear regression of a number (or yes/no) on terms, with its residual plots.
fn fit(
	data: &epi_data::Dataset,
	outcome: &str,
	terms: &[TermSpec],
	weight: Option<&str>,
	confidence: f64,
	intercept: bool,
) -> Result<RegressResult, ModelError> {
	let d = design_full(data, outcome, terms, weight.as_slice(), intercept)?;
	let w = row_weights(data, &d, weight)?;
	let out = d.outcome;
	let y: Vec<f64> = match &out.data {
		ColumnData::Number(v) => d.rows.iter().map(|&i| v[i].unwrap_or(f64::NAN)).collect(),
		ColumnData::YesNo(v) => {
			d.rows.iter().map(|&i| if v[i] == Some(true) { 1.0 } else { 0.0 }).collect()
		}
		_ => return Err(ModelError::OutcomeNotNumeric(out.name.clone())),
	};
	let fit = epi_stats::linear::linear_fit(
		&y,
		&d.x,
		w.as_deref(),
		&d.names,
		confidence,
		intercept,
	)
	.map_err(ModelError::Linear)?;
	let partial_f = categorical_tests(data, terms, &d, &y, w.as_deref(), intercept, &fit)?;
	let small = y.len() <= SPEARMAN_MAX_RECORDS;
	let bootstrap = if fit.spearman.is_some() && w.is_none() && small {
		let x: Vec<f64> = d.x.iter().map(|row| row[0]).collect();
		spearman_bootstrap(&y, &x, SPEARMAN_RESAMPLES, SPEARMAN_SEED, confidence)
	} else {
		None
	};
	let constant = if intercept { fit.terms.last().unwrap().coef } else { 0.0 };
	let fitted: Vec<f64> =
		d.x.iter()
			.map(|row| {
				row.iter()
					.zip(&fit.terms)
					.fold(constant, |sum, (x, term)| sum + x * term.coef)
			})
			.collect();
	let residuals = y.iter().zip(&fitted).map(|(y, fitted)| y - fitted).collect();
	Ok(RegressResult {
		outcome: out.name.clone(),
		fit,
		partial_f,
		fitted,
		residuals,
		spearman_bootstrap: bootstrap,
		missing: d.missing,
		note: d.note,
	})
}

impl RegressResult {
	pub fn residual_plots(&self) -> [epi_graph::Chart; 2] {
		let scatter = |title: &str, x: &str, y: &str, points, line| epi_graph::Chart {
			title: title.into(),
			x_title: x.into(),
			y_title: y.into(),
			kind: epi_graph::Kind::Scatter { points, line },
		};
		let raw = self.fitted.iter().copied().zip(self.residuals.iter().copied()).collect();
		let sigma = self.fit.residual_ms.sqrt();
		let (qq, line) = if sigma > 0.0 {
			let standardized: Vec<f64> =
				self.residuals.iter().map(|r| r / sigma).collect();
			let q = epi_stats::normality::normal_qq(&standardized)
				.expect("finite residuals");
			(q.points, Some(q.line))
		} else {
			(Vec::new(), None)
		};
		[
			scatter("Residuals vs fitted", "Fitted", "Residual", raw, Some((0.0, 0.0))),
			scatter(
				"Normal Q–Q plot of residuals",
				"Normal quantile",
				"Standardized residual",
				qq,
				line,
			),
		]
	}
}
