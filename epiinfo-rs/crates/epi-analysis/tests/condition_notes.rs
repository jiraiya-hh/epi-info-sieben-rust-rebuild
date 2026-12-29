//! Notes on conditions that run but seldom mean what they say. The result of
//! the condition itself must not change.

use epi_analysis::program::{parse, Session};
use epi_data::{Column, ColumnData, Dataset};

fn output(condition: &str) -> String {
	let text = |v: [&str; 4]| ColumnData::Text(v.map(|s| Some(s.into())).to_vec());
	let columns = vec![
		Column::new("Age", ColumnData::Number([10., 40., 60., 5.].map(Some).to_vec())),
		Column::new(
			"Ill",
			ColumnData::YesNo([true, false, true, false].map(Some).to_vec()),
		),
		Column::new("Ate Food", text(["Yes", "No", "Yes", "No"])),
		Column::new("Code", text(["1", "2", "3", "4"])),
	];
	let data = Dataset { columns };
	let mut session = Session::default();
	session.data = Some(data);
	session.run(&parse(condition).unwrap()).unwrap();
	session.output.clone()
}

#[test]
fn a_value_that_stands_alone_gets_a_note() {
	for (condition, count, note) in [
		("Age = 10 OR 40", 4, "40 stands alone, so it counts as yes for every record. Did you mean Age = 40?"),
		("[Ate Food] = \"Yes\" OR \"No\"", 2, "\"No\" stands alone, so it counts as no for every record. Did you mean [Ate Food] = \"No\"?"),
		("Age = 10 OR 40 OR 60", 4, "60 stands alone, so it counts as yes for every record. Did you mean Age = 60?"),
	] {
		let out = output(&format!("SELECT {condition}"));
		assert!(out.contains(&format!("SELECT: {count} of 4 records")), "{out}");
		assert!(out.contains(note), "{out}");
	}
}

#[test]
fn a_value_of_another_kind_gets_a_note() {
	for (condition, count, note) in [
		(
			"Ill = \"Yes\"",
			0,
			"Ill is a Yes/No variable, so \"Yes\" never matches it. Write Ill = (+).",
		),
		("Ill <> \"no\"", 4, "Write Ill <> (-)."),
		("Ill = \"\"", 0, "Write Ill = (.)."),
		("Age = \"10\"", 0, "Age is a number, so \"10\" never matches it. Write Age = 10."),
		(
			"[Ate Food] = (+)",
			0,
			"[Ate Food] is text, so (+) never matches it. Write [Ate Food] = \"Yes\".",
		),
		("Code = 1", 0, "Code is text, so 1 never matches it. Write Code = \"1\"."),
	] {
		let out = output(&format!("SELECT {condition}"));
		assert!(
			out.contains(&format!("SELECT: {count} of 4 records")),
			"{condition}: {out}"
		);
		assert!(out.contains(note), "{out}");
	}
}

#[test]
fn an_if_says_it_once_and_sound_conditions_say_nothing() {
	let out = output(
		"DEFINE Sick YN\nIF Ill = \"Yes\" OR Ill = \"Yes\" THEN\nASSIGN Sick = (+)\nEND",
	);
	assert_eq!(out.matches("Note:").count(), 1, "{out}");
	for condition in [
		"Age = 10 OR Age = 40",
		"Ill = (+) AND Age > 5",
		"Ill = 1",
		"Ill = (.) OR Ill",
		"[Ate Food] LIKE \"Y*\"",
		"NOT (Code = \"1\")",
	] {
		let out = output(&format!("SELECT {condition}"));
		assert!(!out.contains("Note:"), "{condition}: {out}");
	}
}
