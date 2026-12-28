//! CORRELATE: every pair of the variables, each on its own complete records.

use epi_data::{ColumnData, Dataset};
use epi_stats::correlation::{pair, Pair};

pub(crate) struct Row {
	pub label: String,
	pub pair: Pair,
}

/// A variable by the name it has in the data, and its values.
pub(crate) struct Numbers<'a> {
	name: &'a str,
	values: &'a [Option<f64>],
}

pub(crate) fn numbers<'a>(data: &'a Dataset, name: &str) -> Result<Numbers<'a>, String> {
	let column = data.column(name).ok_or_else(|| format!("No such variable: {name}"))?;
	match &column.data {
		ColumnData::Number(values) => Ok(Numbers { name: &column.name, values }),
		_ => Err(format!(
			"{} is not a number. Use MEANS or T-Test to compare groups, \
			 or TABLES for two Yes/No variables.",
			column.name
		)),
	}
}

pub(crate) fn row(a: &Numbers, b: &Numbers) -> Row {
	let both = a.values.iter().zip(b.values).filter_map(|(&x, &y)| x.zip(y));
	let (x, y): (Vec<_>, Vec<_>) = both.unzip();
	Row { label: format!("{} / {}", a.name, b.name), pair: pair(&x, &y) }
}
