//! Unweighted Table 1 summaries of selected records.

use crate::values::{key, Key};
use epi_data::{Column, Dataset, Date, DateOrder, DateTime, Kind};
use epi_stats::means::{compare_without_post_hoc, describe, percentile};
use epi_stats::{format_p, mxn};
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct Table1 {
	pub columns: Vec<String>,
	pub pvalue: bool,
	pub rows: Vec<Row>,
}

impl Table1 {
	pub(crate) fn footnote(&self) -> &'static str {
		if self.rows.iter().any(|row| row.fisher_fallback) {
			"* chi-square (Fisher too large to compute)"
		} else {
			""
		}
	}

	pub fn row_cells(&self, row: &Row) -> Vec<String> {
		let mut cells = row.cells.clone();
		if self.pvalue {
			let mut p = row.pvalue.map(format_p).unwrap_or_default();
			if row.fisher_fallback {
				p.push('*');
			}
			cells.push(p);
		}
		cells
	}
}

#[derive(Debug)]
pub struct Row {
	pub variable: String,
	pub label: String,
	pub cells: Vec<String>,
	pub pvalue: Option<f64>,
	fisher_fallback: bool,
}

impl Row {
	fn new(variable: &str, label: &str, cells: Vec<String>) -> Self {
		Self {
			variable: variable.into(),
			label: label.into(),
			cells,
			pvalue: None,
			fisher_fallback: false,
		}
	}
}

/// TABLE1: every variable summarized for all records and for each value of `by`.
/// A record with `by` missing is left out.
pub fn summarize(
	data: &Dataset,
	vars: &[(String, bool)],
	by: Option<&str>,
	median: bool,
	pvalue: bool,
	order: DateOrder,
) -> Result<Table1, String> {
	let column = |name: &str| {
		data.column(name).ok_or_else(|| format!("there is no variable called \"{name}\""))
	};
	let group = by.map(column).transpose()?;
	let overall: Vec<_> = (0..data.rows())
		.filter(|&row| group.is_none_or(|col| !col.data.is_missing(row)))
		.collect();
	let (mut columns, mut indices) = (Vec::new(), Vec::new());
	if let Some(group) = group {
		let mut sorted: Vec<_> =
			overall.iter().map(|&row| (key(&group.data, row), row)).collect();
		sorted.sort_by(|a, b| crate::values::compare(group, &a.0, &b.0));
		for rows in
			sorted.chunk_by(|a, b| crate::values::compare(group, &a.0, &b.0).is_eq())
		{
			columns.push(group.label_in(rows[0].1, order).unwrap_or_default());
			indices.push(rows.iter().map(|(_, row)| *row).collect::<Vec<_>>());
		}
	}
	columns.push("Overall".into());
	indices.push(overall);
	let mut rows = vec![Row::new(
		"N",
		"N",
		indices.iter().map(|group| group.len().to_string()).collect(),
	)];
	for (name, grouped) in vars {
		let col = column(name)?;
		let missing: Vec<_> = indices
			.iter()
			.map(|group| group.iter().filter(|&&row| col.data.is_missing(row)).count())
			.collect();
		match col.data.kind() {
			Kind::Date | Kind::DateTime if *grouped => {
				return Err(format!(
					"{name} is a date. Write its name without brackets."
				));
			}
			kind if *grouped || matches!(kind, Kind::Text | Kind::YesNo) => {
				categorical(&mut rows, col, &indices, &missing, pvalue)
			}
			kind => rows.push(numeric_row(col, &indices, kind, median, pvalue, order)),
		}
		if missing.iter().any(|&n| n > 0) {
			rows.push(Row::new(
				&col.name,
				"Missing",
				missing.iter().map(usize::to_string).collect(),
			));
		}
	}
	if pvalue {
		columns.push("p-value".into());
	}
	Ok(Table1 { columns, rows, pvalue })
}

fn numeric_row(
	col: &Column,
	indices: &[Vec<usize>],
	kind: Kind,
	median: bool,
	pvalue: bool,
	order: DateOrder,
) -> Row {
	let values: Vec<Vec<f64>> = indices
		.iter()
		.map(|group| {
			group.iter()
				.filter_map(|&row| match key(&col.data, row) {
					Key::Num(n) => Some(n),
					_ => None,
				})
				.collect()
		})
		.collect();
	let mut row = Row::new(
		&col.name,
		&col.name,
		values.iter().map(|group| continuous(group, kind, median, order)).collect(),
	);
	if pvalue {
		row.pvalue =
			continuous_p(&values[..values.len() - 1], median || kind != Kind::Number);
	}
	row
}

/// Each value's label, and how many records each group has of it.
fn category_counts(col: &Column, indices: &[Vec<usize>]) -> Vec<(String, Vec<u64>)> {
	let mut counts = BTreeMap::new();
	for (i, group) in indices.iter().enumerate() {
		for &row in group {
			let value = match &col.data {
				epi_data::ColumnData::Number(v) => v[row].map(|n| n.to_string()),
				_ => col.data.display(row),
			};
			if let (Some(value), Some(label)) = (value, col.label(row)) {
				counts.entry((label, value))
					.or_insert_with(|| (row, vec![0; indices.len()]))
					.1[i] += 1;
			}
		}
	}
	let mut counts: Vec<_> = counts.into_iter().collect();
	// Ordinary text and Yes/No keep their previous label order.
	if col.data.kind() == Kind::Number || col.text_order.is_some() {
		counts.sort_by(|(_, (a, _)), (_, (b, _))| {
			crate::values::compare(col, &key(&col.data, *a), &key(&col.data, *b))
		});
	}
	counts.into_iter().map(|((label, _), (_, counts))| (label, counts)).collect()
}

/// Add a variable's rows as n (%) of each value, with the percentage among
/// those not missing.
fn categorical(
	rows: &mut Vec<Row>,
	col: &Column,
	indices: &[Vec<usize>],
	missing: &[usize],
	pvalue: bool,
) {
	let counts = category_counts(col, indices);
	let mut header = Row::new(&col.name, &col.name, vec![String::new(); indices.len()]);
	if pvalue {
		let groups: Vec<_> =
			(0..indices.len() - 1).filter(|&i| indices[i].len() > missing[i]).collect();
		let counts: Vec<Vec<_>> = counts
			.iter()
			.map(|(_, row)| groups.iter().map(|&i| row[i]).collect())
			.collect();
		(header.pvalue, header.fisher_fallback) = categorical_p(&counts);
	}
	rows.push(header);
	for (label, counts) in counts {
		let cells = counts
			.iter()
			.enumerate()
			.map(|(i, &n)| {
				let denominator = indices[i].len() - missing[i];
				if denominator == 0 {
					return format!("{n} (NA)");
				}
				let percent = 100.0 * n as f64 / denominator as f64;
				format!("{n} ({percent:.1}%)")
			})
			.collect();
		rows.push(Row::new(&col.name, &label, cells));
	}
}

fn continuous(values: &[f64], kind: Kind, median: bool, order: DateOrder) -> String {
	if values.is_empty() {
		return "NA".into();
	}
	if kind == Kind::Number && !median {
		let stats = describe(values).expect("nonempty values");
		let sd = if values.len() == 1 {
			"NA".into()
		} else {
			format!("{:.2}", stats.std_dev)
		};
		return format!("{:.2} ({sd})", stats.mean);
	}
	let mut sorted = values.to_vec();
	sorted.sort_by(f64::total_cmp);
	let format = |p| {
		let n = percentile(&sorted, p);
		match kind {
			Kind::Date => order.write(Date { days: n.floor() as i32 }),
			Kind::DateTime => order.write_datetime(DateTime { seconds: n as i64 }),
			_ => format!("{n:.2}"),
		}
	};
	format!("{} [{}, {}]", format(0.5), format(0.25), format(0.75))
}

fn continuous_p(groups: &[Vec<f64>], ranks: bool) -> Option<f64> {
	let results = compare_without_post_hoc(groups)?;
	let p = if ranks {
		results.kruskal_wallis.p
	} else if groups.len() == 2 {
		results.t_tests?.1.p
	} else {
		results.anova.p
	};
	p.is_finite().then_some(p)
}

fn categorical_p(counts: &[Vec<u64>]) -> (Option<f64>, bool) {
	if counts.len() < 2 || counts[0].len() < 2 {
		return (None, false);
	}
	let numeric: Vec<_> =
		counts.iter().map(|row| row.iter().map(|&n| n as f64).collect()).collect();
	let pearson = mxn::pearson(&numeric);
	if pearson.min_expected < 5.0 {
		match mxn::fisher_exact(counts) {
			Some(p) => (Some(p), false),
			None => (Some(pearson.p), true),
		}
	} else {
		(Some(pearson.p), false)
	}
}

#[cfg(test)]
mod tests;
