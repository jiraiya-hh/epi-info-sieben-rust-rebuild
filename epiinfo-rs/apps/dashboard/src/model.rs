//! A dashboard: one data source, recoded variables, an optional filter,
//! and cards. Each card is one Analysis command (with its own filter if
//! it has one), so a dashboard is saved as an Analysis program (READ, the
//! recodes, SELECT, then the cards) that the Analysis window can also run,
//! and every number matches Analysis.

mod card;
mod recode;
mod store;

#[cfg(test)]
use store::{restore_filter, select};

use epi_analysis::program::interp::ReadPreview;
use epi_analysis::program::{
	name_ref, parse, LogisticSpec, MapAreasSpec, MapPointsSpec, Session, Stmt, TablesSpec,
};
use epi_data::{ColumnData, Date};
use std::path::{Path, PathBuf};

/// Opening a program that reads no data: plain words and what to do next.
pub const NOT_A_DASHBOARD: &str =
	"this is an Analysis program, not a saved dashboard (it opens no data). \
	Open it in Analysis, or choose a dashboard you saved here";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
	Frequency,
	CombinedFrequency,
	Rates,
	Aberration,
	Table,
	Means,
	Chart,
	List,
	Map,
	/// LOGISTIC outcome = exposures (Epi Info's Logistic Regression gadget).
	Logistic,
	/// REGRESS outcome = exposures (Linear Regression gadget).
	Linear,
}

impl Kind {
	pub const ALL: [Kind; 11] = [
		Kind::Frequency,
		Kind::CombinedFrequency,
		Kind::Rates,
		Kind::Aberration,
		Kind::Table,
		Kind::Means,
		Kind::Chart,
		Kind::Map,
		Kind::List,
		Kind::Logistic,
		Kind::Linear,
	];

	pub fn label(self) -> &'static str {
		match self {
			Kind::Frequency => "Frequency",
			Kind::CombinedFrequency => "Combined frequency",
			Kind::Rates => "Rates",
			Kind::Aberration => "Aberration detection",
			Kind::Table => "Table (2×2 / M×N)",
			Kind::Means => "Means",
			Kind::Chart => "Chart",
			Kind::List => "Line list",
			Kind::Map => "Map",
			Kind::Logistic => "Logistic regression",
			Kind::Linear => "Linear regression",
		}
	}
}

/// Map card types.
pub const MAPS: [&str; 3] = ["Shaded areas", "Dot density", "Points"];
/// How shaded areas sum up the records.
pub const AGGS: [&str; 5] = ["COUNT", "SUM", "AVG", "MIN", "MAX"];

/// Chart types offered (GRAPHTYPE values).
pub const CHARTS: [&str; 9] = [
	"Epi Curve",
	"Column",
	"Bar",
	"Pie",
	"Line",
	"Area",
	"Scatter",
	"Box Plot",
	"Growth chart",
];

/// A card's rectangle in dashboard grid units.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
	pub col: u8,
	pub row: u16,
	pub w: u8,
	pub h: u16,
}

impl Place {
	fn bottom(self) -> u32 {
		u32::from(self.row) + u32::from(self.h)
	}

	fn overlaps(self, other: Self) -> bool {
		self.col < other.col + other.w
			&& other.col < self.col + self.w
			&& u32::from(self.row) < other.bottom()
			&& u32::from(other.row) < self.bottom()
	}
}

fn first_free(placed: &[Place]) -> Option<Place> {
	(0..=u16::MAX)
		.flat_map(|row| (0..=6).map(move |col| Place { col, row, w: 6, h: 10 }))
		.find(|p| placed.iter().all(|q| !p.overlaps(*q)))
}

// The changed card comes first, followed by the others in reading order.
fn compact_places(places: &mut [Place]) -> Option<()> {
	for i in 0..places.len() {
		let (earlier, rest) = places.split_at_mut(i);
		let p = &mut rest[0];
		while let Some(bottom) =
			earlier.iter().filter(|q| p.overlaps(**q)).map(|q| q.bottom()).max()
		{
			p.row = bottom.try_into().ok()?;
		}
	}
	let mut order: Vec<_> = (0..places.len()).collect();
	order.sort_by_key(|&i| places[i].row);
	for i in order {
		let (earlier, rest) = places.split_at_mut(i);
		let (p, later) = rest.split_first_mut()?;
		while p.row > 0 {
			let above = Place { row: p.row - 1, ..*p };
			if earlier.iter().chain(later.iter()).any(|q| above.overlaps(*q)) {
				break;
			}
			*p = above;
		}
	}
	Some(())
}

/// One card.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
	pub place: Option<Place>,
	pub growth: epi_analysis::program::parser::GrowthSettings,
	pub surveillance: crate::surveillance::Settings,
	pub kind: Kind,
	/// The variable (Frequency, Means, Chart), exposure (Table), or the
	/// variables, space-separated (List).
	pub a: String,
	/// Outcome (Table), group (Means), split by (Chart); may be empty.
	pub b: String,
	/// Chart type.
	pub chart: String,
	/// Epi curve interval, e.g. "1 day".
	pub interval: String,
	/// Map: the boundary file; the areas' key attribute (shaded) or the
	/// group variable (points); COUNT/SUM/AVG/MIN/MAX.
	pub file: String,
	pub c: String,
	pub agg: String,
	/// Map: OpenStreetMap under it.
	pub background: bool,
	/// This card only: a condition added to the dashboard's filter.
	pub filter: String,
	/// Map: nearby points as one circle with their number.
	pub cluster: bool,
	/// Dot-density map: records represented by one dot.
	pub dot_value: usize,
	/// Points map: ring radius in kilometres, and the one group at their centres.
	pub radius: f64,
	pub radius_group: String,
	pub hotspots: bool,
	pub group_rings: bool,
	pub population_rate: bool,
	pub population: String,
	pub per: u32,
	pub smooth: bool,
	pub facilities: String,
	pub facility_name: String,
	/// Points map: playback date field, calendar step, and cumulative/one-period mode.
	pub time_field: String,
	pub time_step: String,
	pub time_cumulative: bool,
	/// Shaded map: the records as points on top (latitude, longitude).
	pub lat: String,
	pub lon: String,
	pub point_group: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Dashboard {
	/// The data file, as typed.
	pub source: String,
	/// Form, table or sheet.
	pub form: String,
	/// The row with the headings, when it is not the first (HEADER=).
	pub heading: Option<usize>,
	/// New variables made from others (Epi Info's Defined Variables).
	pub recodes: Vec<Recode>,
	/// A SELECT condition, e.g. AGE > 15 AND ILL = (+).
	pub filter: String,
	pub cards: Vec<Card>,
}

impl Dashboard {
	/// Fill missing places and return the last original card’s new index.
	pub fn place_cards(&mut self) -> Option<usize> {
		let mut placed: Vec<_> = self.cards.iter().filter_map(|c| c.place).collect();
		for card in self.cards.iter_mut().filter(|c| c.place.is_none()) {
			card.place = first_free(&placed);
			placed.extend(card.place);
		}
		let last = self.cards.last().and_then(|c| c.place);
		self.sort_cards();
		self.cards.iter().position(|c| c.place == last)
	}

	pub fn reset_places(&mut self) {
		for card in &mut self.cards {
			card.place = None;
		}
		self.place_cards();
	}

	fn sort_cards(&mut self) {
		self.cards.sort_by_key(|c| c.place.map(|p| (p.row, p.col)));
	}

	fn restore_places(&mut self) {
		let places: Vec<_> = self.cards.iter().filter_map(|c| c.place).collect();
		let overlap = places
			.iter()
			.enumerate()
			.any(|(i, p)| places[..i].iter().any(|q| p.overlaps(*q)));
		if overlap && !self.settle_places(None) {
			for card in &mut self.cards {
				card.place = None;
			}
		}
		if places.len() == self.cards.len() {
			self.place_cards();
		}
	}

	pub fn settle_places(&mut self, changed: Option<(usize, Place)>) -> bool {
		let mut order: Vec<_> = self
			.cards
			.iter()
			.enumerate()
			.filter_map(|(i, c)| {
				let place = changed
					.filter(|&(j, _)| j == i)
					.map(|(_, p)| p)
					.or(c.place)?;
				Some((i, place))
			})
			.collect();
		order.sort_by_key(|(i, p)| (Some(*i) != changed.map(|(j, _)| j), p.row, p.col));
		let mut places: Vec<_> = order.iter().map(|(_, p)| *p).collect();
		if compact_places(&mut places).is_none() {
			return false;
		}
		for ((i, _), place) in order.into_iter().zip(places) {
			self.cards[i].place = Some(place);
		}
		self.sort_cards();
		true
	}
}

/// A name as the command writes it; nothing when none was chosen.
fn name_or_none(name: &str) -> String {
	if name.is_empty() {
		String::new()
	} else {
		name_ref(name)
	}
}

/// Names as a command lists them. `*` and `Q*` are patterns, not names.
pub fn names_text(names: &[String]) -> String {
	let text = |n: &String| if n.contains('*') { n.clone() } else { name_ref(n) };
	names.iter().map(text).collect::<Vec<_>>().join(" ")
}

/// The words of a list of names, for reading: `AGE [First Name]` gives AGE and
/// First Name.
pub fn names_in(text: &str) -> Vec<String> {
	let mut words = vec![String::new()];
	let mut open = 0;
	for c in text.chars() {
		match c {
			'[' if open == 0 => open = 1,
			']' if open == 1 => open = 0,
			c if c.is_whitespace() && open == 0 => words.push(String::new()),
			c => {
				open += i32::from(c == '[') - i32::from(c == ']');
				words.last_mut().expect("starts with one").push(c);
			}
		}
	}
	words.retain(|w| !w.is_empty());
	words
}

/// Regression terms as typed: AGE (GROUP) VANILLA*SEX.
fn terms_text(terms: &[epi_analysis::TermSpec]) -> String {
	terms.iter()
		.map(|t| {
			t.vars.iter()
				.map(
					|(v, cat)| {
						if *cat {
							format!("({})", name_ref(v))
						} else {
							name_ref(v)
						}
					},
				)
				.collect::<Vec<_>>()
				.join("*")
		})
		.collect::<Vec<_>>()
		.join(" ")
}

/// A new variable, as Epi Info's Defined Variables gadget makes them
/// (user guide ch. 8, "Creating a New Variable"):
///
/// - [`How::Ranges`], "With Recoded Value": each row gives a value for a
///   range of `source` (From up to, not including, To; LOVALUE and HIVALUE
///   for no limit) or for one value (To empty); records matching no row get
///   `otherwise` (when the source has a value).
/// - [`How::Expression`], "Simple Assignment" and "Assigned Expression":
///   `expr`, e.g. `AGE` or `YEARS(DOB, VISITDATE)`.
/// - [`How::Conditional`], "Conditional Assignment": each row is (a
///   condition, unused, a value); the first that holds wins; `otherwise`
///   for the rest.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Recode {
	pub nearest: Nearest,
	pub clusters: ClusterFields,
	pub how: How,
	pub name: String,
	pub source: String,
	/// (from, to, value), or (condition, "", value).
	pub rows: Vec<(String, String, String)>,
	pub otherwise: String,
	/// How::Expression: the formula.
	pub expr: String,
	/// The new variable holds numbers (else text).
	pub numeric: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Nearest {
	pub lat: String,
	pub lon: String,
	pub file: String,
	pub name_field: String,
	pub name_variable: String,
}

impl Nearest {
	fn statement(&self, name: &str) -> String {
		let mut o = format!("NEAREST {name}");
		if !self.name_variable.trim().is_empty() {
			o.push_str(&format!(" {}", self.name_variable.trim()));
		}
		o.push_str(&format!(
			" = {} {} :: {{{}}}",
			name_ref(self.lat.trim()),
			name_ref(self.lon.trim()),
			self.file.trim()
		));
		if !self.name_field.trim().is_empty() {
			o.push_str(&format!(
				" FACILITYNAME=\"{}\"",
				self.name_field.trim().replace('"', "\"\"")
			));
		}
		o.push('\n');
		o
	}
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClusterFields {
	pub lat: String,
	pub lon: String,
	pub date: String,
	pub km: f64,
	pub days: u32,
	pub min_cases: u32,
}

impl ClusterFields {
	fn statement(&self, name: &str) -> String {
		format!(
			"CLUSTERS {name} = {} {} {} KM={} DAYS={} MINCASES={}\n",
			name_ref(self.lat.trim()),
			name_ref(self.lon.trim()),
			name_ref(self.date.trim()),
			self.km,
			self.days,
			self.min_cases
		)
	}
}

impl Default for ClusterFields {
	fn default() -> Self {
		Self {
			lat: String::new(),
			lon: String::new(),
			date: String::new(),
			km: 1.0,
			days: 14,
			min_cases: 2,
		}
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum How {
	#[default]
	Ranges,
	Expression,
	Conditional,
	Nearest,
	Clusters,
}

impl How {
	pub const ALL: [How; 5] =
		[How::Ranges, How::Expression, How::Conditional, How::Nearest, How::Clusters];
	pub fn label(self) -> &'static str {
		match self {
			How::Ranges => "Recoded values",
			How::Expression => "Expression",
			How::Conditional => "Conditions",
			How::Nearest => "Distance to nearest facility",
			How::Clusters => "Space-time cluster",
		}
	}
	fn key(self) -> &'static str {
		match self {
			How::Ranges => "ranges",
			How::Expression => "expression",
			How::Conditional => "conditional",
			How::Nearest => "nearest",
			How::Clusters => "clusters",
		}
	}
}

/// Words of the Analysis language, not to be used as a variable's name.
const RESERVED: &[&str] = &[
	"AND",
	"OR",
	"NOT",
	"XOR",
	"MOD",
	"LIKE",
	"IF",
	"THEN",
	"ELSE",
	"END",
	"END-IF",
	"ASSIGN",
	"LET",
	"DEFINE",
	"SELECT",
	"READ",
	"RELATE",
	"MERGE",
	"WRITE",
	"RECODE",
	"FREQ",
	"TABLES",
	"MEANS",
	"LOGISTIC",
	"REGRESS",
	"KMSURVIVAL",
	"COXPH",
	"MATCH",
	"GRAPH",
	"MAP",
	"LIST",
	"SORT",
	"TYPEOUT",
	"SET",
	"DIALOG",
	"DELETE",
	"UNDELETE",
	"QUIT",
	"SUMMARIZE",
	"DISPLAY",
	"HIDE",
	"UNHIDE",
	"UNDEFINE",
	"HEADER",
	"ROUTEOUT",
	"CLOSEOUT",
	"CANCEL",
	"SYSTEMDATE",
	"SYSTEMTIME",
];

/// The line above a card's own SELECT in a saved dashboard.
const CARD_FILTER_MARK: &str = "* For the next card only:";

/// The line that keeps a recode's settings in a saved dashboard.
const RECODE_MARK: &str = "* Recoded variable: ";
const TIME_MARK: &str = "* Map time playback: ";

const PLACE_MARK: &str = "* Card place: ";

/// The parse error of expression `e`, called `what` in the message.
fn expr_problem(e: &str, what: &str) -> Option<String> {
	epi_analysis::program::parse_expr(e).err().map(|err| format!("{what} {e}: {}", err.message))
}

/// What one card shows after a run.
#[derive(Debug, Clone, Default)]
pub struct CardOut {
	pub children: Vec<String>,
	/// Values available for a point map's radius-group picker.
	pub groups: Vec<String>,
	/// Dates available for a point map's playback slider.
	pub times: Vec<Date>,
	pub list: Option<epi_analysis::program::interp::ListOutput>,
	pub frequencies: Vec<epi_analysis::report::FrequencyOutput>,
	pub text: String,
	pub graphs: Vec<epi_graph::Chart>,
	pub error: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Results {
	/// Records read, and those the filter keeps.
	pub total: usize,
	pub shown: usize,
	pub cards: Vec<CardOut>,
	/// The data's variables, for the card pickers (recoded ones too).
	pub vars: Vec<String>,
	pub date_vars: Vec<String>,
	/// Per recode: why it could not run.
	pub recode_errors: Vec<Option<String>>,
	/// How dates written 05/02/2026 were read, when it matters.
	pub date_notes: Vec<String>,
}

fn c_empty(s: &str) -> bool {
	s.trim().is_empty()
}

/// A dashboard file's folder, for relative READ paths.
pub fn base_of(file: &str) -> PathBuf {
	let p = epi_data::resolve(&std::env::current_dir().unwrap_or_default(), file.trim());
	p.parent().map(Path::to_path_buf).unwrap_or_default()
}

#[cfg(test)]
mod name_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod recode_tests;

#[cfg(test)]
mod map_tests;

#[test]
fn places_round_trip() {
	let place = Place { col: 3, row: 7, w: 8, h: 5 };
	let mut d = Dashboard::from_program("READ {cases.csv}\nFREQ ILL\n").unwrap();
	d.cards[0].place = Some(place);
	let p = d.to_program();
	assert!(p.contains("* Card place: {\"col\":3,\"row\":7,\"w\":8,\"h\":5}"));
	assert_eq!(Dashboard::from_program(&p).unwrap().cards[0].place, Some(place));
}

#[test]
fn missing_and_bad_places_get_defaults() {
	let p = "READ {cases.csv}\nFREQ ILL\n* Card place: broken\nFREQ AGE\nLIST NAME\n";
	let mut d = Dashboard::from_program(p).unwrap();
	assert!(d.cards.iter().all(|c| c.place.is_none()));
	d.place_cards();
	let positions: Vec<_> = d.cards.iter().map(|c| c.place.unwrap()).collect();
	assert_eq!(
		positions,
		[
			Place { col: 0, row: 0, w: 6, h: 10 },
			Place { col: 6, row: 0, w: 6, h: 10 },
			Place { col: 0, row: 10, w: 6, h: 10 },
		]
	);
}

#[test]
fn a_moved_card_pushes_others_down() {
	let mut d = Dashboard::from_program("READ {cases.csv}\nFREQ ILL\nFREQ AGE\n").unwrap();
	d.place_cards();
	assert!(d.settle_places(Some((1, d.cards[0].place.unwrap()))));
	assert_eq!(d.cards[0].a, "AGE");
	let (moved, pushed) = (d.cards[0].place.unwrap(), d.cards[1].place.unwrap());
	assert_eq!(pushed.row, 10);
	assert!(!moved.overlaps(pushed));
}

#[test]
fn compaction_closes_gaps() {
	let p = Place { col: 0, row: 6, w: 6, h: 4 };
	let mut places = [p, Place { row: 20, ..p }];
	compact_places(&mut places).unwrap();
	assert_eq!(places.map(|p| p.row), [0, 4]);
}

#[cfg(test)]
#[test]
fn facility_settings_round_trip() {
	let source = "READ {cases.csv}\nMAP POINTS LAT LON FACILITIES={facilities.csv} FACILITYNAME=\"Facility label\"\nMAP COUNT(ID) AREA :: {areas.geojson} : name FACILITIES={facilities.csv}\n";
	let mut dash = Dashboard::from_program(source).unwrap();
	dash.place_cards();
	assert_eq!(dash.cards.len(), 2);
	assert_eq!(dash.cards[0].facility_name, "Facility label");
	assert_eq!(dash.cards[1].facilities, "facilities.csv");
	let saved = dash.to_program();
	assert_eq!(Dashboard::from_program(&saved).unwrap(), dash);
}

#[cfg(test)]
#[test]
fn nearest_defined_variable_round_trip() {
	let mut dashboard = Dashboard::from_program("READ {cases.csv}\nMEANS DistKm ILL").unwrap();
	dashboard.recodes.push(Recode {
		how: How::Nearest,
		name: "DistKm".into(),
		nearest: Nearest {
			lat: "LAT".into(),
			lon: "LON".into(),
			file: "facilities.csv".into(),
			name_field: "name".into(),
			name_variable: "NearestFacility".into(),
		},
		..Default::default()
	});
	dashboard.place_cards();
	let saved = dashboard.to_program();
	assert!(saved.contains("NEAREST DistKm NearestFacility = LAT LON :: {facilities.csv} FACILITYNAME=\"name\""));
	assert_eq!(Dashboard::from_program(&saved).unwrap(), dashboard);
}

#[test]
fn population_rates_and_facility_buffers_round_trip() {
	let source = r#"READ {cases.csv}
MAP COUNT(ID) AREA :: {areas.geojson} : NAME POPULATION="POP" PER=100000 SMOOTH
MAP POINTS LAT LON RADIUS=2 FACILITIES={facilities.csv} FACILITYNAME="NAME"
"#;
	let d = Dashboard::from_program(source).unwrap();
	let area = &d.cards[0];
	assert!(area.population_rate && area.smooth);
	assert_eq!((area.population.as_str(), area.per), ("POP", 100000));
	let points = &d.cards[1];
	assert_eq!((points.facilities.as_str(), points.radius), ("facilities.csv", 2.0));
	let p = d.to_program();
	assert!(p.contains(r#"POPULATION="POP" PER=100000 SMOOTH"#), "{p}");
	assert!(p.contains(r#"RADIUS=2 FACILITIES={facilities.csv} FACILITYNAME="NAME""#), "{p}");
	assert_eq!(Dashboard::from_program(&p).unwrap(), d);
}

/// 100000 -> "100,000" for card titles.
fn thousands(n: u32) -> String {
	let digits = n.to_string();
	let mut out = String::new();
	for (i, c) in digits.chars().enumerate() {
		if i > 0 && (digits.len() - i).is_multiple_of(3) {
			out.push(',');
		}
		out.push(c);
	}
	out
}

#[cfg(test)]
#[test]
fn hotspots_and_cluster_rings_round_trip() {
	let mut dashboard = Dashboard::from_program(
		"READ {cases.csv}\nMAP COUNT(ID) AREA :: {areas.geojson} : name HOTSPOTS\nMAP POINTS LAT LON * ClusterID GROUPRINGS\n"
	).unwrap();
	assert!(dashboard.cards[0].hotspots && dashboard.cards[1].group_rings);
	dashboard.recodes.push(Recode {
		name: "ClusterID".into(),
		how: How::Clusters,
		clusters: ClusterFields {
			lat: "LAT".into(),
			lon: "LON".into(),
			date: "ONSETDATE".into(),
			..Default::default()
		},
		..Default::default()
	});
	dashboard.place_cards();
	let saved = dashboard.to_program();
	assert!(saved.contains("CLUSTERS ClusterID = LAT LON ONSETDATE KM=1 DAYS=14 MINCASES=2"));
	assert!(saved.contains(": name HOTSPOTS"));
	assert!(saved.contains("* ClusterID GROUPRINGS"));
	assert_eq!(Dashboard::from_program(&saved).unwrap(), dashboard);
}
