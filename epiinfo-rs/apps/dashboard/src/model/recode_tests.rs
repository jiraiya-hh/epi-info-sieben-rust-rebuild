	use super::*;

	fn dir() -> PathBuf {
		PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/epi-analysis/tests")
	}

	/// Age groups as Epi Info makes them (From up to, not including, To),
	/// a card filter on top of the dashboard's, and regression cards; all
	/// saved as an Analysis program and read back.
	#[test]
	fn recodes_card_filters_and_regressions() {
		let mut age = Recode {
			name: "AgeGroup".into(),
			source: "AGE".into(),
			..Default::default()
		};
		age.fill_ranges(0.0, 20.0, 10.0).unwrap();
		assert_eq!(
			age.rows,
			[
				("0".into(), "10".into(), "0-9".into()),
				("10".into(), "20".into(), "10-19".into()),
				("20".into(), "HIVALUE".into(), "20+".into())
			]
		);
		let place = Recode {
			name: "Town".into(),
			source: "VILLAGE".into(),
			rows: vec![("Loikaw".into(), String::new(), "town".into())],
			otherwise: "rural".into(),
			numeric: false,
			..Default::default()
		};
		let mut freq = Card { a: "AgeGroup".into(), ..Card::new(Kind::Frequency) };
		freq.filter = "ILL = (+)".into();
		let d = Dashboard {
			source: "cases.csv".into(),
			recodes: vec![age, place],
			filter: "AGE > 5".into(),
			cards: vec![freq, Card { a: "Town".into(), ..Card::new(Kind::Frequency) }],
			..Default::default()
		};
		let r = d.run(&dir()).unwrap();
		assert_eq!(r.recode_errors, [None, None]);
		assert!(r.vars.contains(&"AgeGroup".to_string())
			&& r.vars.contains(&"Town".to_string()));
		// ill and over 5: Ma Hla 34, Daw Mya 61 → both 20+
		let t0 = &r.cards[0].text;
		assert!(t0.contains("20+") && !t0.contains("10-19") && !t0.contains("0-9"), "{t0}");
		// the next card is back to the dashboard's filter (all 4 are over
		// 5): town 3, rural 1 — not the card filter's 2 ill townspeople
		let t1 = &r.cards[1].text;
		assert!(t1.contains("rural") && t1.contains("Total          4"), "{t1}");

		let p = d.to_program();
		assert!(
			p.contains("IF AGE >= 10 AND AGE < 20 THEN\n  ASSIGN AgeGroup = \"10-19\"\nEND\n"),
			"{p}"
		);
		assert!(p.contains("IF AGE >= 20 THEN"), "{p}");
		assert!(p.contains("SELECT AGE > 5\n* For the next card only:\nSELECT ILL = (+)\nFREQ AgeGroup\nSELECT\nSELECT AGE > 5\nFREQ Town\n"), "{p}");
		// a card filter with no dashboard filter reads back as the card's
		let mut only = d.clone();
		only.filter.clear();
		assert_eq!(Dashboard::from_program(&only.to_program()).unwrap(), only);
		assert_eq!(Dashboard::from_program(&p).unwrap(), d);
		// Analysis runs it as it is
		let mut s = Session::new(dir());
		s.run(&parse(&p).unwrap()).unwrap();

		// a recode that cannot run is reported; the rest still runs
		let mut bad = d.clone();
		bad.recodes[0].source = "NOPE".into();
		let r = bad.run(&dir()).unwrap();
		assert!(r.recode_errors[0].is_some() && r.recode_errors[1].is_none());
		assert_eq!(
			Recode { name: "1x".into(), ..Default::default() }.problem().unwrap(),
			"give the new variable a name (letters, digits, _)"
		);
	}

	/// Expression and Conditional variables, saved and read back; an
	/// unfinished one keeps the file readable.
	#[test]
	fn expressions_and_conditions() {
		let months = Recode {
			how: How::Expression,
			name: "AgeMonths".into(),
			expr: "AGE * 12".into(),
			numeric: true,
			..Default::default()
		};
		let band = Recode {
			how: How::Conditional,
			name: "Band".into(),
			rows: vec![
				("AGE < 18".into(), String::new(), "child".into()),
				("VILLAGE = \"Loikaw\"".into(), String::new(), "town adult".into()),
			],
			otherwise: "other".into(),
			..Default::default()
		};
		let unfinished = Recode {
			how: How::Expression,
			name: "X".into(),
			expr: "AGE *".into(),
			..Default::default()
		};
		let d = Dashboard {
			source: "cases.csv".into(),
			recodes: vec![months, band, unfinished],
			cards: vec![
				Card { a: "Band".into(), ..Card::new(Kind::Frequency) },
				Card { a: "AgeMonths".into(), ..Card::new(Kind::Means) },
			],
			..Default::default()
		};
		let r = d.run(&dir()).unwrap();
		assert!(r.recode_errors[0].is_none()
			&& r.recode_errors[1].is_none()
			&& r.recode_errors[2].is_some());
		// Ko Aung 8 and Mg Tun 19? only Ko Aung is under 18; the first rule wins
		let t = &r.cards[0].text;
		assert!(
			t.contains("child               1") && t.contains("town adult          3"),
			"{t}"
		);
		assert!(!t.contains("other"), "{t}");
		assert!(r.cards[1].text.contains("366"), "{}", r.cards[1].text); // mean months: (34+8+61+19)*12/4
		let p = d.to_program();
		assert!(p.contains("ASSIGN AgeMonths = AGE * 12"), "{p}");
		assert!(p.contains("* (not run yet:"), "{p}");
		let back = Dashboard::from_program(&p).unwrap();
		assert_eq!(back.recodes, d.recodes);
		// a name that is a command word is refused
		assert!(Recode {
			how: How::Expression,
			name: "SELECT".into(),
			expr: "1".into(),
			..Default::default()
		}
		.problem()
		.unwrap()
		.contains("word"));
	}

	#[test]
	fn area_and_scatter_charts() {
		let mut sc = Card { a: "Y".into(), b: "DOSE".into(), ..Card::new(Kind::Chart) };
		sc.chart = "Scatter".into();
		let mut ar = Card { a: "DOSE".into(), ..Card::new(Kind::Chart) };
		ar.chart = "Area".into();
		let d = Dashboard {
			source: "logistic_data.csv".into(),
			cards: vec![sc.clone(), ar],
			..Default::default()
		};
		let p = d.to_program();
		assert!(p.contains("GRAPH Y DOSE GRAPHTYPE=\"Scatter\""), "{p}");
		let r = d.run(&dir()).unwrap();
		assert!(
			r.cards.iter().all(|c| c.error.is_none() && c.graphs.len() == 1),
			"{:?}",
			r.cards.iter().map(|c| &c.error).collect::<Vec<_>>()
		);
		assert_eq!(Dashboard::from_program(&p).unwrap().cards, d.cards);
		sc.b.clear();
		assert!(sc.problem().unwrap().contains("second number"));
	}

	#[test]
	fn regression_cards() {
		let d = Dashboard {
			source: "logistic_data.csv".into(),
			cards: vec![
				Card {
					a: "Y".into(),
					b: "DOSE (GROUP)".into(),
					..Card::new(Kind::Logistic)
				},
				Card { a: "DOSE".into(), b: "Y".into(), ..Card::new(Kind::Linear) },
				Card { a: "Y".into(), ..Card::new(Kind::Logistic) },
			],
			..Default::default()
		};
		let p = d.to_program();
		assert!(p.contains("LOGISTIC Y = DOSE (GROUP)\nREGRESS DOSE = Y\n"), "{p}");
		let r = d.run(&dir()).unwrap();
		assert!(
			r.cards[0].error.is_none() && r.cards[0].text.contains("Odds"),
			"{:?}",
			r.cards[0]
		);
		assert!(
			r.cards[1].error.is_none()
				&& r.cards[1].text.to_lowercase().contains("coefficient"),
			"{:?}",
			r.cards[1]
		);
		assert!(r.cards[2].error.as_deref().unwrap().contains("exposure"));
		// the unfinished card is left out of the file, which stays readable
		assert!(
			p.contains("* Logistic regression not saved: add at least one exposure"),
			"{p}"
		);
		assert_eq!(Dashboard::from_program(&p).unwrap().cards, d.cards[..2]);
	}
