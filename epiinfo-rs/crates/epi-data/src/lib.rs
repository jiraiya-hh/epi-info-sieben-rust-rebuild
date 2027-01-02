//! Datasets for the Epi Info rebuild.
//!
//! A [`Dataset`] is a list of named, typed columns of equal length. The kinds
//! of variable match what Epi Info's Analysis works with: numbers, text,
//! yes/no, dates and date-times. Every value may be missing (Epi Info shows these
//! as "(.)").

pub mod csv_reader;
pub mod date;
pub mod db;
pub mod edp7;
pub mod excel;
pub mod files;
pub mod heading;
pub mod letters;
pub mod mdb;
pub mod open;
pub mod pages;
pub mod postgres_security;
pub use open::{field_groups, home, open, open_scoped, parts, programs, resolve, temp_dir};
pub mod project;
pub mod sqlite;
pub mod stack_input;
pub mod summary_rows;
pub mod write;

pub use date::{written_order, Date, DateNote, DateOrder, DateTime};

/// The values of one variable.
#[derive(Debug, Clone, PartialEq)]
pub enum ColumnData {
	Number(Vec<Option<f64>>),
	Text(Vec<Option<String>>),
	YesNo(Vec<Option<bool>>),
	Date(Vec<Option<Date>>),
	DateTime(Vec<Option<DateTime>>),
}

/// The kind of a variable, without its values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
	Number,
	Text,
	YesNo,
	Date,
	DateTime,
}

impl ColumnData {
	pub fn len(&self) -> usize {
		match self {
			ColumnData::Number(v) => v.len(),
			ColumnData::Text(v) => v.len(),
			ColumnData::YesNo(v) => v.len(),
			ColumnData::Date(v) => v.len(),
			ColumnData::DateTime(v) => v.len(),
		}
	}

	pub fn is_empty(&self) -> bool {
		self.len() == 0
	}

	pub fn kind(&self) -> Kind {
		match self {
			ColumnData::Number(_) => Kind::Number,
			ColumnData::Text(_) => Kind::Text,
			ColumnData::YesNo(_) => Kind::YesNo,
			ColumnData::Date(_) => Kind::Date,
			ColumnData::DateTime(_) => Kind::DateTime,
		}
	}

	pub fn is_missing(&self, row: usize) -> bool {
		match self {
			ColumnData::Number(v) => v[row].is_none(),
			ColumnData::Text(v) => v[row].is_none(),
			ColumnData::YesNo(v) => v[row].is_none(),
			ColumnData::Date(v) => v[row].is_none(),
			ColumnData::DateTime(v) => v[row].is_none(),
		}
	}

	/// Hours from this column's date-times (or dates, at midnight) to
	/// `later`'s, row by row, as Epi Info's HOURS(); missing where either is
	/// missing. `None` if either column is not a date or date-time.
	pub fn hours_until(&self, later: &ColumnData) -> Option<ColumnData> {
		fn as_dt(c: &ColumnData) -> Option<Vec<Option<DateTime>>> {
			match c {
				ColumnData::DateTime(v) => Some(v.clone()),
				ColumnData::Date(v) => Some(v
					.iter()
					.map(|d| d.and_then(|d| DateTime::new(d, 0, 0, 0)))
					.collect()),
				_ => None,
			}
		}
		let (a, b) = (as_dt(self)?, as_dt(later)?);
		Some(ColumnData::Number(
			a.iter().zip(&b)
				.map(|(x, y)| Some(x.as_ref()?.hours_until(*y.as_ref()?)))
				.collect(),
		))
	}

	/// The value as Epi Info would print it: "Yes"/"No", ISO dates, numbers
	/// without trailing zeros; `None` when missing.
	pub fn display(&self, row: usize) -> Option<String> {
		match self {
			ColumnData::Number(v) => v[row].map(number_text),
			ColumnData::Text(v) => v[row].clone(),
			ColumnData::YesNo(v) => {
				v[row].map(|b| if b { "Yes" } else { "No" }.to_string())
			}
			ColumnData::Date(v) => v[row].map(|d| d.to_string()),
			ColumnData::DateTime(v) => v[row].map(|d| d.to_string()),
		}
	}

	/// Format dates for display while leaving other value types unchanged.
	pub fn display_in(&self, row: usize, order: DateOrder) -> Option<String> {
		match self {
			ColumnData::Date(v) => v[row].map(|d| order.write(d)),
			ColumnData::DateTime(v) => v[row].map(|d| order.write_datetime(d)),
			_ => self.display(row),
		}
	}
}

/// A number as Epi Info 7 (.NET) prints it: at most 15 significant digits,
/// so binary noise such as 3.0000000000000004 shows as 3.
pub fn number_text(x: f64) -> String {
	let x = if x.is_finite() && x != 0.0 {
		format!("{x:.14e}").parse::<f64>().unwrap_or(x)
	} else {
		x
	};
	if x.fract() == 0.0 && x.abs() < 1e15 {
		format!("{}", x as i64)
	} else {
		format!("{x}")
	}
}

#[cfg(test)]
mod number_tests {
	use super::number_text;

	#[test]
	fn fifteen_significant_digits() {
		assert_eq!(number_text(3.0000000000000004), "3");
		assert_eq!(number_text(6.999999999999999), "7");
		assert_eq!(number_text(3.0454545454545454), "3.04545454545455");
		assert_eq!(number_text(0.1 + 0.2), "0.3");
		assert_eq!(number_text(5.936), "5.936");
		assert_eq!(number_text(-12.5), "-12.5");
		assert_eq!(number_text(1e20), "100000000000000000000");
	}
}

/// Value labels: stored code → text to show, e.g. "1" → "Male" (Epi Info
/// comment-legal fields) or "0" → "Always" (option fields).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ValueLabels(pub Vec<(String, String)>);

impl ValueLabels {
	/// The label for a stored code; codes match as text or as numbers
	/// ("1" matches "1.0").
	pub fn get(&self, code: &str) -> Option<&str> {
		let code = code.trim();
		let num = code.parse::<f64>().ok();
		self.0.iter()
			.find(|(c, _)| c == code || (num.is_some() && c.parse::<f64>().ok() == num))
			.map(|(_, l)| l.as_str())
	}
}

#[derive(Debug, Clone, PartialEq)]
pub struct Column {
	pub name: String,
	pub data: ColumnData,
	/// The question shown on the source form, when available.
	pub prompt: Option<String>,
	/// Labels for coded values, when the source defines them.
	pub labels: Option<ValueLabels>,
	/// Text groups in RECODE rule order. Other values follow alphabetically.
	pub text_order: Option<Vec<String>>,
	/// How dates written 05/02/2026 were read, when the person should know.
	pub dates: Option<DateNote>,
	/// The file's own heading, when an earlier column had it too and this
	/// one was given a number (Type_2).
	pub repeats: Option<String>,
	/// It holds letters of a file that was not in UTF-8 ([`letters`]).
	pub letters_guessed: bool,
}

impl Column {
	/// Compare text groups by rule position, then by spelling for later additions.
	pub fn compare_text(&self, a: &str, b: &str) -> std::cmp::Ordering {
		let rank = |value: &str| {
			self.text_order
				.as_ref()
				.and_then(|names| names.iter().position(|n| n == value))
				.unwrap_or(usize::MAX)
		};
		rank(a).cmp(&rank(b))
			.then_with(|| a.to_lowercase().cmp(&b.to_lowercase()))
			.then_with(|| a.cmp(b))
	}

	/// The values at `rows`, in that order, with the same name and labels.
	pub fn take_rows(&self, rows: &[usize]) -> Column {
		fn pick<T: Clone>(v: &[T], rows: &[usize]) -> Vec<T> {
			rows.iter().map(|&i| v[i].clone()).collect()
		}
		let data = match &self.data {
			ColumnData::Number(v) => ColumnData::Number(pick(v, rows)),
			ColumnData::Text(v) => ColumnData::Text(pick(v, rows)),
			ColumnData::YesNo(v) => ColumnData::YesNo(pick(v, rows)),
			ColumnData::Date(v) => ColumnData::Date(pick(v, rows)),
			ColumnData::DateTime(v) => ColumnData::DateTime(pick(v, rows)),
		};
		Column {
			name: self.name.clone(),
			labels: self.labels.clone(),
			text_order: self.text_order.clone(),
			prompt: self.prompt.clone(),
			dates: None,
			repeats: None,
			letters_guessed: false,
			data,
		}
	}

	pub fn new(name: impl Into<String>, data: ColumnData) -> Column {
		Column {
			name: name.into(),
			data,
			labels: None,
			text_order: None,
			prompt: None,
			dates: None,
			repeats: None,
			letters_guessed: false,
		}
	}

	/// The value to show: its label if it has one, else as stored; `None`
	/// when missing.
	pub fn label(&self, row: usize) -> Option<String> {
		self.label_in(row, DateOrder::YearMonthDay)
	}

	pub fn label_in(&self, row: usize, order: DateOrder) -> Option<String> {
		let shown = self.data.display_in(row, order)?;
		match &self.labels {
			Some(l) => {
				Some(l.get(&self.data.display(row)?).map_or(shown, str::to_string))
			}
			None => Some(shown),
		}
	}
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dataset {
	pub columns: Vec<Column>,
}

impl Dataset {
	/// What to tell the person about dates written 05/02/2026.
	pub fn date_notes(&self) -> Vec<String> {
		self.columns.iter().filter_map(|c| Some(c.dates.as_ref()?.text(&c.name))).collect()
	}

	/// What to tell the person after reading: repeated headings, guessed
	/// letters, then dates.
	pub fn read_notes(&self) -> Vec<String> {
		let mut notes = heading::repeat_notes(&self.columns);
		notes.extend(self.letter_note());
		notes.extend(self.date_notes());
		notes
	}

	/// What to tell the person when the file was not in UTF-8.
	pub fn letter_note(&self) -> Option<String> {
		let guessed = self.columns.iter().filter(|c| c.letters_guessed);
		let names: Vec<&str> = guessed.map(|c| c.name.as_str()).collect();
		(!names.is_empty()).then(|| letters::note(&names))
	}

	/// Add a column, replacing one with the same name (ignoring case).
	pub fn set_column(&mut self, column: Column) {
		match self.columns.iter_mut().find(|c| c.name.eq_ignore_ascii_case(&column.name)) {
			Some(c) => *c = column,
			None => self.columns.push(column),
		}
	}

	pub fn rows(&self) -> usize {
		self.columns.first().map_or(0, |c| c.data.len())
	}

	/// Find a column by name, ignoring case (as Epi Info does).
	pub fn column(&self, name: &str) -> Option<&Column> {
		self.columns.iter().find(|c| c.name.eq_ignore_ascii_case(name))
	}

	/// The records `rows`, in that order (a row may repeat).
	pub fn take_rows(&self, rows: &[usize]) -> Dataset {
		Dataset { columns: self.columns.iter().map(|c| c.take_rows(rows)).collect() }
	}

	/// As [`take_rows`](Self::take_rows), keeping only the columns named
	/// in `names` (ignoring case). A command that uses two variables then
	/// copies two columns, not the whole file.
	pub fn take(&self, names: &[&str], rows: &[usize]) -> Dataset {
		Dataset {
			columns: self
				.columns
				.iter()
				.filter(|c| names.iter().any(|n| c.name.eq_ignore_ascii_case(n)))
				.map(|c| c.take_rows(rows))
				.collect(),
		}
	}

	/// As [`take_rows`](Self::take_rows); `None` gives a missing value.
	pub fn take_rows_opt(&self, rows: &[Option<usize>]) -> Dataset {
		fn pick<T: Clone>(v: &[Option<T>], rows: &[Option<usize>]) -> Vec<Option<T>> {
			rows.iter().map(|r| r.and_then(|i| v[i].clone())).collect()
		}
		Dataset {
			columns: self
				.columns
				.iter()
				.map(|c| Column {
					name: c.name.clone(),
					labels: c.labels.clone(),
					text_order: c.text_order.clone(),
					prompt: c.prompt.clone(),
					dates: None,
					repeats: None,
					letters_guessed: false,
					data: match &c.data {
						ColumnData::Number(v) => {
							ColumnData::Number(pick(v, rows))
						}
						ColumnData::Text(v) => {
							ColumnData::Text(pick(v, rows))
						}
						ColumnData::YesNo(v) => {
							ColumnData::YesNo(pick(v, rows))
						}
						ColumnData::Date(v) => {
							ColumnData::Date(pick(v, rows))
						}
						ColumnData::DateTime(v) => {
							ColumnData::DateTime(pick(v, rows))
						}
					},
				})
				.collect(),
		}
	}

	pub fn names(&self) -> Vec<&str> {
		self.columns.iter().map(|c| c.name.as_str()).collect()
	}
}

/// Errors from reading data.
#[derive(Debug)]
pub enum DataError {
	Io(std::io::Error),
	Csv(String),
	Sql(String),
	Postgres(postgres::Error),
	ServerNotReachable,
	ServerSignIn,
	GridColumnHasAnswers(String),
	GridTableMissing(String),
	BaseWouldLeaveOut(String),
	Format(String),
}

impl DataError {
	pub const GRID_TABLE_MISSING: &str = "The table for grid {grid} is missing.";
	pub const CLINIC_GRID_ACCESS: &str = "This login cannot send grid rows. Ask the base to choose “Save a file for others…” again. Keep using your own file.";
	pub const GRID_COLUMN_HAS_ANSWERS: &str = "Grid column \"{heading}\" has answers. Keep it as it is, or clear its answers before removing it or changing its type.";
	pub const BASE_WOULD_LEAVE_OUT: &str = "The base would leave out these answers: {items}. In Create Forms, add the missing question or column again, then try once more.";
}

impl std::fmt::Display for DataError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			// Windows' own words end in "(os error 32)" and help nobody
			DataError::Io(e) if cfg!(windows) && e.raw_os_error() == Some(32) => {
				write!(f, "The file is open in another program, such as Excel. Close it there and try again.")
			}
			DataError::Io(e) => write!(f, "{e}"),
			DataError::Csv(e) => write!(f, "CSV: {e}"),
			DataError::Sql(e) => write!(f, "database: {e}"),
			DataError::Postgres(e) => match e.as_db_error() {
				Some(problem) => write!(f, "database: {}", problem.message()),
				None => write!(f, "database: {e}"),
			},
			DataError::ServerNotReachable => {
				write!(f, "The server isn't reachable now.")
			}
			DataError::ServerSignIn => write!(
				f,
				"The server refused the sign-in. Check the user name and password."
			),
			DataError::GridColumnHasAnswers(heading) => f.write_str(
				&Self::GRID_COLUMN_HAS_ANSWERS.replace("{heading}", heading),
			),
			DataError::GridTableMissing(grid) => {
				f.write_str(&Self::GRID_TABLE_MISSING.replace("{grid}", grid))
			}
			DataError::BaseWouldLeaveOut(items) => {
				f.write_str(&Self::BASE_WOULD_LEAVE_OUT.replace("{items}", items))
			}
			DataError::Format(e) => write!(f, "{e}"),
		}
	}
}

impl std::error::Error for DataError {}

impl From<std::io::Error> for DataError {
	fn from(e: std::io::Error) -> Self {
		DataError::Io(e)
	}
}
