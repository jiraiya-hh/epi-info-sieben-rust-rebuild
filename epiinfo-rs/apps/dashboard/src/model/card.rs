//! A card: its command, and what is missing.

use super::*;

impl Card {
	/// An empty card of this kind, with the settings a new one starts with.
	pub fn new(kind: Kind) -> Card {
		let chart = match kind {
			Kind::Chart => "Column",
			Kind::Map => "Shaded areas",
			_ => "",
		};
		Card {
			place: None,
			growth: Default::default(),
			surveillance: Default::default(),
			kind,
			a: String::new(),
			b: String::new(),
			chart: chart.into(),
			interval: String::new(),
			file: String::new(),
			c: String::new(),
			agg: if kind == Kind::Map { "COUNT".into() } else { String::new() },
			background: false,
			filter: String::new(),
			cluster: false,
			dot_value: 1,
			radius: 0.0,
			radius_group: String::new(),
			hotspots: false,
			group_rings: false,
			population_rate: false,
			population: String::new(),
			per: 1000,
			smooth: false,
			facilities: String::new(),
			facility_name: String::new(),
			time_field: String::new(),
			time_step: "Day".into(),
			time_cumulative: true,
			lat: String::new(),
			lon: String::new(),
			point_group: String::new(),
		}
	}

	/// The card's heading.
	pub fn title(&self) -> String {
		let base = self.base_title();
		if self.kind == Kind::Map && self.chart != "Points" && self.hotspots {
			return format!("Hotspots: {base}");
		}
		base
	}

	/// The title made from the card's variables, used when the person gave none.
	pub(super) fn base_title(&self) -> String {
		let (a, b) = (self.a.trim(), self.b.trim());
		match self.kind {
			Kind::Frequency => format!("Frequency of {}", names_in(a).join(" ")),
			Kind::CombinedFrequency => "Combined frequency".into(),
			Kind::Rates if self.surveillance.group.is_empty() => "Rates".into(),
			Kind::Rates => format!("Rates by {}", self.surveillance.group),
			Kind::Aberration => {
				format!(
					"Aberration detection by {}",
					self.surveillance.date_field.trim()
				)
			}
			Kind::Table => format!("{a} by {b}"),
			Kind::Means if b.is_empty() => format!("Mean {a}"),
			Kind::Means => format!("Mean {a} by {b}"),
			Kind::Chart if self.chart == "Growth chart" => {
				format!("Growth chart · {}", self.growth.shown())
			}
			Kind::Chart if self.chart == "Scatter" => format!("{b} by {a}"),
			Kind::Chart if b.is_empty() => format!("{} of {a}", self.chart),
			Kind::Chart => format!("{} of {a} by {b}", self.chart),
			Kind::List => "Line list".into(),
			Kind::Map if self.chart == "Points" && c_empty(&self.c) => {
				"Map of records".into()
			}
			Kind::Map if self.chart == "Points" => {
				format!("Map of records by {}", self.c.trim())
			}
			Kind::Map if self.population_rate && !self.population.trim().is_empty() => {
				format!(
					"Rate per {} by {b}{}",
					thousands(self.per),
					if self.smooth { " (smoothed)" } else { "" }
				)
			}
			Kind::Map if self.agg == "COUNT" => format!("Records by {b}"),
			Kind::Map => format!("{} of {a} by {b}", self.agg),
			Kind::Logistic => {
				format!("Logistic regression of {a} on {}", names_in(b).join(", "))
			}
			Kind::Linear => {
				format!("Linear regression of {a} on {}", names_in(b).join(", "))
			}
		}
	}

	/// What is missing before the card can run.
	pub fn problem(&self) -> Option<&'static str> {
		if self.kind == Kind::Chart && self.chart == "Growth chart" {
			if self.a.is_empty() || self.b.is_empty() {
				return Some("choose age and measurement fields");
			}
			if epi_analysis::graph::size_axis(&self.growth.indicator).is_some()
				&& self.c.is_empty()
			{
				return Some("choose a length or height field");
			}
			if self.growth.id_field.is_empty() || self.growth.child.is_empty() {
				return Some("choose the child ID field and child");
			}
			if self.growth.sex.is_empty() {
				return Some("choose the sex of the reference");
			}
		}
		if self.kind == Kind::Map {
			let points = self.chart == "Points";
			return match (
				self.a.trim().is_empty(),
				self.b.trim().is_empty(),
				self.file.trim().is_empty(),
				self.c.trim().is_empty(),
			) {
				(true, _, _, _) if points => Some("choose the latitude"),
				(_, true, _, _) if points => Some("choose the longitude"),
				_ if points => None,
				(true, _, _, _) => Some("choose the variable to count or sum"),
				(_, true, _, _) => Some("choose the variable naming each area"),
				(_, _, true, _) => {
					Some("choose the map file (.kml, .geojson, .shp)")
				}
				(_, _, _, true) => Some("choose the map's matching attribute"),
				_ if self.chart == "Shaded areas"
					&& self.population_rate && self
					.population
					.trim()
					.is_empty() =>
				{
					Some("choose the population attribute")
				}
				_ => None,
			};
		}
		if self.kind == Kind::CombinedFrequency && self.surveillance.fields.is_empty() {
			return Some("choose at least one field");
		}
		if self.kind == Kind::Rates
			&& (self.surveillance.numerator.field.trim().is_empty()
				|| self.surveillance.denominator.field.trim().is_empty())
		{
			return Some("choose numerator and denominator fields");
		}
		if self.kind == Kind::Rates
			&& (!self.surveillance.multiplier.is_finite()
				|| self.surveillance.multiplier <= 0.0)
		{
			return Some("enter a multiplier greater than zero");
		}
		if self.kind == Kind::Aberration {
			return if self.surveillance.date_field.trim().is_empty() {
				Some("choose a date field")
			} else if self.surveillance.baseline < 2 {
				Some("choose a baseline of at least 2 days")
			} else {
				None
			};
		}
		match (self.kind, self.a.trim().is_empty(), self.b.trim().is_empty()) {
			(Kind::CombinedFrequency | Kind::Rates, _, _) => None,
			(Kind::Logistic | Kind::Linear, true, _) => Some("choose the outcome"),
			(Kind::Logistic | Kind::Linear, _, true) => {
				Some("add at least one exposure")
			}
			(_, true, _) => Some("choose a variable"),
			(Kind::Table, _, true) => Some("choose the outcome"),
			(Kind::Chart, _, true) if self.chart == "Scatter" => {
				Some("choose the second number (up the side)")
			}
			_ => None,
		}
	}

	/// Cards that show a text summary below their graph.
	pub fn shows_graph_text(&self) -> bool {
		self.kind == Kind::Aberration
			|| (self.kind == Kind::Map
				&& ((self.chart == "Points"
					&& self.radius > 0.0 && !self.facilities.trim().is_empty())
					|| (self.chart == "Shaded areas" && self.population_rate)))
	}

	/// The MAP command: points, dot density, or areas shaded by a value.
	pub(super) fn map_command(&self) -> String {
		let (a, b) = (self.a.trim(), self.b.trim());
		let (file, c) = (self.file.trim(), self.c.trim());
		let mut command = if self.chart == "Points" {
			let mut m = format!("MAP POINTS {} {}", name_ref(a), name_ref(b));
			if !c.is_empty() {
				m.push_str(&format!(" * {}", name_ref(c)));
			}
			if !file.is_empty() {
				m.push_str(&format!(" :: {{{file}}}"));
			}
			if self.background {
				m.push_str(" BACKGROUND=STREETS");
			}
			if self.cluster {
				m.push_str(" CLUSTER");
			}
			if self.radius > 0.0 {
				m.push_str(&format!(" RADIUS={}", self.radius));
				if self.facilities.trim().is_empty()
					&& !self.radius_group.trim().is_empty()
				{
					m.push_str(&format!(
						" RADIUSGROUP=\"{}\"",
						self.radius_group.trim().replace('"', "\"\"")
					));
				}
			}
			m
		} else {
			let c = if c.chars().all(|ch| ch.is_alphanumeric() || ch == '_') {
				c.to_string()
			} else {
				format!("\"{c}\"")
			};
			let layer = match (self.lat.trim(), self.lon.trim()) {
				(la, lo) if !la.is_empty() && !lo.is_empty() => {
					let mut layer = format!(
						" POINTS {} {}",
						name_ref(la),
						name_ref(lo)
					);
					if !self.point_group.trim().is_empty() {
						layer.push_str(&format!(
							" * {}",
							name_ref(self.point_group.trim())
						));
					}
					layer
				}
				_ => String::new(),
			};
			let dots = self.chart == "Dot density";
			let agg = if dots { "DOTS" } else { self.agg.as_str() };
			let dot = if dots {
				format!(" DOTVALUE={}", self.dot_value)
			} else {
				String::new()
			};
			format!(
				"MAP {agg}({}) {} :: {{{file}}} : {c}{layer}{}{dot}",
				name_ref(a),
				name_ref(b),
				if self.background { " BACKGROUND=STREETS" } else { "" }
			)
		};
		if self.chart == "Shaded areas" && self.population_rate {
			command.push_str(&format!(
				" POPULATION=\"{}\" PER={}",
				self.population.trim().replace('"', "\"\""),
				self.per,
			));
			if self.smooth {
				command.push_str(" SMOOTH");
			}
		}
		if self.chart == "Shaded areas" && self.hotspots {
			command.push_str(" HOTSPOTS");
		}
		if self.chart == "Points" && !c.is_empty() && self.group_rings {
			command.push_str(" GROUPRINGS");
		}
		let file = self.facilities.trim();
		let name = self.facility_name.trim();
		if !file.is_empty() {
			command.push_str(&format!(" FACILITIES={{{file}}}"));
			if !name.is_empty() {
				command.push_str(&format!(
					" FACILITYNAME=\"{}\"",
					name.replace('"', "\"\"")
				));
			}
		}
		command
	}

	/// The Analysis command.
	pub fn command(&self) -> String {
		let (names, terms) = (self.a.trim(), self.b.trim());
		let (a, b) = (name_or_none(names), name_or_none(terms));
		match self.kind {
			Kind::Frequency => format!("FREQ {names}"),
			Kind::CombinedFrequency | Kind::Rates | Kind::Aberration => String::new(),
			Kind::Table => format!("TABLES {a} {b}"),
			Kind::Means if b.is_empty() => format!("MEANS {a}"),
			Kind::Means => format!("MEANS {a} {b}"),
			Kind::List => format!("LIST {names}"),
			Kind::Logistic => format!("LOGISTIC {a} = {terms}"),
			Kind::Linear => format!("REGRESS {a} = {terms}"),
			Kind::Map => self.map_command(),
			Kind::Chart => {
				if self.chart == "Growth chart" {
					let size = if epi_analysis::graph::size_axis(
						&self.growth.indicator,
					)
					.is_some()
					{
						name_or_none(self.c.trim())
					} else {
						String::new()
					};
					let mut command = format!(
						"GRAPH {a} {b} {size} GRAPHTYPE=\"Growth chart\""
					);
					let g = &self.growth;
					for (key, value) in [
						("IDFIELD", &g.id_field),
						("CHILD", &g.child),
						("REFERENCE", &g.reference),
						("INDICATOR", &g.indicator),
						("SEX", &g.sex),
						("CHILDNAME", &g.name),
					]
					.into_iter()
					.filter(|(key, value)| {
						*key != "CHILDNAME" || !value.is_empty()
					}) {
						command.push_str(&format!(
							" {key}=\"{}\"",
							value.replace('"', "\"\"")
						));
					}
					return command;
				}
				// a scatter's two numbers are both main variables
				let mut c = if self.chart == "Scatter" {
					format!("GRAPH {a} {b}")
				} else if b.is_empty() {
					format!("GRAPH {a}")
				} else {
					format!("GRAPH {a} * {b}")
				};
				c.push_str(&format!(" GRAPHTYPE=\"{}\"", self.chart));
				if self.chart == "Epi Curve" && !self.interval.trim().is_empty() {
					c.push_str(&format!(
						" INTERVAL=\"{}\"",
						self.interval.trim()
					));
				}
				c
			}
		}
	}

	pub(crate) fn period_start(&self, date: Date) -> Date {
		match self.time_step.as_str() {
			"Week" => Date { days: date.days - (date.days + 3).rem_euclid(7) },
			"Month" => {
				let (y, m, _) = date.ymd();
				Date::from_ymd(y, m, 1).unwrap_or(date)
			}
			_ => date,
		}
	}

	pub(super) fn next_period(&self, date: Date) -> Date {
		match self.time_step.as_str() {
			"Week" => Date { days: date.days + 7 },
			"Month" => {
				let (y, m, _) = date.ymd();
				Date::from_ymd(if m == 12 { y + 1 } else { y }, m % 12 + 1, 1)
					.unwrap_or(date)
			}
			_ => Date { days: date.days + 1 },
		}
	}

	pub(crate) fn time_periods(&self, dates: &[Date]) -> Vec<Date> {
		let (Some(first), Some(last)) = (dates.first(), dates.last()) else {
			return Vec::new();
		};
		let (mut date, last) = (self.period_start(*first), self.period_start(*last));
		let mut periods = vec![date];
		while date < last && periods.len() < 10_000 {
			date = self.next_period(date);
			periods.push(date);
		}
		periods
	}

	/// Add this playback step to the card's own filter, leaving the saved filter intact.
	pub(crate) fn time_filter(&self, start: Date) -> String {
		let field = name_ref(self.time_field.trim());
		let end = self.next_period(start);
		let upper = format!("{field} < TXTTODATE(\"{end}\")");
		let time = if self.time_cumulative {
			upper
		} else {
			format!("({field} >= TXTTODATE(\"{start}\") AND {upper})")
		};
		if self.filter.trim().is_empty() {
			time
		} else {
			format!("({}) AND {time}", self.filter.trim())
		}
	}

	/// A map card from MAP (areas), with the points layer if there is one.
	pub(super) fn from_map_areas(m: &MapAreasSpec) -> Card {
		let MapAreasSpec {
			agg,
			var,
			key,
			shapes,
			feature_key,
			background,
			points,
			dot_value,
			..
		} = m;
		let (lat, lon, point_group) = points
			.as_ref()
			.map(|(a, b, g)| (a.clone(), b.clone(), g.clone().unwrap_or_default()))
			.unwrap_or_default();
		Card {
			a: var.clone(),
			b: key.clone(),
			file: shapes.clone(),
			facilities: m.facilities.clone().unwrap_or_default(),
			facility_name: m.facility_name.clone().unwrap_or_default(),
			c: feature_key.clone(),
			chart: if dot_value.is_some() {
				"Dot density".into()
			} else {
				"Shaded areas".into()
			},
			agg: agg.clone(),
			background: *background,
			dot_value: dot_value.unwrap_or(1),
			hotspots: m.hotspots,
			population_rate: m.population.is_some(),
			population: m.population.clone().unwrap_or_default(),
			per: m.per,
			smooth: m.smooth,
			lat,
			lon,
			point_group,
			..Card::new(Kind::Map)
		}
	}

	/// A card from a command of a saved dashboard (None: not a card).
	pub(super) fn from_stmt(s: &Stmt) -> Option<Card> {
		Some(match s {
			Stmt::Freq { vars, .. } => {
				Card { a: names_text(vars), ..Card::new(Kind::Frequency) }
			}
			Stmt::Tables(TablesSpec { exposure, outcome, .. }) => Card {
				a: exposure.clone(),
				b: outcome.clone(),
				..Card::new(Kind::Table)
			},
			Stmt::Means { var, by, .. } => Card {
				a: var.clone(),
				b: by.clone().unwrap_or_default(),
				..Card::new(Kind::Means)
			},
			Stmt::List { vars, .. } => {
				Card { a: names_text(vars), ..Card::new(Kind::List) }
			}
			Stmt::MapAreas(m) => Card::from_map_areas(m),
			Stmt::MapPoints(MapPointsSpec {
				lat,
				lon,
				group,
				shapes,
				background,
				cluster,
				radius,
				radius_group,
				group_rings,
				facilities,
				facility_name,
				..
			}) => Card {
				a: lat.clone(),
				b: lon.clone(),
				c: group.clone().unwrap_or_default(),
				file: shapes.clone().unwrap_or_default(),
				chart: "Points".into(),
				background: *background,
				cluster: *cluster,
				radius: radius.unwrap_or(0.0),
				radius_group: radius_group.clone().unwrap_or_default(),
				group_rings: *group_rings,
				facilities: facilities.clone().unwrap_or_default(),
				facility_name: facility_name.clone().unwrap_or_default(),
				..Card::new(Kind::Map)
			},
			Stmt::Graph(g) => Card {
				c: g.more.get(1).cloned().unwrap_or_default(),
				growth: g.growth.clone(),
				a: g.var.clone(),
				b: g.more
					.first()
					.cloned()
					.or_else(|| g.by.clone())
					.unwrap_or_default(),
				chart: g.kind.clone(),
				interval: g.interval.clone().unwrap_or_default(),
				..Card::new(Kind::Chart)
			},
			Stmt::Logistic(LogisticSpec {
				outcome,
				terms,
				match_var: None,
				weight: None,
				..
			}) => Card {
				a: outcome.clone(),
				b: terms_text(terms),
				..Card::new(Kind::Logistic)
			},
			Stmt::Regress { outcome, terms, weight: None, .. } => Card {
				a: outcome.clone(),
				b: terms_text(terms),
				..Card::new(Kind::Linear)
			},
			_ => return None,
		})
	}
}
