//! COXPH: Cox proportional-hazards regression on a dataset.
//!
//! Replaces the data handling of `StatisticsRepository/EICoxProportionalHazards.vb`:
//! `COXPH time = terms * status (failure value) [STRATAVAR=...]`. Terms are
//! coded as in LOGISTIC ([`crate::model`]); the status works as in
//! KMSURVIVAL. Records missing the time, status, a term or a stratum
//! variable are left out.
//!
//! Difference from Epi Info: STRATAVAR fits a stratified model (Epi Info
//! reads the option but its stratification was never finished).

use crate::kmsurvival::is_failure;
use crate::model::{design_with, row_weights, ModelError, TermSpec};
use crate::values::{key, Key};
use epi_data::ColumnData;
use epi_stats::survival::CoxFit;

#[derive(Debug, Clone, PartialEq)]
pub struct CoxResult {
	pub time: String,
	pub status: String,
	pub strata: Vec<String>,
	pub fit: CoxFit,
	pub failures: usize,
	pub missing: u64,
}

pub struct CoxOptions<'a> {
	pub strata: &'a [String],
	pub weight: Option<&'a str>,
	pub confidence: f64,
}

pub fn coxph(
	data: &epi_data::Dataset,
	time: &str,
	terms: &[TermSpec],
	status: &str,
	failure: &str,
	strata: &[String],
	confidence: f64,
) -> Result<CoxResult, ModelError> {
	coxph_weighted(
		data,
		time,
		terms,
		status,
		failure,
		CoxOptions { strata, weight: None, confidence },
	)
}

/// COXPH ... WEIGHTVAR=: frequency (case) weights.
pub fn coxph_weighted(
	data: &epi_data::Dataset,
	time: &str,
	terms: &[TermSpec],
	status: &str,
	failure: &str,
	options: CoxOptions<'_>,
) -> Result<CoxResult, ModelError> {
	coxph_extended(data, time, terms, &[], status, failure, options)
}

/// A COXPH time function: `AGE :LN(STIME):` — the expression and how it was
/// written (for the output).
#[derive(Debug, Clone, PartialEq)]
pub struct TimeFunction {
	pub expr: crate::program::Expr,
	pub text: String,
}

/// COXPH with time functions (the extended Cox model). `time_fns[j]`, if
/// set, multiplies term `j` by the expression evaluated at each failure
/// time, for everyone at risk then. The expression may use only the time
/// variable. Epi Info 7 reads `:time function:` but never passes it to its
/// time-dependent likelihood (`EICoxProportionalHazards.vb`: "ToDo ...
/// ExtendVarList"), so here it is checked against R `coxph(tt = )` instead.
pub fn coxph_extended(
	data: &epi_data::Dataset,
	time: &str,
	terms: &[TermSpec],
	time_fns: &[Option<TimeFunction>],
	status: &str,
	failure: &str,
	options: CoxOptions<'_>,
) -> Result<CoxResult, ModelError> {
	coxph_with_notes(data, time, terms, time_fns, (status, failure), options, |_| {})
}

/// Report singleton strata before fitting, even if the fit then fails.
pub fn coxph_with_notes(
	data: &epi_data::Dataset,
	time: &str,
	terms: &[TermSpec],
	time_fns: &[Option<TimeFunction>],
	(status, failure): (&str, &str),
	options: CoxOptions<'_>,
	note: impl FnMut(String),
) -> Result<CoxResult, ModelError> {
	let model = (terms, time_fns);
	fit(data, time, model, (status, failure), options, false, note).map(|(r, _)| r)
}

/// Run diagnostics on the very same complete records and coding as the fit.
pub(crate) fn fit(
	data: &epi_data::Dataset,
	time: &str,
	(terms, time_fns): (&[TermSpec], &[Option<TimeFunction>]),
	(status, failure): (&str, &str),
	options: CoxOptions<'_>,
	checks: bool,
	mut note: impl FnMut(String),
) -> Result<(CoxResult, Option<crate::cox_checks::Output>), ModelError> {
	let CoxOptions { strata, weight, confidence } = options;
	if let Some(text) = crate::report::event_weight_note(status, weight, true) {
		note(text);
	}
	let mut extra: Vec<&str> = vec![status];
	extra.extend(strata.iter().map(String::as_str));
	extra.extend(weight);
	let d = design_with(data, time, terms, &extra)?;
	let w = row_weights(data, &d, weight)?;
	let tc = d.outcome;
	let ColumnData::Number(tv) = &tc.data else {
		return Err(ModelError::OutcomeNotNumeric(tc.name.clone()));
	};
	let t: Vec<f64> = d.rows.iter().map(|&i| tv[i].unwrap_or(f64::NAN)).collect();
	let sc = data.column(status).expect("checked by design");
	let ev: Vec<bool> = d.rows.iter().map(|&i| is_failure(sc, i, failure)).collect();
	let failures = ev.iter().filter(|&&e| e).count();
	if failures == 0 {
		return Err(ModelError::NoFailures(sc.name.clone(), failure.to_string()));
	}
	let cols: Vec<&epi_data::Column> =
		strata.iter().map(|s| data.column(s).expect("checked by design")).collect();
	let idx = strata_indices(&cols, &d.rows, note);
	let mut names = d.names.clone();
	let gtab = time_function_table(&tc.name, &t, &ev, &d.term_of, time_fns, &mut names)?;
	let g = gtab.as_ref().map(|tab| {
		move |x: f64| -> Vec<f64> {
			let i = tab.binary_search_by(|(t, _)| t.total_cmp(&x)).expect("event time");
			tab[i].1.clone()
		}
	});
	let g_dyn: Option<&dyn Fn(f64) -> Vec<f64>> =
		g.as_ref().map(|f| f as &dyn Fn(f64) -> Vec<f64>);
	let fit = epi_stats::survival::cox_extended(
		&t,
		&ev,
		&d.x,
		&names,
		epi_stats::survival::CoxOptions {
			weights: w.as_deref(),
			strata: idx.as_deref(),
			confidence,
		},
		g_dyn,
	)
	.map_err(ModelError::Fit)?;
	let checks = checks.then(|| {
		let model = epi_stats::survival::cox_checks::Model {
			time: &t,
			event: &ev,
			x: &d.x,
			strata: idx.as_deref(),
			term_of: &d.term_of,
			fit: &fit,
		};
		crate::cox_checks::calculate(data, terms, &d, model, w.is_some(), gtab.is_some())
	});
	let result = CoxResult {
		time: tc.name.clone(),
		status: sc.name.clone(),
		strata: cols.iter().map(|c| c.name.clone()).collect(),
		fit,
		failures,
		missing: d.missing,
	};
	Ok((result, checks))
}

fn strata_indices(
	cols: &[&epi_data::Column],
	rows: &[usize],
	mut note: impl FnMut(String),
) -> Option<Vec<usize>> {
	if cols.is_empty() {
		return None;
	}
	let mut seen: Vec<Vec<Key>> = Vec::new();
	let indices = rows
		.iter()
		.map(|&i| {
			let k: Vec<Key> = cols.iter().map(|c| key(&c.data, i)).collect();
			seen.iter().position(|s| *s == k).unwrap_or_else(|| {
				seen.push(k);
				seen.len() - 1
			})
		})
		.collect();
	if seen.len() >= 3 && seen.len() == rows.len() {
		if let [col] = cols {
			note(crate::report::singleton_note(&col.name));
		} else {
			let names = cols.iter().map(|c| c.name.as_str()).collect::<Vec<_>>();
			note(format!(
				"\n  Note: Each group defined by {} has only one record.\n  \
				 Check the variables that name the groups.\n",
				names.join(", ")
			));
		}
	}
	Some(indices)
}

/// A failure time and each design column's multiplier at that time.
type TimeRow = (f64, Vec<f64>);

/// For each distinct failure time, the multiplier of every design column
/// (1, or the column's time function at that time). `None` when no term has
/// a time function. Renames time-function columns "X × LN(STIME)".
fn time_function_table(
	time_var: &str,
	t: &[f64],
	ev: &[bool],
	term_of: &[usize],
	time_fns: &[Option<TimeFunction>],
	names: &mut [String],
) -> Result<Option<Vec<TimeRow>>, ModelError> {
	if !time_fns.iter().any(Option::is_some) {
		return Ok(None);
	}
	let mut ts: Vec<f64> = t.iter().zip(ev).filter(|(_, &e)| e).map(|(&x, _)| x).collect();
	ts.sort_by(f64::total_cmp);
	ts.dedup();
	let one = epi_data::Dataset {
		columns: vec![epi_data::Column::new(
			time_var,
			ColumnData::Number(ts.iter().map(|&x| Some(x)).collect()),
		)],
	};
	let fns: Vec<Option<&TimeFunction>> =
		term_of.iter().map(|&j| time_fns.get(j).and_then(Option::as_ref)).collect();
	for (name, f) in names.iter_mut().zip(&fns) {
		if let Some(f) = f {
			*name = format!("{name} × {}", f.text);
		}
	}
	let mut table = Vec::with_capacity(ts.len());
	for (r, &tv) in ts.iter().enumerate() {
		let mut row = Vec::with_capacity(fns.len());
		for f in &fns {
			let v = match f {
				None => 1.0,
				Some(f) => match crate::program::eval(&f.expr, &one, r) {
					Ok(crate::program::Val::Num(v)) if v.is_finite() => v,
					Ok(crate::program::Val::Bool(b)) => f64::from(u8::from(b)),
					Ok(_) => {
						return Err(ModelError::TimeFunction(format!(
							"the time function {} has no number at {time_var} = {tv}; it must give a number at every failure time",
							f.text
						)))
					}
					Err(e) => {
						return Err(ModelError::TimeFunction(format!(
							"the time function {} can use only the time variable {time_var}: {e}",
							f.text
						)))
					}
				},
			};
			row.push(v);
		}
		table.push((tv, row));
	}
	Ok(Some(table))
}
