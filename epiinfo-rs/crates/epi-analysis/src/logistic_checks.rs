//! Relate the glm diagnostics to the terms and record numbers in Analysis.
use crate::model::{design_full, is_categorical};
use crate::program::LogisticSpec;
use epi_graph::{Chart, Kind, ResidualMarks};
use epi_stats::logistic_checks::{checks, Checks};

pub struct LogisticChecks {
	pub stats: Checks,
	pub terms: Vec<String>,
	pub columns: Vec<String>,
	pub cooks: Vec<(usize, f64)>,
	pub leverage: Vec<(usize, f64)>,
	pub plots: Vec<Chart>,
	pub intercept: bool,
}

fn largest(rows: &[usize], values: &[f64]) -> Vec<(usize, f64)> {
	let mut records: Vec<_> = rows
		.iter()
		.zip(values)
		.filter_map(|(&i, &v)| v.is_finite().then_some((i + 1, v)))
		.collect();
	records.sort_by(|a, b| b.1.total_cmp(&a.1));
	records.truncate(crate::checks::INFLUENTIAL);
	records
}

pub(crate) fn calculate(
	data: &epi_data::Dataset,
	spec: &LogisticSpec,
) -> Result<LogisticChecks, String> {
	let d = design_full(data, &spec.outcome, &spec.terms, &[], spec.intercept)
		.map_err(|e| e.to_string())?;
	let y = crate::regress::outcome_values(&d).map_err(|e| e.to_string())?;
	let mut numbers = Vec::new();
	for (j, &term) in d.term_of.iter().enumerate() {
		let [v] = &spec.terms[term].vars[..] else { continue };
		let col = data.column(&v.name).expect("checked by design");
		if matches!(col.data, epi_data::ColumnData::Number(_))
			&& !is_categorical(col, &d.rows, v.grouped(&spec.terms))
		{
			numbers.push(j);
		}
	}
	let stats = checks(&y, &d.x, &d.term_of, &numbers, spec.intercept)
		.ok_or("The working model could not be fitted.")?;
	let terms = spec
		.terms
		.iter()
		.map(|t| t.vars.iter().map(|v| v.name.as_str()).collect::<Vec<_>>().join("*"))
		.collect();
	Ok(LogisticChecks {
		terms,
		columns: d.names,
		cooks: largest(&d.rows, &stats.cooks),
		leverage: largest(&d.rows, &stats.leverage),
		plots: plots(&d.rows, &stats),
		intercept: spec.intercept,
		stats,
	})
}

fn plots(rows: &[usize], stats: &Checks) -> Vec<Chart> {
	let mut charts = vec![Chart {
		title: "Mean residual by fitted probability".into(),
		x_title: "Mean fitted probability".into(),
		y_title: "Mean observed minus fitted".into(),
		kind: Kind::Residuals {
			points: stats.bins.clone(),
			line: Some((0., 0.)),
			marks: ResidualMarks::default(),
		},
	}];
	let mut records = Vec::new();
	let mut cooks = Vec::new();
	for (&i, &v) in rows.iter().zip(&stats.cooks) {
		if v.is_finite() {
			records.push((i + 1) as f64);
			cooks.push(v);
		}
	}
	if !records.is_empty() {
		charts.push(crate::residual_plots::cook_plot("Cook's distance", &records, &cooks));
	}
	charts
}
