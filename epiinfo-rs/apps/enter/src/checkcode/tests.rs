use super::*;
use epi_data::project::{FieldDef, FieldType, Form, Page, StoredField};

fn form(fields: &[(&str, FieldType)]) -> Form {
	Form {
		paper: (780, 1016),
		landscape: false,
		label_beside: false,
		view_id: 1,
		name: "Case".into(),
		pages: vec![Page { page_id: 1, name: "One".into(), position: 0, background: None }],
		fields: fields
			.iter()
			.enumerate()
			.map(|(k, (n, t))| StoredField {
				layout_index: None,
				field_id: k as i64 + 1,
				page_id: 1,
				tab_index: k as i64,
				def: FieldDef::new(n, n, *t),
			})
			.collect(),
	}
}

const CODE: &str = r#"
Page [General Demographics]
	Before
		IF Sex = "2" THEN
			ENABLE Pregnant PregWeeks
		ELSE
			DISABLE Pregnant PregWeeks
		END-IF
		HIDE CountyFIPS
	End-Before
End-Page

Field DOB
	After
		// the age from the dates
		ASSIGN Case.AGE = YEARS(DOB, Interview)
		IF DOB< 01/01/1898 THEN
		      DIALOG "Date of Birth cannot be before 1898."  TITLETEXT="Verify Answer"
		GOTO DOB
		END
	End-After
End-Field

Field Ill
	Click
	If Ill=(+) THEN
		ASSIGN Well=(-)
	END
	End-Click
End-Field

Field Address
	After
		GEOCODE Address, Lat, Lon
		autosearch Address
	End-After
End-Field
"#;

/// Add the items not yet in `list`.
fn push_unique<T: PartialEq>(list: &mut Vec<T>, items: impl IntoIterator<Item = T>) {
	for w in items {
		if !list.contains(&w) {
			list.push(w);
		}
	}
}

#[test]
fn source_blocks_round_trip_cholera_code() {
	let found = crate::checkcode_edit::blocks(CODE);
	assert_eq!(found.len(), 4);
	assert_eq!(found[0].scope, Scope::Page("General Demographics".into()));
	assert_eq!(found[1].scope, Scope::Field("DOB".into()));
	assert_eq!(found[2].when, When::Click);
	for block in found {
		let same = crate::checkcode_edit::set_block(
			CODE,
			&block.scope,
			block.when,
			&block.text,
		);
		assert_eq!(same, CODE);
	}
	let changed = crate::checkcode_edit::set_block(
		CODE,
		&Scope::Field("DOB".into()),
		When::After,
		"\t\tBEEP\n",
	);
	assert!(changed.contains("Field DOB\n\tAfter\n\t\tBEEP\n\tEnd-After"));
	assert!(!changed.contains("the age from the dates"));
	assert!(changed.contains("GEOCODE Address, Lat, Lon"));
}

#[test]
fn source_editor_adds_a_block_in_epi_info_layout() {
	let added = crate::checkcode_edit::set_block(
		CODE,
		&Scope::Field("Age".into()),
		When::After,
		"BEEP\nDIALOG \"Done\"",
	);
	assert!(added.starts_with(CODE));
	assert!(added.ends_with(
		"\nField Age\n\tAfter\n\t\tBEEP\n\t\tDIALOG \"Done\"\n\tEnd-After\nEnd-Field\n"
	));
	let parsed = parse(&added, "Case");
	assert_eq!(parsed.blocks.len(), 5);
	assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
}

#[test]
fn source_editor_emptying_a_block_removes_it() {
	let removed = crate::checkcode_edit::set_block(
		CODE,
		&Scope::Field("dob".into()),
		When::After,
		" \n",
	);
	assert!(removed.contains("Field DOB\nEnd-Field"));
	assert!(!removed.contains("the age from the dates"));
	assert!(removed.contains("GEOCODE Address, Lat, Lon"));
	assert_eq!(crate::checkcode_edit::blocks(&removed).len(), 3);
}

#[test]
fn check_code_editor_keeps_unsaved_blocks_when_switching() {
	let dob = Scope::Field("DOB".into());
	let ill = Scope::Field("Ill".into());
	let mut editor =
		crate::checkcode_edit::Editor::new(1, CODE.into(), dob.clone(), When::After);
	assert!(!editor.changed());
	*editor.body() = "\t\tBEEP\n".into();
	editor.select(ill, When::Click);
	assert!(editor.current_code().contains("Field DOB\n\tAfter\n\t\tBEEP"));
	editor.select(dob, When::After);
	assert_eq!(editor.body(), "\t\tBEEP\n");
	assert!(editor.changed());
	editor.mark_saved();
	assert!(!editor.changed());
}

#[test]
fn check_code_problems_point_to_their_source_line() {
	let code = "Field Age\n\tAfter\n\t\tASSIGN Age =\n\tEnd-After\nEnd-Field";
	let problems = crate::checkcode_edit::problems(code, "Case");
	assert_eq!(problems.len(), 1);
	assert_eq!(problems[0].0, 3);
}

#[test]
fn malformed_if_disables_its_block_only() {
	let p = parse("Field Age\nAfter\nASSIGN A = 10\nIF Age > 1 THEN ASSIGN A = 20\nEnd-After\nEnd-Field\nField B\nAfter\nASSIGN C = 1\nEnd-After\nEnd-Field", "F");
	assert_eq!(p.problems.len(), 1);
	assert!(matches!(p.blocks[0].body.as_slice(), [Stmt::Skipped(_)]));
	assert!(matches!(p.blocks[1].body.as_slice(), [Stmt::Assign { .. }]));
	assert_eq!(one_per_line(&["ASSIGN [Week End] = 1".into()]), ["ASSIGN [Week End] = 1"]);
}

#[test]
fn recordcount_is_the_forms_record_count() {
	// CDC's Rule_RecordCount asks Enter for the form's record count
	let f = form(&[("Ill", FieldType::YesNo)]);
	let mut buf = vec![String::new(); f.fields.len()];
	let mut vars = Vec::new();
	let rec = Record {
		form: &f,
		buf: &mut buf,
		vars: &mut vars,
		record_count: 7,
		is_unique: None,
	};
	let d = rec.dataset();
	let e = epi_analysis::program::parse_expr("RECORDCOUNT + 1").unwrap();
	assert_eq!(eval(&e, &d, 0), Ok(Val::Num(8.0)));
}

/// [`run`] on a record of `f` with no saved records.
fn run_on(
	p: &Program,
	scope: &Scope,
	when: When,
	f: &epi_data::project::Form,
	buf: &mut Vec<String>,
	vars: &mut Vec<(String, String)>,
) -> Effects {
	run(p, scope, when, &mut Record { form: f, buf, vars, record_count: 0, is_unique: None })
}

#[test]
fn ecoli_fever_warning_fires() {
	let f = form(&[("FeverTemp", FieldType::Number), ("Fever", FieldType::Checkbox)]);
	let code = "Field FeverTemp\n\tAfter\n\t\tIF NOT FeverTemp = (.) AND Fever = (-) THEN\n\t\t\tDIALOG \"Warning: fever\"\n\t\tEND-IF\n\tEnd-After\nEnd-Field";
	let p = parse(code, "Case");
	assert!(p.problems.is_empty(), "{:?}", p.problems);
	for fever in ["", "false", "0"] {
		let mut buf = vec!["102".to_string(), fever.to_string()];
		let mut vars = Vec::new();
		let fx = run_on(
			&p,
			&Scope::Field("FeverTemp".into()),
			When::After,
			&f,
			&mut buf,
			&mut vars,
		);
		assert_eq!(fx.dialogs.len(), 1, "Fever = {fever:?}: {:?}", fx.problems);
	}
	let mut buf = vec!["102".to_string(), "true".to_string()];
	let fx = run_on(
		&p,
		&Scope::Field("FeverTemp".into()),
		When::After,
		&f,
		&mut buf,
		&mut Vec::new(),
	);
	assert!(fx.dialogs.is_empty());
}

#[test]
fn a_block_written_twice_runs_the_last_one() {
	let f = form(&[("Age", FieldType::Number), ("Note", FieldType::Text)]);
	let code = "Field Age\n\tAfter\n\t\tASSIGN Note = \"first\"\n\tEnd-After\nEnd-Field\n\
			Field Age\n\tAfter\n\t\tASSIGN Note = \"second\"\n\tEnd-After\nEnd-Field";
	let p = parse(code, "Case");
	assert!(p.problems.is_empty(), "{:?}", p.problems);
	let mut buf = vec!["30".to_string(), String::new()];
	let mut vars = Vec::new();
	run_on(&p, &Scope::Field("Age".into()), When::After, &f, &mut buf, &mut vars);
	assert_eq!(buf[1], "second");
}

#[test]
fn reads_and_runs_epi_info_check_code() {
	let f = form(&[
		("Sex", FieldType::Text),
		("Pregnant", FieldType::YesNo),
		("PregWeeks", FieldType::Number),
		("CountyFIPS", FieldType::Text),
		("DOB", FieldType::Date),
		("Interview", FieldType::Date),
		("AGE", FieldType::Number),
		("Ill", FieldType::YesNo),
		("Well", FieldType::YesNo),
		("Address", FieldType::Text),
	]);
	let p = parse(CODE, "Case");
	assert!(p.problems.is_empty(), "{:?}", p.problems);
	assert_eq!(p.blocks.len(), 4);
	assert_eq!(p.skipped(), ["GEOCODE"]);

	let mut buf = vec![String::new(); f.fields.len()];
	let mut vars = Vec::new();
	let page = Scope::Page("General Demographics".into());
	buf[0] = "1".into();
	let fx = run_on(&p, &page, When::Before, &f, &mut buf, &mut vars);
	assert_eq!(fx.enabled, [("Pregnant".to_string(), false), ("PregWeeks".to_string(), false)]);
	assert_eq!(fx.hidden, [("CountyFIPS".to_string(), true)]);
	buf[0] = "2".into();
	let fx = run_on(&p, &page, When::Before, &f, &mut buf, &mut vars);
	assert_eq!(fx.enabled[0], ("Pregnant".to_string(), true));

	// ASSIGN with a function, the form's own prefix; a bare old date
	buf[4] = "1990-06-15".into();
	buf[5] = "2026-12-01".into();
	let dob = Scope::Field("dob".into());
	let fx = run_on(&p, &dob, When::After, &f, &mut buf, &mut vars);
	assert_eq!(buf[6], "36");
	assert!(fx.dialogs.is_empty() && fx.goto.is_none(), "{fx:?}");
	buf[4] = "1890-01-01".into();
	let fx = run_on(&p, &dob, When::After, &f, &mut buf, &mut vars);
	assert_eq!(
		fx.dialogs,
		[("Verify Answer".to_string(), "Date of Birth cannot be before 1898.".to_string())]
	);
	assert_eq!(fx.goto.as_deref(), Some("DOB"));

	// Click with (+) (-)
	buf[7] = "Yes".into();
	buf[8] = "Yes".into();
	run_on(&p, &Scope::Field("Ill".into()), When::Click, &f, &mut buf, &mut vars);
	assert_eq!(buf[8], "No");

	// no block: nothing happens
	let fx = run_on(&p, &Scope::Record, When::Before, &f, &mut buf, &mut vars);
	assert_eq!(fx, Effects::default());
}

#[test]
fn reads_and_runs_utf8_check_code() {
	let f = form(&[
		("Village", FieldType::Text),
		("Note", FieldType::Text),
		("เมือง", FieldType::Text),
	]);
	let p = parse(
		r#"
Field Village
    After
        // စစ်ဆေး
        IF Village = "ဘ" THEN
            ASSIGN Case.Note = "မြို့" // หมายเหตุ
        END
        DIALOG "ကျေးရွာ ကို စစ်ပါ" TITLETEXT="စစ်ဆေး"
        /* Commentaire
           หมายเหตุ */
        IF [Case.Note] = "မြို့" THEN [เมือง] = "กรุงเทพ"
        END
    End-After
End-Field
"#,
		&f.name,
	);
	assert!(p.problems.is_empty(), "{:?}", p.problems);
	assert!(p.skipped().is_empty(), "{:?}", p.skipped());

	let mut buf = vec!["ဘ".into(), String::new(), String::new()];
	let mut vars = Vec::new();
	let scope = Scope::Field("Village".into());
	let fx = run(
		&p,
		&scope,
		When::After,
		&mut Record {
			form: &f,
			buf: &mut buf,
			vars: &mut vars,
			record_count: 0,
			is_unique: None,
		},
	);
	assert!(fx.problems.is_empty(), "{:?}", fx.problems);
	assert_eq!(buf, ["ဘ", "မြို့", "กรุงเทพ"]);
	assert_eq!(fx.dialogs, [("စစ်ဆေး".to_string(), "ကျေးရွာ ကို စစ်ပါ".to_string())]);

	buf = vec!["က".into(), String::new(), String::new()];
	let fx = run(
		&p,
		&scope,
		When::After,
		&mut Record {
			form: &f,
			buf: &mut buf,
			vars: &mut vars,
			record_count: 0,
			is_unique: None,
		},
	);
	assert!(fx.problems.is_empty(), "{:?}", fx.problems);
	assert_eq!(buf, ["က", "", ""]);
}

#[test]
fn parse_does_not_panic_on_mixed_utf8_lines() {
	for text in ["aé", "aဘ", "aไทย", "a🧪", "ae\u{301}", "a\u{2003}é"] {
		let lines = [
			format!("IF [Case.{text}] = 1 THEN"),
			format!("IF Village = \"{text}\" THEN ASSIGN Case.Note = \"{text}\""),
			format!("ASSIGN Case.Note = \"{text}\" // {text}"),
			format!("[{text}] = /* {text} */ \"{text}\""),
			format!("DIALOG \"{text}\" TITLETEXT=\u{2003}\"{text}\""),
			format!("IF \"{text}"),
			format!("{text} UNKNOWN"),
		];
		for line in lines {
			let code = format!("Field [{text}]\nAfter\n{line}\nEnd-After\nEnd-Field");
			parse(&code, "Case");
		}
	}
}

/// Every form in CDC's sample projects (EPI_SAMPLES): its check code
/// reads, and each statement either runs here or is listed as not run.
#[test]
fn cdc_samples_check_code() {
	let Some(dir) = std::env::var_os("EPI_SAMPLES").map(std::path::PathBuf::from) else {
		return;
	};
	let out = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
		.join("../../target/tmp-enter-tests/cc");
	std::fs::create_dir_all(&out).unwrap();
	let (mut forms, mut blocks, mut problems) = (0, 0, Vec::new());
	let mut skipped: Vec<String> = Vec::new();
	let mut mdbs: Vec<_> = std::fs::read_dir(&dir)
		.unwrap()
		.flatten()
		.flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten())
		.map(|e| e.path())
		.filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mdb")))
		.collect();
	mdbs.sort();
	for m in mdbs {
		let db = out.join(format!("{}.db", m.file_stem().unwrap().to_string_lossy()));
		let _ = std::fs::remove_file(&db);
		let Ok(pr) = epi_data::project::Project::import_mdb(&m, &db) else {
			continue;
		};
		for name in pr.form_names().unwrap() {
			let f = pr.form(&name).unwrap();
			let code = pr.foreign_check_code(&f).unwrap();
			if code.trim().is_empty() {
				continue;
			}
			forms += 1;
			let prog = parse(&code, &f.name);
			blocks += prog.blocks.len();
			problems.extend(prog.problems.iter().map(|x| format!("{name}: {x}")));
			push_unique(&mut skipped, prog.skipped());
		}
	}
	eprintln!(
		"{forms} forms, {blocks} blocks; not run: {skipped:?}; unreadable: {}",
		problems.len()
	);
	for x in &problems {
		eprintln!("  {x}");
	}
	assert!(forms >= 20, "{forms}");
}

/// Field A's After code, run with A answered: the answers to A, B, C and Note.
fn run_a(code: &str, a: &str) -> Vec<String> {
	let f = form(&[
		("A", FieldType::Number),
		("B", FieldType::Number),
		("C", FieldType::Number),
		("Note", FieldType::Text),
	]);
	let p = parse(code, "Case");
	assert!(
		p.problems.is_empty() && p.skipped().is_empty(),
		"{code}: {:?} {:?}",
		p.problems,
		p.skipped()
	);
	let mut buf = vec![a.to_string(), String::new(), String::new(), String::new()];
	let mut vars = Vec::new();
	run(
		&p,
		&Scope::Field("A".into()),
		When::After,
		&mut Record {
			form: &f,
			buf: &mut buf,
			vars: &mut vars,
			record_count: 0,
			is_unique: None,
		},
	);
	buf
}

/// IF, THEN, ELSE and END need no line breaks between them.
#[test]
fn if_parts_on_any_line() {
	let wrap = |body: &str| format!("Field A\nAfter\n{body}\nEnd-After\nEnd-Field");
	// all on one line
	assert_eq!(run_a(&wrap("IF A = 1 THEN ASSIGN B = 2 END"), "1")[1], "2");
	assert_eq!(
		run_a(&wrap("IF A = 1 THEN ASSIGN B = 2 ELSE ASSIGN B = 3 END-IF"), "5")[1],
		"3"
	);
	// ELSE with its statement
	let code = wrap("IF A = 1 THEN\nASSIGN B = 2\nELSE ASSIGN B = 3\nASSIGN C = 4\nEND");
	let b = run_a(&code, "9");
	assert_eq!((b[1].as_str(), b[2].as_str()), ("3", "4"));
	// THEN on its own line
	assert_eq!(run_a(&wrap("IF A = 1\nTHEN\nASSIGN B = 2\nEND"), "1")[1], "2");
	// the words inside quotes stay text
	assert_eq!(
		run_a(&wrap("IF A = 1 THEN ASSIGN Note = \"IF THEN ELSE END\" END"), "1")[3],
		"IF THEN ELSE END"
	);
	// nested, one line each
	assert_eq!(
		run_a(
			&wrap("IF A > 0 THEN IF A > 5 THEN ASSIGN B = 2 ELSE ASSIGN B = 1 END END"),
			"3"
		)[1],
		"1"
	);
}

#[test]
fn a_long_else_if_list_reaches_its_end() {
	let list = |n: usize| {
		let ifs: String = (0..n)
			.map(|i| format!("IF A = {i} THEN\nASSIGN B = {i}\nELSE\n"))
			.collect();
		format!(
			"Field A\nAfter\n{ifs}ASSIGN B = 999\n{}End-After\nEnd-Field",
			"END\n".repeat(n)
		)
	};
	// it used to stop after 32 without a word
	assert_eq!(run_a(&list(100), "99")[1], "99");
	assert_eq!(run_a(&list(100), "500")[1], "999");
}

#[test]
fn a_sub_that_calls_itself_stops_with_a_message() {
	let code =
		"Sub Again\nCALL Again\nEnd-Sub\nField A\nAfter\nCALL Again\nEnd-After\nEnd-Field";
	let f = form(&[("A", FieldType::Number)]);
	let (mut buf, mut vars) = (vec!["1".to_string()], Vec::new());
	let mut record = Record {
		form: &f,
		buf: &mut buf,
		vars: &mut vars,
		record_count: 0,
		is_unique: None,
	};
	let fx = run(&parse(code, "Case"), &Scope::Field("A".into()), When::After, &mut record);
	assert_eq!(fx.problems.len(), 1, "{:?}", fx.problems);
	assert!(fx.problems[0].contains("calls itself"), "{:?}", fx.problems);
}

#[test]
fn permanent_written_by_enter_is_read_by_an_analysis_session() {
	let lock = std::sync::Mutex::new(());
	let _guard = lock.lock().unwrap();
	let home = std::env::temp_dir().join(format!("epi-enter-perm-home-{}", std::process::id()));
	let data = std::env::temp_dir().join(format!("epi-enter-perm-data-{}", std::process::id()));
	let _ = std::fs::remove_dir_all(&home);
	let _ = std::fs::remove_dir_all(&data);
	std::fs::create_dir_all(&data).unwrap();
	std::fs::write(data.join("a.csv"), "ID\n1\n2\n").unwrap();
	let old = std::env::var("EPIINFO_HOME").ok();
	std::env::set_var("EPIINFO_HOME", &home);

	let f = form(&[]);
	let p = parse(
		"Record\nBefore\nDEFINE Saved PERMANENT NUMERIC = 99\nEnd-Before\nEnd-Record",
		"Case",
	);
	assert!(p.problems.is_empty(), "{:?}", p.problems);
	let mut buf = Vec::new();
	let mut vars = Vec::new();
	let fx = run(
		&p,
		&Scope::Record,
		When::Before,
		&mut Record {
			form: &f,
			buf: &mut buf,
			vars: &mut vars,
			record_count: 0,
			is_unique: None,
		},
	);
	assert!(fx.problems.is_empty(), "{:?}", fx.problems);
	assert_eq!(vars.iter().find(|(n, _)| n == "Saved").map(|(_, v)| v.as_str()), Some("99"));

	let mut s = epi_analysis::program::Session::new(&data);
	s.run(&epi_analysis::program::parse("READ {a.csv}\n").unwrap()).unwrap();
	let saved = s.data.as_ref().unwrap().column("Saved").unwrap();
	assert_eq!(saved.data.display(0).as_deref(), Some("99"));
	assert_eq!(saved.data.display(1).as_deref(), Some("99"));

	match old {
		Some(v) => std::env::set_var("EPIINFO_HOME", v),
		None => std::env::remove_var("EPIINFO_HOME"),
	}
}

#[test]
fn small_syntax_points() {
	assert_eq!(
		tidy_expr("DOB < 01/01/1898 AND X = \"1/2/2000\""),
		"DOB < \"01/01/1898\" AND X = \"1/2/2000\""
	);
	assert_eq!(tidy_expr("[Date of Onset] > 3"), "Date_of_Onset > 3");
	assert_eq!(
		names("Pregnant, PregWeeks  [Other One]"),
		["Pregnant", "PregWeeks", "Other One"]
	);
	assert_eq!(
		dialog("\"Check it\"  TITLETEXT=\"Verify\""),
		Some(("Check it".into(), "Verify".into()))
	);
	assert_eq!(dialog("\"Age?\" Age"), None);
	assert_eq!(strip_comment("ASSIGN A = \"http://x\" // note"), "ASSIGN A = \"http://x\" ");
	assert_eq!(
		strip_comment("EXECUTE http://www.cdc.gov/flu/ // CDC"),
		"EXECUTE http://www.cdc.gov/flu/ "
	);
	let p = parse("Field A\nAfter\nIF A = 1 THEN ASSIGN B = 2\nEND\nEnd-After\nEnd-Field", "F");
	assert!(p.problems.is_empty(), "{:?}", p.problems);
	assert!(matches!(&p.blocks[0].body[0], Stmt::If { then, .. } if then.len() == 1));
}
