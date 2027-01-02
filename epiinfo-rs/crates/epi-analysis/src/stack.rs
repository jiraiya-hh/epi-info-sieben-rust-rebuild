//! Row-wise input from an ordered set of clinic files.

use std::path::{Path, PathBuf};

use epi_data::stack_input::{self, normalize, Input};
use epi_data::{csv_reader::infer, date, Dataset, Date, DateNote, Kind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Problems {
	#[default]
	Out,
	In,
	Stop,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StackSpec {
	pub files: Vec<(String, Option<String>)>,
	pub source: Option<String>,
	pub fill: bool,
	pub problems: Problems,
}

#[derive(Debug, Clone)]
pub struct FileCheck {
	pub file: String,
	pub records: usize,
	pub notes: Vec<String>,
	pub differences: Vec<String>,
	/// How dates written 05/02/2026 were read, by column.
	pub dates: Vec<(String, DateNote)>,
}

pub struct StackResult {
	pub data: Dataset,
	pub problems: Dataset,
	pub files: Vec<FileCheck>,
}

fn file_name(path: &Path) -> String {
	path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

fn expand(path: PathBuf) -> Result<Vec<PathBuf>, String> {
	let name = file_name(&path);
	if !name.contains(['*', '?']) {
		return Ok(vec![path]);
	}
	let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
	let scan_error = |e| format!("Could not list {}: {e}", dir.display());
	let mut matches = Vec::new();
	for entry in std::fs::read_dir(dir).map_err(scan_error)? {
		let entry = entry.map_err(scan_error)?;
		if entry.path().is_file() && wildcard(&name, &entry.file_name().to_string_lossy()) {
			matches.push(entry.path());
		}
	}
	matches.sort();
	if matches.is_empty() {
		return Err(format!("No files match {}", path.display()));
	}
	Ok(matches)
}

/// Whether `file` is one of the files a READ pattern (clinic_*.xlsx) takes.
pub fn pattern_takes(pattern: &Path, file: &Path) -> bool {
	let name = file_name(pattern);
	name.contains(['*', '?'])
		&& pattern.parent() == file.parent()
		&& wildcard(&name, &file_name(file))
}

fn wildcard(pattern: &str, name: &str) -> bool {
	let name: Vec<_> = name.chars().collect();
	let mut matched = vec![false; name.len() + 1];
	matched[0] = true;
	for p in pattern.chars() {
		if p == '*' {
			for i in 1..matched.len() {
				matched[i] |= matched[i - 1];
			}
		} else {
			for (i, &ch) in name.iter().enumerate().rev() {
				matched[i + 1] = matched[i] && (p == '?' || p == ch);
			}
			matched[0] = false;
		}
	}
	matched[name.len()]
}

/// Each file decides for itself which way round its dates are written; they
/// then become YYYY-MM-DD, so files of both kinds combine correctly.
fn settle_dates(input: &mut Input) -> Vec<(String, DateNote)> {
	let mut notes = Vec::new();
	for (i, name) in input.names.iter().enumerate() {
		let is_date = |s: &&str| {
			Date::parse(s).is_some() || date::DateOrder::DayMonthYear.parse(s).is_some()
		};
		let cells = || input.rows.iter().filter_map(|(_, cells, _)| cells[i].as_deref());
		// a remark that happens to be a date stays as it is
		if cells().filter(is_date).count() * 2 <= cells().count() {
			notes.extend(date::unread_dates(cells()).map(|note| (name.clone(), note)));
			continue;
		}
		let (order, note) = date::written_order(cells(), date::typing());
		notes.extend(note.map(|note| (name.clone(), note)));
		let Some(order) = order else { continue };
		for (_, cells, _) in &mut input.rows {
			let Some(cell) = cells[i].as_mut().filter(|s| s.contains('/')) else {
				continue;
			};
			let iso = if cell.trim().contains([' ', 'T']) {
				order.parse_time(cell).map(|t| t.to_string())
			} else {
				order.parse(cell).map(|d| d.to_string())
			};
			if let Some(iso) = iso {
				*cell = iso;
			}
		}
	}
	notes
}

/// The files' date notes, one line for the files that share it.
pub fn date_notes(files: &[FileCheck]) -> Vec<String> {
	type Shared<'a> = (&'a str, &'a DateNote, Vec<&'a str>);
	let mut lines: Vec<Shared> = Vec::new();
	for file in files {
		for (column, note) in &file.dates {
			let same = |a: &DateNote| {
				std::mem::discriminant(a) == std::mem::discriminant(note)
			};
			match lines.iter_mut().find(|(c, n, _)| c == column && same(n)) {
				Some((_, _, names)) => names.push(&file.file),
				None => lines.push((column, note, vec![&file.file])),
			}
		}
	}
	lines.into_iter()
		.map(|(column, note, names)| {
			let more = names.len().saturating_sub(3);
			let shown = names[..names.len() - more].join(", ");
			let more =
				if more > 0 { format!(" and {more} more") } else { String::new() };
			format!("{} Files: {shown}{more}.", note.text(column))
		})
		.collect()
}

type Schema = Vec<(String, Option<Kind>)>;

fn column_kind(input: &Input, column: usize) -> Option<Kind> {
	let mut counts = [0; 5];
	for (_, cells, extra) in &input.rows {
		if let Some(value) = cells[column].as_ref().filter(|_| extra.is_empty()) {
			let kind = infer(vec![Some(value.clone())]).kind();
			counts[kind as usize] += 1;
		}
	}
	let total = counts.iter().sum::<usize>();
	let kinds = [Kind::Number, Kind::Text, Kind::YesNo, Kind::Date, Kind::DateTime];
	if counts[Kind::DateTime as usize] > 0 {
		counts[Kind::DateTime as usize] += counts[Kind::Date as usize];
		counts[Kind::Date as usize] = 0;
	}
	kinds.into_iter().find(|&kind| counts[kind as usize] > total / 2)
}

fn compatible(a: Kind, b: Kind) -> bool {
	a == b || matches!((a, b), (Kind::Date, Kind::DateTime) | (Kind::DateTime, Kind::Date))
}

fn kind_name(kind: Kind) -> &'static str {
	match kind {
		Kind::Text => "text",
		Kind::Number => "number",
		Kind::YesNo => "yes/no",
		Kind::Date => "date",
		Kind::DateTime => "date and time",
	}
}

fn position(schema: &Schema, name: &str) -> Option<usize> {
	let key = normalize(name);
	schema.iter().position(|(heading, _)| normalize(heading) == key)
}

fn schema_for(input: &Input) -> Schema {
	input.names
		.iter()
		.enumerate()
		.map(|(i, name)| (name.clone(), column_kind(input, i)))
		.collect()
}

fn combined_schema(schemas: &[Schema], fill: bool) -> Schema {
	let mut union = Schema::new();
	for schema in schemas {
		for (name, kind) in schema {
			if let Some(i) = position(&union, name) {
				union[i].1 = combined_kind(union[i].1, *kind, fill);
			} else {
				union.push((name.clone(), *kind));
			}
		}
	}
	union
}

fn combined_kind(prior: Option<Kind>, next: Option<Kind>, fill: bool) -> Option<Kind> {
	match (prior, next) {
		(Some(a), Some(b)) if !compatible(a, b) && fill => Some(Kind::Text),
		(Some(Kind::Date), Some(Kind::DateTime)) => next,
		_ => prior.or(next),
	}
}

fn differences(file: &str, schema: &Schema, expected: &Schema, fill: bool) -> Vec<String> {
	let mut notes = Vec::new();
	for (name, kind) in expected {
		match position(schema, name) {
			None => notes.push(format!("{file} has no column {name}")),
			Some(i) => {
				if let (Some(actual), Some(expected)) = (schema[i].1, *kind) {
					if !compatible(actual, expected) {
						notes.push(format!(
							"{file} has {name} as {} (others: {}){}",
							kind_name(actual),
							kind_name(expected),
							if fill {
								"; the combined column uses text"
							} else {
								""
							}
						));
					}
				}
			}
		}
	}
	notes
}

struct StackPlan {
	files: Vec<(PathBuf, Input)>,
	dates: Vec<Vec<(String, DateNote)>>,
	schemas: Vec<Schema>,
	expected: Schema,
	columns: Schema,
}

fn load_inputs(spec: &StackSpec, base: &Path) -> Result<Vec<(PathBuf, Input)>, String> {
	let mut raw = Vec::new();
	let mut errors = Vec::new();
	for (path, sheet) in &spec.files {
		for path in expand(epi_data::resolve(base, path))? {
			match stack_input::read(&path, sheet.as_deref()) {
				Ok(mut read) => {
					if sheet.is_some() {
						read.other_sheets.clear();
					}
					raw.push((path, read));
				}
				Err(error) => errors.push(format!("{}: {error}", file_name(&path))),
			}
		}
	}
	let hints: Vec<_> =
		raw.iter().map(|(_, read)| stack_input::likely_headings(&read.rows)).collect();
	let mut inputs = Vec::new();
	for (i, (path, read)) in raw.into_iter().enumerate() {
		let expected: Vec<_> = hints
			.iter()
			.enumerate()
			.filter(|(j, _)| i != *j)
			.flat_map(|(_, names)| names.iter().cloned())
			.collect();
		let stack_input::Raw { rows, other_sheets, letters_guessed } = read;
		match stack_input::prepare(rows, &expected) {
			Ok(input) => inputs
				.push((path, Input { other_sheets, letters_guessed, ..input })),
			Err(error) => errors.push(format!("{}: {error}", file_name(&path))),
		}
	}
	if !errors.is_empty() {
		return Err(errors.join("; "));
	}
	if inputs.is_empty() {
		return Err("Choose at least one file".into());
	}
	Ok(inputs)
}

fn plan(spec: &StackSpec, base: &Path) -> Result<StackPlan, String> {
	let mut inputs = load_inputs(spec, base)?;
	let dates = inputs.iter_mut().map(|(_, input)| settle_dates(input)).collect();
	let schemas: Vec<_> = inputs.iter().map(|(_, input)| schema_for(input)).collect();
	let expected = combined_schema(&schemas, false);
	let mut names = combined_schema(&schemas, spec.fill);
	let reserved = spec
		.source
		.iter()
		.map(String::as_str)
		.chain((spec.problems == Problems::In).then_some("Problem"));
	for name in reserved {
		if position(&names, name).is_some() {
			return Err(format!(
				"The column {name} already exists. Choose a different name."
			));
		}
		names.push((name.to_owned(), Some(Kind::Text)));
	}
	Ok(StackPlan { files: inputs, dates, schemas, expected, columns: names })
}

/// A result saved among its own inputs counts every record twice. It has as
/// many records as all the others together.
fn note_earlier_result(files: &mut [FileCheck]) {
	let all: usize = files.iter().map(|f| f.records).sum();
	if files.len() < 3 {
		return;
	}
	for f in files.iter_mut().filter(|f| f.records > 0 && f.records * 2 == all) {
		f.notes.push(format!(
			"{} has as many records as all the other files together. If it is an earlier combined result, every record is counted twice: move it to another folder.",
			f.file
		));
	}
}

pub fn read(spec: &StackSpec, base: &Path) -> Result<StackResult, String> {
	let plan = plan(spec, base)?;
	let mut collector = rows::Collector::new(plan.columns);
	let files = plan.files.into_iter().zip(plan.schemas).zip(plan.dates);
	for (((path, input), schema), dates) in files {
		let file = file_name(&path);
		let stem = path.file_stem().unwrap_or(path.as_os_str()).to_string_lossy();
		let differences = differences(&file, &schema, &plan.expected, spec.fill);
		let check = FileCheck { file, records: 0, notes: Vec::new(), differences, dates };
		collector.add(input, &schema, spec, check, &stem);
	}
	let mut result = collector.finish();
	note_earlier_result(&mut result.files);
	Ok(result)
}

mod rows;
