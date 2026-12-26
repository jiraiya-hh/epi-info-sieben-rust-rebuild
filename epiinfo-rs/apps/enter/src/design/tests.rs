use super::*;

#[test]
fn tiles_cover_each_field_type_once() {
	let types: Vec<_> = TYPE_GROUPS
		.iter()
		.flat_map(|(_, tiles)| tiles.iter().map(|(kind, _)| *kind))
		.collect();
	assert_eq!(types.len(), FieldType::ALL.len());
	for kind in FieldType::ALL {
		assert_eq!(types.iter().filter(|&&tile| tile == kind).count(), 1, "{kind:?}");
	}
}

#[test]
fn project_file_names() {
	assert_eq!(project_file_name("Cholera survey"), Ok("Cholera survey.db".into()));
	assert_eq!(project_file_name("survey.DB"), Ok("survey.DB".into()));
	assert_eq!(project_file_name("survey.db"), Ok("survey.db".into()));
	assert!(project_file_name(" ").is_err());
	for c in r#"/\:*?"<>|"#.chars() {
		assert!(project_file_name(&format!("a{c}b")).is_err());
	}
}

/// A project that stops being readable (a server that went away): the
/// form on the screen stays whole, the message says so, and a field whose
/// data cannot be counted is not deleted.
#[test]
fn a_failed_read_is_said_and_loses_nothing() {
	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("away.db");
	crate::model::create_demo(&path).unwrap();
	let project = epi_data::project::Project::open(&path).unwrap();
	let mut e = Entry::open(project, "Outbreak").unwrap();
	let mut d = Designer::default();
	let idx = e.form.fields.iter().position(|f| f.def.name == "Age").unwrap();
	d.open(stored_draft(&e, idx).unwrap());
	let (form, id) = (e.form.clone(), e.form.fields[idx].field_id);

	let other = epi_data::db::Db::sqlite(&path).unwrap();
	other.batch("ALTER TABLE Outbreak1 RENAME TO Away1").unwrap();
	delete_field(&mut e, &mut d, &form, id);
	assert!(d.message.starts_with("Not deleted"), "{}", d.message);
	assert!(d.ask.is_none());
	other.batch("ALTER TABLE Away1 RENAME TO Outbreak1").unwrap();
	assert!(e.project.form("Outbreak").unwrap().field("Age").is_some());

	other.batch("ALTER TABLE metaPages RENAME TO awayPages").unwrap();
	d.message = "Page renamed".into();
	reload(&mut e, &mut d);
	assert!(d.message.starts_with("Page renamed. The form could not"), "{}", d.message);
	assert_eq!(e.form, form);
	assert_eq!(e.buf.len(), form.fields.len());
}

#[test]
fn case_classification_field() {
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
		.join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let path = dir.join("caseclass.db");
	let _ = std::fs::remove_file(&path);
	crate::model::create_demo(&path).unwrap();
	let mut e =
		Entry::open(epi_data::project::Project::open(&path).unwrap(), "Outbreak").unwrap();
	let form = e.form.clone();
	let page = form.pages[0].page_id;
	assert!(add_case_class(&mut e, &form, page).unwrap().starts_with("CaseClass added"));
	let form = e.project.form("Outbreak").unwrap();
	let f = form.field("CaseClass").unwrap();
	assert_eq!(f.def.kind, FieldType::LegalValues);
	assert_eq!(f.def.choices, CASE_CLASSES);
	assert!(add_case_class(&mut e, &form, page).unwrap().contains("already"));
}

#[test]
fn starts_as_adds_quotes_to_plain_text() {
	assert_eq!(starts_as(FieldType::LegalValues, "Iris-setosa"), "\"Iris-setosa\"");
	assert_eq!(starts_as(FieldType::Text, "\"done\""), "\"done\"");
	assert_eq!(starts_as(FieldType::Text, "SYSTEMUSER"), "SYSTEMUSER");
	assert_eq!(starts_as(FieldType::Number, "5"), "5");
	assert_eq!(starts_as(FieldType::Date, "SYSTEMDATE"), "SYSTEMDATE");
	assert_eq!(starts_as(FieldType::Text, ""), "");
}

/// An empty first form goes when a spreadsheet form replaces it; a
/// form with fields stays.
#[test]
fn empty_form_removed_only_when_empty() {
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
		.join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let path = dir.join("empty-form.db");
	let _ = std::fs::remove_file(&path);
	let mut p = epi_data::project::Project::create(&path, "Iris").unwrap();
	p.add_form("Iris").unwrap();
	p.add_form("Kept").unwrap();
	let kept = p.form("Kept").unwrap();
	p.add_field("Kept", kept.pages[0].page_id, &FieldDef::new("Age", "Age", FieldType::Number))
		.unwrap();
	assert!(remove_empty_form(&mut p, "Iris").contains("removed"));
	assert!(p.form("Iris").is_err());
	assert_eq!(remove_empty_form(&mut p, "Kept"), "");
	assert!(p.form("Kept").is_ok());
}

/// Lay the demo out like a paper form: Name beside Case ID, a box
/// around Age, Sex and Village. (Also writes the sample for screenshots
/// when LAYOUT_OUT is set.)
#[test]
fn side_by_side_and_group_boxes() {
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
		.join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let path = std::env::var("LAYOUT_OUT")
		.map(std::path::PathBuf::from)
		.unwrap_or_else(|_| dir.join("layout.db"));
	let _ = std::fs::remove_file(&path);
	crate::model::create_demo(&path).unwrap();
	let mut p = epi_data::project::Project::open(&path).unwrap();
	let form = p.form("Outbreak").unwrap();
	let name = form.fields.iter().find(|f| f.def.name == "Name").unwrap().clone();
	let mut def = name.def.clone();
	place(&form, name.page_id, Some(name.field_id), true, &mut def);
	p.update_field(&form, name.field_id, &def).unwrap();
	let mut g = FieldDef::new("Person", "About the person", FieldType::Group);
	g.choices = vec!["Age".into(), "Sex".into(), "Village".into()];
	p.add_field("Outbreak", name.page_id, &g).unwrap();
	let form = p.form("Outbreak").unwrap();
	let idx = |n: &str| form.fields.iter().position(|f| f.def.name == n).unwrap();
	assert!(epi_data::project::beside_previous(&form, idx("Name")));
	assert!(!epi_data::project::beside_previous(&form, idx("Age")));
	assert_eq!(form.field("Person").unwrap().def.choices, ["Age", "Sex", "Village"]);
	// and back on its own line
	let name = form.fields[idx("Name")].clone();
	let mut def = name.def.clone();
	place(&form, name.page_id, Some(name.field_id), false, &mut def);
	assert!(def.left == 0.0 && def.top > form.fields[idx("CaseID")].def.top);
	if std::env::var("LAYOUT_OUT").is_err() {
		p.update_field(&form, name.field_id, &def).unwrap();
		assert!(!epi_data::project::beside_previous(
			&p.form("Outbreak").unwrap(),
			idx("Name")
		));
	}
}

/// As in Epi Info, there is no separate "save the form": a changed
/// field is saved when you move on; one that cannot be saved keeps you
/// there (nothing half-saved); Discard puts it back.
#[test]
fn moving_on_saves_the_field() {
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
		.join("../../target/tmp-enter-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let path = dir.join("leave.db");
	let _ = std::fs::remove_file(&path);
	crate::model::create_demo(&path).unwrap();
	let p = epi_data::project::Project::open(&path).unwrap();
	let mut e = Entry::open(p, "Outbreak").unwrap();
	let mut d = Designer::default();
	let pick = |e: &Entry, n: &str| {
		let idx = e.form.fields.iter().position(|f| f.def.name == n).unwrap();
		let f = &e.form.fields[idx];
		Draft::of(f.field_id, &f.def)
			.with_rules(&e.project.rules(&e.form).unwrap_or_default())
	};
	let prompt = |e: &Entry, n: &str| {
		e.form.fields.iter().find(|f| f.def.name == n).unwrap().def.prompt.clone()
	};

	// opened, not changed: nothing to save
	d.open(pick(&e, "Age"));
	assert!(!d.changed() && leave(&mut e, &mut d));

	// changed and valid: saved on leaving
	d.draft.prompt = "Age in years".into();
	assert!(d.changed());
	assert!(leave(&mut e, &mut d), "{}", d.message);
	assert_eq!(prompt(&e, "Age"), "Age in years");
	assert!(!d.changed());

	// changed but not valid: stays, says why, saves nothing
	d.draft.prompt = "Age at onset".into();
	d.draft.name.clear();
	assert!(!leave(&mut e, &mut d));
	assert!(d.message.starts_with("Not saved yet"), "{}", d.message);
	assert_eq!(prompt(&e, "Age"), "Age in years");

	// Discard puts it back as stored
	discard(&e, &mut d);
	assert_eq!(d.draft.name, "Age");
	assert_eq!(d.draft.prompt, "Age in years");
	assert!(!d.changed());

	// a new question typed but not added yet is added on leaving
	let before = e.form.fields.len();
	d.open(Draft::new_field());
	assert!(!d.changed());
	d.draft.prompt = "Date of visit".into();
	d.draft.name = "VisitDate".into();
	d.draft.name_auto = false;
	assert!(leave(&mut e, &mut d), "{}", d.message);
	assert_eq!(e.form.fields.len(), before + 1);
	assert!(!d.changed());
}

#[test]
fn names_from_questions() {
	let none: Vec<String> = Vec::new();
	assert_eq!(name_from_question("What is your age?", &none), "WhatIsYourAge");
	assert_eq!(name_from_question("  date of onset (dd/mm) ", &none), "DateOfOnsetDdMm");
	assert_eq!(name_from_question("2nd dose given", &none), "N2ndDoseGiven");
	assert_eq!(name_from_question("အသက်", &none), "Field");
	assert_eq!(name_from_question("Age", &["age".to_string(), "Age1".to_string()]), "Age2");
	assert_eq!(name_from_question("Rec status", &none), "FRecStatus"); // RecStatus is Epi Info's own column
	let long = name_from_question(&"word ".repeat(20), &none);
	assert!(long.len() <= 40 && epi_data::project::check_name(&long).is_ok());
}

fn draft(kind: FieldType, name: &str) -> Draft {
	Draft { kind, name: name.into(), ..Draft::new_field() }
}

#[test]
fn date_limits_follow_the_typing_order() {
	let mut d = Draft::of(1, &FieldDef::new("Onset", "Onset", FieldType::Date));
	(d.lower, d.upper) = ("05/02/2026".into(), "25/12/2026".into());
	let def = d.def().unwrap();
	assert_eq!(def.lower.as_deref(), Some("2026-02-05"));
	assert_eq!(def.upper.as_deref(), Some("2026-12-25"));
	// a CDC form holds month/day/year and must not swap when reopened
	let cdc = FieldDef { lower: Some("5/2/2026".into()), ..def };
	assert_eq!(Draft::of(1, &cdc).lower, "2026-05-02");
	let cdc = FieldDef { lower: Some("01-15-2011".into()), ..cdc };
	assert_eq!(Draft::of(1, &cdc).lower, "2011-01-15");
	assert!(Draft::of(1, &cdc).def().is_ok(), "Save changes is not blocked");
}

#[test]
fn drafts_become_fields_or_say_what_is_missing() {
	assert!(draft(FieldType::Text, "").def().unwrap_err().contains("question"));
	assert!(Draft { prompt: "Age?".into(), ..draft(FieldType::Text, "") }
		.def()
		.unwrap_err()
		.contains("name"));
	assert!(draft(FieldType::Text, "first name")
		.def()
		.unwrap_err()
		.contains("not a valid name"));
	let mut d = draft(FieldType::Number, "Age");
	(d.lower, d.upper) = ("0".into(), "abc".into());
	assert!(d.def().unwrap_err().contains("maximum must be a number"));
	d.upper = "120".into();
	let f = d.def().unwrap();
	assert_eq!(
		(f.prompt.as_str(), f.lower.as_deref(), f.upper.as_deref()),
		("Age", Some("0"), Some("120"))
	);
	let mut o = draft(FieldType::Option, "Outcome");
	assert!(o.def().unwrap_err().contains("choices"));
	o.choices = "Recovered\n\n Died \n".into();
	assert_eq!(o.def().unwrap().choices, ["Recovered", "Died"]);
	let mut c = draft(FieldType::CommentLegal, "Sex");
	c.choices = "Male\nFemale".into();
	assert!(c.def().unwrap_err().contains("code- meaning"));
	let mut t = draft(FieldType::Text, "Note");
	t.max_length = "x".into();
	assert!(t.def().is_err());
	// round trip through a stored field
	let back = Draft::of(7, &f).def().unwrap();
	assert_eq!(back, f);
}

#[test]
fn burmese_grid_headings_keep_column_names() {
	let mut def = FieldDef::new("Grid", "Grid", FieldType::Grid);
	def.grid = parse_grid_columns("က\nခ: number\nဂ").unwrap();
	let mut draft = Draft::of(1, &def);
	draft.choices = "ဂ\nခ: number\nဃ\nင".into();
	let mut edited = def.clone();
	draft.lists(&mut edited).unwrap();
	let names = |d: &FieldDef| d.grid.iter().map(|c| c.name.clone()).collect::<Vec<_>>();
	assert_eq!(names(&edited), ["Field2", "Field1", "Field3", "Field4"]);

	let mut draft = Draft::of(1, &edited);
	draft.choices = "ဂ\nစ: number\nဃ\nင".into();
	let before = names(&edited);
	draft.lists(&mut edited).unwrap();
	assert_eq!(names(&edited), before);
}
