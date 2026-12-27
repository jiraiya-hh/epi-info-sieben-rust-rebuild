//! The manual's stock list: batches side by side and back, as printed there.

use epi_analysis::program::{parse, Session};

const MANUAL: &str = include_str!("../../../docs/manual.md");
const STOCK: &str = include_str!("../../../docs/manual/stock.csv");

/// The program in the manual that begins with this line.
fn printed(first_line: &str) -> &'static str {
	let start = MANUAL.find(&format!("```\n{first_line}\n")).expect("in the manual") + 4;
	MANUAL[start..].split("```").next().unwrap()
}

fn rows(session: &Session, file: &str) -> Vec<String> {
	let text = std::fs::read_to_string(session.base_dir.join(file)).unwrap();
	text.lines().map(|line| line.trim_start_matches('\u{feff}').to_string()).collect()
}

#[test]
fn batches_go_side_by_side_and_back() {
	let dir = tempfile::tempdir().unwrap();
	std::fs::write(dir.path().join("stock.csv"), STOCK).unwrap();
	let mut s = Session::new(dir.path().to_owned());
	s.run(&parse(printed("READ {stock.csv}")).unwrap()).unwrap();
	let items = rows(&s, "items.csv");
	assert_eq!(items.len(), 5, "{items:?}");
	assert!(
		items.contains(
			&"ORS sachet,1694,14,2027-01-31,680,2027-10-31,1000,2028-05-31".to_string()
		),
		"{items:?}"
	);
	assert!(items.contains(&"Zinc 20 mg,90,90,2027-04-30,,,,".to_string()), "{items:?}");

	s.run(&parse(printed("READ {items.csv}")).unwrap()).unwrap();
	let mut again: Vec<String> = rows(&s, "again.csv")[1..]
		.iter()
		.map(|row| {
			let cells: Vec<&str> = row.split(',').collect();
			[cells[0], cells[2], cells[3]].join(",")
		})
		.collect();
	let mut stock: Vec<String> = STOCK.lines().skip(1).map(str::to_string).collect();
	again.sort();
	stock.sort();
	assert_eq!(again, stock);
}

#[test]
fn visits_and_months_turn_the_same_way() {
	let dir = tempfile::tempdir().unwrap();
	let visits =
		"PatientID,VisitDate,Weight\nA1,2026-02-01,9\nA1,2026-01-01,8\nA2,2026-01-05,7\n";
	std::fs::write(dir.path().join("visits.csv"), visits).unwrap();
	std::fs::write(dir.path().join("months.csv"), "Clinic,Jan,Feb,Mar\nN,1,2,3\nS,3,4,5\n")
		.unwrap();
	let mut s = Session::new(dir.path().to_owned());
	s.run(&parse(printed("READ {visits.csv}")).unwrap()).unwrap();
	let gain = &s.data.as_ref().unwrap().column("Gain").unwrap().data;
	assert_eq!([gain.display(0), gain.display(1)], [Some("1".to_string()), None]);

	s.run(&parse(printed("READ {months.csv}")).unwrap()).unwrap();
	let cases = &s.data.as_ref().unwrap().column("Cases").unwrap().data;
	assert_eq!(cases.len(), 6);
}
