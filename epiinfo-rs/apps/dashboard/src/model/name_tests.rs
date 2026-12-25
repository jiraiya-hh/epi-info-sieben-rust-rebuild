//! Headings as real files have them: spaces, signs, and two lines in a cell.

use super::*;

const FILE: &str = "\"GPS\nLat\",\"GPS\nLong\",Ill Now,Weight [kg],Seen On,\"Tested\nYr.\"
16.1,97.1,1,50,2026-01-01,2025
16.2,97.2,0,60,2026-01-02,2025
16.3,97.3,1,55,2026-01-03,2026
16.4,97.4,0,52,2026-01-05,2026
16.5,97.5,1,64,2026-01-06,2026
16.6,97.6,0,58,2026-01-07,2025
";

fn card(kind: Kind, a: &str, b: &str) -> Card {
	Card { a: a.into(), b: b.into(), ..Card::new(kind) }
}

#[test]
fn every_card_takes_headings_with_spaces_signs_and_line_breaks() {
	let dir = tempfile::tempdir().unwrap();
	std::fs::write(dir.path().join("a.csv"), FILE).unwrap();
	let chart = |kind: &str, a: &str, b: &str| Card {
		chart: kind.into(),
		..card(Kind::Chart, a, b)
	};
	let cards = vec![
		card(Kind::Frequency, "[Ill Now]", ""),
		card(Kind::Table, "Tested Yr.", "Ill Now"),
		card(Kind::Means, "Weight [kg]", "Ill Now"),
		card(Kind::List, "[GPS Lat] [Weight [kg]]", ""),
		card(Kind::Linear, "Weight [kg]", "[GPS Lat] [Ill Now]"),
		card(Kind::Logistic, "Ill Now", "[Weight [kg]]"),
		chart("Column", "Ill Now", "Tested Yr."),
		chart("Scatter", "GPS Lat", "Weight [kg]"),
		chart("Epi Curve", "Seen On", ""),
		Card {
			chart: "Points".into(),
			c: "Tested Yr.".into(),
			group_rings: true,
			cluster: true,
			time_field: "Seen On".into(),
			..card(Kind::Map, "GPS Lat", "GPS Long")
		},
	];
	let dash = Dashboard { source: "a.csv".into(), cards, ..Dashboard::default() };
	let results = dash.run(dir.path()).unwrap();
	assert_eq!(
		results.vars,
		["GPS Lat", "GPS Long", "Ill Now", "Weight [kg]", "Seen On", "Tested Yr."]
	);
	for (card, result) in dash.cards.iter().zip(&results.cards) {
		assert_eq!(result.error, None, "{}", card.command());
	}

	let again = Dashboard::from_program(&dash.to_program()).unwrap();
	assert_eq!(again.to_program(), dash.to_program());
	assert_eq!(again.cards.len(), dash.cards.len());
	for (new, old) in again.cards.iter().zip(&dash.cards) {
		assert_eq!((&new.a, &new.b, &new.c), (&old.a, &old.b, &old.c));
	}
}

#[test]
fn titles_show_names_without_brackets() {
	assert_eq!(card(Kind::Frequency, "[Ill Now]", "").base_title(), "Frequency of Ill Now");
	assert_eq!(
		card(Kind::Linear, "Weight [kg]", "AGE [Ill Now] [Weight [kg]]").base_title(),
		"Linear regression of Weight [kg] on AGE, Ill Now, Weight [kg]"
	);
	assert_eq!(names_text(&["*".into(), "Q*".into(), "Ill Now".into()]), "* Q* [Ill Now]");
}

#[test]
fn a_heading_with_a_space_can_be_recoded() {
	let dir = tempfile::tempdir().unwrap();
	std::fs::write(dir.path().join("a.csv"), FILE).unwrap();
	let recode = Recode {
		name: "Heavy".into(),
		source: "Weight [kg]".into(),
		rows: vec![
			("0".into(), "55".into(), "light".into()),
			("55".into(), "HIVALUE".into(), "heavy".into()),
		],
		..Recode::default()
	};
	let dash = Dashboard {
		source: "a.csv".into(),
		recodes: vec![recode],
		cards: vec![card(Kind::Frequency, "Heavy", "")],
		..Dashboard::default()
	};
	let results = dash.run(dir.path()).unwrap();
	assert_eq!(results.cards[0].error, None);
	assert!(results.cards[0].text.contains("heavy"), "{}", results.cards[0].text);
}
