use std::path::PathBuf;

use epi_analysis::stack::{read, Problems, StackSpec};
use epi_data::Kind;

fn files(name: &str, fixtures: &[(&str, &str)]) -> PathBuf {
	let dir = std::env::temp_dir().join(format!("epi-stack-{}-{name}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	for (name, contents) in fixtures {
		std::fs::write(dir.join(name), contents).unwrap();
	}
	dir
}

fn spec(files: &[&str]) -> StackSpec {
	StackSpec {
		files: files.iter().map(|file| ((*file).into(), None)).collect(),
		..Default::default()
	}
}

#[test]
fn stacking_orders_patterns_and_lists() {
	let dir = files(
		"order",
		&[
			("c2.csv", "Age,Result\n21,N\n"),
			("c1.csv", "Age,Result\n11,Y\n"),
			("c3.csv", " Result , aGe \nY,31\n"),
		],
	);
	let mut pattern = spec(&["c?.csv"]);
	pattern.source = Some("Clinic".into());
	let result = read(&pattern, &dir).unwrap();
	assert_eq!(result.data.rows(), 3);
	let age = &result.data.column("Age").unwrap().data;
	assert_eq!(age.display(0).as_deref(), Some("11"));
	assert_eq!(age.display(2).as_deref(), Some("31"));
	assert_eq!(result.data.column("Clinic").unwrap().data.display(1).as_deref(), Some("c2"));
	let listed = read(&spec(&["c3.csv", "c1.csv", "c2.csv"]), &dir).unwrap();
	assert_eq!(listed.data.column("Age").unwrap().data.display(0).as_deref(), Some("31"));
	assert!(read(&spec(&["missing_*.csv"]), &dir).err().unwrap().contains("No files match"));
}

#[test]
fn stacking_reports_missing_columns_and_type_conflicts() {
	let dir = files("fill", &[("a.csv", "Age,Result\n21,ok\n"), ("b.csv", "age\nunknown\n")]);
	let mut spec = spec(&["a.csv", "b.csv"]);
	spec.fill = true;
	let result = read(&spec, &dir).unwrap();
	assert!(result.files[1]
		.differences
		.iter()
		.any(|note| note.contains("b.csv has no column Result")));
	assert!(result.files[1]
		.differences
		.iter()
		.any(|note| note.contains("as text (others: number)")));
	assert!(result.data.column("Result").unwrap().data.is_missing(1));
	assert_eq!(result.data.column("Age").unwrap().data.kind(), Kind::Text);
}

#[test]
fn stacking_finds_headings_and_keeps_problem_row_numbers() {
	let dir = files("problems", &[
		("a.csv", "Clinic A,December\r\nAge,Result\r\n11,positive\r\n"),
		("b.csv", "Clinic B\n\nResult,Age,\npositive,21,\n\nResult,Age,\nnegative,F,\nnegative,23,extra\npositive,25,\n"),
	]);
	let mut spec = spec(&["a.csv", "b.csv"]);
	let result = read(&spec, &dir).unwrap();
	assert_eq!(result.data.rows(), 3);
	assert_eq!(result.problems.rows(), 2);
	assert_eq!(result.problems.column("Row").unwrap().data.display(0).as_deref(), Some("7"));
	assert!(result.files[1].notes.iter().any(|note| note.contains("2 empty row(s)")));
	assert!(result.files[1].notes.iter().any(|note| note.contains("1 repeated heading")));
	spec.problems = Problems::In;
	let result = read(&spec, &dir).unwrap();
	assert_eq!(result.data.rows(), 5);
	assert_eq!(result.data.column("Age").unwrap().data.display(2).as_deref(), Some("F"));
	assert!(result.data.column("Problem").unwrap().data.display(3).unwrap().contains("extra"));
}
