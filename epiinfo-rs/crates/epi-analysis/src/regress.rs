//! REGRESS: linear regression on a dataset.
//!
//! Replaces the data handling of `StatisticsRepository/EILinearRegression.vb`;
//! terms are coded by [`crate::model`], the fitting is `epi_stats::linear`.
//! The outcome is a number (Yes/No counts as 1/0).

use crate::model::{design_full, row_weights, ModelError, TermSpec};
use epi_data::ColumnData;
use epi_stats::linear::LinearFit;

#[derive(Debug, Clone, PartialEq)]
pub struct RegressResult {
	pub outcome: String,
	pub fit: LinearFit,
	pub fitted: Vec<f64>,
	pub residuals: Vec<f64>,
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
		fitted,
		residuals,
		missing: d.missing,
		note: d.note,
	})
}

impl RegressResult {
	pub fn residual_plots(&self) -> [epi_graph::Chart; 2] {
		let scatter = |title: &str, x: &str, y: &str, points, slope| epi_graph::Chart {
			title: title.into(),
			x_title: x.into(),
			y_title: y.into(),
			kind: epi_graph::Kind::Scatter { points, line: Some((0.0, slope)) },
		};
		let raw = self.fitted.iter().copied().zip(self.residuals.iter().copied()).collect();
		let mut sorted = self.residuals.clone();
		sorted.sort_by(f64::total_cmp);
		let n = sorted.len() as f64;
		let a = if n <= 10.0 { 0.375 } else { 0.5 };
		let sigma = self.fit.residual_ms.sqrt();
		let qq = sorted
			.into_iter()
			.enumerate()
			.filter(|_| sigma > 0.0)
			.map(|(i, r)| {
				let p = (i as f64 + 1.0 - a) / (n + 1.0 - 2.0 * a);
				(epi_stats::dist::normal_quantile(p), r / sigma)
			})
			.collect();
		[
			scatter("Residuals vs fitted", "Fitted", "Residual", raw, 0.0),
			scatter(
				"Normal Q–Q plot of residuals",
				"Normal quantile",
				"Standardized residual",
				qq,
				1.0,
			),
		]
	}
}
