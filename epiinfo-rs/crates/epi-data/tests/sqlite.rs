//! Builds a small database laid out like an Epi Info 7 project (a two-page
//! form plus its metadata) and reads it back.

use epi_data::sqlite::{list_forms, list_tables, read_form, read_table};
use epi_data::{ColumnData, Kind};
use rusqlite::Connection;
use std::path::PathBuf;

/// Each test gets its own file: tests run in parallel.
fn project(test: &str) -> PathBuf {
	let dir = std::env::temp_dir().join(format!("epi-data-test-{}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	let path = dir.join(format!("{test}.db"));
	let _ = std::fs::remove_file(&path);
	let c = Connection::open(&path).unwrap();
	c.execute_batch(
		"
        CREATE TABLE metaViews (ViewId INTEGER, Name TEXT);
        INSERT INTO metaViews VALUES (1, 'Survey');
        CREATE TABLE metaPages (PageId INTEGER, Name TEXT, Position INTEGER, ViewId INTEGER);
        INSERT INTO metaPages VALUES (2, 'Exposures', 1, 1), (1, 'Person', 0, 1);
        CREATE TABLE metaFields (FieldId INTEGER, Name TEXT, FieldTypeId INTEGER, PageId INTEGER,
                                 TabIndex REAL, ViewId INTEGER);
        INSERT INTO metaFields VALUES
            (1, 'UniqueKey', 23, NULL, 0, 1), (2, 'RECSTATUS', 22, NULL, 0, 1),
            (3, 'Title', 2, 1, 1, 1),          -- a label: no column
            (4, 'Sex', 17, 1, 3, 1),           -- legal values
            (5, 'Age', 5, 1, 2, 1),
            (6, 'Onset', 7, 1, 4, 1),
            (7, 'Ill', 11, 2, 1, 1),           -- Yes/No
            (8, 'Vanilla', 10, 2, 2, 1);       -- checkbox
        CREATE TABLE Survey (UniqueKey INTEGER, RECSTATUS INTEGER, GlobalRecordId TEXT);
        INSERT INTO Survey VALUES (1, 1, 'g1'), (2, 0, 'g2'), (3, 1, 'g3');
        CREATE TABLE Survey1 (GlobalRecordId TEXT, Age REAL, Sex TEXT, Onset TEXT);
        INSERT INTO Survey1 VALUES ('g3', 52, 'Male', NULL), ('g1', 11, 'Female', '1940-04-18 00:00:00'),
                                   ('g2', 99, 'Male', NULL);
        CREATE TABLE Survey2 (GlobalRecordId TEXT, Ill INTEGER, Vanilla INTEGER);
        INSERT INTO Survey2 VALUES ('g1', 1, -1), ('g3', 0, 0);
        ",
	)
	.unwrap();
	path
}

#[test]
fn reads_prompts_from_the_form_when_present() {
	let path = project("prompts");
	let connection = Connection::open(&path).unwrap();
	connection
		.execute_batch(
			"ALTER TABLE metaFields ADD COLUMN PromptText TEXT;
		 UPDATE metaFields SET PromptText = 'Date symptoms began' WHERE Name = 'Onset';",
		)
		.unwrap();
	let data = read_form(&path, "survey").unwrap();
	assert_eq!(data.column("onset").unwrap().prompt.as_deref(), Some("Date symptoms began"));
	assert_eq!(data.column("Age").unwrap().prompt, None);
}

#[test]
fn reads_an_epi_info_form() {
	let path = project("form");
	assert_eq!(list_forms(&path).unwrap(), ["Survey"]);
	let d = read_form(&path, "survey").unwrap();
	// Deleted record g2 is left out; rows follow UniqueKey.
	assert_eq!(d.rows(), 2);
	// Pages by position, fields by tab order; labels skipped.
	assert_eq!(d.names(), ["UniqueKey", "Age", "Sex", "Onset", "Ill", "Vanilla"]);
	assert_eq!(d.column("Age").unwrap().data, ColumnData::Number(vec![Some(11.0), Some(52.0)]));
	assert_eq!(d.column("Onset").unwrap().data.display(0).as_deref(), Some("1940-04-18"));
	assert!(d.column("Onset").unwrap().data.is_missing(1));
	assert_eq!(d.column("Ill").unwrap().data, ColumnData::YesNo(vec![Some(true), Some(false)]));
	assert_eq!(
		d.column("Vanilla").unwrap().data,
		ColumnData::YesNo(vec![Some(true), Some(false)])
	);
	assert_eq!(d.column("Sex").unwrap().data.kind(), Kind::Text);
}

#[test]
fn reads_any_table() {
	let path = project("table");
	assert!(list_tables(&path).unwrap().contains(&"Survey1".to_string()));
	let d = read_table(&path, "Survey1").unwrap();
	assert_eq!(d.rows(), 3);
	assert_eq!(d.column("Age").unwrap().data.kind(), Kind::Number);
	assert_eq!(d.column("Onset").unwrap().data.kind(), Kind::Date);
}

#[test]
fn unknown_form_is_a_clear_error() {
	let path = project("unknown");
	let e = read_form(&path, "Nope").unwrap_err().to_string();
	assert!(e.contains("no form called \"Nope\""), "{e}");
}
