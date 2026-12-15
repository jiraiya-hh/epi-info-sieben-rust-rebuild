use crate::model::{Card, CardOut, Kind};
use epi_analysis::program::{holds, parse_expr, Expr, Session};
use epi_data::{ColumnData, Dataset};

const COMBINED_MARK: &str = "* Combined frequency: ";
const RATES_MARK: &str = "* Rates: ";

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
	pub numerator: Aggregate,
	pub denominator: Aggregate,
	pub multiplier: f64,
	pub group: String,
}

impl Default for Settings {
	fn default() -> Self {
		Self {
			fields: Vec::new(),
			high_to_low: true,
			numerator: Default::default(),
			denominator: Default::default(),
			multiplier: 100.0,
			group: String::new(),
		}
	}
}

pub fn is_card(kind: Kind) -> bool {
	matches!(kind, Kind::CombinedFrequency | Kind::Rates)
}

pub fn comment(c: &Card) -> Option<String> {
	let settings = &c.surveillance;
	let line = match c.kind {
		Kind::CombinedFrequency => format!(
			"{COMBINED_MARK}{}",
			serde_json::json!({
				"fields": &settings.fields,
				"highToLow": settings.high_to_low,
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
	rates_from_comment(line.strip_prefix(RATES_MARK.trim_end())?)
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

pub fn run(s: &Session, c: &Card) -> CardOut {
	match c.kind {
		Kind::CombinedFrequency => combined(s, c),
		Kind::Rates => rates(s, c),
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
		let count = rows.iter().filter(|&&i| marked_yes(&column.data, i)).count();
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

fn marked_yes(column: &ColumnData, row: usize) -> bool {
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
}
