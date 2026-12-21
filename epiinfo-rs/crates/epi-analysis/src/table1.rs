//! Unweighted Table 1 summaries of selected records.

use crate::values::{key, Key};
use epi_data::{Column, Dataset, Date, DateOrder, DateTime, Kind};
use epi_stats::means::{describe, percentile};
use std::collections::BTreeMap;

#[derive(Debug)]
pub struct Table1 {
	pub columns: Vec<String>,
	pub rows: Vec<Row>,
}

#[derive(Debug)]
pub struct Row {
	pub variable: String,
	pub label: String,
	pub cells: Vec<String>,
}

impl Row {
	fn new(variable: &str, label: &str, cells: Vec<String>) -> Self {
		Self { variable: variable.into(), label: label.into(), cells }
	}
}

pub fn summarize(
	data: &Dataset,
	vars: &[String],
	by: Option<&str>,
	median: bool,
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
		sorted.sort_by(|a, b| a.0.cmp(&b.0));
		for rows in sorted.chunk_by(|a, b| a.0.cmp(&b.0).is_eq()) {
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
	for name in vars {
		let col = column(name)?;
		let missing: Vec<_> = indices
			.iter()
			.map(|group| group.iter().filter(|&&row| col.data.is_missing(row)).count())
			.collect();
		match col.data.kind() {
			Kind::Text | Kind::YesNo => categorical(&mut rows, col, &indices, &missing),
			kind => {
				let cells = indices
					.iter()
					.map(|group| {
						let values = group
							.iter()
							.filter_map(|&row| {
								match key(&col.data, row) {
									Key::Num(n) => Some(n),
									_ => None,
								}
							})
							.collect();
						continuous(values, kind, median, order)
					})
					.collect();
				rows.push(Row::new(&col.name, &col.name, cells));
			}
		}
		if missing.iter().any(|&n| n > 0) {
			rows.push(Row::new(
				&col.name,
				"Missing",
				missing.iter().map(usize::to_string).collect(),
			));
		}
	}
	Ok(Table1 { columns, rows })
}

fn categorical(rows: &mut Vec<Row>, col: &Column, indices: &[Vec<usize>], missing: &[usize]) {
	let mut counts = BTreeMap::new();
	for (i, group) in indices.iter().enumerate() {
		for &row in group {
			if let Some(label) = col.label(row) {
				counts.entry(label).or_insert_with(|| vec![0; indices.len()])[i] +=
					1;
			}
		}
	}
	rows.push(Row::new(&col.name, &col.name, vec![String::new(); indices.len()]));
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

fn continuous(mut values: Vec<f64>, kind: Kind, median: bool, order: DateOrder) -> String {
	if values.is_empty() {
		return "NA".into();
	}
	if kind == Kind::Number && !median {
		let stats = describe(&values).expect("nonempty values");
		let sd = if values.len() == 1 {
			"NA".into()
		} else {
			format!("{:.2}", stats.std_dev)
		};
		return format!("{:.2} ({sd})", stats.mean);
	}
	values.sort_by(f64::total_cmp);
	let format = |p| {
		let n = percentile(&values, p);
		match kind {
			Kind::Date => order.write(Date { days: n.floor() as i32 }),
			Kind::DateTime => order.write_datetime(DateTime { seconds: n as i64 }),
			_ => format!("{n:.2}"),
		}
	};
	format!("{} [{}, {}]", format(0.5), format(0.25), format(0.75))
}

#[cfg(test)]
mod tests;
