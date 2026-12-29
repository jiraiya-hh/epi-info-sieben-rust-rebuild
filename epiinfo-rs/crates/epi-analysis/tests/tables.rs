use epi_analysis::{crosstab, TableStats};
use epi_data::csv_reader::read_csv;

const DATA: &str =
	"Ate,Ill,Group\nYes,Yes,A\nYes,Yes,B\nYes,No,C\nNo,Yes,A\nNo,No,B\nNo,No,C\nNo,No,A\nYes,,B\n";

#[test]
fn two_by_two_puts_yes_first() {
	let d = read_csv(DATA.as_bytes()).unwrap();
	let t = crosstab(&d, "Ate", "Ill", None).unwrap();
	assert_eq!(t.row_labels, ["Yes", "No"]);
	assert_eq!(t.col_labels, ["Yes", "No"]);
	// a = ate & ill = 2, b = 1, c = 1, d = 3; one record missing Ill.
	assert_eq!(t.counts, [[2, 1], [1, 3]]);
	assert_eq!(t.missing, 1);
	let TableStats::TwoByTwo(r) = t.stats(0.95).unwrap() else { panic!() };
	assert!((r.odds_ratio.value.unwrap() - 6.0).abs() < 1e-12);
}

#[test]
fn larger_tables_are_ascending_with_chi_square() {
	let d = read_csv(DATA.as_bytes()).unwrap();
	let t = crosstab(&d, "Group", "Ill", None).unwrap();
	assert_eq!(t.row_labels, ["A", "B", "C"]);
	assert_eq!(t.col_labels, ["No", "Yes"]); // not 2 x 2: ascending
	assert_eq!(t.counts, [[1, 2], [1, 1], [2, 0]]);
	let TableStats::Larger { pearson, fisher } = t.stats(0.95).unwrap() else { panic!() };
	assert_eq!(pearson.df, 2.0);
	assert!(fisher.p > 0.0 && fisher.p <= 1.0);
}

#[test]
fn strata_share_rows_and_columns() {
	// Group C has only "No" for Ate among complete records, yet stays 2 x 2.
	let d = read_csv("Ate,Ill,Group\nYes,Yes,A\nNo,No,A\nYes,No,A\nNo,Yes,A\nYes,Yes,B\nNo,No,B\nNo,Yes,C\nNo,No,C\nYes,Yes,\n".as_bytes()).unwrap();
	let s = epi_analysis::crosstab_strata(&d, "Ate", "Ill", "Group").unwrap();
	assert_eq!(s.strata.iter().map(|(l, _)| l.as_str()).collect::<Vec<_>>(), ["A", "B", "C"]);
	assert_eq!(s.strata_missing, 1);
	assert!(s
		.strata
		.iter()
		.all(|(_, t)| t.row_labels == ["Yes", "No"] && t.col_labels == ["Yes", "No"]));
	assert_eq!(s.strata[2].1.counts, [[0, 0], [1, 1]]);
	// Strata add up to the crude table (of records with a stratum).
	let sum: u64 = s.strata.iter().map(|(_, t)| t.counts.iter().flatten().sum::<u64>()).sum();
	assert_eq!(sum, 8);
	let r = s.summary(0.95).unwrap();
	assert_eq!(r.strata.len(), 3);
}

fn answers(text: &[usize]) -> epi_data::Dataset {
	use epi_data::ColumnData::{Text, YesNo};
	let mut data = read_csv(include_bytes!("fixtures/yes_no.csv").as_slice()).unwrap();
	for &index in text {
		let column = &mut data.columns[index];
		let YesNo(v) = &column.data else { panic!() };
		column.data = Text(v
			.iter()
			.enumerate()
			.map(|(i, value)| {
				value.map(|yes| match (yes, i % 3) {
					(true, 0) => " yEs ".into(),
					(false, 0) => " NO".into(),
					(true, _) => "Yes".into(),
					(false, _) => "No".into(),
				})
			})
			.collect());
	}
	data
}

#[test]
fn text_answers_match_every_cell_and_statistic() {
	use epi_analysis::complex::{cs_tables, SurveySpec};
	use epi_analysis::matched::match_analysis;
	let typed = answers(&[]);
	let table = |d: &epi_data::Dataset| crosstab(d, "Ate", "Ill", None).unwrap();
	let strata = |d: &epi_data::Dataset| {
		epi_analysis::crosstab_strata(d, "Ate", "Ill", "Pair").unwrap()
	};
	let spec = SurveySpec { psu: "Pair".into(), ..Default::default() };
	let survey = |d: &epi_data::Dataset| cs_tables(d, "Ate", "Ill", &spec, 0.95).unwrap();
	let pairs =
		|d: &epi_data::Dataset| match_analysis(d, "Ate", "Ill", &["Pair".into()]).unwrap();
	let expected = table(&typed);
	assert_eq!(expected.counts, [[4, 2], [1, 3]]);
	for data in [answers(&[0]), answers(&[1]), answers(&[0, 1])] {
		let got = table(&data);
		assert_eq!(got, expected);
		assert_eq!(got.stats(0.95).unwrap(), expected.stats(0.95).unwrap());
		assert_eq!(strata(&data), strata(&typed));
		assert_eq!(survey(&data), survey(&typed));
		assert_eq!(pairs(&data), pairs(&typed));
	}
}

#[test]
fn explicit_order_wins_and_a_third_word_keeps_the_old_order() {
	use epi_analysis::complex::{cs_tables, SurveySpec};
	let mut data = answers(&[0, 1]);
	data.columns[0].text_order = Some(vec!["No".into(), "Yes".into()]);
	data.columns[1].text_order = Some(vec!["Yes".into(), "No".into()]);
	let table = crosstab(&data, "Ate", "Ill", None).unwrap();
	assert_eq!(table.row_labels, ["No", "Yes"]);
	assert_eq!(table.col_labels, ["Yes", "No"]);
	assert_eq!(table.counts, [[1, 3], [4, 2]]);
	let spec = SurveySpec { psu: "Pair".into(), ..Default::default() };
	let survey = cs_tables(&data, "Ate", "Ill", &spec, 0.95).unwrap();
	assert_eq!(survey.rows[0].0, "No");
	assert_eq!(survey.outcome_levels, ["Yes", "No"]);
	let data = read_csv("Ate,Ill\nYes,Yes\nNo,No\nUnknown,Yes\n".as_bytes()).unwrap();
	let table = crosstab(&data, "Ate", "Ill", None).unwrap();
	assert_eq!(table.row_labels, ["No", "Unknown", "Yes"]);
	assert_eq!(table.col_labels, ["No", "Yes"]);
	let two = crosstab(&data, "Ate", "Ill", Some(&[0, 1])).unwrap();
	assert_eq!(two.row_labels, ["No", "Yes"]);
}

#[test]
fn a_single_answer_and_missing_values_match_a_yes_no_field() {
	use epi_data::ColumnData::{Text, YesNo};
	let mut data = answers(&[]);
	let table = |d: &epi_data::Dataset| crosstab(d, "Ate", "Ill", None).unwrap();
	let values = [Some(" YES "), None, Some("yes")].into_iter().cycle().take(data.rows());
	data.columns[0].data = YesNo(values.clone().map(|v| v.map(|_| true)).collect());
	let expected = table(&data);
	data.columns[0].data = Text(values.map(|v| v.map(String::from)).collect());
	assert_eq!(table(&data), expected);
}
