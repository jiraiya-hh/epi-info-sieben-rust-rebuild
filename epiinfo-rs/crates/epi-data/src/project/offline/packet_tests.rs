//! Records that travel in files: lost, late and repeated ones, receipts,
//! and what the base decides.

use super::packet::attempts;
use super::*;
use crate::project::{FieldDef, FieldValue};
use std::path::PathBuf;
use tempfile::TempDir;

pub(super) fn base(dir: &TempDir) -> Project {
	let mut base = Project::create(&dir.path().join("base.db"), "Base").unwrap();
	let page = base.add_form("Cases").unwrap().pages[0].page_id;
	for name in ["Answer", "Village"] {
		let field = FieldDef::new(name, name, FieldType::Text);
		base.add_field("Cases", page, &field).unwrap();
	}
	base
}

pub(super) fn copy(base: &Project, dir: &TempDir, place: &str) -> Project {
	let path = dir.path().join(format!("{place}.db"));
	base.save_form_file("Cases", &path).unwrap();
	let copy = Project::open(&path).unwrap();
	copy.name_copy(place).unwrap();
	copy
}

pub(super) fn save(project: &mut Project, id: Option<&str>, text: &str) -> String {
	let form = project.form("Cases").unwrap();
	let values = [("Answer".to_string(), FieldValue::Text(text.into()))];
	project.save(&form, id, &values).unwrap()
}

pub(super) fn answer(project: &Project, form: &str, id: &str) -> String {
	let form = project.form(form).unwrap();
	let values = project.load(&form, id).unwrap();
	let value = values.into_iter().find(|(name, _)| name == "Answer").unwrap().1;
	match value {
		FieldValue::Text(text) => text,
		other => panic!("{other:?}"),
	}
}

pub(super) fn file(copy: &Project) -> Vec<u8> {
	// a name only: Windows replaces no file that is still open
	let to = tempfile::NamedTempFile::new().unwrap().into_temp_path();
	copy.make_records_file(&to).unwrap().expect("something to send");
	std::fs::read(&to).unwrap()
}

fn open(base: &Project, file: &[u8]) -> Result<RecordsFile, DataError> {
	match base.open_locked_file(file)? {
		Opened::Records(records) => Ok(*records),
		Opened::Phone(_) => panic!("a phone's file"),
	}
}

/// Open and add, as the base does with two clicks.
pub(super) fn add(base: &Project, file: &[u8]) -> Result<(SendCounts, Vec<u8>), DataError> {
	let records = open(base, file)?;
	let preview = base.preview_records_file(&records)?;
	let receipt = base.take_records_file(&records, &preview)?.expect("nothing changed");
	Ok((preview.counts, receipt))
}

pub(super) fn new(count: usize) -> SendCounts {
	SendCounts { new: count, ..Default::default() }
}

pub(super) fn why<T>(result: Result<T, DataError>) -> String {
	result.err().expect("it must be refused").to_string()
}

fn backup(dir: &TempDir) -> PathBuf {
	dir.path().join(format!("{}.db", new_guid()))
}

#[test]
fn records_go_in_a_file_and_the_receipt_settles_them() {
	let dir = TempDir::new().unwrap();
	let base = base(&dir);
	let mut north = copy(&base, &dir, "North");
	let id = save(&mut north, None, "မြန်မာ");
	let sent = file(&north);
	assert_eq!(north.offline_status().unwrap().pending, 1, "sent is not received");

	let (counts, receipt) = add(&base, &sent).unwrap();
	assert_eq!(counts, new(1));
	assert_eq!(answer(&base, "Cases", &id), "မြန်မာ");
	assert_eq!(north.take_receipt(&receipt).unwrap(), 1);
	assert_eq!(north.offline_status().unwrap().pending, 0);
	let nowhere = dir.path().join("none.sieben");
	assert!(north.make_records_file(&nowhere).unwrap().is_none() && !nowhere.exists());

	// a later change is a change, not a new record
	save(&mut north, Some(&id), "two");
	let (counts, receipt) = add(&base, &file(&north)).unwrap();
	assert_eq!(counts, SendCounts { changed: 1, ..Default::default() });
	north.take_receipt(&receipt).unwrap();
	assert_eq!(answer(&base, "Cases", &id), "two");
	assert_eq!(north.offline_status().unwrap().pending, 0);
}

#[test]
fn lost_late_and_repeated_files_do_no_harm() {
	let dir = TempDir::new().unwrap();
	let base = base(&dir);
	let mut north = copy(&base, &dir, "North");
	let a = save(&mut north, None, "a1");
	let first = file(&north);
	save(&mut north, Some(&a), "a2");
	let b = save(&mut north, None, "b1");
	let second = file(&north);

	// the first was lost: the second has everything
	assert_eq!(add(&base, &second).unwrap().0, new(2));
	assert_eq!(answer(&base, "Cases", &a), "a2");
	// opened again
	let (counts, late_receipt) = add(&base, &second).unwrap();
	assert_eq!(counts, SendCounts { already_received: 2, ..Default::default() });
	// and the first turns up after all
	assert!(why(add(&base, &first)).contains("older file"));
	assert_eq!(answer(&base, "Cases", &a), "a2");

	// no receipt came yet, and work goes on
	save(&mut north, Some(&b), "b2");
	let third = file(&north);
	north.take_receipt(&late_receipt).unwrap();
	assert_eq!(north.offline_status().unwrap().pending, 1, "b2 still waits");
	let (counts, receipt) = add(&base, &third).unwrap();
	assert_eq!((counts.changed, counts.already_received, counts.conflicts), (1, 1, 0));
	assert_eq!(north.take_receipt(&receipt).unwrap(), 2);
	assert_eq!(north.offline_status().unwrap().pending, 0);
	assert!(why(north.take_receipt(&late_receipt)).contains("newer receipt"));
	assert_eq!(answer(&base, "Cases", &b), "b2");
}

/// Several files taken in one after the other, with no receipt at all.
#[test]
fn a_base_that_sends_no_receipts_still_gets_everything() {
	let dir = TempDir::new().unwrap();
	let base = base(&dir);
	let mut north = copy(&base, &dir, "North");
	let id = save(&mut north, None, "1");
	add(&base, &file(&north)).unwrap();
	for text in ["2", "3", "2"] {
		save(&mut north, Some(&id), text);
		let (counts, _) = add(&base, &file(&north)).unwrap();
		assert_eq!(counts, SendCounts { changed: 1, ..Default::default() });
		assert_eq!(answer(&base, "Cases", &id), text);
	}
}

#[test]
fn both_changed_it_and_the_base_decides() {
	let dir = TempDir::new().unwrap();
	let mut base = base(&dir);
	let mut north = copy(&base, &dir, "North");
	let id = save(&mut north, None, "one");
	north.take_receipt(&add(&base, &file(&north)).unwrap().1).unwrap();
	for use_clinic in [false, true] {
		let here = format!("at the base, {use_clinic}");
		save(&mut base, Some(&id), &here);
		let there = format!("at north, {use_clinic}");
		save(&mut north, Some(&id), &there);
		let (counts, receipt) = add(&base, &file(&north)).unwrap();
		assert_eq!(counts.conflicts, 1);
		assert_eq!(answer(&base, "Cases", &id), here);
		assert_eq!(north.take_receipt(&receipt).unwrap(), 0);
		assert_eq!(north.offline_status().unwrap().needs_check, 1);

		let conflicts = base.conflicts().unwrap();
		base.resolve_conflict(&conflicts[0], use_clinic).unwrap();
		let (counts, receipt) = add(&base, &file(&north)).unwrap();
		assert_eq!(counts.already_received, 1);
		north.take_receipt(&receipt).unwrap();
		let expected = if use_clinic { there } else { here };
		assert_eq!(answer(&north, "Cases", &id), expected);
		assert_eq!(answer(&base, "Cases", &id), expected);
		let status = north.offline_status().unwrap();
		assert_eq!((status.pending, status.needs_check), (0, 0));
	}
}

#[test]
fn only_the_right_project_opens_a_file() {
	let (dir, other_dir) = (TempDir::new().unwrap(), TempDir::new().unwrap());
	let (base, other) = (base(&dir), base(&other_dir));
	let mut north = copy(&base, &dir, "North");
	let mut south = copy(&base, &dir, "South");
	copy(&other, &other_dir, "Else");
	save(&mut north, None, "secret words");
	save(&mut south, None, "s");
	let sent = file(&north);
	let shown = String::from_utf8_lossy(&sent);
	assert!(!shown.contains("secret") && !shown.contains("North"));
	assert!(why(add(&other, &sent)).contains("another project"));
	let mut damaged = sent.clone();
	*damaged.last_mut().unwrap() ^= 1;
	assert!(why(add(&base, &damaged)).contains("damaged"));
	// the copy itself cannot open what it locked, nor another's receipt
	assert!(north.take_receipt(&sent).is_err());
	let (_, receipt) = add(&base, &sent).unwrap();
	assert!(south.take_receipt(&receipt).is_err());
	// what the others get does not open anything
	let key = base.db.value("SELECT Value FROM SiebenSettings WHERE Name = 'FileKey'", &[]);
	let key = key.unwrap().text().unwrap();
	let given = std::fs::read(dir.path().join("South.db")).unwrap();
	assert!(!given.windows(key.len()).any(|part| part == key.as_bytes()));
}

/// Someone who has the form file pretends to be a copy the base knows.
#[test]
fn a_copy_is_known_by_its_word() {
	let dir = TempDir::new().unwrap();
	let base = base(&dir);
	let mut north = copy(&base, &dir, "North");
	save(&mut north, None, "a");
	let records = open(&base, &file(&north)).unwrap();
	assert!(base.preview_records_file(&records).unwrap().first);
	add(&base, &file(&north)).unwrap();
	let records = open(&base, &file(&north)).unwrap();
	assert!(!base.preview_records_file(&records).unwrap().first);

	let mut false_north = copy(&base, &dir, "False");
	save(&mut false_north, None, "b");
	let id = north.offline_source().unwrap().unwrap().copy_id;
	let sql = "UPDATE SiebenOfflineSource SET CopyId = ?1";
	false_north.db.exec(sql, &vals![id]).unwrap();
	assert!(why(add(&base, &file(&false_north))).contains("does not come from"));
}

/// One form file for everyone, as the base sends it.
#[test]
fn copies_of_one_form_file_have_keys_of_their_own() {
	let dir = TempDir::new().unwrap();
	let base = base(&dir);
	let given = dir.path().join("given.db");
	base.save_form_file("Cases", &given).unwrap();
	let mut copies = ["North", "South"].map(|place| {
		let path = dir.path().join(format!("own {place}.db"));
		std::fs::copy(&given, &path).unwrap();
		let copy = Project::open(&path).unwrap();
		copy.name_copy(place).unwrap();
		copy
	});
	let mut receipts = Vec::new();
	for copy in &mut copies {
		save(copy, None, "x");
		let (counts, receipt) = add(&base, &file(copy)).unwrap();
		assert_eq!(counts, new(1));
		receipts.push(receipt);
	}
	let keys = copies.each_ref().map(|copy| {
		copy.db.row("SELECT Own, Word FROM SiebenFileWay", &[]).unwrap().unwrap()
	});
	assert!(keys[0][0] != keys[1][0] && keys[0][1] != keys[1][1]);
	// not even the form file itself opens a receipt
	assert!(Project::open(&given).unwrap().take_receipt(&receipts[0]).is_err());
	assert!(copies[1].take_receipt(&receipts[0]).is_err());
	copies[0].take_receipt(&receipts[0]).unwrap();
	assert_eq!(copies[0].offline_status().unwrap().pending, 0);
}

/// The base was put back from an old backup: what it had confirmed since is
/// brought in from the others' own project files.
#[test]
fn a_restored_base_gets_confirmed_records_from_the_others_files() {
	let dir = TempDir::new().unwrap();
	let base = base(&dir);
	let mut north = copy(&base, &dir, "North");
	let old = dir.path().join("old.db");
	base.backup_to(&old).unwrap();
	let id = save(&mut north, None, "1");
	north.take_receipt(&add(&base, &file(&north)).unwrap().1).unwrap();
	let again = Project::open(&old).unwrap();
	again.merge_from(&north).unwrap();
	assert_eq!(answer(&again, "Cases", &id), "1");
	save(&mut north, Some(&id), "2");
	let (counts, _) = add(&again, &file(&north)).unwrap();
	assert_eq!(counts.new + counts.changed + counts.conflicts, 1);
}

/// The base changed between looking and adding.
#[test]
fn nothing_is_added_that_was_not_shown() {
	let dir = TempDir::new().unwrap();
	let mut base = base(&dir);
	let mut north = copy(&base, &dir, "North");
	let id = save(&mut north, None, "a");
	add(&base, &file(&north)).unwrap();
	save(&mut north, Some(&id), "b");
	let records = open(&base, &file(&north)).unwrap();
	let preview = base.preview_records_file(&records).unwrap();
	save(&mut base, Some(&id), "c");
	assert!(base.take_records_file(&records, &preview).unwrap().is_none());
	assert_eq!(answer(&base, "Cases", &id), "c");
}

#[test]
fn files_and_the_line_go_together() {
	let dir = TempDir::new().unwrap();
	let base = base(&dir);
	let asking = |q: &[u8]| Ok(base.answer(q).0);
	let taken = Taken { form: "Cases", place: "North", line: "words" };
	let mut north = take_form(&asking, &taken, &dir.path().join("n.db")).unwrap();
	let id = save(&mut north, None, "1");
	let old = file(&north);
	let line = |north: &Project| {
		let preview = super::tests::ready(north.preview_by_asking(&asking));
		let counts = preview.counts();
		super::tests::ready(north.send_by_asking(&preview, &asking, &backup(&dir)));
		counts
	};
	// in a file that nobody opened, then by the line
	assert_eq!(line(&north), new(1));
	assert_eq!(north.offline_status().unwrap().pending, 0);
	// in a file that was opened, without a receipt, then by the line
	save(&mut north, Some(&id), "2");
	add(&base, &file(&north)).unwrap();
	assert_eq!(line(&north), SendCounts { already_received: 1, ..Default::default() });
	save(&mut north, Some(&id), "3");
	assert_eq!(line(&north), SendCounts { changed: 1, ..Default::default() });
	assert_eq!(north.offline_status().unwrap().pending, 0);
	assert!(why(add(&base, &old)).contains("older file"));
	assert_eq!(answer(&base, "Cases", &id), "3");
}

fn add_question(base: &mut Project, name: &str) {
	let page = base.form("Cases").unwrap().pages[0].page_id;
	base.add_field("Cases", page, &FieldDef::new(name, name, FieldType::Text)).unwrap();
}

/// The base has a newer form than the field: the records still go together.
#[test]
fn records_of_an_older_form_are_combined() {
	let dir = TempDir::new().unwrap();
	let mut base = base(&dir);
	let mut north = copy(&base, &dir, "North");
	let id = save(&mut north, None, "1");
	add(&base, &file(&north)).unwrap();
	add_question(&mut base, "More");
	save(&mut north, Some(&id), "2");
	let late = save(&mut north, None, "late");
	let sent = file(&north);
	let records = open(&base, &sent).unwrap();
	assert!(base.preview_records_file(&records).unwrap().older_form);
	let (counts, receipt) = add(&base, &sent).unwrap();
	assert_eq!(counts, SendCounts { new: 1, changed: 1, ..Default::default() });
	assert_eq!(answer(&base, "Cases", &id), "2");
	assert_eq!(answer(&base, "Cases", &late), "late");
	north.take_receipt(&receipt).unwrap();
	assert_eq!(north.offline_status().unwrap().pending, 0);

	// the base answered the new question: a change from the field must not
	// empty it, so the base decides
	let form = base.form("Cases").unwrap();
	base.save(&form, Some(&id), &[("More".into(), FieldValue::Text("kept".into()))]).unwrap();
	save(&mut north, Some(&id), "3");
	let (counts, receipt) = add(&base, &file(&north)).unwrap();
	assert_eq!((counts.changed, counts.conflicts), (0, 1));
	north.take_receipt(&receipt).unwrap();
	base.resolve_conflict(&base.conflicts().unwrap()[0], false).unwrap();
	// the decision has an answer the old form cannot hold: it waits
	north.take_receipt(&add(&base, &file(&north)).unwrap().1).unwrap();
	assert_eq!(answer(&north, "Cases", &id), "3");
	assert_eq!(north.offline_status().unwrap().needs_check, 1);
}

#[test]
fn a_decision_goes_back_to_an_older_form() {
	let dir = TempDir::new().unwrap();
	let mut base = base(&dir);
	let mut north = copy(&base, &dir, "North");
	let id = save(&mut north, None, "1");
	north.take_receipt(&add(&base, &file(&north)).unwrap().1).unwrap();
	add_question(&mut base, "More");
	save(&mut base, Some(&id), "base");
	save(&mut north, Some(&id), "north");
	assert_eq!(add(&base, &file(&north)).unwrap().0.conflicts, 1);
	base.resolve_conflict(&base.conflicts().unwrap()[0], false).unwrap();
	north.take_receipt(&add(&base, &file(&north)).unwrap().1).unwrap();
	assert_eq!(answer(&north, "Cases", &id), "base");
	assert_eq!(north.offline_status().unwrap().pending, 0);
}

/// A question with answers in the field was removed at the base.
#[test]
fn an_answer_without_a_place_is_named_and_nothing_is_added() {
	let dir = TempDir::new().unwrap();
	let mut base = base(&dir);
	let mut north = copy(&base, &dir, "North");
	save(&mut north, None, "answered");
	let sent = file(&north);
	let village =
		|base: &Project| base.form("Cases").unwrap().field("Village").unwrap().field_id;
	// one that nobody answered is no loss
	let id = village(&base);
	base.delete_field(&base.form("Cases").unwrap(), id).unwrap();
	let records = open(&base, &sent).unwrap();
	assert_eq!(base.preview_records_file(&records).unwrap().counts, new(1));
	let id = base.form("Cases").unwrap().field("Answer").unwrap().field_id;
	base.delete_field(&base.form("Cases").unwrap(), id).unwrap();
	assert!(why(add(&base, &sent)).contains("no place in it now: Answer"));
	assert!(base.records(&base.form("Cases").unwrap()).unwrap().is_empty());
}

#[test]
fn a_new_form_file_brings_the_new_form() {
	let dir = TempDir::new().unwrap();
	let mut base = base(&dir);
	let mut north = copy(&base, &dir, "North");
	let id = save(&mut north, None, "1");
	add(&base, &file(&north)).unwrap();
	add_question(&mut base, "More");
	save(&mut north, Some(&id), "2");

	let form = dir.path().join("form2.db");
	base.save_form_file("Cases", &form).unwrap();
	let updated = north.update_from_form_file(&form, &backup(&dir)).unwrap();
	assert_eq!(updated, SendOutcome::Ready(true));
	let (counts, receipt) = add(&base, &file(&north)).unwrap();
	assert_eq!(counts, SendCounts { changed: 1, ..Default::default() }, "no conflict");
	north.take_receipt(&receipt).unwrap();
	assert_eq!(north.offline_status().unwrap().pending, 0);

	// a copy that never had this base's lock does not take one from a file
	north.db.batch("DROP TABLE SiebenFileWay").unwrap();
	assert!(north.update_from_form_file(&form, &backup(&dir)).is_err());

	let north = copy(&base, &dir, "South");
	let other_dir = TempDir::new().unwrap();
	let other = other_dir.path().join("f.db");
	self::base(&other_dir).save_form_file("Cases", &other).unwrap();
	assert!(why(north.update_from_form_file(&other, &backup(&dir))).contains("another project"));
}

/// A copy was put back from a backup and answered anew in the same second:
/// the receipt for the other answer must not settle this one.
#[test]
fn a_receipt_is_for_the_very_answers_that_were_sent() {
	let dir = TempDir::new().unwrap();
	let base = base(&dir);
	let mut north = copy(&base, &dir, "North");
	let id = save(&mut north, None, "Unknown");
	north.take_receipt(&add(&base, &file(&north)).unwrap().1).unwrap();
	let old = dir.path().join("old.db");
	north.backup_to(&old).unwrap();
	save(&mut north, Some(&id), "Yes");
	let (_, receipt) = add(&base, &file(&north)).unwrap();
	let made = north.db.value("SELECT Made FROM SiebenFileWay", &[]).unwrap();

	let mut again = Project::open(&old).unwrap();
	save(&mut again, Some(&id), "No");
	file(&again);
	let as_before = "UPDATE SiebenFileWay SET Made = ?1";
	again.db.exec(as_before, std::slice::from_ref(&made)).unwrap();
	let mut version = attempts(&again.db).unwrap().remove(&id).unwrap().remove(0);
	version.saved_at = made.text();
	let same_time = "UPDATE SiebenFileAttempts SET SavedAt = ?1, Answers = ?2";
	let text = encode(&version).unwrap();
	again.db.exec(same_time, &vals![made.text(), text]).unwrap();
	again.take_receipt(&receipt).unwrap();
	assert_eq!(again.offline_status().unwrap().pending, 1, "No is not at the base");
}

/// A file of the first version, made on 2026-12-26 with made-up answers, and
/// the base it was for. Every later program must open it, also after the
/// form here has changed.
#[test]
fn a_file_of_the_first_version_is_still_read() {
	let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/file-v1");
	let dir = TempDir::new().unwrap();
	let own = dir.path().join("base.db");
	std::fs::copy(data.join("base.db"), &own).unwrap();
	let mut base = Project::open(&own).unwrap();
	let sent = std::fs::read(data.join("records.sieben")).unwrap();
	add_question(&mut base, "Later");
	assert_eq!(add(&base, &sent).unwrap().0, new(2));
}

/// Makes the files for the test above; for a new version only.
#[test]
#[ignore = "writes files into the repository"]
fn make_the_files_of_this_version() {
	let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/file-v1");
	let dir = TempDir::new().unwrap();
	let base = base(&dir);
	let mut north = copy(&base, &dir, "North");
	save(&mut north, None, "one");
	save(&mut north, None, "two");
	std::fs::create_dir_all(&data).unwrap();
	std::fs::write(data.join("records.sieben"), file(&north)).unwrap();
	base.db.batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE)").unwrap();
	drop(base);
	std::fs::copy(dir.path().join("base.db"), data.join("base.db")).unwrap();
}

/// Each receipt names all records that came from the phone, so one that is
/// lost does no harm; and nobody else is told of them.
#[test]
fn a_phones_receipt_names_all_its_records() {
	use epi_phone::locked;
	use epi_phone::packet::{PhoneFile, PhoneReceipt, VERSION};
	let dir = tempfile::tempdir().unwrap();
	let base = base(&dir);
	let key = locked::new_key();
	let phone = |sender: &str| PhoneFile {
		version: VERSION,
		form: "sieben_x_1".into(),
		sender: sender.into(),
		name: "North".into(),
		reply_to: locked::public(&key).unwrap(),
		records: Vec::new(),
	};
	let sent = phone("a").lock(&base.file_lock().unwrap()).unwrap();
	let Opened::Phone(file) = base.open_locked_file(&sent).unwrap() else { panic!() };
	assert!(!base.knows_phone("a").unwrap());
	base.phone_receipt(&file, &["1".into(), "2".into()]).unwrap();
	assert!(base.knows_phone("a").unwrap());
	let ids = |sender: &str, saved: &[String]| {
		let receipt = base.phone_receipt(&phone(sender), saved).unwrap();
		let mut ids = locked::unlock::<PhoneReceipt>(&receipt, &key).unwrap().ids;
		ids.sort();
		ids
	};
	assert_eq!(ids("a", &["2".into(), "3".into()]), ["1", "2", "3"]);
	assert_eq!(ids("b", &[]), Vec::<String>::new());
	let newer = PhoneFile { version: VERSION + 1, ..phone("a") };
	let newer = newer.lock(&base.file_lock().unwrap()).unwrap();
	let why = base.open_locked_file(&newer).err().unwrap().to_string();
	assert!(why.contains("newer"), "{why}");
}
