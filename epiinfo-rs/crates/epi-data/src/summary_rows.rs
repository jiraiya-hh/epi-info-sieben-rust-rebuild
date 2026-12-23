//! Rows people write under a table that are not records: totals and remarks.
//!
//! A total read as a record counts every case twice, so these rows are left
//! out when files are combined. Each one is reported with its row number.

use crate::{csv_reader, stack_input::Cells, ColumnData, Dataset, Kind};

/// A row below the headings, before it is known to be a record.
pub(crate) struct Row {
	pub line: usize,
	pub values: Cells,
	pub extra: Vec<String>,
	/// The row's first filled cell, with or without a heading above it.
	pub first: String,
	/// An empty row comes just before it.
	pub after_gap: bool,
}

/// Split off the totals and remarks; the second list says what they were.
pub(crate) fn take_out(mut rows: Vec<Row>) -> (Vec<Row>, Vec<String>) {
	let mut left_out = Vec::new();
	let mut say = |row: &Row, what: &str| {
		let cells: Vec<_> =
			row.values.iter().flatten().chain(&row.extra).map(String::as_str).collect();
		left_out.push((
			row.line,
			format!("row {}: {what} left out ({})", row.line, cells.join(" | ")),
		));
	};
	// remarks can only be under the last record
	let mut end = rows.len();
	while end > 0 && (is_remark(&rows, end - 1) || is_total(&rows[end - 1].first)) {
		end -= 1;
	}
	for row in rows.drain(end..) {
		say(&row, if is_total(&row.first) { "total" } else { "remark" });
	}
	// subtotals can be anywhere
	rows.retain(|row| {
		let total = is_total(&row.first);
		if total {
			say(row, "total");
		}
		!total
	});
	if is_unnamed_total(&rows) {
		if let Some(row) = rows.pop() {
			say(&row, "total (the sum of the rows above)");
		}
	}
	left_out.sort();
	(rows, left_out.into_iter().map(|(_, note)| note).collect())
}

/// "Total", "Grand total:", "Sub-total (March)", "Total cases"… Only the
/// first filled cell counts: a village called Total in a full record is not one.
fn is_total(first: &str) -> bool {
	let lower = first.to_lowercase();
	if lower.starts_with("စုစုပေါင်း") {
		return true;
	}
	let words: Vec<_> =
		lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
	matches!(
		words.as_slice(),
		["total" | "totals" | "subtotal" | "totales" | "totaux" | "totais", ..]
			| ["grand" | "sub" | "sous", "total", ..]
			| ["sum"]
	)
}

/// "Prepared by: …" or a lone text cell set apart from the table. A lone cell
/// straight under the records may be a person with nothing else filled in.
fn is_remark(rows: &[Row], index: usize) -> bool {
	let is_text = |row: &Row| {
		row.values.len() > 2
			&& csv_reader::infer(vec![Some(row.first.clone())]).kind() == Kind::Text
	};
	let filled = |row: &Row| row.values.iter().flatten().count() + row.extra.len();
	let row = &rows[index];
	if is_text(row) && filled(row) <= 2 && row.first.contains(':') {
		return true;
	}
	// lone cells one under another, up to an empty row or a total
	for i in (0..=index).rev() {
		if !is_text(&rows[i]) || filled(&rows[i]) != 1 {
			return false;
		}
		if rows[i].after_gap || i > 0 && is_total(&rows[i - 1].first) {
			return true;
		}
	}
	false
}

/// A last row without a name: its first column is empty, and every number in
/// it is the sum of at least two numbers above.
fn is_unnamed_total(rows: &[Row]) -> bool {
	let Some((last, above)) = rows.split_last() else { return false };
	if last.values.first().is_none_or(Option::is_some) || !last.extra.is_empty() {
		return false;
	}
	let mut sums = last.values.iter().enumerate().filter(|(_, v)| v.is_some()).peekable();
	sums.peek().is_some()
		&& sums.all(|(i, value)| {
			let cells = above.iter().map(|r| r.values[i].clone()).collect();
			let (ColumnData::Number(parts), Some(sum)) =
				(csv_reader::infer(cells), number(value.as_deref()))
			else {
				return false;
			};
			is_sum(&parts, sum)
		})
}

fn is_sum(parts: &[Option<f64>], sum: f64) -> bool {
	let total: f64 = parts.iter().flatten().sum();
	parts.iter().flatten().count() > 1 && sum != 0.0 && (total - sum).abs() <= 1e-9 * sum.abs()
}

/// A record of a file read whole that looks like a total.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suspect {
	/// The record, from 0.
	pub row: usize,
	/// The column that says "Total"; `None` for sums without a name.
	pub column: Option<usize>,
}

/// The records that look like totals, by the same rules as [`take_out`].
pub fn totals_in(data: &Dataset) -> Vec<Suspect> {
	let columns = &data.columns;
	let mut found: Vec<_> = (0..data.rows())
		.filter_map(|row| {
			let column = columns.iter().position(|c| !c.data.is_missing(row))?;
			let ColumnData::Text(cells) = &columns[column].data else { return None };
			is_total(cells[row].as_deref()?)
				.then_some(Suspect { row, column: Some(column) })
		})
		.collect();
	let Some(last) = data.rows().checked_sub(1) else { return found };
	let mut filled = columns.iter().filter(|c| !c.data.is_missing(last)).peekable();
	if columns[0].data.is_missing(last)
		&& filled.peek().is_some()
		&& filled.all(|c| {
			matches!(&c.data, ColumnData::Number(v)
				if v[last].is_some_and(|sum| is_sum(&v[..last], sum)))
		}) {
		found.push(Suspect { row: last, column: None });
	}
	found
}

fn number(cell: Option<&str>) -> Option<f64> {
	cell?.parse().ok()
}

#[cfg(test)]
mod tests {
	use super::is_total;

	#[test]
	fn total_words() {
		for yes in [
			"Total",
			"TOTAL:",
			"Grand Total",
			"Sub-total (March)",
			"Subtotal",
			"Total cases",
			"Sous-total",
			"Sum",
			"စုစုပေါင်း လူနာ",
		] {
			assert!(is_total(yes), "{yes}");
		}
		for no in [
			"",
			"Totalan village",
			"Summer",
			"Sum Aung",
			"Grand Lake",
			"Daw Total",
			"7",
		] {
			assert!(!is_total(no), "{no}");
		}
	}
}
