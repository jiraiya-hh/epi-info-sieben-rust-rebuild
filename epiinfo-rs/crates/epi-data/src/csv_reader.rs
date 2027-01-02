//! Read a CSV file (with a header row) into a [`Dataset`].
//!
//! Each column's kind is detected from its non-missing values, in this order:
//! yes/no (only Yes/No/True/False/Y/N, any case), number, date-time (dates
//! with a time of day), date, otherwise text. A column of 05/02/2026 dates is
//! read one way throughout ([`crate::date::written_order`]). 1/0 columns stay numbers. Missing: an empty cell, `NA`, `.` or `(.)`.

use crate::{letters, Column, ColumnData, DataError, Dataset, Date, DateNote};
use std::io::Read;
use std::path::Path;

pub fn read_csv_path(path: &Path) -> Result<Dataset, DataError> {
	let decoded = || -> Result<_, DataError> { Ok(letters::to_utf8(std::fs::read(path)?)) };
	if letters::file_marked(path)? {
		return read_csv(decoded()?.0.as_slice());
	}
	// The whole file is looked at again only if the reader stopped.
	let stopped = match read_csv(std::fs::File::open(path)?) {
		Err(e @ (DataError::Csv(_) | DataError::Format(_))) => e,
		other => return other,
	};
	let (text, guessed) = decoded()?;
	if !guessed {
		return Err(stopped);
	}
	let mut data = read_csv(text.as_slice())?;
	letters::mark(&mut data);
	Ok(data)
}

pub fn read_csv(reader: impl Read) -> Result<Dataset, DataError> {
	let mut rdr =
		csv::ReaderBuilder::new().flexible(false).trim(csv::Trim::All).from_reader(reader);
	let headers: Vec<String> = rdr
		.headers()
		.map_err(|e| letters::csv_error(&e))?
		.iter()
		.map(str::to_string)
		.collect();
	if headers.is_empty() {
		return Err(DataError::Format("the file has no header row".into()));
	}
	// Keep each raw column in a contiguous buffer until its type is known.
	let mut raw = vec![csv::StringRecord::new(); headers.len()];
	let mut row = csv::StringRecord::new();
	while rdr.read_record(&mut row).map_err(|e| letters::csv_error(&e))? {
		for (col, cell) in raw.iter_mut().zip(row.iter()) {
			col.push_field(if is_missing(cell) { "" } else { cell });
		}
	}
	let columns = headers
		.into_iter()
		.zip(raw)
		.enumerate()
		.map(|(i, (name, col))| {
			let values = col.iter().map(|s| (!s.is_empty()).then_some(s));
			let (data, dates) = infer_typed(values.clone());
			let data = data.unwrap_or_else(|| {
				ColumnData::Text(values.map(|v| v.map(str::to_owned)).collect())
			});
			Column { dates, ..Column::new(unique_name(&name, i), data) }
		})
		.collect();
	Ok(Dataset { columns })
}

fn unique_name(name: &str, i: usize) -> String {
	if name.is_empty() {
		format!("Column{}", i + 1)
	} else {
		name.to_string()
	}
}

pub(crate) fn is_missing(s: &str) -> bool {
	matches!(s, "" | "NA" | "." | "(.)")
}

/// Yes and no words accepted when reading text data.
pub fn yes_no(s: &str) -> Option<bool> {
	match s.to_ascii_lowercase().as_str() {
		"yes" | "true" | "y" => Some(true),
		"no" | "false" | "n" => Some(false),
		_ => None,
	}
}

/// Pick the column's kind from its values.
pub fn infer(values: Vec<Option<String>>) -> ColumnData {
	infer_column("", values).data
}

/// [`infer`], with the note about how its dates were read.
pub fn infer_column(name: impl Into<String>, values: Vec<Option<String>>) -> Column {
	let (typed, dates) = infer_typed(values.iter().map(Option::as_deref));
	Column { dates, ..Column::new(name, typed.unwrap_or(ColumnData::Text(values))) }
}

fn infer_typed<'a>(
	values: impl Iterator<Item = Option<&'a str>> + Clone,
) -> (Option<ColumnData>, Option<DateNote>) {
	if let Some(data) = infer_plain(values.clone()) {
		return (Some(data), None);
	}
	let present = || values.clone().flatten();
	let is_date = |v: &str| {
		Date::parse(v).is_some() || crate::DateOrder::DayMonthYear.parse(v).is_some()
	};
	if present().next().is_none() {
		return (None, None);
	}
	if !present().all(is_date) {
		return (None, crate::date::unread_dates(present()));
	}
	let (order, note) = crate::date::written_order(present(), crate::date::typing());
	let Some(order) = order else { return (None, note) };
	let times = || values.clone().map(|v| v.map(|v| order.parse_time(v)));
	let timed = times().flatten().all(|t| t.is_some())
		&& times().flatten().flatten().any(|t| t.time() != (0, 0, 0));
	let data = if timed {
		ColumnData::DateTime(times().map(Option::flatten).collect())
	} else {
		ColumnData::Date(values.map(|v| v.and_then(|v| order.parse(v))).collect())
	};
	(Some(data), note)
}

/// Yes/no and numbers.
fn infer_plain<'a>(values: impl Iterator<Item = Option<&'a str>> + Clone) -> Option<ColumnData> {
	let present = || values.clone().flatten();
	present().next()?;
	if present().all(|s| yes_no(s).is_some()) {
		return Some(ColumnData::YesNo(values.map(|v| v.and_then(yes_no)).collect()));
	}
	// Preserve the original spelling of IDs such as 007.
	let number = |s: &str| {
		let digits = s.trim().trim_start_matches(['-', '+']).as_bytes();
		if digits.first() == Some(&b'0') && digits.get(1).is_some_and(u8::is_ascii_digit) {
			return None;
		}
		s.parse::<f64>().ok().filter(|v| v.is_finite())
	};
	let numbers: Option<Vec<_>> = values
		.clone()
		.map(|v| match v {
			None => Some(None),
			Some(s) => number(s).map(Some),
		})
		.collect();
	numbers.map(ColumnData::Number)
}
