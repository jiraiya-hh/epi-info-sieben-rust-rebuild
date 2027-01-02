//! Backup, bringing in records from another laptop's copy, and the
//! readable (labelled) records for Excel.

use epi_data::project::{FieldDef, FieldType, FieldValue, Project};

fn text(s: &str) -> FieldValue {
	FieldValue::Text(s.into())
}

/// A fresh folder for one test (SQLite files: backup needs a file).
fn dir(name: &str) -> std::path::PathBuf {
	let d = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("keep-tests").join(name);
	let _ = std::fs::remove_dir_all(&d);
	std::fs::create_dir_all(&d).unwrap();
	d
}

fn add_grid(project: &mut Project, page: i64) {
	let mut grid = FieldDef::new("Visits", "Visits", FieldType::Grid);
	grid.grid.push(epi_data::project::GridColumn {
		name: "Place".into(),
		text: "Place".into(),
		kind: FieldType::Text,
		choices: Vec::new(),
	});
	project.add_field("Patients", page, &grid).unwrap();
}

#[test]
fn backup_merge_and_readable_records() {
	let dir = dir("merge");
	let a_path = dir.join("clinic.db");
	let mut a = Project::create(&a_path, "Clinic").unwrap();
	let form = a.add_form("Patients").unwrap();
	let page = form.pages[0].page_id;
	let mut id = FieldDef::new("PatientID", "Patient ID", FieldType::Text);
	id.unique = true;
	a.add_field("Patients", page, &id).unwrap();
	a.add_field("Patients", page, &FieldDef::new("Ill", "Ill", FieldType::YesNo)).unwrap();
	let mut sex = FieldDef::new("Sex", "Sex", FieldType::Option);
	sex.choices = vec!["Male".into(), "Female".into()];
	a.add_field("Patients", page, &sex).unwrap();
	add_grid(&mut a, page);
	let form = a.form("Patients").unwrap();
	let shared = a
		.save(
			&form,
			None,
			&[("PatientID".into(), text("P1")), ("Ill".into(), FieldValue::Bool(true))],
		)
		.unwrap();

	// laptop B starts from a backup of A
	assert!(a.last_backup().unwrap().is_none());
	let b_path = dir.join("laptop-b.db");
	a.backup_to(&b_path).unwrap();
	assert!(a.last_backup().unwrap().is_some());
	assert!(a.backup_to(&b_path).is_err(), "never overwrites a file");

	// each laptop adds a record; B also edits the shared one, later
	a.save(&form, None, &[("PatientID".into(), text("A2"))]).unwrap();
	let mut b = Project::open(&b_path).unwrap();
	let bform = b.form("Patients").unwrap();
	b.save(
		&bform,
		None,
		&[("PatientID".into(), text("B2")), ("Sex".into(), FieldValue::Choice(1))],
	)
	.unwrap();
	std::thread::sleep(std::time::Duration::from_millis(1100));
	b.save(&bform, Some(&shared), &[("Ill".into(), FieldValue::Bool(false))]).unwrap();

	let visits = vec![vec!["Clinic".to_string()], vec!["Home".to_string()]];
	b.save_grid(&bform, "Visits", &shared, &visits).unwrap();
	let r = a.merge_from(&b).unwrap();
	assert_eq!(a.grid_rows(&form, "Visits", &shared).unwrap(), visits);
	let m = &r.forms[0];
	assert_eq!((m.added, m.updated, m.kept), (1, 1, 0), "{}", r.summary());
	assert!(m.clashes.is_empty());
	// the same file again adds nothing
	let again = a.merge_from(&b).unwrap();
	assert_eq!((again.forms[0].added, again.forms[0].updated), (0, 0));
	assert_eq!(again.forms[0].kept, 2, "B holds P1 and B2");

	let form = a.form("Patients").unwrap();
	let d = a.readable_dataset(&form).unwrap();
	assert_eq!(d.rows(), 3);
	let col = |n: &str| {
		let c = d.column(n).unwrap();
		(0..d.rows()).map(|i| c.data.display(i).unwrap_or_default()).collect::<Vec<_>>()
	};
	assert_eq!(col("PatientID"), ["P1", "A2", "B2"]);
	assert_eq!(col("Ill"), ["No", "", ""], "B's later edit won");
	assert_eq!(col("Sex"), ["", "", "Female"]);
}

#[test]
fn merge_leaves_out_a_clashing_id_and_says_so() {
	let dir = dir("repeats");
	let mut a = Project::create(&dir.join("a.db"), "A").unwrap();
	let form = a.add_form("Patients").unwrap();
	let mut id = FieldDef::new("PatientID", "Patient ID", FieldType::Text);
	id.unique = true;
	a.add_field("Patients", form.pages[0].page_id, &id).unwrap();
	add_grid(&mut a, form.pages[0].page_id);
	let b_path = dir.join("b.db");
	a.backup_to(&b_path).unwrap();
	let form = a.form("Patients").unwrap();
	let local = a.save(&form, None, &[("PatientID".into(), text("X1"))]).unwrap();
	let visits = vec![vec!["Local".to_string()]];
	a.save_grid(&form, "Visits", &local, &visits).unwrap();
	let mut b = Project::open(&b_path).unwrap();
	let bform = b.form("Patients").unwrap();
	b.save(&bform, None, &[("PatientID".into(), text("X1"))]).unwrap();
	let r = a.merge_from(&b).unwrap();
	assert_eq!(r.forms[0].added, 0);
	assert_eq!(a.grid_rows(&form, "Visits", &local).unwrap(), visits);
	assert_eq!(r.forms[0].clashes, ["PatientID X1"], "{}", r.summary());
	assert!(r.summary().contains("check for duplicates"));
}

#[test]
fn bring_in_a_form_with_its_design() {
	let d = dir("missing-form");
	let a = Project::create(&d.join("a.db"), "A").unwrap();
	let mut b = Project::create(&d.join("b.db"), "B").unwrap();
	let form = b.add_form("Visits").unwrap();
	b.rename_page(form.pages[0].page_id, "Visit").unwrap();
	let page = b.add_page("Visits", "History").unwrap();
	let mut f = FieldDef::new("Town", "Home town", FieldType::LegalValues);
	f.choices = vec!["Inle".into()];
	b.add_field("Visits", page.page_id, &f).unwrap();
	let form = b.form("Visits").unwrap();
	let gid = b.save(&form, None, &[("Town".into(), text("Inle"))]).unwrap();
	assert_eq!(a.merge_from(&b).unwrap().forms[0].added, 1);
	let local = a.form("Visits").unwrap();
	assert_eq!(local.pages[0].name, "Visit");
	assert_eq!(local.pages[1].name, "History");
	assert_eq!(local.field("Town").unwrap().def.choices, ["Inle"]);
	assert_eq!(a.load(&local, &gid).unwrap(), b.load(&form, &gid).unwrap());
	assert_eq!(a.merge_from(&b).unwrap().forms[0].kept, 1);
}

#[test]
fn import_related_forms_and_roll_back_on_link_conflict() {
	let d = dir("linked");
	let mut a = Project::create(&d.join("a.db"), "A").unwrap();
	let mut b = Project::create(&d.join("b.db"), "B").unwrap();
	a.add_form("Other").unwrap();
	let parent = b.add_form("Household").unwrap();
	let child = b.add_form("Members").unwrap();
	let mut link = FieldDef::new("People", "People", FieldType::Related);
	link.related = Some("Members".into());
	b.add_field("Household", parent.pages[0].page_id, &link).unwrap();
	let gid = b.save(&parent, None, &[]).unwrap();
	let member = b.save(&child, None, &[]).unwrap();
	b.set_parent(&child, &member, &gid).unwrap();
	a.merge_from(&b).unwrap();
	let target = a.form("Household").unwrap();
	assert_ne!(target.view_id, parent.view_id);
	assert_eq!(target.field("People").unwrap().def.related, link.related);
	assert_eq!(a.children("Members", &gid).unwrap(), 1);

	let mut c = Project::create(&d.join("c.db"), "C").unwrap();
	let target = c.add_form("Household").unwrap();
	c.add_field(
		"Household",
		target.pages[0].page_id,
		&FieldDef::new("People", "People", FieldType::Text),
	)
	.unwrap();
	assert!(c.merge_from(&b).unwrap_err().to_string().contains("Household.People"));
	assert_eq!(c.form_names().unwrap(), ["Household"]);
	assert!(c.load_all(&target).unwrap().is_empty());
}

#[test]
fn import_previews_rules_and_backs_up_before_applying() {
	use epi_data::project::ImportRules;

	let d = dir("import");
	let mut dest = Project::create(&d.join("dest.db"), "Destination").unwrap();
	let form = dest.add_form("Patients").unwrap();
	dest.add_field(
		"Patients",
		form.pages[0].page_id,
		&FieldDef::new("Name", "Name", FieldType::Text),
	)
	.unwrap();
	let form = dest.form("Patients").unwrap();
	let shared = dest.save(&form, None, &[("Name".into(), text("Original"))]).unwrap();
	let source_path = d.join("source.db");
	dest.backup_to(&source_path).unwrap();
	let mut source = Project::open(&source_path).unwrap();
	let from = source.form("Patients").unwrap();
	source.save(&from, Some(&shared), &[("Name".into(), text("Revised"))]).unwrap();
	source.save(&from, None, &[("Name".into(), text("New"))]).unwrap();

	let both = ImportRules { update_matches: true, append_new: true };
	for (update_matches, append_new, expected) in [
		(true, true, (1, 1, 0)),
		(true, false, (0, 1, 1)),
		(false, true, (1, 0, 1)),
		(false, false, (0, 0, 2)),
	] {
		let p = dest
			.preview_import(
				"Patients",
				&source,
				"Patients",
				ImportRules { update_matches, append_new },
			)
			.unwrap();
		assert_eq!((p.added, p.updated, p.skipped()), expected);
	}
	let names = |project: &Project| {
		let data = project.readable_dataset(&form).unwrap();
		(0..data.rows())
			.map(|i| data.column("Name").unwrap().data.display(i).unwrap())
			.collect::<Vec<_>>()
	};
	assert_eq!(names(&dest), ["Original"]);
	let preview = dest.preview_import("Patients", &source, "Patients", both).unwrap();
	assert!(dest.apply_import(&source, "Patients", both, &preview, &source_path).is_err());
	assert_eq!(names(&dest), ["Original"], "backup failure leaves records alone");

	let mut stale = preview.clone();
	stale.added = 0;
	assert!(dest.apply_import(&source, "Patients", both, &stale, &d.join("stale.db")).is_err());
	assert_eq!(names(&dest), ["Original"], "a changed preview rolls back the whole import");

	let backup = d.join("before-import.db");
	let applied = dest.apply_import(&source, "Patients", both, &preview, &backup).unwrap();
	assert_eq!(applied, preview);
	assert_eq!(names(&Project::open(&backup).unwrap()), ["Original"]);
	assert_eq!(names(&dest), ["Revised", "New"]);
}

#[test]
fn a_preview_changes_nothing_and_new_only_keeps_ours() {
	let d = dir("preview-merge");
	let a = Project::create(&d.join("a.db"), "A").unwrap();
	let mut b = Project::create(&d.join("b.db"), "B").unwrap();
	let page = b.add_form("Visits").unwrap().pages[0].page_id;
	b.add_field("Visits", page, &FieldDef::new("Town", "Town", FieldType::Text)).unwrap();
	let form = b.form("Visits").unwrap();
	let first = b.save(&form, None, &[("Town".into(), text("Inle"))]).unwrap();
	a.merge_from(&b).unwrap();
	// the other copy changes that record and adds one
	std::thread::sleep(std::time::Duration::from_millis(1100));
	b.save(&form, Some(&first), &[("Town".into(), text("Loikaw"))]).unwrap();
	b.save(&form, None, &[("Town".into(), text("Pekon"))]).unwrap();
	let both = a.preview_merge(&b, true).unwrap();
	assert_eq!((both.forms[0].added, both.forms[0].updated), (1, 1), "{both:?}");
	let new_only = a.preview_merge(&b, false).unwrap();
	assert_eq!(
		(new_only.forms[0].added, new_only.forms[0].updated, new_only.forms[0].kept),
		(1, 0, 1)
	);
	assert_eq!(a.merge_with(&b, false).unwrap(), new_only, "the previews left no trace");
	let local = a.form("Visits").unwrap();
	assert_eq!(
		a.load(&local, &first)
			.unwrap()
			.iter()
			.find(|(n, _)| n == "Town")
			.map(|(_, v)| v.clone()),
		Some(text("Inle"))
	);
}

#[test]
fn merge_copies_matching_grid_columns_and_names_lost_answers() {
	let dir = dir("grid-columns");
	let mut source = Project::create(&dir.join("source.db"), "Source").unwrap();
	let page = source.add_form("Patients").unwrap().pages[0].page_id;
	add_grid(&mut source, page);
	let form = source.form("Patients").unwrap();
	let field = form.field("Visits").unwrap();
	let mut grid = field.def.clone();
	let place = grid.grid[0].clone();
	for name in ["Route", "Comment"] {
		grid.grid.push(epi_data::project::GridColumn {
			name: name.into(),
			text: name.into(),
			..place.clone()
		});
	}
	source.update_field(&form, field.field_id, &grid).unwrap();
	let path = dir.join("target.db");
	source.backup_to(&path).unwrap();
	let mut target = Project::open(&path).unwrap();
	let form = target.form("Patients").unwrap();
	grid.grid = vec![
		epi_data::project::GridColumn {
			name: "Length".into(),
			text: "Length".into(),
			..place.clone()
		},
		place,
		grid.grid[2].clone(),
	];
	target.update_field(&form, form.field("Visits").unwrap().field_id, &grid).unwrap();

	let form = source.form("Patients").unwrap();
	let id = source.save(&form, None, &[]).unwrap();
	source.save_grid(&form, "Visits", &id, &[vec!["Clinic".into(), "Road".into(), "".into()]])
		.unwrap();
	let report = target.merge_from(&source).unwrap();
	assert_eq!(report.forms[0].fields_left_out, ["Visits.Route"]);
	let form = target.form("Patients").unwrap();
	assert_eq!(target.grid_rows(&form, "Visits", &id).unwrap(), [vec!["", "Clinic", ""]]);

	// what only the target asks stays when the source's row comes again
	let mut rows = target.grid_rows_with_ids(&form, "Visits", &id).unwrap();
	rows[0][0] = "3 days".into();
	target.save_grid(&form, "Visits", &id, &rows).unwrap();
	std::thread::sleep(std::time::Duration::from_millis(1100));
	let form = source.form("Patients").unwrap();
	let mut rows = source.grid_rows_with_ids(&form, "Visits", &id).unwrap();
	rows[0][0] = "Hospital".into();
	source.save(&form, Some(&id), &[]).unwrap();
	source.save_grid(&form, "Visits", &id, &rows).unwrap();
	target.merge_from(&source).unwrap();
	let form = target.form("Patients").unwrap();
	let merged = target.grid_rows(&form, "Visits", &id).unwrap();
	assert_eq!(merged, [vec!["3 days", "Hospital", ""]]);
}

#[test]
fn dates_go_to_excel_as_dates_and_a_wrong_one_stays_as_typed() {
	let dir = dir("excel-dates");
	let mut p = Project::create(&dir.join("dates.db"), "Dates").unwrap();
	let page = p.add_form("Cases").unwrap().pages[0].page_id;
	for (name, kind) in [
		("Onset", FieldType::Date),
		("Seen", FieldType::DateTime),
		("Left", FieldType::Date),
	] {
		p.add_field("Cases", page, &FieldDef::new(name, name, kind)).unwrap();
	}
	let form = p.form("Cases").unwrap();
	let day = |d| FieldValue::Date(epi_data::Date::from_ymd(2026, 12, d).unwrap());
	let seen = epi_data::DateTime::parse("2026-12-10 14:30").unwrap();
	p.save(
		&form,
		None,
		&[
			("Onset".into(), day(10)),
			("Seen".into(), FieldValue::DateTime(seen)),
			("Left".into(), day(12)),
		],
	)
	.unwrap();
	p.save(&form, None, &[("Left".into(), day(13))]).unwrap();
	let id = p.records(&form).unwrap()[1].global_id.clone();
	// an older program can leave a date that does not exist
	let db = rusqlite::Connection::open(dir.join("dates.db")).unwrap();
	let table = format!("Cases{page}");
	db.execute(
		&format!(
			"UPDATE \"{table}\" SET \"Left\" = '31/31/2026' WHERE GlobalRecordId = ?1"
		),
		[&id],
	)
	.unwrap();
	let file = dir.join("cases.xlsx");
	let data = p.readable_dataset(&form).unwrap();
	epi_data::write::write_xlsx(&file, None, &data, epi_data::write::WriteMode::Replace)
		.unwrap();
	let back = epi_data::excel::read_sheet(&file, None).unwrap();
	let column = |n: &str| &back.column(n).unwrap().data;
	assert_eq!(column("Onset").kind(), epi_data::Kind::Date);
	assert_eq!(column("Onset").display(0).as_deref(), Some("2026-12-10"));
	assert_eq!(column("Onset").display(1), None);
	assert_eq!(column("Seen").display(0).as_deref(), Some("2026-12-10 14:30"));
	assert_eq!(column("Left").display(0).as_deref(), Some("2026-12-12"));
	assert_eq!(column("Left").display(1).as_deref(), Some("31/31/2026"));
}
