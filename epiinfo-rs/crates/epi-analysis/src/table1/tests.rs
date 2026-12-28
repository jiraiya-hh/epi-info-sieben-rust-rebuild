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
	let vars = ["Age", "Sex", "Visit"].map(|s| (s.to_string(), false));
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
		&[("Ill".into(), false)],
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
		&[("Ill".into(), false)],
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
	let p = categorical_p(&dense).0.unwrap();
	assert!((p - 0.009823274507519244).abs() < 1e-12);

	// Group means 2, 4 and 6 with within-group variances of 1 give F(2, 6) = 12.
	let groups = [vec![1., 2., 3.], vec![3., 4., 5.], vec![5., 6., 7.]];
	assert!((continuous_p(&groups, false).unwrap() - 0.008).abs() < 1e-12);
}

#[test]
fn table1_uses_chi_square_when_fisher_exceeds_work_limit() {
	// Three large groups and one singleton keep the expected minimum below
	// five while the exact calculation exceeds its expansion budget.
	let counts = [[2500, 2500, 2500, 1], [2500, 2500, 2500, 0]];
	let mut category = Vec::new();
	let mut group = Vec::new();
	for (i, row) in counts.iter().enumerate() {
		for (j, &count) in row.iter().enumerate() {
			category.extend(std::iter::repeat_n(Some(format!("Category {i}")), count));
			group.extend(std::iter::repeat_n(Some(format!("Group {j}")), count));
		}
	}
	let data = Dataset {
		columns: vec![
			Column::new("Category", Text(category)),
			Column::new("Group", Text(group)),
		],
	};
	let mut session = crate::program::Session::new(std::env::temp_dir());
	session.data = Some(data);
	session.frequency_output = Some(Vec::new());
	let command = crate::program::parse("TABLE1 Category BY Group PVALUE").unwrap();
	session.run(&command).unwrap();

	let numeric = counts.map(|row| row.map(|n| n as f64).to_vec());
	let pearson = mxn::pearson(&numeric);
	assert!(pearson.min_expected < 5.0);
	let p = format!("{}*", format_p(pearson.p));
	let output = &session.frequency_output.as_ref().unwrap()[0];
	assert_eq!(output.rows[2].last(), Some(&p));
	let note = "* chi-square (Fisher too large to compute)";
	assert_eq!(output.tail, note);
	assert!(output.html_table().contains(&format!("<p>{note}</p>")));
	assert!(session.output.contains(note));
}

#[test]
fn grouped_numbers_count_like_text_in_number_order() {
	let data = Dataset {
		columns: vec![
			Column::new("Code", Number(vec![Some(10.), Some(2.), None, Some(2.)])),
			Column::new(
				"Word",
				Text(vec![
					Some("10".into()),
					Some("2".into()),
					None,
					Some("2".into()),
				]),
			),
		],
	};
	let table = summarize(
		&data,
		&[("Code".into(), true), ("Word".into(), false)],
		None,
		false,
		false,
		DateOrder::YearMonthDay,
	)
	.unwrap();
	let rows = &table.rows;
	assert_eq!(rows[2].label, "2");
	assert_eq!(rows[3].label, "10");
	assert_eq!(rows[2].cells, rows[7].cells);
	assert_eq!(rows[3].cells, rows[6].cells);
	assert_eq!(rows[4].cells, rows[8].cells);
	assert!(summarize(
		&oracle_data(),
		&[("Visit".into(), true)],
		None,
		false,
		false,
		DateOrder::YearMonthDay
	)
	.unwrap_err()
	.contains("date"));
}

fn output(source: &str) -> String {
	let mut session = crate::program::Session::new(std::env::temp_dir());
	let numbers = |name: &str, v: &[i32]| {
		Column::new(name, Number(v.iter().map(|&n| Some(f64::from(n))).collect()))
	};
	session.data = Some(Dataset {
		columns: vec![
			numbers("Education", &[1, 2, 3, 2, 3, 1, 3, 2, 1, 3, 1, 2]),
			numbers("Sex", &[0, 1, 0, 1, 0, 1, 1, 0, 0, 1, 1, 0]),
			numbers("Days", &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12]),
		],
	});
	session.run(&crate::program::parse(source).unwrap()).unwrap();
	session.output
}

#[test]
fn hints_only_for_plain_codes_in_selected_records() {
	let table = output("TABLE1 Education Sex Days");
	assert!(table.contains("write (Education) (Sex) to count each value."));
	assert_eq!(table.matches("codes for groups").count(), 1);
	assert!(!output("TABLE1 (Education) (Sex) Days").contains("codes for groups"));
	assert!(output("SELECT Days <= 4\nTABLE1 Days").contains("write (Days)"));
	for cmd in [
		"REGRESS Days = Education",
		"LOGISTIC Sex = Education",
		"COXPH Days = Education * Sex (1)",
	] {
		assert!(output(cmd).contains("write (Education) to compare the groups."), "{cmd}");
	}
	for cmd in [
		"REGRESS Days = (Education)",
		"REGRESS Days = Sex",
		"SELECT Education < 3\nREGRESS Days = Education",
	] {
		assert!(!output(cmd).contains("codes for groups"), "{cmd}");
	}
}
