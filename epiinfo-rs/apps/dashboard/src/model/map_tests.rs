	use super::*;

	#[test]
	fn sheet_names_with_spaces() {
		let d = Dashboard {
			source: "a.xls".into(),
			form: "Pct Uninsured by County".into(),
			..Default::default()
		};
		let p = d.to_program();
		assert!(p.contains("READ {a.xls}:[Pct Uninsured by County]"), "{p}");
		assert_eq!(Dashboard::from_program(&p).unwrap().form, "Pct Uninsured by County");
		let q = parse("READ {a.xls}:\"Pct Uninsured\"\n").unwrap();
		assert!(
			matches!(&q[0].stmt, Stmt::Read { what: Some(w), .. } if w == "Pct Uninsured")
		);
	}

	#[test]
	fn country_card_reopens_offline() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../crates/epi-analysis/tests");
		let saved =
			"READ {country_keys.csv}\nMAP COUNT(ID) place :: {builtin:countries} : country\n";
		let dashboard = Dashboard::from_program(saved).unwrap();
		let folder = tempfile::tempdir().unwrap();
		let file = folder.path().join("countries.pgm");
		dashboard.save(&file).unwrap();
		let reopened =
			Dashboard::from_program(&std::fs::read_to_string(file).unwrap()).unwrap();
		let result = reopened.run(&dir).unwrap();
		let epi_graph::Kind::Map(plot) = &result.cards[0].graphs[0].kind else { panic!() };
		assert!(plot.background.is_empty());
		assert_eq!(plot.areas.iter().filter(|a| a.class.is_some()).count(), 1);
	}

	#[test]
	fn dot_density_card_round_trips() {
		let mut dots = Card::new(Kind::Map);
		(dots.chart, dots.a, dots.b, dots.file, dots.c, dots.dot_value) = (
			"Dot density".into(),
			"ID".into(),
			"VILLAGE".into(),
			"villages.geojson".into(),
			"name".into(),
			2,
		);
		let d = Dashboard {
			source: "cases_gps.csv".into(),
			cards: vec![dots],
			..Default::default()
		};
		let p = d.to_program();
		assert!(
			p.contains("MAP DOTS(ID) VILLAGE :: {villages.geojson} : name DOTVALUE=2"),
			"{p}"
		);
		assert_eq!(Dashboard::from_program(&p).unwrap(), d);
	}

	#[test]
	fn radius_card_round_trips_and_counts() {
		let dir = tempfile::tempdir().unwrap();
		std::fs::write(
			dir.path().join("places.csv"),
			"LAT,LON,TYPE\n0,0,Facility\n0,0.5,Case\n0,1,Case\n1,0,Case\n",
		)
		.unwrap();
		let mut points = Card::new(Kind::Map);
		(points.chart, points.a, points.b, points.c) =
			("Points".into(), "LAT".into(), "LON".into(), "TYPE".into());
		(points.radius, points.radius_group, points.cluster) =
			(60.0, "Facility".into(), true);
		let d = Dashboard {
			source: "places.csv".into(),
			cards: vec![points],
			..Default::default()
		};
		let p = d.to_program();
		assert!(p.contains(
			"MAP POINTS LAT LON * TYPE CLUSTER RADIUS=60 RADIUSGROUP=\"Facility\""
		));
		assert_eq!(Dashboard::from_program(&p).unwrap(), d);
		let result = d.run(dir.path()).unwrap();
		assert_eq!(result.cards[0].groups, ["Case", "Facility"]);
		let epi_graph::Kind::Map(plot) = &result.cards[0].graphs[0].kind else { panic!() };
		assert_eq!(plot.rings.len(), 1);
		assert!(plot.note.contains("1 of 3 records within 60 km"));
	}

	#[test]
	fn map_cards_round_trip_and_run() {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../crates/epi-analysis/tests");
		let mut areas = Card::new(Kind::Map);
		(areas.a, areas.b, areas.file, areas.c, areas.background) = (
			"ID".into(),
			"VILLAGE".into(),
			"villages.geojson".into(),
			"name".into(),
			false,
		);
		let mut pts = Card::new(Kind::Map);
		(pts.chart, pts.a, pts.b, pts.c) =
			("Points".into(), "LAT".into(), "LON".into(), "ILL".into());
		assert!(!pts.background);
		pts.background = true; // the user enables tiles
		assert!(pts.command().ends_with(" BACKGROUND=STREETS"));
		pts.background = false; // tests stay offline
		let d = Dashboard {
			source: "cases_gps.csv".into(),
			cards: vec![areas.clone(), pts.clone()],
			..Default::default()
		};
		let p = d.to_program();
		assert!(
			p.contains(
				"MAP COUNT(ID) VILLAGE :: {villages.geojson} : name\nMAP POINTS LAT LON * ILL\n"
			),
			"{p}"
		);
		// layers and clusters
		let mut both = areas.clone();
		(both.lat, both.lon) = ("LAT".into(), "LON".into());
		let legacy = Dashboard::from_program("READ {cases_gps.csv}\nMAP COUNT(ID) VILLAGE :: {villages.geojson} : name POINTS LAT LON\n").unwrap();
		assert_eq!(legacy.cards[0], both);
		both.point_group = "ILL".into();
		let mut cl = pts.clone();
		cl.cluster = true;
		let d2 = Dashboard {
			source: "cases_gps.csv".into(),
			cards: vec![both, cl],
			..Default::default()
		};
		let p2 = d2.to_program();
		assert!(p2.contains("MAP COUNT(ID) VILLAGE :: {villages.geojson} : name POINTS LAT LON * ILL\nMAP POINTS LAT LON * ILL CLUSTER\n"), "{p2}");
		assert_eq!(Dashboard::from_program(&p2).unwrap(), d2);
		let r2 = d2.run(&dir).unwrap();
		assert!(
			r2.cards.iter().all(|c| c.error.is_none() && c.graphs.len() == 1),
			"{:?}",
			r2.cards.iter().map(|c| &c.error).collect::<Vec<_>>()
		);
		match &r2.cards[0].graphs[0].kind {
			epi_graph::Kind::Map(m) => {
				assert_eq!(m.groups, ["Yes", "No"]);
				assert_eq!(m.points.iter().map(|p| p.count).sum::<usize>(), 4);
			}
			_ => panic!("not a map"),
		}
		assert_eq!(Dashboard::from_program(&p).unwrap(), d);
		let r = d.run(&dir).unwrap();
		assert!(
			r.cards.iter().all(|c| c.error.is_none() && c.graphs.len() == 1),
			"{:?}",
			r.cards.iter().map(|c| &c.error).collect::<Vec<_>>()
		);
		let mut half = Card::new(Kind::Map);
		half.a = "ID".into();
		assert_eq!(half.problem(), Some("choose the variable naming each area"));
	}
