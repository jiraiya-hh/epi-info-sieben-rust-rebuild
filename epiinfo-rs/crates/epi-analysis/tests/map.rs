//! MAP: shaded areas joined to data by key, and points by latitude/longitude.

use epi_analysis::program::{parse, Session};
use std::path::PathBuf;

fn run(src: &str) -> Result<Session, String> {
	let mut s = Session::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests"));
	s.run(&parse(src).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
	Ok(s)
}

fn plot(s: &Session, n: usize) -> epi_graph::MapPlot {
	match &s.graphs[n].kind {
		epi_graph::Kind::Map(m) => m.clone(),
		_ => panic!("not a map"),
	}
}

#[test]
fn shaded_areas() {
	let s = run("READ {cases_gps.csv}\nMAP COUNT(ID) VILLAGE :: {villages.geojson} : name\n")
		.unwrap();
	let m = plot(&s, 0);
	let v = |n: &str| m.areas.iter().find(|a| a.name == n).unwrap().value.clone();
	assert_eq!(
		(v("Loikaw").as_deref(), v("Demoso").as_deref(), v("Shadaw")),
		(Some("3"), Some("1"), None)
	);
	assert_eq!(m.classes, ["1", "3"]);
	assert!(
		s.output.contains("2 of 3 areas have data")
			&& s.output.contains("1 VILLAGE match no area: Hpruso"),
		"{}",
		s.output
	);
	assert_eq!(m.note, "1 of 3 areas without data");
	// ILL is yes/no: SUM counts the Yes; DENOMINATOR makes a rate
	let s = run("READ {cases_gps.csv}\nDEFINE ONE NUMERIC\nASSIGN ONE = 1\nMAP SUM(ILL) VILLAGE :: {villages.geojson} : name DENOMINATOR = ONE TITLETEXT = \"Attack rate\"\n").unwrap();
	let m = plot(&s, 0);
	assert_eq!(s.graphs[0].title, "Attack rate");
	assert_eq!(m.areas[0].value.as_deref(), Some("0.667"));
	let svg = epi_graph::svg(&s.graphs[0], epi_graph::Theme::Light, 900.0, 480.0);
	assert!(svg.contains("No data") && svg.contains("Loikaw: 0.667"));
}

#[test]
fn points() {
	let s = run("READ {cases_gps.csv}\nMAP POINTS LAT LON * ILL :: {villages.geojson}\n")
		.unwrap();
	let m = plot(&s, 0);
	assert_eq!(m.points.len(), 4);
	assert_eq!(m.groups, ["Yes", "No"]);
	assert_eq!(m.areas.len(), 3);
	assert!(
		s.output.contains("4 records mapped (1 without a location left out)"),
		"{}",
		s.output
	);
}

#[test]
fn dot_density() {
	let source = "READ {cases_gps.csv}\nMAP DOTS(ID) VILLAGE :: {villages.geojson} : name DOTVALUE=2\n";
	let s = run(source).unwrap();
	let m = plot(&s, 0);
	let count = |name| m.points.iter().filter(|p| p.label == name).count();
	assert_eq!((count("Loikaw"), count("Demoso"), count("Shadaw")), (2, 1, 0));
	assert!(m.classes.is_empty() && m.areas.iter().all(|a| a.class.is_none()));
	assert!(m.note.contains("One dot = 2 records"));
	for p in &m.points {
		let area = m.areas.iter().find(|a| a.name == p.label).unwrap();
		let mut inside = false;
		for ring in &area.rings {
			for edge in ring.windows(2) {
				let ((ax, ay), (bx, by)) = (edge[0], edge[1]);
				if (ay > p.y) != (by > p.y)
					&& p.x < (bx - ax) * (p.y - ay) / (by - ay) + ax
				{
					inside = !inside;
				}
			}
		}
		assert!(inside, "{} is outside {}", p.label, area.name);
	}
	assert_eq!(m.points, plot(&run(source).unwrap(), 0).points);
	assert!(parse("MAP DOTS(ID) V :: {m.kml} : N\n")
		.unwrap_err()
		.to_string()
		.contains("DOTVALUE"));
	assert!(parse("MAP COUNT(ID) V :: {m.kml} : N DOTVALUE=2\n").is_err());
	assert!(parse("MAP DOTS(ID) V :: {m.kml} : N DOTVALUE=0\n").is_err());
}

#[test]
fn radius_zones() {
	let dir = std::env::temp_dir().join(format!("epi-map-radius-{}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(
		dir.join("places.csv"),
		"LAT,LON,TYPE\n0,0,Facility\n0,0.5,Case\n0,1,Case\n1,0,Case\n",
	)
	.unwrap();
	let mut s = Session::new(dir);
	s.run(&parse(
		"READ {places.csv}\nMAP POINTS LAT LON * TYPE CLUSTER RADIUS=60 RADIUSGROUP=\"Facility\"\n",
	).unwrap())
	.unwrap();
	let m = plot(&s, 0);
	assert_eq!(m.rings.len(), 1);
	assert_eq!(m.rings[0].len(), 64);
	assert!(m.note.contains("1 of 3 records within 60 km of a Facility point"), "{}", m.note);
	assert!(m.background.is_empty());
	let svg = epi_graph::svg(&s.graphs[0], epi_graph::Theme::Light, 900.0, 480.0);
	assert!(svg.find("stroke-opacity=\"0.8\"").unwrap() < svg.find("<circle").unwrap());
	assert!(parse("MAP POINTS LAT LON RADIUSGROUP=\"Facility\"\n").is_err());
	assert!(parse("MAP POINTS LAT LON RADIUS=60 RADIUSGROUP=\"Facility\"\n").is_err());
	assert!(parse("MAP POINTS LAT LON RADIUS=-1\n").is_err());
}

#[test]
fn problems_are_explained() {
	let e = run("READ {cases_gps.csv}\nMAP COUNT(ID) VILLAGE :: {villages.geojson} : CODE\n")
		.unwrap_err();
	assert!(e.contains("no attribute \"CODE\"") && e.contains("name"), "{e}");
	assert!(run("READ {cases_gps.csv}\nMAP COUNT(ID) VILLAGE :: {nowhere.kml} : name\n")
		.unwrap_err()
		.contains("no map file"));
	assert!(run("MAP MEDIAN(AGE) V :: {x.kml} : N\n").unwrap_err().contains("COUNT, SUM"));
}

/// CDC's samples: Maryland counties (KML) shaded by the share uninsured,
/// and John Snow's cholera deaths as points.
#[test]
fn cdc_samples() {
	let Some(dir) = std::env::var_os("EPI_SAMPLES").map(PathBuf::from) else { return };
	let k = dir.join("KML_Example");
	let s = run(&format!(
		"READ {{{}}}\nMAP AVG(ESTIMATE) [GEO.id2] :: {{{}}} : County_Code\n",
		k.join("ACS_11_1YR_HealthInsurance.xls").display(),
		k.join("Maryland_Counties.kml").display()
	))
	.unwrap();
	let m = plot(&s, 0);
	assert_eq!((m.areas.len(), m.areas.iter().filter(|a| a.class.is_some()).count()), (24, 16));
	assert!(
		m.areas.iter()
			.any(|a| a.name == "Prince George's (24033)"
				&& a.value.as_deref() == Some("15")),
		"{:?}",
		m.areas.iter().map(|a| &a.name).collect::<Vec<_>>()
	);
	let s = run(&format!(
		"READ {{{}}}:Survey\nMAP POINTS Latitude Longitude\n",
		dir.join("JohnSnow/JohnSnow.mdb").display()
	))
	.unwrap();
	assert_eq!(plot(&s, 0).points.len(), 452);
}

#[test]
fn street_map_option_and_drawing() {
	use epi_analysis::program::Stmt;
	let p = parse(
		"MAP POINTS LAT LON BACKGROUND=STREETS\nMAP COUNT(ID) V :: {a.kml} : N BACKGROUND = NONE\n",
	)
	.unwrap();
	assert!(matches!(
		p[0].stmt,
		Stmt::MapPoints(epi_analysis::program::MapPointsSpec { background: true, .. })
	));
	assert!(matches!(
		p[1].stmt,
		Stmt::MapAreas(epi_analysis::program::MapAreasSpec { background: false, .. })
	));
	assert!(parse("MAP POINTS LAT LON BACKGROUND=SATELLITE\n")
		.unwrap_err()
		.to_string()
		.contains("STREETS"));
	// drawing (no internet needed): tiles go under the map with the credit
	let s = run("READ {cases_gps.csv}\nMAP POINTS LAT LON\n").unwrap();
	let mut chart = s.graphs[0].clone();
	if let epi_graph::Kind::Map(m) = &mut chart.kind {
		let (x0, y0) = epi_map::mercator(97.1, 19.5);
		let (x1, y1) = epi_map::mercator(97.3, 19.7);
		m.background = vec![epi_graph::MapTile {
			x0,
			y0,
			x1,
			y1,
			png: vec![0x89, b'P', b'N', b'G'],
		}];
		m.credit = epi_map::tiles::ATTRIBUTION.into();
	}
	let svg = epi_graph::svg(&chart, epi_graph::Theme::Dark, 900.0, 480.0);
	let img = svg.find("<image").unwrap();
	assert!(img < svg.find("<circle").unwrap(), "tiles under the points");
	assert!(svg.contains("data:image/png;base64,iVBORw==")
		&& svg.contains("© OpenStreetMap contributors"));
}

/// Layers and case clusters: points over shaded areas; nearby records as one
/// circle with their number. CLUSTER needs points.
#[test]
fn layers_and_clusters() {
	use epi_analysis::program::{parse, Session, Stmt};
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let p = parse("READ {cases_gps.csv}\nMAP COUNT(ID) VILLAGE :: {villages.geojson} : name POINTS LAT LON * ILL\nMAP POINTS LAT LON CLUSTER\n").unwrap();
	assert!(
		matches!(&p[1].stmt, Stmt::MapAreas(epi_analysis::program::MapAreasSpec { points: Some((la, lo, Some(g))), .. }) if la == "LAT" && lo == "LON" && g == "ILL")
	);
	assert!(matches!(
		p[2].stmt,
		Stmt::MapPoints(epi_analysis::program::MapPointsSpec { cluster: true, .. })
	));
	let mut s = Session::new(dir);
	s.run(&p).unwrap();
	assert_eq!(s.graphs.len(), 2);
	let (epi_graph::Kind::Map(a), epi_graph::Kind::Map(c)) =
		(&s.graphs[0].kind, &s.graphs[1].kind)
	else {
		panic!("maps")
	};
	assert!(!a.areas.is_empty() && !a.points.is_empty() && a.groups.len() >= 2);
	let total: usize = c.points.iter().map(|q| q.count).sum();
	assert!(
		c.points.len() <= total && total >= 2,
		"{} clusters for {total} records",
		c.points.len()
	);
	assert!(s.output.contains("records mapped, in"), "{}", s.output);
	assert!(parse("READ {a.csv}\nMAP COUNT(ID) V :: {m.kml} : NAME CLUSTER\n").is_err());
}

#[test]
fn saved_country_layer_joins_names_and_codes() {
	let s = run(
		"READ {country_keys.csv}\nMAP COUNT(ID) place :: {builtin:countries} : country\n",
	)
	.unwrap();
	let m = plot(&s, 0);
	assert!(s.output.contains("3 matched, 1 unmatched, 1 ambiguous"), "{}", s.output);
	assert_eq!(
		m.areas.iter().find(|a| a.name == "Myanmar").unwrap().value.as_deref(),
		Some("3")
	);
	assert!(m.background.is_empty());
}

#[test]
fn pin_round_trip_under_zoom_and_pan() {
	for (zoom, pan) in [(1., (0., 0.)), (4., (-83., 53.))] {
		let view = epi_graph::MapView::fit(
			[-2e7, -2e7, 2e7, 2e7],
			[10., 30., 610., 430.],
			zoom,
			pan,
		)
		.unwrap();
		for (lon, lat) in [(-0.1276, 51.5072), (97.2, 19.6), (-58.4, -34.6)] {
			let (x, y) = epi_map::mercator(lon, lat);
			let (u, v) = view.screen(x, y);
			let (x, y) = view.projected(u, v);
			let (actual_lon, actual_lat) = epi_map::lon_lat(x, y, true).unwrap();
			assert!((lon - actual_lon).abs() < 1e-9 && (lat - actual_lat).abs() < 1e-9);
			assert!(epi_map::lon_lat(x, y, false).is_none());
		}
	}
}

#[test]
fn radius_zones_need_a_centre_group() {
	let dir =
		std::env::temp_dir().join(format!("epi-map-radius-nogroup-{}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(dir.join("places.csv"), "LAT,LON\n0,0\n0,0.5\n").unwrap();
	let mut s = Session::new(dir);
	s.run(&parse("READ {places.csv}\nMAP POINTS LAT LON RADIUS=5\n").unwrap()).unwrap();
	let m = plot(&s, 0);
	assert!(m.rings.is_empty(), "no rings around every record");
	assert!(m.note.contains("choose the group at their centres"), "{}", m.note);
}

#[test]
fn facilities_on_points_and_shaded_areas() {
	let dir = std::env::temp_dir()
		.join("epi-gis-tests")
		.join(format!("map-{}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	let csv = dir.join("facilities.csv");
	std::fs::write(&csv, "lat,lon,label\n19,97,West site\n20,98,East site\n91,98,Skipped\n")
		.unwrap();
	let options = format!("FACILITIES={{{}}} FACILITYNAME=\"label\"", csv.display());
	let s = run(&format!(
		"READ {{cases_gps.csv}}\nMAP POINTS LAT LON CLUSTER {options}\nMAP COUNT(ID) VILLAGE :: {{villages.geojson}} : name {options}\n",
	)).unwrap();
	for (i, fill) in [(0, false), (1, true)] {
		let m = plot(&s, i);
		assert_eq!(m.sites.len(), 2);
		assert!(m.note.contains("1 facility without a valid location left out"));
		let svg = epi_graph::svg(&s.graphs[i], epi_graph::Theme::Light, 900.0, 480.0);
		assert_eq!(svg.matches("width=\"9\" height=\"9\"").count(), 2);
		let west =
			svg.lines().find(|line| line.contains("<title>West site</title>")).unwrap();
		let coord = |attr| {
			west.split_once(attr)
				.unwrap()
				.1
				.split('"')
				.next()
				.unwrap()
				.parse::<f64>()
				.unwrap()
		};
		let center = (coord(" x=\"") + 4.5, coord(" y=\"") + 4.5);
		assert_eq!(
			epi_graph::at_point(&s.graphs[i], (900.0, 480.0), center, None).as_deref(),
			Some("West site")
		);
		assert_eq!(
			epi_graph::at_point(&s.graphs[i], (900.0, 480.0), (0.0, 0.0), None),
			None
		);
		assert!(svg.contains("Facilities (2)"));
		assert_eq!(svg.contains("width=\"9\" height=\"9\" fill=\"#fff\""), fill);
	}
	let err = parse("MAP POINTS LAT LON FACILITYNAME=\"label\"").unwrap_err();
	assert!(err.message.contains("FACILITYNAME needs FACILITIES"));
}

#[test]
fn nearest_facility_distance_and_name() {
	use epi_data::ColumnData;
	let dir = std::env::temp_dir()
		.join("epi-gis-tests")
		.join(format!("nearest-{}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(dir.join("cases.csv"), "LAT,LON,DistKm\n0,0,7\n0,3,8\n,2,9\n").unwrap();
	std::fs::write(dir.join("sites.csv"), "lat,lon,label\n0,1,West\n0,3.5,East\n").unwrap();
	let mut s = Session::new(dir.clone());
	s.run(&parse("READ {cases.csv}\nNEAREST DistKm NearestName = LAT LON :: {sites.csv} FACILITYNAME=\"label\"").unwrap()).unwrap();
	let data = s.data.as_ref().unwrap();
	assert_eq!(
		data.column("DistKm").unwrap().data,
		ColumnData::Number(vec![Some(111.20), Some(55.60), None])
	);
	assert_eq!(
		data.column("NearestName").unwrap().data,
		ColumnData::Text(vec![Some("West".into()), Some("East".into()), None])
	);
	std::fs::write(dir.join("sites.csv"), "lat,lon,label\n0,3,Middle\n").unwrap();
	s.run(&parse("SELECT LON = 3\nNEAREST DistKm = LAT LON :: {sites.csv}\nSELECT").unwrap())
		.unwrap();
	assert_eq!(
		s.data.as_ref().unwrap().column("DistKm").unwrap().data,
		ColumnData::Number(vec![Some(111.20), Some(0.0), None])
	);
}

#[test]
fn population_rates() {
	let dir = std::env::temp_dir().join(format!("epi-population-{}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(dir.join("cases.csv"), "ID,AREA,CASES\n1,A,4\n2,A,2\n3,C,7\n").unwrap();
	std::fs::write(dir.join("areas.geojson"), r#"{"type":"FeatureCollection","features":[
		{"type":"Feature","properties":{"name":"A","POP":200},"geometry":{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,0]]]}},
		{"type":"Feature","properties":{"name":"B","POP":500},"geometry":{"type":"Polygon","coordinates":[[[1,0],[2,0],[2,1],[1,0]]]}},
		{"type":"Feature","properties":{"name":"C"},"geometry":{"type":"Polygon","coordinates":[[[2,0],[3,0],[3,1],[2,0]]]}}
	]}"#).unwrap();
	let mut s = Session::new(dir);
	s.run(&parse(r#"READ {cases.csv}
MAP COUNT(ID) AREA :: {areas.geojson} : name POPULATION="POP"
MAP SUM(CASES) AREA :: {areas.geojson} : name POPULATION="POP" PER=100000
MAP COUNT(ID) AREA :: {areas.geojson} : name POPULATION="POP" SMOOTH
"#)
	.unwrap())
		.unwrap();
	let count = plot(&s, 0);
	assert_eq!(s.graphs[0].title, "Cases per 1,000");
	assert_eq!(count.areas[0].value.as_deref(), Some("10"));
	assert_eq!(count.areas[1].value.as_deref(), Some("0"));
	assert_eq!(count.areas[1].class, Some(0));
	assert_eq!(count.areas[2].class, None);
	assert_eq!(count.note, "1 areas without population");
	assert_eq!(plot(&s, 1).areas[0].value.as_deref(), Some("3000"));
	assert_eq!(s.graphs[1].title, "Cases per 100,000");
	assert_eq!(s.graphs[2].title, "Cases per 1,000 (smoothed)");
	let smooth = plot(&s, 2);
	assert_ne!(smooth.areas[1].value.as_deref(), Some("0"));
	assert_eq!(smooth.areas[2].class, None);

	for (agg, options, message) in [
		("AVG", "POPULATION=\"POP\"", "POPULATION works with COUNT or SUM"),
		("COUNT", "POPULATION=\"POP\" DENOMINATOR=ID", "either POPULATION or DENOMINATOR"),
		("COUNT", "POPULATION=\"POP\" PER=500", "PER is 100"),
		("COUNT", "PER=100", "PER needs POPULATION"),
		("COUNT", "SMOOTH", "SMOOTH needs POPULATION"),
	] {
		let cmd = format!("MAP {agg}(ID) AREA :: {{areas.geojson}} : name {options}");
		assert!(parse(&cmd).unwrap_err().message.contains(message));
	}
}

#[test]
fn facility_buffers_count_records_in_both_rings() {
	let dir = std::env::temp_dir().join(format!("epi-facility-buffers-{}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(dir.join("sites.csv"), "LAT,LON,NAME\n0,0.012,East\n0,0,West\n").unwrap();
	std::fs::write(
		dir.join("cases.csv"),
		"LAT,LON\n0,0\n0,0.001\n0,0.006\n0,0.012\n0,0.03\n0,0.04\n",
	)
	.unwrap();
	let mut s = Session::new(dir);
	s.run(&parse(
		"READ {cases.csv}\nMAP POINTS LAT LON CLUSTER FACILITIES={sites.csv} RADIUS=1\n",
	)
	.unwrap())
		.unwrap();
	let m = plot(&s, 0);
	assert_eq!(m.rings.len(), 2);
	assert_eq!(m.sites.len(), 2);
	assert!(m.note.contains("4 of 6 records within 1 km of a facility"));
	assert!(s.output.contains("Facility | Records within 1 km"));
	let west = s.output.find("West     | 3").unwrap();
	let east = s.output.find("East     | 2").unwrap();
	assert!(west < east);
	assert!(s.output.contains("counts in both rows"));
	let error = parse(
		"MAP POINTS LAT LON * AREA FACILITIES={sites.csv} RADIUS=1 RADIUSGROUP=\"West\"",
	)
	.unwrap_err();
	assert!(error.message.contains("either RADIUSGROUP or FACILITIES"));
}

#[test]
fn hotspots_are_only_for_shaded_areas() {
	for cmd in [
		"MAP POINTS LAT LON HOTSPOTS",
		"MAP DOTS(ID) AREA :: {areas.geojson} : name DOTVALUE=1 HOTSPOTS",
	] {
		assert!(parse(cmd).is_err(), "{cmd}");
	}
	let s = run("READ {cases_gps.csv}\nMAP COUNT(ID) VILLAGE :: {villages.geojson} : name HOTSPOTS\n").unwrap();
	let map = plot(&s, 0);
	assert!(map.diverging);
	assert_eq!(map.classes.len(), 7);
	assert_eq!(
		map.areas.iter().find(|a| a.name == "Shadaw").unwrap().value.as_deref(),
		Some("0")
	);
	assert!(s.graphs[0].title.starts_with("Hotspots of "));
	assert!(s.output.contains("| Value | Gi* z | Class"));
	assert!(s.output.contains("some will look significant by chance"));
	let svg = epi_graph::svg(&s.graphs[0], epi_graph::Theme::Light, 900.0, 480.0);
	assert!(svg.contains("Hot 99%") && svg.contains("Cold 99%"));
}

#[test]
fn space_time_clusters_link_cases_and_respect_selection() {
	use epi_data::ColumnData;
	let dir = std::env::temp_dir().join(format!("epi-case-clusters-{}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(dir.join("cases.csv"), "ID,LAT,LON,ONSETDATE\n1,0,0,2026-01-01\n2,0,0.007,2026-01-02\n3,0,0.014,2026-01-03\n4,0,0.014,2026-01-04\n5,1,1,2026-01-05\n6,1,1.005,2026-01-05\n7,0,0.014,2026-01-19\n8,0,0,\n").unwrap();
	let mut s = Session::new(&dir);
	s.run(&parse("READ {cases.csv}\nSELECT ID < 8\nCLUSTERS ClusterID = LAT LON ONSETDATE KM=1 DAYS=14\n").unwrap()).unwrap();
	let ids = |s: &Session| s.data.as_ref().unwrap().column("ClusterID").unwrap().data.clone();
	assert_eq!(
		ids(&s),
		ColumnData::Number(vec![
			Some(1.),
			Some(1.),
			Some(1.),
			Some(1.),
			Some(2.),
			Some(2.),
			None,
			None
		])
	);
	assert!(s
		.output
		.contains("2 clusters, 6 of 7 records in a cluster (within 1 km and 14 days)"));
	assert!(s.output.contains("1 | 4 | 2026-01-01 | 2026-01-04 | 3"));
	s.run(&parse("SELECT\nCLUSTERS ClusterID = LAT LON ONSETDATE KM=1 DAYS=14 MINCASES=3\n")
		.unwrap())
		.unwrap();
	assert_eq!(
		ids(&s),
		ColumnData::Number(vec![
			Some(1.),
			Some(1.),
			Some(1.),
			Some(1.),
			None,
			None,
			None,
			None
		])
	);
	s.run(&parse("SELECT ID = 1\nCLUSTERS ClusterID = LAT LON ONSETDATE KM=1 DAYS=14\n")
		.unwrap())
		.unwrap();
	assert_eq!(
		ids(&s),
		ColumnData::Number(vec![
			None,
			Some(1.),
			Some(1.),
			Some(1.),
			None,
			None,
			None,
			None
		])
	);
	std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn group_rings_skip_missing_and_keep_unringed_points() {
	let dir = std::env::temp_dir().join(format!("epi-group-rings-{}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(dir.join("cases.csv"), "LAT,LON,GroupID\n0,0,1\n0,0.01,1\n1,1,2\n2,2,\n")
		.unwrap();
	let mut s = Session::new(&dir);
	s.run(&parse("READ {cases.csv}\nMAP POINTS LAT LON * GroupID GROUPRINGS\n").unwrap())
		.unwrap();
	let map = plot(&s, 0);
	assert_eq!(map.points.len(), 4);
	assert_eq!(map.rings.len(), 2);
	assert!(map.rings.iter().all(|r| r.len() == 64));
	let h = epi_analysis::map_extras::haversine((0.0, 0.0), (0.0, 0.005));
	for (ring, lat, lon, radius) in
		[(&map.rings[0], 0.0, 0.005, h + 0.1), (&map.rings[1], 1.0, 1.0, 0.2)]
	{
		let north = lat + (radius / 6371.0088).to_degrees();
		let expected = epi_map::mercator(lon, north);
		assert!((ring[0].0 - expected.0).abs() < 1e-10);
		assert!((ring[0].1 - expected.1).abs() < 1e-10);
	}
	assert!(map.note.contains("2 groups ringed"));
	assert!(parse("MAP POINTS LAT LON GROUPRINGS").is_err());
	std::fs::remove_dir_all(dir).unwrap();
}
