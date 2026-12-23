//! Calendar dates and date-times without a date library: days (or seconds)
//! since 1970-01-01, with Howard Hinnant's civil-calendar conversions. No
//! time zones: values are taken as recorded, as Epi Info does.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
	/// Days since 1970-01-01 (negative before).
	pub days: i32,
}

impl Date {
	/// `None` for an impossible date such as 2023-02-30.
	pub fn from_ymd(y: i32, m: u32, d: u32) -> Option<Date> {
		if !(1..=12).contains(&m) || d == 0 || d > days_in_month(y, m) {
			return None;
		}
		let y = i64::from(y) - i64::from(m <= 2);
		let era = if y >= 0 { y } else { y - 399 } / 400;
		let yoe = y - era * 400;
		let mp = (m as i32 + 9) % 12;
		let doy = i64::from((153 * mp + 2) / 5 + d as i32 - 1);
		let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
		Some(Date { days: (era * 146_097 + doe - 719_468).try_into().ok()? })
	}

	pub fn ymd(self) -> (i32, u32, u32) {
		let z = i64::from(self.days) + 719_468;
		let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
		let doe = z - era * 146_097;
		let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
		let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
		let mp = (5 * doy + 2) / 153;
		let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
		let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
		let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
		(y as i32, m, d)
	}

	/// Shift by whole calendar months, clamping the day to the destination month.
	pub fn add_months(self, months: i32) -> Option<Date> {
		let (year, month, day) = self.ymd();
		let index = i64::from(year) * 12 + i64::from(month) - 1 + i64::from(months);
		let year = index.div_euclid(12) as i32;
		let month = index.rem_euclid(12) as u32 + 1;
		Date::from_ymd(year, month, day.min(days_in_month(year, month)))
	}

	/// Excel's "d-mmm-yy" display: `18-Dec-17`, `9-Jan-2018`, `18/Dec/2017`.
	/// The month is a word, so day and month cannot be mixed up; a two-digit
	/// year follows Excel (00–29 → 2000s, 30–99 → 1900s).
	fn parse_month_word(s: &str) -> Option<Date> {
		const MONTHS: [&str; 12] = [
			"jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct",
			"nov", "dec",
		];
		let mut it = s.split(['-', '/']);
		let (d, m, y) = (it.next()?, it.next()?, it.next()?);
		if it.next().is_some() || m.len() < 3 || !m.chars().all(|c| c.is_ascii_alphabetic())
		{
			return None;
		}
		let m = m.to_ascii_lowercase();
		let month = MONTHS.iter().position(|name| m.starts_with(name))? as u32 + 1;
		let year: i32 = match y.len() {
			2 => {
				let yy: i32 = y.parse().ok()?;
				if yy < 30 {
					2000 + yy
				} else {
					1900 + yy
				}
			}
			4 => y.parse().ok()?,
			_ => return None,
		};
		Date::from_ymd(year, month, d.parse().ok()?)
	}

	/// A date limit saved with a form: YYYY-MM-DD, or month first as Epi Info 7
	/// writes them, 1/15/2011 or 01-15-2011.
	pub fn parse_limit(s: &str) -> Option<Date> {
		Date::parse(s).or_else(|| DateOrder::MonthDayYear.read(s))
	}

	/// Parse the date part of common forms: `2009-04-12`, `2009-04-12 00:00:00`,
	/// `2009-04-12T08:30:00`, `4/12/2009` (US month/day/year, as Epi Info
	/// exports). Two-digit years are not accepted (ambiguous).
	pub fn parse(s: &str) -> Option<Date> {
		let s = s.trim();
		let date_part = s.split([' ', 'T']).next()?;
		if let Some(d) = Date::parse_month_word(date_part) {
			return Some(d);
		}
		if let Some((y, rest)) = date_part.split_once('-') {
			let (m, d) = rest.split_once('-')?;
			if y.len() != 4 {
				return None;
			}
			return Date::from_ymd(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?);
		}
		let (m, d, y) = slashed(date_part)?;
		Date::from_ymd(y, m, d)
	}
}

/// How people write a date by hand. Projects always store YYYY-MM-DD;
/// this only decides how a typed 10/12/2026 is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DateOrder {
	/// 10/12/2026 is 10 December (most of the world).
	#[default]
	DayMonthYear,
	/// 10/12/2026 is 12 October (United States).
	MonthDayYear,
	/// Only 2026-12-10.
	YearMonthDay,
}

/// The three numbers of 4/12/2009, as written; `None` for any other text.
fn slashed(date_part: &str) -> Option<(u32, u32, i32)> {
	let mut it = date_part.split('/');
	let (a, b, y) = (it.next()?, it.next()?, it.next()?);
	if it.next().is_some() || y.len() != 4 {
		return None;
	}
	Some((a.parse().ok()?, b.parse().ok()?, y.parse().ok()?))
}

fn date_part(s: &str) -> &str {
	s.trim().split([' ', 'T']).next().unwrap_or_default()
}

thread_local! {
	static TYPING: std::cell::Cell<DateOrder> = const { std::cell::Cell::new(DateOrder::DayMonthYear) };
}

/// How this person writes dates (Display > Typing dates), for the files read
/// on this thread. Projects store YYYY-MM-DD and do not depend on it.
pub fn set_typing(order: DateOrder) {
	TYPING.with(|t| t.set(order));
}

pub fn typing() -> DateOrder {
	TYPING.with(std::cell::Cell::get)
}

/// What a reader should tell the person about a column of 05/02/2026 dates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DateNote {
	/// Every date could be read both ways: the Display setting decided.
	Either { order: DateOrder, example: String, read: Date },
	/// The dates only work in an order other than the Display setting.
	Other { order: DateOrder, example: String },
	/// Some dates only work day first, others only month first.
	Mixed,
	/// Most values are dates, but this one is not, so all stay text.
	NotDate { example: String },
	/// Dates written 05.02.2026 or 05-02-2026.
	OtherSign { example: String },
	/// Dates with a two-digit year.
	ShortYear { example: String },
	/// The Display setting is YYYY-MM-DD and nothing shows which way round.
	Unknown { example: String },
}

impl DateNote {
	pub fn text(&self, column: &str) -> String {
		let first = |o: &DateOrder| match o {
			DateOrder::MonthDayYear => "month first",
			_ => "day first",
		};
		match self {
			DateNote::Either { order, example, read } => format!(
				"{column}: dates read {} ({example} is {}). They could also be read the other way; if so, change Display > Typing dates and open the data again.",
				first(order),
				read.words()
			),
			DateNote::Other { order, example } => format!(
				"{column}: dates read {}, because {example} is a date only that way.",
				first(order)
			),
			DateNote::Mixed => format!(
				"{column}: kept as text, because some dates are day first and others month first. Correct them in the file."
			),
			DateNote::NotDate { example } => format!(
				"{column}: kept as text, because \"{example}\" is not a real date. Correct it in the file, or use TXTTODATE({column}), which leaves it missing."
			),
			DateNote::OtherSign { example } => format!(
				"{column}: kept as text ({example}). To use it as dates: DMY({column}) if the day comes first, MDY({column}) if the month does."
			),
			DateNote::ShortYear { example } => format!(
				"{column}: kept as text, because {example} has a two-digit year. Write the year with four digits to use it as dates."
			),
			DateNote::Unknown { example } => format!(
				"{column}: kept as text, because {example} could be day first or month first. Choose the order in Display > Typing dates and open the data again."
			),
		}
	}
}

/// How to read a column's dates written with slashes; other values are
/// ignored. The order is `None` when they cannot be read safely.
pub fn written_order<'a>(
	values: impl Iterator<Item = &'a str>,
	typing: DateOrder,
) -> (Option<DateOrder>, Option<DateNote>) {
	use DateOrder::{DayMonthYear, MonthDayYear, YearMonthDay};
	let (mut only_day, mut only_month, mut either) = (None, None, None);
	for value in values {
		let part = date_part(value);
		let Some((a, b, y)) = slashed(part) else { continue };
		match (Date::from_ymd(y, b, a), Date::from_ymd(y, a, b)) {
			(Some(_), None) if only_day.is_none() => only_day = Some(part),
			(None, Some(_)) if only_month.is_none() => only_month = Some(part),
			(Some(d), Some(m)) if d != m && either.is_none() => {
				either = Some((part, d, m));
			}
			_ => {}
		}
		if only_day.is_some() && only_month.is_some() {
			return (None, Some(DateNote::Mixed));
		}
	}
	let sure = only_day.map(|e| (DayMonthYear, e)).or(only_month.map(|e| (MonthDayYear, e)));
	if let Some((order, example)) = sure {
		let note = (order != typing)
			.then(|| DateNote::Other { order, example: example.to_string() });
		return (Some(order), note);
	}
	// 05/05/2026 is the same day both ways
	let Some((example, day_first, month_first)) = either else {
		return (Some(DayMonthYear), None);
	};
	let example = example.to_string();
	let read = match typing {
		DayMonthYear => day_first,
		MonthDayYear => month_first,
		YearMonthDay => return (None, Some(DateNote::Unknown { example })),
	};
	(Some(typing), Some(DateNote::Either { order: typing, example, read }))
}

/// Three numbers as in a date (5/2/2026, 05.02.2026, 5-2-26) that make a real
/// date one way or the other: the sign between them and the year's digits.
fn date_like(s: &str) -> Option<(char, usize)> {
	let part = date_part(s);
	let sign = part.chars().find(|c| !c.is_ascii_digit())?;
	let mut it = part.split(sign);
	let (a, b, y) = (it.next()?, it.next()?, it.next()?);
	let digits = |s: &str, n: usize| s.len() <= n && s.bytes().all(|c| c.is_ascii_digit());
	if !matches!(sign, '/' | '.' | '-')
		|| it.next().is_some()
		|| !digits(a, 2)
		|| !digits(b, 2)
		|| !digits(y, 4)
		|| !matches!(y.len(), 2 | 4)
	{
		return None;
	}
	let (a, b, year) = (a.parse().ok()?, b.parse().ok()?, y.parse::<i32>().ok()?);
	let year = if y.len() == 2 { 2000 + year } else { year };
	Date::from_ymd(year, b, a).or(Date::from_ymd(year, a, b))?;
	Some((sign, y.len()))
}

/// Why a column of mostly dates stays text; `None` for ordinary text.
pub fn unread_dates<'a>(values: impl Iterator<Item = &'a str>) -> Option<DateNote> {
	let (mut all, mut dates) = (0_usize, 0_usize);
	let (mut bad, mut sign, mut short) = (None, None, None);
	for value in values {
		all += 1;
		if !value.as_bytes().first().is_some_and(u8::is_ascii_digit) {
			bad = bad.or(Some(value));
			continue;
		}
		match date_like(value) {
			Some((_, 2)) => short = short.or(Some(value)),
			Some(('.' | '-', _)) => sign = sign.or(Some(value)),
			Some(_) => {}
			None if Date::parse(value).is_some() => {}
			None => {
				bad = bad.or(Some(value));
				continue;
			}
		}
		dates += 1;
	}
	if dates * 2 <= all {
		return None;
	}
	let example = |s: &str| s.trim().to_string();
	short.map(|s| DateNote::ShortYear { example: example(s) })
		.or(sign.map(|s| DateNote::OtherSign { example: example(s) }))
		.or(bad.map(|s| DateNote::NotDate { example: example(s) }))
}

impl DateOrder {
	pub const ALL: [DateOrder; 3] =
		[DateOrder::DayMonthYear, DateOrder::MonthDayYear, DateOrder::YearMonthDay];

	/// As shown to people (and as the box's hint).
	pub fn label(self) -> &'static str {
		match self {
			DateOrder::DayMonthYear => "DD/MM/YYYY",
			DateOrder::MonthDayYear => "MM/DD/YYYY",
			DateOrder::YearMonthDay => "YYYY-MM-DD",
		}
	}

	/// The saved setting's text, and back.
	pub fn name(self) -> &'static str {
		match self {
			DateOrder::DayMonthYear => "dmy",
			DateOrder::MonthDayYear => "mdy",
			DateOrder::YearMonthDay => "ymd",
		}
	}

	pub fn from_name(s: &str) -> Option<DateOrder> {
		DateOrder::ALL.into_iter().find(|o| o.name() == s.trim())
	}

	/// A date written this way: 10/12/2026, 12/10/2026 or 2026-12-10.
	pub fn write(self, d: Date) -> String {
		let (y, m, day) = d.ymd();
		match self {
			DateOrder::DayMonthYear => format!("{day:02}/{m:02}/{y:04}"),
			DateOrder::MonthDayYear => format!("{m:02}/{day:02}/{y:04}"),
			DateOrder::YearMonthDay => d.to_string(),
		}
	}

	pub fn write_datetime(self, value: DateTime) -> String {
		let (h, m, s) = value.time();
		let day = self.write(value.date());
		if s == 0 {
			format!("{day} {h:02}:{m:02}")
		} else {
			format!("{day} {h:02}:{m:02}:{s:02}")
		}
	}

	/// [`Date::parse`], but 5/2/2026 is read in this order only.
	pub fn parse(self, s: &str) -> Option<Date> {
		let Some((a, b, y)) = slashed(date_part(s)) else { return Date::parse(s) };
		match self {
			DateOrder::DayMonthYear => Date::from_ymd(y, b, a),
			DateOrder::MonthDayYear => Date::from_ymd(y, a, b),
			DateOrder::YearMonthDay => None,
		}
	}

	/// One value on its own (typed, or in a condition): this order, or the
	/// other where 25/12/2026 or 12/25/2026 is a date only that way.
	pub fn parse_one(self, s: &str) -> Option<Date> {
		let alone = written_order(std::iter::once(s), self).0?;
		alone.parse(s)
	}

	/// [`DateTime::parse`] with the date part read by [`DateOrder::parse_one`].
	pub fn parse_one_time(self, s: &str) -> Option<DateTime> {
		let order = written_order(std::iter::once(s), self).0?;
		order.parse_time(s)
	}

	/// [`DateTime::parse`], but 5/2/2026 14:30 is read in this order only.
	pub fn parse_time(self, s: &str) -> Option<DateTime> {
		DateTime::parse_with(s, |part| self.parse(part))
	}

	/// A date typed by hand: YYYY-MM-DD always works; otherwise three
	/// numbers with / . or - between, in this order, with a 4-digit year
	/// (so nothing is read while the year is still being typed).
	pub fn read(self, s: &str) -> Option<Date> {
		let parts: Vec<&str> = s.trim().split(['/', '.', '-']).collect();
		let [a, b, c] = parts.as_slice() else { return None };
		let num = |x: &str| x.parse::<u32>().ok();
		if a.len() == 4 {
			return Date::from_ymd(a.parse().ok()?, num(b)?, num(c)?);
		}
		if c.len() != 4 {
			return None;
		}
		let (day, month) = match self {
			DateOrder::DayMonthYear => (a, b),
			DateOrder::MonthDayYear => (b, a),
			DateOrder::YearMonthDay => return None,
		};
		Date::from_ymd(c.parse().ok()?, num(month)?, num(day)?)
	}
}

impl Date {
	/// "10 Dec 2026": a date nobody can read the wrong way round.
	pub fn words(self) -> String {
		const MONTHS: [&str; 12] = [
			"Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct",
			"Nov", "Dec",
		];
		let (y, m, d) = self.ymd();
		format!("{d} {} {y}", MONTHS[(m - 1) as usize])
	}
}

#[cfg(test)]
mod order_tests {
	use super::*;

	#[test]
	fn a_column_of_written_dates_is_read_one_way() {
		use DateOrder::{DayMonthYear as Dmy, MonthDayYear as Mdy, YearMonthDay as Ymd};
		let order = |v: &[&str], typing| written_order(v.iter().copied(), typing);
		let both = ["05/02/2026", "03/11/2026"];
		assert_eq!(order(&both, Dmy).0, Some(Dmy));
		assert_eq!(order(&both, Mdy).0, Some(Mdy));
		let (none, note) = order(&both, Ymd);
		assert!(none.is_none() && matches!(note, Some(DateNote::Unknown { .. })));
		let said = order(&both, Dmy).1.unwrap().text("Onset");
		assert!(said.contains("day first (05/02/2026 is 5 Feb 2026)"), "{said}");
		// one date that only works one way settles the column
		assert_eq!(order(&["05/02/2026", "25/12/2026"], Dmy), (Some(Dmy), None));
		let us = order(&["05/02/2026", "12/25/2026"], Dmy);
		assert_eq!(us.0, Some(Mdy));
		assert!(us.1.unwrap().text("Onset").contains("month first, because 12/25/2026"));
		assert_eq!(
			order(&["25/12/2026", "12/25/2026"], Dmy),
			(None, Some(DateNote::Mixed))
		);
		// a column that stays text says why, but ordinary text says nothing
		let why = |v: &[&str]| unread_dates(v.iter().copied()).map(|n| n.text("Onset"));
		let one = why(&["05/02/2026", "31/02/2026", "06/02/2026"]).unwrap();
		assert!(one.contains("\"31/02/2026\" is not a real date"), "{one}");
		assert!(why(&["05.02.2026", "06.02.2026"]).unwrap().contains("DMY(Onset)"));
		assert!(why(&["05-02-2026"]).unwrap().contains("MDY(Onset)"));
		assert!(why(&["5/2/26", "6/2/26"]).unwrap().contains("two-digit year"));
		assert_eq!(why(&["Dawei", "05/02/2026", "Ye"]), None);
		assert_eq!(why(&["09-123-4567", "1.2.3", "12/80"]), None);
		// limits as Epi Info 7 saves them
		assert_eq!(Date::parse_limit("01-15-2011"), Date::from_ymd(2011, 1, 15));
		// nothing to say when it cannot matter
		assert_eq!(order(&["05/05/2026", "2026-02-05"], Dmy).1, None);
		// one value alone
		let feb5 = Date::from_ymd(2026, 2, 5);
		assert_eq!(Dmy.parse_one("05/02/2026"), feb5);
		assert_eq!(Mdy.parse_one("02/05/2026"), feb5);
		assert_eq!(Ymd.parse_one("2026-02-05"), feb5);
		assert_eq!(Mdy.parse_one("25/12/2026"), Date::from_ymd(2026, 12, 25));
		assert_eq!(Dmy.parse_one("31/02/2026"), None);
		let t = Dmy.parse_one_time("05/02/2026 2:30 PM").unwrap();
		assert_eq!((Some(t.date()), t.time()), (feb5, (14, 30, 0)));
	}

	#[test]
	fn excel_month_word_dates() {
		let d = |s| Date::parse(s).map(Date::ymd);
		assert_eq!(d("18-Dec-17"), Some((2017, 12, 18)));
		assert_eq!(d("9-Jan-2018"), Some((2018, 1, 9)));
		assert_eq!(d("18/Dec/2017"), Some((2017, 12, 18)));
		assert_eq!(d("1-sept-45"), Some((1945, 9, 1)));
		assert_eq!(d("31-Feb-20"), None);
		assert_eq!(d("18-Dex-17"), None);
		assert_eq!(DateTime::parse("21-Dec-17 09:30").map(|t| t.time()), Some((9, 30, 0)));
	}

	#[test]
	fn typed_dates_in_each_order() {
		let dec10 = Date::from_ymd(2026, 12, 10);
		assert_eq!(DateOrder::DayMonthYear.read("10/12/2026"), dec10);
		assert_eq!(DateOrder::DayMonthYear.read("10.12.2026"), dec10);
		assert_eq!(DateOrder::MonthDayYear.read("12/10/2026"), dec10);
		assert_eq!(DateOrder::YearMonthDay.read("2026-12-10"), dec10);
		assert_eq!(DateOrder::DayMonthYear.read("2026-12-10"), dec10);
		assert_eq!(DateOrder::YearMonthDay.read("10/12/2026"), None);
		assert_eq!(
			DateOrder::DayMonthYear.read("10/12/202"),
			None,
			"year still being typed"
		);
		assert_eq!(DateOrder::DayMonthYear.read("31/02/2026"), None);
		assert_eq!(dec10.unwrap().words(), "10 Dec 2026");
		assert_eq!(DateOrder::from_name("mdy"), Some(DateOrder::MonthDayYear));
	}
}

/// A date with a time of day, as seconds since 1970-01-01 00:00:00.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime {
	pub seconds: i64,
}

impl DateTime {
	/// Local wall time for the form's Today button and SYSTEMDATE/SYSTEMTIME.
	pub fn local_now() -> Self {
		Self::local(std::time::SystemTime::now())
	}

	/// Local wall time of a system time (a file's change time for FILEDATE).
	pub fn local(at: std::time::SystemTime) -> Self {
		let seconds =
			at.duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs() as i64);
		#[cfg(any(unix, windows))]
		{
			let timestamp = seconds as libc::time_t;
			let mut out = std::mem::MaybeUninit::<libc::tm>::uninit();
			// Both OS routines write to the supplied buffer and report failure explicitly.
			#[cfg(unix)]
			let ok = unsafe { !libc::localtime_r(&timestamp, out.as_mut_ptr()).is_null() };
			#[cfg(windows)]
			let ok = unsafe { libc::localtime_s(out.as_mut_ptr(), &timestamp) == 0 };
			if ok {
				// SAFETY: the OS call initialized out on success.
				let tm = unsafe { out.assume_init() };
				if let Some(date) = Date::from_ymd(
					tm.tm_year + 1900,
					(tm.tm_mon + 1) as u32,
					tm.tm_mday as u32,
				) {
					return Self {
						seconds: i64::from(date.days) * 86400
							+ i64::from(
								tm.tm_hour * 3600
									+ tm.tm_min * 60 + tm.tm_sec,
							),
					};
				}
			}
		}
		Self { seconds }
	}

	pub fn new(date: Date, hour: u32, minute: u32, second: u32) -> Option<DateTime> {
		(hour < 24 && minute < 60 && second < 60).then(|| DateTime {
			seconds: date.days as i64 * 86_400
				+ (hour * 3600 + minute * 60 + second) as i64,
		})
	}

	pub fn date(self) -> Date {
		Date { days: self.seconds.div_euclid(86_400) as i32 }
	}

	/// (hour, minute, second)
	pub fn time(self) -> (u32, u32, u32) {
		let s = self.seconds.rem_euclid(86_400) as u32;
		(s / 3600, s / 60 % 60, s % 60)
	}

	/// Hours from `self` to `later` (negative if `later` is earlier).
	pub fn hours_until(self, later: DateTime) -> f64 {
		(later.seconds - self.seconds) as f64 / 3600.0
	}

	/// Parse a date with an optional time: `1940-04-18 22:00:00`,
	/// `1940-04-18T22:00`, `4/18/1940 10:00 PM`, `4/18/1940 22:00:00`. A date
	/// alone is midnight. `None` if the time is malformed.
	pub fn parse(s: &str) -> Option<DateTime> {
		DateTime::parse_with(s, Date::parse)
	}

	fn parse_with(s: &str, read: impl Fn(&str) -> Option<Date>) -> Option<DateTime> {
		let s = s.trim();
		let (date_part, rest) = match s.find([' ', 'T']) {
			Some(i) => (&s[..i], s[i + 1..].trim()),
			None => (s, ""),
		};
		let date = read(date_part)?;
		if rest.is_empty() {
			return DateTime::new(date, 0, 0, 0);
		}
		let (clock, ampm) = match rest.rsplit_once(' ') {
			Some((c, m))
				if m.eq_ignore_ascii_case("am") || m.eq_ignore_ascii_case("pm") =>
			{
				(c.trim(), Some(m.eq_ignore_ascii_case("pm")))
			}
			_ => (rest, None),
		};
		let mut it = clock.split(':');
		let h: u32 = it.next()?.trim().parse().ok()?;
		let m: u32 = it.next().unwrap_or("0").trim().parse().ok()?;
		// Seconds may carry a fraction ("00.000"): keep whole seconds.
		let sec: u32 =
			it.next().map_or(Some(0), |x| x.trim().split('.').next()?.parse().ok())?;
		if it.next().is_some() {
			return None;
		}
		let h = match ampm {
			Some(pm) if (1..=12).contains(&h) => (h % 12) + if pm { 12 } else { 0 },
			Some(_) => return None,
			None => h,
		};
		DateTime::new(date, h, m, sec)
	}

	/// Whether the text is a date-time with a time other than midnight. Epi
	/// Info writes plain dates as "1940-04-18 00:00:00", so midnight alone
	/// does not make a column date-time.
	pub fn has_time(s: &str) -> bool {
		DateTime::parse(s).is_some_and(|t| t.time() != (0, 0, 0))
	}
}

impl fmt::Display for DateTime {
	/// `1940-04-18 22:00`, with seconds only when not zero.
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		let (h, m, s) = self.time();
		if s == 0 {
			write!(f, "{} {h:02}:{m:02}", self.date())
		} else {
			write!(f, "{} {h:02}:{m:02}:{s:02}", self.date())
		}
	}
}

fn days_in_month(y: i32, m: u32) -> u32 {
	match m {
		1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
		4 | 6 | 9 | 11 => 30,
		_ if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
		_ => 28,
	}
}

impl fmt::Display for Date {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		let (y, m, d) = self.ymd();
		write!(f, "{y:04}-{m:02}-{d:02}")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn round_trips_and_known_days() {
		assert_eq!(Date::from_ymd(1970, 1, 1).unwrap().days, 0);
		assert_eq!(Date::from_ymd(2000, 3, 1).unwrap().days, 11_017);
		for days in -800_000..800_000 {
			let d = Date { days };
			let (y, m, dd) = d.ymd();
			assert_eq!(Date::from_ymd(y, m, dd), Some(d));
		}
	}

	#[test]
	fn date_times() {
		let t = DateTime::parse("1940-04-18 22:00:00").unwrap();
		assert_eq!(t.to_string(), "1940-04-18 22:00");
		assert_eq!(DateTime::parse("4/18/1940 10:00 PM"), Some(t));
		assert_eq!(DateTime::parse("1940-04-18T22:00"), Some(t));
		assert_eq!(
			DateTime::parse("4/18/1940 12:30 AM").unwrap().to_string(),
			"1940-04-18 00:30"
		);
		let onset = DateTime::parse("1940-04-19 00:30").unwrap();
		assert_eq!(DateTime::parse("1940-04-18 18:30").unwrap().hours_until(onset), 6.0);
		assert_eq!(DateTime::parse("1940-04-18 25:00"), None);
		assert!(DateTime::has_time("1940-04-18 22:00") && !DateTime::has_time("1940-04-18"));
		assert!(!DateTime::has_time("1940-04-18 00:00:00"));
		assert_eq!(
			DateTime::parse("1969-12-31 23:00").unwrap().date().to_string(),
			"1969-12-31"
		);
	}

	#[test]
	fn parses_epi_info_forms() {
		let want = Date::from_ymd(2009, 4, 12);
		assert_eq!(Date::parse("2009-04-12"), want);
		assert_eq!(Date::parse("2009-04-12 00:00:00"), want);
		assert_eq!(Date::parse("4/12/2009"), want);
		assert_eq!(Date::parse("2009-02-29"), None);
		assert_eq!(Date::parse("12/4/09"), None);
		assert_eq!(Date::parse("Yes"), None);
	}
}
