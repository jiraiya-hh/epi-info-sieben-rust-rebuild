use super::*;
use epi_analysis::program::parse;

const CASES: &str = "ID,Name,Age,Ill,Onset,Seen\n\
	1,Ann,34,Yes,2026-03-01,2026-03-02 10:30\n\
	2,ann,12,No,2026-03-04,2026-03-05 09:00\n\
	3,Soe,400,Yes,,2026-03-06 08:15\n";

fn session(text: &str, more: &str) -> (tempfile::TempDir, Session) {
	let dir = tempfile::tempdir().unwrap();
	std::fs::write(dir.path().join("a.csv"), text).unwrap();
	let mut s = Session::new(dir.path().to_path_buf());
	s.display_date_order = DateOrder::DayMonthYear;
	s.run(&parse(&format!("READ {{a.csv}}\n{more}")).unwrap()).unwrap();
	(dir, s)
}

fn draw(d: &mut Change, s: &Session) {
	let ctx = egui::Context::default();
	for _ in 0..2 {
		let mut out = ctx.run_ui(Default::default(), |ui| d.ui(ui, Some(s)));
		out.textures_delta.clear();
	}
}

/// The window filled in: the record's key, the column, the new value.
fn filled(s: &Session, key: &str, id: &str, column: &str, new: Option<&str>) -> Change {
	let mut d = Change::default();
	draw(&mut d, s);
	(d.key, d.id, d.column) = (key.into(), id.into(), column.into());
	(d.new, d.missing) = (new.unwrap_or("").into(), new.is_none());
	draw(&mut d, s);
	d
}

fn values(s: &Session) -> Vec<Vec<Option<String>>> {
	s.data.as_ref()
		.unwrap()
		.columns
		.iter()
		.map(|c| (0..c.data.len()).map(|i| c.data.display(i)).collect())
		.collect()
}

#[test]
fn it_picks_the_id_and_keeps_the_old_value_in_a_note() {
	let (_dir, s) = session(CASES, "");
	let mut d = Change::default();
	draw(&mut d, &s);
	assert_eq!(d.key, "ID");
	assert!(!d.unnumbered);
	assert_eq!(d.command().unwrap_err(), "say which record");
	let d = filled(&s, "ID", "3", "Age", Some("40"));
	assert_eq!(
		d.command().unwrap(),
		"* ID 3: Age was 400, now 40\nIF ID = 3 THEN\n  Age = 40\nEND"
	);
	let record = d.found.unwrap().unwrap().record;
	assert!(record.starts_with("ID 3 · Name Soe · Age 400"), "{record}");
}

/// Every kind of value: exactly that cell changes, and no other.
#[test]
fn only_the_chosen_cell_changes() {
	for (column, new, stored) in [
		(1, Some("Mya"), Some("Mya")),
		(2, Some("-1.5"), Some("-1.5")),
		(3, Some("No"), Some("No")),
		(4, Some("5/3/2026"), Some("2026-03-05")),
		(5, Some("5/3/2026 14:45"), Some("2026-03-05 14:45")),
		(2, None, None),
		(4, None, None),
	] {
		let (_dir, mut s) = session(CASES, "");
		let mut expected = values(&s);
		let name = s.data.as_ref().unwrap().columns[column].name.clone();
		let command = filled(&s, "ID", "1", &name, new).command().unwrap();
		s.run(&parse(&command).unwrap()).unwrap();
		expected[column][0] = stored.map(str::to_owned);
		assert_eq!(values(&s), expected, "{command}");
	}
}

/// IF would change them all, or nothing: the window says so instead.
#[test]
fn it_refuses_anything_but_one_record() {
	let (_dir, s) = session(CASES, "");
	let refuses = |s: &Session, key: &str, id: &str, column: &str, new: &str, why: &str| {
		let e = filled(s, key, id, column, Some(new)).command().unwrap_err();
		assert!(e.contains(why), "{e}");
	};
	refuses(&s, "Name", "Ann", "Age", "40", "2 records have this value"); // Ann and ann
	refuses(&s, "ID", "9", "Age", "40", "no record has this value");
	refuses(&s, "ID", "x", "Age", "40", "holds numbers");
	refuses(&s, "ID", "3", "Age", "forty", "holds numbers");
	refuses(&s, "ID", "3", "Onset", "31/2/2026", "not a date");
	refuses(&s, "ID", "3", "Name", "a \"b\"", "cannot hold");
	refuses(&s, "ID", "3", "Age", " ", "type the new value");
	refuses(&s, "ID", "3", "", "40", "type the new value");
	let (_dir, s) = session(CASES, "SELECT Age < 100");
	refuses(&s, "ID", "3", "Age", "40", "SELECT leaves this record out");
}

#[test]
fn without_an_id_it_numbers_the_records() {
	let (_dir, mut s) = session("Village,Age\nV1,34\nV1,34\nV2,34\n", "");
	let mut d = Change::default();
	draw(&mut d, &s);
	assert!(d.unnumbered);
	assert!(d.take_number().is_none(), "not asked for yet");
	d.number = true;
	let command = d.take_number().unwrap();
	s.run(&parse(&command).unwrap()).unwrap();
	draw(&mut d, &s);
	assert_eq!((d.key.as_str(), d.unnumbered), ("RecordNo", false));
	let command = filled(&s, "RecordNo", "2", "Age", Some("43")).command().unwrap();
	// sorting first does not move the number to another record
	s.run(&parse(&format!("SORT Village DESCENDING\n{command}")).unwrap()).unwrap();
	let age = &s.data.as_ref().unwrap().column("Age").unwrap().data;
	assert_eq!(*age, ColumnData::Number(vec![Some(34.0), Some(43.0), Some(34.0)]));
}
