use epi_analysis::{freq, FreqOptions};
use epi_data::csv_reader::read_csv;

#[test]
fn counts_percents_order_and_missing() {
	let d = read_csv("Ill,Sex,Age\nYes,M,30\nNo,f,40\nYes,F,30\n,m,\nYes,,50\n".as_bytes())
		.unwrap();
	let t = freq(&d, "ill", &FreqOptions::default()).unwrap();
	// No before Yes (stored 0 and 1), missing left out.
	let got: Vec<(&str, u64)> = t.rows.iter().map(|r| (r.label.as_str(), r.count)).collect();
	assert_eq!(got, [("No", 1), ("Yes", 3)]);
	assert_eq!((t.total, t.missing), (4, 1));
	assert!((t.rows[0].percent - 25.0).abs() < 1e-12
		&& (t.rows[1].cum_percent - 100.0).abs() < 1e-12);

	// Text: alphabetical ignoring case, uppercase first on a tie; "F" and
	// "f" stay different values.
	let sex: Vec<String> = freq(&d, "Sex", &FreqOptions::default())
		.unwrap()
		.rows
		.into_iter()
		.map(|r| r.label)
		.collect();
	assert_eq!(sex, ["F", "f", "M", "m"]);

	// Numbers ascending; include-missing puts "(.)" first.
	let age = freq(&d, "Age", &FreqOptions { include_missing: true, ..Default::default() })
		.unwrap();
	let got: Vec<(&str, u64)> = age.rows.iter().map(|r| (r.label.as_str(), r.count)).collect();
	assert_eq!(got, [("(.)", 1), ("30", 2), ("40", 1), ("50", 1)]);
	assert_eq!(age.total, 5);
}

#[test]
fn unknown_variable() {
	let d = read_csv("a\n1\n".as_bytes()).unwrap();
	assert_eq!(
		freq(&d, "b", &FreqOptions::default()).unwrap_err().to_string(),
		"there is no variable called \"b\""
	);
}

#[test]
fn means_by_group() {
	let d = read_csv("Age,Ill\n10,Yes\n20,Yes\n30,No\n,No\n50,\n40,No\n".as_bytes()).unwrap();
	let m = epi_analysis::means(&d, "Age", Some("Ill")).unwrap();
	assert_eq!(m.missing, 2);
	let g: Vec<(&str, f64)> = m.groups.iter().map(|(l, s)| (l.as_str(), s.mean)).collect();
	assert_eq!(g, [("No", 35.0), ("Yes", 15.0)]); // No (0) before Yes (1)
	assert!(m.tests.unwrap().t_tests.is_some());
	assert!(epi_analysis::means(&d, "Ill", None).is_err()); // not numeric
}

#[test]
fn means_shapiro_per_group_matches_r() {
	let values = "1,2,3,4,10";
	let csv = format!(
		"Age,Group\n{}",
		values.split(',')
			.flat_map(|v| [format!("{v},A\n"), format!("{v},B\n")])
			.collect::<String>()
	);
	let m = epi_analysis::means(&read_csv(csv.as_bytes()).unwrap(), "Age", Some("Group"))
		.unwrap();
	// R: shapiro.test(c(1,2,3,4,10)); both groups contain that sample.
	for (_, d) in &m.groups {
		let s = d.shapiro.unwrap();
		assert!((s.w - 0.835_788_316_420_996_9).abs() < 1e-12);
		assert!((s.p - 0.153_612_583_765_516_6).abs() < 1e-12);
	}
	let text = epi_analysis::report::means(&m);
	assert_eq!(text.matches("0.8358").count(), 2, "{text}");
	assert!(text.contains("Shapiro–Wilk normality test"), "{text}");
}
