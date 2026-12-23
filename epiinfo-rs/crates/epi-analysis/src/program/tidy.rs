//! CLEANDATE and CLEANTEXT: dates and words as people write them in a line
//! list. Nothing is guessed: what is unclear becomes missing, or stays as it
//! is, and is listed, so a person decides.

use epi_data::{Date, DateOrder};
use std::collections::HashMap;

/// How a date was written, for the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Written {
	Date,
	Excel,
	Typed,
	Zero,
}

impl Written {
	pub fn label(self) -> &'static str {
		match self {
			Written::Date => "Already a date",
			Written::Excel => "Excel day number",
			Written::Typed => "Typed date",
			Written::Zero => "0 (an empty Excel cell)",
		}
	}
}

/// Excel day numbers taken as dates: 1908 to 2099. A smaller number is more
/// likely a year (2024) or an age than a day.
const EXCEL_DAYS: std::ops::RangeInclusive<f64> = 3000.0..=73_050.0;

/// 25-12-2024 and 25.12.2024 as 25/12/2024; other text as it is.
fn with_slashes(text: &str) -> String {
	let text = text.trim();
	let day = text.split([' ', 'T']).next().unwrap_or_default();
	let parts: Vec<&str> = day.split(['/', '.', '-']).collect();
	let digits = |s: &str, most: usize| {
		(1..=most).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
	};
	match parts.as_slice() {
		[a, b, y] if digits(a, 2) && digits(b, 2) && digits(y, 4) && y.len() == 4 => {
			format!("{a}/{b}/{y}")
		}
		_ => text.to_string(),
	}
}

/// How to read the dates of one column; `None`: day first and month first
/// are both there, or cannot be told apart.
pub fn date_order(texts: &[Option<String>], typing: DateOrder) -> Option<DateOrder> {
	let slashed: Vec<String> = texts.iter().flatten().map(|t| with_slashes(t)).collect();
	epi_data::written_order(slashed.iter().map(String::as_str), typing).0
}

/// One value as a date and how it was written; an Excel 0 has no date.
/// `None`: it could not be read.
pub fn date(text: &str, order: Option<DateOrder>) -> Option<(Option<Date>, Written)> {
	if let Ok(number) = text.trim().parse::<f64>() {
		return if number == 0.0 {
			Some((None, Written::Zero))
		} else if EXCEL_DAYS.contains(&number) {
			let day = super::interp::excel_serial_date(number)?;
			Some((Some(day), Written::Excel))
		} else {
			None
		};
	}
	let text = with_slashes(text);
	let read = match order {
		Some(order) => order.parse(&text),
		// only a date that works one way: 25/12/2024, not 5/2/2024
		None => {
			let day = DateOrder::DayMonthYear.parse(&text);
			let month = DateOrder::MonthDayYear.parse(&text);
			match (day, month) {
				(Some(a), Some(b)) if a != b => None,
				(a, b) => a.or(b),
			}
		}
	};
	read.map(|d| (Some(d), Written::Typed))
}

/// The date with day and month the other way round, if there is one.
pub fn swapped(date: Date) -> Option<Date> {
	let (y, m, d) = date.ymd();
	(m != d).then(|| Date::from_ymd(y, d, m)).flatten()
}

/// Spaces at both ends removed, and repeated spaces inside made one.
pub fn squish(text: &str) -> String {
	text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The same word written with other capitals or spaces.
fn same_word(text: &str) -> String {
	squish(text).to_lowercase()
}

/// A correction: the word as written, and what it becomes (`None`: missing).
pub type Fix = (String, Option<String>);

/// A column after CLEANTEXT.
#[derive(Debug, Default)]
pub struct Tidied {
	pub values: Vec<Option<String>>,
	/// Each spelling that changed, its new one, and its records.
	pub changed: Vec<(String, Option<String>, usize)>,
	/// Corrections whose word is not in the data.
	pub unused: Vec<String>,
}

/// One spelling for each word: the correction where there is one, otherwise
/// the most frequent spelling among those that differ only in capitals or
/// spaces.
/// `now` marks the records in use: only these are counted.
pub fn tidy(values: &[Option<String>], fixes: &[Fix], now: &[bool]) -> Tidied {
	let fix: HashMap<String, usize> =
		fixes.iter().enumerate().map(|(i, (old, _))| (same_word(old), i)).collect();
	let mut used = vec![false; fixes.len()];
	let corrected: Vec<Option<String>> = values
		.iter()
		.map(|v| {
			let text = v.as_deref()?;
			match fix.get(&same_word(text)) {
				Some(&i) => {
					used[i] = true;
					fixes[i].1.as_deref().map(squish)
				}
				None => Some(squish(text)).filter(|t| !t.is_empty()),
			}
		})
		.collect();
	let mut spelling = usual_spelling(&corrected);
	// a spelling the person typed is the one to use
	for new in fixes.iter().filter_map(|(_, new)| new.as_deref()) {
		spelling.insert(same_word(new), squish(new));
	}
	let mut out = Tidied::default();
	let mut place: HashMap<&str, usize> = HashMap::new();
	for ((old, new), &now) in values.iter().zip(corrected).zip(now) {
		let new = new.map(|t| spelling[&same_word(&t)].clone());
		if let Some(old) = old.as_deref().filter(|old| now && Some(*old) != new.as_deref())
		{
			let at = *place.entry(old).or_insert_with(|| {
				out.changed.push((old.to_string(), new.clone(), 0));
				out.changed.len() - 1
			});
			out.changed[at].2 += 1;
		}
		out.values.push(new);
	}
	out.changed.sort_by_key(|(_, _, n)| std::cmp::Reverse(*n));
	out.unused = fixes
		.iter()
		.zip(used)
		.filter(|(_, used)| !used)
		.map(|((old, _), _)| old.clone())
		.collect();
	out
}

/// The values of the records in use.
pub fn in_use(values: &[Option<String>], now: &[bool]) -> Vec<Option<String>> {
	values.iter().zip(now).filter(|(_, now)| **now).map(|(v, _)| v.clone()).collect()
}

/// For each word, its most frequent spelling (the first one in a tie).
fn usual_spelling(values: &[Option<String>]) -> HashMap<String, String> {
	let mut best: HashMap<String, (usize, String)> = HashMap::new();
	for (text, n) in counted(values) {
		let entry = best.entry(same_word(&text)).or_default();
		if n > entry.0 {
			*entry = (n, text);
		}
	}
	best.into_iter().map(|(word, (_, text))| (word, text)).collect()
}

/// Each value and its records, in the order of the data.
fn counted(values: &[Option<String>]) -> Vec<(String, usize)> {
	let mut at: HashMap<&str, usize> = HashMap::new();
	let mut out: Vec<(String, usize)> = Vec::new();
	for text in values.iter().flatten() {
		let i = *at.entry(text).or_insert_with(|| {
			out.push((text.clone(), 0));
			out.len() - 1
		});
		out[i].1 += 1;
	}
	out
}

/// A word that stays after tidying, and one it may be a misspelling of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
	pub text: String,
	pub records: usize,
	/// A more frequent word that looks almost the same.
	pub like: Option<String>,
}

/// More different words than this are not compared with each other.
const MOST_WORDS: usize = 3000;

/// The words of a column, the most frequent first, with their look-alikes.
pub fn words(values: &[Option<String>]) -> Vec<Word> {
	let mut counts = counted(values);
	counts.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
	let shapes: Vec<Shape> = counts.iter().map(|(text, _)| Shape::of(text)).collect();
	(0..counts.len())
		.map(|i| {
			let before = if counts.len() > MOST_WORDS { 0 } else { i };
			let like = (0..before)
				.filter(|&j| counts[j].1 > counts[i].1)
				.filter_map(|j| Some((shapes[i].distance(&shapes[j])?, j)))
				.min()
				.map(|(_, j)| counts[j].0.clone());
			Word { text: counts[i].0.clone(), records: counts[i].1, like }
		})
		.collect()
}

/// A word reduced to what is compared.
struct Shape {
	letters: Vec<char>,
	/// Numbers and codes of one or two letters: Ward 1 and Ward 2, or North
	/// DC and North TC, are not a misspelling.
	marks: Vec<String>,
}

impl Shape {
	fn of(text: &str) -> Shape {
		let text = text.to_lowercase();
		let marks = text
			.split(|c: char| !c.is_alphanumeric() && !matches!(c, '\'' | '’'))
			.filter(|w| {
				(1..=2).contains(&w.chars().count())
					|| w.chars().any(|c| c.is_ascii_digit())
			})
			.map(String::from)
			.collect();
		Shape { letters: text.chars().filter(|c| c.is_alphanumeric()).collect(), marks }
	}

	/// How many letters differ, when few enough for a misspelling.
	fn distance(&self, other: &Shape) -> Option<usize> {
		let shorter = self.letters.len().min(other.letters.len());
		let most = match shorter {
			0..=3 => 0,
			4..=7 => 1,
			_ => 2,
		};
		if self.letters.len().abs_diff(other.letters.len()) > most
			|| self.marks != other.marks
			|| shorter == 0
		{
			return None;
		}
		Some(edits(&self.letters, &other.letters)).filter(|n| *n <= most)
	}
}

/// Letters to add, remove or replace to turn `a` into `b` (Levenshtein).
fn edits(a: &[char], b: &[char]) -> usize {
	let mut row: Vec<usize> = (0..=b.len()).collect();
	for (i, x) in a.iter().enumerate() {
		let mut corner = row[0];
		row[0] = i + 1;
		for (j, y) in b.iter().enumerate() {
			let change = corner + usize::from(x != y);
			corner = row[j + 1];
			row[j + 1] = change.min(corner + 1).min(row[j] + 1);
		}
	}
	row[b.len()]
}

#[cfg(test)]
mod tests {
	use super::*;

	fn column(values: &[&str]) -> Vec<Option<String>> {
		values.iter().map(|v| (!v.is_empty()).then(|| v.to_string())).collect()
	}

	fn read(text: &str, order: Option<DateOrder>) -> Option<String> {
		date(text, order)?.0.map(|d| d.to_string())
	}

	#[test]
	fn dates_as_people_write_them() {
		let day_first = Some(DateOrder::DayMonthYear);
		for (text, expected) in [
			("45545", "2024-09-10"),
			("45545.75", "2024-09-10"),
			(" 25/12/2024 ", "2024-12-25"),
			("5-2-2024", "2024-02-05"),
			("5.2.2024", "2024-02-05"),
			("2024-12-25", "2024-12-25"),
			("18-Dec-2017", "2017-12-18"),
		] {
			assert_eq!(read(text, day_first).as_deref(), Some(expected), "{text}");
		}
		assert_eq!(date("0", day_first), Some((None, Written::Zero)));
		// a year, a date that does not exist, words
		for text in ["2024", "31/02/2024", "Not documented", "-3"] {
			assert!(date(text, day_first).is_none(), "{text}");
		}
		assert_eq!(read("5/2/2024", Some(DateOrder::MonthDayYear)).unwrap(), "2024-05-02");
	}

	#[test]
	fn a_column_with_both_orders_gives_only_the_sure_dates() {
		let both = column(&["25/12/2024", "12-25-2024", "5/2/2024", "6/6/2024"]);
		let order = date_order(&both, DateOrder::DayMonthYear);
		assert_eq!(order, None);
		let dates: Vec<_> =
			both.iter().map(|t| read(t.as_deref().unwrap(), order)).collect();
		assert_eq!(dates[0], dates[1]);
		assert_eq!((dates[2].as_deref(), dates[3].as_deref()), (None, Some("2024-06-06")));
	}

	#[test]
	fn one_spelling_for_each_word() {
		let v = column(&["North", "north ", "North", "Fem", "f", "F", "F", "", "??"]);
		let fixes: Vec<Fix> = vec![
			("fem".into(), Some("F".into())),
			("??".into(), None),
			("Nroth".into(), Some("North".into())),
		];
		let t = tidy(&v, &fixes, &vec![true; v.len()]);
		assert_eq!(
			t.values,
			column(&["North", "North", "North", "F", "F", "F", "F", "", ""])
		);
		assert_eq!(t.unused, ["Nroth"]);
		assert_eq!(t.changed.len(), 4);
		// the typed spelling is used, though another is more frequent
		let t = tidy(&v, &[("north".into(), Some("NORTH".into()))], &vec![true; v.len()]);
		assert_eq!(t.values[0].as_deref(), Some("NORTH"));
	}

	#[test]
	fn look_alikes_are_only_likely_misspellings() {
		let v = column(&[
			"Riverside",
			"Riverside",
			"Riversde",
			"Ward 1",
			"Ward 1",
			"Ward 2",
			"Hill A",
			"Hill A",
			"Hill B",
			"East DC",
			"East DC",
			"East TC",
			"No",
			"No",
			"Na",
			"Ng'ombe",
			"Ng'ombe",
			"Ngombe",
		]);
		let like: Vec<(String, String)> =
			words(&v).into_iter().filter_map(|w| Some((w.text, w.like?))).collect();
		let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
		assert_eq!(like, [pair("Riversde", "Riverside"), pair("Ngombe", "Ng'ombe")]);
	}
}
