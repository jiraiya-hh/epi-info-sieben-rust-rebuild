//! Tests of the printed reports.

use super::*;

#[test]
fn displayed_frequency_limits_are_exact_above_the_classic_cutoff() {
	let data = epi_data::Dataset {
		columns: vec![epi_data::Column::new(
			"Case",
			epi_data::ColumnData::Number(
				(0..300).map(|i| Some(if i == 0 { 1.0 } else { 0.0 })).collect(),
			),
		)],
	};
	let table = crate::freq(&data, "Case", &Default::default()).unwrap();
	assert_eq!(table.method, epi_stats::freq::LimitMethod::Wilson);
	let display = FrequencyOutput::new(0..0, &table, true);
	// R: 100 * binom.test(1, 300)$conf.int.
	assert_eq!(display.rows[2][4..], ["0.01%", "1.84%"]);
	assert_eq!(FrequencyOutput::new(0..0, &table, false).rows[0].len(), 4);
}

#[test]
fn means_display_has_striped_sections_and_the_t_statistic() {
	let data = epi_data::Dataset {
		columns: vec![epi_data::Column::new(
			"Age",
			epi_data::ColumnData::Number(vec![Some(1.0), Some(2.0), Some(3.0)]),
		)],
	};
	let result = crate::means::means(&data, "Age", None).unwrap();
	let display = FrequencyOutput::means(0..0, &result);
	assert_eq!(display.header_rows, [0, 1, 3, 5, 7]);
	assert!(display.statistic.starts_with("T statistic "));
	assert!(display.statistic.contains(" · df 2 · p "));
	assert!(display.tail.is_empty());
	assert!(!display.web_table);
	// R: t.test(c(1, 2, 3))$conf.int = -0.4841377 4.4841377
	let (lo, hi) = mean_ci(&result.groups[0].1).unwrap();
	assert!((lo + 0.484_137_7).abs() < 1e-6 && (hi - 4.484_137_7).abs() < 1e-6);
}

#[test]
fn wide_numbers_stay_in_separate_report_columns() {
	let data = epi_data::csv_reader::read_csv(
		"X,Y,Ill\n1,3,Yes\n2,5,No\n3,4,Yes\n4,8,No\n5,9,Yes\n6,10,No\n".as_bytes(),
	)
	.unwrap();
	let terms = [crate::TermSpec::parse("X")];
	let mut linear = crate::regress(&data, "Y", &terms, 0.95).unwrap();
	let constant = linear.fit.terms.last_mut().unwrap();
	constant.se = 0.0793;
	constant.f = 128_825_555.521_6;
	let output = regress(&linear, 0.95);
	let constant =
		output.lines().find(|line| line.trim_start().starts_with("CONSTANT")).unwrap();
	let fields: Vec<_> = constant.split_whitespace().collect();
	assert_eq!(&fields[4..6], ["0.0793", "128825555.5216"]);

	let mut logit = crate::logistic(&data, "Ill", &terms, 0.95).unwrap();
	logit.fit.terms[0].odds_ratio = 1e15;
	logit.fit.terms[0].lower = 1e14;
	logit.fit.terms[0].upper = 1e16;
	logit.fit.score = (1e15, 12_345_678.0, 0.02);
	let output = logistic(&logit, 0.95);
	assert!(output.lines().any(|line| {
		let fields: Vec<_> = line.split_whitespace().collect();
		fields.get(1..4)
			== Some([
				"1000000000000000.0000",
				"100000000000000.0000",
				"10000000000000000.0000",
			]
			.as_slice())
	}));

	let score = output.lines().find(|line| line.trim_start().starts_with("Score")).unwrap();
	let fields: Vec<_> = score.split_whitespace().collect();
	assert_eq!(&fields[1..3], ["1000000000000000.0000", "12345678"]);

	let large = epi_data::csv_reader::read_csv(
		"Y\n1000000000000\n1000000000001\n1000000000002\n".as_bytes(),
	)
	.unwrap();
	let summary = crate::means(&large, "Y", None).unwrap();
	let output = means(&summary);
	assert!(output.lines().any(|line| {
		let fields: Vec<_> = line.split_whitespace().collect();
		fields.get(..2) == Some(["3", "1000000000001.0000"].as_slice())
	}));
	assert!(output
		.lines()
		.any(|line| { line.split_whitespace().next() == Some("3000000000003.0000") }));
	assert!(output.lines().any(|line| {
		let fields: Vec<_> = line.split_whitespace().collect();
		fields.first() == Some(&"1000000000000") && fields.get(2) == Some(&"1000000000001")
	}));
}
