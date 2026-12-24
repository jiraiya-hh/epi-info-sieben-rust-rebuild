//! The CLEANDATE and CLEANTEXT commands.

use super::super::parser::DateLimit;
use super::super::tidy::{self, Fix, Written};
use super::*;
use epi_data::Kind;

/// The most values listed one by one in a report.
const LISTED: usize = 30;

/// `value (3), other`: values and their records, the most frequent first.
fn listed(mut values: Vec<(String, usize)>) -> String {
	values.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
	let more = values.len().saturating_sub(LISTED);
	let shown: Vec<String> = values
		.into_iter()
		.take(LISTED)
		.map(|(text, n)| if n > 1 { format!("{text} ({n})") } else { text })
		.collect();
	let more = if more > 0 { format!(" and {more} more") } else { String::new() };
	format!("{}{more}", shown.join(", "))
}

fn count(counts: &mut Vec<(String, usize)>, text: &str) {
	match counts.iter_mut().find(|(t, _)| t == text) {
		Some((_, n)) => *n += 1,
		None => counts.push((text.to_string(), 1)),
	}
}

fn line_of(label: &str, n: usize) -> String {
	format!("  {label:<26}{n:>7}\n")
}

/// What is said about one date beside the date that comes later.
fn verdict(date: Option<Date>, later: Option<Date>, limit: &DateLimit) -> String {
	let (Some(date), Some(end)) = (date, later) else {
		return if date.is_none() {
			"No date".into()
		} else {
			format!("No {}", limit.before)
		};
	};
	let delay = end.days - date.days;
	if delay < 0 {
		format!("After {}", limit.before)
	} else if let Some(days) = limit.days.filter(|days| delay > *days as i32) {
		format!("Over {days} days before")
	} else {
		"OK".into()
	}
}

const SWAPPED: &str = "Day and month swapped?";

impl Session {
	/// The column to clean, once the new name is known to be free.
	fn to_clean(
		&self,
		line: usize,
		from: &str,
		new: &[&str],
		command: &str,
	) -> Result<epi_data::Column, RunError> {
		let fail = |message: String| RunError { line, message };
		let data = self.data(line)?;
		let source = data
			.column(from)
			.ok_or_else(|| fail(format!("there is no variable called \"{from}\"")))?;
		for name in new {
			if data.column(name).is_some() {
				return Err(fail(format!(
					"\"{name}\" already exists: choose another name"
				)));
			}
			self.check_record_output(line, name, command)?;
		}
		Ok(source.clone())
	}

	/// CLEANDATE source TO target [FIRSTYEAR=year] [BEFORE=later [DAYS=n] [SWAP]]
	pub(super) fn cmd_clean_date(
		&mut self,
		line: usize,
		from: &str,
		to: &str,
		first_year: Option<i32>,
		limit: Option<&DateLimit>,
	) -> Result<(), RunError> {
		let check_name = format!("{to}Check");
		let names = [to, check_name.as_str()];
		let new = if limit.is_some() { &names[..] } else { &names[..1] };
		let source = self.to_clean(line, from, new, "CLEANDATE")?;
		let later = limit.map(|l| self.later_dates(line, &l.before)).transpose()?;
		// the new column covers every record; the report counts the ones in use
		let now = self.selection();
		let (dates, mut report) = self.read_dates(&source, to, first_year, &now);
		let Some((limit, later)) = limit.zip(later) else {
			self.say(report);
			self.set_record_output(to, ColumnData::Date(dates), "DATEFORMAT");
			return Ok(());
		};
		let (dates, checks) = check_dates(dates, &later, limit);
		let mut counts = Vec::new();
		checks.iter()
			.zip(&now)
			.filter(|(_, now)| **now)
			.for_each(|(c, _)| count(&mut counts, c));
		counts.sort_by_key(|(text, n)| (text != "OK", std::cmp::Reverse(*n)));
		report += &format!("\n  {check_name}: {to} beside {}\n\n", limit.before);
		for (text, n) in &counts {
			report += &line_of(text, *n);
		}
		self.say(report);
		let mut odd: Vec<usize> =
			self.current_rows().filter(|&i| checks[i] != "OK").collect();
		// two dates that disagree first, then the ones with a date missing
		odd.sort_by_key(|&i| dates[i].is_none() || later[i].is_none());
		self.set_record_output(to, ColumnData::Date(dates), "DATEFORMAT");
		let checks = checks.into_iter().map(Some).collect();
		self.set_record_output(&check_name, ColumnData::Text(checks), "TEXTINPUT");
		self.say(self.to_check(line, &odd, [from, to, &limit.before, &check_name])?);
		Ok(())
	}

	/// The records whose date does not fit, with the first variable of the
	/// file (its ID, as a rule) to find them by.
	fn to_check(
		&self,
		line: usize,
		odd: &[usize],
		about: [&str; 4],
	) -> Result<String, RunError> {
		if odd.is_empty() {
			return Ok(String::new());
		}
		let data = self.data(line)?;
		let first = data.columns.first().map(|c| c.name.as_str());
		let mut names: Vec<&str> = first
			.into_iter()
			.filter(|name| !about.iter().any(|a| a.eq_ignore_ascii_case(name)))
			.collect();
		names.extend(about);
		let shown = data.take(&names, &odd[..odd.len().min(LISTED)]);
		let columns: Vec<_> = shown.columns.iter().collect();
		let mut text = format!(
			"\n  Records to check\n{}",
			super::output::table_text(&shown, &columns, self.display_date_order)
		);
		if odd.len() > LISTED {
			text += &format!(
				"\n  ...and {} more: SELECT {} <> \"OK\", then LIST\n",
				odd.len() - LISTED,
				shown_name(about[3])
			);
		}
		Ok(text)
	}

	/// The column with the date that comes later.
	fn later_dates(&self, line: usize, name: &str) -> Result<Vec<Option<Date>>, RunError> {
		let fail = |message: String| RunError { line, message };
		let column = self
			.data(line)?
			.column(name)
			.ok_or_else(|| fail(format!("there is no variable called \"{name}\"")))?;
		match &column.data {
			ColumnData::Date(v) => Ok(v.clone()),
			ColumnData::DateTime(v) => {
				Ok(v.iter().map(|t| t.map(|t| t.date())).collect())
			}
			_ => Err(fail(format!(
				"BEFORE={name} is not a date yet: clean it first with CLEANDATE"
			))),
		}
	}

	/// The column read as dates, and the report on how each was written.
	fn read_dates(
		&self,
		source: &epi_data::Column,
		to: &str,
		first_year: Option<i32>,
		now: &[bool],
	) -> (Vec<Option<Date>>, String) {
		let texts: Vec<Option<String>> =
			(0..source.data.len()).map(|i| source.data.display(i)).collect();
		let is_date = matches!(source.data.kind(), Kind::Date | Kind::DateTime);
		let order = tidy::date_order(&texts, self.display_date_order, first_year);
		let mut forms = std::collections::BTreeMap::new();
		let (mut unread, mut missing) = (Vec::new(), 0);
		let dates = texts
			.iter()
			.zip(now)
			.map(|(text, &now)| {
				let Some(text) = text.as_deref().filter(|t| !t.trim().is_empty())
				else {
					missing += usize::from(now);
					return None;
				};
				let Some((date, form)) = tidy::date(text, order, first_year) else {
					if now {
						count(&mut unread, text.trim());
					}
					return None;
				};
				let form = if is_date { Written::Date } else { form };
				if now {
					*forms.entry(form).or_insert(0usize) += 1;
				}
				date
			})
			.collect();
		let mut report = format!("\n  {to}: date, from {}\n\n", source.name);
		for (form, n) in &forms {
			report += &line_of(form.label(), *n);
		}
		if missing > 0 {
			report += &line_of("Missing", missing);
		}
		let bad: usize = unread.iter().map(|(_, n)| n).sum();
		report += &line_of("Could not read (missing)", bad);
		if forms.contains_key(&Written::Typed) || forms.contains_key(&Written::ShortYear) {
			report += &format!("\n  {}\n", match order {
				Some(DateOrder::MonthDayYear) => "Typed dates were read month first (12/25/2024).",
				Some(_) => "Typed dates were read day first (25/12/2024).",
				None => "Day first and month first are both used: only dates that work one way were read.",
			});
		}
		if forms.contains_key(&Written::ShortYear) {
			let first = first_year.unwrap_or(tidy::EXCEL_FIRST_YEAR);
			report += &format!(
				"\n  Two-digit years were read as {first} to {}.\n",
				first + 99
			);
		}
		let first = Date::ymd(epi_data::DateTime::local_now().date()).0 - 99;
		let short: usize = unread
			.iter()
			.filter(|(text, _)| {
				first_year.is_none()
					&& tidy::date(text, order, Some(first)).is_some()
			})
			.map(|(_, n)| n)
			.sum();
		if short > 0 {
			report += &format!(
				"\n  {short} of these have a two-digit year. FIRSTYEAR={first} reads them as {first} to {}.\n",
				first + 99
			);
		}
		if bad > 0 {
			report += &format!("\n  Not read: {}\n", listed(unread));
		}
		(dates, report)
	}

	/// CLEANTEXT source TO target [corrections END]
	pub(super) fn cmd_clean_text(
		&mut self,
		line: usize,
		from: &str,
		to: &str,
		fixes: &[Fix],
	) -> Result<(), RunError> {
		let source = self.to_clean(line, from, &[to], "CLEANTEXT")?;
		let ColumnData::Text(values) = &source.data else {
			return Err(RunError { line, message: format!("\"{from}\" is not text") });
		};
		let now = self.selection();
		let out = tidy::tidy(values, fixes, &now);
		let words = tidy::words(&tidy::in_use(&out.values, &now));
		let changed: usize = out.changed.iter().map(|(_, _, n)| n).sum();
		let mut report = format!(
			"\n  {to}: text, from {}\n  {changed} record(s) changed; {} different value(s) now\n",
			source.name,
			words.len()
		);
		if !out.changed.is_empty() {
			report += "\n  Written -> now\n";
		}
		for (old, new, n) in out.changed.iter().take(LISTED) {
			// quoted, so that a space at the end can be seen
			let new = new.as_ref().map_or("(missing)".into(), |t| format!("\"{t}\""));
			report += &format!("  \"{old}\" -> {new} ({n})\n");
		}
		if out.changed.len() > LISTED {
			report += &format!("  ...and {} more\n", out.changed.len() - LISTED);
		}
		let alike: Vec<String> = words
			.iter()
			.filter_map(|w| {
				Some(format!("{} ({}) / {}", w.text, w.records, w.like.as_ref()?))
			})
			.collect();
		if !alike.is_empty() {
			report += &format!(
				"\n  Look almost the same, not changed: {}\n",
				listed(alike.into_iter().map(|t| (t, 1)).collect())
			);
		}
		if !out.unused.is_empty() {
			report += &format!("\n  Not found in {from}: {}\n", out.unused.join(", "));
		}
		self.say(report);
		self.set_record_output(to, ColumnData::Text(out.values), "TEXTINPUT");
		Ok(())
	}
}

fn check_dates(
	mut dates: Vec<Option<Date>>,
	later: &[Option<Date>],
	limit: &DateLimit,
) -> (Vec<Option<Date>>, Vec<String>) {
	let checks = dates
		.iter_mut()
		.zip(later)
		.map(|(date, &later)| {
			let said = verdict(*date, later, limit);
			if said == "OK" || date.is_none() || later.is_none() {
				return said;
			}
			let other = date.and_then(tidy::swapped);
			if other.is_none() || verdict(other, later, limit) != "OK" {
				return said;
			}
			if limit.swap {
				*date = other;
				return "Day and month swapped".into();
			}
			SWAPPED.into()
		})
		.collect();
	(dates, checks)
}

/// A name as a program writes it.
pub(super) fn shown_name(name: &str) -> String {
	if name.chars().all(|c| c.is_alphanumeric() || c == '_') {
		name.into()
	} else {
		format!("[{name}]")
	}
}
