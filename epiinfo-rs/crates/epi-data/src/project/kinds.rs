//! Field types and what a field holds.

use super::*;

/// A Codes field stores its columns as field ids ("#12"): put the field
/// names in their place.
pub(super) fn name_code_columns(fields: &mut [StoredField]) {
	let names: Vec<(i64, String)> =
		fields.iter().map(|f| (f.field_id, f.def.name.clone())).collect();
	for f in fields.iter_mut().filter(|f| f.def.kind == FieldType::Codes) {
		let Some(head) = f.def.code_table.first_mut() else { continue };
		for h in head.iter_mut().skip(1) {
			let id = h.strip_prefix('#').and_then(|x| x.parse::<i64>().ok());
			if let Some((_, n)) = names.iter().find(|(fid, _)| Some(*fid) == id) {
				*h = n.clone();
			}
		}
	}
}

/// A grid's data table, as Epi Info names it: form, page, grid.
pub(super) fn grid_table(form: &Form, page_id: i64, grid: &str) -> String {
	format!("{}{page_id}{grid}", form.name)
}

/// Option, legal-values and comment-legal fields need their choices.
pub(super) fn check_choices(def: &FieldDef) -> Result<(), DataError> {
	if matches!(def.kind, FieldType::Option | FieldType::LegalValues | FieldType::CommentLegal)
		&& def.choices.is_empty()
	{
		return Err(DataError::Format(format!("{} needs its list of choices", def.name)));
	}
	Ok(())
}

/// Before anything is saved: a Mirror's field and a Codes table's fields
/// must be on the form.
pub(super) fn check_links(form: &Form, def: &FieldDef) -> Result<(), DataError> {
	match def.kind {
		FieldType::Mirror => {
			let src = def
				.mirror_of
				.as_deref()
				.filter(|s| !s.trim().is_empty())
				.ok_or_else(|| {
					DataError::Format(format!(
						"{}: choose the field it shows",
						def.name
					))
				})?;
			if form.field(src).is_none() {
				return Err(DataError::Format(format!(
					"{}: there is no field {src} to show",
					def.name
				)));
			}
		}
		FieldType::Codes => {
			let head = def.code_table.first().ok_or_else(|| {
				DataError::Format(format!("{} needs its code table", def.name))
			})?;
			if let Some(m) = head.iter().skip(1).find(|h| form.field(h).is_none()) {
				return Err(DataError::Format(format!(
					"{}: there is no field {m} to fill (add it first)",
					def.name
				)));
			}
		}
		_ => {}
	}
	Ok(())
}

/// Whether field `i` sits beside the field before it on its page (the
/// same height, further right), as Epi Info lays forms out.
pub fn beside_previous(form: &Form, i: usize) -> bool {
	let f = &form.fields[i];
	let Some(prev) = form.fields[..i].iter().rev().find(|p| p.page_id == f.page_id) else {
		return false;
	};
	(f.def.top - prev.def.top).abs() < 0.015 && f.def.left > prev.def.left + 0.15
}

/// Check an entered value against the field's rules: required, range,
/// length, choices. `Ok` for a valid (or allowed missing) value.
pub fn validate(def: &FieldDef, v: &FieldValue) -> Result<(), String> {
	let label = if def.prompt.is_empty() { def.name.clone() } else { def.prompt.clone() };
	if matches!(v, FieldValue::Missing)
		|| matches!(v, FieldValue::Text(t) if t.trim().is_empty())
	{
		return if def.required { Err(format!("{label} is required")) } else { Ok(()) };
	}
	match (def.kind, v) {
		(FieldType::Number, FieldValue::Number(x)) => {
			if !x.is_finite() {
				return Err(number_error(&x.to_string()));
			}
			let lo = def.lower.as_deref().and_then(|s| finite_number(s.trim()));
			let hi = def.upper.as_deref().and_then(|s| finite_number(s.trim()));
			if lo.is_some_and(|l| *x < l) || hi.is_some_and(|h| *x > h) {
				return Err(format!(
					"{label} must be between {} and {}",
					def.lower.as_deref().unwrap_or("…"),
					def.upper.as_deref().unwrap_or("…")
				));
			}
		}
		(FieldType::Date, FieldValue::Date(d)) => {
			let lo = def.lower.as_deref().and_then(Date::parse_limit);
			let hi = def.upper.as_deref().and_then(Date::parse_limit);
			if lo.is_some_and(|l| *d < l) || hi.is_some_and(|h| *d > h) {
				return Err(format!(
					"{label} must be between {} and {}",
					def.lower.as_deref().unwrap_or("…"),
					def.upper.as_deref().unwrap_or("…")
				));
			}
		}
		(
			FieldType::Text | FieldType::Uppercase | FieldType::Multiline,
			FieldValue::Text(t),
		) => {
			if def.max_length.is_some_and(|m| t.chars().count() > m as usize) {
				return Err(format!(
					"{label} can be at most {} characters",
					def.max_length.unwrap_or(0)
				));
			}
		}
		(FieldType::CommentLegal, FieldValue::Text(t)) => {
			if !def.choices.iter().any(|c| c == t || comment_code(c) == t.trim()) {
				return Err(format!(
					"{label}: \"{t}\" is not one of the allowed values"
				));
			}
		}
		(FieldType::LegalValues, FieldValue::Text(t)) => {
			if !def.choices.iter().any(|c| c == t) {
				return Err(format!(
					"{label}: \"{t}\" is not one of the allowed values"
				));
			}
		}
		(FieldType::Option, FieldValue::Choice(i)) => {
			if *i < 0 || *i as usize >= def.choices.len() {
				return Err(format!("{label}: choose one of the options"));
			}
		}
		(FieldType::DateTime, FieldValue::DateTime(_))
		| (FieldType::Checkbox | FieldType::YesNo, FieldValue::Bool(_)) => {}
		(FieldType::Time | FieldType::Phone | FieldType::AutoId, FieldValue::Text(_)) => {}
		(FieldType::Codes, FieldValue::Text(t)) => {
			if def.code_table.len() > 1
				&& !def.code_table
					.iter()
					.skip(1)
					.any(|r| r.first().is_some_and(|c| c.trim() == t.trim()))
			{
				return Err(format!("{label}: \"{t}\" is not in its code table"));
			}
		}
		(FieldType::Image, FieldValue::Image(b)) => {
			if b.len() > MAX_IMAGE {
				return Err(format!(
					"{}: the picture is {} MB; at most {} MB",
					def.name,
					b.len() / 1_000_000,
					MAX_IMAGE / 1_000_000
				));
			}
		}
		(k, other) => {
			return Err(format!("{label}: a {} field cannot hold {other:?}", k.label()))
		}
	}
	Ok(())
}

/// Turn typed text into a field's value (for entry boxes): numbers, dates
/// in YYYY-MM-DD (or the other forms Date::parse knows), Yes/No.
/// "9:5", "0905", "09.05", "9:05 pm" → "09:05" / "21:05".
pub fn parse_time(t: &str) -> Option<String> {
	let l = t.trim().to_ascii_lowercase();
	let (body, pm, am) = if let Some(b) = l.strip_suffix("pm") {
		(b.trim(), true, false)
	} else if let Some(b) = l.strip_suffix("am") {
		(b.trim(), false, true)
	} else {
		(l.as_str(), false, false)
	};
	let (h, m) = match body.split_once([':', '.']) {
		Some((h, m)) => (h.trim().parse::<u32>().ok()?, m.trim().parse::<u32>().ok()?),
		None if body.len() == 4 && body.chars().all(|c| c.is_ascii_digit()) => {
			(body[..2].parse().ok()?, body[2..].parse().ok()?)
		}
		None => (body.parse().ok()?, 0),
	};
	let h = match (pm, am, h) {
		(true, _, 1..=11) => h + 12,
		(_, true, 12) => 0,
		(true | false, _, h) if (pm || am) && !(1..=12).contains(&h) => return None,
		_ => h,
	};
	(h < 24 && m < 60).then(|| format!("{h:02}:{m:02}"))
}

/// A typed number, excluding infinities and NaN.
pub fn finite_number(text: &str) -> Option<f64> {
	text.parse::<f64>().ok().filter(|x| x.is_finite())
}

fn number_error(text: &str) -> String {
	format!("\"{text}\" is not a number")
}

/// What was typed as a value of this kind, or what is wrong with it. An empty
/// checkbox is No, as Epi Info 7 stores it; any other empty field is missing.
pub fn parse_entry(kind: FieldType, text: &str) -> Result<FieldValue, String> {
	let t = text.trim();
	if t.is_empty() {
		if kind == FieldType::Checkbox {
			return Ok(FieldValue::Bool(false));
		}
		return Ok(FieldValue::Missing);
	}
	match kind {
		FieldType::Number => {
			finite_number(t).map(FieldValue::Number).ok_or_else(|| number_error(t))
		}
		FieldType::Date => Date::parse(t).map(FieldValue::Date).ok_or_else(|| {
			format!("\"{t}\" is not a real date: check the day and month")
		}),
		FieldType::DateTime => {
			DateTime::parse(t).map(FieldValue::DateTime).ok_or_else(|| {
				format!("\"{t}\" is not a real date and time: check the day, month and HH:MM")
			})
		}
		FieldType::Time => parse_time(t)
			.map(FieldValue::Text)
			.ok_or_else(|| format!("\"{t}\" is not a time (e.g. 14:30)")),
		FieldType::Phone => {
			let digits = t.chars().filter(|c| c.is_ascii_digit()).count();
			if t.chars().all(|c| c.is_ascii_digit() || " +-()".contains(c))
				&& (3..=20).contains(&digits)
			{
				Ok(FieldValue::Text(
					t.split_whitespace().collect::<Vec<_>>().join(" "),
				))
			} else {
				Err(format!("\"{t}\" is not a phone number (digits, spaces, + - ( ) only)"))
			}
		}
		FieldType::Checkbox | FieldType::YesNo => match t.to_ascii_lowercase().as_str() {
			"yes" | "y" | "1" | "true" | "(+)" => Ok(FieldValue::Bool(true)),
			"no" | "n" | "0" | "false" | "(-)" => Ok(FieldValue::Bool(false)),
			_ => Err(format!("\"{t}\": answer Yes or No")),
		},
		FieldType::Uppercase => Ok(FieldValue::Text(t.to_uppercase())),
		FieldType::Option => t
			.parse::<i64>()
			.map(FieldValue::Choice)
			.map_err(|_| "choose one of the options".into()),
		FieldType::Label => Ok(FieldValue::Missing),
		_ => Ok(FieldValue::Text(text.to_string())),
	}
}
