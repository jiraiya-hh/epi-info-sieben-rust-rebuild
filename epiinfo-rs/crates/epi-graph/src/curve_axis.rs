//! The axis of an epidemic curve with many months or epi weeks, and what each
//! bar is called: made so that no one has to count bars.

use super::{text_w, Frame, Palette};
use std::fmt::Write;

const FONT: &str = r#"font-family="'Noto Sans', 'Noto Sans Myanmar', sans-serif""#;

/// Days from 1970-01-01 to a calendar date (Howard Hinnant's method).
fn days_of(y: i64, m: i64, d: i64) -> i64 {
	let y = if m <= 2 { y - 1 } else { y };
	let era = y.div_euclid(400);
	let day_of_year = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
	let year = y - era * 400;
	era * 146_097 + year * 365 + year / 4 - year / 100 + day_of_year - 719_468
}

/// The calendar date of a day number.
fn date_of(days: i64) -> (i64, i64, i64) {
	let z = days + 719_468;
	let era = z.div_euclid(146_097);
	let day = z.rem_euclid(146_097);
	let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
	let day_of_year = day - (365 * year + year / 4 - year / 100);
	let m = (5 * day_of_year + 2) / 153;
	let month = if m < 10 { m + 3 } else { m - 9 };
	let y = year + era * 400 + i64::from(month <= 2);
	(y, month, day_of_year - (153 * m + 2) / 5 + 1)
}

/// The day number of a label such as 2022-11-07.
fn day_of(label: &str) -> Option<i64> {
	let mut parts = label.splitn(3, '-').map(|p| p.parse::<i64>().ok());
	let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
	let days = days_of(y, m, d);
	(date_of(days) == (y, m, d)).then_some(days)
}

/// The first days of the bars, when each bar is one week.
fn weeks(bins: &[String]) -> Option<Vec<i64>> {
	let days: Vec<i64> = bins.iter().map(|b| day_of(b)).collect::<Option<_>>()?;
	(days.len() > 1 && days.windows(2).all(|w| w[1] - w[0] == 7)).then_some(days)
}

/// The epi year and week that start on this day. Only for Monday (WHO, ISO)
/// and Sunday (CDC): a week from any other day has no such number. The year is
/// that of the week's fourth day, as in EPIWEEK().
fn epi_week_of(start: i64) -> Option<(i32, u32)> {
	// 1970-01-01 was a Thursday
	if !matches!((start + 4).rem_euclid(7), 0 | 1) {
		return None;
	}
	let fourth = start + 3;
	let year = date_of(fourth).0;
	Some((year as i32, ((fourth - days_of(year, 1, 1)) / 7 + 1) as u32))
}

/// The epi year and week of a week's first day, such as 2022-11-07.
pub fn epi_week(first_day: &str) -> Option<(i32, u32)> {
	epi_week_of(day_of(first_day)?)
}

/// What each bar is called where there is room to say it: a week with its
/// number and both its ends, anything else by its label.
pub(crate) fn names(bins: &[String]) -> Vec<String> {
	let Some(weeks) = weeks(bins) else { return bins.to_vec() };
	let name = |(first, start): (&String, &i64)| {
		let (y, m, d) = date_of(start + 6);
		let days = format!("{first} to {y}-{m:02}-{d:02}");
		match epi_week_of(*start) {
			Some((year, week)) => format!("Week {week} of {year}, {days}"),
			None => days,
		}
	};
	bins.iter().zip(&weeks).map(name).collect()
}

/// The (year, month) of each label, when all are months such as 2022-12.
fn year_months(labels: &[String]) -> Option<Vec<(i32, u32)>> {
	let read = |label: &String| {
		let (year, month) = label.split_once('-')?;
		let month =
			month.parse().ok().filter(|m| month.len() == 2 && (1..=12).contains(m))?;
		Some((year.parse().ok()?, month))
	};
	labels.iter().map(read).collect()
}

/// Months or epi weeks under their bars and the years once below. False when
/// the bars are neither.
pub(crate) fn draw(o: &mut String, f: &Frame, p: &Palette, bins: &[String], slot: f64) -> bool {
	let epi_weeks = || weeks(bins)?.into_iter().map(epi_week_of).collect::<Option<Vec<_>>>();
	let parts = if let Some(months) = year_months(bins) {
		month_row(o, f, p, &months, slot);
		months
	} else if let Some(weeks) = epi_weeks() {
		week_row(o, f, p, &weeks, slot);
		weeks
	} else {
		return false;
	};
	year_row(o, f, p, &parts, slot);
	true
}

fn under_bar(o: &mut String, f: &Frame, p: &Palette, x: f64, text: &str) {
	let y = f.bottom + 14.0;
	writeln!(o, r#"<text x="{x:.2}" y="{y:.2}" text-anchor="middle" {FONT} font-size="11" fill="{}">{text}</text>"#, p.ink2).unwrap();
}

/// Jan, or J where bars are thin. Where even a letter has no room, only
/// January, April, July and October have one.
fn month_row(o: &mut String, f: &Frame, p: &Palette, months: &[(i32, u32)], slot: f64) {
	let letters = if slot >= text_w("May", 11.0) + 4.0 { 3 } else { 1 };
	let room = 9.0;
	for (i, (_, month)) in months.iter().enumerate() {
		if slot < room && (slot * 3.0 < room || month % 3 != 1) {
			continue;
		}
		let at = (*month as usize - 1) * 3;
		let name = &"JanFebMarAprMayJunJulAugSepOctNovDec"[at..at + letters];
		under_bar(o, f, p, f.left + slot * (i as f64 + 0.5), name);
	}
}

/// Every week's number where it has room, else weeks 1, 5, 10, 15 and so on,
/// or 1, 10, 20 for some years.
fn week_row(o: &mut String, f: &Frame, p: &Palette, weeks: &[(i32, u32)], slot: f64) {
	let room = text_w("52", 11.0) + 3.0;
	let step = [1, 5, 10].into_iter().find(|n| slot * f64::from(*n) >= room + slot);
	let step = if slot >= room { Some(1) } else { step };
	writeln!(
		o,
		r#"<text x="{:.2}" y="{:.2}" text-anchor="end" {FONT} font-size="11" fill="{}">Week</text>"#,
		f.left - 4.0,
		f.bottom + 14.0,
		p.muted
	)
	.unwrap();
	for (i, (_, week)) in weeks.iter().enumerate() {
		let near_new_year = *week > 1 && f64::from(53 - week) * slot < room;
		let shown = match step {
			Some(1) => true,
			Some(n) => (*week == 1 || week % n == 0) && !near_new_year,
			None => false,
		};
		if shown {
			let x = f.left + slot * (i as f64 + 0.5);
			under_bar(o, f, p, x, &week.to_string());
		}
	}
}

fn year_row(o: &mut String, f: &Frame, p: &Palette, parts: &[(i32, u32)], slot: f64) {
	let mut start = 0;
	for year in parts.chunk_by(|a, b| a.0 == b.0) {
		let end = start + year.len();
		if start > 0 {
			let x = f.left + slot * start as f64;
			writeln!(
				o,
				r#"<line x1="{x:.2}" x2="{x:.2}" y1="{:.2}" y2="{:.2}" stroke="{}" stroke-width="1"/>"#,
				f.bottom,
				f.bottom + 32.0,
				p.axis
			)
			.unwrap();
		}
		let label = year[0].0.to_string();
		let x = f.left + slot * (start + end) as f64 / 2.0;
		// a year with only a bar or two may have no room for its name
		if text_w(&label, 13.0) <= slot * year.len() as f64 {
			writeln!(o, r#"<text x="{x:.2}" y="{:.2}" text-anchor="middle" {FONT} font-size="13" fill="{}">{label}</text>"#, f.bottom + 30.0, p.ink2).unwrap();
		}
		start = end;
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Every day of 1900 to 2100 comes back as itself.
	#[test]
	fn calendar_goes_both_ways() {
		assert_eq!((days_of(1970, 1, 1), days_of(2000, 3, 1)), (0, 11_017));
		for day in days_of(1900, 1, 1)..days_of(2100, 1, 1) {
			let (y, m, d) = date_of(day);
			assert_eq!(days_of(y, m, d), day);
		}
		assert_eq!(day_of("2023-02-29"), None);
	}

	#[test]
	fn weeks_are_named_with_both_ends() {
		let bins = |a: &str, b: &str| [a.to_string(), b.to_string()];
		assert_eq!(
			names(&bins("2022-12-26", "2023-01-02")),
			[
				"Week 52 of 2022, 2022-12-26 to 2023-01-01",
				"Week 1 of 2023, 2023-01-02 to 2023-01-08"
			]
		);
		// weeks from a Wednesday are not epi weeks: no number is made up
		assert_eq!(names(&bins("2022-11-02", "2022-11-09"))[0], "2022-11-02 to 2022-11-08");
		assert_eq!(names(&bins("2022-11-02", "2022-11-03"))[0], "2022-11-02");
	}
}
