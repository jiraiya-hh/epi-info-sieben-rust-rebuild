//! Read clinic files before interpreting their headings or column types.

use std::{collections::HashSet, path::Path};

use crate::{csv_reader::is_missing, excel, heading, letters, summary_rows, DataError};

pub type Cells = Vec<Option<String>>;
pub type Rows = Vec<(usize, Cells)>;

pub fn supported(path: &Path) -> bool {
	matches!(extension(path).as_str(), "csv" | "xls" | "xlsx")
}

fn extension(path: &Path) -> String {
	path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase()
}

/// A file as it stands, before its headings are looked for.
pub struct Raw {
	pub rows: Rows,
	/// The workbook's other sheets.
	pub other_sheets: Vec<String>,
	/// The file was not in UTF-8 ([`crate::letters`]).
	pub letters_guessed: bool,
}

pub fn read(path: &Path, sheet: Option<&str>) -> Result<Raw, DataError> {
	match extension(path).as_str() {
		"csv" => {
			let (bytes, letters_guessed) = letters::to_utf8(std::fs::read(path)?);
			let rows = csv_rows(&bytes, usize::MAX)?;
			Ok(Raw { rows, other_sheets: Vec::new(), letters_guessed })
		}
		"xls" | "xlsx" => {
			let (rows, other_sheets) = excel::stack_rows(path, sheet, usize::MAX)?;
			Ok(Raw { rows, other_sheets, letters_guessed: false })
		}
		_ => Err(DataError::Format("choose CSV, XLS or XLSX files".into())),
	}
}

/// The first `limit` rows, blank ones included, each with its line number.
pub(crate) fn csv_rows(bytes: &[u8], limit: usize) -> Result<Rows, DataError> {
	let mut reader = csv::ReaderBuilder::new()
		.has_headers(false)
		.flexible(true)
		.trim(csv::Trim::All)
		.from_reader(bytes);
	let mut rows = Vec::new();
	let mut record = csv::StringRecord::new();
	let (mut offset, mut line) = (0, 1);
	while rows.len() < limit
		&& reader.read_record(&mut record).map_err(|e| DataError::Csv(e.to_string()))?
	{
		let end = reader.position().byte() as usize;
		// The CSV reader advances over blank lines before reading a record.
		skip_blank_lines(&bytes[..end], &mut offset, &mut line, &mut rows);
		let cells = record.iter().map(|s| (!is_missing(s)).then(|| s.to_owned())).collect();
		rows.push((line, cells));
		line += line_breaks(&bytes[offset..end]);
		offset = end;
		if bytes.get(offset) == Some(&b'\n')
			&& bytes.get(offset.wrapping_sub(1)) == Some(&b'\r')
		{
			offset += 1;
		}
	}
	skip_blank_lines(bytes, &mut offset, &mut line, &mut rows);
	rows.truncate(limit);
	Ok(rows)
}

/// Where line `line` (from 1) starts, in bytes.
pub(crate) fn line_start(bytes: &[u8], line: usize) -> usize {
	let ends = bytes.iter().enumerate().filter(|&(i, ch)| {
		*ch == b'\n' || (*ch == b'\r' && bytes.get(i + 1) != Some(&b'\n'))
	});
	match line {
		0 | 1 => 0,
		_ => ends.map(|(i, _)| i + 1).nth(line - 2).unwrap_or(bytes.len()),
	}
}

fn line_breaks(bytes: &[u8]) -> usize {
	bytes.iter()
		.enumerate()
		.filter(|&(i, ch)| {
			*ch == b'\n' || (*ch == b'\r' && bytes.get(i + 1) != Some(&b'\n'))
		})
		.count()
}

fn skip_blank_lines(bytes: &[u8], offset: &mut usize, line: &mut usize, rows: &mut Rows) {
	while let Some(&ch) = bytes.get(*offset) {
		let width = match ch {
			b'\r' if bytes.get(*offset + 1) == Some(&b'\n') => 2,
			b'\r' | b'\n' => 1,
			_ => break,
		};
		rows.push((*line, Vec::new()));
		*offset += width;
		*line += 1;
	}
}

pub struct Input {
	/// Other sheets of the workbook, when none was named.
	pub other_sheets: Vec<String>,
	/// The file was not in UTF-8.
	pub letters_guessed: bool,
	pub names: Vec<String>,
	pub rows: Vec<(usize, Cells, Vec<String>)>,
	pub empty_rows: usize,
	pub empty_columns: usize,
	pub title_rows: usize,
	pub repeated_headings: usize,
	/// Totals and remarks under the table, each as a line to show.
	pub left_out: Vec<String>,
}

pub fn normalize(name: &str) -> String {
	name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn heading_score(cells: &Cells, expected: &HashSet<&str>) -> usize {
	cells.iter().flatten().filter(|s| expected.contains(normalize(s).as_str())).count()
}

fn heading_index(rows: &Rows, expected: &[String]) -> Option<usize> {
	let expected: HashSet<_> = expected.iter().map(String::as_str).collect();
	let candidates = rows
		.iter()
		.enumerate()
		.filter(|(_, (_, cells))| cells.iter().flatten().next().is_some());
	let best = candidates.clone().max_by_key(|(i, (_, cells))| {
		(heading_score(cells, &expected), std::cmp::Reverse(*i))
	});
	let (index, (_, chosen)) = best?;
	if heading_score(chosen, &expected) > 0 {
		return Some(index);
	}
	let top: Vec<_> =
		rows.iter().take(heading::ENOUGH).map(|(_, cells)| cells.clone()).collect();
	if let Some(found) = heading::looks_like_headings(&top) {
		return Some(found);
	}
	// Without a known heading, allow a one-cell title above a wider heading.
	// Start at the first nonempty row and stop at the first wider row.
	let first_width = chosen.iter().flatten().count();
	if first_width == 1 {
		return Some(candidates
			.skip(1)
			.find(|(_, (_, cells))| {
				cells.iter().flatten().count() > 1
					&& cells.iter().flatten().all(|cell| {
						crate::csv_reader::infer(vec![Some(cell.clone())])
							.kind() == crate::Kind::Text
					})
			})
			.map_or(index, |(i, _)| i));
	}
	Some(index)
}

pub fn likely_headings(rows: &Rows) -> Vec<String> {
	heading_index(rows, &[]).map_or_else(Vec::new, |i| {
		rows[i].1.iter().flatten().map(|s| normalize(s)).collect()
	})
}

/// A row is empty when every cell is missing.
pub fn is_empty_row(mut missing: impl Iterator<Item = bool>) -> bool {
	missing.all(std::convert::identity)
}

/// The data rows of a sheet under its heading row (`expected` are the headings
/// of the files before it). Empty rows, titles, repeated headings and totals are
/// left out and counted or named; cells under no heading are kept as `extra`.
pub fn prepare(rows: Rows, expected: &[String]) -> Result<Input, DataError> {
	let empty_rows = rows
		.iter()
		.filter(|(_, cells)| is_empty_row(cells.iter().map(Option::is_none)))
		.count();
	let head = heading_index(&rows, expected)
		.ok_or_else(|| DataError::Format("no heading row was found".into()))?;
	let (_, headings) = &rows[head];
	let title_rows =
		rows[..head].iter().filter(|(_, cells)| cells.iter().any(Option::is_some)).count();
	let mut names = Vec::new();
	let mut indexes = Vec::new();
	let mut normalized = Vec::new();
	for (index, name) in headings.iter().enumerate() {
		let Some(name) = name else { continue };
		let key = normalize(name);
		if normalized.contains(&key) {
			return Err(DataError::Format(format!(
				"the heading {name:?} appears twice"
			)));
		}
		normalized.push(key);
		names.push(name.split_whitespace().collect::<Vec<_>>().join(" "));
		indexes.push(index);
	}
	let width = rows[head..].iter().map(|(_, cells)| cells.len()).max().unwrap_or(0);
	let empty_columns = (0..width)
		.filter(|&i| {
			rows[head..]
				.iter()
				.all(|(_, cells)| cells.get(i).is_none_or(Option::is_none))
		})
		.count();
	let mut repeated_headings = 0;
	let mut data = Vec::new();
	let mut after_gap = false;
	for (line, cells) in rows.into_iter().skip(head + 1) {
		let Some(first) = cells.iter().flatten().next().cloned() else {
			after_gap = true;
			continue;
		};
		let extra: Vec<_> = cells
			.iter()
			.enumerate()
			.filter_map(|(i, cell)| {
				cell.as_ref()
					.filter(|_| !indexes.contains(&i))
					.map(|cell| format!("column {} = {cell:?}", i + 1))
			})
			.collect();
		let values: Cells =
			indexes.iter().map(|&i| cells.get(i).cloned().flatten()).collect();
		if extra.is_empty()
			&& values.iter().zip(&normalized).all(|(cell, name)| {
				cell.as_ref().is_some_and(|s| normalize(s) == *name)
			}) {
			repeated_headings += 1;
		} else {
			data.push(summary_rows::Row { line, values, extra, first, after_gap });
		}
		after_gap = false;
	}
	let (data, left_out) = summary_rows::take_out(data);
	Ok(Input {
		other_sheets: Vec::new(),
		letters_guessed: false,
		names,
		rows: data.into_iter().map(|r| (r.line, r.values, r.extra)).collect(),
		empty_rows,
		empty_columns,
		title_rows,
		repeated_headings,
		left_out,
	})
}
