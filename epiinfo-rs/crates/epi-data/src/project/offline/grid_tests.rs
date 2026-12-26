//! Grids in clinic copies.

use super::tests::{link, ready, Fixture};
use super::*;
use crate::project::{FieldDef, GridColumn};

const GRID: &str = "Medicines";
const NOTE: &str = "မြန်မာ\t\"text\"\nnext line";

fn column(name: &str, text: &str, kind: FieldType) -> GridColumn {
	GridColumn { name: name.into(), text: text.into(), kind, choices: Vec::new() }
}

fn server(test: &Fixture) -> (Project, Form) {
	let mut server = test.project();
	let page = server.add_form("Cases").unwrap().pages[0].page_id;
	let mut grid = FieldDef::new(GRID, GRID, FieldType::Grid);
	let mut drug = column("Drug", "Medicine", FieldType::LegalValues);
	drug.choices = vec!["Amoxicillin".into(), "Penicillin".into()];
	grid.grid = vec![
		drug,
		column("Dose", "Dose", FieldType::Number),
		column("Day", "Date", FieldType::Date),
		column("Taken", "Taken", FieldType::YesNo),
		column("Note", "Note", FieldType::Text),
	];
	server.add_field("Cases", page, &grid).unwrap();
	let form = server.form("Cases").unwrap();
	(server, form)
}

fn copy(test: &Fixture, server: &Project, form: &str, choice: LocalCopy) -> Project {
	server.take_local_copy(form, &test.dir.join(format!("{}.db", new_guid())), choice).unwrap()
}

fn send(test: &Fixture, clinic: &Project) -> SendCounts {
	let preview = ready(clinic.preview_send(None));
	ready(clinic.send_offline(&preview, None, &test.dir.join(format!("{}.db", new_guid()))))
}

fn save(project: &mut Project, form: &Form, id: &str, rows: &[&[&str]]) {
	let rows: Vec<Vec<_>> =
		rows.iter().map(|row| row.iter().map(|cell| cell.to_string()).collect()).collect();
	project.save_grid(form, GRID, id, &rows).unwrap();
}

fn read(project: &Project, form: &Form, id: &str) -> Vec<log::GridRow> {
	log::read_selected(&project.db, form, std::iter::once(id.to_owned()), false).unwrap()[id]
		.grids
		.get(GRID)
		.cloned()
		.unwrap_or_default()
}

#[test]
fn a_linked_grid_round_trips_with_a_blank_row_and_a_lost_reply() {
	let Some(test) = Fixture::new() else { return };
	let (mut server, form) = server(&test);
	server.add_form("Families").unwrap();
	link(&mut server, "Families", "Cases");
	let mut clinic = copy(&test, &server, "Families", LocalCopy::FormOnly);
	let parent = clinic.save(&clinic.form("Families").unwrap(), None, &[]).unwrap();
	let local = clinic.form("Cases").unwrap();
	let id = clinic.save(&local, None, &[]).unwrap();
	clinic.set_parent(&local, &id, &parent).unwrap();
	save(
		&mut clinic,
		&local,
		&id,
		&[
			&["Amoxicillin", "0.1", "2026-06-02", "Yes", NOTE],
			&["Penicillin"],
			&["", "1200000000000001", "2026-06-03", "No", ""],
		],
	);
	let table = q(&grid_table(&local, local.pages[0].page_id, GRID));
	clinic.db
		.exec(&format!("UPDATE {table} SET Drug = NULL WHERE Drug = 'Penicillin'"), &[])
		.unwrap();
	let expected = read(&clinic, &local, &id);
	assert_eq!(expected.len(), 3);
	assert!(expected[1].cells.is_empty());
	assert_eq!(expected[0].cells["Dose"], Val::Real(0.1));
	assert_eq!(expected[2].cells["Dose"], Val::Real(1200000000000001.0));
	assert_eq!(expected[0].cells["Note"], Val::from(NOTE));
	assert_eq!(expected[0].cells["Day"], Val::from("2026-06-02"));
	assert_eq!(expected[0].cells["Taken"], Val::Int(1));
	assert_eq!(expected[2].cells["Taken"], Val::Int(0));
	assert!(!expected[2].cells.contains_key("Note"));
	assert_eq!(server.children("Cases", &parent).unwrap(), 0);
	let preview = ready(clinic.preview_send(None));
	assert_eq!(preview.counts().new, 2);
	let lost = clinic.send_with_commit(&preview, None, &test.dir.join("lost.db"), |tx| {
		tx.commit()?;
		Err(DataError::ServerNotReachable)
	});
	assert!(matches!(lost, Err(DataError::ServerNotReachable)));
	assert_eq!(send(&test, &clinic).already_received, 2);
	assert_eq!(send(&test, &clinic), SendCounts::default());
	assert_eq!(server.children("Cases", &parent).unwrap(), 1);
	assert_eq!(read(&server, &form, &id), expected);
	let mut full = copy(&test, &server, "Cases", LocalCopy::FormAndRecords);
	let local = full.form("Cases").unwrap();
	assert_eq!(read(&full, &local, &id), expected);
	let mut shown = full.grid_rows_with_ids(&local, GRID, &id).unwrap();
	full.save_grid(&local, GRID, &id, &shown).unwrap();
	assert_eq!(full.offline_status().unwrap().pending, 0);
	shown[0][1] = "0.2".into();
	full.save_grid(&local, GRID, &id, &shown).unwrap();
	assert_eq!(full.offline_status().unwrap().pending, 1);
	assert_eq!(send(&test, &full).changed, 1);
	assert_eq!(read(&server, &form, &id), read(&full, &local, &id));
}

#[test]
fn removing_the_last_row_keeps_the_bases_deleted_rows() {
	let Some(test) = Fixture::new() else { return };
	let (mut server, form) = server(&test);
	let id = server.save(&form, None, &[]).unwrap();
	save(&mut server, &form, &id, &[&["Amoxicillin"], &["Penicillin"]]);
	let table = q(&grid_table(&form, form.pages[0].page_id, GRID));
	server.db
		.exec(
			&format!("UPDATE {table} SET RECSTATUS = 0 WHERE \"Drug\" = 'Penicillin'"),
			&[],
		)
		.unwrap();
	let mut clinic = copy(&test, &server, "Cases", LocalCopy::FormAndRecords);
	let local = clinic.form("Cases").unwrap();
	assert_eq!(read(&clinic, &local, &id).len(), 1);
	save(&mut clinic, &local, &id, &[]);
	assert_eq!(send(&test, &clinic).changed, 1);
	assert!(read(&server, &form, &id).is_empty());
	assert_eq!(
		server.db.rows(&format!("SELECT \"Drug\", RECSTATUS FROM {table}"), &[]).unwrap(),
		[vals!["Penicillin", 0i64].to_vec()]
	);
}

#[test]
fn the_clinic_takes_over_both_grid_decisions() {
	let Some(test) = Fixture::new() else { return };
	let (mut server, form) = server(&test);
	let id = server.save(&form, None, &[]).unwrap();
	save(&mut server, &form, &id, &[&["Amoxicillin", "100"]]);
	for choose_clinic in [false, true] {
		let mut clinic = copy(&test, &server, "Cases", LocalCopy::FormAndRecords);
		let local = clinic.form("Cases").unwrap();
		save(&mut clinic, &local, &id, &[&["Amoxicillin", "500"]]);
		save(&mut server, &form, &id, &[&["Penicillin", "200"]]);
		assert_eq!(send(&test, &clinic).conflicts, 1);
		let reports = server.conflicts().unwrap();
		assert_eq!(reports.len(), 1);
		assert!(reports[0].fields().contains(&(
			GRID,
			Some("1. Medicine: Penicillin; Dose: 200".into()),
			Some("1. Medicine: Amoxicillin; Dose: 500".into()),
		)));
		server.resolve_conflict(&reports[0], choose_clinic).unwrap();
		assert_eq!(send(&test, &clinic).already_received, 1);
		assert_eq!(clinic.offline_status().unwrap().pending, 0);
		assert_eq!(read(&clinic, &local, &id), read(&server, &form, &id));
		assert_eq!(
			read(&server, &form, &id)[0].cells["Dose"],
			Val::Real(if choose_clinic { 500.0 } else { 200.0 })
		);
		// Give the next copy a common starting point distinct from either edit.
		save(&mut server, &form, &id, &[&["Amoxicillin", "100"]]);
	}
}

#[test]
fn a_form_update_fits_pending_grid_cells_by_name() {
	let Some(test) = Fixture::new() else { return };
	let (mut server, form) = server(&test);
	let mut clinic = copy(&test, &server, "Cases", LocalCopy::FormOnly);
	let id = clinic.save(&form, None, &[]).unwrap();
	save(&mut clinic, &form, &id, &[&["Amoxicillin", "500"]]);
	let expected = read(&clinic, &form, &id);
	let field = form.field(GRID).unwrap();
	let mut grid = field.def.clone();
	grid.grid.swap(0, 1);
	grid.grid[4].kind = FieldType::Number;
	grid.grid.push(column("Units", "Units", FieldType::Text));
	server.update_field(&form, field.field_id, &grid).unwrap();
	assert!(ready(clinic.update_offline_form(None, &test.dir.join("compatible.db"))));
	let local = clinic.form("Cases").unwrap();
	assert_eq!(local.field(GRID).unwrap().def.grid, grid.grid);
	assert_eq!(read(&clinic, &local, &id), expected);
	assert_eq!(clinic.offline_status().unwrap().pending, 1);
	let updated = server.form("Cases").unwrap();
	grid.grid[0].kind = FieldType::Text;
	server.update_field(&updated, field.field_id, &grid).unwrap();
	assert_eq!(
		clinic.update_offline_form(None, &test.dir.join("retyped.db")).unwrap(),
		SendOutcome::IncompatibleForm("Medicines.Dose".into())
	);
	let updated = server.form("Cases").unwrap();
	grid.grid.remove(0);
	server.update_field(&updated, field.field_id, &grid).unwrap();
	assert_eq!(
		clinic.update_offline_form(None, &test.dir.join("refused.db")).unwrap(),
		SendOutcome::IncompatibleForm("Medicines.Dose".into())
	);
	assert_eq!(read(&clinic, &local, &id), expected);
}

#[test]
fn a_missing_grid_table_is_named() {
	let Some(test) = Fixture::new() else { return };
	let (server, form) = server(&test);
	let table = q(&grid_table(&form, form.pages[0].page_id, GRID));
	server.db.batch(&format!("DROP TABLE {table}")).unwrap();
	let result =
		server.take_local_copy("Cases", &test.dir.join("missing.db"), LocalCopy::FormOnly);
	assert!(matches!(result, Err(DataError::GridTableMissing(name)) if name == GRID));
}

#[test]
fn a_log_from_before_grids_still_decodes() {
	let old = Val::from(r#"{"status":1,"saved_at":null,"fkey":null,"answers":{}}"#);
	let record = log::decode(&old).unwrap().unwrap();
	assert!(record.grids.is_empty());
	assert_eq!(Val::from(encode(&record).unwrap()), old);
}

#[test]
fn a_grid_column_gone_since_leaves_the_base_a_way_to_decide() {
	let Some(test) = Fixture::new() else { return };
	let (mut server, form) = server(&test);
	let id = server.save(&form, None, &[]).unwrap();
	save(&mut server, &form, &id, &[&["Amoxicillin"]]);
	let mut clinic = copy(&test, &server, "Cases", LocalCopy::FormAndRecords);
	let local = clinic.form("Cases").unwrap();
	save(&mut clinic, &local, &id, &[&["Amoxicillin", "500"]]);
	save(&mut server, &form, &id, &[&["Penicillin"]]);
	assert_eq!(send(&test, &clinic).conflicts, 1);
	let field = form.field(GRID).unwrap();
	let mut grid = field.def.clone();
	grid.grid.remove(1);
	server.update_field(&form, field.field_id, &grid).unwrap();
	let report = server.conflicts().unwrap().remove(0);
	let refused = server.resolve_conflict(&report, true).unwrap_err();
	assert!(refused.to_string().contains("Medicines.Dose"), "{refused}");
	server.resolve_conflict(&report, false).unwrap();
	assert_eq!(server.conflict_count().unwrap(), 0);
}

#[test]
fn saving_a_grid_question_unchanged_keeps_the_copies_valid() {
	let Some(test) = Fixture::new() else { return };
	let (mut server, form) = server(&test);
	let mut clinic = copy(&test, &server, "Cases", LocalCopy::FormOnly);
	let field = form.field(GRID).unwrap();
	server.update_field(&form, field.field_id, &field.def).unwrap();
	clinic.save(&form, None, &[]).unwrap();
	assert_eq!(send(&test, &clinic).new, 1);
}
