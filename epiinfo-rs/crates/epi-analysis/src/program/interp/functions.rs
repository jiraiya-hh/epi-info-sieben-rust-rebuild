//! Epi Info's functions.

use super::*;

impl Call<'_> {
	/// The call must have exactly `n` values.
	fn argc(&self, n: usize) -> Result<(), String> {
		if self.a.len() == n {
			Ok(())
		} else {
			Err(format!(
				"{}() takes {n} value{}",
				self.f,
				if n == 1 { "" } else { "s" }
			))
		}
	}

	fn num(&self, v: &Val) -> Result<f64, String> {
		num(v).ok_or_else(|| format!("{}(): {} is not a number", self.f, show(v)))
	}

	fn date(&self, v: &Val) -> Result<DateTime, String> {
		as_datetime(v).ok_or_else(|| format!("{}(): {} is not a date", self.f, show(v)))
	}
}

/// Epi Info functions. Each group answers `None` for names it does not know.
pub(super) fn call(f: &str, a: &[Val], note: &mut dyn FnMut(&str)) -> Result<Val, String> {
	if a.iter().any(|v| matches!(v, Val::Missing)) && f != "SYSTEMDATE" && f != "SYSTEMTIME" {
		return Ok(Val::Missing);
	}
	let c = Call { f, a };
	if let Some(v) = call_stats(&c, note)? {
		return Ok(v);
	}
	let groups: [CallGroup; 4] = [call_math, call_text, call_date, call_system];
	for group in groups {
		if let Some(v) = group(&c)? {
			if f == "TXTTODATE" && matches!(v, Val::Missing) {
				let written = show_text(&a[0]);
				if !written.trim().is_empty() {
					note(&format!("\"{written}\" is not a real date, so it is missing."));
				}
			}
			return Ok(v);
		}
	}
	Err(format!("{f}() is not a function this version knows"))
}

/// Statistics: z-scores, probabilities, random numbers.
pub(super) fn call_stats(c: &Call, note: &mut dyn FnMut(&str)) -> Result<Option<Val>, String> {
	let (f, a) = (c.f, c.a);
	Ok(Some(match c.f {
		"ZSCORE" => {
			c.argc(5)?;
			use epi_stats::anthstat::{enter, Missing, Sex};
			let number = |v: &Val| match v {
				Val::Text(t) => t.trim().parse::<f64>().ok(),
				_ => num(v),
			};
			let (Some(x), Some(key)) = (number(&a[2]), number(&a[3])) else {
				note("ZSCORE needs numeric measurements.");
				return Ok(Some(Val::Missing));
			};
			let sex = match number(&a[4]) {
				Some(1.) => Sex::Boy,
				Some(2.) => Sex::Girl,
				_ => {
					note("ZSCORE needs sex code 1 or 2.");
					return Ok(Some(Val::Missing));
				}
			};
			let reference = show_text(&a[0]);
			let metric = show_text(&a[1]);
			match enter::score(&reference, &metric, x, key, sex)? {
				Some(z) => Val::Num(z),
				None => {
					if ["WHO 2007", "WHO GROWTH REFERENCE"]
						.iter()
						.any(|r| reference.trim().eq_ignore_ascii_case(r))
						&& (0.0..61.).contains(&key)
					{
						note(Missing::UseWho2006.message());
					} else {
						note(&format!("No applicable {reference} row for {metric}. Check the indicator, units and reference range."));
					}
					Val::Missing
				}
			}
		}
		"PFROMZ" => {
			c.argc(1)?;
			let z = match &a[0] {
				Val::Text(t) => t.trim().parse().ok(),
				v => num(v),
			};
			z.and_then(epi_stats::anthstat::enter::percentile)
				.map_or(Val::Missing, Val::Num)
		}
		"RND" => {
			// CDC Rule_Rnd: Random.Next(max) or Next(min, max) — a whole number, max excluded
			if !(1..=2).contains(&a.len()) {
				return Err(
					"RND takes a maximum, or a minimum and a maximum".into()
				);
			}
			let (lo, hi) = if a.len() == 2 {
				(c.num(&a[0])?.trunc(), c.num(&a[1])?.trunc())
			} else {
				(0.0, c.num(&a[0])?.trunc())
			};
			if hi <= lo {
				Val::Num(lo)
			} else {
				Val::Num(lo + (random_unit() * (hi - lo)).floor())
			}
		}
		"POISSONLCL" | "POISSONUCL" => {
			// CDC Rule_POISSON?CL_Func: exact limits from chi-square (CDC bisects its own approximation)
			c.argc(1)?;
			poisson_limit(c.num(&a[0])?, f == "POISSONUCL")
				.map_or(Val::Missing, Val::Num)
		}
		_ => return Ok(None),
	}))
}

/// Arithmetic and rounding.
pub(super) fn call_math(c: &Call) -> Result<Option<Val>, String> {
	let (f, a) = (c.f, c.a);
	Ok(Some(match c.f {
		"COS" | "SIN" | "TAN" => {
			c.argc(1)?;
			let x = c.num(&a[0])?;
			Val::Num(match f {
				"COS" => x.cos(),
				"SIN" => x.sin(),
				_ => x.tan(),
			})
		}
		"STEP" => {
			// CDC Rule_Step: 0 if the first is below the second, else 1
			c.argc(2)?;
			Val::Num(if c.num(&a[0])? < c.num(&a[1])? { 0.0 } else { 1.0 })
		}
		"ROUND" => {
			// CDC Rule_Round: Math.Round(x, digits, MidpointRounding.AwayFromZero)
			if !(1..=2).contains(&a.len()) {
				return Err(
					"ROUND takes a number and an optional number of decimals"
						.into(),
				);
			}
			let x = c.num(&a[0])?;
			match a.get(1).map(|v| c.num(v)).transpose()? {
				Some(d) if d >= 1.0 => {
					// as .NET: scale by 10^digits, round half away from zero, scale back
					let p = 10f64.powi(d.min(15.0) as i32);
					Val::Num((x * p).round() / p)
				}
				_ => Val::Num(x.round()),
			}
		}
		"TRUNC" => {
			c.argc(1)?;
			Val::Num(c.num(&a[0])?.trunc())
		}
		"ABS" => {
			c.argc(1)?;
			Val::Num(c.num(&a[0])?.abs())
		}
		"EXP" => {
			c.argc(1)?;
			Val::Num(c.num(&a[0])?.exp())
		}
		"LN" | "LOG" | "SQRT" => {
			c.argc(1)?;
			let x = c.num(&a[0])?;
			let v = match f {
				"LN" => x.ln(),
				"LOG" => x.log10(),
				_ => x.sqrt(),
			};
			if v.is_finite() {
				Val::Num(v)
			} else {
				Val::Missing
			}
		}
		_ => return Ok(None),
	}))
}

/// Text functions.
pub(super) fn call_text(c: &Call) -> Result<Option<Val>, String> {
	let a = c.a;
	Ok(Some(match c.f {
		"FORMAT" => {
			// CDC: Microsoft.VisualBasic.Strings.Format; one value = as text
			if !(1..=2).contains(&a.len()) {
				return Err("FORMAT takes a value and an optional format".into());
			}
			match a.get(1) {
				None => Val::Text(show(&a[0])),
				Some(spec) => Val::Text(
					vb_format(&a[0], &show_text(spec)).ok_or_else(|| {
						format!("FORMAT: \"{}\" is not a format this version knows", show_text(spec))
					})?,
				),
			}
		}
		"FINDTEXT" => {
			// CDC Rule_FindText: 1-based position of the first text in the second, ignoring case; 0 if absent
			c.argc(2)?;
			let (sought, text) =
				(show(&a[0]).to_lowercase(), show(&a[1]).to_lowercase());
			Val::Num(
				text.find(&sought)
					.map_or(0.0, |b| text[..b].chars().count() as f64 + 1.0),
			)
		}
		"STRLEN" => {
			c.argc(1)?;
			Val::Num(show(&a[0]).chars().count() as f64)
		}
		"LINEBREAK" => {
			c.argc(0)?;
			Val::Text("\n".into())
		}
		"UPPERCASE" => {
			c.argc(1)?;
			Val::Text(show(&a[0]).to_uppercase())
		}
		"TRIM" => {
			// not in Epi Info 7. As in Excel, repeated spaces inside become
			// one; split_whitespace also takes the no-break space of web pages
			c.argc(1)?;
			let t = show(&a[0]).split_whitespace().collect::<Vec<_>>().join(" ");
			if t.is_empty() {
				Val::Missing
			} else {
				Val::Text(t)
			}
		}
		"PROPERCASE" => {
			// not in Epi Info 7; as PROPER in Excel, but Ng'ombe stays Ng'ombe
			c.argc(1)?;
			Val::Text(crate::program::tidy::proper_case(&show(&a[0])))
		}
		"REPLACE" => {
			// not in Epi Info 7; as SUBSTITUTE in Excel, capitals count
			c.argc(3)?;
			let (text, old) = (show(&a[0]), show(&a[1]));
			let t = if old.is_empty() {
				text
			} else {
				text.replace(&old, &show(&a[2]))
			};
			if t.is_empty() {
				Val::Missing
			} else {
				Val::Text(t)
			}
		}
		"LOWERCASE" => {
			c.argc(1)?;
			Val::Text(show(&a[0]).to_lowercase())
		}
		"SUBSTRING" => {
			c.argc(3)?;
			let s: Vec<char> = show(&a[0]).chars().collect();
			let start = (c.num(&a[1])? as usize).max(1) - 1;
			let len = c.num(&a[2])?.max(0.0) as usize;
			Val::Text(s.iter().skip(start).take(len).collect())
		}
		"TXTTONUM" => {
			c.argc(1)?;
			crate::program::text_to_number(&show(&a[0])).map_or(Val::Missing, Val::Num)
		}
		_ => return Ok(None),
	}))
}

pub(super) fn ordered_date(order: DateOrder, text: &str) -> Option<Date> {
	// The form reader also accepts a leading year in DMY and MDY mode.
	let first = text.trim().split(['/', '-', '.']).next()?;
	if (first.len() == 4) != (order == DateOrder::YearMonthDay) {
		return None;
	}
	order.read(text)
}

pub(super) fn weekday_index(date: Date) -> i32 {
	// 1970-01-01 was a Thursday.
	(date.days.rem_euclid(7) + 4) % 7
}

pub(super) fn quarter(month: u32) -> u32 {
	(month - 1) / 3 + 1
}

pub(super) fn floor_date(date: Date, unit: &str, first: f64) -> Option<Date> {
	let (year, month, _) = date.ymd();
	match unit.to_ascii_lowercase().as_str() {
		"week" if (1.0..=7.0).contains(&first) && first.fract() == 0.0 => {
			let offset = (weekday_index(date) + 1 - first as i32).rem_euclid(7);
			Some(Date { days: date.days.checked_sub(offset)? })
		}
		"month" => Date::from_ymd(year, month, 1),
		"quarter" => Date::from_ymd(year, (quarter(month) - 1) * 3 + 1, 1),
		"year" => Date::from_ymd(year, 1, 1),
		_ => None,
	}
}

/// The date functions Epi Info 7 lacks: DMY, MDY and YMD, FLOORDATE, ADDMONTHS,
/// WEEKDAY and QUARTER. `None` when the function is none of these.
pub(super) fn call_calendar(c: &Call) -> Result<Option<Val>, String> {
	let (f, a) = (c.f, c.a);
	if let Some(order) = DateOrder::from_name(&f.to_ascii_lowercase()) {
		c.argc(1)?;
		// a column READ already took as dates
		if let Val::Date(_) = a[0] {
			return Ok(Some(a[0].clone()));
		}
		if let Val::DateTime(t) = a[0] {
			return Ok(Some(Val::Date(t.date())));
		}
		return Ok(Some(
			ordered_date(order, &show_text(&a[0])).map_or(Val::Missing, Val::Date)
		));
	}
	match f {
		"FLOORDATE" if !(2..=3).contains(&a.len()) => {
			return Err("FLOORDATE takes a date, a unit and an optional first weekday (1–7).".into());
		}
		"FLOORDATE" => {}
		"ADDMONTHS" => c.argc(2)?,
		"WEEKDAY" | "QUARTER" => c.argc(1)?,
		_ => return Ok(None),
	}
	let Some(time) = as_datetime(&a[0]) else { return Ok(Some(Val::Missing)) };
	let date = time.date();
	Ok(Some(match f {
		"FLOORDATE" => {
			let first = a.get(2).map_or(Some(1.0), num);
			first.and_then(|first| floor_date(date, &show_text(&a[1]), first))
				.map_or(Val::Missing, Val::Date)
		}
		"ADDMONTHS" => num(&a[1])
			.filter(|n| {
				n.fract() == 0.0
					&& (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(n)
			})
			.and_then(|n| date.add_months(n as i32))
			.map_or(Val::Missing, Val::Date),
		"WEEKDAY" => Val::Num(f64::from(weekday_index(date) + 1)),
		_ => Val::Num(f64::from(quarter(date.ymd().1))),
	}))
}

pub(in crate::program) fn excel_serial_date(serial: f64) -> Option<Date> {
	let day = serial.floor();
	// Excel assigns serial 60 to a day that never existed.
	if day == 60.0 {
		return None;
	}
	// The Unix epoch is serial 25,569 after Excel inserts the extra day.
	let epoch = if day < 61.0 { 25_568.0 } else { 25_569.0 };
	let days = day - epoch;
	(f64::from(i32::MIN)..=f64::from(i32::MAX))
		.contains(&days)
		.then_some(Date { days: days as i32 })
}

/// Dates made from text or numbers: EXCELDATE, TXTTODATE, NUMTOTIME, NUMTODATE,
/// EPIWEEK and EPIYEARWEEK.
pub(super) fn call_date_convert(c: &Call) -> Result<Option<Val>, String> {
	let (f, a) = (c.f, c.a);
	Ok(Some(match c.f {
		"EXCELDATE" => {
			c.argc(1)?;
			num(&a[0]).and_then(excel_serial_date).map_or(Val::Missing, Val::Date)
		}
		"TXTTODATE" => {
			// CDC Rule_TxtToDate: DateTime.TryParse, else the text unchanged
			c.argc(1)?;
			let t = show(&a[0]);
			// 1/12/2024 the way the person writes dates (.NET reads it by
			// the computer's culture); US order falls through to parse below
			let order = DATE_ORDER.with(std::cell::Cell::get).unwrap_or_default();
			let date_part = t.trim().split([' ', 'T']).next().unwrap_or_default();
			if date_part.contains('/') && order == epi_data::DateOrder::DayMonthYear {
				// 25/12/2024 or 1/12/2024 day first; 12/25/2024 (no 25th
				// month) still reads, the only way it can
				if let Some(d) = order.read(date_part) {
					return Ok(Some(Val::Date(d)));
				}
			}
			let ymd_slash = || {
				let mut it = t.trim().split('/');
				let (y, m, d) = (it.next()?, it.next()?, it.next()?);
				(y.len() == 4 && it.next().is_none()).then_some(())?;
				Date::from_ymd(y.parse().ok()?, m.parse().ok()?, d.parse().ok()?)
			};
			match (DateTime::parse(&t), ymd_slash()) {
				(Some(x), _) if x.time() == (0, 0, 0) => Val::Date(x.date()),
				(Some(x), _) => Val::DateTime(x),
				(None, Some(d)) => Val::Date(d),
				_ => crate::program::tidy::month_word_date(&t, None, true)
					.map_or(Val::Missing, |(d, _)| Val::Date(d)),
			}
		}
		"NUMTOTIME" => {
			// CDC Rule_NumToTime: a time of day (here on the first day, shown as a time)
			c.argc(3)?;
			let (h, m, s) = (c.num(&a[0])?, c.num(&a[1])?, c.num(&a[2])?);
			if [h, m, s].iter().any(|x| x.fract() != 0.0 || *x < 0.0) {
				Val::Missing
			} else {
				DateTime::new(Date { days: 0 }, h as u32, m as u32, s as u32)
					.map_or(Val::Missing, |t| {
						Val::Text(format!(
							"{:02}:{:02}:{:02}",
							t.time().0,
							t.time().1,
							t.time().2
						))
					})
			}
		}
		"NUMTODATE" => {
			c.argc(3)?;
			Date::from_ymd(
				c.num(&a[0])? as i32,
				c.num(&a[1])? as u32,
				c.num(&a[2])? as u32,
			)
			.map_or(Val::Missing, Val::Date)
		}
		"EPIWEEK" | "EPIYEARWEEK" => {
			if !(1..=2).contains(&a.len()) {
				return Err(format!(
					"{f} takes a date and an optional first weekday (1–7)."
				));
			}
			let date = c.date(&a[0])?.date();
			let first = match a.get(1).map(|v| c.num(v)).transpose()? {
				Some(day) if (1.0..=7.).contains(&day) && day.fract() == 0. => day as i32 - 1,
				None => 0,
				_ => {
					return Err("The first weekday must be 1 (Sunday) through 7 (Saturday).".into())
				}
			};
			// The fourth day of a week determines its epidemiological year.
			let start = date.days - (weekday_index(date) - first).rem_euclid(7);
			let year = Date { days: start + 3 }.ymd().0;
			let jan4 = Date::from_ymd(year, 1, 4).unwrap().days;
			let week = 1 + (start - (jan4 - (jan4 + 4 - first).rem_euclid(7))) / 7;
			if f == "EPIWEEK" {
				Val::Num(week.into())
			} else {
				Val::Text(format!("{year}:{week:02}"))
			}
		}
		_ => return call_calendar(c),
	}))
}

/// Seconds since midnight for clock text in a Time field or CSV column.
fn clock_seconds(v: &Val) -> Option<u32> {
	let Val::Text(t) = v else { return None };
	let (hour, rest) = t.trim().split_once(':')?;
	let (minute, second) = rest.split_once(':').unwrap_or((rest, "0"));
	let (h, m, s) = (
		hour.parse::<u32>().ok()?,
		minute.parse::<u32>().ok()?,
		second.parse::<u32>().ok()?,
	);
	(h < 24 && m < 60 && s < 60).then(|| h * 3600 + m * 60 + s)
}

/// Dates and times (made from text or numbers: [`call_date_convert`]).
pub(super) fn call_date(c: &Call) -> Result<Option<Val>, String> {
	let (f, a) = (c.f, c.a);
	Ok(Some(match c.f {
		"HOUR" | "MINUTE" | "SECOND" => {
			c.argc(1)?;
			let (h, m, s) = c.date(&a[0])?.time();
			Val::Num(match f {
				"HOUR" => h,
				"MINUTE" => m,
				_ => s,
			} as f64)
		}
		"HOURS" | "MINUTES" | "SECONDS" | "DAYS" => {
			c.argc(2)?;
			let clocks = if f == "DAYS" {
				(None, None)
			} else {
				(clock_seconds(&a[0]), clock_seconds(&a[1]))
			};
			let s = match clocks {
				(Some(from), Some(to)) => f64::from(to) - f64::from(from),
				(Some(_), None) if as_datetime(&a[1]).is_some() => {
					return Err(format!("{f}(): use two times or two dates"));
				}
				(None, Some(_)) if as_datetime(&a[0]).is_some() => {
					return Err(format!("{f}(): use two times or two dates"));
				}
				_ => (c.date(&a[1])?.seconds - c.date(&a[0])?.seconds) as f64,
			};
			Val::Num(match f {
				"HOURS" => s / 3600.0,
				"MINUTES" => s / 60.0,
				"SECONDS" => s,
				_ => (s / 86_400.0).floor(),
			})
		}
		"MONTHS" | "YEARS" => {
			c.argc(2)?;
			let (from, to) = (c.date(&a[0])?, c.date(&a[1])?);
			let ((y1, m1, d1), (y2, m2, d2)) = (from.date().ymd(), to.date().ymd());
			let mut months = (y2 - y1) * 12 + m2 as i32 - m1 as i32;
			if d2 < d1 {
				months -= 1; // completed months only
			}
			Val::Num(if f == "MONTHS" {
				months as f64
			} else {
				(months.div_euclid(12)) as f64
			})
		}
		"YEAR" | "MONTH" | "DAY" => {
			c.argc(1)?;
			let (y, m, d) = c.date(&a[0])?.date().ymd();
			Val::Num(match f {
				"YEAR" => y as f64,
				"MONTH" => m as f64,
				_ => d as f64,
			})
		}
		"SYSTEMDATE" => Val::Date(DateTime::local_now().date()),
		"SYSTEMTIME" => Val::DateTime(DateTime::local_now()),
		_ => return call_date_convert(c),
	}))
}

/// Files, the user and the computer.
pub(super) fn call_system(c: &Call) -> Result<Option<Val>, String> {
	let a = c.a;
	Ok(Some(match c.f {
		"EXISTS" => {
			c.argc(1)?;
			Val::Bool(std::path::Path::new(&show(&a[0])).is_file())
		}
		"FILEDATE" => {
			c.argc(1)?;
			std::fs::metadata(show(&a[0]))
				.and_then(|m| m.modified())
				.map_or(Val::Missing, |t| Val::DateTime(DateTime::local(t)))
		}
		"CURRENTUSER" => {
			c.argc(0)?;
			Val::Text(
				std::env::var("USERNAME")
					.or_else(|_| std::env::var("USER"))
					.unwrap_or_default(),
			)
		}
		"ENVIRON" => {
			c.argc(1)?;
			std::env::var(show(&a[0])).map_or(Val::Missing, Val::Text)
		}
		"NEWGUID" => {
			c.argc(0)?;
			Val::Text(epi_data::project::new_guid())
		}
		_ => return Ok(None),
	}))
}

/// Exact 95% Poisson limit for a count (POISSONLCL/POISSONUCL): the
/// chi-square quantile over 2, as R's poisson.test.
pub(super) fn poisson_limit(x: f64, upper: bool) -> Option<f64> {
	if x < 0.0 || x.fract() != 0.0 {
		return None;
	}
	if !upper && x == 0.0 {
		return Some(0.0);
	}
	let (df, target) = if upper { (2.0 * (x + 1.0), 0.025) } else { (2.0 * x, 0.975) };
	// chi2_sf falls as the limit grows: bisect for sf(limit) = target
	let (mut lo, mut hi) = (0.0_f64, df.max(1.0) * 4.0 + 50.0);
	for _ in 0..200 {
		let mid = (lo + hi) / 2.0;
		if epi_stats::dist::chi2_sf(mid, df) > target {
			lo = mid
		} else {
			hi = mid
		}
	}
	Some((lo + hi) / 4.0)
}

/// A number in [0, 1) for RND (no seed to set; different on every call).
pub(super) fn random_unit() -> f64 {
	use std::hash::{BuildHasher, Hasher};
	use std::sync::atomic::{AtomicU64, Ordering};
	static COUNTER: AtomicU64 = AtomicU64::new(0);
	let mut h = std::collections::hash_map::RandomState::new().build_hasher();
	h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
	h.write_u128(
		std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.map_or(0, |d| d.as_nanos()),
	);
	(h.finish() >> 11) as f64 / (1u64 << 53) as f64
}
