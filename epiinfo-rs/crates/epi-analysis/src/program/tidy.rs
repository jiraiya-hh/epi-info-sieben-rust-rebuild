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
	/// Typed, with a two-digit year: 09-28-93.
	ShortYear,
	Zero,
}

impl Written {
	pub fn label(self) -> &'static str {
		match self {
			Written::Date => "Already a date",
			Written::Excel => "Excel day number",
			Written::Typed => "Typed date",
			Written::ShortYear => "With a two-digit year",
			Written::Zero => "0 (an empty Excel cell)",
		}
	}
}

/// Excel day numbers taken as dates: 1908 to 2099. A smaller number is more
/// likely a year (2024) or an age than a day.
const EXCEL_DAYS: std::ops::RangeInclusive<f64> = 3000.0..=73_050.0;

/// Without FIRSTYEAR=, 18-Dec-17 is read as Excel does: 1930 to 2029.
pub const EXCEL_FIRST_YEAR: i32 = 1930;

/// The year from `first` to `first` + 99 that ends in these two digits.
fn full_year(two_digits: i32, first: i32) -> i32 {
	first + (two_digits - first).rem_euclid(100)
}

/// A date with the month as a word: October 06, 1989, 6 Oct 1989 or
/// 18-Dec-17; and whether its year has two digits. Strict mode only
/// accepts full or three-letter month names and four-digit years.
pub(super) fn month_word_date(
	text: &str,
	first_year: Option<i32>,
	strict: bool,
) -> Option<(Date, bool)> {
	const MONTHS: [&str; 12] = [
		"january",
		"february",
		"march",
		"april",
		"may",
		"june",
		"july",
		"august",
		"september",
		"october",
		"november",
		"december",
	];
	let text = text.to_lowercase();
	let mut parts = text
		.split(|c: char| c.is_whitespace() || matches!(c, ',' | '-' | '/' | '.'))
		.filter(|part| !part.is_empty());
	let (a, b, year) = (parts.next()?, parts.next()?, parts.next()?);
	// only a time may follow
	if parts.next().is_some_and(|rest| !rest.contains(':')) {
		return None;
	}
	let month = |word: &str| {
		let found = MONTHS.iter().position(|m| word.len() > 2 && m.starts_with(word));
		found.or((word == "sept").then_some(8)).map(|m| m as u32 + 1)
	};
	let (month, day) = month(a).map(|m| (m, b)).or(month(b).map(|m| (m, a)))?;
	if strict {
		let name = MONTHS[(month - 1) as usize];
		let word = if day == a { b } else { a };
		let written = text.split_whitespace().collect::<Vec<_>>().join(" ");
		if (word != name && word != &name[..3])
			|| year.len() != 4 || !year.bytes().all(|c| c.is_ascii_digit())
			|| !day.bytes().all(|c| c.is_ascii_digit())
			|| (written != format!("{word} {day}, {year}")
				&& written != format!("{day} {word} {year}")
				&& written != format!("{day}-{word}-{year}"))
		{
			return None;
		}
	}
	let day = ["st", "nd", "rd", "th"]
		.iter()
		.find_map(|end| day.strip_suffix(end))
		.unwrap_or(day);
	let number: i32 = year.parse().ok()?;
	let short = year.len() == 2;
	let year = match year.len() {
		2 => full_year(number, first_year.unwrap_or(EXCEL_FIRST_YEAR)),
		4 => number,
		_ => return None,
	};
	Some((Date::from_ymd(year, month, day.parse().ok()?)?, short))
}

/// 25-12-2024 and 25.12.2024 as 25/12/2024, and 25-12-24 too when the first
/// year is given; other text as it is. Also whether the year was completed.
fn with_slashes(text: &str, first_year: Option<i32>) -> (String, bool) {
	let text = text.trim();
	let day = text.split([' ', 'T']).next().unwrap_or_default();
	let parts: Vec<&str> = day.split(['/', '.', '-']).collect();
	let digits = |s: &str, most: usize| {
		(1..=most).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())
	};
	match parts.as_slice() {
		[a, b, y] if digits(a, 2) && digits(b, 2) && digits(y, 4) && y.len() == 4 => {
			(format!("{a}/{b}/{y}"), false)
		}
		[a, b, y] if digits(a, 2) && digits(b, 2) && digits(y, 2) && y.len() == 2 => {
			match (first_year, y.parse()) {
				(Some(first), Ok(y)) => {
					(format!("{a}/{b}/{}", full_year(y, first)), true)
				}
				_ => (text.to_string(), false),
			}
		}
		_ => (text.to_string(), false),
	}
}

/// How to read the dates of one column; `None`: day first and month first
/// are both there, or cannot be told apart.
pub fn date_order(
	texts: &[Option<String>],
	typing: DateOrder,
	first_year: Option<i32>,
) -> Option<DateOrder> {
	let slashed: Vec<String> =
		texts.iter().flatten().map(|t| with_slashes(t, first_year).0).collect();
	epi_data::written_order(slashed.iter().map(String::as_str), typing).0
}

/// One value as a date and how it was written; an Excel 0 has no date.
/// `None`: it could not be read. `first_year` is the first of the hundred
/// years that two digits can mean; without it 09-28-93 is not read.
pub fn date(
	text: &str,
	order: Option<DateOrder>,
	first_year: Option<i32>,
) -> Option<(Option<Date>, Written)> {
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
	let written = |short| if short { Written::ShortYear } else { Written::Typed };
	if let Some((date, short)) = month_word_date(text, first_year, false) {
		return Some((Some(date), written(short)));
	}
	let (text, short) = with_slashes(text, first_year);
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
	read.map(|d| (Some(d), written(short)))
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

/// north HILL-east as North Hill-East: a capital after a space or a sign,
/// but not after an apostrophe (Ng'ombe).
pub fn proper_case(text: &str) -> String {
	let mut inside = false;
	let mut out = String::with_capacity(text.len());
	for c in text.chars() {
		if inside {
			out.extend(c.to_lowercase());
		} else {
			out.extend(c.to_uppercase());
		}
		inside = c.is_alphanumeric() || (inside && matches!(c, '\'' | '’'));
	}
	out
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

/// For each word, its most frequent spelling. In a tie: New John rather than
/// NEW JOHN or new john, otherwise the first one.
fn usual_spelling(values: &[Option<String>]) -> HashMap<String, String> {
	let mut best: HashMap<String, (usize, String)> = HashMap::new();
	for (text, n) in counted(values) {
		let entry = best.entry(same_word(&text)).or_default();
		if n > entry.0 || (n == entry.0 && mixed(&text) && !mixed(&entry.1)) {
			*entry = (n, text);
		}
	}
	best.into_iter().map(|(word, (_, text))| (word, text)).collect()
}

/// Written with both capitals and small letters.
fn mixed(text: &str) -> bool {
	text.chars().any(char::is_uppercase) && text.chars().any(char::is_lowercase)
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

/// A list of right names, such as the villages of a district.
#[derive(Debug, Clone, Default)]
pub struct NameList {
	names: Vec<(String, Shape)>,
	/// Each name in small letters, and its place in `names`.
	at: HashMap<String, usize>,
}

impl NameList {
	pub fn new(values: &[Option<String>]) -> Self {
		let mut list = Self::default();
		for name in values.iter().flatten().map(|v| squish(v)).filter(|v| !v.is_empty()) {
			let next = list.names.len();
			if *list.at.entry(same_word(&name)).or_insert(next) == next {
				let shape = Shape::of(&name);
				list.names.push((name, shape));
			}
		}
		list
	}

	/// The name as the list writes it; capitals and spaces do not count.
	pub fn find(&self, text: &str) -> Option<&str> {
		self.at.get(&same_word(text)).map(|&i| self.names[i].0.as_str())
	}

	/// The names that look almost the same, the closest first.
	pub fn like(&self, text: &str, most: usize) -> Vec<String> {
		let shape = Shape::of(text);
		let mut near: Vec<(usize, &str)> = self
			.names
			.iter()
			.filter_map(|(name, other)| Some((shape.distance(other)?, name.as_str())))
			.collect();
		near.sort_unstable();
		near.into_iter().take(most).map(|(_, name)| name.to_string()).collect()
	}
}

/// A word reduced to what is compared.
#[derive(Debug, Clone)]
struct Shape {
	letters: Vec<char>,
	/// Numbers and codes of one or two letters: Ward 1 and Ward 2, or North
	/// DC and North TC, are not a misspelling.
	marks: Vec<String>,
	/// North Hill and South Hill are two places.
	sides: Vec<String>,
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
		let sides = text
			.split(|c: char| !c.is_alphanumeric())
			.filter(|w| matches!(*w, "north" | "south" | "east" | "west"))
			.map(String::from)
			.collect();
		let letters = text.chars().filter(|c| c.is_alphanumeric()).collect();
		Shape { letters, marks, sides }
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
			|| shorter == 0 || (!self.sides.is_empty()
			&& !other.sides.is_empty()
			&& self.sides != other.sides)
		{
			return None;
		}
		edits(&self.letters, &other.letters, most)
	}
}

/// Letters to add, remove or replace to turn `a` into `b` (Levenshtein);
/// `None` when more than `most`, said as soon as that is sure.
pub(super) fn edits(a: &[char], b: &[char], most: usize) -> Option<usize> {
	let mut row: Vec<usize> = (0..=b.len()).collect();
	for (i, x) in a.iter().enumerate() {
		let mut corner = row[0];
		row[0] = i + 1;
		for (j, y) in b.iter().enumerate() {
			let change = corner + usize::from(x != y);
			corner = row[j + 1];
			row[j + 1] = change.min(corner + 1).min(row[j] + 1);
		}
		// the smallest number of a row never goes down
		if row.iter().all(|n| *n > most) {
			return None;
		}
	}
	Some(row[b.len()]).filter(|n| *n <= most)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn column(values: &[&str]) -> Vec<Option<String>> {
		values.iter().map(|v| (!v.is_empty()).then(|| v.to_string())).collect()
	}

	fn read(text: &str, order: Option<DateOrder>) -> Option<String> {
		date(text, order, None)?.0.map(|d| d.to_string())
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
		assert_eq!(date("0", day_first, None), Some((None, Written::Zero)));
		// a year, a date that does not exist, words
		for text in ["2024", "31/02/2024", "Not documented", "-3"] {
			assert!(date(text, day_first, None).is_none(), "{text}");
		}
		assert_eq!(read("5/2/2024", Some(DateOrder::MonthDayYear)).unwrap(), "2024-05-02");
	}

	#[test]
	fn months_as_words() {
		for (text, expected) in [
			("October 06, 1989", "1989-10-06"),
			("6 October 1989", "1989-10-06"),
			("Oct 6 1989", "1989-10-06"),
			("6th Sept. 1989", "1989-09-06"),
			("May 1, 2020 10:30", "2020-05-01"),
			("18-Dec-17", "2017-12-18"),
			("18-Dec-45", "1945-12-18"),
		] {
			assert_eq!(read(text, None).as_deref(), Some(expected), "{text}");
		}
		for text in
			["October 1989", "31 June 2020", "Mayor 6 1989", "6 Ma 1989", "May 6 989"]
		{
			assert_eq!(read(text, None), None, "{text}");
		}
	}

	#[test]
	fn two_digit_years_need_the_first_year() {
		let month_first = Some(DateOrder::MonthDayYear);
		assert_eq!(date("09-28-93", month_first, None), None);
		for (text, first, expected) in [
			("09-28-93", 1927, "1993-09-28"),
			("7/16/26", 1927, "2026-07-16"),
			("07-16-27", 1927, "1927-07-16"),
			("07-16-27", 1930, "2027-07-16"),
			("16-Jul-28", 1927, "1928-07-16"),
			("01.02.00", 1901, "2000-01-02"),
		] {
			let (day, how) = date(text, month_first, Some(first)).unwrap();
			assert_eq!(day.unwrap().to_string(), expected, "{text} from {first}");
			assert_eq!(how, Written::ShortYear);
		}
		// 29 February only in a leap year; a four-digit year is not touched
		assert_eq!(date("02-29-93", month_first, Some(1927)), None);
		assert_eq!(date("02-28-1893", month_first, Some(1927)).unwrap().1, Written::Typed);
		// they also show which way round the column is
		let v = column(&["05-02-93", "09-28-93"]);
		assert_eq!(date_order(&v, DateOrder::DayMonthYear, Some(1927)), month_first);
	}

	#[test]
	fn a_list_of_names_finds_and_suggests() {
		let list = NameList::new(&column(&[
			"Riverside",
			"Hill  Top",
			"",
			"riverside",
			"Marina",
			"Marino",
			"Ward 1",
		]));
		assert_eq!(list.find(" RIVERSIDE "), Some("Riverside"), "the first spelling");
		assert_eq!(list.find("Riversde"), None);
		assert_eq!(list.like("Riversde", 3), ["Riverside"]);
		assert_eq!(list.like("Hilltop", 3), ["Hill Top"]);
		// two are as close: both are shown, the person knows which
		assert_eq!(list.like("Marine", 3), ["Marina", "Marino"]);
		assert_eq!(list.like("Marine", 1).len(), 1);
		assert!(list.like("Ward 2", 3).is_empty(), "another number is another place");
	}

	#[test]
	fn a_tie_takes_the_spelling_with_capitals_and_small_letters() {
		let v = column(&[
			"NEW JOHN", "New John", "crystal", "Crystal", "LAB", "lab", "LAB",
		]);
		let t = tidy(&v, &[], &vec![true; v.len()]);
		assert_eq!(
			t.values,
			column(&[
				"New John", "New John", "Crystal", "Crystal", "LAB", "LAB", "LAB"
			])
		);
	}

	#[test]
	fn a_column_with_both_orders_gives_only_the_sure_dates() {
		let both = column(&["25/12/2024", "12-25-2024", "5/2/2024", "6/6/2024"]);
		let order = date_order(&both, DateOrder::DayMonthYear, None);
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
			"South Dakota",
			"South Dakota",
			"North Dakota",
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
