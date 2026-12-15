//! "Growth chart for this child": from a child's record (or one of its
//! visits) straight to that child's growth chart in the Dashboard, as Epi
//! Info 7's Nutrition project goes from patient to chart.
//!
//! The visits form needs an age in months and a measurement (weight,
//! length/height, head or arm circumference, BMI). The fields are found by
//! their names; the Dashboard card can change any choice.

use epi_data::project::{FieldType, Form};

/// What the chart shows.
#[derive(Debug, PartialEq)]
pub struct Plan {
	/// The visits form.
	pub form: String,
	pub age: String,
	/// The age field counts years: the chart uses it × 12.
	pub years: bool,
	pub measure: String,
	pub indicator: &'static str,
	/// "Boys", "Girls", or "" (the Dashboard asks).
	pub sex: &'static str,
	/// This child's record (the visits' FKEY) and name for headings.
	pub child: String,
	pub name: String,
}

fn numbers(form: &Form) -> impl Iterator<Item = &str> {
	form.fields.iter().filter(|f| f.def.kind == FieldType::Number).map(|f| f.def.name.as_str())
}

fn has(name: &str, words: &[&str]) -> bool {
	let n = name.to_lowercase();
	words.iter().any(|w| n.contains(w))
}

/// The age field, and whether it counts years: one saying months first,
/// else one saying age (in years unless it says months).
fn age_field(form: &Form) -> Option<(String, bool)> {
	if let Some(n) = numbers(form).find(|n| has(n, &["month", "mos"])) {
		return Some((n.to_string(), false));
	}
	numbers(form).find(|n| has(n, &["age"])).map(|n| (n.to_string(), true))
}

/// The first measurement field and its WHO 2006 indicator.
fn measure_field(form: &Form) -> Option<(String, &'static str)> {
	const KINDS: [(&[&str], &str); 5] = [
		(&["weight", "wt", "kg"], "Weight (kg)"),
		(&["height", "length", "ht", "cm"], "Length/height (cm)"),
		(&["head", "hc"], "Head circumference (cm)"),
		(&["muac", "arm"], "Arm circumference (cm)"),
		(&["bmi"], "BMI (kg/m²)"),
	];
	KINDS.iter().find_map(|(words, indicator)| {
		numbers(form)
			.find(|n| has(n, words) && !has(n, &["age", "month"]))
			.map(|n| (n.to_string(), *indicator))
	})
}

/// A visits form a growth chart can use: an age and a measurement.
pub fn fits(form: &Form) -> bool {
	age_field(form).is_some() && measure_field(form).is_some()
}

/// The child's name for headings: a text field saying name, else "".
fn name_of(form: &Form, values: &[String]) -> String {
	let named = |i: &usize| {
		let f = &form.fields[*i];
		f.def.kind == FieldType::Text && has(&f.def.name, &["name"])
	};
	(0..form.fields.len())
		.filter(named)
		.filter_map(|i| values.get(i).map(|v| v.trim()))
		.filter(|v| !v.is_empty())
		.collect::<Vec<_>>()
		.join(" ")
}

/// Boys or girls from a sex field's value (M/F, Male/Female, Boy/Girl, 1/2).
pub fn sex_of(form: &Form, values: &[String]) -> &'static str {
	let Some(i) = form.fields.iter().position(|f| has(&f.def.name, &["sex", "gender"])) else {
		return "";
	};
	match values.get(i).map(|v| v.trim().to_lowercase()).as_deref() {
		Some(v) if v.starts_with('m') || v.starts_with('b') || v == "1" => "Boys",
		Some(v) if v.starts_with('f') || v.starts_with('g') || v == "2" => "Girls",
		_ => "",
	}
}

/// The chart for one child: its form and record (`values`, saved as
/// `id`), and the visits form.
pub fn plan(
	child: &Form,
	values: &[String],
	id: Option<&str>,
	visits: Option<&Form>,
) -> Result<Plan, String> {
	let Some(visits) = visits else {
		return Err("this form has no visits with an age; open a child's record that has related visits".into());
	};
	let id = id.ok_or("save this child's record first")?;
	let (age, years) = age_field(visits).ok_or(format!("{} has no age field", visits.name))?;
	let (measure, indicator) = measure_field(visits)
		.ok_or(format!("{} has no weight, height, head, arm or BMI field", visits.name))?;
	Ok(Plan {
		form: visits.name.clone(),
		age,
		years,
		measure,
		indicator,
		sex: sex_of(child, values),
		child: id.to_string(),
		name: name_of(child, values),
	})
}

/// The Dashboard program: read the visits, (age in months,) one growth
/// chart card.
pub fn program(source: &str, p: &Plan) -> String {
	let q = |v: &str| v.replace('"', "\"\"");
	let mut out = format!("READ {{{source}}}:[{}]\n", p.form);
	let mut age = p.age.clone();
	if p.years {
		age = "AgeInMonths".into();
		// a Dashboard defined variable, so the card can show and change it
		out.push_str(&format!(
			"* Recoded variable: {{\"how\":\"expression\",\"name\":\"{age}\",\"source\":\"\",\"expr\":\"{} * 12\",\"numeric\":true,\"otherwise\":\"\",\"rows\":[]}}\nDEFINE {age} NUMERIC\nASSIGN {age} = {} * 12\n",
			p.age, p.age
		));
	}
	out.push_str(&format!(
		"GRAPH {age} {} GRAPHTYPE=\"Growth chart\" IDFIELD=\"FKEY\" CHILD=\"{}\" REFERENCE=\"WHO 2006\" INDICATOR=\"{}\" SEX=\"{}\"",
		p.measure, q(&p.child), p.indicator, p.sex
	));
	if !p.name.is_empty() {
		out.push_str(&format!(" CHILDNAME=\"{}\"", q(&p.name)));
	}
	out.push('\n');
	out
}

#[cfg(test)]
mod tests {
	use super::*;
	use epi_data::project::{FieldDef, Project};

	fn forms() -> (Form, Form) {
		let dir = tempfile::tempdir().unwrap();
		let mut p = Project::create(&dir.path().join("n.db"), "N").unwrap();
		for (form, fields) in [
			(
				"Child",
				[
					("Name", FieldType::Text),
					("Sex", FieldType::Text),
					("Weight", FieldType::Text),
				],
			),
			(
				"Visits",
				[
					("AgeMonths", FieldType::Number),
					("WeightKg", FieldType::Number),
					("HeightCm", FieldType::Number),
				],
			),
		] {
			let page = p.add_form(form).unwrap().pages[0].page_id;
			for (name, kind) in fields {
				p.add_field(form, page, &FieldDef::new(name, name, kind)).unwrap();
			}
		}
		(p.form("Child").unwrap(), p.form("Visits").unwrap())
	}

	#[test]
	fn a_named_child_and_its_visits() {
		let (child, visits) = forms();
		let values = vec!["Ada".to_string(), "F".to_string(), String::new()];
		let p = plan(&child, &values, Some("g1"), Some(&visits)).unwrap();
		assert_eq!(
			(p.form.as_str(), p.age.as_str(), p.years, p.measure.as_str()),
			("Visits", "AgeMonths", false, "WeightKg")
		);
		assert_eq!(
			(p.indicator, p.sex, p.child.as_str(), p.name.as_str()),
			("Weight (kg)", "Girls", "g1", "Ada")
		);
		let text = program("/tmp/n.db", &p);
		assert!(
			text.starts_with("READ {/tmp/n.db}:[Visits]\nGRAPH AgeMonths WeightKg"),
			"{text}"
		);
		assert!(text.contains("IDFIELD=\"FKEY\" CHILD=\"g1\""), "{text}");
		assert!(text.trim_end().ends_with("CHILDNAME=\"Ada\""), "{text}");
		assert!(plan(&child, &values, None, Some(&visits)).is_err(), "unsaved child");
		assert!(plan(&child, &values, Some("g1"), None).is_err(), "no visits form");
	}

	#[test]
	fn an_age_in_years_is_charted_in_months() {
		let (child, visits) = forms();
		let mut p = plan(&child, &[], Some("g1"), Some(&visits)).unwrap();
		(p.age, p.years) = ("Age".into(), true);
		let text = program("/tmp/n.db", &p);
		assert!(
			text.contains("ASSIGN AgeInMonths = Age * 12\nGRAPH AgeInMonths WeightKg"),
			"{text}"
		);
		assert!(!text.contains("CHILDNAME"), "no name, no CHILDNAME: {text}");
	}
}
