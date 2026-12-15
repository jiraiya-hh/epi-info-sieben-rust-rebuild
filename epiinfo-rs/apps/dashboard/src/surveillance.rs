use crate::model::{Card, CardOut, Kind};
use epi_analysis::program::Session;
use epi_data::ColumnData;

const COMBINED_MARK: &str = "* Combined frequency: ";

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
	pub fields: Vec<String>,
	pub high_to_low: bool,
}

impl Default for Settings {
	fn default() -> Self {
		Self { fields: Vec::new(), high_to_low: true }
	}
}

pub fn is_card(kind: Kind) -> bool {
	kind == Kind::CombinedFrequency
}

pub fn comment(c: &Card) -> Option<String> {
	(c.kind == Kind::CombinedFrequency).then(|| {
		format!(
			"{COMBINED_MARK}{}",
			serde_json::json!({
				"fields": &c.surveillance.fields,
				"highToLow": c.surveillance.high_to_low,
			})
		)
	})
}

pub fn from_comment(line: &str) -> Option<Card> {
	let text = line.trim().strip_prefix(COMBINED_MARK.trim_end())?;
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
		},
		..Card::new(Kind::CombinedFrequency)
	})
}

pub fn run(s: &Session, c: &Card) -> CardOut {
	match c.kind {
		Kind::CombinedFrequency => combined(s, c),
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
}
