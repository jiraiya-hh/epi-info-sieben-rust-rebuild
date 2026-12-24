use super::parser::NameStyle;
use epi_data::Dataset;
use std::collections::HashSet;
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

pub(super) fn names<'a>(
	data: &Dataset,
	reserved: impl Iterator<Item = &'a str>,
	style: NameStyle,
) -> Vec<String> {
	let mut used: HashSet<String> = reserved.map(str::to_ascii_lowercase).collect();
	data.columns
		.iter()
		.map(|column| {
			let base = match style {
				NameStyle::Snake => snake_case(&column.name),
				NameStyle::Pascal => pascal_case(&column.name),
			};
			let mut name = base.clone();
			for suffix in 2.. {
				if used.insert(name.to_ascii_lowercase()) {
					break;
				}
				name = format!("{base}_{suffix}");
			}
			name
		})
		.collect()
}

/// PatientLastName. Capitals inside a word stay (HIVStatus), unless the whole
/// name is in capitals (PATIENT NAME → PatientName); a single word such as ILL
/// is left as it is. Like the Form Designer: N before a digit.
fn pascal_case(name: &str) -> String {
	let plain: String = name.nfkd().filter(|&c| !is_combining_mark(c)).collect();
	let words: Vec<_> = plain
		.split(|c: char| !c.is_ascii_alphanumeric())
		.filter(|w| !w.is_empty())
		.collect();
	let lettered = words.iter().filter(|w| w.contains(|c: char| c.is_alphabetic())).count();
	let shouted = lettered > 1 && !plain.contains(|c: char| c.is_ascii_lowercase());
	let mut base = String::new();
	for word in words {
		let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
		if digit(base.chars().last()) && digit(word.chars().next()) {
			base.push('_'); // Dose 1 2 is not Dose 12
		}
		let (first, rest) = word.split_at(1);
		base.push_str(&first.to_ascii_uppercase());
		base.push_str(&if shouted { rest.to_ascii_lowercase() } else { rest.into() });
	}
	if base.is_empty() {
		return "Field".into();
	}
	if base.starts_with(|c: char| c.is_ascii_digit()) {
		base.insert(0, 'N');
	}
	base
}

fn snake_case(name: &str) -> String {
	let chars: Vec<_> = name.nfkd().filter(|&c| !is_combining_mark(c)).collect();
	let mut base = String::new();
	for (i, &c) in chars.iter().enumerate() {
		if c.is_ascii_alphanumeric() {
			if c.is_ascii_uppercase() && i > 0 && word_boundary(&chars, i) {
				base.push('_');
			}
			base.push(c.to_ascii_lowercase());
		} else if !base.is_empty() && !base.ends_with('_') {
			base.push('_');
		}
	}
	base.truncate(base.trim_end_matches('_').len());
	if base.is_empty() || base.as_bytes()[0].is_ascii_digit() {
		base.insert(0, 'x');
	}
	base
}

fn word_boundary(chars: &[char], i: usize) -> bool {
	let prev = chars[i - 1];
	prev.is_ascii_lowercase()
		|| (prev.is_ascii_uppercase()
			&& chars.get(i + 1).is_some_and(char::is_ascii_lowercase))
}

pub(super) fn remove_empty(data: &Dataset) -> (Dataset, Vec<usize>, HashSet<String>) {
	let rows: Vec<_> = (0..data.rows())
		.filter(|&i| {
			!epi_data::stack_input::is_empty_row(
				data.columns.iter().map(|c| c.data.is_missing(i)),
			)
		})
		.collect();
	let mut removed = HashSet::new();
	let columns = data
		.columns
		.iter()
		.filter_map(|c| {
			if rows.iter().all(|&i| c.data.is_missing(i)) {
				removed.insert(c.name.to_ascii_lowercase());
				None
			} else {
				Some(c.take_rows(&rows))
			}
		})
		.collect();
	(Dataset { columns }, rows, removed)
}

/// DUPLICATES: the records that share their values of `vars` (`*`: every
/// variable) with another record, next to each other, and DupeCount with how
/// many share them. A DupeCount already in the data gets another name.
pub(super) fn duplicates(
	data: &Dataset,
	vars: &[String],
	rows: impl Iterator<Item = usize>,
) -> Result<Dataset, String> {
	let columns = if vars == ["*"] {
		data.columns.iter().collect::<Vec<_>>()
	} else {
		vars.iter()
			.map(|name| {
				data.column(name).ok_or_else(|| {
					format!("there is no variable called \"{name}\"")
				})
			})
			.collect::<Result<_, _>>()?
	};
	let mut keyed: Vec<_> = rows
		.map(|i| {
			let keys: Vec<_> = columns
				.iter()
				// -0 and 0 are one value
				.map(|c| match crate::values::key(&c.data, i) {
					crate::values::Key::Num(0.0) => {
						crate::values::Key::Num(0.0)
					}
					key => key,
				})
				.collect();
			(i, keys)
		})
		.collect();
	let compare = |a: &[crate::values::Key], b: &[crate::values::Key]| {
		a.iter().zip(b)
			.map(|(x, y)| x.cmp(y))
			.find(|cmp| !cmp.is_eq())
			.unwrap_or(std::cmp::Ordering::Equal)
	};
	keyed.sort_by(|(_, a), (_, b)| compare(a, b));
	let mut rows = Vec::new();
	let mut counts = Vec::new();
	for group in keyed.chunk_by(|(_, a), (_, b)| compare(a, b).is_eq()).filter(|g| g.len() > 1)
	{
		rows.extend(group.iter().map(|(i, _)| *i));
		counts.extend(std::iter::repeat_n(Some(group.len() as f64), group.len()));
	}
	let mut result = data.take_rows(&rows);
	if let Some(index) =
		result.columns.iter().position(|c| c.name.eq_ignore_ascii_case("DupeCount"))
	{
		let name = (2..)
			.map(|i| format!("DupeCount_{i}"))
			.find(|name| result.column(name).is_none())
			.unwrap();
		result.columns[index].name = name;
	}
	result.columns
		.push(epi_data::Column::new("DupeCount", epi_data::ColumnData::Number(counts)));
	Ok(result)
}
