use super::*;
use epi_data::{Column, ColumnData, Date, DateTime};

pub(super) struct Collector {
	schema: Schema,
	values: Vec<Vec<Option<String>>>,
	problem_files: Vec<Option<String>>,
	problem_lines: Vec<Option<f64>>,
	reasons: Vec<Option<String>>,
	raw: Vec<Option<String>>,
	files: Vec<FileCheck>,
}

impl Collector {
	pub(super) fn new(schema: Schema) -> Self {
		Self {
			values: vec![Vec::new(); schema.len()],
			schema,
			problem_files: Vec::new(),
			problem_lines: Vec::new(),
			reasons: Vec::new(),
			raw: Vec::new(),
			files: Vec::new(),
		}
	}

	/// Add one file's rows to the combined table, and note what was skipped in it.
	pub(super) fn add(
		&mut self,
		input: Input,
		schema: &Schema,
		spec: &StackSpec,
		mut check: FileCheck,
		stem: &str,
	) {
		let notes = &mut check.notes;
		for (count, description) in [
			(input.empty_rows, "empty row(s) skipped"),
			(input.empty_columns, "empty column(s) skipped"),
			(input.title_rows, "title row(s) skipped"),
			(input.repeated_headings, "repeated heading row(s) skipped"),
		] {
			if count > 0 {
				notes.push(format!("{stem}: {count} {description}"));
			}
		}
		notes.extend(input.left_out.iter().map(|row| format!("{stem} {row}")));
		if !input.other_sheets.is_empty() {
			notes.push(format!(
				"{stem}: only the first sheet was read; it also has {}",
				input.other_sheets.join(", ")
			));
		}
		if input.letters_guessed {
			let guessed: Vec<&str> = (input.names.iter().enumerate())
				.filter(|(i, name)| {
					let mut cells =
						input.rows.iter().filter_map(|r| r.1[*i].as_ref());
					!name.is_ascii() || cells.any(|c| !c.is_ascii())
				})
				.map(|(_, name)| name.as_str())
				.collect();
			if !guessed.is_empty() {
				notes.push(format!(
					"{stem}: {}",
					epi_data::letters::note(&guessed)
				));
			}
		}
		let mapped: Vec<_> =
			self.schema.iter().map(|(name, _)| position(schema, name)).collect();
		let mut records = 0;
		for (line, cells, extra) in input.rows {
			let reason = row_problem(schema, &self.schema, &cells, &extra);
			if let Some(reason) = &reason {
				notes.push(format!("{stem} row {line}: {reason}"));
				self.problem_files.push(Some(check.file.clone()));
				self.problem_lines.push(Some(line as f64));
				self.reasons.push(Some(reason.clone()));
				self.raw.push(Some(cells
					.iter()
					.map(|c| c.as_deref().unwrap_or(""))
					.collect::<Vec<_>>()
					.join(" | ")));
				if spec.problems != Problems::In {
					continue;
				}
			}
			let mut row = mapped
				.iter()
				.map(|index| index.and_then(|i| cells[i].clone()))
				.collect::<Vec<_>>();
			// The two optional columns were reserved after the input schema.
			let mut tail = row.len()
				- usize::from(spec.source.is_some())
				- usize::from(spec.problems == Problems::In);
			if spec.source.is_some() {
				row[tail] = Some(stem.to_owned());
				tail += 1;
			}
			if spec.problems == Problems::In {
				row[tail] = reason;
			}
			for (column, value) in self.values.iter_mut().zip(row) {
				column.push(value);
			}
			records += 1;
		}
		check.records = records;
		self.files.push(check);
	}

	pub(super) fn finish(self) -> StackResult {
		let columns = self
			.schema
			.into_iter()
			.zip(self.values)
			.map(|((name, kind), cells)| Column::new(name, typed(cells, kind)))
			.collect();
		let problems = Dataset {
			columns: vec![
				Column::new("File", ColumnData::Text(self.problem_files)),
				Column::new("Row", ColumnData::Number(self.problem_lines)),
				Column::new("Reason", ColumnData::Text(self.reasons)),
				Column::new("Values", ColumnData::Text(self.raw)),
			],
		};
		StackResult { data: Dataset { columns }, problems, files: self.files }
	}
}

fn row_problem(
	schema: &Schema,
	output: &Schema,
	cells: &[Option<String>],
	extra: &[String],
) -> Option<String> {
	if !extra.is_empty() {
		return Some(format!(
			"{} has no heading; the row may be shifted",
			extra.join(", ")
		));
	}
	schema.iter().zip(cells).find_map(|((name, kind), cell)| {
		let value = cell.as_ref()?;
		let expected = kind.or_else(|| position(output, name).and_then(|i| output[i].1))?;
		if expected == Kind::Text
			|| compatible(expected, infer(vec![Some(value.clone())]).kind())
		{
			return None;
		}
		Some(format!(
			"{name} = {value:?} (expected {}); the row may be shifted",
			kind_name(expected)
		))
	})
}

fn typed(cells: Vec<Option<String>>, kind: Option<Kind>) -> ColumnData {
	if kind == Some(Kind::Text) {
		return ColumnData::Text(cells);
	}
	let result = infer(cells.clone());
	if Some(result.kind()) == kind {
		return result;
	}
	// Keep the original values if a problem row was brought in as it was.
	if let Some(Kind::DateTime) = kind {
		if cells.iter().flatten().all(|v| DateTime::parse(v).is_some()) {
			return ColumnData::DateTime(
				cells.iter()
					.map(|v| v.as_deref().and_then(DateTime::parse))
					.collect(),
			);
		}
	}
	if let Some(Kind::Date) = kind {
		if cells.iter().flatten().all(|v| Date::parse(v).is_some()) {
			return ColumnData::Date(
				cells.iter().map(|v| v.as_deref().and_then(Date::parse)).collect(),
			);
		}
	}
	if cells.iter().all(Option::is_none) {
		match kind {
			Some(Kind::Number) => return ColumnData::Number(vec![None; cells.len()]),
			Some(Kind::YesNo) => return ColumnData::YesNo(vec![None; cells.len()]),
			_ => {}
		}
	}
	result
}
