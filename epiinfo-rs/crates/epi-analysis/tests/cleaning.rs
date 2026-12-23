use epi_analysis::program::{parse, Session};
use epi_data::{Column, ColumnData, Dataset};

fn run(session: &mut Session, program: &str) {
	session.run(&parse(program).unwrap()).unwrap();
}

#[test]
fn clean_names_are_ascii_unique_and_usable() {
	let mut session = Session::new(std::env::temp_dir());
	session.data = Some(Dataset {
		columns: ["Âge (Years)", "Age.Years", "2ndVisit", "HTTPStatus", "年"]
			.into_iter()
			.map(|name| Column::new(name, ColumnData::Number(vec![Some(7.0)])))
			.collect(),
	});
	run(&mut session, "CLEANNAMES\nLIST age_years_2");
	assert_eq!(
		session.data.as_ref().unwrap().names(),
		["age_years", "age_years_2", "x2nd_visit", "http_status", "x"]
	);
	assert!(session.output.contains("Old name"));
	assert!(session.output.contains("Âge (Years)"));
	assert!(parse("CLEANNAMES Extra").is_err());
}

/// The Epi Info 7 User Guide's way, asked for by name.
#[test]
fn clean_names_can_follow_epi_info() {
	for (old, new) in [
		("patient last name", "PatientLastName"),
		("patient_last_name", "PatientLastName"),
		("PatientLastName", "PatientLastName"),
		("PATIENT NAME", "PatientName"),
		("ILL", "ILL"),
		("HIV Status", "HIVStatus"),
		("Âge (Years)", "AgeYears"),
		("2nd visit", "N2ndVisit"),
		("Dose 1 2", "Dose1_2"),
		("年", "Field"),
	] {
		let mut session = Session::new(std::env::temp_dir());
		session.data = Some(Dataset {
			columns: vec![Column::new(old, ColumnData::Number(vec![Some(7.0)]))],
		});
		run(&mut session, "CLEANNAMES STYLE=PASCAL");
		assert_eq!(session.data.as_ref().unwrap().names(), [new], "{old}");
	}
	let mut session = Session::new(std::env::temp_dir());
	session.data = Some(Dataset {
		columns: ["age years", "Age.Years", "AGEYEARS"]
			.map(|name| Column::new(name, ColumnData::Number(vec![Some(7.0)])))
			.into(),
	});
	run(&mut session, "CLEANNAMES STYLE=PASCAL");
	assert_eq!(
		session.data.as_ref().unwrap().names(),
		["AgeYears", "AgeYears_2", "AGEYEARS_3"]
	);
	assert_eq!(parse("CLEANNAMES").unwrap(), parse("CLEANNAMES STYLE=SNAKE").unwrap());
	assert!(parse("CLEANNAMES STYLE=Kebab").is_err());
}

#[test]
fn remove_empty_preserves_selection_and_sort() {
	let mut session = Session::new(std::env::temp_dir());
	session.data = Some(Dataset {
		columns: vec![
			Column::new(
				"ID",
				ColumnData::Number(vec![Some(1.0), None, Some(3.0), Some(2.0)]),
			),
			Column::new("Unused", ColumnData::Text(vec![None; 4])),
		],
	});
	run(&mut session, "SELECT ID > 1\nSORT ID DESCENDING\nREMOVE EMPTY");
	let data = session.data.as_ref().unwrap();
	assert_eq!(data.names(), ["ID"]);
	assert_eq!(data.rows(), 3);
	assert_eq!(session.selected, Some(vec![false, true, true]));
	assert_eq!(session.order, Some(vec![1, 2, 0]));
	assert!(session.output.contains("1 empty record(s) and 1 empty variable(s) removed"));
	assert!(parse("REMOVE EMPTY EXTRA").is_err());
}

#[test]
fn remove_empty_accepts_an_all_missing_dataset() {
	let mut session = Session::new(std::env::temp_dir());
	session.data = Some(Dataset {
		columns: vec![Column::new("ID", ColumnData::Number(vec![None; 2]))],
	});
	run(&mut session, "REMOVE EMPTY\nREMOVE EMPTY");
	assert_eq!(session.data.unwrap(), Dataset::default());
	assert!(session.output.contains("2 empty record(s) and 1 empty variable(s) removed"));
}

#[test]
fn duplicates_groups_records_without_removing_them() {
	let mut session = Session::new(std::env::temp_dir());
	let data = Dataset {
		columns: vec![
			Column::new(
				"ID",
				ColumnData::Number(vec![
					Some(2.0),
					None,
					Some(2.0),
					None,
					Some(3.0),
				]),
			),
			Column::new(
				"Visit",
				ColumnData::Number(vec![
					Some(1.0),
					Some(2.0),
					Some(2.0),
					Some(2.0),
					Some(1.0),
				]),
			),
		],
	};
	session.data = Some(data.clone());
	run(&mut session, "DUPLICATES ID");
	assert!(session.output.contains("4 repeated record(s)"));
	let rows: Vec<_> = session
		.output
		.lines()
		.filter(|line| line.trim_start().starts_with("(.)"))
		.map(|line| line.split_whitespace().collect::<Vec<_>>())
		.collect();
	assert_eq!(rows, [vec!["(.)", "2", "2"], vec!["(.)", "2", "2"]]);
	session.output.clear();
	run(&mut session, "DUPLICATES *");
	assert!(session.output.contains("2 repeated record(s)"));
	assert_eq!(session.data.as_ref().unwrap(), &data);
	let error = session.run(&parse("DUPLICATES Unknown").unwrap()).unwrap_err();
	assert!(error.message.contains("Unknown"));
	assert!(parse("DUPLICATES * ID").is_err());
}
