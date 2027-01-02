use super::*;
use std::path::PathBuf;

fn demo(name: &str) -> Entry {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let p = dir.join(name);
	let _ = std::fs::remove_file(&p);
	create_demo(&p).unwrap();
	Entry::open(Project::open(&p).unwrap(), "Outbreak").unwrap()
}

#[test]
fn autosearch_keeps_the_new_record_unsaved() {
	let mut e = demo("autosearch.db");
	e.go(Position::New).unwrap();
	set(&mut e, "Name", "A*Test");
	set(&mut e, "CaseID", "CHECK");
	assert!(e.save().unwrap());
	let gid = e.current_id().unwrap();
	e.go(Position::New).unwrap();
	set(&mut e, "Name", "a*test");
	let keys = vec!["Name".into(), "DISPLAYLIST".into(), "CaseID".into()];
	let hits = crate::find::duplicates(&e, &keys).unwrap();
	assert_eq!(hits.len(), 1);
	assert_eq!(hits[0].global_id, gid);
	assert_eq!(hits[0].cells, ["CaseID: CHECK"]);
	assert!(e.current_id().is_none());
	assert_eq!(get(&e, "Name"), "a*test");
	set(&mut e, "Name", "*");
	assert!(crate::find::duplicates(&e, &keys).unwrap().is_empty());
}

#[test]
fn dialog_question_waits_for_the_answer_then_runs_the_rest() {
	use crate::checkcode::{AskKind, Scope, When};
	let mut e = demo("cc-ask.db");
	e.cc = crate::checkcode::parse(
			"Record\nAfter\nIF 1 = 1 THEN\nDIALOG \"Age in years?\" Age NUMERIC TITLETEXT=\"Check\"\nASSIGN Name = \"asked\"\nEND-IF\nASSIGN CaseID = \"after\"\nEnd-After\nEnd-Record",
			"Outbreak",
		);
	assert!(e.cc.skipped().is_empty(), "{:?}", e.cc.skipped());
	e.go(Position::New).unwrap();
	e.cc_run(&Scope::Record, When::After);
	let ask = e.cc_out.pending.as_ref().expect("the question waits").ask.clone();
	assert_eq!(
		(ask.var.as_str(), ask.prompt.as_str(), ask.title.as_str(), ask.kind),
		("Age", "Age in years?", "Check", AskKind::Number)
	);
	// nothing after the question has run yet
	assert_eq!(get(&e, "Name"), "");
	e.cc_answer(Some("42".into()));
	assert_eq!(get(&e, "Age"), "42");
	assert_eq!(get(&e, "Name"), "asked");
	assert_eq!(get(&e, "CaseID"), "after");
	assert!(e.cc_out.pending.is_none());

	// Cancel leaves the field as it was and still runs the rest
	set(&mut e, "Age", "7");
	set(&mut e, "CaseID", "");
	e.cc_run(&Scope::Record, When::After);
	e.cc_answer(None);
	assert_eq!(get(&e, "Age"), "7");
	assert_eq!(get(&e, "CaseID"), "after");
}

#[test]
fn dialog_question_kinds_and_quit() {
	use crate::checkcode::{AskKind, Stmt};
	let p = crate::checkcode::parse(
			"Record\nAfter\nDIALOG \"Name?\" Name TEXTINPUT\nDIALOG \"Sick?\" Ill YN\nDIALOG \"Pick\" Name \"North\",\"South\"\nDIALOG \"When?\" D DATEFORMAT\nDIALOG \"How many?\" N\nQUIT\nEnd-After\nEnd-Record",
			"Outbreak",
		);
	let kinds: Vec<AskKind> = p.blocks[0]
		.body
		.iter()
		.filter_map(|s| if let Stmt::Ask(a) = s { Some(a.kind.clone()) } else { None })
		.collect();
	assert_eq!(
		kinds,
		[
			AskKind::Text,
			AskKind::YesNo,
			AskKind::Choice(vec!["North".into(), "South".into()]),
			AskKind::Date,
			AskKind::Number
		]
	);
	assert!(matches!(p.blocks[0].body.last(), Some(Stmt::Quit)));

	let mut e = demo("cc-quit.db");
	e.cc = crate::checkcode::parse(
		"Record\nAfter\nQUIT\nASSIGN Name = \"not reached\"\nEnd-After\nEnd-Record",
		"Outbreak",
	);
	e.go(Position::New).unwrap();
	e.cc_run(&crate::checkcode::Scope::Record, crate::checkcode::When::After);
	assert!(e.cc_out.quit);
	assert_eq!(get(&e, "Name"), "");
}

#[test]
fn isunique_checks_the_other_saved_records() {
	use crate::checkcode::{Scope, When};
	let mut e = demo("cc-isunique.db");
	e.cc = crate::checkcode::parse(
			"Record\nAfter\nIF ISUNIQUE(CaseID) = (-) THEN\nASSIGN Age = 1\nELSE\nASSIGN Age = 2\nEND-IF\nEnd-After\nEnd-Record",
			"Outbreak",
		);
	e.go(Position::New).unwrap();
	set(&mut e, "Name", "First");
	set(&mut e, "CaseID", "C1");
	assert!(e.save().unwrap());
	// the saved record does not count against itself
	e.cc_run(&Scope::Record, When::After);
	assert_eq!(get(&e, "Age"), "2");
	// a new record with the same ID (any case) is not unique
	e.go(Position::New).unwrap();
	set(&mut e, "CaseID", "c1");
	e.cc_run(&Scope::Record, When::After);
	assert_eq!(get(&e, "Age"), "1");
	set(&mut e, "CaseID", "C2");
	e.cc_run(&Scope::Record, When::After);
	assert_eq!(get(&e, "Age"), "2");
}

#[test]
fn historical_nutrition_score_in_check_code() {
	use crate::checkcode::{Scope, When};
	let mut e = demo("cc-nchs.db");
	e.cc = crate::checkcode::parse(
			"Record\nAfter\nASSIGN Age = PFROMZ(ZSCORE(\"WHO 1978\", \"WtHt\", 7.5, 65, 1))\nEnd-After\nEnd-Record",
			"Outbreak",
		);
	e.cc_run(&Scope::Record, When::After);
	assert_eq!(get(&e, "Age").parse::<f64>().unwrap(), 50.);
}

#[test]
fn define_standard_resets_and_global_survives_a_new_record() {
	use crate::checkcode::{Scope, When};
	let mut e = demo("define-scope.db");
	e.cc = crate::checkcode::parse(
			"Record\nBefore\nDEFINE G GLOBAL NUMERIC\nASSIGN G = 5\nDEFINE S STANDARD NUMERIC\nASSIGN S = 10\nEnd-Before\nEnd-Record",
			"Outbreak",
		);
	for d in &e.cc.defines {
		if !e.cc_vars.iter().any(|(n, _)| n.eq_ignore_ascii_case(&d.name)) {
			e.cc_vars.push((d.name.clone(), String::new()));
		}
	}
	let var = |e: &Entry, name: &str| {
		e.cc_vars
			.iter()
			.find(|(n, _)| n.eq_ignore_ascii_case(name))
			.map(|(_, v)| v.clone())
			.unwrap_or_default()
	};

	assert!(e.go(Position::New).unwrap());
	e.cc_run(&Scope::Record, When::Before);
	assert_eq!(var(&e, "G"), "5");
	assert_eq!(var(&e, "S"), "10");

	// Opening the next record resets the STANDARD define; GLOBAL keeps its value.
	assert!(e.go(Position::New).unwrap());
	assert_eq!(var(&e, "G"), "5");
	assert_eq!(var(&e, "S"), "");
	e.cc_run(&Scope::Record, When::Before);
	assert_eq!(var(&e, "S"), "10");
}

/// An invalid value is not saved: the stored record and the recovery
/// copy stay as they were; the corrected value then saves.
fn invalid_save_keeps_recovery(child: &mut Entry, dest: &std::path::Path) {
	let record = child.current_id().unwrap();
	let prior = child.project.load(&child.form, &record).unwrap();
	set(child, "WeightPounds", "invalid");
	let pending = crate::recovery::Pending {
		project: dest.display().to_string(),
		form: "PatientVisits".into(),
		record: Some(record.clone()),
		values: child
			.form
			.fields
			.iter()
			.zip(&child.buf)
			.map(|(f, v)| (f.def.name.clone(), v.clone()))
			.collect(),
	};
	let recovery = dest.with_extension("json");
	crate::recovery::keep_in(&recovery, &pending).unwrap();
	assert!(!child.save().unwrap());
	assert_eq!(get(child, "WeightPounds"), "invalid");
	assert_eq!(child.project.load(&child.form, &record).unwrap(), prior);
	assert_eq!(crate::recovery::read_in(&recovery), Some(pending));
	std::fs::remove_file(recovery).unwrap();
	set(child, "WeightPounds", "47.9");
	assert!(child.save().unwrap());
}

#[test]
fn nutrition_visits_recalculate_on_a_copy() {
	use crate::checkcode::{Scope, When};
	let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
	let source = root.join("../../../cdc-epi-info-7/Epi.Core/Projects/Nutrition/Nutrition.mdb");
	let dir = root.join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let dest = dir.join(format!("nutrition-{}.db", epi_data::project::new_guid()));
	let project = Project::import_mdb(&source, &dest).unwrap();
	let mut parents = Entry::open(project, "Nutrition").unwrap();
	assert_eq!(parents.records.len(), 3);
	let mut count = 0;
	let mut example = false;
	for i in 0..parents.records.len() {
		parents.go(Position::Record(i)).unwrap();
		let parent = &parents.records[i];
		let mut child = Entry::open_with(
			Project::open(&dest).unwrap(),
			"PatientVisits",
			Some(parent.global_id.clone()),
		)
		.unwrap();
		child.inherit_parent(parents.parent_values());
		assert!(child.cc.problems.is_empty(), "{:?}", child.cc.problems);
		for i in 0..child.records.len() {
			assert!(child.go(Position::Record(i)).unwrap(), "{:?}", child.errors);
			let original = get(&child, "BMIZ");
			let age = get(&child, "AgeMonths");
			if age == "73" {
				assert_eq!(original.parse::<f64>().unwrap(), 0.33);
				assert_eq!(get(&child, "BMIP").parse::<f64>().unwrap(), 62.93);
			}
			child.cc_run(&Scope::Sub("LoadVariables".into()), When::Before);
			child.cc_run(&Scope::Field("AgeMonths".into()), When::After);
			assert!(child.cc_out.problems.is_empty(), "{:?}", child.cc_out.problems);
			let new = get(&child, "BMIZ");
			if original.is_empty() {
				assert!(new.is_empty());
			} else {
				assert!(
					(new.parse::<f64>().unwrap()
						- original.parse::<f64>().unwrap())
					.abs() < 0.011,
					"age {age}: {new} vs {original}"
				);
			}
			if age == "73" {
				assert!((get(&child, "BMI").parse::<f64>().unwrap() - 15.8448812)
					.abs() < 1e-6);
				assert_eq!(new.parse::<f64>().unwrap(), 0.34);
				assert_eq!(get(&child, "BMIP").parse::<f64>().unwrap(), 63.31);
				invalid_save_keeps_recovery(&mut child, &dest);
				example = true;
			}
			count += 1;
		}
	}
	assert!(example);
	assert_eq!(count, 11);
	drop(parents);
	std::fs::remove_file(dest).unwrap();
}

#[test]
fn clinic_entry_and_analysis() {
	use epi_analysis::program::{parse, Session};
	let id = epi_data::project::new_guid().replace('-', "");
	let database = format!("epitest_clinic_{id}");
	let mut admin = None;
	let sample = std::env::var_os("CLINIC_OUT").map(std::path::PathBuf::from);
	let path = if let Ok(server) = std::env::var("EPI_PG") {
		let connection = epi_data::db::Db::postgres(&format!("{server}postgres")).unwrap();
		connection.batch(&format!("CREATE DATABASE {database}")).unwrap();
		admin = Some(connection);
		std::path::PathBuf::from(format!("{server}{database}"))
	} else {
		sample.clone()
			.unwrap_or_else(|| std::env::temp_dir().join(format!("clinic-{id}.db")))
	};
	let project = Project::create_with(&path, "Clinic", crate::clinic::install).unwrap();
	let mut p = Entry::open(project, "Patients").unwrap();
	assert!(epi_data::Date::parse(&get(&p, "RegistrationDate")).is_some());
	set(&mut p, "PatientID", "p01");
	set(&mut p, "AgeValue", "18");
	set(&mut p, "AgeUnit", "Months");
	p.calculate();
	assert_eq!((get(&p, "AgeYears"), get(&p, "AgeMonths")), ("1".into(), "18".into()));
	set(&mut p, "DateOfBirth", "2020-03-02");
	set(&mut p, "RegistrationDate", "2025-03-01");
	set(&mut p, "HeadVillage", "Other / new village");
	p.calculate();
	assert!(p.visible()[p.form.fields.iter().position(|f| f.def.name == "NewVillage").unwrap()]);
	assert_eq!(get(&p, "VillageID"), "Other");
	set(&mut p, "HeadVillage", "North");
	set(&mut p, "SubVillage", "Hill");
	set(&mut p, "Village", "Pine");
	let gid = p.save_for_link().unwrap().unwrap();
	assert_eq!(get(&p, "VillageID"), "V001");
	assert_eq!((get(&p, "AgeYears"), get(&p, "AgeMonths")), ("4".into(), "59".into()));
	p.go(Position::New).unwrap();
	set(&mut p, "PatientID", "P01");
	assert!(p.save().unwrap_err().to_string().contains("already exists"));
	assert_eq!(p.records.len(), 1);
	let mut v = Entry::open_with(p.project, "Visits", Some(gid)).unwrap();
	assert!(epi_data::Date::parse(&get(&v, "VisitDate")).is_some());
	set(&mut v, "VisitDate", "2025-08-01");
	set(&mut v, "FollowUpDate", "2025-07-31");
	set(&mut v, "DiagnosisCode", "J00");
	set(&mut v, "ClinicalDiagnosis", "Runny nose");
	assert!(!v.save().unwrap());
	set(&mut v, "FollowUpDate", "2025-08-01");
	assert!(v.save().unwrap());
	assert_eq!(get(&v, "DiagnosisName"), "Common cold");
	drop(v);
	let mut session = Session::new(path.parent().unwrap());
	for (form, field, value) in
		[("Patients", "VillageID", "V001"), ("Visits", "DiagnosisCode", "J00")]
	{
		session.run(&parse(&format!("READ {{{}}}:{form}\nFREQ {field}", path.display()))
			.unwrap())
			.unwrap();
		assert!(session.output.lines().any(|l| {
			let mut cells = l.split_whitespace();
			cells.next() == Some(value) && cells.next() == Some("1")
		}));
	}
	if let Some(connection) = admin {
		connection.batch(&format!("DROP DATABASE {database}")).unwrap();
	} else if sample.is_none() {
		std::fs::remove_file(path).unwrap();
	}
}

fn set(e: &mut Entry, field: &str, text: &str) {
	let i = e.form.fields.iter().position(|f| f.def.name == field).unwrap();
	e.buf[i] = text.into();
}

fn get(e: &Entry, field: &str) -> String {
	e.buf[e.form.fields.iter().position(|f| f.def.name == field).unwrap()].clone()
}

/// Epi Info's cascading Codes (H1N1's state and county): a state fills
/// its code, narrows the county list, and never picks a county itself.
#[test]
fn codes_fill_only_one_answer_and_narrow_lists() {
	use epi_data::project::{Page, StoredField};
	let mut state = FieldDef::new("State", "State", FieldType::Codes);
	state.code_table = vec![
		vec!["State".into(), "StateFIPS".into(), "County".into()],
		vec!["AL".into(), "01".into(), "Autauga".into()],
		vec!["AL".into(), "01".into(), "Baldwin".into()],
		vec!["AK".into(), "02".into(), "Aleutians".into()],
	];
	let mut county = FieldDef::new("County", "County", FieldType::Codes);
	county.code_table = vec![
		vec!["County".into(), "CountyFIPS".into()],
		vec!["Autauga".into(), "001".into()],
		vec!["Baldwin".into(), "003".into()],
		vec!["Aleutians".into(), "013".into()],
	];
	let defs = [
		state,
		FieldDef::new("StateFIPS", "", FieldType::Text),
		county,
		FieldDef::new("CountyFIPS", "", FieldType::Text),
	];
	let form = Form {
		paper: (780, 1016),
		landscape: false,
		label_beside: false,
		view_id: 1,
		name: "F".into(),
		pages: vec![Page { page_id: 1, name: "P".into(), position: 0, background: None }],
		fields: defs
			.into_iter()
			.enumerate()
			.map(|(k, d)| StoredField {
				layout_index: None,
				field_id: k as i64,
				page_id: 1,
				tab_index: k as i64,
				def: d,
			})
			.collect(),
	};
	let mut buf = vec![String::new(); 4];
	// each step: what was there before, then the change
	let step = |buf: &mut Vec<String>, k: usize, v: &str| {
		let before = buf.clone();
		buf[k] = v.into();
		fill_codes(&form, buf, &before)
	};
	assert_eq!(narrowed(&form, &buf, 2), None);
	assert!(step(&mut buf, 0, "AL"));
	assert_eq!(buf, ["AL", "01", "", ""]);
	assert_eq!(
		narrowed(&form, &buf, 2),
		Some(vec!["Autauga".to_string(), "Baldwin".to_string()])
	);
	step(&mut buf, 2, "Baldwin");
	assert_eq!(buf, ["AL", "01", "Baldwin", "003"]);
	// the county is chosen by hand, not filled
	assert_eq!(filled_by(&form), [None, Some(0), None, Some(2)]);
	// another state: Baldwin is not in it, so the county and its code go
	step(&mut buf, 0, "AK");
	assert_eq!(buf, ["AK", "02", "", ""]);
	// a county in the new state: its own code is filled
	step(&mut buf, 2, "Aleutians");
	assert_eq!(buf[3], "013");
	step(&mut buf, 0, "");
	assert_eq!(buf, ["", "", "", ""]);
	// a record as stored, inconsistent or not, is left alone when opened
	let mut old = vec!["AK".to_string(), "99".into(), "Autauga".into(), "777".into()];
	let same = old.clone();
	assert!(!fill_codes(&form, &mut old, &same));
	assert_eq!(old, same);
}

/// A form made in Epi Info 7 runs its own check code in Enter: Page
/// Before disables, Click assigns, Record After runs on save.
#[test]
fn epi_info_check_code_runs_in_enter() {
	use crate::checkcode::{Scope, When};
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let p = dir.join("cc-enter.db");
	let _ = std::fs::remove_file(&p);
	create_demo(&p).unwrap();
	let code = "Page [Page 1]\n\tBefore\n\t\tIF Age < 15 THEN\n\t\t\tDISABLE Village\n\t\tELSE\n\t\t\tENABLE Village\n\t\tEND\n\t\tHIDE Name\n\tEnd-Before\nEnd-Page\nField Sex\n\tClick\n\t\tIF Sex = \"2\" THEN\n\t\t\tASSIGN Name = \"(female)\"\n\t\t\tASSIGN Age = 7 % 3\n\t\tEND\n\tEnd-Click\nEnd-Field\nRecord\n\tAfter\n\t\tIF Age > 100 THEN\n\t\t\tDIALOG \"Over 100: check\"\n\t\tEND\n\tEnd-After\nEnd-Record";
	let db = epi_data::db::Db::open(&p.display().to_string()).unwrap();
	db.exec(
		"UPDATE metaViews SET CheckCode = ?1 WHERE Name = 'Outbreak'",
		&[epi_data::db::Val::Text(code.into())],
	)
	.unwrap();
	drop(db);
	let mut e = Entry::open(Project::open(&p).unwrap(), "Outbreak").unwrap();
	assert_eq!(e.cc.blocks.len(), 3);
	let idx = |e: &Entry, n: &str| e.form.fields.iter().position(|f| f.def.name == n).unwrap();
	let page = Scope::Page(e.form.pages[0].name.clone());
	set(&mut e, "Age", "9");
	e.cc_run(&page, When::Before);
	assert!(e.cc_disabled[idx(&e, "Village")]);
	assert!(e.cc_hidden[idx(&e, "Name")] && !e.visible()[idx(&e, "Name")]);
	// HIDE keeps the value (unlike a show-only-if rule)
	assert!(e.shown()[idx(&e, "Name")]);
	set(&mut e, "Age", "30");
	e.cc_run(&page, When::Before);
	assert!(!e.cc_disabled[idx(&e, "Village")]);
	set(&mut e, "Sex", "2- Female");
	e.cc_run(&Scope::Field("Sex".into()), When::Click);
	assert_eq!(get(&e, "Name"), "(female)");
	assert_eq!(get(&e, "Age"), "1");
	// Record After on save
	set(&mut e, "CaseID", "A1");
	set(&mut e, "Age", "101");
	assert!(e.save().unwrap(), "{:?}", e.errors);
	assert_eq!(e.cc_out.dialogs, [(String::new(), "Over 100: check".to_string())]);
}

/// Epi Info 7 Command Buttons: kept in the project, and a click runs the
/// field's Click block — here the HansensDisease pattern (cycle a value,
/// colour its group) and a page button (GOTO 2).
#[test]
fn command_buttons_run_their_click_code_and_colour_groups() {
	use crate::checkcode::{Scope, When};
	use epi_data::project::FieldDef;
	let path = std::env::temp_dir().join(format!("sieben-buttons-{}.db", std::process::id()));
	let _ = std::fs::remove_file(&path);
	let mut project = Project::create(&path, "Study").unwrap();
	let form = project.add_form("Hands").unwrap();
	let page = form.pages[0].page_id;
	project.add_page("Hands", "Feet").unwrap();
	for def in [
		FieldDef::new("Diag", "Diag", FieldType::Text),
		FieldDef::new("Ring", "", FieldType::Group),
		FieldDef::new("Dot", "", FieldType::CommandButton),
		FieldDef::new("NextPage", "Next Page -->", FieldType::CommandButton),
	] {
		project.add_field("Hands", page, &def).unwrap();
	}
	drop(project);
	let mut e = Entry::open(Project::open(&path).unwrap(), "Hands").unwrap();
	let dot = e.form.field("Dot").unwrap();
	assert_eq!(dot.def.kind, FieldType::CommandButton, "kept on reopening");
	assert!(!dot.def.kind.has_data());
	e.cc = crate::checkcode::parse(
			"Field Dot\n\tClick\n\t\tIF Diag = \"+\" THEN\n\t\t\tASSIGN Diag = \"--\"\n\t\tELSE\n\t\t\tASSIGN Diag = \"+\"\n\t\t\tASSIGN Ring = \"ff228b22\"\n\t\tEND-IF\n\tEnd-Click\nEnd-Field\nField NextPage\n\tClick\n\t\tGOTO 2\n\tEnd-Click\nEnd-Field",
			"Hands",
		);
	e.go(Position::New).unwrap();
	e.cc_run(&Scope::Field("Dot".into()), When::Click);
	assert_eq!(get(&e, "Diag"), "+");
	assert_eq!(
		crate::canvas::argb(&get(&e, "Ring")),
		Some(0xff22_8b22),
		"the group turns green"
	);
	e.cc_run(&Scope::Field("Dot".into()), When::Click);
	assert_eq!(get(&e, "Diag"), "--");
	e.cc_run(&Scope::Field("NextPage".into()), When::Click);
	assert_eq!(e.cc_out.goto.as_deref(), Some("2"));
	drop(e);
	std::fs::remove_file(path).unwrap();
}

#[test]
fn set_required_changes_validation_for_each_record() {
	let mut e = demo("cc-required.db");
	e.cc = crate::checkcode::parse(
			"Record\n\tBefore\n\t\tSET-NOT-REQUIRED CaseID\n\t\tSET-REQUIRED Name\n\tEnd-Before\nEnd-Record",
			"Outbreak",
		);
	assert!(e.cc.skipped().is_empty(), "{:?}", e.cc.skipped());
	e.go(Position::New).unwrap();
	e.cc_run(&crate::checkcode::Scope::Record, crate::checkcode::When::Before);
	set(&mut e, "Age", "30");
	let name = e.form.fields.iter().position(|f| f.def.name == "Name").unwrap();
	let case_id = e.form.fields.iter().position(|f| f.def.name == "CaseID").unwrap();
	assert!(!e.save().unwrap());
	assert!(
		e.errors.iter().any(|(i, message)| *i == name && message == "Name is required"),
		"{:?}",
		e.errors
	);
	assert!(!e.cc_required[case_id] && e.cc_required[name]);
	set(&mut e, "Name", "Alice");
	assert!(e.save().unwrap(), "{:?}", e.errors);
	assert!(!e.cc_required[case_id] && e.cc_required[name]);
	assert_eq!(get(&e, "Name"), "Alice");
}

/// Record After on a save that fails: its change is undone, so the
/// retry adds one, not two.
#[test]
fn record_after_counts_once_across_a_failed_save() {
	let mut e = demo("after-retry.db");
	e.cc = crate::checkcode::parse("Record\n\tAfter\n\t\tASSIGN Age = Age + 1\n\t\tDIALOG \"saved\"\n\t\tHIDE Name\n\tEnd-After\nEnd-Record", "Outbreak");
	e.go(Position::New).unwrap();
	set(&mut e, "Age", "10");
	// CaseID is required: this save fails
	assert!(!e.save().unwrap());
	assert_eq!(get(&e, "Age"), "10", "the failed save left Age as typed");
	assert!(e.cc_out.dialogs.is_empty());
	assert!(!e.cc_hidden.iter().any(|x| *x));
	set(&mut e, "CaseID", "A1");
	assert!(e.save().unwrap());
	assert_eq!(e.cc_out.dialogs.len(), 1);
	assert_eq!(get(&e, "Age"), "11", "one increment, not two");
}

/// Check code's record blocks run once per record shown: saving keeps
/// the record's number; New after New, and any move, give a new one;
/// a failed move keeps it.
#[test]
fn each_record_shown_has_its_own_number() {
	let mut e = demo("shown.db");
	e.go(Position::New).unwrap();
	let first = e.shown;
	set(&mut e, "CaseID", "A1");
	assert!(e.save().unwrap());
	assert_eq!(e.shown, first, "saving in place is the same record");
	e.go(Position::New).unwrap();
	let second = e.shown;
	assert_ne!(second, first);
	e.go(Position::New).unwrap();
	assert_ne!(e.shown, second, "New after New is a fresh record");
	let third = e.shown;
	set(&mut e, "Age", "500"); // out of range: cannot be saved
	assert!(!e.go(Position::Record(0)).unwrap());
	assert_eq!(e.shown, third, "a failed move stays on the record");
	assert_ne!(e.opened, 0);
}

/// Find on a real project: values from both pages (two tables), a
/// coded list by its meaning, a date range, and deleted records shown
/// as such.
#[test]
fn find_records_in_a_project() {
	let mut e = demo("find.db");
	for (id, name, age, sex, village, onset) in [
		("A1", "Aye Aye", "34", "2- Female", "Loikaw", "2026-03-02"),
		("A2", "Ba Ba", "8", "1- Male", "Demoso", "2026-03-10"),
		("A3", "Cho Cho", "15", "2- Female", "Loikaw", "2026-04-01"),
	] {
		e.go(Position::New).unwrap();
		for (f, v) in [
			("CaseID", id),
			("Name", name),
			("Age", age),
			("Sex", sex),
			("Village", village),
			("Onset", onset),
		] {
			set(&mut e, f, v);
		}
		assert!(e.save().unwrap(), "{:?}", e.errors);
	}
	let find = |e: &Entry, q: &[(&str, &str)]| {
		let mut f = crate::find::FindView {
			chosen: q.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
			..Default::default()
		};
		f.run(e);
		f.hits.iter().map(|h| (h.number, h.deleted)).collect::<Vec<_>>()
	};
	assert_eq!(find(&e, &[("Sex", "female")]), [(1, false), (3, false)]);
	assert_eq!(find(&e, &[("Sex", "female"), ("Age", "<18")]), [(3, false)]);
	assert_eq!(find(&e, &[("Onset", "<3/15/2026")]), [(1, false), (2, false)]);
	assert_eq!(find(&e, &[("Name", "*cho*"), ("Village", "loikaw")]), [(3, false)]);
	assert_eq!(find(&e, &[("Village", "Demoso OR Hpruso")]), [(2, false)]);
	// a deleted record is still found, and says so
	e.go(Position::Record(1)).unwrap();
	e.toggle_deleted().unwrap();
	assert_eq!(find(&e, &[("Age", "8")]), [(2, true)]);
	// the found record opens
	let mut f = crate::find::FindView {
		chosen: vec![("CaseID".into(), "a3".into())],
		..Default::default()
	};
	f.run(&e);
	let gid = f.hits[0].global_id.clone();
	e.go_to_id(&gid).unwrap();
	assert_eq!(get(&e, "Name"), "Cho Cho");
}

#[test]
fn reopening_a_form_starts_at_the_first_saved_record() {
	let mut e = demo("open-first.db");
	assert_eq!(e.at, Position::New);
	set(&mut e, "CaseID", "FIRST");
	assert!(e.go(Position::New).unwrap());
	set(&mut e, "CaseID", "SECOND");
	assert!(e.save().unwrap());
	assert_eq!(e.position_text(), "Record 2 of 2");

	let reopened = Entry::open(e.project, "Outbreak").unwrap();
	assert_eq!(reopened.position_text(), "Record 1 of 2");
	assert_eq!(get(&reopened, "CaseID"), "FIRST");
}

#[test]
fn enter_fix_move_and_come_back() {
	let mut e = demo("flow.db");
	assert_eq!(e.at, Position::New);
	// required Case ID missing, age out of range: not saved, both marked
	set(&mut e, "Age", "150");
	set(&mut e, "Name", "Ma Hla");
	assert!(!e.next().unwrap());
	let marked: Vec<&str> =
		e.errors.iter().map(|(i, _)| e.form.fields[*i].def.name.as_str()).collect();
	assert_eq!(marked, ["CaseID", "Age"]);
	assert!(e.records.is_empty());
	// fix them; the rest of the record too
	set(&mut e, "CaseID", "lk-001");
	set(&mut e, "Age", "34");
	set(&mut e, "Sex", "2- Female");
	set(&mut e, "Village", "Loikaw");
	set(&mut e, "Ill", "Yes");
	set(&mut e, "Onset", "2026-11-28");
	set(&mut e, "Fever", "Yes");
	set(&mut e, "Outcome", "0");
	assert!(e.go(Position::New).unwrap()); // moving saves
	assert_eq!(e.records.len(), 1);
	assert!(!e.changed());
	// a second record, then back to the first
	set(&mut e, "CaseID", "LK-002");
	assert!(e.previous().unwrap());
	assert_eq!(e.records.len(), 2);
	assert_eq!(e.position_text(), "Record 1 of 2");
	assert_eq!(get(&e, "CaseID"), "LK-001"); // uppercase field
	assert_eq!(get(&e, "Sex"), "2- Female"); // stored as 2, shown whole
	assert_eq!(get(&e, "Onset"), "2026-11-28");
	assert_eq!(get(&e, "Outcome"), "0");
	// edit and save in place
	set(&mut e, "Age", "35");
	assert!(e.save().unwrap());
	assert_eq!(e.records.len(), 2);
	// Analysis reads it
	let d = epi_data::open(&e.project.path, Some("Outbreak")).unwrap();
	assert_eq!(d.rows(), 2);
	assert_eq!(d.column("Sex").unwrap().label(0).as_deref(), Some("Female"));
	assert_eq!(d.column("Outcome").unwrap().label(0).as_deref(), Some("Recovered"));
	// delete and restore
	e.toggle_deleted().unwrap();
	assert!(e.current_deleted());
	assert_eq!(epi_data::open(&e.project.path, Some("Outbreak")).unwrap().rows(), 1);
	e.toggle_deleted().unwrap();
	assert!(!e.current_deleted());
}

#[test]
fn bad_typing_is_explained() {
	let mut e = demo("typing.db");
	set(&mut e, "CaseID", "X1");
	set(&mut e, "Age", "thirty");
	set(&mut e, "Onset", "28/13/2026");
	assert!(!e.save().unwrap());
	let msgs: Vec<&str> = e.errors.iter().map(|(_, m)| m.as_str()).collect();
	assert!(msgs.iter().any(|m| m.contains("not a number")), "{msgs:?}");
	assert!(msgs.iter().any(|m| m.contains("not a real date")), "{msgs:?}");
	set(&mut e, "Age", "30");
	set(&mut e, "Onset", "2025-06-01"); // before the allowed range
	assert!(!e.save().unwrap());
	assert!(e.errors[0].1.contains("between 2026-01-01 and 2026-12-31"), "{:?}", e.errors);
}

#[test]
fn locations_are_read_and_split() {
	for (t, want) in [
			("16.6741, 97.2096", Some((16.6741, 97.2096))),
			("16.6741 97.2096", Some((16.6741, 97.2096))),
			("19.4326 N, 99.1332 W", Some((19.4326, -99.1332))),
			("-33.86,151.21", Some((-33.86, 151.21))),
			("https://www.google.com/maps/@16.6741,97.2096,15z", Some((16.6741, 97.2096))),
			("https://maps.google.com/?q=16.6741,97.2096", Some((16.6741, 97.2096))),
			("geo:16.6741,97.2096", Some((16.6741, 97.2096))),
			(
				"https://www.openstreetmap.org/?mlat=16.6741&mlon=97.2096#map=16/16.6741/97.2096",
				Some((16.6741, 97.2096)),
			),
			("97.2, 16.6", None), // latitude out of range
			("16.67", None),
			("", None),
		] {
			assert_eq!(parse_location(t), want, "{t}");
		}
	let mut e = demo("gps.db");
	let page = e.form.pages[0].page_id;
	for (n, lo, hi) in [("HomeLat", "-90", "90"), ("HomeLong", "-180", "180")] {
		let mut d = FieldDef::new(n, n, FieldType::Number);
		(d.lower, d.upper) = (Some(lo.into()), Some(hi.into()));
		e.project.add_field("Outbreak", page, &d).unwrap();
	}
	e.reload().unwrap();
	assert_eq!(gps_pairs(&e.form).len(), 1);
	set(&mut e, "HomeLat", "16.6741, 97.2096");
	assert!(e.split_locations());
	assert_eq!((get(&e, "HomeLat"), get(&e, "HomeLong")), ("16.6741".into(), "97.2096".into()));
	let pair = gps_pairs(&e.form)[0];
	let before = e.buf.clone();
	let mut picker = super::super::pin::Picker::open(
		std::path::Path::new(epi_map::COUNTRIES),
		pair,
		None,
	)
	.unwrap();
	picker.location = Some((19.5, 97.2));
	drop(picker);
	assert_eq!(e.buf, before);
	e.place_pin(pair, (19.5, 97.2));
	set(&mut e, "CaseID", "");
	assert!(!e.save().unwrap());
	assert_eq!((&e.buf[pair.0][..], &e.buf[pair.1][..]), ("19.500000", "97.200000"));
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	let recovery = dir.join("gps-recovery.json");
	let snapshot = crate::recovery::Pending {
		project: dir.join("gps.db").display().to_string(),
		form: e.form.name.clone(),
		record: e.current_id(),
		values: e
			.form
			.fields
			.iter()
			.zip(&e.buf)
			.map(|(f, v)| (f.def.name.clone(), v.clone()))
			.collect(),
	};
	crate::recovery::keep_in(&recovery, &snapshot).unwrap();
	assert_eq!(crate::recovery::read_in(&recovery).unwrap(), snapshot);
	set(&mut e, "CaseID", "PIN1");
	assert!(e.save().unwrap());
	// a plain latitude is left alone
	set(&mut e, "HomeLat", "16.5");
	assert!(!e.split_locations());
}

#[test]
fn photos_are_kept_in_the_record() {
	let mut e = demo("photo.db");
	let page = e.form.pages[0].page_id;
	e.project
		.add_field(
			"Outbreak",
			page,
			&FieldDef::new("Photo", "Photo of the rash", FieldType::Image),
		)
		.unwrap();
	e.reload().unwrap();
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
	let png = dir.join("rash.png");
	image::RgbaImage::from_pixel(40, 30, image::Rgba([200, 60, 60, 255])).save(&png).unwrap();
	std::fs::write(dir.join("notes.txt"), "not a picture").unwrap();

	set(&mut e, "CaseID", "P1");
	set(&mut e, "Photo", dir.join("notes.txt").to_str().unwrap());
	assert!(!e.save().unwrap()); // not a picture
	assert!(e.errors[0].1.contains("not a picture"), "{:?}", e.errors);
	set(&mut e, "Photo", png.to_str().unwrap());
	assert!(e.save().unwrap());
	let i = e.form.fields.iter().position(|f| f.def.name == "Photo").unwrap();
	let bytes = std::fs::read(&png).unwrap();
	assert_eq!(e.photos.get(&i), Some(&bytes));
	assert!(get(&e, "Photo").starts_with(STORED));
	assert!(!e.changed());

	// changing another field keeps the picture
	set(&mut e, "Name", "Ma Hla");
	assert!(e.save().unwrap());
	let gid = e.current_id().unwrap();
	assert!(
		matches!(e.project.load(&e.form, &gid).unwrap().iter().find(|(n, _)| n == "Photo"), Some((_, FieldValue::Image(b))) if *b == bytes)
	);
	// Analysis reads the form without the picture
	let d = epi_data::open(&dir.join("photo.db"), Some("Outbreak")).unwrap();
	assert!(d.column("Photo").is_none() && d.column("Name").is_some());
	// Remove
	set(&mut e, "Photo", "");
	assert!(e.save().unwrap());
	assert!(e.photos.is_empty());
	assert!(!e
		.project
		.load(&e.form, &gid)
		.unwrap()
		.iter()
		.any(|(_, v)| matches!(v, FieldValue::Image(_))));
}

#[test]
fn repeat_last_value_and_automatic_ids() {
	let mut e = demo("repeat.db");
	let page = e.form.pages[0].page_id;
	let mut village = e.form.fields.iter().find(|f| f.def.name == "Village").unwrap().clone();
	village.def.repeat_last = true;
	e.project.update_field(&e.form.clone(), village.field_id, &village.def).unwrap();
	e.project
		.add_field(
			"Outbreak",
			page,
			&FieldDef::new("CaseUID", "Case ID (automatic)", FieldType::AutoId),
		)
		.unwrap();
	e.project
		.add_field("Outbreak", page, &FieldDef::new("Seen", "Time seen", FieldType::Time))
		.unwrap();
	e.project
		.add_field("Outbreak", page, &FieldDef::new("Phone", "Phone", FieldType::Phone))
		.unwrap();
	e.reload().unwrap();
	e.go(Position::New).unwrap();
	let id1 = get(&e, "CaseUID");
	assert_eq!(id1.len(), 36);
	assert!(!e.changed()); // starting values are not typing
	set(&mut e, "CaseID", "R1");
	set(&mut e, "Village", "Demoso");
	set(&mut e, "Seen", "9:05 pm");
	set(&mut e, "Phone", "+95 9 123 456");
	assert!(e.next().unwrap());
	// the next record: same village, a new ID
	assert_eq!(get(&e, "Village"), "Demoso");
	assert_ne!(get(&e, "CaseUID"), id1);
	assert_eq!(get(&e, "Name"), "");
	e.go(Position::Record(e.records.len() - 1)).unwrap();
	assert_eq!(
		(get(&e, "Seen"), get(&e, "Phone"), get(&e, "CaseUID")),
		("21:05".into(), "+95 9 123 456".into(), id1)
	);
	e.go(Position::New).unwrap();
	set(&mut e, "CaseID", "R2");
	set(&mut e, "Phone", "call me");
	assert!(!e.save().unwrap());
	assert!(e.errors.iter().any(|(_, m)| m.contains("phone")));
}

#[test]
fn codes_fill_other_fields() {
	let mut e = demo("codes.db");
	let page = e.form.pages[0].page_id;
	e.project
		.add_field(
			"Outbreak",
			page,
			&FieldDef::new("District", "District", FieldType::Text),
		)
		.unwrap();
	e.project
		.add_field(
			"Outbreak",
			page,
			&FieldDef::new("TsCode", "Township code", FieldType::Text),
		)
		.unwrap();
	let mut ts = FieldDef::new("Township", "Township", FieldType::Codes);
	ts.code_table = crate::design::parse_code_table("Township\tDistrict\tTsCode\nLoikaw\tLoikaw\t1101\nDemoso\tLoikaw\t1102\nHpasawng\tBawlakhe\t1201\n");
	e.project.add_field("Outbreak", page, &ts).unwrap();
	e.reload().unwrap();
	// read back from the database as it was written
	let t = &e.form.field("Township").unwrap().def.code_table;
	assert_eq!(t[0], ["Township", "District", "TsCode"]);
	assert_eq!(t[3], ["Hpasawng", "Bawlakhe", "1201"]);
	e.go(Position::New).unwrap();
	set(&mut e, "CaseID", "C1");
	set(&mut e, "Township", "Hpasawng");
	e.calculate();
	assert_eq!((get(&e, "District"), get(&e, "TsCode")), ("Bawlakhe".into(), "1201".into()));
	set(&mut e, "Township", "Demoso");
	e.calculate();
	assert_eq!(get(&e, "TsCode"), "1102");
	assert!(e.save().unwrap());
	let d = epi_data::open(&e.project.path, Some("Outbreak")).unwrap();
	assert_eq!(d.column("District").unwrap().data.display(0).as_deref(), Some("Loikaw"));
	assert_eq!(d.column("Township").unwrap().data.display(0).as_deref(), Some("Demoso"));
	// not in the table: refused
	e.go(Position::New).unwrap();
	set(&mut e, "CaseID", "C2");
	set(&mut e, "Township", "Nowhere");
	assert!(!e.save().unwrap());
	// a template keeps the table
	let t = crate::templates::Template::of_form(&e.project, &e.form, Some(page)).unwrap();
	let back = crate::templates::Template::from_json(&t.to_json()).unwrap();
	assert_eq!(
		back.pages[0].1.iter().find(|f| f.name == "Township").unwrap().code_table.len(),
		4
	);
}

#[test]
fn mirror_shows_an_earlier_answer() {
	let mut e = demo("mirror.db");
	let page2 = e.form.pages[1].page_id;
	let mut m = FieldDef::new("MirrorCase", "Case ID", FieldType::Mirror);
	assert!(e.project.add_field("Outbreak", page2, &m).is_err()); // which field?
	m.mirror_of = Some("CaseID".into());
	e.project.add_field("Outbreak", page2, &m).unwrap();
	e.reload().unwrap();
	assert_eq!(e.form.field("MirrorCase").unwrap().def.mirror_of.as_deref(), Some("CaseID"));
	// holds no data: Analysis does not list it
	set(&mut e, "CaseID", "M1");
	assert!(e.save().unwrap());
	let d = epi_data::open(&e.project.path, Some("Outbreak")).unwrap();
	assert!(d.column("MirrorCase").is_none() && d.column("CaseID").is_some());
}

#[test]
fn grid_rows_are_kept_with_their_record() {
	let mut e = demo("grid.db");
	let page = e.form.pages[1].page_id;
	let mut g = FieldDef::new("Meds", "Medicines", FieldType::Grid);
	g.grid = crate::design::parse_grid_columns("Medicine\nDose (mg): number\nStarted: date\nSide effects: yes/no\nFrequency: list: daily, weekly").unwrap();
	e.project.add_field("Outbreak", page, &g).unwrap();
	e.reload().unwrap();
	let cols: Vec<&str> =
		e.form.field("Meds").unwrap().def.grid.iter().map(|c| c.name.as_str()).collect();
	assert_eq!(cols, ["Medicine", "DoseMg", "Started", "SideEffects", "Frequency"]);
	e.go(Position::New).unwrap();
	set(&mut e, "CaseID", "G1");
	let rows = vec![
		vec![
			"Paracetamol".into(),
			"500".into(),
			"2026-11-20".into(),
			"No".into(),
			"daily".into(),
		],
		vec!["ORS".into(), "".into(), "".into(), "".into(), "".into()],
		vec!["".into(); 5],
	];
	set(&mut e, "Meds", &grid_text(&rows));
	assert!(e.save().unwrap());
	let gid = e.current_id().unwrap();
	// back from the database: the blank row is gone
	let back = e.project.grid_rows(&e.form, "Meds", &gid).unwrap();
	assert_eq!(back.len(), 2);
	assert_eq!(back[0], ["Paracetamol", "500", "2026-11-20", "No", "daily"]);
	e.go(Position::New).unwrap();
	e.go(Position::Record(0)).unwrap();
	assert_eq!(grid_rows(&get(&e, "Meds"), 5).len(), 2);
	let mut edited = grid_buffer_rows(&get(&e, "Meds"), 5);
	edited.remove(0);
	let kept = edited[0][5].clone();
	edited[0][1] = "10".into();
	edited.push(vec!["X".into(), "2".into(), "".into(), "".into(), "".into()]);
	for number in ["inf", "infinity", "NaN"] {
		set(&mut e, "Age", number);
		edited[1][1] = number.into();
		set(&mut e, "Meds", &grid_text(&edited));
		assert!(!e.save().unwrap());
		assert!(e.errors.iter().any(|(_, m)| m.contains("Dose (mg)")));
		assert_eq!(e.errors.len(), 2);
	}
	set(&mut e, "Age", "20");
	edited[1][1] = "2".into();
	set(&mut e, "Meds", &grid_text(&edited));
	assert!(e.save().unwrap());
	assert!(!e.changed());
	let saved = get(&e, "Meds");
	let ids = grid_buffer_rows(&saved, 5);
	assert_eq!(ids[0][5], kept);
	assert!(!ids[1][5].is_empty());
	e.go(Position::New).unwrap();
	set(&mut e, "CaseID", "G2");
	set(&mut e, "Meds", &saved);
	assert!(e.save().unwrap());
	let copied = grid_buffer_rows(&get(&e, "Meds"), 5);
	assert_eq!(grid_rows(&saved, 5), grid_rows(&get(&e, "Meds"), 5));
	assert_ne!(ids[0][5], copied[0][5]);
	assert_ne!(ids[1][5], copied[1][5]);
	// Analysis reads the grid's table and relates it to the form
	let tables = epi_data::sqlite::list_tables(&e.project.path).unwrap();
	let t = tables.iter().find(|t| t.ends_with("Meds")).unwrap().clone();
	let d = epi_data::open(&e.project.path, Some(&t)).unwrap();
	assert_eq!(d.rows(), 4);
	assert_eq!(d.column("FKEY").unwrap().data.display(0).as_deref(), Some(gid.as_str()));
	// rows count as the field's data when deleting it
	let f = e.form.clone();
	let id = f.field("Meds").unwrap().field_id;
	assert_eq!(e.project.values_in(&f, id).unwrap(), 2);
	assert!(e.project.delete_field(&f, id).is_err());
}

#[test]
fn related_form_records_link_to_their_parent() {
	let mut e = demo("related.db");
	let page = e.form.pages[0].page_id;
	e.project.add_form("Contacts").unwrap();
	let c = e.project.form("Contacts").unwrap();
	e.project
		.add_field(
			"Contacts",
			c.pages[0].page_id,
			&FieldDef::new("Contact", "Contact name", FieldType::Text),
		)
		.unwrap();
	let mut b = FieldDef::new("ContactList", "Contacts", FieldType::Related);
	b.related = Some("Contacts".into());
	e.project.add_field("Outbreak", page, &b).unwrap();
	e.reload().unwrap();
	let btn = e.form.fields.iter().position(|f| f.def.name == "ContactList").unwrap();

	// a case must pass its checks before contacts can link to it
	set(&mut e, "Age", "30");
	assert_eq!(e.save_for_link().unwrap(), None);
	assert!(!e.errors.is_empty());
	set(&mut e, "CaseID", "C1");
	let case1 = e.save_for_link().unwrap().expect("saved");
	let mut child = Entry::open_with(e.project, "Contacts", Some(case1.clone())).unwrap();
	assert!(child.records.is_empty());
	for n in ["Mya", "Hla"] {
		set(&mut child, "Contact", n);
		assert!(child.next().unwrap());
	}
	assert_eq!(child.records.len(), 2);
	// back to the case: the button counts 2
	let mut e = Entry::open_with(child.project, "Outbreak", None).unwrap();
	e.go_to_id(&case1).unwrap();
	assert_eq!(e.child_counts[btn], 2);
	// a second case has its own (none yet)
	e.go(Position::New).unwrap();
	set(&mut e, "CaseID", "C2");
	let case2 = e.save_for_link().unwrap().unwrap();
	assert_ne!(case1, case2);
	assert_eq!(e.child_counts.get(btn).copied().unwrap_or(0), 0);
	let child = Entry::open_with(e.project, "Contacts", Some(case2)).unwrap();
	assert!(child.records.is_empty());
}

/// Someone else corrects the record on screen: what was not touched here is
/// taken in, and a field changed on both sides is asked about once.
#[test]
fn a_correction_from_elsewhere_is_not_undone() {
	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("p.db");
	let mut project = Project::create(&path, "p").unwrap();
	let page = project.add_form("Cases").unwrap().pages[0].page_id;
	for name in ["Diagnosis", "Address"] {
		let field = FieldDef::new(name, name, FieldType::Text);
		project.add_field("Cases", page, &field).unwrap();
	}
	let mut here = Entry::open(project, "Cases").unwrap();
	set(&mut here, "Diagnosis", "Dengue");
	set(&mut here, "Address", "Old road");
	assert!(here.save().unwrap());
	let mut there = Entry::open(Project::open(&path).unwrap(), "Cases").unwrap();
	assert!(there.show_record(Position::Record(0)).unwrap());

	set(&mut there, "Diagnosis", "Malaria");
	assert!(there.save().unwrap());
	set(&mut here, "Address", "New road");
	assert!(here.save().unwrap());
	assert_eq!(get(&here, "Diagnosis"), "Malaria");

	// the other one still shows the old road, and has typed another
	set(&mut there, "Address", "Third road");
	assert!(!there.save().unwrap());
	assert!(there.errors[0].1.contains("New road"), "{:?}", there.errors);
	assert_eq!(get(&there, "Address"), "Third road");
	assert!(there.save().unwrap(), "the second time it is meant");

	// back to the first answer after the question: that is an answer too
	assert!(here.save().unwrap());
	here.refresh_records().unwrap();
	set(&mut there, "Address", "Fourth road");
	assert!(there.save().unwrap());
	set(&mut here, "Address", "Fifth road");
	assert!(!here.save().unwrap());
	set(&mut here, "Address", "Third road");
	assert!(here.changed() && here.save().unwrap());
	there.refresh_records().unwrap();

	// emptied by someone else, also the last answers of a record
	set(&mut there, "Address", "");
	set(&mut there, "Diagnosis", "");
	assert!(there.save().unwrap());
	here.refresh_records().unwrap();
	assert_eq!(get(&here, "Diagnosis"), "");
	set(&mut there, "Address", "Third road");
	assert!(there.save().unwrap());

	// and a list that is refreshed shows it at once
	here.refresh_records().unwrap();
	assert_eq!(get(&here, "Address"), "Third road");
	assert!(!here.changed());
}

#[test]
fn group_check_code_uses_the_saved_members() {
	use crate::checkcode::{Scope, When};
	use epi_data::project::FieldDef;

	let dir = tempfile::tempdir().unwrap();
	let mut project = Project::create(&dir.path().join("group.db"), "Study").unwrap();
	let form = project.add_form("Cases").unwrap();
	let page = form.pages[0].page_id;
	for name in ["First", "Second", "Outside"] {
		project.add_field("Cases", page, &FieldDef::new(name, name, FieldType::Text))
			.unwrap();
	}
	let mut group = FieldDef::new("Pair", "Pair", FieldType::Group);
	group.choices = vec!["First".into(), "Second".into()];
	project.add_field("Cases", page, &group).unwrap();
	let mut e = Entry::open(project, "Cases").unwrap();
	let index = |name| e.form.fields.iter().position(|f| f.def.name == name).unwrap();
	let (first, second, outside, pair) =
		(index("First"), index("Second"), index("Outside"), index("Pair"));

	e.cc = crate::checkcode::parse(
		"Record\nBefore\nDISABLE pair\nENABLE First\nHIDE Pair\nUNHIDE First\n\
		 HIGHLIGHT Second\nHIGHLIGHT Pair\nUNHIGHLIGHT Pair\n\
		 SET-REQUIRED Second\nSET-REQUIRED Pair\nSET-NOT-REQUIRED Pair\n\
		 CLEAR Pair\nASSIGN First = \"new\"\nEnd-Before\nEnd-Record",
		"Cases",
	);
	for name in ["First", "Second", "Outside"] {
		set(&mut e, name, "old");
	}
	e.cc_run(&Scope::Record, When::Before);
	for flags in [&e.cc_disabled, &e.cc_hidden, &e.cc_high, &e.cc_required] {
		assert!(!flags[first] && flags[second] && !flags[outside]);
	}
	assert!(!e.cc_required[pair]);
	assert_eq!(get(&e, "First"), "new");
	assert_eq!(get(&e, "Second"), "");
	assert_eq!(get(&e, "Outside"), "old");

	e.cc = crate::checkcode::parse(
		"Record\nBefore\nENABLE Pair\nUNHIDE Pair\nHIGHLIGHT Pair\nSET-REQUIRED Pair\nEnd-Before\nEnd-Record",
		"Cases",
	);
	e.cc_run(&Scope::Record, When::Before);
	assert!(!e.cc_disabled[second] && !e.cc_hidden[second]);
	assert!(e.cc_high[pair] && !e.cc_high[first]);
	assert!(!e.cc_required[pair] && !e.cc_required[first]);
}
