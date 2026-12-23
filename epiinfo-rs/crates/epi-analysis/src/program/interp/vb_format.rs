//! FORMAT(): the Visual Basic patterns Epi Info uses.

use super::*;

/// `x` with `decimals` places, rounded half away from zero (as ROUND and
/// Visual Basic do, not the binary 3.5649...).
pub(super) fn vb_fixed(x: f64, decimals: usize) -> String {
	let p = 10f64.powi(decimals as i32);
	format!("{:.*}", decimals, (x * p).round() / p)
}

/// `x` with thousands separators and `decimals` places.
pub(super) fn vb_group(x: f64, decimals: usize) -> String {
	let s = vb_fixed(x.abs(), decimals);
	let (int, frac) = s.split_once('.').map_or((s.as_str(), ""), |(a, b)| (a, b));
	let mut out = String::new();
	for (k, ch) in int.chars().enumerate() {
		if k > 0 && (int.len() - k) % 3 == 0 {
			out.push(',');
		}
		out.push(ch);
	}
	let sign =
		if x < 0.0 && s.chars().any(|c| c.is_ascii_digit() && c != '0') { "-" } else { "" };
	if frac.is_empty() {
		format!("{sign}{out}")
	} else {
		format!("{sign}{out}.{frac}")
	}
}

/// A date-time pattern such as "dd/MM/yyyy HH:mm" applied to `dt`;
/// `None` for no date or a letter the pattern language lacks.
pub(super) fn vb_date_pat(dt: Option<DateTime>, p: &str, named: bool) -> Option<String> {
	let t = dt?;
	let (y, mo, d) = t.date().ymd();
	let (h, mi, s) = t.time();
	const MONTHS: [&str; 12] = [
		"January",
		"February",
		"March",
		"April",
		"May",
		"June",
		"July",
		"August",
		"September",
		"October",
		"November",
		"December",
	];
	const WEEKDAYS: [&str; 7] =
		["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
	let weekday = WEEKDAYS[weekday_index(t.date()) as usize];
	let mut after_hour = false;
	let mut out = String::new();
	let chars: Vec<char> = p.chars().collect();
	let mut i = 0;
	while i < chars.len() {
		let c = chars[i];
		let run = chars[i..].iter().take_while(|x| **x == c).count();
		let piece = match (c, run) {
			('y', 4..) => format!("{y:04}"),
			('y', _) => format!("{:02}", y.rem_euclid(100)),
			('m' | 'M', 4..) => MONTHS[mo as usize - 1].to_string(),
			('m' | 'M', 3) => MONTHS[mo as usize - 1][..3].to_string(),
			('m', 2) if after_hour => format!("{mi:02}"),
			('m', 1) if after_hour => mi.to_string(),
			('m' | 'M', 2) => format!("{mo:02}"),
			('m' | 'M', _) => mo.to_string(),
			('d', 4) => weekday.to_string(),
			('d', 3) => weekday[..3].to_string(),
			('d', 2) => format!("{d:02}"),
			('d', 1) => d.to_string(),
			('H' | 'h', _) => {
				let hour = if named && c == 'h' { (h + 11) % 12 + 1 } else { h };
				if run == 2 {
					format!("{hour:02}")
				} else {
					hour.to_string()
				}
			}
			('n', 2) => format!("{mi:02}"),
			('n', _) => mi.to_string(),
			('s', 2) => format!("{s:02}"),
			('s', _) => s.to_string(),
			(other, r) if !other.is_ascii_alphabetic() => {
				std::iter::repeat_n(other, r).collect()
			}
			_ => return None,
		};
		if c.is_ascii_alphabetic() {
			// VB also reads m and mm after an hour as minutes.
			after_hour = matches!(c, 'h' | 'H');
		}
		out.push_str(&piece);
		i += run;
	}
	Some(out)
}

/// FORMAT as Visual Basic's Strings.Format (what CDC calls): the named
/// formats of the user guide, and simple patterns such as "0.00", "#,##0",
/// "0%", "yyyy-MM-dd" or "dd/MM/yyyy HH:mm". `None` for anything else.
pub(super) fn vb_format(v: &Val, spec: &str) -> Option<String> {
	let num = num(v);
	let fixed = vb_fixed;
	let group = vb_group;
	let dt = as_datetime(v);
	let date_pat = |p: &str| vb_date_pat(dt, p, true);
	let s = spec.trim();
	Some(match s.to_ascii_lowercase().as_str() {
		"general number" => show(&Val::Num(num?)),
		"currency" => group(num?, 2),
		"fixed" => fixed(num?, 2),
		"standard" => group(num?, 2),
		"percent" => format!("{}%", fixed(num? * 100.0, 2)),
		"scientific" => {
			let x = num?;
			let e = if x == 0.0 { 0 } else { x.abs().log10().floor() as i32 };
			format!(
				"{:.2}E{}{:02}",
				x / 10f64.powi(e),
				if e < 0 { "-" } else { "+" },
				e.abs()
			)
		}
		"yes/no" => {
			if num? != 0.0 {
				"Yes".into()
			} else {
				"No".into()
			}
		}
		"true/false" => {
			if num? != 0.0 {
				"True".into()
			} else {
				"False".into()
			}
		}
		"on/off" => {
			if num? != 0.0 {
				"On".into()
			} else {
				"Off".into()
			}
		}
		"general date" => {
			let t = dt?;
			if t.time() == (0, 0, 0) {
				date_pat("M/d/yyyy")?
			} else {
				date_pat("M/d/yyyy h:mm:ss")?
					+ if t.time().0 < 12 { " AM" } else { " PM" }
			}
		}
		"long date" => date_pat("MMMM d, yyyy")?,
		"medium date" => date_pat("dd-MMM-yy")?,
		"short date" => date_pat("M/d/yyyy")?,
		"long time" | "medium time" => {
			let t = dt?;
			date_pat("h:mm:ss")? + if t.time().0 < 12 { " AM" } else { " PM" }
		}
		"short time" => date_pat("HH:mm")?,
		_ if s.chars().all(|c| "0#,.%".contains(c)) && s.contains(['0', '#']) => {
			let x = num? * if s.ends_with('%') { 100.0 } else { 1.0 };
			let body = s.trim_end_matches('%');
			let decimals = body.split_once('.').map_or(0, |(_, f)| {
				f.chars().filter(|c| *c == '0' || *c == '#').count()
			});
			let mut t = if body.contains(',') {
				group(x, decimals)
			} else {
				fixed(x, decimals)
			};
			if s.ends_with('%') {
				t.push('%');
			}
			t
		}
		_ if dt.is_some() && s.chars().any(|c| "yMdHhmns".contains(c)) => {
			vb_date_pat(dt, s, false)?
		}
		_ => return None,
	})
}
