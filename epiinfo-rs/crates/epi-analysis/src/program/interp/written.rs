//! 12/01/2026 in a program can be 12 January or 1 December. All dates of a
//! program are read in one order, and Output says which.

use super::{RunError, Session};
use crate::program::parser::{Located, WrittenDate};
use epi_data::{Date, DateOrder, Kind};

/// The dates of this run so far.
#[derive(Debug, Default)]
pub(super) struct Written {
	/// One that is a date both ways, with how it was read.
	either: Option<(String, Date)>,
	/// One that is a date only in the other order.
	other: Option<String>,
	said: Vec<String>,
}

fn words(order: DateOrder) -> &'static str {
	match order {
		DateOrder::DayMonthYear => "day first",
		_ => "month first",
	}
}

impl Session {
	/// Before the command runs: a program that needs both orders is stopped,
	/// because one of its dates would be read wrongly.
	pub(super) fn check_dates(&mut self, s: &Located) -> Result<(), RunError> {
		let (order, other) = match self.display_date_order {
			DateOrder::DayMonthYear => {
				(DateOrder::DayMonthYear, DateOrder::MonthDayYear)
			}
			// 2026-12-01 only: 12/01/2026 is then read as Epi Info 7 does
			_ => (DateOrder::MonthDayYear, DateOrder::DayMonthYear),
		};
		for date in &s.dates {
			if !self.is_date(date) {
				continue;
			}
			match (order.parse(&date.text), other.parse(&date.text)) {
				(Some(read), Some(not)) if read != not => {
					self.written.either = Some((date.text.clone(), read));
					self.say_date(&date.text, read, order);
				}
				(None, Some(_)) => self.written.other = Some(date.text.clone()),
				_ => {}
			}
		}
		let (Some((text, read)), Some(only)) = (&self.written.either, &self.written.other)
		else {
			return Ok(());
		};
		Err(RunError {
			line: s.line,
			message: format!(
				"{text} is read {} ({}), but {only} is only a date {}. Write dates year first, such as 2026-12-31, or choose the order in Display > Typing dates",
				words(order),
				read.words(),
				words(other)
			),
		})
	}

	/// In quotes, it is a date only beside a variable that holds dates.
	fn is_date(&self, date: &WrittenDate) -> bool {
		let Some(name) = &date.compared_with else { return true };
		let column = self.data.as_ref().and_then(|data| data.column(name));
		column.is_some_and(|c| matches!(c.data.kind(), Kind::Date | Kind::DateTime))
	}

	fn say_date(&mut self, text: &str, read: Date, order: DateOrder) {
		if self.written.said.iter().any(|said| said == text) {
			return;
		}
		self.written.said.push(text.to_string());
		self.say(format!("  {text} is read {}: {}.\n", words(order), read.words()));
	}
}
