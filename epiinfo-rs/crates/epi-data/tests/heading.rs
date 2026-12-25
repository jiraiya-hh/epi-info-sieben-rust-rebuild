//! Title and legend rows above the headings, and headings used twice.

use epi_data::heading::{open_from, top};
use epi_data::write::{write_xlsx, WriteMode};
use epi_data::{Column, ColumnData, Dataset};
use std::path::PathBuf;

/// Headings in row 6: a blank row and a quoted line break come first.
const REPORT: &str = "\
Clinic A,,,,
\"Report
for March\",,,,

1=yes,0=no,,,
,,,,
ID,Type,Age,Type,Seen
1,a,34,x,2026-03-01
2,b,.,y,2026-03-02
";

fn file(dir: &tempfile::TempDir, name: &str, text: &str) -> PathBuf {
	let path = dir.path().join(name);
	std::fs::write(&path, text).unwrap();
	path
}

#[test]
fn finds_the_headings_below_a_title_and_a_legend() {
	let dir = tempfile::tempdir().unwrap();
	let path = file(&dir, "report.csv", REPORT);
	let found = top(&path, None).unwrap().unwrap();
	assert_eq!((found.first, found.likely), (1, 6));
	assert_eq!(found.names(6), ["ID", "Type", "Age", "Type", "Seen"]);
	assert!(found.names(0).is_empty() && found.names(999).is_empty());
}

/// Reading from a row is the same as deleting the rows above by hand.
#[test]
fn reading_from_a_row_equals_deleting_the_rows_above() {
	let dir = tempfile::tempdir().unwrap();
	for ends in ["\n", "\r\n", "\r"] {
		let text = REPORT.replace('\n', ends);
		let whole = file(&dir, "whole.csv", &text);
		let cut = file(&dir, "cut.csv", &text[text.find("ID,").unwrap()..]);
		let data = open_from(&whole, None, 6).unwrap();
		assert_eq!(data, epi_data::open(&cut, None).unwrap(), "{ends:?}");
		assert_eq!(data.names(), ["ID", "Type", "Age", "Type_2", "Seen"]);
		assert_eq!(
			data.column("Age").unwrap().data,
			ColumnData::Number(vec![Some(34.0), None])
		);
	}
}

#[test]
fn a_repeated_heading_keeps_its_own_values_and_is_reported() {
	let dir = tempfile::tempdir().unwrap();
	let path = file(&dir, "a.csv", "Type,Type_2,type,Type\n1,2,3,4\n");
	let data = epi_data::open(&path, None).unwrap();
	assert_eq!(data.names(), ["Type", "Type_2", "type_3", "Type_4"]);
	for (name, value) in [("Type", 1.0), ("Type_2", 2.0), ("Type_3", 3.0), ("Type_4", 4.0)] {
		assert_eq!(
			data.column(name).unwrap().data,
			ColumnData::Number(vec![Some(value)]),
			"{name}"
		);
	}
	assert_eq!(
		data.read_notes(),
		["The heading type is used 3 times; after the first: type_3, Type_4."]
	);
}

/// A title over several cells, and the column's totals below.
#[test]
fn a_wide_title_is_not_the_headings() {
	let dir = tempfile::tempdir().unwrap();
	let text = "Clinic B,Month,March,\nID,Village,Age,Cases\n1,V3,40,1\n,Total,,1\n";
	let found = top(&file(&dir, "wide.csv", text), None).unwrap().unwrap();
	assert_eq!((found.first, found.likely), (1, 2));
}

#[test]
fn ordinary_files_keep_their_first_row() {
	let dir = tempfile::tempdir().unwrap();
	for text in [
		"ID,Age\n1,34\n2,40\n",
		"Name,Village\nAung,Hpa-An\nSoe,Dawei\n",  // all words
		",Village,Age\n1,Dawei,34\n2,Hpa-An,40\n", // R's row numbers
		"Name,\nAung,Dawei\nSoe,Hpa-An\n",         // nothing shows where the table starts
		"ID\n1\n",
		"ID,2024,2025\n1,5,6\n", // years as headings
		"Name,Age,,\nAung,34,x,y\nSoe,NA,x,y\n",
		"ID,Age\n",
	] {
		let found = top(&file(&dir, "plain.csv", text), None).unwrap().unwrap();
		assert_eq!((found.first, found.likely), (1, 1), "{text}");
	}
	assert!(top(&file(&dir, "empty.csv", ""), None).unwrap().is_none());
	assert!(top(&file(&dir, "form.db", ""), None).unwrap().is_none());
}

#[test]
fn a_row_that_cannot_hold_headings_is_refused() {
	let dir = tempfile::tempdir().unwrap();
	let path = file(&dir, "report.csv", REPORT);
	for row in [0, 3, 5, 99] {
		let e = open_from(&path, None, row).unwrap_err().to_string();
		assert!(e.contains(&format!("row {row} is empty")), "{e}");
	}
	let project = file(&dir, "form.db", "");
	assert!(open_from(&project, None, 2).is_err());
}

#[test]
fn excel_rows_are_read_from_the_chosen_row() {
	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("report.xlsx");
	let text = |cells: [&str; 4]| {
		ColumnData::Text(
			cells.iter().map(|c| (!c.is_empty()).then(|| c.to_string())).collect(),
		)
	};
	let sheet = Dataset {
		columns: vec![
			Column::new("Clinic A", text(["1=yes", "Type", "a", "b"])),
			Column::new("", text(["", "Type", "7", "8"])),
			Column::new("", text(["", "Age", "34", "40"])),
		],
	};
	write_xlsx(&path, None, &sheet, WriteMode::Replace).unwrap();
	let found = top(&path, None).unwrap().unwrap();
	assert_eq!((found.first, found.likely), (1, 3));
	let data = open_from(&path, None, 3).unwrap();
	assert_eq!(data.names(), ["Type", "Type_2", "Age"]);
	assert_eq!(data.rows(), 2);
	assert_eq!(
		data.column("Type_2").unwrap().data,
		ColumnData::Number(vec![Some(7.0), Some(8.0)])
	);
	assert!(open_from(&path, None, 9).is_err());
}

#[test]
fn a_heading_on_two_lines_becomes_one_line() {
	let dir = tempfile::tempdir().unwrap();
	let file = dir.path().join("a.csv");
	std::fs::write(&file, "\"GPS\nLat\",\"GPS\r\nLong\",Two  spaces,\"GPS\n Lat\"\n1,2,3,4\n")
		.unwrap();
	let data = epi_data::open::open(&file, None).unwrap();
	let names: Vec<_> = data.columns.iter().map(|c| c.name.as_str()).collect();
	assert_eq!(names[..3], ["GPS Lat", "GPS Long", "Two  spaces"]);
	assert_ne!(names[3], "GPS Lat");
}
