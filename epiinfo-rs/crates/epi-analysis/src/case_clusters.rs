//! Single-linkage clustering in space and time.

use crate::map_extras::haversine;
use epi_data::Date;
use std::cmp::Reverse;
use std::fmt::Write as _;

pub(crate) struct Case {
	pub row: usize,
	pub date: Date,
	pub point: (f64, f64),
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
	while parent[i] != i {
		parent[i] = parent[parent[i]];
		i = parent[i];
	}
	i
}

fn span(first: Date, last: Date) -> i64 {
	i64::from(last.days) - i64::from(first.days)
}

pub(crate) fn groups(cases: &mut [Case], km: f64, days: i64, min_cases: usize) -> Vec<Vec<&Case>> {
	cases.sort_by_key(|case| (case.date, case.row));
	let mut parent: Vec<_> = (0..cases.len()).collect();
	let mut first = 0;
	for (i, case) in cases.iter().enumerate() {
		while span(cases[first].date, case.date) > days {
			first += 1;
		}
		for j in first..i {
			if haversine(case.point, cases[j].point) <= km {
				let a = root(&mut parent, i);
				let b = root(&mut parent, j);
				parent[a.max(b)] = a.min(b);
			}
		}
	}
	let mut groups = vec![Vec::new(); cases.len()];
	for (i, case) in cases.iter().enumerate() {
		groups[root(&mut parent, i)].push(case);
	}
	groups.retain(|group| group.len() >= min_cases);
	groups.sort_by_key(|group| (group[0].date, Reverse(group.len())));
	groups
}

pub(crate) fn summary(groups: &[Vec<&Case>], selected: usize, km: f64, days: i64) -> String {
	let members = groups.iter().map(Vec::len).sum::<usize>();
	let day = if days == 1 { "day" } else { "days" };
	let mut text = format!(
		"\n  {} clusters, {members} of {selected} records in a cluster (within {km} km and {days} {day})\n",
		groups.len()
	);
	text.push_str("  Cluster | Records | First date | Last date | Span (days) | Centre lat | Centre lon | Radius km\n");
	let mut order: Vec<_> = groups.iter().enumerate().collect();
	order.sort_by_key(|(_, group)| Reverse(group.len()));
	for (i, group) in order {
		let n = group.len();
		let first = group[0].date;
		let last = group[n - 1].date;
		let centre = super::map_extras::centre(group.iter().map(|case| case.point), n);
		let radius =
			group.iter().map(|case| haversine(centre, case.point)).fold(0.0, f64::max);
		writeln!(
			text,
			"  {} | {n} | {first} | {last} | {} | {:.5} | {:.5} | {radius:.2}",
			i + 1,
			span(first, last),
			centre.0,
			centre.1
		)
		.unwrap();
	}
	text
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn date_sweep_and_single_linkage() {
		let case = |row, days, lon| Case { row, date: Date { days }, point: (0.0, lon) };
		let mut cases = [
			case(1, 0, 0.0),
			case(0, 1, 0.007),
			case(2, 2, 0.014),
			case(3, 17, 0.014),
			case(4, 0, 1.0),
			case(5, 14, 1.005),
		];
		let linked = groups(&mut cases, 1.0, 14, 2);
		let ids: Vec<Vec<_>> = linked
			.iter()
			.map(|group| group.iter().map(|case| case.row).collect())
			.collect();
		assert_eq!(ids, [vec![1, 0, 2], vec![4, 5]]);
	}
}
