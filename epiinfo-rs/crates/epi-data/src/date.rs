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
		const MONTHS: [&str; 12] =
			["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
		let mut it = s.split(['-', '/']);
		let (d, m, y) = (it.next()?, it.next()?, it.next()?);
		if it.next().is_some() || m.len() < 3 || !m.chars().all(|c| c.is_ascii_alphabetic()) {
			return None;
		}
		let m = m.to_ascii_lowercase();
		let month = MONTHS.iter().position(|name| m.starts_with(name))? as u32 + 1;
		let year: i32 = match y.len() {
			2 => {
				let yy: i32 = y.parse().ok()?;
				if yy < 30 { 2000 + yy } else { 1900 + yy }
			}
			4 => y.parse().ok()?,
			_ => return None,
		};
		Date::from_ymd(year, month, d.parse().ok()?)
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
		let mut it = date_part.split('/');
		let (m, d, y) = (it.next()?, it.next()?, it.next()?);
		if it.next().is_some() || y.len() != 4 {
			return None;
		}
		Date::from_ymd(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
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
		let s = s.trim();
		let (date_part, rest) = match s.find([' ', 'T']) {
			Some(i) => (&s[..i], s[i + 1..].trim()),
			None => (s, ""),
		};
		let date = Date::parse(date_part)?;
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
