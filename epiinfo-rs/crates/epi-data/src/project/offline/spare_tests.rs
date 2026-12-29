//! The base computer is lost: a form file and the password make a new base.

use super::packet_tests::{add, answer, base, copy, file, new, save, why};
use super::*;
use tempfile::TempDir;

const WORDS: &str = "river candle mango seven boat";

#[test]
fn any_computer_can_be_the_base_with_a_form_file_and_the_password() {
	let dir = TempDir::new().unwrap();
	let at = |name: &str| dir.path().join(name);
	let mut old = base(&dir);
	old.add_form("Villages").unwrap();
	let identity = old.identity().unwrap().0;
	assert!(old.set_base_password("short").is_err());
	assert!(old.base_password_made().unwrap().is_none());
	old.set_base_password(WORDS).unwrap();
	assert!(old.base_password_made().unwrap().is_some());
	let mut north = copy(&old, &dir, "North");
	let mut south = copy(&old, &dir, "South");
	let first = save(&mut north, None, "one");
	let (_, receipt) = add(&old, &file(&north)).unwrap();
	north.take_receipt(&receipt).unwrap();
	drop(old);
	let second = save(&mut south, None, "two");
	let on_the_way = file(&south);

	let form_file = Project::open(&at("South.db")).unwrap();
	let spare = form_file.spare().unwrap().unwrap();
	assert!(why(new_base(&spare, "another password", &at("no.db"))).contains("password"));
	assert!(!at("no.db").exists());
	// as somebody reads it from paper
	let new_base = new_base(&spare, " River candle  mango SEVEN boat ", &at("new.db")).unwrap();
	assert_eq!(new_base.identity().unwrap().0, identity, "phones know it by this");
	assert_eq!(new_base.form_names().unwrap(), ["Cases", "Villages"]);
	assert!(new_base.offline_source().unwrap().is_none(), "a base, not a copy");
	assert!(new_base.records(&new_base.form("Cases").unwrap()).unwrap().is_empty());

	// a file that was made for the lost base opens, and is answered
	let (counts, receipt) = add(&new_base, &on_the_way).unwrap();
	assert_eq!(counts, new(1));
	assert_eq!(south.take_receipt(&receipt).unwrap(), 1);
	assert_eq!(answer(&new_base, "Cases", &second), "two");

	// what only the lost base had comes again
	assert_eq!(north.offline_status().unwrap().pending, 0);
	assert_eq!(north.send_all_again().unwrap(), 1);
	let (counts, receipt) = add(&new_base, &file(&north)).unwrap();
	assert_eq!(counts, new(1), "new here, not a conflict");
	assert_eq!(north.take_receipt(&receipt).unwrap(), 1);
	assert_eq!(north.offline_status().unwrap().pending, 0);
	assert_eq!(answer(&new_base, "Cases", &first), "one");

	// the new base gives the spare on
	assert!(copy(&new_base, &dir, "West").spare().unwrap().is_some());
}

/// The base was put back from a backup, or was never lost.
#[test]
fn sending_again_to_a_base_that_has_the_records_changes_nothing_there() {
	let dir = TempDir::new().unwrap();
	let base = base(&dir);
	let mut north = copy(&base, &dir, "North");
	let same = save(&mut north, None, "same");
	let edited = save(&mut north, None, "before");
	let (_, receipt) = add(&base, &file(&north)).unwrap();
	north.take_receipt(&receipt).unwrap();
	save(&mut north, Some(&edited), "after");

	assert_eq!(north.send_all_again().unwrap(), 2);
	assert_eq!(north.send_all_again().unwrap(), 2, "twice does no harm");
	let (counts, receipt) = add(&base, &file(&north)).unwrap();
	let expected = SendCounts { changed: 1, already_received: 1, ..Default::default() };
	assert_eq!(counts, expected);
	north.take_receipt(&receipt).unwrap();
	assert_eq!(north.offline_status().unwrap().pending, 0);
	assert_eq!(answer(&base, "Cases", &same), "same");
	assert_eq!(answer(&base, "Cases", &edited), "after");
}

#[test]
fn a_new_form_file_brings_the_spare_to_an_older_copy() {
	let dir = TempDir::new().unwrap();
	let base = base(&dir);
	let north = copy(&base, &dir, "North");
	assert!(north.spare().unwrap().is_none());
	base.set_base_password(WORDS).unwrap();
	let form_file = dir.path().join("again.db");
	base.save_form_file("Cases", &form_file).unwrap();
	north.update_from_form_file(&form_file, &dir.path().join("backup.db")).unwrap();
	assert!(north.spare().unwrap().is_some());
}
