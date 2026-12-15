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
	pub measure: String,
	pub indicator: &'static str,
	/// "Boys", "Girls", or "" (the Dashboard asks).
	pub sex: &'static str,
	/// The field that links visits to the child, and this child's value.
	pub id_field: String,
	pub child: String,
}

fn numbers(form: &Form) -> impl Iterator<Item = &str> {
	form.fields.iter().filter(|f| f.def.kind == FieldType::Number).map(|f| f.def.name.as_str())
}

fn has(name: &str, words: &[&str]) -> bool {
	let n = name.to_lowercase();
	words.iter().any(|w| n.contains(w))
}

/// The age-in-months field: one saying months first, else one saying age.
fn age_field(form: &Form) -> Option<String> {
	numbers(form)
		.find(|n| has(n, &["month", "mos"]))
		.or_else(|| numbers(form).find(|n| has(n, &["age"])))
		.map(String::from)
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

/// From a visit (`form` has a parent record `parent`), or from the child's
/// record (`form` with a related visits form `visits`, record `id`).
pub fn plan(
	form: &Form,
	values: &[String],
	parent: Option<&str>,
	id: Option<&str>,
	visits: Option<&Form>,
) -> Result<Plan, String> {
	let (target, id_field, child) = match (parent, visits, id) {
		(Some(p), _, _) if age_field(form).is_some() => (form, "FKEY", p.to_string()),
		(_, Some(v), Some(id)) => (v, "FKEY", id.to_string()),
		(_, Some(_), None) => return Err("save this child's record first".into()),
		_ => {
			return Err("this form has no visits with an age in months; open a child's record that has related visits".into())
		}
	};
	let age = age_field(target).ok_or(format!("{} has no age (months) field", target.name))?;
	let (measure, indicator) = measure_field(target)
		.ok_or(format!("{} has no weight, height, head, arm or BMI field", target.name))?;
	Ok(Plan {
		form: target.name.clone(),
		age,
		measure,
		indicator,
		sex: sex_of(form, values),
		id_field: id_field.into(),
		child,
	})
}

/// The Dashboard program: read the visits, one growth chart card.
pub fn program(source: &str, p: &Plan) -> String {
	format!(
		"READ {{{source}}}:[{}]\nGRAPH {} {} GRAPHTYPE=\"Growth chart\" IDFIELD=\"{}\" CHILD=\"{}\" REFERENCE=\"WHO 2006\" INDICATOR=\"{}\" SEX=\"{}\"\n",
		p.form, p.age, p.measure, p.id_field, p.child, p.indicator, p.sex
	)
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
	fn from_the_child_record_to_its_visits() {
		let (child, visits) = forms();
		let values = vec!["Ada".to_string(), "F".to_string()];
		let p = plan(&child, &values, None, Some("g1"), Some(&visits)).unwrap();
		assert_eq!(
			(
				p.form.as_str(),
				p.age.as_str(),
				p.measure.as_str(),
				p.indicator,
				p.sex,
				p.child.as_str()
			),
			("Visits", "AgeMonths", "WeightKg", "Weight (kg)", "Girls", "g1")
		);
		let text = program("/tmp/n.db", &p);
		assert!(
			text.starts_with("READ {/tmp/n.db}:[Visits]\nGRAPH AgeMonths WeightKg"),
			"{text}"
		);
		assert!(text.contains("IDFIELD=\"FKEY\" CHILD=\"g1\""), "{text}");
		assert!(plan(&child, &values, None, None, Some(&visits)).is_err(), "unsaved child");
		assert!(plan(&child, &values, None, Some("g1"), None).is_err(), "no visits form");
	}

	#[test]
	fn from_a_visit() {
		let (_, visits) = forms();
		let p = plan(&visits, &[], Some("g9"), None, None).unwrap();
		assert_eq!((p.form.as_str(), p.child.as_str(), p.sex), ("Visits", "g9", ""));
	}
}
