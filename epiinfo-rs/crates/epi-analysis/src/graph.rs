//! GRAPH: charts from a dataset, as Epi Info's GRAPH command (Epi Curve,
//! Column, Bar) and the Kaplan–Meier curve for KMSURVIVAL. Counting is here;
//! drawing is `epi_graph`.
//!
//! An epidemic curve counts records per interval of a date, date-time or
//! number from the first interval to the last, empty intervals included (a
//! gap in an outbreak must show). A second variable (`GRAPH ONSET * ILL`)
//! splits each interval into stacked parts. Every graph comes with its
//! counts as a text table.

use crate::kmsurvival::KmResult;
use crate::values::{key, Key};
use epi_data::{ColumnData, Dataset, DateTime};
use epi_graph::{Chart, Kind, Series, StepSeries};

/// Interval units for an epidemic curve: INTERVAL="6 Hours".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
	Minutes,
	Hours,
	Days,
	Weeks,
	Months,
	Years,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interval {
	pub count: u32,
	pub unit: Unit,
}

impl Interval {
	/// "6 Hours", "1 day", "2 weeks", "30 minutes".
	pub fn parse(s: &str) -> Option<Interval> {
		let mut parts = s.split_whitespace();
		let (a, b) = (parts.next()?, parts.next());
		let (count, unit) = match b {
			Some(u) => (a.parse().ok()?, u),
			// a bare number: the width for a numeric variable
			None => match a.parse::<u32>() {
				Ok(n) => (n, "days"),
				Err(_) => (1, a),
			},
		};
		let u = unit.to_ascii_lowercase();
		let unit = match u.trim_end_matches('s') {
			"minute" | "min" => Unit::Minutes,
			"hour" | "hr" => Unit::Hours,
			"day" => Unit::Days,
			"week" | "wk" => Unit::Weeks,
			"month" => Unit::Months,
			"year" | "yr" => Unit::Years,
			_ => return None,
		};
		(count > 0).then_some(Interval { count, unit })
	}
}

/// A chart and its counts.
#[derive(Debug, Clone, PartialEq)]
pub struct Graph {
	pub chart: Chart,
	/// Row labels (intervals or categories).
	pub labels: Vec<String>,
	/// Records left out because a value is missing.
	pub missing: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GraphError {
	NoSuchVariable(String),
	/// An epidemic curve needs a date, date-time or number.
	NotTimeLike(String),
	NoData,
	/// A scatter needs numbers.
	NotNumeric(String),
	/// STARTFROM that is neither a date, a number nor a weekday.
	BadStart(String),
	/// Too many intervals to draw (the interval is too short).
	TooManyIntervals(usize),
}

impl std::fmt::Display for GraphError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			GraphError::NoSuchVariable(v) => {
				write!(f, "there is no variable called \"{v}\"")
			}
			GraphError::NotTimeLike(v) => write!(
				f,
				"an epidemic curve needs a date, date-time or number; \"{v}\" is none of these"
			),
			GraphError::NotNumeric(v) => {
				write!(f, "choose a numeric variable for this graph: {v}")
			}
			GraphError::BadStart(s) => write!(
				f,
				"STARTFROM=\"{s}\" needs a date such as 2024-08-05, or a weekday such as Monday"
			),
			GraphError::NoData => write!(f, "no records with a value to graph"),
			GraphError::TooManyIntervals(n) => {
				write!(f, "that makes {n} intervals; choose a longer INTERVAL")
			}
		}
	}
}

impl std::error::Error for GraphError {}

const MAX_BINS: usize = 2000;
/// Series beyond this fold into "Other" (no invented colours).
const MAX_SERIES: usize = 8;

/// The value of `by` per row, its levels in Epi Info order (with labels);
/// more than eight levels fold the rest into "Other".
fn split(
	data: &Dataset,
	by: Option<&str>,
	rows: &[usize],
) -> Result<(Vec<String>, Vec<usize>), GraphError> {
	let Some(b) = by else { return Ok((vec![String::new()], vec![0; rows.len()])) };
	let c = data.column(b).ok_or_else(|| GraphError::NoSuchVariable(b.into()))?;
	let mut levels: Vec<(Key, usize)> = Vec::new();
	for &i in rows {
		let k = key(&c.data, i);
		if !levels.iter().any(|(l, _)| *l == k) {
			levels.push((k, i));
		}
	}
	levels.sort_by(|a, b| crate::values::compare(c, &a.0, &b.0));
	// Yes/No (and 0/1): Yes first, as in TABLES
	if crate::values::yes_first(&c.data) {
		levels.reverse();
	}
	let mut names: Vec<String> =
		levels.iter().map(|(_, r)| c.label(*r).unwrap_or_default()).collect();
	let mut idx: Vec<usize> = rows
		.iter()
		.map(|&i| levels.iter().position(|(l, _)| *l == key(&c.data, i)).expect("level"))
		.collect();
	if names.len() > MAX_SERIES {
		names.truncate(MAX_SERIES - 1);
		names.push("Other".into());
		for v in idx.iter_mut() {
			*v = (*v).min(MAX_SERIES - 1);
		}
	}
	Ok((names, idx))
}

/// Bin index per record and each bin's label.
type Bins = (Vec<usize>, Vec<String>);

/// Bins of plain numbers, `interval.count` wide.
fn number_bins(
	vals: &[f64],
	lo: f64,
	hi: f64,
	interval: Interval,
	start_at: Option<f64>,
) -> Result<Bins, GraphError> {
	let w = interval.count as f64;
	let base = start_at.unwrap_or((lo / w).floor() * w).min(lo);
	let n = ((hi - base) / w).floor() as usize + 1;
	if n > MAX_BINS {
		return Err(GraphError::TooManyIntervals(n));
	}
	let fmt = |x: f64| {
		if x.fract() == 0.0 {
			format!("{}", x as i64)
		} else {
			format!("{x}")
		}
	};
	let labels = (0..n)
		.map(|k| {
			if w == 1.0 {
				fmt(base + k as f64)
			} else {
				format!(
					"{}–{}",
					fmt(base + k as f64 * w),
					fmt(base + (k + 1) as f64 * w)
				)
			}
		})
		.collect();
	Ok((vals.iter().map(|v| ((v - base) / w).floor() as usize).collect(), labels))
}

/// Bins of whole months (or years, which start in January).
fn month_bins(
	vals: &[f64],
	lo: f64,
	hi: f64,
	interval: Interval,
	start_at: Option<f64>,
) -> Result<Bins, GraphError> {
	let month = |s: f64| {
		let (y, m, _) = DateTime { seconds: s as i64 }.date().ymd();
		y * 12 + m as i32 - 1
	};
	let per = interval.count as i32 * if interval.unit == Unit::Years { 12 } else { 1 };
	let m0 = start_at.map_or(month(lo), month).min(month(lo));
	let m0 = if interval.unit == Unit::Years { m0 - m0.rem_euclid(12) } else { m0 };
	let n = ((month(hi) - m0) / per) as usize + 1;
	if n > MAX_BINS {
		return Err(GraphError::TooManyIntervals(n));
	}
	let labels = (0..n)
		.map(|k| {
			let m = m0 + k as i32 * per;
			if interval.unit == Unit::Years {
				format!("{}", m.div_euclid(12))
			} else {
				format!("{}-{:02}", m.div_euclid(12), m.rem_euclid(12) + 1)
			}
		})
		.collect();
	Ok((vals.iter().map(|v| ((month(*v) - m0) / per) as usize).collect(), labels))
}

/// Bins of minutes, hours, days or weeks.
fn clock_bins(
	vals: &[f64],
	lo: f64,
	hi: f64,
	interval: Interval,
	start_at: Option<f64>,
) -> Result<Bins, GraphError> {
	let unit_s = match interval.unit {
		Unit::Minutes => 60.0,
		Unit::Hours => 3600.0,
		Unit::Days => 86_400.0,
		_ => 7.0 * 86_400.0,
	};
	let w = unit_s * interval.count as f64;
	// whole minutes/hours/days; weeks start on the first day
	let floor_unit = if interval.unit == Unit::Weeks { 86_400.0 } else { unit_s };
	let base = start_at.unwrap_or((lo / floor_unit).floor() * floor_unit).min(lo);
	let n = ((hi - base) / w).floor() as usize + 1;
	if n > MAX_BINS {
		return Err(GraphError::TooManyIntervals(n));
	}
	let label = |s: f64| {
		let dt = DateTime { seconds: s as i64 };
		match interval.unit {
			Unit::Days | Unit::Weeks => dt.date().to_string(),
			_ => {
				let (_, m, d) = dt.date().ymd();
				let (h, mi, _) = dt.time();
				format!("{m:02}-{d:02} {h:02}:{mi:02}")
			}
		}
	};
	Ok((
		vals.iter().map(|v| ((v - base) / w).floor() as usize).collect(),
		(0..n).map(|k| label(base + k as f64 * w)).collect(),
	))
}

/// The columns of a graph and the records that have a value in each.
struct Chosen<'a> {
	c: &'a epi_data::Column,
	rows: Vec<usize>,
	missing: u64,
}

fn chosen<'a>(data: &'a Dataset, var: &str, by: Option<&str>) -> Result<Chosen<'a>, GraphError> {
	let column = |name: &str| {
		data.column(name).ok_or_else(|| GraphError::NoSuchVariable(name.into()))
	};
	let c = column(var)?;
	let byc = by.map(column).transpose()?;
	let rows: Vec<usize> = (0..data.rows())
		.filter(|&i| !c.data.is_missing(i) && byc.is_none_or(|b| !b.data.is_missing(i)))
		.collect();
	let missing = (data.rows() - rows.len()) as u64;
	if rows.is_empty() {
		return Err(GraphError::NoData);
	}
	Ok(Chosen { c, rows, missing })
}

const WEEKDAYS: [&str; 7] =
	["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

/// Days since 1970-01-01, a Thursday, to 0 (Sunday) through 6.
fn weekday(days: i64) -> i64 {
	(days + 4).rem_euclid(7)
}

/// STARTFROM as seconds or a number. A weekday means the last such day on or
/// before the first record, so that weekly bars are epi weeks.
fn start_value(text: &str, lo: f64, is_time: bool) -> Result<f64, GraphError> {
	let t = text.trim();
	if let Some(day) = WEEKDAYS.iter().position(|d| is_time && d.eq_ignore_ascii_case(t)) {
		let first = (lo / 86_400.0).floor() as i64;
		let start = first - (weekday(first) - day as i64).rem_euclid(7);
		return Ok(start as f64 * 86_400.0);
	}
	DateTime::parse(t)
		.map(|d| d.seconds as f64)
		.or_else(|| t.parse().ok())
		.ok_or_else(|| GraphError::BadStart(t.into()))
}

/// The weekday that the weekly bars of `graph` start on.
pub fn week_start(graph: &Graph) -> Option<&'static str> {
	first_weekday(&graph.labels)
}

fn first_weekday(labels: &[String]) -> Option<&'static str> {
	let first = epi_data::Date::parse(labels.first()?)?;
	Some(WEEKDAYS[weekday(first.days.into()) as usize])
}

/// Epidemic curve of `var`, optionally stacked by `by`. Without an
/// interval: 1 day for dates; for date-times 1 hour when the records span
/// under 3 days, else 1 day; 1 for numbers.
pub fn epi_curve(
	data: &Dataset,
	var: &str,
	by: Option<&str>,
	interval: Option<Interval>,
	start: Option<&str>,
) -> Result<Graph, GraphError> {
	let Chosen { c, rows, missing } = chosen(data, var, by)?;
	// each value in seconds (dates, date-times) or as a number
	let (vals, is_time): (Vec<f64>, bool) = match &c.data {
		ColumnData::Date(v) => (
			rows.iter()
				.map(|&i| v[i].expect("present").days as f64 * 86_400.0)
				.collect(),
			true,
		),
		ColumnData::DateTime(v) => (
			rows.iter().map(|&i| v[i].expect("present").seconds as f64).collect(),
			true,
		),
		ColumnData::Number(v) => {
			(rows.iter().map(|&i| v[i].expect("present")).collect(), false)
		}
		_ => return Err(GraphError::NotTimeLike(c.name.clone())),
	};
	let lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
	let hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
	let interval = interval.unwrap_or(match (&c.data, hi - lo < 3.0 * 86_400.0) {
		(ColumnData::DateTime(_), true) => Interval { count: 1, unit: Unit::Hours },
		_ => Interval { count: 1, unit: Unit::Days },
	});
	let start_at = start.map(|s| start_value(s, lo, is_time)).transpose()?;

	// bin index per record, and each bin's label
	let (bin_of, labels) = if !is_time {
		number_bins(&vals, lo, hi, interval, start_at)?
	} else if matches!(interval.unit, Unit::Months | Unit::Years) {
		month_bins(&vals, lo, hi, interval, start_at)?
	} else {
		clock_bins(&vals, lo, hi, interval, start_at)?
	};
	let (names, part) = split(data, by, &rows)?;
	let mut series: Vec<Series> = names
		.iter()
		.map(|n| Series { name: n.clone(), values: vec![0.0; labels.len()] })
		.collect();
	for (r, &b) in bin_of.iter().enumerate() {
		series[part[r]].values[b] += 1.0;
	}
	let unit = match interval.unit {
		Unit::Minutes => "minutes",
		Unit::Hours => "hours",
		Unit::Days => "days",
		Unit::Weeks => "weeks",
		Unit::Months => "months",
		Unit::Years => "years",
	};
	let x_title = if is_time {
		// week numbers differ between weeks from Monday (WHO) and Sunday
		// (CDC), so a chart copied into a report says which it has
		let from = first_weekday(&labels)
			.filter(|_| interval.unit == Unit::Weeks)
			.map_or_else(String::new, |day| format!(", from {day}"));
		if interval.count == 1 {
			format!("{} (per {}{from})", c.name, unit.trim_end_matches('s'))
		} else {
			format!("{} ({} {unit}{from})", c.name, interval.count)
		}
	} else {
		c.name.clone()
	};
	Ok(Graph {
		chart: Chart {
			title: format!("Epidemic curve: {}", c.name),
			x_title,
			y_title: "Count".into(),
			kind: Kind::EpiCurve { bins: labels.clone(), series },
		},
		labels,
		missing,
	})
}

/// Column chart: records per value of `var` (labels, Epi Info order),
/// optionally per value of `by`, side by side or stacked.
pub fn columns(
	data: &Dataset,
	var: &str,
	by: Option<&str>,
	stacked: bool,
) -> Result<Graph, GraphError> {
	let Chosen { c, rows, missing } = chosen(data, var, by)?;
	let (cats, cat_of) = {
		let mut levels: Vec<(Key, usize)> = Vec::new();
		for &i in &rows {
			let k = key(&c.data, i);
			if !levels.iter().any(|(l, _)| *l == k) {
				levels.push((k, i));
			}
		}
		levels.sort_by(|a, b| crate::values::compare(c, &a.0, &b.0));
		if crate::values::yes_first(&c.data) {
			levels.reverse();
		}
		let of: Vec<usize> = rows
			.iter()
			.map(|&i| {
				levels.iter()
					.position(|(l, _)| *l == key(&c.data, i))
					.expect("level")
			})
			.collect();
		(
			levels.iter()
				.map(|(_, r)| c.label(*r).unwrap_or_default())
				.collect::<Vec<_>>(),
			of,
		)
	};
	let (names, part) = split(data, by, &rows)?;
	let mut series: Vec<Series> = names
		.iter()
		.map(|n| Series { name: n.clone(), values: vec![0.0; cats.len()] })
		.collect();
	for r in 0..rows.len() {
		series[part[r]].values[cat_of[r]] += 1.0;
	}
	let title = match by {
		Some(b) => format!("{} by {b}", c.name),
		None => c.name.clone(),
	};
	Ok(Graph {
		chart: Chart {
			title,
			x_title: c.name.clone(),
			y_title: "Count".into(),
			kind: Kind::Columns { categories: cats.clone(), series, stacked },
		},
		labels: cats,
		missing,
	})
}

/// The graph types counted like columns (records per value of `var`,
/// optionally per value of `by`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountChart {
	Column,
	StackedColumn,
	/// Horizontal bars.
	Bar,
	Line,
	Area,
	Pie,
}

/// Records per value of `var` drawn as `chart`. A pie shows the values of
/// `var` alone (Epi Info allows no second variable for a pie).
pub fn counts(
	data: &Dataset,
	var: &str,
	by: Option<&str>,
	chart: CountChart,
) -> Result<Graph, GraphError> {
	let by = if chart == CountChart::Pie { None } else { by };
	let mut g = columns(data, var, by, chart == CountChart::StackedColumn)?;
	let Kind::Columns { categories, series, .. } = g.chart.kind.clone() else {
		unreachable!("columns() makes columns")
	};
	g.chart.kind = match chart {
		CountChart::Column | CountChart::StackedColumn => return Ok(g),
		CountChart::Bar => {
			g.chart.x_title = "Count".into();
			g.chart.y_title = String::new();
			Kind::Bars { categories, series }
		}
		CountChart::Line => Kind::Lines { categories, series, area: false },
		CountChart::Area => Kind::Lines { categories, series, area: true },
		CountChart::Pie => {
			g.chart.x_title = String::new();
			g.chart.y_title = String::new();
			Kind::Pie {
				slices: categories
					.into_iter()
					.zip(series[0].values.iter().copied())
					.collect(),
			}
		}
	};
	Ok(g)
}

/// R's fivenum hinges include the median in both halves for odd sample sizes.
fn box_group(name: String, mut values: Vec<f64>) -> epi_graph::BoxGroup {
	values.sort_by(f64::total_cmp);
	let median = |xs: &[f64]| xs[(xs.len() - 1) / 2].midpoint(xs[xs.len() / 2]);
	let half = values.len().div_ceil(2);
	let (q1, q3) = (median(&values[..half]), median(&values[values.len() - half..]));
	let fence = 1.5 * (q3 - q1);
	let low = values.partition_point(|v| *v < q1 - fence);
	let end = values.partition_point(|v| *v <= q3 + fence);
	let five = [values[low], q1, median(&values), q3, values[end - 1]];
	let outliers = values[..low].iter().chain(&values[end..]).copied().collect();
	epi_graph::BoxGroup { name, five, outliers }
}

/// The values of a number by group (all under the variable's own name
/// without `by`), and how many records miss either.
type Samples = Vec<(String, Vec<f64>)>;

fn samples(data: &Dataset, var: &str, by: Option<&str>) -> Result<(Samples, u64), GraphError> {
	let column = |name: &str| {
		data.column(name).ok_or_else(|| GraphError::NoSuchVariable(name.into()))
	};
	let ColumnData::Number(numbers) = &column(var)?.data else {
		return Err(GraphError::NotNumeric(var.into()));
	};
	let group = by.map(column).transpose()?;
	let mut samples = std::collections::BTreeMap::<String, Vec<f64>>::new();
	let mut missing = 0;
	for (i, value) in numbers.iter().enumerate() {
		let label = group.map_or_else(|| Some(var.into()), |g| g.label(i));
		if let (Some(name), Some(value)) = (label, value.filter(|v| v.is_finite())) {
			samples.entry(name).or_default().push(value);
		} else {
			missing += 1;
		}
	}
	if samples.is_empty() {
		return Err(GraphError::NoData);
	}
	let mut samples: Samples = samples.into_iter().collect();
	if let Some(c) = group.filter(|c| c.text_order.is_some()) {
		samples.sort_by(|a, b| c.compare_text(&a.0, &b.0));
	}
	Ok((samples, missing))
}

pub fn box_plot(data: &Dataset, var: &str, by: Option<&str>) -> Result<Graph, GraphError> {
	let (samples, missing) = samples(data, var, by)?;
	let groups = samples.into_iter().map(|(name, values)| box_group(name, values)).collect();
	let title = by.map_or_else(|| var.into(), |g| format!("{var} by {g}"));
	Ok(Graph {
		chart: Chart {
			title,
			x_title: by.unwrap_or("").into(),
			y_title: var.into(),
			kind: Kind::BoxPlot { groups },
		},
		labels: Vec::new(),
		missing,
	})
}

#[cfg(test)]
#[test]
fn boxplot_matches_r_fixtures() {
	// Generated with grDevices::boxplot.stats(x), default coef = 1.5.
	for line in include_str!("../tests/boxplot-r.txt").lines() {
		let cols: Vec<_> = line.split('|').collect();
		let nums = |s: &str| {
			s.split(',')
				.filter(|x| !x.is_empty())
				.map(|x| x.parse::<f64>().unwrap())
				.collect::<Vec<_>>()
		};
		let g = box_group(String::new(), nums(cols[0]));
		assert_eq!(g.five.as_slice(), nums(cols[1]));
		assert_eq!(g.outliers, nums(cols[2]));
	}
}

/// Normal Q–Q plots of a number, optionally one panel per `by` group.
pub fn normal_qq(
	data: &Dataset,
	var: &str,
	by: Option<&str>,
) -> Result<(Vec<Chart>, u64), GraphError> {
	let (samples, missing) = samples(data, var, by)?;
	let charts = samples
		.into_iter()
		.map(|(name, values)| {
			let qq = epi_stats::normality::normal_qq(&values).expect("finite values");
			let title = by.map_or_else(
				|| format!("Normal Q–Q plot of {var}"),
				|g| format!("Normal Q–Q plot of {var}: {g} = {name}"),
			);
			Chart {
				title,
				x_title: "Theoretical quantiles".into(),
				y_title: "Sample quantiles".into(),
				kind: Kind::Scatter { points: qq.points, line: Some(qq.line) },
			}
		})
		.collect();
	Ok((charts, missing))
}

/// Scatter of two numeric variables (records missing either are left out).
pub fn scatter(data: &Dataset, x: &str, y: &str) -> Result<(Chart, u64), GraphError> {
	let num = |n: &str| -> Result<Vec<Option<f64>>, GraphError> {
		let c = data.column(n).ok_or_else(|| GraphError::NoSuchVariable(n.into()))?;
		match &c.data {
			ColumnData::Number(v) => Ok(v.clone()),
			ColumnData::Date(v) => {
				Ok(v.iter().map(|d| d.map(|d| d.days as f64)).collect())
			}
			ColumnData::DateTime(v) => Ok(v
				.iter()
				.map(|d| d.map(|d| d.seconds as f64 / 86_400.0))
				.collect()),
			ColumnData::YesNo(v) => {
				Ok(v.iter().map(|b| b.map(|b| if b { 1.0 } else { 0.0 })).collect())
			}
			ColumnData::Text(_) => Err(GraphError::NotNumeric(c.name.clone())),
		}
	};
	let (xs, ys) = (num(x)?, num(y)?);
	let points: Vec<(f64, f64)> =
		xs.iter().zip(&ys).filter_map(|(a, b)| Some(((*a)?, (*b)?))).collect();
	if points.is_empty() {
		return Err(GraphError::NoData);
	}
	let missing = (xs.len() - points.len()) as u64;
	Ok((
		Chart {
			title: format!("{y} by {x}"),
			x_title: x.to_string(),
			y_title: y.to_string(),
			kind: Kind::Scatter { points, line: None },
		},
		missing,
	))
}

/// The Kaplan–Meier curves of a KMSURVIVAL result: survival steps from 1 at
/// time 0, censored records as ticks.
pub fn km_chart(r: &KmResult) -> Chart {
	let series =
		r.groups.iter()
			.map(|(label, c)| {
				let mut points = vec![(0.0, 1.0)];
				points.extend(c
					.rows
					.iter()
					.filter(|k| k.failures > 0.0)
					.map(|k| (k.time, k.survival)));
				let marks =
					c.rows.iter()
						.filter(|k| k.censored > 0.0)
						.map(|k| (k.time, k.survival))
						.collect();
				let name = match &r.group {
					Some(g) => format!("{g} = {label}"),
					None => r.time.clone(),
				};
				StepSeries { name, points, marks }
			})
			.collect();
	Chart {
		title: format!("Survival: {}", r.time),
		x_title: r.time.clone(),
		y_title: "Survival probability".into(),
		kind: Kind::Steps { series, y_max: Some(1.0) },
	}
}

/// The counts behind a bar graph as a text table: one row per interval or
/// category, one column per series (and a total with two or more).
pub fn table(g: &Graph) -> String {
	use std::fmt::Write;
	let series = match &g.chart.kind {
		Kind::EpiCurve { series, .. }
		| Kind::Columns { series, .. }
		| Kind::Bars { series, .. }
		| Kind::Lines { series, .. } => series,
		Kind::BoxPlot { groups } => {
			let mut out = String::from(
				"  Group   Lower whisker   Q1   Median   Q3   Upper whisker   Outliers\n",
			);
			for g in groups {
				let [lo, q1, median, q3, hi] = g.five.map(epi_data::number_text);
				writeln!(
					out,
					"  {}   {lo}   {q1}   {median}   {q3}   {hi}   {}",
					g.name,
					g.outliers.len()
				)
				.unwrap();
			}
			if g.missing > 0 {
				writeln!(
					out,
					"  ({} records with a missing value left out)",
					g.missing
				)
				.unwrap();
			}
			return out;
		}
		Kind::Pie { slices } => {
			use std::fmt::Write as _;
			let total: f64 = slices.iter().map(|s| s.1).sum();
			let w = slices
				.iter()
				.map(|s| s.0.chars().count())
				.max()
				.unwrap_or(4)
				.max(8) + 2;
			let mut o = format!("\n  {:<w$}{:>10}{:>10}\n", "", "Count", "Percent");
			for (n, v) in slices {
				writeln!(o, "  {n:<w$}{v:>10}{:>9.1}%", v / total * 100.0).unwrap();
			}
			if g.missing > 0 {
				writeln!(
					o,
					"  ({} records with a missing value left out)",
					g.missing
				)
				.unwrap();
			}
			return o;
		}
		Kind::Growth { .. }
		| Kind::Steps { .. }
		| Kind::Scatter { .. }
		| Kind::Residuals { .. }
		| Kind::Map(_) => return String::new(),
	};
	let w = g.labels.iter().map(|l| l.chars().count()).max().unwrap_or(4).max(8) + 2;
	let mut o = String::new();
	write!(o, "\n  {:<w$}", "").unwrap();
	let multi = series.len() > 1;
	for s in series {
		write!(o, "{:>12}", if multi { s.name.as_str() } else { "Count" }).unwrap();
	}
	if multi {
		write!(o, "{:>12}", "Total").unwrap();
	}
	o.push('\n');
	for (i, l) in g.labels.iter().enumerate() {
		write!(o, "  {l:<w$}").unwrap();
		for s in series {
			write!(o, "{:>12}", s.values[i]).unwrap();
		}
		if multi {
			write!(o, "{:>12}", series.iter().map(|s| s.values[i]).sum::<f64>())
				.unwrap();
		}
		o.push('\n');
	}
	if g.missing > 0 {
		writeln!(o, "  ({} records with a missing value left out)", g.missing).unwrap();
	}
	o
}

pub use epi_stats::anthstat::curves::{indicators, size_axis, REFERENCES};

/// One child's visits over the percentile curves of a growth reference, and a
/// note with how many visits were plotted and how many could not be.
pub fn growth_chart(
	data: &Dataset,
	spec: &crate::program::parser::GraphSpec,
) -> Result<(Chart, String), String> {
	use epi_stats::anthstat::{curves::percentiles, Sex};
	let g = &spec.growth;
	let column =
		|name: &str| data.column(name).ok_or_else(|| format!("Choose a field for {name}."));
	let numbers = |name: &str| match &column(name)?.data {
		ColumnData::Number(values) => Ok(values),
		_ => Err(format!("{name} must be a number.")),
	};
	let ages = numbers(&spec.var)?;
	let values = numbers(spec.more.first().ok_or("Choose a measurement field.")?)?;
	let axis = size_axis(&g.indicator);
	let coordinates = if axis.is_some() {
		numbers(spec.more.get(1).ok_or("Choose a length or height field.")?)?
	} else {
		ages
	};
	let ids = column(&g.id_field)?;
	if g.child.is_empty() {
		return Err("Choose a child ID.".into());
	}
	let sex = match g.sex.as_str() {
		"Boys" => Sex::Boy,
		"Girls" => Sex::Girl,
		_ => return Err("Choose the sex of the growth reference.".into()),
	};
	let curves = percentiles(&g.reference, &g.indicator, sex)
		.map_err(|e| e.message().to_string())?;
	let first = curves.first().ok_or("Empty reference table.")?[0];
	let last = curves.last().unwrap()[0];
	let mut visits = Vec::new();
	let mut skipped = 0;
	for i in 0..data.rows() {
		if ids.data.display(i).as_deref() != Some(&g.child) {
			continue;
		}
		match (ages[i], coordinates[i], values[i]) {
			(Some(age), Some(x), Some(value))
				if age.is_finite()
					&& age >= 0. && (first..=last).contains(&x)
					&& value.is_finite() && value > 0. =>
			{
				visits.push((age, (x, value)))
			}
			_ => skipped += 1,
		}
	}
	if visits.is_empty() {
		return Err(format!(
			"No visits to plot for {} within the reference range ({first:.1}–{last:.1} {}).",
			g.shown(),
			if axis.is_some() { "cm" } else { "months" }
		));
	}
	visits.sort_by(|a, b| a.0.total_cmp(&b.0));
	let note = format!(
		"{} visits plotted. {skipped} omitted for missing, invalid or out-of-range measurements.",
		visits.len()
	);
	let title = format!("{} · {} · {}", g.shown(), g.reference, g.sex);
	Ok((
		Chart {
			title,
			x_title: axis.unwrap_or("Age (months)").into(),
			y_title: g.indicator.clone(),
			kind: Kind::Growth {
				points: visits.into_iter().map(|(_, point)| point).collect(),
				curves,
			},
		},
		note,
	))
}
