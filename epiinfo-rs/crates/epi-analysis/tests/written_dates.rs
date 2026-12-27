//! Dates written 05/02/2026 in files: read the way the person writes them
//! (Display > Typing dates), one way throughout a column, and said so.

use epi_analysis::program::{parse, Session};
use epi_data::{ColumnData, DateOrder};

fn session(files: &[(&str, &str)]) -> (tempfile::TempDir, Session) {
	let dir = tempfile::tempdir().unwrap();
	for (name, text) in files {
		std::fs::write(dir.path().join(name), text).unwrap();
	}
	let session = Session::new(dir.path().to_owned());
	(dir, session)
}

fn run(s: &mut Session, program: &str) {
	s.run(&parse(program).unwrap()).unwrap();
}

fn shown(s: &Session, name: &str) -> Vec<String> {
	let data = &s.data.as_ref().unwrap().column(name).unwrap().data;
	(0..data.len()).map(|i| data.display(i).unwrap_or_else(|| "(.)".into())).collect()
}

const ONSETS: &str = "Id,Onset\n1,05/02/2026\n2,03/11/2026\n3,01/12/2026\n4,07/02/2026\n";
const MONTHS: &str = "DEFINE M NUMERIC\nASSIGN M = MONTH(Onset)\n";

#[test]
fn a_csv_follows_the_display_setting_and_says_so() {
	let (_dir, mut s) = session(&[("d.csv", ONSETS)]);
	run(&mut s, &format!("READ {{d.csv}}\n{MONTHS}"));
	assert_eq!(shown(&s, "M"), ["2", "11", "12", "2"]);
	assert!(s.output.contains("day first (05/02/2026 is 5 Feb 2026)"), "{}", s.output);

	s.display_date_order = DateOrder::MonthDayYear;
	run(&mut s, &format!("READ {{d.csv}}\n{MONTHS}"));
	assert_eq!(shown(&s, "M"), ["5", "3", "1", "7"]);
	assert!(s.output.contains("month first (05/02/2026 is 2 May 2026)"), "{}", s.output);

	// nothing says which way: never a guess
	s.display_date_order = DateOrder::YearMonthDay;
	run(&mut s, "READ {d.csv}");
	assert_eq!(shown(&s, "Onset")[0], "05/02/2026");
	assert!(s.output.contains("Onset: kept as text"), "{}", s.output);
}

#[test]
fn text_dates_in_excel_follow_it_too() {
	let (dir, mut s) = session(&[]);
	let texts = ["05/02/2026", "03/11/2026"].map(|t| Some(t.to_string())).to_vec();
	let data = epi_data::Dataset {
		columns: vec![epi_data::Column::new("Onset", ColumnData::Text(texts))],
	};
	s.data = Some(data);
	run(&mut s, "WRITE REPLACE \"Excel\" {d.xlsx} *");
	run(&mut s, "READ {d.xlsx}");
	assert_eq!(shown(&s, "Onset"), ["2026-02-05", "2026-11-03"]);
	assert!(dir.path().join("d.xlsx").exists());
}

#[test]
fn one_date_can_settle_the_column() {
	let (_dir, mut s) = session(&[
		("day.csv", "Onset\n05/02/2026\n25/12/2026\n"),
		("us.csv", "Onset\n05/02/2026 14:30\n12/25/2026 08:00\n"),
		("mixed.csv", "Onset\n25/12/2026\n12/25/2026\n"),
	]);
	run(&mut s, "READ {day.csv}");
	assert_eq!(shown(&s, "Onset"), ["2026-02-05", "2026-12-25"]);
	assert!(!s.output.contains("Onset:"), "nothing to say: {}", s.output);
	run(&mut s, "READ {us.csv}");
	assert_eq!(shown(&s, "Onset"), ["2026-05-02 14:30", "2026-12-25 08:00"]);
	assert!(s.output.contains("month first, because 12/25/2026"), "{}", s.output);
	run(&mut s, "READ {mixed.csv}");
	assert_eq!(shown(&s, "Onset"), ["25/12/2026", "12/25/2026"]);
	assert!(s.output.contains("some dates are day first and others month first"));
}

#[test]
fn programs_written_for_text_dates_still_work() {
	let (_dir, mut s) = session(&[("day.csv", "Onset\n05/02/2026\n25/12/2026\n")]);
	run(
		&mut s,
		"READ {day.csv}\nDEFINE A DATEFORMAT\nASSIGN A = DMY(Onset)\nDEFINE B DATEFORMAT\nASSIGN B = TXTTODATE(Onset)\n",
	);
	assert_eq!(shown(&s, "A"), ["2026-02-05", "2026-12-25"]);
	assert_eq!(shown(&s, "B"), ["2026-02-05", "2026-12-25"]);
	run(&mut s, "SELECT Onset <= \"05/02/2026\"");
	assert_eq!(s.selected, Some(vec![true, false]));
}

#[test]
fn each_combined_file_is_read_its_own_way() {
	let (_dir, mut s) = session(&[
		("a.csv", "Id,Onset\n1,05/02/2026\n2,25/12/2026\n"),
		("b.csv", "Id,Onset\n3,02/05/2026\n4,12/25/2026\n"),
		("c.csv", "Id,Onset\n5,05/02/2026\n"),
	]);
	run(&mut s, "READ {a.csv} {b.csv} {c.csv}");
	assert_eq!(
		shown(&s, "Onset"),
		["2026-02-05", "2026-12-25", "2026-02-05", "2026-12-25", "2026-02-05"]
	);
	assert!(s.output.contains("month first, because 12/25/2026"), "{}", s.output);
	assert!(s.output.contains("Files: b.csv."), "{}", s.output);
	assert!(s.output.contains("Files: c.csv."), "{}", s.output);
}

#[test]
fn merge_reads_text_dates_one_way() {
	// "unknown" keeps Seen as text in the second file
	let (_dir, mut s) = session(&[
		("main.csv", "Id,Seen\n1,2026-01-01\n2,2026-01-01\n3,2026-01-01\n"),
		("lab.csv", "Id,Seen\n1,05/02/2026\n2,12/25/2026\n3,unknown\n"),
	]);
	run(&mut s, "READ {main.csv}\nMERGE {lab.csv} Id :: Id");
	assert_eq!(shown(&s, "Seen")[..2], ["2026-05-02", "2026-12-25"]);
}

#[test]
fn if_says_where_missing_values_went() {
	let (_dir, mut s) = session(&[("d.csv", "Id,Age\n1,30\n2,\n3,9\n")]);
	let adult = "ASSIGN Adult = (+)\nELSE\nASSIGN Adult = (-)\nEND\n";
	run(&mut s, &format!("READ {{d.csv}}\nDEFINE Adult YN\nIF Age >= 15 THEN\n{adult}"));
	// as Epi Info 7 (Rule_CompareExp): a comparison with missing is not true
	assert_eq!(shown(&s, "Adult"), ["Yes", "No", "No"]);
	assert!(s.output.contains("1 record(s) with missing Age went to ELSE"), "{}", s.output);
	let before = s.output.len();
	run(&mut s, &format!("IF Age >= 15 AND Age <> (.) THEN\n{adult}"));
	assert!(!s.output[before..].contains("went to ELSE"), "asked about it");
}

#[test]
fn an_impossible_date_is_named() {
	let (_dir, mut s) = session(&[("d.csv", "Id,Seen\n1,31/02/2020\n2,x\n")]);
	run(&mut s, "READ {d.csv}\nDEFINE D DATEFORMAT\nASSIGN D = TXTTODATE(Seen)\n");
	assert_eq!(shown(&s, "D"), ["(.)", "(.)"]);
	assert!(s.output.contains("\"31/02/2020\" is not a real date, so it is missing."));
}

#[test]
fn a_variable_can_be_set_without_the_word_assign() {
	let (_dir, mut s) = session(&[("d.csv", ONSETS)]);
	run(&mut s, "READ {d.csv}\nDEFINE Mo NUMERIC\nMo = MONTH(Onset)\n");
	assert_eq!(shown(&s, "Mo"), ["2", "11", "12", "2"]);
}

#[test]
fn an_earlier_result_among_the_files_is_pointed_out() {
	let (_dir, mut s) = session(&[
		("a.csv", "Id\n1\n2\n"),
		("b.csv", "Id\n3\n"),
		("result.csv", "Id\n1\n2\n3\n"),
	]);
	run(&mut s, "READ {*.csv}");
	assert!(s.output.contains("result.csv has as many records as all the other files"));
	run(&mut s, "READ {a.csv} {b.csv}");
	assert_eq!(s.output.matches("as many records").count(), 1);
}

const SEEN: &str = "Id,Seen\n1,2026-01-12\n2,2026-06-15\n3,2026-12-01\n4,2026-12-20\n";

fn error(s: &mut Session, program: &str) -> String {
	let error = s.run(&parse(program).unwrap()).unwrap_err();
	format!("line {}: {}", error.line, error.message)
}

#[test]
fn a_program_with_both_date_orders_is_stopped() {
	let (_dir, mut s) = session(&[("d.csv", SEEN)]);
	for select in [
		"SELECT Seen >= 12/01/2026 AND Seen <= 12/31/2026",
		"SELECT Seen >= \"12/01/2026\" AND Seen <= \"12/31/2026\"",
		"SELECT \"12/01/2026\" <= Seen AND \"12/31/2026\" >= Seen",
		"SELECT Seen >= 12/01/2026\nSELECT Seen <= 12/31/2026",
	] {
		let e = error(&mut s, &format!("READ {{d.csv}}\n{select}"));
		assert!(e.contains("12/01/2026 is read day first (12 Jan 2026)"), "{e}");
		assert!(e.contains("12/31/2026 is only a date month first"), "{e}");
	}
	// month first, the same program has one meaning
	s.display_date_order = DateOrder::MonthDayYear;
	run(&mut s, "READ {d.csv}\nSELECT Seen >= 12/01/2026 AND Seen <= 12/31/2026");
	assert_eq!(s.selected, Some(vec![false, false, true, true]));
}

#[test]
fn output_says_how_a_date_was_read() {
	let (_dir, mut s) = session(&[("d.csv", SEEN)]);
	run(&mut s, "READ {d.csv}\nSELECT Seen >= 01/12/2026 AND Seen <= 31/12/2026\nFREQ Id");
	assert_eq!(s.selected, Some(vec![false, false, true, true]));
	assert_eq!(s.output.matches("01/12/2026 is read day first: 1 Dec 2026.").count(), 1);
	let before = s.output.len();
	run(&mut s, "READ {d.csv}\nSELECT Seen >= 05/05/2026 AND Seen <= 12/31/2026");
	assert_eq!(s.selected, Some(vec![false, true, true, true]));
	assert!(!s.output[before..].contains("is read"), "only one meaning");
}

#[test]
fn text_that_looks_like_a_date_is_left_alone() {
	let (_dir, mut s) = session(&[("d.csv", "Code\n12/01/2026\nx\n12/31/2026\n")]);
	run(&mut s, "READ {d.csv}\nSELECT Code = \"12/01/2026\" OR Code = \"12/31/2026\"");
	assert_eq!(s.selected, Some(vec![true, false, true]));
}

#[test]
fn year_month_day_needs_no_quotes() {
	let (_dir, mut s) = session(&[("d.csv", SEEN)]);
	run(&mut s, "READ {d.csv}\nSELECT Seen >= 2026-12-01 AND Seen <= 2026-12-31");
	assert_eq!(s.selected, Some(vec![false, false, true, true]));
	assert!(!s.output.contains("is read"));
	run(
		&mut s,
		"SELECT\nDEFINE D DATEFORMAT\nASSIGN D = 2026-12-01\nDEFINE N NUMERIC\nASSIGN N = 2026-1-5\n",
	);
	assert_eq!(shown(&s, "D")[0], "2026-12-01");
	assert_eq!(shown(&s, "N")[0], "2020", "still a subtraction");
}
