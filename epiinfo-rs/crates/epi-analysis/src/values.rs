//! Values as Epi Info orders and groups them.

use epi_data::ColumnData;
use std::cmp::Ordering;

/// Sort key: the stored value, as Epi Info orders it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Key {
	Missing,
	Num(f64),
	Text(String),
}

impl Key {
	pub(crate) fn cmp(&self, other: &Key) -> Ordering {
		match (self, other) {
			(Key::Missing, Key::Missing) => Ordering::Equal,
			(Key::Missing, _) => Ordering::Less, // nulls sort first, as in a DataTable
			(_, Key::Missing) => Ordering::Greater,
			(Key::Num(a), Key::Num(b)) => a.total_cmp(b),
			(Key::Text(a), Key::Text(b)) => {
				a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b))
			}
			(Key::Num(_), Key::Text(_)) => Ordering::Less,
			(Key::Text(_), Key::Num(_)) => Ordering::Greater,
		}
	}
}

/// Keep equality based on stored values. Only the sort order can change.
pub(crate) fn compare(c: &epi_data::Column, a: &Key, b: &Key) -> Ordering {
	if let (Some(_), Key::Text(a), Key::Text(b)) = (&c.text_order, a, b) {
		return c.compare_text(a, b);
	}
	a.cmp(b)
}

/// The sort/group key of row `i`: missing, a number (yes/no as 1/0, dates
/// as day numbers) or text.
pub(crate) fn key(data: &ColumnData, i: usize) -> Key {
	match data {
		ColumnData::Number(v) => v[i].map_or(Key::Missing, Key::Num),
		ColumnData::YesNo(v) => {
			v[i].map_or(Key::Missing, |b| Key::Num(if b { 1.0 } else { 0.0 }))
		}
		ColumnData::Date(v) => v[i].map_or(Key::Missing, |d| Key::Num(d.days as f64)),
		ColumnData::DateTime(v) => {
			v[i].map_or(Key::Missing, |d| Key::Num(d.seconds as f64))
		}
		ColumnData::Text(v) => v[i].clone().map_or(Key::Missing, Key::Text),
	}
}

/// Yes/no, or a number column holding only 0 and 1: Epi Info puts Yes (1)
/// first in 2 x 2 tables.
pub(crate) fn yes_first(data: &ColumnData) -> bool {
	match data {
		ColumnData::YesNo(_) => true,
		ColumnData::Number(v) => v.iter().flatten().all(|x| *x == 0.0 || *x == 1.0),
		_ => false,
	}
}

/// TABLES counts different spellings of Yes and No together only when the
/// whole column uses those two words. Other commands keep the stored keys.
#[derive(Clone, Copy)]
pub(crate) struct TableAxis<'a> {
	pub column: &'a epi_data::Column,
	words: Option<&'a [Option<String>]>,
}

fn answer(text: &str) -> Option<bool> {
	let word = text.trim();
	if word.eq_ignore_ascii_case("yes") {
		Some(true)
	} else if word.eq_ignore_ascii_case("no") {
		Some(false)
	} else {
		None
	}
}

impl<'a> TableAxis<'a> {
	pub fn stored(column: &'a epi_data::Column) -> Self {
		Self { column, words: None }
	}

	pub fn new(column: &'a epi_data::Column) -> Self {
		let ColumnData::Text(v) = &column.data else { return Self::stored(column) };
		let words = v.iter().flatten().all(|s| answer(s).is_some()).then_some(v.as_slice());
		Self { column, words }
	}

	pub fn key(self, i: usize) -> Key {
		let Some(words) = self.words else { return key(&self.column.data, i) };
		match words[i].as_deref().and_then(answer) {
			Some(true) => Key::Num(1.0),
			Some(false) => Key::Num(0.0),
			None => Key::Missing,
		}
	}

	pub fn label(self, i: usize) -> String {
		if self.words.is_some() && self.column.labels.is_none() {
			return if self.key(i) == Key::Num(1.0) { "Yes" } else { "No" }.into();
		}
		self.column.label(i).unwrap_or_default()
	}

	/// Ascending puts No first. A rule order for text answers takes priority.
	pub fn reverse(self, binary_first: bool) -> bool {
		if self.words.is_none() {
			return binary_first && yes_first(&self.column.data);
		}
		if let Some(order) = &self.column.text_order {
			return order.iter().find_map(|s| answer(s)).unwrap_or(false);
		}
		binary_first
	}
}
