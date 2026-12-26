//! A base that is a project file, and a copy that asks it. No server.

use super::tests::{answer, link, ready};
use super::*;
use crate::project::{FieldDef, FieldValue, GridColumn};
use crate::{Date, DateTime};
use tempfile::TempDir;

const LINE_WORDS: &str = "the way to the base";

/// Households open Members; a member has every kind of answer and a grid.
fn base(dir: &TempDir) -> Project {
	let mut base = Project::create(&dir.path().join("base.db"), "Base").unwrap();
	let page = base.add_form("Members").unwrap().pages[0].page_id;
	let kinds = [
		("Answer", FieldType::Text),
		("Notes", FieldType::Multiline),
		("Weight", FieldType::Number),
		("Born", FieldType::Date),
		("Seen", FieldType::DateTime),
		("Ill", FieldType::YesNo),
		("Agreed", FieldType::Checkbox),
	];
	for (name, kind) in kinds {
		base.add_field("Members", page, &FieldDef::new(name, name, kind)).unwrap();
	}
	let mut code = FieldDef::new("Code", "Code", FieldType::Text);
	code.unique = true;
	base.add_field("Members", page, &code).unwrap();
	let mut grid = FieldDef::new("Doses", "Doses", FieldType::Grid);
	let column = |name: &str, kind| GridColumn {
		name: name.into(),
		text: name.into(),
		kind,
		choices: Vec::new(),
	};
	grid.grid = vec![column("Drug", FieldType::Text), column("Mg", FieldType::Number)];
	base.add_field("Members", page, &grid).unwrap();
	base.add_form("Households").unwrap();
	link(&mut base, "Households", "Members");
	base
}

fn take(base: &Project, dir: &TempDir, place: &str) -> Project {
	let asking = |q: &[u8]| Ok(base.answer(q).0);
	let taken = Taken { form: "Households", place, line: LINE_WORDS };
	take_form(&asking, &taken, &dir.path().join(format!("{place}.db"))).unwrap()
}

fn backup(dir: &TempDir) -> std::path::PathBuf {
	dir.path().join(format!("{}.db", new_guid()))
}

fn try_send(base: &Project, dir: &TempDir, copy: &Project) -> Result<SendCounts, DataError> {
	let asking = |q: &[u8]| Ok(base.answer(q).0);
	let preview = ready(copy.preview_by_asking(&asking));
	match copy.send_by_asking(&preview, &asking, &backup(dir))? {
		SendOutcome::Ready(counts) => Ok(counts),
		other => panic!("not sent: {other:?}"),
	}
}

fn send(base: &Project, dir: &TempDir, copy: &Project) -> SendCounts {
	try_send(base, dir, copy).unwrap()
}

fn member(project: &mut Project, code: &str) -> String {
	let form = project.form("Members").unwrap();
	let values = [
		("Answer", FieldValue::Text("မြန်မာ \"x\"\n1".into())),
		("Notes", FieldValue::Text("two\nlines".into())),
		("Weight", FieldValue::Number(0.1 + 0.2)),
		("Born", FieldValue::Date(Date::from_ymd(2020, 2, 29).unwrap())),
		("Seen", FieldValue::DateTime(DateTime::local_now())),
		("Ill", FieldValue::Bool(true)),
		("Agreed", FieldValue::Bool(false)),
		("Code", FieldValue::Text(code.into())),
	];
	let values = values.map(|(name, value)| (name.to_string(), value));
	project.save(&form, None, &values).unwrap()
}

fn change(project: &mut Project, id: &str, text: &str) {
	let form = project.form("Members").unwrap();
	project.save(&form, Some(id), &answer(text)).unwrap();
}

fn stored(project: &Project, id: &str) -> log::Record {
	let form = project.form("Members").unwrap();
	let ids = std::iter::once(id.to_string());
	log::read_selected(&project.db, &form, ids, false).unwrap().remove(id).unwrap()
}

#[test]
fn a_household_reaches_the_base_whole_and_once() {
	let dir = tempfile::tempdir().unwrap();
	let base = base(&dir);
	let asking = |q: &[u8]| Ok(base.answer(q).0);
	assert_eq!(ask_forms(&asking).unwrap(), ["Members", "Households"]);
	let mut north = take(&base, &dir, "North");
	assert_eq!(north.offline_line().unwrap().as_deref(), Some(LINE_WORDS));
	assert_eq!(north.offline_source().unwrap().unwrap().copy_name, "North");

	let house = north.save(&north.form("Households").unwrap(), None, &[]).unwrap();
	let id = member(&mut north, "N1");
	let form = north.form("Members").unwrap();
	north.set_parent(&form, &id, &house).unwrap();
	let rows =
		[vec!["Amoxicillin".to_string(), "0.1".into()], vec!["Zinc".into(), "20".into()]];
	north.save_grid(&form, "Doses", &id, &rows).unwrap();

	assert_eq!(send(&base, &dir, &north).new, 2);
	assert!(stored(&base, &id).same_answers(&stored(&north, &id)));
	assert_eq!(stored(&base, &id).grids["Doses"].len(), 2);
	assert_eq!(north.offline_status().unwrap().pending, 0);
	let who = base.first_saved_by(&base.form("Members").unwrap(), &id).unwrap();
	assert!(who.unwrap().starts_with("North: "));
	assert_eq!(send(&base, &dir, &north), SendCounts::default());

	change(&mut north, &id, "again");
	assert_eq!(send(&base, &dir, &north).changed, 1);
	assert!(stored(&base, &id).same_answers(&stored(&north, &id)));
}

#[test]
fn the_base_says_what_came_and_from_where() {
	let dir = tempfile::tempdir().unwrap();
	let base = base(&dir);
	let mut north = take(&base, &dir, "North");
	member(&mut north, "N1");
	let heard = std::cell::RefCell::new(Vec::new());
	let asking = |q: &[u8]| {
		let (answer, arrived) = base.answer(q);
		heard.borrow_mut().extend(arrived);
		Ok(answer)
	};
	let preview = ready(north.preview_by_asking(&asking));
	ready(north.send_by_asking(&preview, &asking, &backup(&dir)));
	let counts = SendCounts { new: 1, ..SendCounts::default() };
	assert_eq!(*heard.borrow(), [Arrived::Records { from: "North".into(), counts }]);
	// what is no question gets an answer too
	assert!(base.answer(b"hello").1.is_none());
}

/// Both changed one record. The base decides, once for and once against.
#[test]
fn a_conflict_waits_for_the_base() {
	let dir = tempfile::tempdir().unwrap();
	let mut base = base(&dir);
	let mut north = take(&base, &dir, "North");
	for use_theirs in [true, false] {
		let id = member(&mut north, if use_theirs { "N1" } else { "N2" });
		send(&base, &dir, &north);
		change(&mut north, &id, "north");
		change(&mut base, &id, "base");
		assert_eq!(send(&base, &dir, &north).conflicts, 1);
		assert_eq!(base.conflict_count().unwrap(), 1);
		assert_eq!(north.offline_status().unwrap().needs_check, 1);

		let conflicts = base.conflicts().unwrap();
		base.resolve_conflict(&conflicts[0], use_theirs).unwrap();
		assert_eq!(base.conflict_count().unwrap(), 0);
		assert_eq!(send(&base, &dir, &north).already_received, 1);
		let kept = if use_theirs { "north" } else { "base" };
		for project in [&base, &north] {
			assert_eq!(stored(project, &id).answers["Answer"], Val::from(kept));
		}
		assert_eq!(north.offline_status().unwrap(), OfflineStatus::default());
	}
}

/// The decision "delete it" is not the same as no decision.
#[test]
fn a_record_the_base_does_not_want_is_deleted_in_the_copy() {
	let dir = tempfile::tempdir().unwrap();
	let mut base = base(&dir);
	let mut north = take(&base, &dir, "North");
	let id = member(&mut north, "N1");
	send(&base, &dir, &north);
	let form = base.form("Members").unwrap();
	base.set_deleted(&form, &id, true).unwrap();
	base.purge_deleted(&form).unwrap();
	change(&mut north, &id, "still here");
	assert_eq!(send(&base, &dir, &north).conflicts, 1);
	base.resolve_conflict(&base.conflicts().unwrap()[0], false).unwrap();
	assert_eq!(send(&base, &dir, &north).already_received, 1);
	assert_eq!(stored(&north, &id).status, 0);
}

#[test]
fn a_lost_answer_does_no_harm() {
	let dir = tempfile::tempdir().unwrap();
	let base = base(&dir);
	let mut north = take(&base, &dir, "North");
	let id = member(&mut north, "N1");
	let asking = |q: &[u8]| Ok(base.answer(q).0);
	let preview = ready(north.preview_by_asking(&asking));
	let losing = |q: &[u8]| {
		base.answer(q);
		Err(DataError::ServerNotReachable)
	};
	let outcome = north.send_by_asking(&preview, &losing, &backup(&dir)).unwrap();
	assert_eq!(outcome, SendOutcome::NotReachable);
	assert_eq!(north.offline_status().unwrap().pending, 1);
	assert_eq!(send(&base, &dir, &north).already_received, 1);
	assert_eq!(base.records(&base.form("Members").unwrap()).unwrap().len(), 1);
	assert!(stored(&base, &id).same_answers(&stored(&north, &id)));
}

#[test]
fn nothing_is_sent_that_the_preview_did_not_show() {
	let dir = tempfile::tempdir().unwrap();
	let mut base = base(&dir);
	let mut north = take(&base, &dir, "North");
	let id = member(&mut north, "N1");
	send(&base, &dir, &north);
	change(&mut north, &id, "north");
	let preview = ready(north.preview_by_asking(&|q| Ok(base.answer(q).0)));
	change(&mut base, &id, "base, meanwhile");
	let outcome = north.send_by_asking(&preview, &|q| Ok(base.answer(q).0), &backup(&dir));
	assert_eq!(outcome.unwrap(), SendOutcome::PreviewChanged);
	assert_eq!(stored(&base, &id).answers["Answer"], Val::from("base, meanwhile"));
}

#[test]
fn an_id_used_at_two_places_is_named_and_nothing_is_written() {
	let dir = tempfile::tempdir().unwrap();
	let base = base(&dir);
	let (mut north, mut south) = (take(&base, &dir, "North"), take(&base, &dir, "South"));
	member(&mut north, "001");
	send(&base, &dir, &north);
	member(&mut south, "S1");
	let id = member(&mut south, "001");
	let why = try_send(&base, &dir, &south).unwrap_err().to_string();
	assert!(why.contains("a value of Code is already used"), "{why}");
	assert_eq!(base.records(&base.form("Members").unwrap()).unwrap().len(), 1);
	let form = south.form("Members").unwrap();
	let other = [("Code".to_string(), FieldValue::Text("S2".into()))];
	south.save(&form, Some(&id), &other).unwrap();
	assert_eq!(send(&base, &dir, &south).new, 2);
}

#[test]
fn a_changed_form_is_fetched_and_the_answers_stay() {
	let dir = tempfile::tempdir().unwrap();
	let mut base = base(&dir);
	let mut north = take(&base, &dir, "North");
	let id = member(&mut north, "N1");
	let page = base.form("Members").unwrap().pages[0].page_id;
	base.add_field("Members", page, &FieldDef::new("New", "New", FieldType::Text)).unwrap();
	let asking = |q: &[u8]| Ok(base.answer(q).0);
	assert_eq!(north.preview_by_asking(&asking).unwrap(), SendOutcome::FormChanged);
	assert!(ready(north.update_by_asking(&asking, &backup(&dir))));
	assert!(!ready(north.update_by_asking(&asking, &backup(&dir))));
	assert_eq!(north.offline_line().unwrap().as_deref(), Some(LINE_WORDS));
	assert_eq!(send(&base, &dir, &north).new, 1);
	assert_eq!(stored(&base, &id).answers["Code"], Val::from("N1"));
}

#[test]
fn a_copy_is_no_base_and_a_file_is_never_overwritten() {
	let dir = tempfile::tempdir().unwrap();
	let base = base(&dir);
	let north = take(&base, &dir, "North");
	assert!(ask_forms(&|q| Ok(north.answer(q).0)).is_err());
	let taken = Taken { form: "Members", place: "South", line: LINE_WORDS };
	let there = dir.path().join("North.db");
	assert!(take_form(&|q| Ok(base.answer(q).0), &taken, &there).is_err());
	assert_eq!(north.offline_source().unwrap().unwrap().copy_name, "North");
}

/// Every question is answered by its own opening of the base file, as Enter
/// does it. PLACES and RECORDS make the crowd bigger by hand.
#[test]
fn many_places_send_in_the_same_second() {
	let size = |name: &str, usual: usize| {
		std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual)
	};
	let (places, records) = (size("PLACES", 8), size("RECORDS", 5));
	let dir = tempfile::tempdir().unwrap();
	let base = base(&dir);
	let copies: Vec<Project> = (0..places)
		.map(|place| {
			let mut copy = take(&base, &dir, &format!("Place {place}"));
			for record in 0..records {
				member(&mut copy, &format!("{place}-{record}"));
			}
			copy
		})
		.collect();
	let file = dir.path().join("base.db");
	let asking = |q: &[u8]| Ok(Project::open(&file)?.answer(q).0);
	let start = std::sync::Barrier::new(places);
	let begun = std::time::Instant::now();
	std::thread::scope(|scope| {
		for copy in copies {
			let (dir, start, asking) = (&dir, &start, &asking);
			scope.spawn(move || {
				start.wait();
				let preview = ready(copy.preview_by_asking(asking));
				let sent = copy.send_by_asking(&preview, asking, &backup(dir));
				let SendOutcome::Ready(counts) = sent.unwrap() else {
					panic!("not sent")
				};
				assert_eq!(counts.new, records);
			});
		}
	});
	println!("{places} places, {records} records each: {:?}", begun.elapsed());
	let form = base.form("Members").unwrap();
	assert_eq!(base.records(&form).unwrap().len(), places * records);
}
