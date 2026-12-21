//! Read clinic files before interpreting their headings or column types.

use std::path::Path;

use crate::{csv_reader::is_missing, excel, DataError};

pub(crate) type Cells = Vec<Option<String>>;
pub(crate) type Rows = Vec<(usize, Cells)>;

pub fn supported(path: &Path) -> bool {
	matches!(extension(path).as_str(), "csv" | "xls" | "xlsx")
}

fn extension(path: &Path) -> String {
	path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase()
}

pub(crate) fn read(path: &Path, sheet: Option<&str>) -> Result<Rows, DataError> {
	match extension(path).as_str() {
		"csv" => csv(path),
		"xls" | "xlsx" => excel::stack_rows(path, sheet),
		_ => Err(DataError::Format("choose CSV, XLS or XLSX files".into())),
	}
}

fn csv(path: &Path) -> Result<Rows, DataError> {
	let bytes = std::fs::read(path)?;
	let mut reader = csv::ReaderBuilder::new()
		.has_headers(false)
		.flexible(true)
		.trim(csv::Trim::All)
		.from_reader(bytes.as_slice());
	let mut rows = Vec::new();
	let mut record = csv::StringRecord::new();
	let (mut offset, mut line) = (0, 1);
	while reader.read_record(&mut record).map_err(|e| DataError::Csv(e.to_string()))? {
		let end = reader.position().byte() as usize;
		// The CSV reader advances over blank lines before reading a record.
		skip_blank_lines(&bytes[..end], &mut offset, &mut line, &mut rows);
		let cells = record.iter().map(|s| (!is_missing(s)).then(|| s.to_owned())).collect();
		rows.push((line, cells));
		line += bytes[offset..end].iter().filter(|&&b| b == b'\n').count();
		offset = end;
		if bytes.get(offset) == Some(&b'\n')
			&& bytes.get(offset.wrapping_sub(1)) == Some(&b'\r')
		{
			offset += 1;
			line += 1;
		}
	}
	skip_blank_lines(&bytes, &mut offset, &mut line, &mut rows);
	Ok(rows)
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
	pub names: Vec<String>,
	pub rows: Vec<(usize, Vec<Option<String>>, bool)>,
	pub empty_rows: usize,
	pub empty_columns: usize,
	pub title_rows: usize,
	pub repeated_headings: usize,
}

pub fn normalize(name: &str) -> String {
	name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn heading_score(cells: &Cells, expected: &[String]) -> usize {
	cells.iter().flatten().filter(|s| expected.contains(&normalize(s))).count()
}

fn heading_index(rows: &Rows, expected: &[String]) -> Option<usize> {
	let candidates = rows
		.iter()
		.enumerate()
		.filter(|(_, (_, cells))| cells.iter().flatten().next().is_some());
	let best = candidates.clone().max_by_key(|(i, (_, cells))| {
		(heading_score(cells, expected), std::cmp::Reverse(*i))
	});
	let (index, (_, chosen)) = best?;
	if heading_score(chosen, expected) > 0 {
		return Some(index);
	}
	// Without a known heading, allow a one-cell title above a wider heading.
	// Start at the first nonempty row and stop at the first wider row.
	let first_width = chosen.iter().flatten().count();
	if first_width == 1 {
		return Some(candidates
			.skip(1)
			.find(|(_, (_, cells))| cells.iter().flatten().count() > 1)
			.map_or(index, |(i, _)| i));
	}
	Some(index)
}

pub fn load(path: &Path, sheet: Option<&str>, expected: &[String]) -> Result<Input, DataError> {
	let rows = read(path, sheet)?;
	let empty_rows = rows.iter().filter(|(_, cells)| cells.iter().all(Option::is_none)).count();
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
	for (line, cells) in rows.into_iter().skip(head + 1) {
		if cells.iter().all(Option::is_none) {
			continue;
		}
		let extra =
			cells.iter().enumerate().any(|(i, c)| c.is_some() && !indexes.contains(&i));
		let values: Cells =
			indexes.iter().map(|&i| cells.get(i).cloned().flatten()).collect();
		if !extra
			&& values.iter().zip(&normalized).all(|(cell, name)| {
				cell.as_ref().is_some_and(|s| normalize(s) == *name)
			}) {
			repeated_headings += 1;
		} else {
			data.push((line, values, extra));
		}
	}
	Ok(Input { names, rows: data, empty_rows, empty_columns, title_rows, repeated_headings })
}
