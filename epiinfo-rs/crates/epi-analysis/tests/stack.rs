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

/// The combined data, one text line for each record, and all the notes.
fn combined(name: &str, fixtures: &[(&str, &str)], problems: Problems) -> (Vec<String>, String) {
	let dir = files(name, fixtures);
	let mut spec = spec(&["*.csv"]);
	spec.problems = problems;
	let result = read(&spec, &dir).unwrap();
	let shown = |i| {
		let cells =
			result.data.columns.iter().map(|c| c.data.display(i).unwrap_or_default());
		cells.collect::<Vec<_>>().join(",")
	};
	let notes: Vec<_> = result.files.iter().flat_map(|f| f.notes.clone()).collect();
	assert_eq!(result.problems.rows(), 0, "{notes:?}");
	((0..result.data.rows()).map(shown).collect(), notes.join("\n"))
}

/// A total counted as a record doubles the cases, wherever its name stands.
#[test]
fn stacking_leaves_out_totals_and_remarks_and_says_so() {
	let (rows, notes) = combined(
		"totals",
		&[
			("a.csv", "Clinic A,,,\nReport month: March,,,\n,,,\nID,Village,Age,Cases\nA1,V1,34,2\nA2,V2,12,3\n,,,\n,,,\nTotal,,,5\nPrepared by the nurse,,,\nChecked,,,\n,,,\n"),
			("b.csv", "ID,Village,Age,Cases\nB1,V3,40,1\nSub-total,,,1\nB2,V4,22,4\n,Grand Total:,,5\n"),
			("c.csv", "ID,Village,Age,Cases\nC1,V5,50,1.5\nC2,V6,60,2\n,,,3.5\nDate:,2026-03-31,,\n"),
		],
		Problems::Stop,
	);
	assert_eq!(
		rows,
		[
			"A1,V1,34,2",
			"A2,V2,12,3",
			"B1,V3,40,1",
			"B2,V4,22,4",
			"C1,V5,50,1.5",
			"C2,V6,60,2"
		],
		"{notes}"
	);
	for note in [
		"a row 9: total left out (Total | 5)",
		"a row 10: remark left out (Prepared by the nurse)",
		"a row 11: remark left out (Checked)",
		"b row 3: total left out (Sub-total | 1)",
		"b row 5: total left out (Grand Total: | 5)",
		"c row 4: total (the sum of the rows above) left out (3.5)",
		"c row 5: remark left out (Date: | 2026-03-31)",
	] {
		assert!(notes.contains(note), "{note} is not in:\n{notes}");
	}
}

/// Records that only look a little like a total or a remark.
#[test]
fn stacking_keeps_real_records() {
	for (name, text) in [
		("village", "ID,Village,Cases\n1,Total,1\n2,V1,2\n"),
		("half-filled", "Name,Age,Cases\nAung Aung,30,1\nSoe Soe,,\n"),
		("not-the-sum", "ID,Age,Cases\n1,30,2\n2,40,3\n,20,1\n"),
		("part-sum", "ID,Age,Cases\n1,30,2\n2,40,3\n,33,5\n"),
		("one-above", "ID,Age,Cases\n1,30,2\n,30,2\n"),
		("zeros", "ID,Age,Cases\n1,30,0\n2,40,0\n,,0\n"),
		("after-gap", "ID,Age,Cases\n1,30,2\n,,\n2,40,3\n"),
	] {
		let records = text.lines().skip(1).filter(|l| *l != ",,").count();
		let (rows, notes) = combined(name, &[("a.csv", text)], Problems::Out);
		assert_eq!(rows.len(), records, "{name}: {notes}");
		assert!(!notes.contains("left out"), "{name}: {notes}");
	}
}

/// Every clinic writes the same title over several cells, so no file shows
/// the others what the headings are.
#[test]
fn stacking_skips_titles_that_every_file_has() {
	let sheet = |clinic: &str, id: u32| {
		format!("Clinic,{clinic},,\nReport month,March,2026,\n,,,\nID,Village,Age,Cases\n{id},V1,34,2\n{id}0,V2,12,3\n,,,\n,Total,,5\n")
	};
	let (a, b) = (sheet("A", 1), sheet("B", 2));
	let fixtures: [(&str, &str); 2] = [("a.csv", &a), ("b.csv", &b)];
	for count in [1, 2] {
		let (rows, notes) = combined(
			&format!("same-title-{count}"),
			&fixtures[..count],
			Problems::Stop,
		);
		let all = ["1,V1,34,2", "10,V2,12,3", "2,V1,34,2", "20,V2,12,3"];
		assert_eq!(rows, all[..count * 2], "{notes}");
		assert!(notes.contains("a: 2 title row(s) skipped"), "{notes}");
	}
}

/// Excel's plain CSV: é is one byte there.
#[test]
fn a_file_of_excel_letters_is_read_and_said() {
	let dir = files("letters", &[("c1.csv", "Town,Age\nDawei,3\n")]);
	std::fs::write(dir.join("c2.csv"), b"Town,Age\nMontr\xe9al,4\n").unwrap();
	let result = read(&spec(&["c?.csv"]), &dir).unwrap();
	let town = &result.data.column("Town").unwrap().data;
	assert_eq!(town.display(1).as_deref(), Some("Montr\u{e9}al"));
	let said = |k: usize| result.files[k].notes.join("\n");
	assert!(said(1).contains("Windows-1252") && said(1).contains("Town"), "{}", said(1));
	assert_eq!(said(0), "");
}
