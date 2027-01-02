//! Which row of a CSV or Excel file holds the headings.
//!
//! Field files often have a title, a clinic name or a legend above the table.
//! Nothing here skips a row by itself: [`top`] suggests a row, and the person
//! (or the program, with `HEADER=13`) decides.

use crate::{csv_reader, excel, letters, stack_input, Column, DataError, Dataset, Kind};
use std::path::Path;

/// How far down to look for the headings, and how many rows below them to
/// compare with.
const LOOK: usize = 50;
const BELOW: usize = 100;
pub(crate) const ENOUGH: usize = LOOK + BELOW;

/// The first rows of a file, as text; row 1 is `rows[0]`.
#[derive(Debug, Clone, Default)]
pub struct Top {
	pub rows: Vec<stack_input::Cells>,
	/// The row a plain READ takes as headings: the first that is not empty.
	pub first: usize,
	/// The row that looks most like the headings (often the same).
	pub likely: usize,
}

impl Top {
	/// The headings in row `row`, for the person to check.
	pub fn names(&self, row: usize) -> Vec<String> {
		row.checked_sub(1)
			.and_then(|i| self.rows.get(i))
			.map_or_else(Vec::new, |cells| cells.iter().flatten().cloned().collect())
	}
}

fn extension(path: &Path) -> String {
	path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

/// Can the headings of this kind of file be in a chosen row?
pub fn has_rows(path: &Path) -> bool {
	matches!(extension(path).as_str(), "csv" | "txt" | "xlsx" | "xls" | "xlsb" | "xlsm" | "ods")
}

/// The first rows of a CSV or Excel file. `None` for other files, and for a
/// file with nothing in its first rows.
pub fn top(path: &Path, sheet: Option<&str>) -> Result<Option<Top>, DataError> {
	if !has_rows(path) {
		return Ok(None);
	}
	let rows = if matches!(extension(path).as_str(), "csv" | "txt") {
		stack_input::csv_rows(&letters::to_utf8(std::fs::read(path)?).0, ENOUGH)?
	} else {
		excel::stack_rows(path, sheet, ENOUGH)?.0
	};
	let rows: Vec<_> = rows.into_iter().map(|(_, cells)| cells).collect();
	let Some(first) = rows.iter().position(|cells| filled(cells) > 0) else {
		return Ok(None);
	};
	let likely = likely(&rows, first);
	Ok(Some(Top { rows, first: first + 1, likely: likely + 1 }))
}

fn filled(cells: &stack_input::Cells) -> usize {
	cells.iter().flatten().count()
}

/// The first row that looks like headings, or else the first row.
fn likely(rows: &[stack_input::Cells], first: usize) -> usize {
	looks_like_headings(rows).unwrap_or(first)
}

/// The first row that names nearly every column below it in words, with
/// numbers, dates or yes/no in at least one of them. A title such as
/// "Report month | March" names too few; a record is not all words.
pub(crate) fn looks_like_headings(rows: &[stack_input::Cells]) -> Option<usize> {
	(0..rows.len().min(LOOK)).find(|&i| {
		let below = &rows[i + 1..rows.len().min(i + 1 + BELOW)];
		let names = filled(&rows[i]);
		names > 0
			&& names * 5 >= columns_used(below) * 4
			&& rows[i].iter().flatten().all(|cell| kind([Some(cell)]) == Kind::Text)
			&& (0..rows[i].len()).any(|j| {
				let column = below.iter().map(|r| r.get(j)?.as_ref());
				column.clone().flatten().next().is_some()
					&& kind(column) != Kind::Text
			})
	})
}

fn columns_used(rows: &[stack_input::Cells]) -> usize {
	let width = rows.iter().map(Vec::len).max().unwrap_or(0);
	(0..width).filter(|&j| rows.iter().any(|r| r.get(j).is_some_and(Option::is_some))).count()
}

fn kind<'a>(cells: impl IntoIterator<Item = Option<&'a String>>) -> Kind {
	csv_reader::infer(cells.into_iter().map(|c| c.cloned()).collect()).kind()
}

/// Open a CSV or Excel file whose headings are in row `row` (as the
/// spreadsheet numbers them), leaving out the rows above.
pub fn open_from(path: &Path, sheet: Option<&str>, row: usize) -> Result<Dataset, DataError> {
	let data = match extension(path).as_str() {
		"csv" | "txt" => {
			let (bytes, guessed) = letters::to_utf8(std::fs::read(path)?);
			let start = csv_start(&bytes, row)?;
			let mut data = csv_reader::read_csv(&bytes[start..]).map_err(|e| {
				DataError::Format(format!("{e} (counting from row {row})"))
			})?;
			if guessed {
				letters::mark(&mut data);
			}
			data
		}
		_ if has_rows(path) => excel::read_sheet_from(path, sheet, Some(row))?,
		_ => return Err(DataError::Format("HEADER= is for CSV and Excel files".into())),
	};
	Ok(name_repeats(data))
}

/// Where row `row` of a CSV file starts, in bytes. Rows are counted as a
/// spreadsheet shows them, so a quoted line break does not start a new one.
fn csv_start(bytes: &[u8], row: usize) -> Result<usize, DataError> {
	let rows = stack_input::csv_rows(bytes, row)?;
	let cells = row.checked_sub(1).and_then(|i| rows.get(i));
	let (line, _) = usable(cells, row, |(_, cells)| filled(cells) > 0)?;
	Ok(stack_input::line_start(bytes, *line))
}

/// The heading row, or why it cannot be one.
pub(crate) fn usable<T>(
	cells: Option<T>,
	row: usize,
	has_text: impl Fn(&T) -> bool,
) -> Result<T, DataError> {
	cells.filter(|c| has_text(c)).ok_or_else(|| {
		DataError::Format(format!("row {row} is empty, so it cannot hold the headings"))
	})
}

/// A heading on one line: a line break inside the cell becomes a space, so the
/// name can be typed and fits in a command and in a table.
pub fn one_line(name: &str) -> String {
	if name.contains(['\n', '\r']) {
		name.split_whitespace().collect::<Vec<_>>().join(" ")
	} else {
		name.to_string()
	}
}

/// Put each heading on one line, and give a repeated one its own name (Type, Type_2, Type_3). Columns are
/// found by name, so without this every one would show the first one's values.
pub(crate) fn name_repeats(mut data: Dataset) -> Dataset {
	for column in &mut data.columns {
		column.name = one_line(&column.name);
	}
	let mut used: std::collections::HashSet<String> =
		data.columns.iter().map(|c| c.name.to_lowercase()).collect();
	let mut seen = std::collections::HashSet::new();
	for column in &mut data.columns {
		if seen.insert(column.name.to_lowercase()) {
			continue;
		}
		let heading = column.name.clone();
		column.name = (2..)
			.map(|n| format!("{heading}_{n}"))
			.find(|name| used.insert(name.to_lowercase()))
			.expect("a free number");
		seen.insert(column.name.to_lowercase());
		column.repeats = Some(heading);
	}
	data
}

/// What to tell the person about headings used more than once.
pub(crate) fn repeat_notes(columns: &[Column]) -> Vec<String> {
	let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
	for column in columns {
		let Some(heading) = &column.repeats else { continue };
		match groups.iter_mut().find(|(h, _)| h.eq_ignore_ascii_case(heading)) {
			Some((_, names)) => names.push(&column.name),
			None => groups.push((heading, vec![&column.name])),
		}
	}
	groups.iter()
		.map(|(heading, names)| {
			format!(
				"The heading {heading} is used {} times; after the first: {}.",
				names.len() + 1,
				names.join(", ")
			)
		})
		.collect()
}
