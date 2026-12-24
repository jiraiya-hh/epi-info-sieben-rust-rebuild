//! CLEANAGE: ages as people write them on forms ("8 MONTH", "1yr, 3months",
//! "18/12", "Miezi 8", "၈ လ") read as years. Anything unclear is not guessed:
//! it becomes missing and is listed, so a person decides.

/// How a value was written, for the report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Form {
	Years,
	Months,
	YearsMonths,
	Twelfths,
	WeeksDays,
}

impl Form {
	pub fn label(self) -> &'static str {
		match self {
			Form::Years => "Read as years",
			Form::Months => "Read as months",
			Form::YearsMonths => "Years and months",
			Form::Twelfths => "Written as x/12",
			Form::WeeksDays => "Weeks or days",
		}
	}
}

/// Oldest age accepted; above it the value is a typo, not an age.
const OLDEST: f64 = 120.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Unit {
	Year,
	Month,
	Week,
	Day,
}

impl Unit {
	fn years(self, n: f64) -> f64 {
		match self {
			Unit::Year => n,
			Unit::Month => n / 12.0,
			Unit::Week => n * 7.0 / 365.25,
			Unit::Day => n / 365.25,
		}
	}
}

/// English, Swahili and Myanmar words for the units (lower case).
fn unit(word: &str) -> Option<Unit> {
	Some(match word {
		"y" | "yr" | "yrs" | "year" | "years" | "yo" | "mwaka" | "miaka" | "နှစ်" => {
			Unit::Year
		}
		"m" | "mo" | "mos" | "mon" | "mth" | "mths" | "mnth" | "mnths" | "month"
		| "months" | "miezi" | "mwezi" | "လ" => Unit::Month,
		"w" | "wk" | "wks" | "week" | "weeks" | "wiki" | "ပတ်" => Unit::Week,
		"d" | "day" | "days" | "siku" | "ရက်" => Unit::Day,
		_ => return None,
	})
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
	Num(f64),
	Word(String),
	Slash,
}

/// The numbers, words and slashes of an age. Myanmar digits are read as 0-9, and
/// a zero typed between letters is an O (M0NTH).
fn tokens(s: &str) -> Vec<Tok> {
	let chars: Vec<char> = s
		.trim()
		.to_lowercase()
		.chars()
		.map(|c| match c {
			'\u{1040}'..='\u{1049}' => char::from(b'0' + (c as u32 - 0x1040) as u8),
			_ => c,
		})
		.collect();
	let letter = |c: char| c.is_alphabetic() || ('\u{1000}'..='\u{109F}').contains(&c);
	let mut out = Vec::new();
	let mut i = 0;
	while i < chars.len() {
		let c = chars[i];
		let zero_in_word = c == '0'
			&& i > 0 && letter(chars[i - 1])
			&& chars.get(i + 1).is_some_and(|&n| letter(n));
		if letter(c) || zero_in_word {
			let mut w = String::new();
			while i < chars.len()
				&& (letter(chars[i])
					|| (chars[i] == '0'
						&& i > 0 && letter(chars[i - 1]) && chars
						.get(i + 1)
						.is_some_and(|&n| letter(n))))
			{
				w.push(if chars[i] == '0' { 'o' } else { chars[i] });
				i += 1;
			}
			out.push(Tok::Word(w.trim_end_matches('.').to_string()));
		} else if c.is_ascii_digit() {
			let start = i;
			while i < chars.len()
				&& (chars[i].is_ascii_digit()
					|| (chars[i] == '.'
						&& chars.get(i + 1)
							.is_some_and(char::is_ascii_digit)))
			{
				i += 1;
			}
			let n: String = chars[start..i].iter().collect();
			out.push(Tok::Num(n.parse().unwrap_or(f64::NAN)));
		} else {
			if c == '/' {
				out.push(Tok::Slash);
			}
			i += 1;
		}
	}
	out
}

/// An age in years and how it was written; `None` when unclear, such as
/// "adult" (no number), "1/3" (a third of what?) or "6 months 2" (2 of what?).
/// Slashes between parts are separators ("1Y/3/12"), and a unit may come
/// before its number ("Miezi 8").
pub fn years(s: &str) -> Option<(f64, Form)> {
	let toks = tokens(s);
	let (mut total, mut units, mut twelfths) = (0.0, Vec::new(), false);
	let mut waiting: Option<Unit> = None;
	let mut i = 0;
	while i < toks.len() {
		match &toks[i] {
			Tok::Num(a) if !a.is_finite() => return None,
			Tok::Num(a) => {
				let (u, used) = match &toks[i + 1..] {
					[Tok::Slash, Tok::Num(below), rest @ ..] => {
						twelfths = true;
						(fraction_unit(*below, rest)?, 3)
					}
					_ => number_unit(&toks[i..], &mut waiting, &units)?,
				};
				total += u.years(*a);
				units.push(u);
				i += used;
			}
			Tok::Word(w) => {
				match unit(w) {
					Some(u) if matches!(toks.get(i + 1), Some(Tok::Num(_))) => {
						waiting = Some(u)
					}
					_ if matches!(w.as_str(), "and" | "na" | "") => {}
					_ => return None,
				}
				i += 1;
			}
			Tok::Slash => i += 1,
		}
	}
	if units.is_empty() || !(0.0..=OLDEST).contains(&total) {
		return None;
	}
	Some((total, form(&units, twelfths)))
}

/// The unit of a fraction with this number `below` the line: 18/12 is months,
/// 3/52 weeks, 10/365 days. `None` when unclear: another number, or a unit
/// word after it as well ("1/12 MONTH").
fn fraction_unit(below: f64, rest: &[Tok]) -> Option<Unit> {
	if matches!(rest.first(), Some(Tok::Word(w)) if unit(w).is_some()) {
		return None;
	}
	match below as i64 {
		12 => Some(Unit::Month),
		52 => Some(Unit::Week),
		365 => Some(Unit::Day),
		_ => None,
	}
}

/// The unit of the number at the start of `toks`, and how many tokens the two
/// take: the word after it, else the word that was `waiting` before it, else
/// years. `None` for years after a smaller unit ("6 months 2"): unclear.
fn number_unit(toks: &[Tok], waiting: &mut Option<Unit>, before: &[Unit]) -> Option<(Unit, usize)> {
	let after = match toks.get(1) {
		Some(Tok::Word(w)) => unit(w),
		_ => None,
	};
	let (u, used) = match after {
		Some(u) => (u, 2),
		None => (waiting.take().unwrap_or(Unit::Year), 1),
	};
	let unclear = u == Unit::Year && before.iter().any(|&x| x != Unit::Year);
	(!unclear).then_some((u, used))
}

/// How an age with these units was written.
fn form(units: &[Unit], twelfths: bool) -> Form {
	let has = |u: Unit| units.contains(&u);
	if twelfths && has(Unit::Month) {
		Form::Twelfths
	} else if has(Unit::Week) || has(Unit::Day) {
		Form::WeeksDays
	} else if has(Unit::Month) && has(Unit::Year) {
		Form::YearsMonths
	} else if has(Unit::Month) {
		Form::Months
	} else {
		Form::Years
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn y(s: &str) -> Option<f64> {
		years(s).map(|(v, _)| (v * 100.0).round() / 100.0)
	}

	#[test]
	fn ages_as_written_on_forms() {
		assert_eq!(y("32"), Some(32.0));
		assert_eq!(y("2.5"), Some(2.5));
		assert_eq!(y("8 MONTH"), Some(0.67));
		assert_eq!(y("9MONTH"), Some(0.75));
		assert_eq!(y("9M0NTH"), Some(0.75));
		assert_eq!(y("7months"), Some(0.58));
		assert_eq!(y("1yr, 3months"), Some(1.25));
		assert_eq!(y("2YRS 9MONTH"), Some(2.75));
		assert_eq!(y("1& 6MONTH"), Some(1.5));
		assert_eq!(y("18/12"), Some(1.5));
		assert_eq!(y("1Y4/12"), Some(1.33));
		assert_eq!(y("1Y/3/12"), Some(1.25));
		assert_eq!(y("1. 9/12"), Some(1.75));
		assert_eq!(y("Miezi 8"), Some(0.67));
		assert_eq!(y("miaka 2 na miezi 6"), Some(2.5));
		assert_eq!(y("3 weeks"), Some(0.06));
		assert_eq!(y("၈ လ"), Some(0.67));
		assert_eq!(y("၂ နှစ်"), Some(2.0));
	}

	#[test]
	fn unclear_values_are_not_guessed() {
		for s in [
			"1/3 MONTH",
			"1/6 MONTH",
			"1/12 MONTH",
			"adult",
			"",
			"months",
			"250",
			"6 months 2",
		] {
			assert_eq!(years(s), None, "{s}");
		}
	}

	#[test]
	fn the_form_is_reported() {
		assert_eq!(years("32").unwrap().1, Form::Years);
		assert_eq!(years("8 MONTH").unwrap().1, Form::Months);
		assert_eq!(years("1yr, 3months").unwrap().1, Form::YearsMonths);
		assert_eq!(years("18/12").unwrap().1, Form::Twelfths);
		assert_eq!(years("5 days").unwrap().1, Form::WeeksDays);
	}
}
