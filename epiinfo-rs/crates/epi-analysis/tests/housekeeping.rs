//! The housekeeping commands: DISPLAY, UNDEFINE, HIDE/UNHIDE, ROUTEOUT and
//! CLOSEOUT, HEADER, TYPEOUT {file}, RUNPGM, QUIT, CANCEL SORT, DELETE and
//! UNDELETE.

use std::path::PathBuf;

fn session() -> epi_analysis::program::Session {
	epi_analysis::program::Session::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests"))
}

fn run(s: &mut epi_analysis::program::Session, src: &str) -> Result<(), String> {
	let p = epi_analysis::program::parse(src).map_err(|e| e.to_string())?;
	s.run(&p).map_err(|e| e.to_string())
}

fn tmp() -> tempfile::TempDir {
	tempfile::tempdir_in(std::env::temp_dir()).unwrap()
}

#[test]
fn display_hide_undefine() {
	let mut s = session();
	run(&mut s, "READ {cases.csv}\nDEFINE OLD\nASSIGN OLD = AGE >= 60\nHIDE NAME ONSET\nDISPLAY DBVARIABLES\nLIST *\n").unwrap();
	assert!(s.output.contains("OLD") && s.output.contains("made here"), "{}", s.output);
	assert!(s.output.contains("hidden"));
	// LIST * leaves the hidden NAME out; naming it still works
	let list_start = s.output.rfind("ID").unwrap();
	assert!(!s.output[list_start..].contains("Ma Hla"), "{}", s.output);
	run(&mut s, "LIST NAME\n").unwrap();
	assert!(s.output.contains("Ma Hla"));
	run(&mut s, "UNHIDE * EXCEPT ONSET\nUNDEFINE OLD\n").unwrap();
	assert!(s.data.as_ref().unwrap().column("OLD").is_none());
	assert!(run(&mut s, "UNDEFINE AGE\n").unwrap_err().contains("field of the data"));
	run(&mut s, "DISPLAY TABLES\n").unwrap();
	assert!(s.output.contains("cases.csv is one table"), "{}", s.output);
}

#[test]
fn display_aligns_the_type_after_long_names() {
	let mut s = session();
	let name = "NativeHawaiianOtherPacificIslander";
	run(&mut s, &format!("READ {{cases.csv}}\nDEFINE {name} NUMERIC\nDISPLAY DBVARIABLES\n"))
		.unwrap();
	let header = s.output.lines().find(|s| s.trim_start().starts_with("Variable ")).unwrap();
	let row = s.output.lines().find(|s| s.trim_start().starts_with(name)).unwrap();
	let column = header.find("Type").unwrap();
	assert!(row[..column].ends_with(' '));
	assert_eq!(row[..column].trim(), name);
	assert!(row[column..].starts_with("Number"));
}

#[test]
fn display_outtable_writes_a_session_table_not_the_source() {
	let mut s = session();
	run(&mut s, "READ {cases.csv}\nDISPLAY DBVARIABLES OUTTABLE=Vars\n").unwrap();
	assert!(s.output.contains("OUTTABLE:"), "{}", s.output);
	// The open data is still the source; Vars is a session table, not a file.
	assert!(s.data.as_ref().unwrap().column("ID").is_some(), "{}", s.output);
	assert!(s.tables.iter().any(|(n, _)| n == "Vars"), "{}", s.output);
	run(&mut s, "READ Vars\n").unwrap();
	let d = s.data.clone().unwrap();
	let names: Vec<&str> = d.columns.iter().map(|c| c.name.as_str()).collect();
	// OUTTABLE keeps the Epi Info 7 columns; First values is printed only
	assert_eq!(names, ["Variable", "Type", "Values", "Missing", "Note"], "{}", s.output);
	assert_eq!(d.rows(), 6, "{}", s.output); // the six cases.csv fields
}

#[test]
fn display_previews_selected_values() {
	let path = std::env::temp_dir().join(format!("epi-display-{}.csv", std::process::id()));
	std::fs::write(
		&path,
		format!("ID,Value,Label,Visit\n1,11,short,2026-01-02\n2,,{},2026-01-03\n3,33,last,2026-01-04\n", "é".repeat(45)),
	)
	.unwrap();
	let mut s = epi_analysis::program::Session::new(std::env::temp_dir());
	s.display_date_order = epi_data::DateOrder::MonthDayYear;
	run(
		&mut s,
		&format!(
			"READ {{{}}}\nSELECT ID > 1\nDISPLAY DBVARIABLES\nLIST Visit\n",
			path.display()
		),
	)
	.unwrap();
	std::fs::remove_file(path).unwrap();
	assert!(s.output.contains("First values"));
	assert!(s.output.contains("., 33"));
	assert!(s.output.contains("01/03/2026, 01/04/2026"), "{}", s.output);
	assert_eq!(s.output.matches("01/03/2026").count(), 2);
	assert!(s.output.contains(&format!("{}…", "é".repeat(39))));
	assert!(!s.output.contains("short"));
}

#[test]
fn display_dbvariables_defines_and_fields() {
	let mut s = session();
	run(
		&mut s,
		"DEFINE Site GLOBAL = 5\nREAD {cases.csv}\nDEFINE OLD\nASSIGN OLD = AGE >= 60\n",
	)
	.unwrap();

	let before = s.output.len();
	run(&mut s, "DISPLAY DBVARIABLES DEFINE\n").unwrap();
	let out = &s.output[before..];
	assert!(out.contains("OLD") && out.contains("Site"), "{out}");
	assert!(!out.contains("ID") && !out.contains("AGE") && !out.contains("VILLAGE"), "{out}");

	let before = s.output.len();
	run(&mut s, "DISPLAY DBVARIABLES FIELDVAR\n").unwrap();
	let out = &s.output[before..];
	assert!(out.contains("ID") && out.contains("AGE") && out.contains("VILLAGE"), "{out}");
	assert!(!out.contains("OLD") && !out.contains("Site"), "{out}");

	let before = s.output.len();
	run(&mut s, "DISPLAY DBVARIABLES LIST ID AGE\n").unwrap();
	let out = &s.output[before..];
	assert!(out.contains("ID") && out.contains("AGE"), "{out}");
	assert!(!out.contains("NAME") && !out.contains("VILLAGE"), "{out}");

	let before = s.output.len();
	run(&mut s, "DISPLAY DBVARIABLES ILL\n").unwrap();
	let out = &s.output[before..];
	assert!(out.contains("ILL") && !out.contains("ID"), "{out}");
}

#[test]
fn display_tables_and_dbviews_list_the_file() {
	let temp = tmp();
	let dir = temp.path();
	let db = epi_data::db::Db::sqlite(&dir.join("sample.db")).unwrap();
	db.batch("DROP TABLE IF EXISTS metaInfo;\
		 DROP TABLE IF EXISTS viewThing;\
		 DROP TABLE IF EXISTS plain;\
		 CREATE TABLE metaInfo (ID INTEGER, Name TEXT);\
		 CREATE TABLE viewThing (ID INTEGER);\
		 CREATE TABLE plain (A INTEGER, B INTEGER, C INTEGER)")
		.unwrap();

	let mut s = epi_analysis::program::Session::new(dir);
	run(&mut s, "DISPLAY TABLES {sample.db} OUTTABLE=T\n").unwrap();
	assert!(
		s.output.contains("Table")
			&& s.output.contains("Type")
			&& s.output.contains("Fields"),
		"{}",
		s.output
	);
	assert!(s.output.contains("metaInfo") && s.output.contains("Meta"), "{}", s.output);
	assert!(s.output.contains("viewThing") && s.output.contains("View"), "{}", s.output);
	assert!(s.output.contains("plain") && s.output.contains("Data"), "{}", s.output);
	assert!(s.output.contains("OUTTABLE: 3 row(s) to T"), "{}", s.output);
	run(&mut s, "READ T\n").unwrap();
	let d = s.data.clone().unwrap();
	let names: Vec<&str> = d.columns.iter().map(|c| c.name.as_str()).collect();
	assert_eq!(names, ["Table", "Type", "Fields"], "{}", s.output);
	assert_eq!(d.rows(), 3, "{}", s.output);
	let plain = (0..d.rows())
		.find(|&i| d.columns[0].data.display(i).as_deref() == Some("plain"))
		.unwrap();
	assert_eq!(d.columns[2].data.display(plain).as_deref(), Some("3"), "{}", s.output);

	let mut s = epi_analysis::program::Session::new(dir);
	run(&mut s, "DISPLAY DBVIEWS {sample.db}\n").unwrap();
	assert!(s.output.contains("metaInfo") && s.output.contains("Fields"), "{}", s.output);
}

#[test]
fn delete_undelete_sort() {
	let mut s = session();
	run(&mut s, "READ {cases.csv}\nDELETE AGE < 20\nFREQ VILLAGE\n").unwrap();
	assert!(s.output.contains("2 record(s) marked deleted"), "{}", s.output);
	assert!(s.output.contains("Total") && s.output.contains("  2 "), "{}", s.output);
	run(&mut s, "UNDELETE *\nSORT AGE\nCANCEL SORT\nLIST ID\n").unwrap();
	assert!(s.output.contains("UNDELETE: 2 record(s) back"));
	run(&mut s, "DELETE ILL = (-) PERMANENT\n").unwrap();
	assert_eq!(s.data.as_ref().unwrap().rows(), 2);
	assert!(s
		.output
		.contains("Your file is not changed. To keep the result: Data > Write (Export)."));
}

#[test]
fn typeout_formatting_styles_html_and_keeps_plain_text() {
	let mut s = session();
	s.typeout_output = Some(Vec::new());
	run(&mut s, "TYPEOUT \"Hello & goodbye\" (BOLD, ITALIC) TEXTFONT RED 12\nTYPEOUT \"Plain\" (STRIKEOUT)\n").unwrap();
	assert!(s.output.contains("\n  Hello & goodbye\n"), "{}", s.output);
	assert!(s.output.contains("\n  Plain\n"), "{}", s.output);
	assert!(!s.output.contains("<B>"), "{}", s.output);
	assert!(
		s.output.contains("(TYPEOUT: STRIKEOUT is not a TYPEOUT effect; ignored)"),
		"{}",
		s.output
	);
	let out = s.typeout_output.as_ref().unwrap();
	assert_eq!(out.len(), 2);
	assert!(
		out[0].html.contains(
			"<FONT SIZE=\"12\" COLOR=\"RED\"><B><I>Hello &amp; goodbye</I></B></FONT><BR/>"
		),
		"{}",
		out[0].html
	);
	assert_eq!(out[1].html, "Plain<BR/>");
}

/// An output file that cannot be written stops the program at that line: the
/// user must not find half a report later.
#[test]
fn routeout_that_cannot_write_says_so() {
	let temp = tmp();
	let dir = temp.path();
	std::fs::write(dir.join("a.csv"), "Age\n1\n").unwrap();
	std::fs::create_dir(dir.join("report.txt")).unwrap();
	let mut s = epi_analysis::program::Session::new(dir);
	let program = "READ {a.csv}\nROUTEOUT {report.txt} APPEND\nFREQ Age\n";
	let err = s.run(&epi_analysis::program::parse(program).unwrap()).unwrap_err();
	assert!(err.message.starts_with("ROUTEOUT: could not write"), "{}", err.message);
	assert!(!s.output.contains("FREQ"), "stopped before the next command");
}

#[test]
fn routeout_header_typeout_runpgm_quit() {
	let temp = tmp();
	let dir = temp.path();
	let out = dir.join("report.txt");
	let html = dir.join("report.html");
	std::fs::write(dir.join("note.txt"), "Prepared for the district team.").unwrap();
	std::fs::write(dir.join("part2.pgm"), "FREQ VILLAGE\nQUIT\nFREQ ILL\n").unwrap();
	let mut s = session();
	let src = format!(
		"READ {{cases.csv}}\nROUTEOUT {{{o}}}\nHEADER 1 \"Outbreak report\"\nTYPEOUT {{{n}}}\nRUNPGM {{{p}}}\nTYPEOUT \"after QUIT: not run\"\n",
		o = out.display(),
		n = dir.join("note.txt").display(),
		p = dir.join("part2.pgm").display()
	);
	run(&mut s, &src).unwrap();
	let written = std::fs::read_to_string(&out).unwrap();
	assert!(
		written.contains("Outbreak report\n  ===============")
			&& written.contains("Prepared for the district team."),
		"{written}"
	);
	assert!(written.contains("Loikaw"), "{written}"); // FREQ VILLAGE from part2
	assert!(!s.output.contains("after QUIT")); // QUIT stops everything
					    // an HTML route, then CLOSEOUT: later output is not written
	let mut s = session();
	run(
		&mut s,
		&format!(
			"READ {{cases.csv}}\nROUTEOUT {{{}}}\nFREQ ILL\nCLOSEOUT\nFREQ VILLAGE\n",
			html.display()
		),
	)
	.unwrap();
	let h = std::fs::read_to_string(&html).unwrap();
	assert!(h.contains("<pre>") && h.contains("ILL") && !h.contains("Demoso"), "{h}");
	// a program running itself stops
	std::fs::write(
		dir.join("loop.pgm"),
		format!("RUNPGM {{{}}}\n", dir.join("loop.pgm").display()),
	)
	.unwrap();
	let e = run(&mut session(), &format!("RUNPGM {{{}}}\n", dir.join("loop.pgm").display()))
		.unwrap_err();
	assert!(e.contains("more than 10"), "{e}");
}

/// The program that opens a file or an address on this desktop.
#[cfg(unix)]
const OPENER: &str = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };

#[cfg(unix)]
#[test]
fn printout_opens_current_output_and_named_files_in_browser() {
	// A child test process gets a fake opener. No browser runs.
	if let Some(dir) = std::env::var_os("EPI_TEST_PRINT_DIR") {
		let dir = PathBuf::from(dir);
		let mut s = epi_analysis::program::Session::new(dir);
		run(&mut s, "TYPEOUT \"Test report\"\nPRINTOUT\nPRINTOUT 'sample.txt'").unwrap();
		return;
	}
	let temp = tmp();
	let dir = temp.path();
	std::fs::write(dir.join("sample.txt"), "Named report").unwrap();
	let opener = dir.join(OPENER);
	write_script(
		&opener,
		"#!/bin/sh\nprintf '%s\\n' \"$1\" >> \"$EPI_TEST_PRINT_DIR/opened\"\n",
	);
	let result = std::process::Command::new(std::env::current_exe().unwrap())
		.args(["--exact", "printout_opens_current_output_and_named_files_in_browser"])
		.env("PATH", dir)
		.env("EPI_TEST_PRINT_DIR", dir)
		.env("EPIINFO_TEMP", dir)
		.output()
		.unwrap();
	assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stdout));
	// the opener is started without waiting (a real browser keeps running):
	// wait for both lines, in whichever order they arrive
	let mut opened = String::new();
	for _ in 0..100 {
		opened = std::fs::read_to_string(dir.join("opened")).unwrap_or_default();
		if opened.lines().count() >= 2 {
			break;
		}
		std::thread::sleep(std::time::Duration::from_millis(50));
	}
	let mut lines: Vec<&str> = opened.lines().collect();
	lines.sort();
	assert_eq!(
		lines.len(),
		2,
		"PRINTOUT should open the current output and the named report:\n{opened}"
	);
	let page = PathBuf::from(
		lines.iter()
			.find(|l| l.ends_with("epiinfo-output.html"))
			.expect("current output not opened"),
	);
	let html = std::fs::read_to_string(&page).unwrap();
	assert!(html.starts_with("<!doctype html>"), "{html}");
	assert!(html.contains("Test report"), "{html}");
	assert!(lines.contains(&dir.join("sample.txt").to_str().unwrap()), "{opened}");
}

/// A script this test process never holds open for writing: a program that
/// another test starts at that moment would inherit the open file, and the
/// system then refuses to run the script ("text file busy").
#[cfg(unix)]
fn write_script(path: &std::path::Path, text: &str) {
	let source = path.with_extension("source");
	std::fs::write(&source, text).unwrap();
	let status = std::process::Command::new("install")
		.args(["-m", "755"])
		.args([source.as_path(), path])
		.status()
		.unwrap();
	assert!(status.success());
}

#[cfg(unix)]
#[test]
fn execute_runs_only_the_approved_target() {
	use epi_analysis::program::Asker;
	let temp = tmp();
	let dir = temp.path();
	let p = dir.join("test helper");
	write_script(&p, "#!/bin/sh\nprintf '%s' \"$1\" > \"$2\"\n");
	let mut s = epi_analysis::program::Session::new(dir);
	let command = "EXECUTE WAITFOREXIT {test helper} \"two words\" {sent}";
	assert!(run(&mut s, command).is_err());
	s.asker = Some(Asker(Box::new(|_| Some("Yes".into()))));
	run(&mut s, command).unwrap();
	assert_eq!(std::fs::read_to_string(dir.join("sent")).unwrap(), "two words");
}

#[cfg(unix)]
#[test]
fn execute_opens_urls_with_the_desktop_opener() {
	use epi_analysis::program::Asker;
	// A child test process gets a fake opener. No browser or mail client runs.
	if let Some(dir) = std::env::var_os("EPI_TEST_OPENER_DIR") {
		let dir = PathBuf::from(dir);
		let mut s = epi_analysis::program::Session::new(dir);
		s.asker = Some(Asker(Box::new(|_| Some("Yes".into()))));
		run(&mut s, "EXECUTE WAITFOREXIT \"https://example.com\"\nEXECUTE WAITFOREXIT http://example.org\nEXECUTE WAITFOREXIT mailto:test@example.com\n").unwrap();
		return;
	}
	let temp = tmp();
	let dir = temp.path();
	let opener = dir.join(OPENER);
	write_script(
		&opener,
		"#!/bin/sh\nprintf '%s\\n' \"$1\" >> \"$EPI_TEST_OPENER_DIR/opened\"\n",
	);
	let result = std::process::Command::new(std::env::current_exe().unwrap())
		.args(["--exact", "execute_opens_urls_with_the_desktop_opener"])
		.env("PATH", dir)
		.env("EPI_TEST_OPENER_DIR", dir)
		.output()
		.unwrap();
	assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stdout));
	let opened = std::fs::read_to_string(dir.join("opened")).unwrap();
	assert!(opened.lines().any(|l| l == "https://example.com"), "{opened}");
	assert!(opened.lines().any(|l| l == "http://example.org"), "{opened}");
	assert!(opened.lines().any(|l| l == "mailto:test@example.com"), "{opened}");
}

#[test]
fn delete_files_and_tables_protects_the_open_source() {
	let temp = tmp();
	let dir = temp.path();
	let mut s = epi_analysis::program::Session::new(dir);
	std::fs::write(dir.join("live.csv"), "ID\n1\n").unwrap();
	std::fs::write(dir.join("old.csv"), "ID\n2\n").unwrap();
	run(&mut s, "READ {live.csv}").unwrap();
	assert!(run(&mut s, "DELETE {*.csv} RUNSILENT").is_err());
	assert!(dir.join("old.csv").is_file());
	assert!(run(&mut s, "DELETE {old.csv}").is_err());
	run(&mut s, "DELETE {old.csv} RUNSILENT").unwrap();
	assert!(!dir.join("old.csv").exists());
	let db = epi_data::db::Db::sqlite(&dir.join("sample.db")).unwrap();
	db.batch("DROP TABLE IF EXISTS Test; CREATE TABLE Test (ID INTEGER)").unwrap();
	run(&mut s, "DELETE TABLES {sample.db}:Test RUNSILENT").unwrap();
	assert!(!db.has_table("Test").unwrap());
}

fn project_field(name: &str, kind: epi_data::project::FieldType) -> epi_data::project::FieldDef {
	epi_data::project::FieldDef::new(name, name, kind)
}

fn project_value(
	name: &str,
	value: epi_data::project::FieldValue,
) -> (String, epi_data::project::FieldValue) {
	(name.to_string(), value)
}

fn project_with_records(dir: &std::path::Path, file: &str, form: &str, n: usize) -> PathBuf {
	use epi_data::project::{FieldType, FieldValue, Project};
	let path = dir.join(file);
	let _ = std::fs::remove_file(&path);
	let mut p = Project::create(&path, "Survey").unwrap();
	let f = p.add_form(form).unwrap();
	let page = f.pages[0].page_id;
	p.add_field(form, page, &project_field("Name", FieldType::Text)).unwrap();
	let f = p.form(form).unwrap();
	for i in 0..n {
		p.save(&f, None, &[project_value("Name", FieldValue::Text(format!("R{i}")))])
			.unwrap();
	}
	drop(p);
	path
}

#[test]
fn delete_tables_project_form_warns_backs_up_and_drops_data_only() {
	use epi_analysis::program::Asker;
	let temp = tmp();
	let dir = temp.path();
	let path = project_with_records(dir, "cases.db", "Cases", 2);

	let mut s = epi_analysis::program::Session::new(dir);
	let prompts = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
	let keep = prompts.clone();
	s.asker = Some(Asker(Box::new(move |ask| {
		keep.lock().unwrap().push(ask.prompt.clone());
		Some("Yes".into())
	})));
	run(&mut s, &format!("DELETE TABLES {{{}}}:Cases\n", path.display())).unwrap();

	let asked = prompts.lock().unwrap();
	assert_eq!(asked.len(), 1, "{asked:?}");
	assert!(
		asked[0].contains("DELETE TABLES will permanently remove Cases (2 records) from"),
		"{asked:?}"
	);
	assert!(asked[0].contains("A backup is saved first. Delete?"), "{asked:?}");
	assert!(s.output.contains("removed Cases (2 records) from"), "{}", s.output);
	assert!(s.output.contains("Backup:"), "{}", s.output);

	// The data table is gone; the form definition (metadata) stays.
	let db = epi_data::db::Db::sqlite(&path).unwrap();
	assert!(!db.has_table("Cases").unwrap());
	assert!(db.has_table("metaViews").unwrap());
	let backed = std::fs::read_dir(dir)
		.unwrap()
		.filter_map(|e| e.ok())
		.any(|e| e.file_name().to_string_lossy().contains("cases.backup-"));
	assert!(backed, "no backup file in {}", dir.display());
}

#[test]
fn delete_tables_project_form_runsilent_logs() {
	let temp = tmp();
	let dir = temp.path();
	let path = project_with_records(dir, "cases.db", "Cases", 1);

	let mut s = epi_analysis::program::Session::new(dir);
	run(&mut s, &format!("DELETE TABLES {{{}}}:Cases RUNSILENT\n", path.display())).unwrap();
	assert!(s.output.contains("DELETE TABLES removed Cases (1 records) from"), "{}", s.output);
	assert!(s.output.contains("Backup:"), "{}", s.output);
	let db = epi_data::db::Db::sqlite(&path).unwrap();
	assert!(!db.has_table("Cases").unwrap());
}

/// After DELETE TABLES drops a form's data table, READ of the form puts the
/// table back empty (as Enter does) and gives 0 records instead of an error.
#[test]
fn read_after_delete_tables_gives_an_empty_form() {
	let temp = tmp();
	let dir = temp.path();
	let path = project_with_records(dir, "cases.db", "Cases", 3);
	let mut s = epi_analysis::program::Session::new(dir);
	run(
		&mut s,
		&format!(
			"DELETE TABLES {{{0}}}:Cases RUNSILENT\nREAD {{{0}}}:Cases\n",
			path.display()
		),
	)
	.unwrap();
	assert!(s.output.contains("0 records"), "{}", s.output);
	let db = epi_data::db::Db::sqlite(&path).unwrap();
	assert!(db.has_table("Cases").unwrap());
}

#[test]
fn delete_tables_open_source_follows_cdc() {
	let temp = tmp();
	let dir = temp.path();
	let path = project_with_records(dir, "cases.db", "Cases", 2);

	let mut s = epi_analysis::program::Session::new(dir);
	run(
		&mut s,
		&format!(
			"READ {{{}}}:Cases\nDELETE TABLES {{{}}}:Cases RUNSILENT\n",
			path.display(),
			path.display()
		),
	)
	.unwrap();
	assert!(s.output.contains("removed Cases (2 records) from"), "{}", s.output);
	let db = epi_data::db::Db::sqlite(&path).unwrap();
	assert!(!db.has_table("Cases").unwrap());
}

#[test]
fn delete_records_project_marks_and_undeletes() {
	use epi_analysis::program::Asker;
	use epi_data::project::{FieldType, FieldValue, Project};
	let temp = tmp();
	let dir = temp.path();
	let path = dir.join("cases.db");
	let _ = std::fs::remove_file(&path);
	let mut p = Project::create(&path, "Outbreak").unwrap();
	let f = p.add_form("Cases").unwrap();
	let page = f.pages[0].page_id;
	p.add_field("Cases", page, &project_field("Name", FieldType::Text)).unwrap();
	p.add_field("Cases", page, &project_field("Age", FieldType::Number)).unwrap();
	let f = p.form("Cases").unwrap();
	p.save(
		&f,
		None,
		&[
			project_value("Name", FieldValue::Text("A".into())),
			project_value("Age", FieldValue::Number(10.0)),
		],
	)
	.unwrap();
	p.save(
		&f,
		None,
		&[
			project_value("Name", FieldValue::Text("B".into())),
			project_value("Age", FieldValue::Number(30.0)),
		],
	)
	.unwrap();
	drop(p);

	let mut s = epi_analysis::program::Session::new(dir);
	let prompts = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
	let keep = prompts.clone();
	s.asker = Some(Asker(Box::new(move |ask| {
		keep.lock().unwrap().push(ask.prompt.clone());
		Some("Yes".into())
	})));
	run(&mut s, &format!("READ {{{}}}:Cases\nDELETE AGE >= 20\n", path.display())).unwrap();
	assert!(s.output.contains("1 record(s) marked deleted in Cases"), "{}", s.output);
	assert!(
		prompts.lock().unwrap()[0]
			.contains("mark 1 record(s) as deleted in Cases? UNDELETE restores them"),
		"{:?}",
		prompts.lock().unwrap()
	);

	let p = Project::open(&path).unwrap();
	let f = p.form("Cases").unwrap();
	assert_eq!(p.records(&f).unwrap().iter().filter(|r| r.deleted).count(), 1);
	drop(p);

	run(&mut s, "UNDELETE *\n").unwrap();
	assert!(s.output.contains("UNDELETE: 1 record(s) back"), "{}", s.output);
	let p = Project::open(&path).unwrap();
	let f = p.form("Cases").unwrap();
	assert_eq!(p.records(&f).unwrap().iter().filter(|r| r.deleted).count(), 0);
}

#[test]
fn delete_records_project_permanent_cascades_and_backs_up() {
	use epi_data::project::{FieldType, FieldValue, Project};
	let temp = tmp();
	let dir = temp.path();
	let path = dir.join("household.db");
	let _ = std::fs::remove_file(&path);
	let mut p = Project::create(&path, "Survey").unwrap();
	let h = p.add_form("Household").unwrap();
	let m = p.add_form("Members").unwrap();
	p.add_field("Household", h.pages[0].page_id, &project_field("Village", FieldType::Text))
		.unwrap();
	p.add_field("Members", m.pages[0].page_id, &project_field("Name", FieldType::Text))
		.unwrap();
	let mut people = project_field("People", FieldType::Related);
	people.related = Some("Members".into());
	p.add_field("Household", h.pages[0].page_id, &people).unwrap();
	let h = p.form("Household").unwrap();
	let m = p.form("Members").unwrap();
	let a = p
		.save(&h, None, &[project_value("Village", FieldValue::Text("Loikaw".into()))])
		.unwrap();
	let b = p
		.save(&h, None, &[project_value("Village", FieldValue::Text("Demoso".into()))])
		.unwrap();
	for (name, parent) in [("Mya", &a), ("Hla", &a), ("Aung", &b)] {
		let id = p
			.save(&m, None, &[project_value("Name", FieldValue::Text(name.into()))])
			.unwrap();
		p.set_parent(&m, &id, parent).unwrap();
	}
	drop(p);

	let mut s = epi_analysis::program::Session::new(dir);
	run(
		&mut s,
		&format!(
			"READ {{{}}}:Household\nDELETE Village = \"Loikaw\" PERMANENT RUNSILENT\n",
			path.display()
		),
	)
	.unwrap();
	assert!(s.output.contains("removed 1 record(s)"), "{}", s.output);
	assert!(s.output.contains("(and 2 related record(s))"), "{}", s.output);
	assert!(s.output.contains("Backup:"), "{}", s.output);
	let backed = std::fs::read_dir(dir)
		.unwrap()
		.filter_map(|e| e.ok())
		.any(|e| e.file_name().to_string_lossy().contains("household.backup-"));
	assert!(backed, "no backup file in {}", dir.display());

	let p = Project::open(&path).unwrap();
	let h = p.form("Household").unwrap();
	let m = p.form("Members").unwrap();
	assert_eq!(p.records(&h).unwrap().len(), 1);
	assert_eq!(p.records(&m).unwrap().len(), 1);
}

#[test]
fn delete_records_plain_table_permanent_backs_up() {
	use epi_data::db::Val;
	let temp = tmp();
	let dir = temp.path();
	let path = dir.join("plain.db");
	let _ = std::fs::remove_file(&path);
	let db = epi_data::db::Db::sqlite(&path).unwrap();
	db.batch("CREATE TABLE T (A INTEGER, B TEXT)").unwrap();
	db.exec("INSERT INTO T VALUES (?1, ?2)", &[Val::Int(1), Val::Text("x".into())]).unwrap();
	db.exec("INSERT INTO T VALUES (?1, ?2)", &[Val::Int(2), Val::Text("y".into())]).unwrap();
	drop(db);

	let mut s = epi_analysis::program::Session::new(dir);
	run(&mut s, &format!("READ {{{}}}:T\nDELETE A = 1 PERMANENT RUNSILENT\n", path.display()))
		.unwrap();
	assert!(s.output.contains("removed 1 record(s)"), "{}", s.output);
	assert!(s.output.contains("Backup:"), "{}", s.output);
	let db = epi_data::db::Db::sqlite(&path).unwrap();
	assert_eq!(db.value("SELECT COUNT(*) FROM T", &[]).unwrap().int(), Some(1));
	let backed = std::fs::read_dir(dir)
		.unwrap()
		.filter_map(|e| e.ok())
		.any(|e| e.file_name().to_string_lossy().contains("plain.backup-"));
	assert!(backed, "no backup file in {}", dir.display());
}

#[test]
fn keep_drop_rename_change_only_the_working_columns() {
	let mut s = session();
	run(&mut s, "READ {cases.csv}\nSELECT AGE > 20\nSORT AGE\nkeep ILL A* *ET\nDROP *ET\nRENAME age TO Years").unwrap();
	assert_eq!(s.data.as_ref().unwrap().names(), ["ILL", "Years"]);
	assert!(s.selected.is_some());
	assert!(s.order.is_some());
	run(&mut s, "LIST *\nDESCRIBE *\nMEANS Years").unwrap();
	assert!(s.output.contains("Years"));
	assert!(!s.output.contains("ONSET"));

	let path = std::env::temp_dir()
		.join(format!("epi-working-columns-{}.csv", std::process::id()));
	run(&mut s, &format!("WRITE REPLACE \"Text\" {{{}}} *", path.display())).unwrap();
	let saved = epi_data::open(&path, None).unwrap();
	std::fs::remove_file(path).unwrap();
	assert_eq!(saved.names(), ["ILL", "Years"]);
	assert_eq!(saved.rows(), 2);

	run(&mut s, "READ {cases.csv}").unwrap();
	assert_eq!(
		s.data.as_ref().unwrap().names(),
		["ID", "NAME", "VILLAGE", "AGE", "ILL", "ONSET"]
	);
}

#[test]
fn column_commands_reject_unknown_names_and_conflicts_without_changes() {
	let mut s = session();
	run(&mut s, "READ {cases.csv}").unwrap();
	for (cmd, message) in [
		("KEEP AGE Missing", "no variable matches Missing"),
		("DROP AGE Unknown_*", "no variable matches Unknown_*"),
		("DROP *", "keep at least one variable"),
		("RENAME Unknown TO New", "unknown variable Unknown"),
		("RENAME AGE TO ill", "variable ill already exists"),
	] {
		assert!(run(&mut s, cmd).unwrap_err().contains(message), "{cmd}");
		assert_eq!(s.data.as_ref().unwrap().columns.len(), 6);
		assert!(s.data.as_ref().unwrap().column("AGE").is_some());
	}
	for cmd in ["KEEP", "DROP", "RENAME AGE Years", "RENAME AGE TO Years extra"] {
		assert!(epi_analysis::program::parse(cmd).is_err(), "{cmd}");
	}
}
