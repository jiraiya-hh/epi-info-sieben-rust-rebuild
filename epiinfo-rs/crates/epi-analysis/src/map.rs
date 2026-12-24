//! MAP: data on a map, drawn as an epi_graph chart (so it shows wherever
//! graphs do: the Analysis window, the Dashboard, saved web pages).
//!
//! - Shaded areas (Epi Info 7's grammar, never implemented there):
//!   `MAP COUNT(ID) KEY :: {counties.kml} : FEATUREKEY` — records are
//!   summed up per KEY value (COUNT, SUM, AVG, MIN, MAX; DENOMINATOR = POP
//!   divides by the sum of POP for a rate) and each area whose FEATUREKEY
//!   attribute equals that value is shaded, in 5 quantile classes.
//! - Dot density: `MAP DOTS(ID) KEY :: {areas.kml} : FEATUREKEY DOTVALUE=10`
//!   places one seeded random dot per 10 records inside each matching area.
//! - Points (an addition): `MAP POINTS LATITUDE LONGITUDE [* GROUP]
//!   [:: {areas.kml}]` — one dot per record, coloured by group, over the
//!   areas if given.
//!
//! Keys match as text, ignoring case and outer spaces ("24001" = 24001).

use epi_data::{ColumnData, Dataset};
use epi_graph::{Chart, Kind, MapArea, MapPlot, MapPoint};
use epi_map::{geographic, mercator, Feature};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agg {
	Count,
	Sum,
	Avg,
	Min,
	Max,
}

impl Agg {
	pub fn parse(s: &str) -> Option<Agg> {
		Some(match s.to_ascii_uppercase().as_str() {
			"COUNT" | "CASE_BASED" => Agg::Count,
			"SUM" => Agg::Sum,
			"AVG" | "MEAN" => Agg::Avg,
			"MIN" => Agg::Min,
			"MAX" => Agg::Max,
			_ => return None,
		})
	}

	pub fn name(self) -> &'static str {
		match self {
			Agg::Count => "COUNT",
			Agg::Sum => "SUM",
			Agg::Avg => "AVG",
			Agg::Min => "MIN",
			Agg::Max => "MAX",
		}
	}
}

/// What a MAP printed besides the map.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MapSummary {
	/// (area, value) for the areas with data, largest first.
	pub values: Vec<(String, f64)>,
	pub areas: usize,
	pub(crate) hotspots: Option<String>,
	pub country_counts: Option<[usize; 3]>,
	/// Data keys that matched no area.
	pub unmatched: Vec<String>,
	/// Records left out (missing key, value or coordinates).
	pub missing: usize,
}

fn key_text(s: &str) -> String {
	s.trim().to_lowercase()
}

pub(crate) fn num_at(c: &ColumnData, i: usize) -> Option<f64> {
	match c {
		ColumnData::Number(v) => v[i],
		ColumnData::YesNo(v) => v[i].map(|b| if b { 1.0 } else { 0.0 }),
		ColumnData::Text(v) => v[i].as_deref().and_then(|t| t.trim().parse().ok()),
		_ => None,
	}
}

fn label(v: f64) -> String {
	if v.fract() == 0.0 && v.abs() < 1e12 {
		format!("{}", v as i64)
	} else if v.abs() >= 100.0 {
		format!("{v:.0}")
	} else if v.abs() >= 1.0 {
		format!("{v:.1}")
	} else {
		format!("{v:.3}").trim_end_matches('0').trim_end_matches('.').to_string()
	}
}

/// Up to 5 classes from the values' quantiles: (class of each value, labels).
pub fn classes(values: &[f64]) -> (Vec<usize>, Vec<String>) {
	let mut s: Vec<f64> = values.to_vec();
	s.sort_by(f64::total_cmp);
	s.dedup();
	let k = s.len().min(5);
	if k == 0 {
		return (Vec::new(), Vec::new());
	}
	// upper bounds: quantiles of the distinct values
	let mut bounds: Vec<f64> =
		(1..=k).map(|j| s[((j * s.len()).div_ceil(k)).saturating_sub(1)]).collect();
	bounds.dedup();
	let class_of = |v: f64| bounds.iter().position(|b| v <= *b).unwrap_or(bounds.len() - 1);
	let cls: Vec<usize> = values.iter().map(|&v| class_of(v)).collect();
	let labels = (0..bounds.len())
		.map(|j| {
			let members: Vec<f64> = values
				.iter()
				.zip(&cls)
				.filter(|(_, c)| **c == j)
				.map(|(v, _)| *v)
				.collect();
			let lo = members.iter().copied().fold(f64::INFINITY, f64::min);
			let hi = members.iter().copied().fold(f64::NEG_INFINITY, f64::max);
			if lo == hi {
				label(lo)
			} else {
				format!("{} – {}", label(lo), label(hi))
			}
		})
		.collect();
	(cls, labels)
}

/// An area's readable name: an attribute such as County_Name or NAME
/// (KML's own <name> is often an id like "kml_260", so it comes last).
fn area_name(f: &Feature, key: &str) -> String {
	let k = f.prop(key).unwrap_or("").to_string();
	let named =
		f.props.iter()
			.filter(|(n, v)| n.to_lowercase().contains("name") && !v.is_empty())
			.min_by_key(|(n, _)| n.eq_ignore_ascii_case("name"))
			.map(|(_, v)| v.as_str());
	match named {
		Some(n) if !n.is_empty() && !n.eq_ignore_ascii_case(&k) => format!("{n} ({k})"),
		_ => k,
	}
}

fn project_rings(f: &Feature, geo: bool) -> Vec<Vec<(f64, f64)>> {
	f.rings.iter()
		.map(|r| {
			r.iter().map(|&(x, y)| if geo { mercator(x, y) } else { (x, y) }).collect()
		})
		.collect()
}

/// A map as a chart: just a title, no axes.
fn map_chart(title: String, plot: MapPlot) -> Chart {
	Chart { title, x_title: String::new(), y_title: String::new(), kind: Kind::Map(plot) }
}

/// A record's value: 1 when counting (if not missing), else the number.
fn record_value(agg: Agg, v: &ColumnData, i: usize) -> Option<f64> {
	if agg == Agg::Count {
		(!v.is_missing(i)).then_some(1.0)
	} else {
		num_at(v, i)
	}
}

/// The default title, e.g. "Mean of AGE per POP by DISTRICT".
fn area_title(agg: Agg, var: &str, denominator: Option<&str>, key: &str) -> String {
	let what = match (agg, denominator) {
		(Agg::Count, None) => format!("Records ({var})"),
		(a, None) => format!("{} of {var}", a.name()),
		(a, Some(d)) => format!("{} of {var} per {d}", a.name()),
	};
	format!("{what} by {key}")
}

/// An area's key (to match groups) and its name to show.
fn area_key(
	f: &epi_map::Feature,
	i: usize,
	countries: bool,
	feature_key: &str,
) -> (String, String) {
	let fk =
		if countries { i.to_string() } else { key_text(f.prop(feature_key).unwrap_or("")) };
	let name = if countries {
		f.prop("ADMIN").unwrap_or("").to_string()
	} else {
		area_name(f, feature_key)
	};
	(fk, name)
}

/// A record's country, as the built-in map's index; counts matched [0],
/// unknown [1] and ambiguous [2] names.
fn country_key(
	mut kt: String,
	names: &std::collections::HashMap<String, Option<usize>>,
	counts: &mut [usize; 3],
) -> Option<String> {
	if let Ok(n) = kt.parse::<u16>() {
		kt = n.to_string();
	}
	match names.get(&kt) {
		Some(Some(i)) => {
			counts[0] += 1;
			Some(i.to_string())
		}
		Some(None) => {
			counts[2] += 1;
			None
		}
		None => {
			counts[1] += 1;
			None
		}
	}
}

/// Add value `x` (and denominator `d`) to the group with key `kt`.
fn add_to_group(
	groups: &mut Vec<(String, String, [f64; 5])>,
	kt: String,
	kv: &str,
	x: f64,
	d: f64,
) {
	match groups.iter_mut().find(|g| g.0 == kt) {
		Some(g) => {
			let a = &mut g.2;
			(a[0], a[1], a[2], a[3], a[4]) =
				(a[0] + 1.0, a[1] + x, a[2].min(x), a[3].max(x), a[4] + d);
		}
		None => groups.push((kt, kv.trim().to_string(), [1.0, x, x, x, d])),
	}
}

/// A country name or code as an index key; numeric ISO codes lose their
/// leading zeros.
fn index_key(field: &str, alias: &str) -> String {
	let key = key_text(alias.trim_matches(char::from(0)));
	if field != "ISO_N3" {
		return key;
	}
	key.parse::<u16>().map_or(key, |n| n.to_string())
}

/// Index `key` to country `i`; a key two countries share leads to neither.
fn add_country_name(
	names: &mut std::collections::HashMap<String, Option<usize>>,
	key: String,
	i: usize,
) {
	names.entry(key)
		.and_modify(|id| {
			if *id != Some(i) {
				*id = None;
			}
		})
		.or_insert(Some(i));
}

/// Built-in countries: every name and code a country goes by, to its
/// index (None when two countries share it).
fn country_index(
	features: &[epi_map::Feature],
) -> std::collections::HashMap<String, Option<usize>> {
	let mut names = std::collections::HashMap::new();
	for (i, f) in features.iter().enumerate() {
		for field in [
			"ADMIN",
			"NAME",
			"NAME_LONG",
			"NAME_EN",
			"FORMAL_EN",
			"ABBREV",
			"ISO_A2",
			"ISO_A2_EH",
			"ISO_A3",
			"ISO_A3_EH",
			"ISO_N3",
			"ADM0_A3",
			"BRK_NAME",
			"NAME_CIAWF",
			"NAME_SORT",
		] {
			let Some(value) = f.prop(field) else { continue };
			let alias = if field == "NAME_SORT" {
				value.split(',').next().unwrap_or(value)
			} else {
				value
			};
			let key = index_key(field, alias);
			if !key.is_empty() && key != "-99" {
				add_country_name(&mut names, key, i);
			}
		}
	}
	names
}

/// A group's value from its (count, sum, min, max, denominator sum),
/// as a rate when there is a denominator.
fn agg_value(agg: Agg, rate: bool, a: &[f64; 5]) -> f64 {
	let v = match agg {
		Agg::Count => a[0],
		Agg::Sum => a[1],
		Agg::Avg => a[1] / a[0],
		Agg::Min => a[2],
		Agg::Max => a[3],
	};
	if rate {
		if a[4] > 0.0 {
			v / a[4]
		} else {
			f64::NAN
		}
	} else {
		v
	}
}

/// How a map looks: its title (None: one made from the command) and
/// whether street tiles go behind it.
#[derive(Debug, Clone, Copy, Default)]
pub struct MapLook<'a> {
	pub title: Option<&'a str>,
	pub background: bool,
	pub hotspots: bool,
}

/// How records meet areas: the data's `key` column matches the areas'
/// `feature_key` attribute in the `shapes` file.
#[derive(Debug, Clone, Copy)]
pub struct AreaJoin<'a> {
	pub key: &'a str,
	pub shapes: &'a Path,
	pub feature_key: &'a str,
}

/// Areas shaded by `agg`(`var`), per `denominator` if given.
pub fn area_map(
	data: &Dataset,
	agg: Agg,
	var: &str,
	denominator: Option<&str>,
	join: AreaJoin,
	look: MapLook,
) -> Result<(Chart, MapSummary), String> {
	area_map_with_rate(data, agg, var, denominator, None, join, look)
}

#[derive(Clone, Copy)]
pub(crate) struct PopulationRate<'a> {
	pub attribute: &'a str,
	pub per: u32,
	pub smooth: bool,
}

impl PopulationRate<'_> {
	fn title(self) -> String {
		let suffix = if self.smooth { " (smoothed)" } else { "" };
		if self.per < 1000 {
			format!("Cases per {}{suffix}", self.per)
		} else {
			format!("Cases per {},000{suffix}", self.per / 1000)
		}
	}
}

/// Shade each area by a value worked out from its records, and say which record
/// keys matched no area. `denominator` divides by a sum over the records;
/// `rate` divides by a population in the map file.
pub(crate) fn area_map_with_rate(
	data: &Dataset,
	agg: Agg,
	var: &str,
	denominator: Option<&str>,
	rate: Option<PopulationRate>,
	join: AreaJoin,
	look: MapLook,
) -> Result<(Chart, MapSummary), String> {
	let AreaJoin { key, shapes, feature_key } = join;
	let MapLook { title, background, .. } = look;
	let col = |n: &str| {
		data.column(n).ok_or_else(|| format!("there is no variable called \"{n}\""))
	};
	let (v, k) = (col(var)?, col(key)?);
	let den = denominator.map(col).transpose()?;
	let features = epi_map::read(shapes)?;
	let countries = shapes == Path::new(epi_map::COUNTRIES)
		&& feature_key.eq_ignore_ascii_case("country");
	let names = if countries { country_index(&features) } else { Default::default() };
	let mut counts = [0; 3];
	if !countries && !features.iter().any(|f| f.prop(feature_key).is_some()) {
		return Err(format!(
			"the map's areas have no attribute \"{feature_key}\" (they have: {})",
			epi_map::attribute_names(&features).join(", ")
		));
	}
	// per key: (count, sum, min, max, denominator sum)
	let mut groups: Vec<(String, String, [f64; 5])> = Vec::new();
	let mut missing = 0;
	for i in 0..data.rows() {
		let Some(kv) = k.data.display(i) else {
			missing += 1;
			continue;
		};
		let x = record_value(agg, &v.data, i);
		let Some(x) = x else {
			missing += 1;
			continue;
		};
		let d = den.map(|c| num_at(&c.data, i).unwrap_or(0.0)).unwrap_or(0.0);
		let mut kt = key_text(&kv);
		if countries {
			let Some(id) = country_key(kt, &names, &mut counts) else { continue };
			kt = id;
		}
		add_to_group(&mut groups, kt, &kv, x, d);
	}
	let value = |a: &[f64; 5]| agg_value(agg, denominator.is_some(), a);
	let geo = geographic(&features);
	let mut areas = Vec::new();
	let mut vals: Vec<(usize, f64)> = Vec::new();
	let mut summary = MapSummary {
		areas: features.len(),
		country_counts: countries.then_some(counts),
		missing,
		..Default::default()
	};
	let mut used = vec![false; groups.len()];
	let mut populations = Vec::new();
	for (i, f) in features.iter().enumerate() {
		let (fk, name) = area_key(f, i, countries, feature_key);
		let g = groups.iter().position(|g| g.0 == fk && !fk.is_empty());
		let val = feature_value(
			f,
			g.map(|g| value(&groups[g].2)),
			rate,
			&mut populations,
			look.hotspots && denominator.is_none(),
		);
		if let Some(g) = g {
			used[g] = true;
		}
		if let Some(x) = val {
			vals.push((areas.len(), x));
		}
		areas.push(MapArea {
			name,
			rings: project_rings(f, geo),
			class: None,
			value: val.map(label),
		});
	}
	summary.unmatched =
		groups.iter().zip(&used).filter(|(_, u)| !**u).map(|(g, _)| g.1.clone()).collect();
	if let Some(rate) = rate {
		vals = population_values(&mut areas, &populations, rate);
	}
	summary.values = vals.iter().map(|&(i, value)| (areas[i].name.clone(), value)).collect();
	summary.values.sort_by(|a, b| b.1.total_cmp(&a.1));
	let title = title.map(str::to_string).unwrap_or_else(|| {
		rate.map(PopulationRate::title)
			.unwrap_or_else(|| area_title(agg, var, denominator, key))
	});
	let note = area_note(&summary, &populations);
	let mut plot = shaded_plot(areas, &vals, note, background, geo);
	let title = if look.hotspots {
		summary.hotspots = Some(crate::hotspots::shade(&mut plot, &vals));
		format!("Hotspots of {title} (Getis-Ord Gi*)")
	} else {
		title
	};
	Ok((map_chart(title, plot), summary))
}

fn feature_value(
	feature: &epi_map::Feature,
	value: Option<f64>,
	rate: Option<PopulationRate>,
	populations: &mut Vec<Option<(f64, f64)>>,
	zero_missing: bool,
) -> Option<f64> {
	if let Some(rate) = rate {
		let population = feature
			.prop(rate.attribute)
			.and_then(|p| p.trim().parse::<f64>().ok())
			.filter(|p| p.is_finite() && *p > 0.0);
		populations.push(population.map(|p| (value.unwrap_or(0.0), p)));
		None
	} else {
		value.or(zero_missing.then_some(0.0)).filter(|x| x.is_finite())
	}
}

fn area_note(summary: &MapSummary, populations: &[Option<(f64, f64)>]) -> String {
	let nodata = summary.areas - summary.values.len();
	let without_population = populations.iter().filter(|p| p.is_none()).count();
	if without_population > 0 {
		format!("{without_population} areas without population")
	} else if nodata > 0 {
		format!("{nodata} of {} areas without data", summary.areas)
	} else {
		String::new()
	}
}

fn population_values(
	areas: &mut [MapArea],
	populations: &[Option<(f64, f64)>],
	rate: PopulationRate,
) -> Vec<(usize, f64)> {
	let valid: Vec<_> = populations.iter().flatten().copied().collect();
	let estimates = if rate.smooth {
		empirical_bayes(&valid)
	} else {
		valid.iter().map(|&(cases, population)| cases / population).collect()
	};
	let indices = populations.iter().enumerate().filter_map(|(i, p)| p.map(|_| i));
	let mut values = Vec::new();
	for (i, estimate) in indices.zip(estimates) {
		let value = estimate * f64::from(rate.per);
		if value.is_finite() {
			areas[i].value = Some(label(value));
			values.push((i, value));
		}
	}
	values
}

/// Global empirical Bayes rates by the method of moments (Marshall, 1991).
/// Each input is (cases, positive population).
fn empirical_bayes(areas: &[(f64, f64)]) -> Vec<f64> {
	let population: f64 = areas.iter().map(|&(_, x)| x).sum();
	let cases: f64 = areas.iter().map(|&(n, _)| n).sum();
	let mean = cases / population;
	let variance =
		areas.iter().map(|&(n, x)| x * (n / x - mean).powi(2)).sum::<f64>() / population;
	let between = (variance - mean / (population / areas.len() as f64)).max(0.0);
	areas.iter()
		.map(|&(n, x)| {
			if between == 0.0 {
				mean
			} else {
				mean + between / (between + mean / x) * (n / x - mean)
			}
		})
		.collect()
}

fn shaded_plot(
	mut areas: Vec<MapArea>,
	vals: &[(usize, f64)],
	mut note: String,
	background: bool,
	geo: bool,
) -> MapPlot {
	let (cls, labels) = classes(&vals.iter().map(|v| v.1).collect::<Vec<_>>());
	for ((ai, _), c) in vals.iter().zip(cls) {
		areas[*ai].class = Some(c);
	}
	let (bg, credit) = street_map(
		background,
		geo,
		areas.iter().flat_map(|a| a.rings.iter().flatten().copied()),
		&mut note,
	);
	MapPlot {
		sites: Vec::new(),
		diverging: false,
		areas,
		rings: Vec::new(),
		points: Vec::new(),
		singles: Vec::new(),
		geo,
		classes: labels,
		groups: Vec::new(),
		note,
		background: bg,
		credit,
	}
}

/// Points from latitude/longitude, coloured by `group`, over `shapes`.
pub fn point_map(
	data: &Dataset,
	lat: &str,
	lon: &str,
	group: Option<&str>,
	shapes: Option<&Path>,
	look: MapLook,
	cluster: bool,
) -> Result<(Chart, MapSummary), String> {
	let MapLook { title, background, .. } = look;
	let col = |n: &str| {
		data.column(n).ok_or_else(|| format!("there is no variable called \"{n}\""))
	};
	let (la, lo) = (col(lat)?, col(lon)?);
	let g = group.map(col).transpose()?;
	let features = match shapes {
		Some(p) => epi_map::read(p)?,
		None => Vec::new(),
	};
	if !features.is_empty() && !geographic(&features) {
		return Err(
			"the map file is not in longitude/latitude, so points cannot be placed on it".into()
		);
	}
	let mut groups: Vec<String> = Vec::new();
	let mut points = Vec::new();
	let mut missing = 0;
	for i in 0..data.rows() {
		let (Some(y), Some(x)) = (num_at(&la.data, i), num_at(&lo.data, i)) else {
			missing += 1;
			continue;
		};
		if !(-90.0..=90.0).contains(&y) || !(-180.0..=180.0).contains(&x) {
			missing += 1;
			continue;
		}
		let gname = g.map(|c| c.label(i).unwrap_or_else(|| "(.)".into()));
		let gi = match &gname {
			Some(n) => groups.iter().position(|x| x == n).unwrap_or_else(|| {
				groups.push(n.clone());
				groups.len() - 1
			}),
			None => 0,
		};
		let (px, py) = mercator(x, y);
		let label = match &gname {
			Some(n) => format!("{y:.5}, {x:.5} · {n}"),
			None => format!("{y:.5}, {x:.5}"),
		};
		points.push(MapPoint { x: px, y: py, group: gi.min(7), label, count: 1 });
	}
	if groups.len() > 8 {
		return Err(format!(
			"{} has {} values; points are coloured by at most 8 groups",
			group.unwrap_or(""),
			groups.len()
		));
	}
	let n = points.len();
	let areas = features
		.iter()
		.map(|f| MapArea {
			name: f.prop("name").unwrap_or("").to_string(),
			rings: project_rings(f, true),
			class: None,
			value: None,
		})
		.collect();
	let mut note = if missing > 0 {
		let records = if missing == 1 { "record" } else { "records" };
		format!("{missing} {records} without a location left out")
	} else {
		String::new()
	};
	let title = title.map(str::to_string).unwrap_or_else(|| format!("{n} records by location"));
	let (bg, credit) =
		street_map(background, true, points.iter().map(|q| (q.x, q.y)), &mut note);
	let mut plot = MapPlot {
		sites: Vec::new(),
		diverging: false,
		geo: true,
		areas,
		rings: Vec::new(),
		points,
		singles: Vec::new(),
		classes: Vec::new(),
		groups,
		note,
		background: bg,
		credit,
	};
	if cluster {
		group_points(&mut plot);
	}
	Ok((
		map_chart(title, plot),
		MapSummary { areas: features.len(), missing, ..Default::default() },
	))
}

/// Case clusters, as Epi Info's Maps: records close together on the map
/// (within 3% of its width) become one circle with their number. Each
/// group keeps its own clusters. Greedy, in record order, so it is the
/// same every time.
pub fn clusters(points: Vec<MapPoint>) -> Vec<MapPoint> {
	let (mut x0, mut y0, mut x1, mut y1) =
		(f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
	for q in &points {
		(x0, y0, x1, y1) = (x0.min(q.x), y0.min(q.y), x1.max(q.x), y1.max(q.y));
	}
	clusters_within(points, ((x1 - x0).max(y1 - y0) * 0.03).max(1.0))
}

/// Group a map's points into circles, and keep the single records beside them.
pub(crate) fn group_points(plot: &mut MapPlot) {
	plot.singles.clone_from(&plot.points);
	plot.points = clusters(std::mem::take(&mut plot.points));
}

/// As [`clusters`], for records at most `reach` map units apart.
pub fn clusters_within(points: Vec<MapPoint>, reach: f64) -> Vec<MapPoint> {
	// (sum x, sum y, count, group, first label)
	let mut out: Vec<(f64, f64, usize, usize, String)> = Vec::new();
	for q in points {
		let near = out.iter_mut().find(|c| {
			c.3 == q.group
				&& ((c.0 / c.2 as f64 - q.x).powi(2)
					+ (c.1 / c.2 as f64 - q.y).powi(2))
				.sqrt() <= reach
		});
		match near {
			Some(c) => {
				c.0 += q.x * q.count as f64;
				c.1 += q.y * q.count as f64;
				c.2 += q.count;
			}
			None => out.push((
				q.x * q.count as f64,
				q.y * q.count as f64,
				q.count,
				q.group,
				q.label,
			)),
		}
	}
	out.into_iter()
		.map(|(sx, sy, n, g, label)| MapPoint {
			x: sx / n as f64,
			y: sy / n as f64,
			group: g,
			label: if n > 1 { format!("{n} records near here") } else { label },
			count: n,
		})
		.collect()
}

/// Add geographic facility points and report any rows skipped by the reader.
pub fn add_facilities(chart: &mut Chart, sites: Vec<crate::facilities::Site>, skipped: usize) {
	if let Kind::Map(plot) = &mut chart.kind {
		plot.sites = sites
			.into_iter()
			.map(|site| {
				let (x, y) = mercator(site.lon, site.lat);
				MapPoint { x, y, group: 0, label: site.name, count: 1 }
			})
			.collect();
		if skipped > 0 {
			if !plot.note.is_empty() {
				plot.note.push_str("; ");
			}
			let label = if skipped == 1 { "facility" } else { "facilities" };
			plot.note.push_str(&format!(
				"{skipped} {label} without a valid location left out"
			));
		}
	}
}

/// Put another map's points on top of a shaded map (a second layer).
pub fn add_points(base: &mut Chart, top: Chart) {
	if let (Kind::Map(b), Kind::Map(t)) = (&mut base.kind, top.kind) {
		b.rings = t.rings;
		b.points = t.points;
		b.singles = t.singles;
		b.groups = t.groups;
		if !t.note.is_empty() {
			b.note = if b.note.is_empty() {
				t.note
			} else {
				format!("{}; {}", b.note, t.note)
			};
		}
	}
}

/// OpenStreetMap tiles under a map in longitude/latitude (`coords` are
/// already projected). Problems go into the note; the map still draws.
fn street_map(
	wanted: bool,
	geo: bool,
	coords: impl Iterator<Item = (f64, f64)>,
	note: &mut String,
) -> (Vec<epi_graph::MapTile>, String) {
	if !wanted {
		return (Vec::new(), String::new());
	}
	let mut add = |t: &str| {
		if !note.is_empty() {
			note.push_str("; ");
		}
		note.push_str(t);
	};
	if !geo {
		add("no street map: the map file is not in longitude/latitude");
		return (Vec::new(), String::new());
	}
	let mut b: Option<(f64, f64, f64, f64)> = None;
	for (x, y) in coords {
		b = Some(match b {
			None => (x, y, x, y),
			Some((a, c, d, e)) => (a.min(x), c.min(y), d.max(x), e.max(y)),
		});
	}
	let Some((x0, y0, x1, y1)) = b else { return (Vec::new(), String::new()) };
	// the drawing pads by 5% and centres the map in a wide frame (about
	// 2.4 : 1 in a 900 × 480 picture): cover all of that
	let pad = ((x1 - x0).max(y1 - y0) * 0.06).max(50.0);
	let (mut x0, mut y0, mut x1, mut y1) = (x0 - pad, y0 - pad, x1 + pad, y1 + pad);
	let (w, h) = (x1 - x0, y1 - y0);
	if w < 2.4 * h {
		let e = (2.4 * h - w) / 2.0;
		(x0, x1) = (x0 - e, x1 + e);
	} else {
		let e = (w / 2.4 - h) / 2.0;
		(y0, y1) = (y0 - e, y1 + e);
	}
	match epi_map::tiles::background((x0, y0, x1, y1), 900.0) {
		Ok(t) => (
			t.into_iter()
				.map(|t| epi_graph::MapTile {
					x0: t.x0,
					y0: t.y0,
					x1: t.x1,
					y1: t.y1,
					png: t.png,
				})
				.collect(),
			epi_map::tiles::ATTRIBUTION.to_string(),
		),
		Err(e) => {
			add(&e);
			(Vec::new(), String::new())
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn nearby_records_make_one_cluster() {
		let p = |x: f64, y: f64, g: usize| MapPoint {
			x,
			y,
			group: g,
			label: format!("{x},{y}"),
			count: 1,
		};
		// three close together, one far, one close but in another group
		let c = clusters(vec![
			p(0.0, 0.0, 0),
			p(10.0, 0.0, 0),
			p(0.0, 10.0, 0),
			p(1000.0, 1000.0, 0),
			p(5.0, 5.0, 1),
		]);
		assert_eq!(c.len(), 3);
		assert_eq!(c[0].count, 3);
		assert!((c[0].x - 10.0 / 3.0).abs() < 1e-9 && c[0].label == "3 records near here");
		assert_eq!((c[1].count, c[2].count, c[2].group), (1, 1, 1));
		assert!(clusters(Vec::new()).is_empty());
	}

	#[test]
	fn quantile_classes() {
		let v = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0];
		let (c, l) = classes(&v);
		assert_eq!(c, [0, 0, 1, 1, 2, 2, 3, 3, 4, 4]);
		assert_eq!(l, ["1 – 2", "3 – 4", "5 – 6", "7 – 8", "9 – 10"]);
		let (c, l) = classes(&[5.0, 5.0, 7.0]);
		assert_eq!((c, l), (vec![0, 0, 1], vec!["5".to_string(), "7".to_string()]));
		assert_eq!(classes(&[]).1.len(), 0);
	}
}

#[cfg(test)]
mod population_tests {
	use super::empirical_bayes;

	#[test]
	fn empirical_bayes_matches_spdep() {
		let areas = [
			(0.0, 500.0),
			(8.0, 1200.0),
			(12.0, 900.0),
			(2.0, 25.0),
			(40.0, 1600.0),
			(6.0, 1000.0),
			(22.0, 700.0),
			(3.0, 800.0),
		];
		// oracle/r_ebest.R
		let expected = [
			0.00285392325,
			0.007366833483,
			0.01339590048,
			0.02450047082,
			0.02416045043,
			0.006900793907,
			0.02867168211,
			0.005159063649,
		];
		let estimates = empirical_bayes(&areas);
		let mut max_relative: f64 = 0.0;
		for (&got, want) in estimates.iter().zip(expected) {
			max_relative = max_relative.max(((got - want) / want).abs());
		}
		eprintln!("Rust estmm: {estimates:?}; max relative difference: {max_relative:.3e}");
		assert!(max_relative <= 1e-9);
		assert_eq!(empirical_bayes(&[(0.0, 500.0), (0.0, 1.0)]), [0.0, 0.0]);
	}
}
