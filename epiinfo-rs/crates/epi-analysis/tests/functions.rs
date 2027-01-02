//! Chapter 14 functions, each checked against what CDC's rule computes
//! (Epi.Core.EnterInterpreter/Rules/Functions/Rule_*.cs).

use epi_analysis::program::{eval, parse_expr, Val};
use epi_data::{Column, ColumnData, Dataset, Date};

fn data() -> Dataset {
	Dataset {
		columns: vec![
			Column::new(
				"NAME",
				ColumnData::Text(vec![
					Some("anna smith".into()),
					Some("Bo".into()),
				]),
			),
			Column::new("X", ColumnData::Number(vec![Some(-2.5), Some(3.565)])),
			Column::new(
				"T",
				ColumnData::Text(vec![
					Some("1990/01/15".into()),
					Some("12/25/2024".into()),
				]),
			),
			Column::new(
				"VISIT",
				ColumnData::Date(vec![
					Date::from_ymd(2024, 2, 29),
					Date::from_ymd(2024, 3, 1),
				]),
			),
		],
	}
}

fn at(expr: &str, row: usize) -> Val {
	eval(&parse_expr(expr).unwrap(), &data(), row).unwrap_or_else(|e| panic!("{expr}: {e}"))
}

fn num(expr: &str, row: usize) -> f64 {
	match at(expr, row) {
		Val::Num(x) => x,
		v => panic!("{expr}: {v:?}"),
	}
}

fn text(expr: &str, row: usize) -> String {
	match at(expr, row) {
		Val::Text(t) => t,
		v => panic!("{expr}: {v:?}"),
	}
}

/// A number far too large (a phone number column) gives missing, not a crash
/// or a made-up date; ordinary sums are as before.
#[test]
fn a_date_never_leaves_the_calendar() {
	let day = |y, m, d| Val::Date(Date::from_ymd(y, m, d).unwrap());
	assert_eq!(at("VISIT + 1", 0), day(2024, 3, 1));
	assert_eq!(at("VISIT - 60", 0), day(2023, 12, 31));
	assert_eq!(at("VISIT + 3000000000", 0), Val::Missing);
	assert_eq!(at("VISIT - 3000000000", 0), Val::Missing);
	assert_eq!(at("VISIT + 959123456", 0), Val::Missing);
	let noon = "TXTTODATE(\"2024-02-29 12:00:00\")";
	assert!(matches!(at(&format!("{noon} + 1"), 0), Val::Date(_) | Val::DateTime(_)));
	assert_eq!(at(&format!("{noon} + 3000000000000"), 0), Val::Missing);
}

#[test]
fn round_is_half_away_from_zero_with_optional_decimals() {
	assert_eq!(num("ROUND(X)", 0), -3.0);
	assert_eq!(num("ROUND(2.5)", 0), 3.0);
	assert_eq!(num("ROUND(-2.5)", 0), -3.0);
	assert_eq!(num("ROUND(X, 2)", 1), 3.57);
	assert_eq!(num("ROUND(X, 1)", 0), -2.5);
}

#[test]
fn text_functions() {
	assert_eq!(num("FINDTEXT(\"SMITH\", NAME)", 0), 6.0); // 1-based, ignores case
	assert_eq!(num("FINDTEXT(\"x\", NAME)", 1), 0.0);
	assert_eq!(num("STRLEN(NAME)", 0), 10.0);
	assert_eq!(text("LINEBREAK()", 0), "\n");
	assert_eq!(text("TRIM(\"  North   Hill\u{a0} \")", 0), "North Hill");
	assert_eq!(at("TRIM(\"   \")", 0), Val::Missing);
	assert_eq!(
		text("PROPERCASE(\"north HILL-east (ng'ombe) 2b\")", 0),
		"North Hill-East (Ng'ombe) 2b"
	);
	assert_eq!(text("REPLACE(\"a@mail,com\", \",\", \".\")", 0), "a@mail.com");
	assert_eq!(text("REPLACE(\"12-34-56\", \"-\", \"\")", 0), "123456");
	assert_eq!(text("REPLACE(\"Ward a\", \"A\", \"b\")", 0), "Ward a"); // capitals count
	assert_eq!(text("REPLACE(\"Ward\", \"\", \"b\")", 0), "Ward");
	assert_eq!(at("REPLACE(\"--\", \"-\", \"\")", 0), Val::Missing);
	assert_eq!(at("REPLACE((.), \"-\", \"\")", 0), Val::Missing);
}

#[test]
fn dates_and_times() {
	assert_eq!(at("TXTTODATE(T)", 0), Val::Date(Date::from_ymd(1990, 1, 15).unwrap()));
	assert_eq!(at("TXTTODATE(T)", 1), Val::Date(Date::from_ymd(2024, 12, 25).unwrap()));
	assert_eq!(at("TXTTODATE(\"no date\")", 0), Val::Missing);
	// day first by default (the Display setting): 1 December, not 12 January
	assert_eq!(
		at("TXTTODATE(\"1/12/2024\")", 0),
		Val::Date(Date::from_ymd(2024, 12, 1).unwrap())
	);
	assert_eq!(
		at("TXTTODATE(\"28/11/2024\")", 0),
		Val::Date(Date::from_ymd(2024, 11, 28).unwrap())
	);
	assert_eq!(
		at("TXTTODATE(\"18-Dec-17\")", 0),
		Val::Date(Date::from_ymd(2017, 12, 18).unwrap())
	);
	// a written date in an expression, as in SELECT Onset >= 01/12/2024
	assert_eq!(at("01/12/2024", 0), Val::Date(Date::from_ymd(2024, 12, 1).unwrap()));
	assert_eq!(num("10 / 2 / 5", 0), 1.0);
	assert_eq!(text("NUMTOTIME(13, 45, 10)", 0), "13:45:10");
	assert_eq!(num("HOUR(TXTTODATE(\"2024-01-01 14:05:09\"))", 0), 14.0);
	assert_eq!(num("MINUTE(TXTTODATE(\"2024-01-01 14:05:09\"))", 0), 5.0);
	assert_eq!(num("SECOND(TXTTODATE(\"2024-01-01 14:05:09\"))", 0), 9.0);
}

#[test]
fn format_named_and_patterns() {
	assert_eq!(text("FORMAT(X, \"0.00\")", 1), "3.57");
	assert_eq!(text("FORMAT(1234567.891, \"Standard\")", 0), "1,234,567.89");
	assert_eq!(text("FORMAT(0.256, \"Percent\")", 0), "25.60%");
	assert_eq!(text("FORMAT(VISIT, \"dd/MM/yyyy\")", 0), "29/02/2024");
	assert_eq!(text("FORMAT(VISIT, \"Long Date\")", 1), "March 1, 2024");
	assert_eq!(text("FORMAT(0, \"Yes/No\")", 0), "No");
	assert_eq!(text("FORMAT(X)", 0), "-2.5");
}

#[test]
fn numbers_files_and_counts() {
	assert_eq!(num("RECORDCOUNT", 0), 2.0);
	assert_eq!(num("STEP(5, 3)", 0), 1.0);
	assert_eq!(num("STEP(2, 3)", 0), 0.0);
	assert_eq!(num("COS(0)", 0), 1.0);
	for _ in 0..50 {
		let r = num("RND(1, 4)", 0);
		assert!((1.0..4.0).contains(&r) && r.fract() == 0.0, "{r}");
	}
	let here = env!("CARGO_MANIFEST_DIR").to_string() + "/Cargo.toml";
	assert_eq!(at(&format!("EXISTS(\"{here}\")"), 0), Val::Bool(true));
	assert_eq!(at("EXISTS(\"/no/such/file\")", 0), Val::Bool(false));
	assert!(matches!(at(&format!("FILEDATE(\"{here}\")"), 0), Val::DateTime(_)));
}

#[test]
fn poisson_limits_match_r() {
	// R: poisson.test(x)$conf.int
	for (x, lcl, ucl) in [
		(0.0, 0.0, 3.688879454),
		(3.0, 0.6186721229, 8.76727307),
		(12.0, 6.200575109, 20.96158505),
		(100.0, 81.36399125, 121.6267938),
	] {
		assert!((num(&format!("POISSONLCL({x})"), 0) - lcl).abs() < 1e-8, "LCL {x}");
		assert!((num(&format!("POISSONUCL({x})"), 0) - ucl).abs() < 1e-7, "UCL {x}");
	}
	assert_eq!(at("POISSONLCL(2.5)", 0), Val::Missing);
}

/// CDC runs ASSIGN with GROUPROWINDEX / LAGVALUE forward over the records,
/// each looking at the record before (in SORT order).
#[test]
fn grouprowindex_and_lagvalue_follow_sort_order() {
	let dir = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("functions-lag");
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(
		dir.join("v.csv"),
		"PID,VISIT\n1,2024-01-05\n2,2024-01-10\n1,2024-03-05\n1,2024-02-05\n2,2024-02-10\n",
	)
	.unwrap();
	let mut s = epi_analysis::program::Session::new(dir);
	let p = epi_analysis::program::parse(
		"READ {v.csv}\nSORT PID VISIT\nDEFINE N NUMERIC\nASSIGN N = GROUPROWINDEX(PID)\nDEFINE P NUMERIC\nASSIGN P = LAGVALUE(PID)\nLIST PID VISIT N P\n",
	)
	.unwrap();
	s.run(&p).unwrap();
	let rows: Vec<Vec<&str>> =
		s.output.lines()
			.filter(|l| l.trim_start().starts_with(['1', '2']))
			.map(|l| l.split_whitespace().collect())
			.collect();
	let got: Vec<(&str, &str, &str)> = rows.iter().map(|r| (r[0], r[2], r[3])).collect();
	assert_eq!(
		got,
		[
			("1", "1", "(.)"),
			("1", "2", "1"),
			("1", "3", "1"),
			("2", "1", "1"),
			("2", "2", "2")
		],
		"{}",
		s.output
	);
}

/// With no variable it numbers the records, only the selected ones and in
/// SORT order, as with one.
#[test]
fn grouprowindex_alone_numbers_the_records() {
	let dir = tempfile::tempdir().unwrap();
	std::fs::write(dir.path().join("v.csv"), "X\n7\n9\n8\n1\n").unwrap();
	let mut s = epi_analysis::program::Session::new(dir.path().to_path_buf());
	let p = "READ {v.csv}\nDEFINE A NUMERIC\nA = GROUPROWINDEX()\nSELECT X > 5\nSORT X\nDEFINE B NUMERIC\nB = GROUPROWINDEX() * 10";
	s.run(&epi_analysis::program::parse(p).unwrap()).unwrap();
	let get = |name: &str| s.data.as_ref().unwrap().column(name).unwrap().data.clone();
	let numbers = |v: [Option<f64>; 4]| epi_data::ColumnData::Number(v.to_vec());
	assert_eq!(get("A"), numbers([Some(1.0), Some(2.0), Some(3.0), Some(4.0)]));
	assert_eq!(get("B"), numbers([Some(10.0), Some(30.0), Some(20.0), None]));
}

#[test]
fn ordered_date_functions() {
	let leap_day = Val::Date(Date::from_ymd(2024, 2, 29).unwrap());
	for expr in [r#"DMY("29/2/2024")"#, r#"MDY("2-29-2024")"#, r#"YMD("2024.2.29")"#] {
		assert_eq!(at(expr, 0), leap_day, "{expr}");
	}
	assert_ne!(at(r#"DMY("3/5/2026")"#, 0), at(r#"MDY("3/5/2026")"#, 0));
	for expr in [r#"DMY("29/2/2023")"#, r#"MDY("2-29-24")"#, r#"DMY("2024-02-29")"#] {
		assert_eq!(at(expr, 0), Val::Missing, "{expr}");
	}
}

#[test]
fn calendar_functions() {
	for (expr, expected) in [
		(r#"FLOORDATE(YMD("2021-01-01"), "week")"#, "2020-12-27"),
		(r#"FLOORDATE(YMD("2021-01-01"), "week", 2)"#, "2020-12-28"),
		(r#"FLOORDATE(VISIT, "month")"#, "2024-02-01"),
		(r#"FLOORDATE(YMD("2024-11-30"), "quarter")"#, "2024-10-01"),
		(r#"FLOORDATE(VISIT, "year")"#, "2024-01-01"),
		(r#"ADDMONTHS(YMD("2024-01-31"), 1)"#, "2024-02-29"),
		(r#"ADDMONTHS(YMD("2023-03-31"), -1)"#, "2023-02-28"),
		(r#"ADDMONTHS(YMD("2023-12-31"), 2)"#, "2024-02-29"),
	] {
		assert_eq!(at(expr, 0), Val::Date(Date::parse(expected).unwrap()), "{expr}");
	}
	assert_eq!(num(r#"WEEKDAY(YMD("1969-12-28"))"#, 0), 1.0);
	assert_eq!(num(r#"WEEKDAY(YMD("2024-03-02"))"#, 0), 7.0);
	assert_eq!(num(r#"QUARTER(YMD("2024-10-01"))"#, 0), 4.0);
	assert_eq!(at(r#"FLOORDATE(VISIT, "week", 8)"#, 0), Val::Missing);
	assert_eq!(at("ADDMONTHS(VISIT, 1.5)", 0), Val::Missing);
	assert_eq!(at("ADDMONTHS(VISIT, 2147483647)", 0), Val::Missing);
}

#[test]
fn format_custom_date_patterns() {
	let date = r#"YMD("2026-03-05")"#;
	for (pattern, expected) in [
		("dd mmm yyyy", "05 Mar 2026"),
		("dddd, d mmmm yy", "Thursday, 5 March 26"),
		("ddd d.m.yy", "Thu 5.3.26"),
		("dd/mm/yyyy", "05/03/2026"),
		("yyyy-MM-dd", "2026-03-05"),
	] {
		assert_eq!(text(&format!(r#"FORMAT({date}, "{pattern}")"#), 0), expected);
	}
	let time = r#"TXTTODATE("2024-02-29 14:07:09")"#;
	for (pattern, expected) in [
		("dddd dd/mm/yyyy hh:nn:ss", "Thursday 29/02/2024 14:07:09"),
		("h:nn:ss", "14:07:09"),
		("dd/MM/yyyy HH:mm", "29/02/2024 14:07"),
		("Long Time", "2:07:09 PM"),
		("Short Time", "14:07"),
	] {
		assert_eq!(text(&format!(r#"FORMAT({time}, "{pattern}")"#), 0), expected);
	}
	assert_eq!(text(r#"FORMAT(VISIT, "hh:nn:ss")"#, 0), "00:00:00");
}

#[test]
fn exceldate_handles_the_excel_leap_year_bug_and_missing_values() {
	for (expression, y, m, d) in [
		("EXCELDATE(0)", 1899, 12, 31),
		("EXCELDATE(1)", 1900, 1, 1),
		("EXCELDATE(59.75)", 1900, 2, 28),
		("EXCELDATE(61)", 1900, 3, 1),
		("EXCELDATE(25569)", 1970, 1, 1),
	] {
		assert_eq!(at(expression, 0), Val::Date(Date::from_ymd(y, m, d).unwrap()));
	}
	for expression in [
		"EXCELDATE(60)",
		"EXCELDATE(60.5)",
		"EXCELDATE((.))",
		"EXCELDATE(1000000000000)",
		"EXCELDATE(\"unknown\")",
	] {
		assert_eq!(at(expression, 0), Val::Missing);
	}
	assert!(eval(&parse_expr("EXCELDATE(1, 2)").unwrap(), &data(), 0).is_err());
}

#[test]
fn elapsed_clock_times_from_project_and_csv() {
	use epi_data::project::{FieldDef, FieldType, FieldValue, Project};
	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("times.db");
	let mut project = Project::create(&path, "Study").unwrap();
	let form = project.add_form("Visits").unwrap();
	let values = [("Start", "08:15"), ("Finish", "10:45:30")];
	for (name, _) in values {
		project.add_field(
			"Visits",
			form.pages[0].page_id,
			&FieldDef::new(name, name, FieldType::Time),
		)
		.unwrap();
	}
	let record = values.map(|(name, time)| (name.into(), FieldValue::Text(time.into())));
	project.save(&project.form("Visits").unwrap(), None, &record).unwrap();
	drop(project);
	let csv = dir.path().join("times.csv");
	std::fs::write(&csv, "Start,Finish\n08:15:00,10:45:30\n").unwrap();
	for (path, table) in [(&path, Some("Visits")), (&csv, None)] {
		let dataset = epi_data::open(path, table).unwrap();
		assert!(matches!(dataset.column("Start").unwrap().data, ColumnData::Text(_)));
		let run = |expr: &str| eval(&parse_expr(expr).unwrap(), &dataset, 0);
		assert!(matches!(dataset.column("Finish").unwrap().data, ColumnData::Text(_)));
		for (function, expected) in
			[("HOURS", 9030.0 / 3600.0), ("MINUTES", 150.5), ("SECONDS", 9030.0)]
		{
			assert_eq!(
				run(&format!("{function}(Start, Finish)")).unwrap(),
				Val::Num(expected)
			);
			assert_eq!(
				run(&format!("{function}(Finish, Start)")).unwrap(),
				Val::Num(-expected)
			);
			for args in [r#"Start, "1976-07-04""#, r#""1976-07-04", Finish"#] {
				assert_eq!(
					run(&format!("{function}({args})")).unwrap_err(),
					format!("{function}(): use two times or two dates")
				);
			}
		}
		assert!(run("DAYS(Start, Finish)").unwrap_err().contains("is not a date"));
	}
	assert_eq!(num(r#"HOURS("1976-07-04 23:00", "1976-07-05 01:30")"#, 0), 2.5);
	assert_eq!(num(r#"SECONDS("23:00", "01:30")"#, 0), -77400.0);
}

#[test]
fn percent_is_mod_in_an_assignment() {
	use epi_analysis::program::{parse, Session};
	let mut session = Session::new(".");
	session.data = Some(data());
	let program = parse("DEFINE R NUMERIC\nASSIGN R = 7 % 3").unwrap();
	session.run(&program).unwrap();
	assert_eq!(
		session.data.unwrap().column("R").unwrap().data.display(0).as_deref(),
		Some("1")
	);
	for (percent, modulo) in [
		("2 + 7 % 3 * 2", "2 + 7 MOD 3 * 2"),
		("-7 % 3^2", "-7 MOD 3^2"),
		("7 % 0", "7 MOD 0"),
	] {
		assert_eq!(at(percent, 0), at(modulo, 0));
	}
	assert_eq!(at(r#" "95%" "#, 0), Val::Text("95%".into()));
	assert_eq!(at(r#" "95%" LIKE "*%" "#, 0), Val::Bool(true));
}

#[test]
fn txttodate_reads_written_months() {
	let date = Date::from_ymd(1976, 7, 4).unwrap();
	for written in ["Jul 4, 1976", "July 4, 1976", "4 Jul 1976", "4 July 1976", "4-Jul-1976"] {
		assert_eq!(at(&format!(r#"TXTTODATE("{written}")"#), 0), Val::Date(date));
	}
	for written in ["Jul 4, 76", "4 Jul 976", "31 Jul 1976 extra", "31 Jun 1976", "4 1976"] {
		assert_eq!(at(&format!(r#"TXTTODATE("{written}")"#), 0), Val::Missing);
	}
}
