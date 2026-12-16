use crate::model::{Card, CardOut, Kind};
use epi_analysis::program::{holds, parse_expr, Expr, Session};
use epi_data::{ColumnData, Dataset, Date};

const COMBINED_MARK: &str = "* Combined frequency: ";
const RATES_MARK: &str = "* Rates: ";
const ABERRATION_MARK: &str = "* Aberration detection: ";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Aggregate {
	pub field: String,
	pub sum: bool,
	pub condition: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
	pub fields: Vec<String>,
	pub high_to_low: bool,
	pub true_value: String,
	pub numerator: Aggregate,
	pub denominator: Aggregate,
	pub multiplier: f64,
	pub group: String,
	pub date_field: String,
	pub count_field: String,
	pub lag: usize,
	pub baseline: usize,
}

impl Default for Settings {
	fn default() -> Self {
		Self {
			fields: Vec::new(),
			high_to_low: true,
			true_value: String::new(),
			numerator: Default::default(),
			denominator: Default::default(),
			multiplier: 100.0,
			group: String::new(),
			date_field: String::new(),
			count_field: String::new(),
			lag: 7,
			baseline: 28,
		}
	}
}

pub fn is_card(kind: Kind) -> bool {
	matches!(kind, Kind::CombinedFrequency | Kind::Rates | Kind::Aberration)
}

pub fn comment(c: &Card) -> Option<String> {
	let settings = &c.surveillance;
	let line = match c.kind {
		Kind::CombinedFrequency => format!(
			"{COMBINED_MARK}{}",
			serde_json::json!({
				"fields": &settings.fields,
				"highToLow": settings.high_to_low,
				"trueValue": &settings.true_value,
			})
		),
		Kind::Rates => format!(
			"{RATES_MARK}{}",
			serde_json::json!({
				"numerator": aggregate_json(&settings.numerator),
				"denominator": aggregate_json(&settings.denominator),
				"multiplier": settings.multiplier,
				"group": &settings.group,
			})
		),
		Kind::Aberration => format!(
			"{ABERRATION_MARK}{}",
			serde_json::json!({
				"dateField": &settings.date_field,
				"countField": &settings.count_field,
				"lag": settings.lag,
				"baseline": settings.baseline,
			})
		),
		_ => return None,
	};
	Some(line)
}

fn aggregate_json(a: &Aggregate) -> serde_json::Value {
	serde_json::json!({"field": &a.field, "sum": a.sum, "condition": &a.condition})
}

pub fn from_comment(line: &str) -> Option<Card> {
	let line = line.trim();
	if let Some(text) = line.strip_prefix(COMBINED_MARK.trim_end()) {
		return combined_from_comment(text);
	}
	if let Some(text) = line.strip_prefix(RATES_MARK.trim_end()) {
		return rates_from_comment(text);
	}
	aberration_from_comment(line.strip_prefix(ABERRATION_MARK.trim_end())?)
}

fn combined_from_comment(text: &str) -> Option<Card> {
	let value = serde_json::from_str::<serde_json::Value>(text.trim()).ok()?;
	let fields = value["fields"]
		.as_array()?
		.iter()
		.filter_map(serde_json::Value::as_str)
		.map(String::from)
		.collect();
	Some(Card {
		surveillance: Settings {
			fields,
			high_to_low: value["highToLow"].as_bool().unwrap_or(true),
			true_value: value["trueValue"].as_str().unwrap_or_default().into(),
			..Default::default()
		},
		..Card::new(Kind::CombinedFrequency)
	})
}

fn rates_from_comment(text: &str) -> Option<Card> {
	let value = serde_json::from_str::<serde_json::Value>(text.trim()).ok()?;
	Some(Card {
		surveillance: Settings {
			numerator: read_aggregate(&value["numerator"]),
			denominator: read_aggregate(&value["denominator"]),
			multiplier: value["multiplier"].as_f64().unwrap_or(100.0),
			group: value["group"].as_str().unwrap_or_default().into(),
			..Default::default()
		},
		..Card::new(Kind::Rates)
	})
}

fn read_aggregate(value: &serde_json::Value) -> Aggregate {
	Aggregate {
		field: value["field"].as_str().unwrap_or_default().into(),
		sum: value["sum"].as_bool().unwrap_or(false),
		condition: value["condition"].as_str().unwrap_or_default().into(),
	}
}

fn aberration_from_comment(text: &str) -> Option<Card> {
	let value = serde_json::from_str::<serde_json::Value>(text.trim()).ok()?;
	let number = |key: &str, default| {
		value[key].as_u64().and_then(|n| usize::try_from(n).ok()).unwrap_or(default)
	};
	Some(Card {
		surveillance: Settings {
			date_field: value["dateField"].as_str().unwrap_or_default().into(),
			count_field: value["countField"].as_str().unwrap_or_default().into(),
			lag: number("lag", 7),
			baseline: number("baseline", 28),
			..Default::default()
		},
		..Card::new(Kind::Aberration)
	})
}

pub fn run(s: &Session, c: &Card) -> CardOut {
	match c.kind {
		Kind::CombinedFrequency => combined(s, c),
		Kind::Rates => rates(s, c),
		Kind::Aberration => aberration(s, c),
		_ => CardOut::default(),
	}
}

fn combined(s: &Session, c: &Card) -> CardOut {
	let Some(data) = s.data.as_ref() else {
		return failure("read a data source first");
	};
	let rows: Vec<usize> = (0..data.rows())
		.filter(|&i| s.selected.as_ref().is_none_or(|mask| mask[i]))
		.collect();
	let mut counts = Vec::new();
	for field in &c.surveillance.fields {
		let Some(column) = data.column(field) else {
			return failure(&format!("there is no variable called \"{field}\""));
		};
		let count = rows
			.iter()
			.filter(|&&i| marked_yes(&column.data, i, &c.surveillance.true_value))
			.count();
		counts.push((field.as_str(), count));
	}
	if c.surveillance.high_to_low {
		counts.sort_by_key(|row| std::cmp::Reverse(row.1));
	}
	CardOut { text: combined_text(&counts, rows.len()), ..Default::default() }
}

fn failure(message: &str) -> CardOut {
	CardOut { error: Some(message.into()), ..Default::default() }
}

fn marked_yes(column: &ColumnData, row: usize, true_value: &str) -> bool {
	let true_value = true_value.trim();
	if !true_value.is_empty() {
		return column.display(row).is_some_and(|value| {
			value.trim().eq_ignore_ascii_case(true_value)
				|| match (value.trim().parse::<f64>(), true_value.parse::<f64>()) {
					(Ok(value), Ok(expected)) => value == expected,
					_ => false,
				}
		});
	}
	match column {
		ColumnData::YesNo(values) => values[row] == Some(true),
		ColumnData::Number(values) => values[row] == Some(1.0),
		ColumnData::Text(values) => values[row].as_deref().is_some_and(|value| {
			let value = value.trim();
			value.eq_ignore_ascii_case("yes")
				|| value.eq_ignore_ascii_case("checked")
				|| value == "(+)" || value.parse::<f64>() == Ok(1.0)
		}),
		_ => false,
	}
}

fn combined_text(counts: &[(&str, usize)], total: usize) -> String {
	let width = counts.iter().map(|(field, _)| field.len()).max().unwrap_or(5).max(5);
	let mut text = format!("{:<width$}  {:>5}  {:>18}", "Field", "Count", "Percent of records");
	for (field, count) in counts {
		let percent = if total == 0 {
			"–".to_string()
		} else {
			format!("{:.1}%", *count as f64 * 100.0 / total as f64)
		};
		text.push_str(&format!("\n{field:<width$}  {count:>5}  {percent:>18}"));
	}
	text
}

struct Prepared<'a> {
	spec: &'a Aggregate,
	condition: Option<Expr>,
}

fn rates(s: &Session, c: &Card) -> CardOut {
	let Some(data) = s.data.as_ref() else {
		return failure("read a data source first");
	};
	let rows: Vec<usize> = (0..data.rows())
		.filter(|&i| s.selected.as_ref().is_none_or(|mask| mask[i]))
		.collect();
	match rates_table(data, &rows, &c.surveillance) {
		Ok(text) => CardOut { text, ..Default::default() },
		Err(message) => failure(&message),
	}
}

fn rates_table(data: &Dataset, rows: &[usize], settings: &Settings) -> Result<String, String> {
	let numerator = prepare(&settings.numerator, "Numerator")?;
	let denominator = prepare(&settings.denominator, "Denominator")?;
	let groups = rate_groups(data, rows, &settings.group)?;
	let mut rates = Vec::new();
	for (group, rows) in groups {
		let n = aggregate(data, &rows, &numerator, denominator.condition.as_ref())?;
		let d = aggregate(data, &rows, &denominator, None)?;
		rates.push((group, n, d));
	}
	Ok(rates_text(&rates, settings.multiplier))
}

fn prepare<'a>(spec: &'a Aggregate, label: &str) -> Result<Prepared<'a>, String> {
	let condition = if spec.condition.trim().is_empty() {
		None
	} else {
		Some(parse_expr(spec.condition.trim())
			.map_err(|e| format!("{label}: {}", e.message))?)
	};
	Ok(Prepared { spec, condition })
}

fn rate_groups(
	data: &Dataset,
	rows: &[usize],
	field: &str,
) -> Result<Vec<(String, Vec<usize>)>, String> {
	if field.trim().is_empty() {
		return Ok(vec![("All records".into(), rows.to_vec())]);
	}
	let column = data
		.column(field)
		.ok_or_else(|| format!("there is no variable called \"{field}\""))?;
	let mut groups = std::collections::BTreeMap::<String, Vec<usize>>::new();
	for &row in rows {
		let name = column.label(row).unwrap_or_else(|| "(missing)".into());
		groups.entry(name).or_default().push(row);
	}
	Ok(groups.into_iter().collect())
}

fn aggregate(
	data: &Dataset,
	rows: &[usize],
	prepared: &Prepared<'_>,
	extra: Option<&Expr>,
) -> Result<f64, String> {
	let field = prepared.spec.field.trim();
	let column = data
		.column(field)
		.ok_or_else(|| format!("there is no variable called \"{field}\""))?;
	let mut total = 0.0;
	for &row in rows {
		if !matches_conditions(data, row, prepared.condition.as_ref(), extra)?
			|| column.data.is_missing(row)
		{
			continue;
		}
		if prepared.spec.sum {
			total += numeric(&column.data, row)
				.ok_or_else(|| format!("{field} must contain numbers for SUM"))?;
		} else {
			total += 1.0;
		}
	}
	Ok(total)
}

fn matches_conditions(
	data: &Dataset,
	row: usize,
	first: Option<&Expr>,
	second: Option<&Expr>,
) -> Result<bool, String> {
	for condition in [first, second].into_iter().flatten() {
		if !holds(condition, data, row)? {
			return Ok(false);
		}
	}
	Ok(true)
}

fn numeric(column: &ColumnData, row: usize) -> Option<f64> {
	match column {
		ColumnData::Number(values) => values[row],
		ColumnData::YesNo(values) => values[row].map(|value| if value { 1.0 } else { 0.0 }),
		ColumnData::Text(values) => values[row].as_deref()?.trim().parse().ok(),
		_ => None,
	}
}

fn date_at(column: &ColumnData, row: usize) -> Option<Date> {
	match column {
		ColumnData::Date(values) => values[row],
		ColumnData::DateTime(values) => values[row].map(|value| value.date()),
		_ => None,
	}
}

fn daily_counts(
	s: &Session,
	settings: &Settings,
) -> Result<std::collections::BTreeMap<Date, f64>, String> {
	let data = s.data.as_ref().ok_or_else(|| "read a data source first".to_string())?;
	let field = settings.date_field.trim();
	let dates = data
		.column(field)
		.ok_or_else(|| format!("there is no variable called \"{field}\""))?;
	if !matches!(dates.data, ColumnData::Date(_) | ColumnData::DateTime(_)) {
		return Err(format!("{field} must contain dates"));
	}
	let count_field = settings.count_field.trim();
	let counts = if count_field.is_empty() {
		None
	} else {
		Some(data
			.column(count_field)
			.ok_or_else(|| format!("there is no variable called \"{count_field}\""))?)
	};
	let mut days = std::collections::BTreeMap::new();
	for row in 0..data.rows() {
		if s.selected.as_ref().is_some_and(|mask| !mask[row]) {
			continue;
		}
		let Some(date) = date_at(&dates.data, row) else { continue };
		let count = match counts {
			None => 1.0,
			Some(column) if column.data.is_missing(row) => continue,
			Some(column) => numeric(&column.data, row)
				.ok_or_else(|| format!("{count_field} must contain numbers"))?,
		};
		*days.entry(date).or_insert(0.0) += count;
	}
	Ok(days)
}

struct Day {
	date: Date,
	count: f64,
	expected: f64,
	sd: f64,
	flagged: bool,
}

fn judged_days(
	counts: &std::collections::BTreeMap<Date, f64>,
	lag: usize,
	baseline: usize,
) -> Vec<Day> {
	let (Some(first), Some(last)) = (counts.keys().next(), counts.keys().next_back()) else {
		return Vec::new();
	};
	let length = (last.days - first.days) as usize + 1;
	let at = |i| counts.get(&Date { days: first.days + i as i32 }).copied().unwrap_or(0.0);
	let values: Vec<f64> = (0..length).map(at).collect();
	(lag.saturating_add(baseline)..length)
		.map(|i| {
			let baseline = &values[i - lag - baseline..i - lag];
			let expected = baseline.iter().sum::<f64>() / baseline.len() as f64;
			let variance = baseline
				.iter()
				.map(|value| (value - expected).powi(2))
				.sum::<f64>() / (baseline.len() - 1) as f64;
			let sd = variance.sqrt();
			let count = values[i];
			Day {
				date: Date { days: first.days + i as i32 },
				count,
				expected,
				sd,
				flagged: count > expected + 2.0 * sd,
			}
		})
		.collect()
}

fn flagged_text(days: &[Day]) -> String {
	let mut text = "Date        Count  Expected  SD".to_string();
	for day in days.iter().filter(|day| day.flagged) {
		text.push_str(&format!(
			"\n{}  {:>5}  {:>8}  {}",
			day.date,
			epi_data::number_text(day.count),
			epi_data::number_text(day.expected),
			epi_data::number_text(day.sd)
		));
	}
	if text.contains('\n') {
		text
	} else {
		"No flagged days.".into()
	}
}

fn aberration(s: &Session, c: &Card) -> CardOut {
	if c.surveillance.baseline < 2 {
		return failure("choose a baseline of at least 2 days");
	}
	let days = match daily_counts(s, &c.surveillance) {
		Ok(counts) => judged_days(&counts, c.surveillance.lag, c.surveillance.baseline),
		Err(message) => return failure(&message),
	};
	let graphs = if days.is_empty() {
		Vec::new()
	} else {
		vec![epi_graph::Chart {
			title: "Daily count and alert threshold".into(),
			x_title: "Date".into(),
			y_title: "Count".into(),
			kind: epi_graph::Kind::Lines {
				categories: days.iter().map(|day| day.date.to_string()).collect(),
				series: vec![
					epi_graph::Series {
						name: "Count".into(),
						values: days.iter().map(|day| day.count).collect(),
					},
					epi_graph::Series {
						name: "Alert threshold".into(),
						values: days
							.iter()
							.map(|day| day.expected + 2.0 * day.sd)
							.collect(),
					},
				],
				area: false,
			},
		}]
	};
	CardOut { text: flagged_text(&days), graphs, ..Default::default() }
}

fn rates_text(rates: &[(String, f64, f64)], multiplier: f64) -> String {
	let width = rates.iter().map(|r| r.0.len()).max().unwrap_or(5).max(5);
	let mut text =
		format!("{:<width$}  {:>9}  {:>11}  Rate", "Group", "Numerator", "Denominator");
	for (group, numerator, denominator) in rates {
		let rate = if *denominator == 0.0 {
			"–".into()
		} else {
			rate_text(numerator / denominator * multiplier)
		};
		text.push_str(&format!(
			"\n{group:<width$}  {:>9}  {:>11}  {rate}",
			epi_data::number_text(*numerator),
			epi_data::number_text(*denominator)
		));
	}
	text
}

fn rate_text(rate: f64) -> String {
	if !rate.is_finite() {
		return "–".into();
	}
	let rounded = format!("{rate:.3e}").parse().unwrap_or(rate);
	epi_data::number_text(rounded)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::model::Dashboard;

	#[test]
	fn combined_frequency_counts_sorts_and_round_trips() {
		let dir = tempfile::tempdir().unwrap();
		std::fs::write(
			dir.path().join("symptoms.csv"),
			"Fever,Cough,Checked,Keep\nYes,1,(+),Yes\nNo,0,Yes,Yes\n(+),Yes,checked,Yes\n1,,1,Yes\n",
		)
		.unwrap();
		let mut card = Card::new(Kind::CombinedFrequency);
		card.surveillance.fields = ["Fever", "Cough", "Checked"].map(String::from).into();
		card.filter = "Keep = (+)".into();
		let other = Card { a: "Fever".into(), ..Card::new(Kind::Frequency) };
		let dashboard = Dashboard {
			source: "symptoms.csv".into(),
			cards: vec![card, other],
			..Default::default()
		};
		let program = dashboard.to_program();
		assert!(program.contains(COMBINED_MARK));
		let reopened = Dashboard::from_program(&program).unwrap();
		assert_eq!(reopened, dashboard);
		let results = reopened.run(dir.path()).unwrap();
		let text = &results.cards[0].text;
		let checked = text.find("Checked").unwrap();
		let fever = text.find("Fever").unwrap();
		let cough = text.find("Cough").unwrap();
		assert!(checked < fever && fever < cough, "{text}");
		assert!(text.contains("100.0%")
			&& text.contains("75.0%")
			&& text.contains("50.0%"));
		assert!(reopened.cards[1].filter.is_empty());
	}

	#[test]
	fn rates_aggregate_by_group_with_conditions_and_round_trip() {
		let dir = tempfile::tempdir().unwrap();
		std::fs::write(
			dir.path().join("rates.csv"),
			"Village,Ill,Population,Weight,Eligible\nA,Yes,100,2,Yes\nA,No,100,3,Yes\nA,Yes,50,4,No\nB,No,200,5,Yes\nC,No,0,6,Yes\nC,No,0,7,Yes\n",
		)
		.unwrap();
		let mut card = Card::new(Kind::Rates);
		card.surveillance.numerator = Aggregate {
			field: "Weight".into(),
			sum: true,
			condition: "Ill = (+)".into(),
		};
		card.surveillance.denominator = Aggregate {
			field: "Population".into(),
			sum: true,
			condition: "Eligible = (+)".into(),
		};
		card.surveillance.group = "Village".into();
		let dashboard = Dashboard {
			source: "rates.csv".into(),
			cards: vec![card],
			..Default::default()
		};
		let reopened = Dashboard::from_program(&dashboard.to_program()).unwrap();
		assert_eq!(reopened, dashboard);
		let results = reopened.run(dir.path()).unwrap();
		let text = &results.cards[0].text;
		let row = |name| text.lines().find(|line| line.starts_with(name)).unwrap();
		assert_eq!(
			row("A ").split_whitespace().collect::<Vec<_>>(),
			["A", "2", "200", "1"]
		);
		assert_eq!(
			row("B ").split_whitespace().collect::<Vec<_>>(),
			["B", "0", "200", "0"]
		);
		assert_eq!(row("C ").split_whitespace().collect::<Vec<_>>(), ["C", "0", "0", "–"]);
	}

	#[test]
	fn imported_true_value_overrides_standard_yes_values() {
		let values = ColumnData::Text(vec![
			Some("Yes".into()),
			Some("(+)".into()),
			Some("1.0".into()),
		]);
		assert!(!marked_yes(&values, 0, "(+)"));
		assert!(marked_yes(&values, 1, "(+)"));
		assert!(marked_yes(&values, 2, "1"));
		let mut card = Card::new(Kind::CombinedFrequency);
		card.surveillance.fields = vec!["Symptom".into()];
		card.surveillance.true_value = "(+)".into();
		let saved = comment(&card).unwrap();
		assert_eq!(from_comment(&saved), Some(card));
	}

	#[test]
	fn aberration_uses_complete_baselines_and_round_trips() {
		let dir = tempfile::tempdir().unwrap();
		let first = Date::from_ymd(2026, 1, 1).unwrap();
		let csv = (0..40).fold("Onset,Total\n".to_string(), |mut csv, i| {
			let date = Date { days: first.days + i };
			csv.push_str(&format!("{date},{}\n", if i == 39 { 10 } else { 1 }));
			csv
		});
		std::fs::write(dir.path().join("daily.csv"), csv).unwrap();
		let mut spike = Card::new(Kind::Aberration);
		spike.surveillance.date_field = "Onset".into();
		spike.surveillance.count_field = "Total".into();
		let mut flat = Card::new(Kind::Aberration);
		flat.surveillance.date_field = "Onset".into();
		let dashboard = Dashboard {
			source: "daily.csv".into(),
			cards: vec![spike, flat],
			..Default::default()
		};
		let program = dashboard.to_program();
		assert!(program.contains(ABERRATION_MARK));
		let reopened = Dashboard::from_program(&program).unwrap();
		assert_eq!(reopened, dashboard);
		let results = reopened.run(dir.path()).unwrap();
		let out = &results.cards[0];
		let epi_graph::Kind::Lines { categories, series, .. } = &out.graphs[0].kind else {
			panic!("aberration must draw lines");
		};
		assert_eq!(categories.first().map(String::as_str), Some("2026-02-05"));
		assert_eq!(categories.last().map(String::as_str), Some("2026-02-09"));
		assert_eq!(categories.len(), 5, "the first 35 days have no threshold");
		assert_eq!(series[0].values, [1.0, 1.0, 1.0, 1.0, 10.0]);
		assert_eq!(series[1].values, [1.0; 5]);
		assert_eq!(out.text.lines().count(), 2);
		assert_eq!(
			out.text.lines().nth(1).unwrap().split_whitespace().collect::<Vec<_>>(),
			["2026-02-09", "10", "1", "0"]
		);
		assert_eq!(results.cards[1].text, "No flagged days.");
	}
}
