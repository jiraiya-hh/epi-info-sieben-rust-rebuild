//! A form's rules as the phone will follow them, and which fields are
//! questions there. A rule the phone cannot follow is named, with the
//! reason; Sieben still applies it when the record arrives.

use super::expr::{self, path, Questions};
use crate::model::{filled_by, gps_pairs};
use epi_analysis::program::{parse_expr, Expr};
use epi_data::project::{mentions, FieldType, Form, Rule, RuleKind};
use epi_ui::lang::tr;

/// What the phone does with one field.
#[derive(Debug, Clone, Default)]
pub struct Behaviour {
	/// A question (or a worked-out answer) on the phone.
	pub asked: bool,
	pub show: Option<String>,
	pub calculate: Option<String>,
	/// The condition an answer must meet, and what to say if it does not.
	pub check: Option<(String, String)>,
	/// What a new record starts with.
	pub start: Option<String>,
}

pub struct Plan {
	pub fields: Vec<Behaviour>,
	/// Latitude and longitude asked as one place, from the phone's GPS.
	pub places: Vec<(usize, usize)>,
	pub left_out: Vec<String>,
}

/// One rule, read: its field, and what it says.
struct Read<'a> {
	field: usize,
	kind: RuleKind,
	expr: Expr,
	rule: &'a Rule,
}

fn position(form: &Form, name: &str) -> Option<usize> {
	form.fields.iter().position(|f| f.def.name.eq_ignore_ascii_case(name))
}

/// Decide every field and rule. Rules are taken in order; one that would
/// make a circle (A from B, B from A) is refused, because the phone would
/// refuse the whole form.
pub fn plan(form: &Form, rules: &[Rule]) -> Plan {
	let mut left_out = Vec::new();
	let mut read = Vec::new();
	for rule in rules {
		let Some(field) = position(form, &rule.field) else { continue };
		match parse_expr(&rule.expression) {
			Ok(expr) => read.push(Read { field, kind: rule.kind, expr, rule }),
			Err(e) => left_out.push(refusal(rule, &e.message)),
		}
	}
	let places = places(form, &read);
	let mut fields: Vec<Behaviour> = (0..form.fields.len())
		.map(|i| Behaviour { asked: askable(form, i, &read), ..Default::default() })
		.collect();
	for (a, b) in &places {
		(fields[*a].asked, fields[*b].asked) = (false, false);
	}
	calculations(form, &read, &mut fields, &mut left_out);
	other_rules(form, &read, &places, &mut fields, &mut left_out);
	Plan { fields, places, left_out }
}

fn refusal(rule: &Rule, why: &str) -> String {
	let what = match rule.kind {
		RuleKind::ShowIf => tr("{field}: always shown on the phone ({why})"),
		RuleKind::Calculate => {
			tr("{field}: worked out when the record arrives, not on the phone ({why})")
		}
		RuleKind::Check => tr("{field}: not checked on the phone ({why})"),
		RuleKind::Default => tr("{field}: starts empty on the phone ({why})"),
	};
	what.replace("{field}", &rule.field).replace("{why}", why)
}

/// Whether a field can be a question on the phone at all.
fn askable(form: &Form, i: usize, rules: &[Read]) -> bool {
	let def = &form.fields[i].def;
	if !def.kind.has_data() || def.kind == FieldType::AutoId || filled_by(form)[i].is_some() {
		return false;
	}
	// nothing to answer: a locked box that nothing fills
	!def.read_only
		|| def.repeat_last
		|| rules.iter().any(|r| {
			r.field == i && matches!(r.kind, RuleKind::Calculate | RuleKind::Default)
		})
}

/// The location pairs the phone's GPS can answer.
fn places(form: &Form, rules: &[Read]) -> Vec<(usize, usize)> {
	let free = |i: usize| {
		!form.fields[i].def.read_only
			&& filled_by(form)[i].is_none()
			&& !rules.iter().any(|r| {
				r.field == i
					&& matches!(r.kind, RuleKind::Calculate | RuleKind::Default)
			})
	};
	gps_pairs(form).into_iter().filter(|(a, b)| free(*a) && free(*b)).collect()
}

/// Calculated fields. One the phone cannot work out is not on it, and then
/// neither is any calculation that uses it: so again until nothing changes.
fn calculations(form: &Form, rules: &[Read], fields: &mut [Behaviour], left_out: &mut Vec<String>) {
	loop {
		let mut dropped = false;
		for r in rules.iter().filter(|r| r.kind == RuleKind::Calculate) {
			if !fields[r.field].asked {
				continue;
			}
			match calculation(form, r, fields) {
				Ok(code) => fields[r.field].calculate = Some(code),
				Err(why) => {
					left_out.push(refusal(r.rule, &why));
					fields[r.field] = Behaviour::default();
					dropped = true;
				}
			}
		}
		if !dropped {
			return;
		}
	}
}

fn calculation(form: &Form, r: &Read, fields: &[Behaviour]) -> Result<String, String> {
	let asked: Vec<bool> = fields.iter().map(|f| f.asked).collect();
	let kind = form.fields[r.field].def.kind;
	let code = expr::value(&r.expr, kind, &Questions { form, asked: &asked, own: None })?;
	no_circle(form, r.field, &code, fields)?;
	Ok(code)
}

/// Refuse a rule through which a field would depend on itself.
fn no_circle(form: &Form, i: usize, code: &str, fields: &[Behaviour]) -> Result<(), String> {
	let mut seen = vec![false; fields.len()];
	let mut waiting = uses(form, code);
	while let Some(j) = waiting.pop() {
		if j == i {
			return Err("it depends on itself".into());
		}
		if !std::mem::replace(&mut seen[j], true) {
			for other in [&fields[j].show, &fields[j].calculate].into_iter().flatten() {
				waiting.extend(uses(form, other));
			}
		}
	}
	Ok(())
}

/// The fields a phone expression reads.
fn uses(form: &Form, code: &str) -> Vec<usize> {
	(0..form.fields.len()).filter(|&j| mentions_path(code, &path(form, j))).collect()
}

/// `code` has exactly this path, not a longer one (/data/Age in /data/AgeUnit).
fn mentions_path(code: &str, path: &str) -> bool {
	code.match_indices(path).any(|(at, _)| {
		let next = code[at + path.len()..].chars().next();
		!next.is_some_and(|c| c.is_alphanumeric() || c == '_')
	})
}

/// Show-only-if, checks and starting values.
fn other_rules(
	form: &Form,
	rules: &[Read],
	places: &[(usize, usize)],
	fields: &mut [Behaviour],
	left_out: &mut Vec<String>,
) {
	let asked: Vec<bool> = fields.iter().map(|f| f.asked).collect();
	for r in rules.iter().filter(|r| r.kind != RuleKind::Calculate) {
		let i = r.field;
		let place = places.iter().any(|(a, b)| *a == i || *b == i);
		let shown_note = r.kind == RuleKind::ShowIf
			&& matches!(form.fields[i].def.kind, FieldType::Label | FieldType::Mirror);
		if !asked[i] && !place && !shown_note {
			continue;
		}
		let q = Questions { form, asked: &asked, own: None };
		let done = match r.kind {
			RuleKind::ShowIf => expr::condition(&r.expr, &q).and_then(|code| {
				no_circle(form, i, &code, fields)?;
				fields[i].show = Some(code);
				Ok(())
			}),
			RuleKind::Check if place => Err("the place comes from the GPS".into()),
			RuleKind::Check => check(form, r, &asked).map(|code| {
				fields[i].check = Some((code, r.rule.message.clone()));
			}),
			_ => expr::value(&r.expr, form.fields[i].def.kind, &q)
				.map(|code| fields[i].start = Some(code)),
		};
		if let Err(why) = done {
			left_out.push(refusal(r.rule, &why));
		}
	}
}

/// A check waits until every question it mentions is answered, as here.
fn check(form: &Form, r: &Read, asked: &[bool]) -> Result<String, String> {
	let q = Questions { form, asked, own: Some(r.field) };
	let passes = expr::passes(&r.expr, &q)?;
	let mut code = String::new();
	for (j, f) in form.fields.iter().enumerate() {
		if j != r.field && mentions(&r.rule.expression, &f.def.name) {
			code.push_str(&format!("{} = '' or ", path(form, j)));
		}
	}
	Ok(format!("{code}{passes}"))
}
