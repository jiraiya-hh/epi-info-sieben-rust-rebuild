//! A grid's rows stay the same rows, and stay whole, whatever happens around
//! them: other answers saved, packages sent again, columns renamed.

use epi_data::project::{
	FieldDef, FieldType, FieldValue, GridColumn, ImportRules, PackageChoice, Project,
};
use std::path::PathBuf;

fn dir(name: &str) -> PathBuf {
	let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("grid-rows").join(name);
	let _ = std::fs::remove_dir_all(&dir);
	std::fs::create_dir_all(&dir).unwrap();
	dir
}

fn column(name: &str, kind: FieldType) -> GridColumn {
	GridColumn { name: name.into(), text: name.into(), kind, choices: Vec::new() }
}

/// A form with a grid of medicines, as made at each place.
fn cases(path: &std::path::Path) -> Project {
	let mut project = Project::create(path, "Cases").unwrap();
	let page = project.add_form("Cases").unwrap().pages[0].page_id;
	project.add_field("Cases", page, &FieldDef::new("Note", "Note", FieldType::Text)).unwrap();
	let mut grid = FieldDef::new("Medicines", "Medicines", FieldType::Grid);
	grid.grid = vec![column("Drug", FieldType::Text), column("Dose", FieldType::Number)];
	project.add_field("Cases", page, &grid).unwrap();
	project
}

fn rows(cells: &[[&str; 2]]) -> Vec<Vec<String>> {
	cells.iter().map(|row| row.iter().map(|cell| cell.to_string()).collect()).collect()
}

fn save(project: &mut Project, id: Option<&str>, note: &str, cells: &[[&str; 2]]) -> String {
	let form = project.form("Cases").unwrap();
	let note = [("Note".to_string(), FieldValue::Text(note.into()))];
	let grids = [("Medicines".to_string(), rows(cells))];
	project.save_with_details(&form, id, &note, &grids, None).unwrap().0
}

fn stored(project: &Project, id: &str) -> Vec<Vec<String>> {
	project.grid_rows(&project.form("Cases").unwrap(), "Medicines", id).unwrap()
}

/// All records of the clinic as a package, taken in at the base.
fn send(clinic: &Project, base: &mut Project, backup: &std::path::Path) {
	let choice = PackageChoice { name: "Out", records: None, leave_out: &[] };
	let made = clinic.package_form(&clinic.form("Cases").unwrap(), &choice).unwrap();
	let rules = ImportRules { update_matches: true, append_new: true };
	let preview = base.preview_package("Cases", &made.forms[0], rules).unwrap();
	base.apply_package(&made.forms[0], rules, &preview, backup).unwrap();
}

#[test]
fn a_record_sent_again_keeps_one_set_of_rows() {
	let dir = dir("sent-again");
	let mut clinic = cases(&dir.join("clinic.db"));
	let mut base = cases(&dir.join("base.db"));
	let id = save(&mut clinic, None, "first", &[["A", "1"], ["B", "2"], ["C", "3"]]);
	send(&clinic, &mut base, &dir.join("backup-1.db"));
	assert_eq!(stored(&base, &id).len(), 3);
	// another answer changed, then one row, then one more row
	save(&mut clinic, Some(&id), "second", &[["A", "1"], ["B", "2"], ["C", "3"]]);
	send(&clinic, &mut base, &dir.join("backup-2.db"));
	assert_eq!(stored(&base, &id), rows(&[["A", "1"], ["B", "2"], ["C", "3"]]));
	let changed = [["A", "1"], ["B", "20"], ["C", "3"], ["D", "4"]];
	let form = clinic.form("Cases").unwrap();
	let mut grid = clinic.grid_rows_with_ids(&form, "Medicines", &id).unwrap();
	grid[1][1] = "20".into();
	grid.push(vec!["D".into(), "4".into(), String::new()]);
	clinic.save_grid(&form, "Medicines", &id, &grid).unwrap();
	send(&clinic, &mut base, &dir.join("backup-3.db"));
	assert_eq!(stored(&base, &id), rows(&changed));
}

#[test]
fn removing_and_editing_rows_survives_resending() {
	let dir = dir("remove-edit");
	let mut clinic = cases(&dir.join("clinic.db"));
	let mut base = cases(&dir.join("base.db"));
	let id = save(&mut clinic, None, "", &[["A", "1"], ["B", "2"]]);
	let form = clinic.form("Cases").unwrap();
	let mut grid = clinic.grid_rows_with_ids(&form, "Medicines", &id).unwrap();
	send(&clinic, &mut base, &dir.join("backup-1.db"));
	grid.remove(0);
	grid[0][1] = "20".into();
	clinic.save_grid(&form, "Medicines", &id, &grid).unwrap();
	send(&clinic, &mut base, &dir.join("backup-2.db"));
	// a package never takes a row away: A stays, and nothing of it is in B
	let there = base.grid_rows_with_ids(&form, "Medicines", &id).unwrap();
	assert_eq!(there[0][..2], ["A", "1"]);
	assert_eq!(there[1..], grid);
}

#[test]
fn unchanged_cells_and_inactive_rows_keep_their_stored_values() {
	use epi_data::{db::Db, vals};
	let path = dir("stored-cells").join("cases.db");
	let mut project = cases(&path);
	let id = save(&mut project, None, "", &[["A", "1"], ["B", "2"], ["C", "3"]]);
	let form = project.form("Cases").unwrap();
	let table = format!("Cases{}Medicines", form.pages[0].page_id);
	let db = Db::open(path.to_str().unwrap()).unwrap();
	let raw = " A\n\tB ";
	db.exec(&format!("UPDATE \"{table}\" SET Drug = ?1 WHERE Drug = 'A'"), &vals![raw])
		.unwrap();
	db.exec(&format!("UPDATE \"{table}\" SET RECSTATUS = 0 WHERE Drug = 'B'"), &[]).unwrap();
	db.exec(&format!("UPDATE \"{table}\" SET Drug = NULL, Dose = NULL WHERE Drug = 'C'"), &[])
		.unwrap();
	let mut grid = project.grid_rows_with_ids(&form, "Medicines", &id).unwrap();
	grid[0][0] = raw.replace(['\t', '\n'], " ");
	grid[0][1] = "10".into();
	project.save_grid(&form, "Medicines", &id, &grid).unwrap();
	assert_eq!(stored(&project, &id), rows(&[[raw, "10"], ["", ""]]));
	assert_eq!(
		db.value(&format!("SELECT Drug FROM \"{table}\" WHERE RECSTATUS = 0"), &[])
			.unwrap()
			.text()
			.as_deref(),
		Some("B")
	);
}

#[test]
fn a_column_with_answers_does_not_go_quietly() {
	let dir = dir("column");
	let mut project = cases(&dir.join("cases.db"));
	let id = save(&mut project, None, "first", &[["A", "1"]]);
	let form = project.form("Cases").unwrap();
	let field = form.field("Medicines").unwrap().clone();
	let mut without = field.def.clone();
	without.grid[1] = column("Amount", FieldType::Number);
	let refused = project.update_field(&form, field.field_id, &without);
	assert!(refused.unwrap_err().to_string().contains("Dose"));
	assert_eq!(stored(&project, &id), rows(&[["A", "1"]]));
}

#[test]
fn empty_columns_can_be_removed_added_and_retyped() {
	let mut project = cases(&dir("empty-columns").join("cases.db"));
	let id = save(&mut project, None, "first", &[["A", ""]]);
	let form = project.form("Cases").unwrap();
	let field = form.field("Medicines").unwrap();
	let mut changed = field.def.clone();
	changed.grid.pop();
	project.update_field(&form, field.field_id, &changed).unwrap();
	assert_eq!(stored(&project, &id), [vec!["A"]]);

	let form = project.form("Cases").unwrap();
	changed.grid.push(column("Amount", FieldType::Number));
	project.update_field(&form, field.field_id, &changed).unwrap();
	assert_eq!(stored(&project, &id), rows(&[["A", ""]]));

	let form = project.form("Cases").unwrap();
	changed.grid[1].kind = FieldType::Text;
	project.update_field(&form, field.field_id, &changed).unwrap();
	let form = project.form("Cases").unwrap();
	project.save_grid(&form, "Medicines", &id, &rows(&[["A", "012"]])).unwrap();
	assert_eq!(stored(&project, &id), rows(&[["A", "012"]]));
	changed.grid[1].kind = FieldType::Number;
	assert!(project
		.update_field(&form, field.field_id, &changed)
		.unwrap_err()
		.to_string()
		.contains("Amount"));
}

/// Older versions let a column go although it held answers. They stay in the
/// table when a record is saved, and the same heading brings them back.
#[test]
fn a_column_lost_earlier_can_be_brought_back() {
	use epi_data::db::Db;
	let path = dir("lost-column").join("cases.db");
	let mut project = cases(&path);
	let id = save(&mut project, None, "first", &[["A", "1"], ["B", "2"]]);
	let db = Db::open(path.to_str().unwrap()).unwrap();
	db.exec("DELETE FROM metaGridColumns WHERE Name = 'Dose'", &[]).unwrap();
	let form = project.form("Cases").unwrap();
	let mut grid = project.grid_rows_with_ids(&form, "Medicines", &id).unwrap();
	grid[0][0] = "C".into();
	project.save_grid(&form, "Medicines", &id, &grid).unwrap();
	let field = form.field("Medicines").unwrap();
	let mut def = field.def.clone();
	def.grid.push(column("Dose", FieldType::Number));
	project.update_field(&form, field.field_id, &def).unwrap();
	assert_eq!(stored(&project, &id), rows(&[["C", "1"], ["B", "2"]]));
}
