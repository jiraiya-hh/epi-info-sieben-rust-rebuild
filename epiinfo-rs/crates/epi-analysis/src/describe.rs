//! Unweighted summaries of the selected records, by variable type.
use epi_data::{Column, ColumnData, Dataset, Date, DateOrder, DateTime};
use epi_stats::means::{describe as number_stats, Descriptives};
use std::collections::BTreeMap;

const TABLES: &[(&str, &[&str])] = &[
	("Numbers", &["Mean", "SD", "Min", "25%", "Median", "75%", "Max", "Histogram"]),
	("Text", &["Unique", "Empty", "Min len", "Max len", "Top values"]),
	("Yes/No", &["Yes n (%)", "No n (%)"]),
	("Dates", &["Earliest", "Latest", "Median", "Unique"]),
];

pub fn describe(data: &Dataset, vars: &[String], order: DateOrder) -> Result<String, String> {
	let cols = if vars.is_empty() || vars == ["*"] {
		data.columns.iter().collect::<Vec<_>>()
	} else {
		vars.iter()
			.map(|v| {
				data.column(v).ok_or_else(|| {
					format!("there is no variable called \"{v}\"")
				})
			})
			.collect::<Result<_, _>>()?
	};
	let mut tables = [vec![], vec![], vec![], vec![]];
	for col in &cols {
		let (kind, row) = describe_column(col, order);
		tables[kind].push(row);
	}
	let [a, b, c, d] = tables.each_ref().map(Vec::len);
	let mut out = format!(
		"\n{} records, {} variables: {a} numbers, {b} text, {c} yes/no, {d} dates\n",
		data.rows(),
		cols.len()
	);
	for ((title, columns), rows) in TABLES.iter().zip(tables) {
		if !rows.is_empty() {
			out.push_str(&format!("\n  {title}\n"));
			let header = ["Variable", "Missing", "Complete %"]
				.into_iter()
				.chain(columns.iter().copied());
			write_table(&mut out, header.collect(), &rows);
		}
	}
	Ok(out)
}

fn write_table(out: &mut String, header: Vec<&str>, rows: &[Vec<String>]) {
	let widths: Vec<_> = header
		.iter()
		.enumerate()
		.map(|(i, h)| {
			rows.iter()
				.map(|row| row[i].chars().count())
				.fold(h.chars().count(), usize::max)
		})
		.collect();
	crate::report::text_row(out, header, &widths);
	for row in rows {
		crate::report::text_row(out, row.iter().map(String::as_str), &widths);
	}
}

fn describe_column(col: &Column, order: DateOrder) -> (usize, Vec<String>) {
	let n = col.data.len();
	let missing = (0..n).filter(|&i| col.data.is_missing(i)).count();
	let mut row = vec![col.name.clone(), missing.to_string(), percent(n - missing, n)];
	let (kind, stats) = match &col.data {
		ColumnData::Number(values) => {
			(0, numbers(&values.iter().flatten().copied().collect::<Vec<_>>()))
		}
		ColumnData::Text(values) => (1, text(values)),
		ColumnData::YesNo(values) => {
			let yes = values.iter().flatten().filter(|&&v| v).count();
			let complete = n - missing;
			let no = complete - yes;
			(
				2,
				vec![
					format!("{yes} ({})", percent(yes, complete)),
					format!("{no} ({})", percent(no, complete)),
				],
			)
		}
		ColumnData::Date(values) => (
			3,
			dates(
				values,
				|d| order.write(d),
				|a, b| Date {
					days: ((i64::from(a.days) + i64::from(b.days)) / 2) as i32,
				},
			),
		),
		ColumnData::DateTime(values) => (
			3,
			dates(
				values,
				|d| {
					let (h, m, s) = d.time();
					format!("{} {h:02}:{m:02}:{s:02}", order.write(d.date()))
				},
				|a, b| DateTime {
					seconds: ((i128::from(a.seconds) + i128::from(b.seconds))
						/ 2) as i64,
				},
			),
		),
	};
	row.extend(stats);
	(kind, row)
}

fn percent(count: usize, total: usize) -> String {
	if total == 0 {
		"-".into()
	} else {
		format!("{:.1}%", 100.0 * count as f64 / total as f64)
	}
}

fn numbers(values: &[f64]) -> Vec<String> {
	let Some(d) = number_stats(values) else {
		let mut empty = vec!["-".into(); 7];
		empty.push(String::new());
		return empty;
	};
	let mut row = vec![format!("{:.4}", d.mean), format!("{:.4}", d.std_dev)];
	row.extend([d.min, d.p25, d.median, d.p75, d.max].map(|v| v.to_string()));
	row.push(histogram(values, &d));
	row
}

fn histogram(values: &[f64], d: &Descriptives) -> String {
	const BARS: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
	if d.min == d.max {
		return "████████".into();
	}
	let mut bins = [0; 8];
	let span = d.max - d.min;
	let scale = if span.is_infinite() { 0.5 } else { 1.0 };
	let min = scale * d.min;
	let width = scale * d.max - min;
	for &value in values {
		let bin = ((scale * value - min) / width * 8.0) as usize;
		bins[bin.min(7)] += 1;
	}
	let tallest = *bins.iter().max().unwrap();
	bins.iter().map(|&n| BARS[(7 * n + tallest / 2) / tallest]).collect()
}

fn text(values: &[Option<String>]) -> Vec<String> {
	let mut counts = BTreeMap::new();
	for value in values.iter().flatten() {
		*counts.entry(value.as_str()).or_insert(0usize) += 1;
	}
	let empty = counts.get("").copied().unwrap_or(0);
	let lengths = counts.keys().map(|v| v.chars().count());
	let min = lengths.clone().min();
	let max = lengths.max();
	let mut top: Vec<_> = counts.into_iter().collect();
	top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
	let values = top.iter().take(3).map(|(v, n)| format!("{v} ({n})")).collect::<Vec<_>>();
	let length = |n: Option<usize>| n.map_or("-".into(), |n| n.to_string());
	vec![top.len().to_string(), empty.to_string(), length(min), length(max), values.join(", ")]
}

fn dates<T: Copy + Ord>(
	values: &[Option<T>],
	format: impl Fn(T) -> String,
	midpoint: impl Fn(T, T) -> T,
) -> Vec<String> {
	let mut sorted: Vec<_> = values.iter().flatten().copied().collect();
	sorted.sort_unstable();
	let Some(&first) = sorted.first() else {
		return vec!["-".into(), "-".into(), "-".into(), "0".into()];
	};
	let n = sorted.len();
	let median = midpoint(sorted[(n - 1) / 2], sorted[n / 2]);
	let mut row = vec![format(first), format(sorted[n - 1]), format(median)];
	sorted.dedup();
	row.push(sorted.len().to_string());
	row
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn numeric_summary_matches_means() {
		let values = [1., 2., 2., 3., 3., 3., 8.];
		let data = Dataset {
			columns: vec![Column::new(
				"X",
				ColumnData::Number(values.map(Some).into()),
			)],
		};
		let means = crate::means::means(&data, "X", None).unwrap();
		let actual = number_stats(&values).unwrap();
		let expected = &means.groups[0].1;
		assert_eq!(
			[actual.mean, actual.std_dev, actual.median].map(f64::to_bits),
			[expected.mean, expected.std_dev, expected.median].map(f64::to_bits)
		);
		// Bin counts from 1 to 8: 1, 2, 3, 0, 0, 0, 0, 1.
		assert_eq!(histogram(&values, &actual), "▃▆█▁▁▁▁▃");
		assert_eq!(numbers(&[3., 3.])[7], "████████");
		assert_eq!(numbers(&[])[7], "");
	}

	#[test]
	fn command_describes_only_selected_records() {
		use crate::program::{parse, Session};

		let mut session = Session::new(".");
		session.data = Some(Dataset {
			columns: vec![
				Column::new(
					"Age",
					ColumnData::Number(vec![Some(2.), Some(100.), Some(4.)]),
				),
				Column::new(
					"Place",
					ColumnData::Text(vec![
						Some("Hill".into()),
						None,
						Some("Hill".into()),
					]),
				),
				Column::new(
					"Flag",
					ColumnData::YesNo(vec![Some(true), None, Some(false)]),
				),
				Column::new(
					"Visit",
					ColumnData::Date(vec![
						Date::from_ymd(2026, 1, 2),
						None,
						Date::from_ymd(2026, 1, 4),
					]),
				),
				Column::new("Empty", ColumnData::Number(vec![None; 3])),
			],
		});
		session.display_date_order = DateOrder::MonthDayYear;
		session.run(&parse("SELECT Age < 10\nDESCRIBE\n").unwrap()).unwrap();
		let out = &session.output;
		for text in [
			"2 records, 5 variables: 2 numbers, 1 text, 1 yes/no, 1 dates",
			"3.0000",
			"Hill (2)",
			"1 (50.0%)",
			"01/03/2026",
			"0.0%",
		] {
			assert!(out.contains(text), "{out}");
		}
		session.output.clear();
		session.run(&parse("DESCRIBE Place Age\n").unwrap()).unwrap();
		assert!(session
			.output
			.contains("2 records, 2 variables: 1 numbers, 1 text, 0 yes/no, 0 dates"));
	}
}
