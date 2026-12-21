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
