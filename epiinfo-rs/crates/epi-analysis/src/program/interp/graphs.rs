//! GRAPH, MAP, NEAREST and CLUSTERS.

use super::*;

impl Session {
	/// GRAPH ... GRAPHTYPE="Scatter": X against Y.
	pub(super) fn graph_scatter(
		&mut self,
		line: usize,
		g: &super::super::parser::GraphSpec,
		cur: &Dataset,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let y = g.more.first().or(g.by.as_ref()).ok_or_else(|| {
			fail(
				"a scatter needs two variables, e.g. GRAPH AGE WEIGHT GRAPHTYPE=\"Scatter\""
					.into(),
			)
		})?;
		let (mut chart, missing) =
			crate::graph::scatter(cur, &g.var, y).map_err(|e| fail(e.to_string()))?;
		if let Some(t) = &g.title {
			chart.title = t.clone();
		}
		if let Some(t) = &g.x_title {
			chart.x_title = t.clone();
		}
		if let Some(t) = &g.y_title {
			chart.y_title = t.clone();
		}
		let n = match &chart.kind {
			epi_graph::Kind::Scatter { points, .. } => points.len(),
			_ => 0,
		};
		let note = if missing > 0 {
			format!(" ({missing} with a missing value left out)")
		} else {
			String::new()
		};
		self.say(format!("\n  {}\n  {n} records plotted{note}\n", chart.title));
		self.add_graph(chart);
		Ok(())
	}

	/// Normal Q–Q plots, with optional groups and one graph per stratum.
	pub(super) fn graph_qq(
		&mut self,
		line: usize,
		g: &super::super::parser::GraphSpec,
		cur: &Dataset,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let parts = match &g.strata {
			None => vec![(String::new(), cur.clone())],
			Some(sv) => graph_strata(line, cur, sv)?,
		};
		for (stratum, data) in parts {
			let (charts, missing) =
				crate::graph::normal_qq(&data, &g.var, g.by.as_deref())
					.map_err(|e| fail(e.to_string()))?;
			for mut chart in charts {
				let n = match &chart.kind {
					epi_graph::Kind::Scatter { points, .. } => points.len(),
					_ => 0,
				};
				if let Some(t) = &g.title {
					chart.title = t.clone();
				}
				if !stratum.is_empty() {
					chart.title = format!("{} ({stratum})", chart.title);
				}
				if let Some(t) = &g.x_title {
					chart.x_title = t.clone();
				}
				if let Some(t) = &g.y_title {
					chart.y_title = t.clone();
				}
				let note = if missing > 0 {
					format!(" ({missing} with a missing value left out)")
				} else {
					String::new()
				};
				self.say(format!(
					"\n  {}\n  {n} records plotted{note}\n",
					chart.title
				));
				self.add_graph(chart);
			}
		}
		Ok(())
	}

	/// Graph command (one arm of `exec`).
	pub(super) fn cmd_graph(
		&mut self,
		line: usize,
		g: &super::super::parser::GraphSpec,
	) -> Result<(), RunError> {
		let fail = |message: String| RunError { line, message };
		let cur = self.current(line)?;
		// WEIGHTVAR: frequency weights, as for FREQ and TABLES
		let cur = weighted(cur, &g.weight).map_err(&fail)?;
		use crate::graph::CountChart;
		let kind = g.kind.to_ascii_lowercase().replace([' ', '-', '–'], "");
		let count_chart = match kind.as_str() {
			"column" => Some(CountChart::Column),
			"stackedcolumn" => Some(CountChart::StackedColumn),
			"bar" => Some(CountChart::Bar),
			"line" => Some(CountChart::Line),
			"area" => Some(CountChart::Area),
			"pie" => Some(CountChart::Pie),
			_ => None,
		};
		if matches!(kind.as_str(), "normalqq" | "qq" | "qqplot") {
			return self.graph_qq(line, g, &cur);
		}
		if kind == "growthchart" {
			let (chart, note) = crate::graph::growth_chart(&cur, g).map_err(fail)?;
			self.say(format!("\n  {}\n  {note}\n", chart.title));
			self.add_graph(chart);
			return Ok(());
		}
		if kind == "scatter" {
			return self.graph_scatter(line, g, &cur);
		}
		if count_chart.is_none()
			&& !matches!(kind.as_str(), "epicurve" | "histogram" | "boxplot")
		{
			self.say(format!(
				"\n  (GRAPH type \"{}\" is not drawn yet; skipped)\n",
				g.kind
			));
			return Ok(());
		}
		let interval = match &g.interval {
			Some(i) => {
				Some(crate::graph::Interval::parse(i).ok_or_else(|| {
					fail(format!("INTERVAL=\"{i}\" needs a count and unit, e.g. \"6 Hours\""))
				})?)
			}
			None => None,
		};
		// a box plot by STRATAVAR alone: the groups side by side in one
		// chart, easier to compare than one chart each
		if kind == "boxplot" && g.by.is_none() && g.strata.is_some() {
			let side = super::super::parser::GraphSpec {
				by: g.strata.clone(),
				strata: None,
				..g.clone()
			};
			return self.cmd_graph(line, &side);
		}
		// one graph per stratum
		let parts: Vec<(String, Dataset)> = match &g.strata {
			None => vec![(String::new(), cur)],
			Some(sv) => graph_strata(line, &cur, sv)?,
		};
		for (stratum, d) in parts {
			let made = if kind == "boxplot" {
				crate::graph::box_plot(&d, &g.var, g.by.as_deref())
			} else if matches!(kind.as_str(), "epicurve" | "histogram") {
				crate::graph::epi_curve(
					&d,
					&g.var,
					g.by.as_deref(),
					interval,
					g.start.as_deref(),
				)
			} else {
				crate::graph::counts(
					&d,
					&g.var,
					g.by.as_deref(),
					count_chart.expect("checked"),
				)
			};
			let mut gr = made.map_err(|e| fail(e.to_string()))?;
			if let Some(t) = &g.title {
				gr.chart.title = t.clone();
			}
			if !stratum.is_empty() {
				gr.chart.title = format!("{} ({stratum})", gr.chart.title);
			}
			if let Some(t) = &g.x_title {
				gr.chart.x_title = t.clone();
			}
			if let Some(t) = &g.y_title {
				gr.chart.y_title = t.clone();
			}
			self.say(format!("\n  {}\n{}", gr.chart.title, crate::graph::table(&gr)));
			if interval.is_some_and(|i| i.unit == crate::graph::Unit::Weeks) {
				self.say_week_start(&gr, g.start.is_some());
			}
			self.add_graph(gr.chart);
		}
		Ok(())
	}

	/// Weeks from the first record, as in Epi Info 7, are rarely epi weeks.
	fn say_week_start(&mut self, graph: &crate::graph::Graph, chosen: bool) {
		let Some(day) = crate::graph::week_start(graph) else { return };
		let hint = if chosen {
			""
		} else {
			" For epi weeks add STARTFROM=\"Monday\" (WHO) or STARTFROM=\"Sunday\" (CDC)."
		};
		self.say(format!("  Weeks start on {day}.{hint}\n"));
	}

	/// MapAreas command (one arm of `exec`).
	pub(super) fn cmd_map_areas(
		&mut self,
		line: usize,
		spec: &MapAreasSpec,
	) -> Result<(), RunError> {
		let MapAreasSpec {
			agg,
			var,
			key,
			shapes,
			feature_key,
			denominator,
			dot_value,
			title,
			background,
			facilities,
			facility_name,
			points,
			..
		} = spec;
		let fail = |message: String| RunError { line, message };
		let cur = self.current(line)?;
		let path = if shapes == epi_map::COUNTRIES {
			shapes.into()
		} else {
			epi_data::resolve(&self.base_dir, shapes)
		};
		let a = crate::map::Agg::parse(agg).expect("checked by the parser");
		let join = crate::map::AreaJoin { key, shapes: &path, feature_key };
		let look = crate::map::MapLook {
			title: title.as_deref(),
			background: *background,
			..Default::default()
		};
		let look = crate::map::MapLook { hotspots: spec.hotspots, ..look };
		let result = match dot_value {
			Some(n) => crate::map_extras::dot_map(&cur, var, *n, join, look),
			None => crate::map::area_map_with_rate(
				&cur,
				a,
				var,
				denominator.as_deref(),
				spec.population.as_deref().map(|attribute| {
					crate::map::PopulationRate {
						attribute,
						per: spec.per,
						smooth: spec.smooth,
					}
				}),
				join,
				look,
			),
		};
		let (mut chart, sum) = result.map_err(&fail)?;
		// a second layer: the records as points on top
		if let Some((la, lo, g)) = points {
			let (top, _) = crate::map::point_map(
				&cur,
				la,
				lo,
				g.as_deref(),
				None,
				crate::map::MapLook::default(),
				false,
			)
			.map_err(fail)?;
			crate::map::add_points(&mut chart, top);
		}
		if let Some(file) = facilities {
			let features = epi_map::read(&path).map_err(&fail)?;
			if !epi_map::geographic(&features) {
				return Err(fail("the map file is not in longitude/latitude, so facilities cannot be placed on it".into()));
			}
			self.add_facilities(line, &mut chart, file, facility_name.as_deref())?;
		}
		if let Some(table) = sum.hotspots {
			self.add_graph(chart);
			self.say(table);
		} else {
			self.say(area_summary(&chart.title, &sum, key));
			self.add_graph(chart);
		}
		Ok(())
	}

	/// MapPoints command (one arm of `exec`).
	pub(super) fn cmd_map_points(
		&mut self,
		line: usize,
		spec: &MapPointsSpec,
	) -> Result<(), RunError> {
		let MapPointsSpec {
			lat,
			lon,
			group,
			shapes,
			title,
			background,
			cluster,
			radius,
			radius_group,
			group_rings,
			facilities,
			facility_name,
		} = spec;
		let fail = |message: String| RunError { line, message };
		let cur = self.current(line)?;
		let path = shapes.as_ref().map(|s| {
			if s == epi_map::COUNTRIES {
				s.into()
			} else {
				epi_data::resolve(&self.base_dir, s)
			}
		});
		let look = crate::map::MapLook {
			title: title.as_deref(),
			background: *background,
			..Default::default()
		};
		let result = match radius.filter(|_| facilities.is_none()) {
			Some(km) => crate::map_extras::radius_map(
				&cur,
				lat,
				lon,
				group.as_deref(),
				path.as_deref(),
				look,
				crate::map_extras::RadiusOptions {
					km,
					group: radius_group.as_deref(),
					cluster: *cluster,
				},
			),
			None => crate::map::point_map(
				&cur,
				lat,
				lon,
				group.as_deref(),
				path.as_deref(),
				look,
				*cluster,
			),
		};
		let (mut chart, mut sum) = result.map_err(fail)?;
		if let Some(file) = facilities {
			let (sites, skipped) =
				self.facility_sites(line, file, facility_name.as_deref())?;
			if let Some(km) = radius {
				crate::map_extras::facility_buffers(
					&mut chart, &cur, lat, lon, &sites, *km, &mut sum,
				);
			}
			crate::map::add_facilities(&mut chart, sites, skipped);
		}
		self.say(point_summary(&chart, sum.missing, *cluster));
		if let Some(group) = group.as_deref().filter(|_| *group_rings) {
			let k = crate::map_extras::group_rings(&mut chart, &cur, lat, lon, group);
			self.say(format!("  {k} groups ringed\n"));
		}
		if let Some(km) = radius.filter(|_| facilities.is_some()) {
			self.say(facility_buffer_table(km, &sum.values));
		}
		self.add_graph(chart);
		Ok(())
	}

	pub(super) fn add_facilities(
		&self,
		line: usize,
		chart: &mut epi_graph::Chart,
		file: &str,
		name: Option<&str>,
	) -> Result<(), RunError> {
		let (sites, skipped) = self.facility_sites(line, file, name)?;
		crate::map::add_facilities(chart, sites, skipped);
		Ok(())
	}

	pub(super) fn facility_sites(
		&self,
		line: usize,
		file: &str,
		name: Option<&str>,
	) -> Result<(Vec<crate::facilities::Site>, usize), RunError> {
		let path = epi_data::resolve(&self.base_dir, file);
		crate::facilities::read_sites_with_skipped(&path, name)
			.map_err(|message| RunError { line, message })
	}

	/// NEAREST: write each selected record's distance in km (two decimals) to the
	/// nearest facility, and its name. Records not selected keep what they had.
	pub(super) fn cmd_nearest(
		&mut self,
		line: usize,
		mask: &[bool],
		spec: &NearestSpec,
	) -> Result<(), RunError> {
		use crate::facilities::{coordinate, nearest_site, read_sites, valid_location};
		use crate::map::num_at;

		let fail = |message| RunError { line, message };
		let path = epi_data::resolve(&self.base_dir, &spec.file);
		let sites = read_sites(&path, spec.name_field.as_deref()).map_err(fail)?;
		let data = self.data(line)?;
		let column = |name: &str| {
			data.column(name).ok_or_else(|| {
				fail(format!("there is no variable called \"{name}\""))
			})
		};
		let (lat, lon) = (column(&spec.lat)?, column(&spec.lon)?);
		let outputs = std::iter::once(spec.distance.as_str()).chain(spec.name.as_deref());
		for name in outputs {
			self.check_record_output(line, name, "NEAREST")?;
		}
		let previous_distance = data.column(&spec.distance);
		let previous_name = spec.name.as_ref().and_then(|name| data.column(name));
		let mut distances: Vec<_> = (0..data.rows())
			.map(|i| previous_distance.and_then(|c| num_at(&c.data, i)))
			.collect();
		let mut names: Option<Vec<_>> = spec.name.as_ref().map(|_| {
			(0..data.rows())
				.map(|i| previous_name.and_then(|c| c.data.display(i)))
				.collect()
		});
		for i in self.current_rows().filter(|&i| mask[i]) {
			let nearest = coordinate(&lat.data, i)
				.zip(coordinate(&lon.data, i))
				.filter(|&(lat, lon)| valid_location(lat, lon))
				.and_then(|point| nearest_site(point, &sites));
			distances[i] = nearest.map(|(km, _)| (km * 100.0).round() / 100.0);
			if let Some(names) = &mut names {
				names[i] = nearest.map(|(_, site)| site.name.clone());
			}
		}
		self.set_record_output(&spec.distance, ColumnData::Number(distances), "NUMERIC");
		if let (Some(name), Some(values)) = (&spec.name, names) {
			self.set_record_output(name, ColumnData::Text(values), "TEXT");
		}
		Ok(())
	}

	/// CLUSTERS: number the groups of cases close in place and time, and write each
	/// case's number. Records not selected keep what they had.
	pub(super) fn cmd_clusters(
		&mut self,
		line: usize,
		mask: &[bool],
		spec: &ClustersSpec,
	) -> Result<(), RunError> {
		use crate::case_clusters::{groups, summary, Case};
		use crate::facilities::{coordinate, valid_location};
		use crate::map::num_at;

		self.check_record_output(line, &spec.output, "CLUSTERS")?;
		let data = self.data(line)?;
		let column = |name: &str| {
			data.column(name).ok_or_else(|| RunError {
				line,
				message: format!("there is no variable called \"{name}\""),
			})
		};
		let (lat, lon, date) =
			(column(&spec.lat)?, column(&spec.lon)?, column(&spec.date)?);
		let previous = data.column(&spec.output);
		let mut ids: Vec<_> = (0..data.rows())
			.map(|i| previous.and_then(|c| num_at(&c.data, i)))
			.collect();
		let mut records = Vec::new();
		let mut selected = 0;
		for row in self.current_rows().filter(|&i| mask[i]) {
			selected += 1;
			ids[row] = None;
			let point = coordinate(&lat.data, row)
				.zip(coordinate(&lon.data, row))
				.filter(|&(lat, lon)| valid_location(lat, lon));
			if let (Some(point), Some(date)) = (point, cluster_date(&date.data, row)) {
				records.push(Case { row, date, point });
			}
		}
		let groups = groups(&mut records, spec.km, spec.days, spec.min_cases);
		for (i, group) in groups.iter().enumerate() {
			for case in group {
				ids[case.row] = Some((i + 1) as f64);
			}
		}
		self.set_record_output(&spec.output, ColumnData::Number(ids), "NUMERIC");
		self.say(summary(&groups, selected, spec.km, spec.days));
		Ok(())
	}
}

pub(super) fn first_values(
	data: &ColumnData,
	rows: impl Iterator<Item = usize>,
	order: epi_data::DateOrder,
) -> String {
	let values = rows
		.take(5)
		.map(|row| match data {
			// four decimals at most, as the statistics show
			ColumnData::Number(v) => {
				v[row].map_or(".".into(), |x| ((x * 1e4).round() / 1e4).to_string())
			}
			_ => data.display_in(row, order).unwrap_or_else(|| ".".into()),
		})
		.collect::<Vec<_>>()
		.join(", ");
	if !matches!(data, ColumnData::Date(_) | ColumnData::DateTime(_))
		&& values.char_indices().nth(40).is_some()
	{
		values.chars().take(39).chain(['…']).collect()
	} else {
		values
	}
}

/// GRAPH STRATAVAR: one dataset per value of `sv`, named "SV = value".
pub(super) fn graph_strata(
	line: usize,
	cur: &Dataset,
	sv: &str,
) -> Result<Vec<(String, Dataset)>, RunError> {
	let fail = |message: String| RunError { line, message };
	let c = cur
		.column(sv)
		.ok_or_else(|| fail(format!("there is no variable called \"{sv}\"")))?;
	let mut values: Vec<String> = (0..cur.rows()).filter_map(|i| c.label(i)).collect();
	if c.text_order.is_some() {
		values.sort_by(|a, b| c.compare_text(a, b));
	} else {
		values.sort();
	}
	values.dedup();
	Ok(values
		.into_iter()
		.map(|v| {
			let rows: Vec<usize> = (0..cur.rows())
				.filter(|&i| c.label(i).as_deref() == Some(v.as_str()))
				.collect();
			(format!("{} = {v}", c.name), subset(cur, &rows))
		})
		.collect())
}

/// The text under an area map: areas with data, records left out, unmatched keys,
/// then one line per area with its value.
pub(super) fn cluster_date(data: &ColumnData, row: usize) -> Option<Date> {
	match data {
		ColumnData::Date(values) => values[row],
		ColumnData::DateTime(values) => values[row].map(|value| value.date()),
		ColumnData::Text(values) => values[row].as_deref().and_then(Date::parse),
		_ => None,
	}
}

pub(super) fn area_summary(title: &str, sum: &crate::map::MapSummary, key: &str) -> String {
	let mut t =
		format!("\n  {}\n  {} of {} areas have data", title, sum.values.len(), sum.areas);
	if sum.missing > 0 {
		t.push_str(&format!(
			"; {} records with a missing key or value left out",
			sum.missing
		));
	}
	t.push('\n');
	if let Some([matched, unmatched, ambiguous]) = sum.country_counts {
		t.push_str(&format!("  Country records: {matched} matched, {unmatched} unmatched, {ambiguous} ambiguous\n"));
	}
	if !sum.unmatched.is_empty() {
		let shown: Vec<&str> = sum.unmatched.iter().take(10).map(String::as_str).collect();
		t.push_str(&format!(
			"  {} {} match no area: {}{}\n",
			sum.unmatched.len(),
			key,
			shown.join(", "),
			if sum.unmatched.len() > 10 { ", …" } else { "" }
		));
	}
	let w = sum.values.iter().map(|v| v.0.chars().count()).max().unwrap_or(4).max(4);
	for (name, v) in &sum.values {
		t.push_str(&format!(
			"  {name:<w$}  {:>12}\n",
			report::num(*v).trim_end_matches('0').trim_end_matches('.')
		));
	}
	t
}

pub(super) fn point_summary(chart: &epi_graph::Chart, missing: usize, cluster: bool) -> String {
	let (n, k) = match &chart.kind {
		epi_graph::Kind::Map(m) => {
			(m.points.iter().map(|q| q.count).sum::<usize>(), m.points.len())
		}
		_ => (0, 0),
	};
	let note = if missing > 0 {
		format!(" ({} without a location left out)", missing)
	} else {
		String::new()
	};
	let groups = if cluster { format!(", in {k} clusters") } else { String::new() };
	format!("\n  {}\n  {n} records mapped{groups}{note}\n", chart.title)
}

pub(super) fn facility_buffer_table(km: f64, values: &[(String, f64)]) -> String {
	let width = values.iter().map(|(name, _)| name.chars().count()).max().unwrap_or(0).max(8);
	let mut text = format!("  {:<width$} | Records within {km} km\n", "Facility");
	for (name, count) in values {
		text.push_str(&format!("  {name:<width$} | {count:.0}\n"));
	}
	text.push_str("  A record within range of two facilities counts in both rows.\n");
	text
}
