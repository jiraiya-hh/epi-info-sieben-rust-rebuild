//! SET: which records READ takes, missing values, labels for yes/no,
//! percents and statistics.

use epi_analysis::program::{parse, Session};
use std::path::PathBuf;

fn run(src: &str) -> Result<(String, epi_data::Dataset), String> {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let mut s = epi_analysis::program::Session::new(dir);
	let p = epi_analysis::program::parse(src).map_err(|e| e.to_string())?;
	s.run(&p).map_err(|e| e.to_string())?;
	Ok((s.output, s.data.unwrap_or_default()))
}

#[test]
fn process_deleted_records() {
	use epi_data::project::{FieldDef, FieldType, FieldValue, Project};
	let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("set-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let path = dir.join("cases.db");
	let _ = std::fs::remove_file(&path);
	let mut p = Project::create(&path, "Cases").unwrap();
	let f = p.add_form("Cases").unwrap();
	p.add_field("Cases", f.pages[0].page_id, &FieldDef::new("Age", "Age", FieldType::Number))
		.unwrap();
	let f = p.form("Cases").unwrap();
	let ids: Vec<String> = [30.0, 4.0, 61.0]
		.iter()
		.map(|a| p.save(&f, None, &[("Age".into(), FieldValue::Number(*a))]).unwrap())
		.collect();
	p.set_deleted(&f, &ids[1], true).unwrap();
	drop(p);
	let read = format!("READ {{{}}}:Cases\n", path.display());
	assert_eq!(run(&read).unwrap().1.rows(), 2);
	// SET after READ reads the form again
	let (out, d) = run(&format!("{read}SET PROCESS = DELETED\n")).unwrap();
	assert!(out.contains("READ again: 1 records"), "{out}");
	assert_eq!(d.column("Age").unwrap().data.display(0).as_deref(), Some("4"));
	assert_eq!(run(&format!("SET PROCESS = BOTH\n{read}")).unwrap().1.rows(), 3);
	assert_eq!(run(&format!("SET DELETED = NO\n{read}")).unwrap().1.rows(), 2);
	assert!(run("SET PROCESS = SOME\n").unwrap_err().contains("UNDELETED, DELETED or BOTH"));
}

#[test]
fn freq_and_tables_follow_the_settings() {
	// defaults: no missing row, Yes/No, percents and statistics
	let (out, _) = run("READ {cases.csv}\nFREQ ILL\nTABLES VILLAGE ILL\n").unwrap();
	assert!(
		out.contains("Conf Limits")
			&& out.contains("Row %")
			&& out.contains("Col %")
			&& out.contains("Odds ratio"),
		"{out}"
	);
	let (out, _) = run("READ {cases.csv}\nSET YN = \"Oui\", \"Non\", \"Manque\" STATISTICS = NONE PERCENTS = OFF\nFREQ ILL\nTABLES VILLAGE ILL\n").unwrap();
	assert!(out.contains("Oui") && out.contains("Non"), "{out}");
	assert!(
		!out.contains("Conf Limits")
			&& !out.contains("Row %")
			&& !out.contains("Odds ratio"),
		"{out}"
	);
	assert!(out.contains("STATISTICS = NONE"), "{out}");
	// (+) alone; screen-only options are accepted and said to do nothing
	let (out, _) =
		run("SET (+) = \"Ill\" HYPERLINKS = ON\nREAD {cases.csv}\nFREQ ILL\n").unwrap();
	assert!(out.contains("Ill ") && out.contains("HYPERLINKS changes nothing"), "{out}");
	assert!(run("SET COLOR = RED\n").unwrap_err().contains("no option COLOR"));
}

/// The counts stand together as a plain table; the percents come after it.
#[test]
fn percents_stand_below_the_counts() {
	let table = |percents| {
		epi_analysis::report::cells_with(
			"VANILLA",
			"ILL",
			&["Yes".into(), "No".into()],
			&["Yes".into(), "No".into()],
			&[vec![43, 11], vec![3, 18]],
			percents,
		)
	};
	let out = table(true);
	let below = out.strip_prefix(table(false).as_str()).expect("the plain table first");
	let words: Vec<Vec<&str>> = below.lines().map(|l| l.split_whitespace().collect()).collect();
	assert_eq!(words[1], ["Yes", "79.63", "20.37", "100.00"]);
	assert_eq!(words[2], ["No", "14.29", "85.71", "100.00"]);
	assert_eq!(words[5], ["Yes", "93.48", "37.93", "72.00"]);
	assert_eq!(words[6], ["No", "6.52", "62.07", "28.00"]);
}

#[test]
fn missing_values_counted_when_asked() {
	let (out, _) = run("READ {cases.csv}\nSET MISSING = ON\nFREQ ONSET\n").unwrap();
	assert!(out.contains("(.)"), "{out}");
	let (out, _) = run("READ {cases.csv}\nFREQ ONSET\n").unwrap();
	assert!(!out.contains("(.) ") && out.contains("missing, not counted"), "{out}");
}

fn session(csv: &str, commands: &str, tag: &str) -> Session {
	let dir = std::env::temp_dir().join(format!("epi-layout-{tag}-{}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(dir.join("d.csv"), csv).unwrap();
	let mut s = Session::new(dir);
	s.run(&parse(&format!("READ {{d.csv}}\n{commands}\n")).unwrap()).unwrap();
	s
}

fn has_line(out: &str, words: &[&str]) -> bool {
	out.lines().any(|l| l.split_whitespace().eq(words.iter().copied()))
}

/// What belongs to a value stands on its line: limits in FREQ and MEANS.
#[test]
fn limits_stand_beside_their_values() {
	let s = session("X,G\n1,a\n2,a\n3,a\n", "FREQ G\nMEANS X", "limits");
	// R: binom.test(3, 3), t.test(c(1, 2, 3))
	assert!(has_line(&s.output, &["a", "3", "100.00%", "100.00%", "29.24%", "100.00%"]));
	assert!(has_line(&s.output, &["3", "2.0000", "1.0000", "-0.4841", "4.4841"]));
	assert!(has_line(&s.output, &["6.0000", "1.0000"]), "{}", s.output);
}

/// SUMMARIZE shows 4 decimals and keeps the full value.
#[test]
fn summarize_rounds_only_what_it_shows() {
	let s = session(
		"X,G\n1,1.123456\n1,1.123456\n2,1.123456\n",
		"SUMMARIZE M::AVG(X) N::COUNT() TO S STRATAVAR=G\nREAD S",
		"summarize",
	);
	assert!(has_line(&s.output, &["1.123456", "1.3333", "3"]), "{}", s.output);
	let epi_data::ColumnData::Number(m) = &s.data.as_ref().unwrap().column("M").unwrap().data
	else {
		panic!("M is a number");
	};
	assert_eq!(m[0], Some(4.0 / 3.0));
}

/// A zero cell is said in words, not as "Undefined (Undefined - Undefined)".
#[test]
fn zero_cells_are_said_in_words() {
	let csv = "E,O,S\nYes,Yes,a\nYes,No,a\nNo,No,a\nNo,No,a\nYes,Yes,b\nYes,No,b\nNo,Yes,b\nNo,No,b\n";
	let out = session(csv, "TABLES E O STRATAVAR=S", "zero").output;
	assert!(out.contains("Risk ratio: cannot be calculated (a cell is 0)"), "{out}");
	assert!(!out.contains("Undefined - Undefined"), "{out}");
}
