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
			true,
			DateOrder::YearMonthDay,
		)
		.unwrap();
		assert_eq!(table.columns, ["No", "Yes", "Overall", "p-value"]);
		let expected: Vec<_> = section.lines().skip(1).collect();
		assert_eq!(table.rows.len(), expected.len());
		for (row, expected) in table.rows.iter().zip(expected) {
			let cols: Vec<_> = expected.split('\t').collect();
			assert_eq!((&*row.variable, &*row.label), (cols[0], cols[1]));
			if let Ok(p) = cols[5].parse::<f64>() {
				assert!((row.pvalue.unwrap() - p).abs() < 1e-7, "{}", row.label);
				assert_eq!(table.row_cells(row).last().unwrap(), &format_p(p));
			} else {
				assert_eq!(row.pvalue, None);
			}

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
	let table = summarize(
		&oracle_data(),
		&["Ill".into()],
		None,
		false,
		false,
		DateOrder::YearMonthDay,
	)
	.unwrap();
	assert_eq!(table.columns, ["Overall"]);
	assert_eq!(table.rows[0].cells, ["13"]);
	let table = summarize(
		&oracle_data(),
		&["Ill".into()],
		Some("Ill"),
		false,
		false,
		DateOrder::YearMonthDay,
	)
	.unwrap();
	assert!(table.rows.iter().all(|row| row.label != "Missing"));
}

#[test]
fn pvalues_for_dense_categories_and_three_means() {
	// Pearson chi-square = 20/3 on one degree of freedom, without a continuity correction.
	let dense = [vec![10, 20], vec![20, 10]];
	let p = categorical_p(&dense).unwrap();
	assert!((p - 0.009823274507519244).abs() < 1e-12);

	// Group means 2, 4 and 6 with within-group variances of 1 give F(2, 6) = 12.
	let groups = [vec![1., 2., 3.], vec![3., 4., 5.], vec![5., 6., 7.]];
	assert!((continuous_p(&groups, false).unwrap() - 0.008).abs() < 1e-12);
}
