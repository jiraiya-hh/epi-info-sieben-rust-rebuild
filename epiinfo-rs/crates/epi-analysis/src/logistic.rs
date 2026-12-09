//! LOGISTIC: unconditional logistic regression on a dataset.
//!
//! Replaces the data handling of `StatisticsRepository/EILogisticRegression.vb`;
//! terms are coded by [`crate::model`], the fitting is `epi_stats::logistic`.
//! The outcome is Yes/No (Yes = 1) or a number holding only 0 and 1.

use crate::model::{design_full, design_with, row_weights, ModelError, TermSpec};
use crate::values::{key, Key};
use epi_data::ColumnData;
use epi_stats::logistic::LogisticFit;

#[derive(Debug, Clone, PartialEq)]
pub struct LogisticResult {
    pub outcome: String,
    /// The MATCHVAR of a conditional (matched) analysis.
    pub matched: Option<String>,
    pub fit: LogisticFit,
    /// Records left out because a value is missing.
    pub missing: u64,
    /// Set when NOINTERCEPT coded the first categorical term with every level.
    pub note: Option<String>,
}

pub fn logistic(
    data: &epi_data::Dataset,
    outcome: &str,
    terms: &[TermSpec],
    confidence: f64,
) -> Result<LogisticResult, ModelError> {
    fit(data, outcome, terms, None, None, confidence, true)
}

/// LOGISTIC ... WEIGHTVAR=: frequency weights (any positive number).
pub fn logistic_weighted(
    data: &epi_data::Dataset,
    outcome: &str,
    terms: &[TermSpec],
    weight: Option<&str>,
    confidence: f64,
) -> Result<LogisticResult, ModelError> {
    fit(data, outcome, terms, None, weight, confidence, true)
}

/// LOGISTIC … NOINTERCEPT: as [`logistic_weighted`] without the constant.
pub fn logistic_no_intercept(
    data: &epi_data::Dataset,
    outcome: &str,
    terms: &[TermSpec],
    weight: Option<&str>,
    confidence: f64,
) -> Result<LogisticResult, ModelError> {
    fit(data, outcome, terms, None, weight, confidence, false)
}

/// Conditional logistic regression for matched data (LOGISTIC ... MATCHVAR=):
/// `match_var` identifies each record's matched set.
pub fn logistic_matched(
    data: &epi_data::Dataset,
    outcome: &str,
    terms: &[TermSpec],
    match_var: &str,
    confidence: f64,
) -> Result<LogisticResult, ModelError> {
    fit(data, outcome, terms, Some(match_var), None, confidence, true)
}

fn fit(
    data: &epi_data::Dataset,
    outcome: &str,
    terms: &[TermSpec],
    match_var: Option<&str>,
    weight: Option<&str>,
    confidence: f64,
    intercept: bool,
) -> Result<LogisticResult, ModelError> {
    let extra: Vec<&str> = match_var.into_iter().chain(weight).collect();
    let d = match match_var {
        None => design_full(data, outcome, terms, &extra, intercept)?,
        Some(_) => design_with(data, outcome, terms, &extra)?,
    };
    let w = row_weights(data, &d, weight)?;
    let out = d.outcome;
    let y: Vec<f64> = match &out.data {
        ColumnData::YesNo(v) => {
            d.rows.iter().map(|&i| if v[i] == Some(true) { 1.0 } else { 0.0 }).collect()
        }
        ColumnData::Number(v) => {
            let y: Vec<f64> = d.rows.iter().map(|&i| v[i].unwrap_or(f64::NAN)).collect();
            if y.iter().any(|&a| a != 0.0 && a != 1.0) {
                return Err(ModelError::OutcomeNotBinary(out.name.clone()));
            }
            y
        }
        _ => return Err(ModelError::OutcomeNotBinary(out.name.clone())),
    };
    let (fit, matched) = match match_var {
        None => (
            epi_stats::logistic::logistic_fit(
                &y,
                &d.x,
                w.as_deref(),
                &d.names,
                confidence,
                intercept,
            )
            .map_err(ModelError::Fit)?,
            None,
        ),
        Some(mv) => {
            let c = data.column(mv).expect("checked by design");
            // matched-set number from the MATCHVAR value
            let mut keys: Vec<Key> = Vec::new();
            let set: Vec<usize> = d
                .rows
                .iter()
                .map(|&i| {
                    let k = key(&c.data, i);
                    keys.iter().position(|x| *x == k).unwrap_or_else(|| {
                        keys.push(k);
                        keys.len() - 1
                    })
                })
                .collect();
            let f = epi_stats::logistic::conditional_logistic(&y, &d.x, &set, &d.names, confidence)
                .map_err(ModelError::Fit)?;
            (f, Some(c.name.clone()))
        }
    };
    Ok(LogisticResult { outcome: out.name.clone(), matched, fit, missing: d.missing, note: d.note })
}
