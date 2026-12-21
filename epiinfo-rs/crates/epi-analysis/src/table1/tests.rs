use super::*;
use epi_data::ColumnData::{Number, Text};

fn oracle_data() -> Dataset {
	let age = [1, 2, 3, 4, 5, 6, 3, 5, 7, 9, 11, 0, 100]
		.map(|n| (n != 0).then_some(f64::from(n)))
		.to_vec();
	let sex = "F F F M M . F M M M M M F"
		.split_whitespace()
		.map(|s| (s != ".").then(|| s.to_owned()))
		.collect();
	let start = Date::from_ymd(2026, 1, 1).unwrap().days;
	let visit = age
		.iter()
		.map(|value| value.map(|n| Date { days: start + n as i32 - 1 }))
		.collect();
	let ill = (0..13)
		.map(|i| (i < 12).then(|| if i < 6 { "No".into() } else { "Yes".into() }))
		.collect();
	Dataset {
		columns: vec![
			Column::new("Age", Number(age)),
			Column::new("Sex", Text(sex)),
			Column::new("Visit", epi_data::ColumnData::Date(visit)),
			Column::new("Ill", Text(ill)),
		],
	}
}

#[test]
fn summaries_match_r_oracle() {
	let expected = include_str!("../../../../oracle/table1_expected.tsv");
	let vars = ["Age".into(), "Sex".into(), "Visit".into()];
	for (i, section) in expected.split("# ").filter(|s| !s.is_empty()).enumerate() {
		let table = summarize(
			&oracle_data(),
			&vars,
			Some("Ill"),
			i == 1,
			DateOrder::YearMonthDay,
		)
		.unwrap();
		assert_eq!(table.columns, ["No", "Yes", "Overall"]);
		let expected: Vec<_> = section.lines().skip(1).collect();
		assert_eq!(table.rows.len(), expected.len());
		for (row, expected) in table.rows.iter().zip(expected) {
			let cols: Vec<_> = expected.split('\t').collect();
			assert_eq!((&*row.variable, &*row.label), (cols[0], cols[1]));
			for (actual, expected) in row.cells.iter().zip(&cols[2..5]) {
				if row.variable == "Sex" && row.label == "Sex" {
					assert!(actual.is_empty());
				} else {
					assert_eq!(actual, expected, "{}", row.label);
				}
			}
		}
	}
}

#[test]
fn without_by_includes_all_records_and_omits_unneeded_missing_rows() {
	let table =
		summarize(&oracle_data(), &["Ill".into()], None, false, DateOrder::YearMonthDay)
			.unwrap();
	assert_eq!(table.columns, ["Overall"]);
	assert_eq!(table.rows[0].cells, ["13"]);
	let table = summarize(
		&oracle_data(),
		&["Ill".into()],
		Some("Ill"),
		false,
		DateOrder::YearMonthDay,
	)
	.unwrap();
	assert!(table.rows.iter().all(|row| row.label != "Missing"));
}
