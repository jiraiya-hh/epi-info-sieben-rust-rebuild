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

fn tokens(s: &str) -> Vec<Tok> {
	// Myanmar digits as 0-9; a zero typed between letters is an O (M0NTH)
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

/// An age in years and how it was written; `None` when unclear.
pub fn years(s: &str) -> Option<(f64, Form)> {
	let toks = tokens(s);
	let (mut total, mut units, mut twelfths) = (0.0, Vec::new(), false);
	let mut waiting: Option<Unit> = None; // "Miezi 8": the unit comes first
	let mut i = 0;
	while i < toks.len() {
		match &toks[i] {
			Tok::Num(a) => {
				let a = *a;
				if !a.is_finite() {
					return None;
				}
				// a fraction: 18/12 months, 3/52 weeks, 10/365 days
				if let (Some(Tok::Slash), Some(Tok::Num(b))) =
					(toks.get(i + 1), toks.get(i + 2))
				{
					let u = match *b as i64 {
						12 => Unit::Month,
						52 => Unit::Week,
						365 => Unit::Day,
						_ => return None, // 1/3: a third of what?
					};
					// "1/12 MONTH": a fraction and a unit word: unclear
					if matches!(toks.get(i + 3), Some(Tok::Word(w)) if unit(w).is_some())
					{
						return None;
					}
					total += u.years(a);
					units.push(u);
					twelfths = true;
					i += 3;
					continue;
				}
				let u = match toks.get(i + 1) {
					Some(Tok::Word(w)) if unit(w).is_some() => {
						i += 1;
						unit(w)
					}
					_ => waiting.take().or(Some(Unit::Year)),
				}?;
				// a bare number after a month or week part ("6 months 2"): unclear
				if u == Unit::Year && units.iter().any(|&x| x != Unit::Year) {
					return None;
				}
				total += u.years(a);
				units.push(u);
				i += 1;
			}
			Tok::Word(w) => {
				match unit(w) {
					Some(u) if matches!(toks.get(i + 1), Some(Tok::Num(_))) => {
						waiting = Some(u)
					}
					// a unit with no number, or a word that is not a unit ("adult")
					_ if matches!(w.as_str(), "and" | "na" | "") => {}
					_ => return None,
				}
				i += 1;
			}
			Tok::Slash => i += 1, // "1Y/3/12": a separator after a unit
		}
	}
	if units.is_empty() || !(0.0..=OLDEST).contains(&total) {
		return None;
	}
	let has = |u: Unit| units.contains(&u);
	let form = if twelfths && has(Unit::Month) {
		Form::Twelfths
	} else if has(Unit::Week) || has(Unit::Day) {
		Form::WeeksDays
	} else if has(Unit::Month) && has(Unit::Year) {
		Form::YearsMonths
	} else if has(Unit::Month) {
		Form::Months
	} else {
		Form::Years
	};
	Some((total, form))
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
