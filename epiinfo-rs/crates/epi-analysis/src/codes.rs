//! Numbers that may be codes for groups, such as 1 = Drug A, 2 = Drug B. Their
//! mean says nothing, so Sieben asks. It never decides.

use epi_data::{Column, ColumnData, Dataset};

/// The most different values that still look like codes.
const MOST: usize = 5;

/// The values of a column that looks like codes, in order: two to five whole
/// numbers without labels.
pub fn values(column: &Column) -> Option<Vec<f64>> {
	let ColumnData::Number(numbers) = &column.data else { return None };
	if column.labels.is_some() {
		return None;
	}
	let mut distinct = Vec::new();
	for &n in numbers.iter().flatten() {
		if n.fract() != 0. {
			return None;
		}
		if !distinct.contains(&n) {
			distinct.push(n);
			if distinct.len() > MOST {
				return None;
			}
		}
	}
	distinct.sort_by(f64::total_cmp);
	(distinct.len() >= 2).then_some(distinct)
}

/// What to say below a result when plain numbers in it look like codes.
/// `table`: for TABLE1. A model needs no brackets for two values.
pub(crate) fn note<'a>(
	data: &Dataset,
	vars: impl Iterator<Item = &'a (String, bool)>,
	table: bool,
) -> Option<String> {
	let mut names = Vec::new();
	for (name, grouped) in vars {
		if *grouped {
			continue;
		}
		let Some(col) = data.column(name) else { continue };
		if names.contains(&col.name) {
			continue;
		}
		if values(col).is_some_and(|v| table || v.len() > 2) {
			names.push(col.name.clone());
		}
	}
	let (last, rest) = names.split_last()?;
	let subject = if rest.is_empty() {
		format!("{last} holds")
	} else {
		format!("{} and {last} hold", rest.join(", "))
	};
	let terms = names
		.iter()
		.map(|n| format!("({})", crate::program::name_ref(n)))
		.collect::<Vec<_>>()
		.join(" ");
	let action = if table { "count each value" } else { "compare the groups" };
	Some(format!("\n  {subject} only a few whole numbers.\n  \
		 If they are codes for groups, write {terms} to {action}.\n"))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_two_to_five_whole_numbers_without_labels() {
		let numbers = |v: &[f64]| {
			Column::new(
				"Code",
				ColumnData::Number(v.iter().copied().map(Some).collect()),
			)
		};
		let mut col = numbers(&[5., 2., 3., 4., 1., 2.]);
		assert_eq!(values(&col), Some(vec![1., 2., 3., 4., 5.]));
		col.labels = Some(epi_data::ValueLabels(vec![("1".into(), "One".into())]));
		assert!(values(&col).is_none());
		for v in [&[1., 2., 3., 4., 5., 6.][..], &[1., 1.5], &[1., 1.]] {
			assert!(values(&numbers(v)).is_none());
		}
	}
}
