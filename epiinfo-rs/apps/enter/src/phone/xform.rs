//! A Sieben form as a form for ODK Collect (an ODK XForm).

use super::expr::{node, path, quoted};
use super::rules::{self, Behaviour, Plan};
use crate::model::{matching, page_blocks};
use epi_data::project::{comment_code, FieldDef, FieldType, Form, Rule, RuleKind};
use epi_data::Date;
use epi_ui::lang::tr;
use md5::Digest;

/// The form as the phone gets it.
#[derive(Debug, Clone)]
pub struct PhoneForm {
	pub id: String,
	pub version: String,
	pub title: String,
	pub xml: String,
	/// What the phone does not do, for the person to read.
	pub left_out: Vec<String>,
}

/// `text` inside XML: as text or in a quoted attribute.
pub fn escaped(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	for c in text.chars() {
		match c {
			'&' => out.push_str("&amp;"),
			'<' => out.push_str("&lt;"),
			'>' => out.push_str("&gt;"),
			'"' => out.push_str("&quot;"),
			// characters XML does not allow
			c if c.is_control() && !matches!(c, '\n' | '\t' | '\r') => {}
			c => out.push(c),
		}
	}
	out
}

pub fn md5_hex(data: &[u8]) -> String {
	md5::Md5::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// Where a place (one answer for two fields) is in the phone's record.
pub fn place_node(form: &Form, latitude: usize) -> String {
	format!("{}_place", node(form, latitude))
}

/// The form for the phone. `project` keeps apart forms of different
/// projects on one phone; `own_code` is Epi Info check code, which phones
/// cannot run.
pub fn phone_form(project: &str, form: &Form, rules: &[Rule], own_code: bool) -> PhoneForm {
	let mut plan = rules::plan(form, rules);
	let mut left_out = kinds_left_out(form, &plan, own_code);
	left_out.append(&mut plan.left_out);
	let writer = Writer { form, plan: &plan };
	let id = format!("sieben_{project}_{}", form.view_id);
	let body = writer.body();
	let head = |version: &str| writer.head(&id, version);
	// a changed form gets another version, so phones offer to update it
	let version = md5_hex((head("") + &body).as_bytes())[..12].to_string();
	let xml = head(&version) + &body;
	PhoneForm { id, version, title: form.name.clone(), xml, left_out }
}

/// Kinds of field the phone does not have.
fn kinds_left_out(form: &Form, plan: &Plan, own_code: bool) -> Vec<String> {
	let mut out = Vec::new();
	for f in &form.fields {
		let what = match f.def.kind {
			FieldType::Grid => {
				tr("{field}: a grid is not on the phone; fill it in here later")
			}
			FieldType::Related => {
				tr("{field}: linked records are not on the phone; add them here later")
			}
			_ if f.def.unique => {
				tr("{field}: the phone cannot see if another record has the same value; here a second A1 is saved as A1-2")
			}
			_ => continue,
		};
		out.push(what.replace("{field}", &f.def.name));
	}
	for (a, b) in &plan.places {
		let name = |i: &usize| form.fields[*i].def.name.as_str();
		out.push(tr("{fields}: asked as one place, from the phone's GPS")
			.replace("{fields}", &format!("{}, {}", name(a), name(b))));
	}
	if own_code {
		out.push(tr("The form's own check code does not run on the phone").into());
	}
	out
}

struct Writer<'a> {
	form: &'a Form,
	plan: &'a Plan,
}

impl Writer<'_> {
	fn def(&self, i: usize) -> &FieldDef {
		&self.form.fields[i].def
	}

	/// The place whose latitude (`first`) or longitude is field `i`.
	fn place(&self, i: usize) -> Option<(usize, usize)> {
		self.plan.places.iter().copied().find(|(a, b)| *a == i || *b == i)
	}

	/// A line of text on the phone, no answer: a label, or an earlier
	/// answer shown again.
	fn note(&self, i: usize) -> Option<String> {
		let def = self.def(i);
		match def.kind {
			FieldType::Label => Some(escaped(&def.prompt)),
			FieldType::Mirror => {
				let of = def.mirror_of.as_deref()?;
				let j =
					self.form.fields.iter().position(|f| {
						f.def.name.eq_ignore_ascii_case(of)
					})?;
				self.plan.fields[j].asked.then(|| {
					let at = path(self.form, j);
					let prompt = escaped(&def.prompt);
					format!("{prompt} <output value=\"{at}\"/>")
				})
			}
			_ => None,
		}
	}

	/// The record, its rules, and the lists that depend on another answer.
	fn head(&self, id: &str, version: &str) -> String {
		let (mut nodes, mut binds, mut starts, mut lists) =
			(String::new(), String::new(), String::new(), String::new());
		let mut last_saved = false;
		for i in 0..self.form.fields.len() {
			if let Some((a, b)) = self.place(i) {
				if i == a {
					let name = place_node(self.form, a);
					nodes.push_str(&format!("<{name}/>"));
					binds.push_str(&self.place_bind(&name, a, b));
				}
				continue;
			}
			let asked = self.plan.fields[i].asked;
			if !asked && self.note(i).is_none() {
				continue;
			}
			nodes.push_str(&format!("<{}/>", node(self.form, i)));
			binds.push_str(&self.bind(i));
			if asked {
				let (code, last) = self.start(i);
				last_saved |= last;
				starts.push_str(&code);
				lists.push_str(&self.narrowed_list(i));
			}
		}
		if last_saved {
			lists.push_str(
				"<instance id=\"__last-saved\" src=\"jr://instance/last-saved\"/>\n",
			);
		}
		let title = escaped(&self.form.name);
		format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<h:html xmlns="http://www.w3.org/2002/xforms" xmlns:h="http://www.w3.org/1999/xhtml" xmlns:jr="http://openrosa.org/javarosa" xmlns:orx="http://openrosa.org/xforms" xmlns:odk="http://www.opendatakit.org/xforms" xmlns:xsd="http://www.w3.org/2001/XMLSchema">
<h:head>
<h:title>{title}</h:title>
<model odk:xforms-version="1.0.0">
<instance><data id="{id}" version="{version}">{nodes}<orx:meta><orx:instanceID/></orx:meta></data></instance>
{lists}{binds}<bind nodeset="/data/orx:meta/orx:instanceID" type="string" readonly="true()" jr:preload="uid"/>
{starts}</model>
</h:head>
"#)
	}

	fn place_bind(&self, name: &str, a: usize, b: usize) -> String {
		let mut bind = format!("<bind nodeset=\"/data/{name}\" type=\"geopoint\"");
		if self.def(a).required || self.def(b).required {
			bind.push_str(" required=\"true()\"");
		}
		let show = &self.plan.fields[a].show;
		if let Some(show) = show.as_ref().or(self.plan.fields[b].show.as_ref()) {
			bind.push_str(&format!(" relevant=\"{}\"", escaped(show)));
		}
		bind + "/>\n"
	}

	fn bind(&self, i: usize) -> String {
		let (def, behaviour) = (self.def(i), &self.plan.fields[i]);
		let kind = match def.kind {
			FieldType::Number => "decimal",
			FieldType::Date => "date",
			FieldType::DateTime => "dateTime",
			FieldType::Time => "time",
			FieldType::Image => "binary",
			_ => "string",
		};
		let at = path(self.form, i);
		let mut bind = format!("<bind nodeset=\"{at}\" type=\"{kind}\"");
		let mut add = |name: &str, value: &str| {
			bind.push_str(&format!(" {name}=\"{}\"", escaped(value)));
		};
		if let Some(show) = &behaviour.show {
			add("relevant", show);
		}
		if let Some(code) = &behaviour.calculate {
			add("calculate", code);
		}
		if def.kind == FieldType::Image {
			// about 1 MB each: quick to send, clear enough to read
			add("orx:max-pixels", "2048");
		}
		if behaviour.calculate.is_some() || def.read_only || !behaviour.asked {
			add("readonly", "true()");
		} else if def.required {
			add("required", "true()");
		}
		let (condition, message) = checks(def, behaviour);
		if !condition.is_empty() {
			add("constraint", &condition);
			add("jr:constraintMsg", &message);
		}
		bind + "/>\n"
	}

	/// A new record's answer: the last record's, else the default.
	/// Also whether the last record is needed.
	fn start(&self, i: usize) -> (String, bool) {
		let at = path(self.form, i);
		let last = format!("instance('__last-saved'){at}");
		let default = self.plan.fields[i].start.clone();
		let repeat = self.def(i).repeat_last && self.def(i).kind != FieldType::Image;
		let value = match (repeat, default) {
			(true, Some(d)) => format!("if({last} != '', {last}, {d})"),
			(true, None) => last,
			(false, Some(d)) => d,
			(false, None) => return (String::new(), false),
		};
		let code = format!(
			"<odk:setvalue event=\"odk-instance-first-load\" ref=\"{at}\" value=\"{}\"/>\n",
			escaped(&value)
		);
		(code, repeat)
	}

	/// The field whose choice narrows this list (a township's villages),
	/// with its column in the code table.
	fn narrowed_by(&self, i: usize) -> Option<(usize, usize)> {
		if !matches!(self.def(i).kind, FieldType::Codes | FieldType::LegalValues) {
			return None;
		}
		let parent = |p: &usize| {
			let head = self.def(*p).code_table.first()?;
			let name = &self.def(i).name;
			let k = head.iter().skip(1).position(|t| t.eq_ignore_ascii_case(name))?;
			Some((*p, k + 1))
		};
		(0..self.form.fields.len())
			.filter(|&p| p != i && self.def(p).kind == FieldType::Codes)
			// a parent that may be hidden would leave the list empty
			.filter(|&p| {
				self.plan.fields[p].asked && self.plan.fields[p].show.is_none()
			})
			.find_map(|p| parent(&p))
	}

	fn narrowed_list(&self, i: usize) -> String {
		let Some((p, k)) = self.narrowed_by(i) else { return String::new() };
		let table = &self.def(p).code_table;
		let allowed = choices(self.def(i));
		let mut out = format!("<instance id=\"list_{}\"><root>", node(self.form, i));
		for (of, _) in choices(self.def(p)) {
			for name in matching(table, &of, k) {
				if !allowed.iter().any(|(v, _)| *v == name) {
					continue;
				}
				out.push_str(&format!(
					"<item><of>{}</of><name>{}</name></item>",
					escaped(&of),
					escaped(&name)
				));
			}
		}
		out + "</root></instance>\n"
	}

	/// The questions, page by page and group by group.
	fn body(&self) -> String {
		let mut out = String::from("<h:body>\n");
		let visible = |i: usize| {
			self.plan.fields[i].asked
				|| self.note(i).is_some() || self.place(i).is_some_and(|(a, _)| a == i)
				|| self.def(i).kind == FieldType::Group
		};
		for page in &self.form.pages {
			let mut inside = String::new();
			for (group, rows) in page_blocks(self.form, Some(page.page_id), visible) {
				let questions: String =
					rows.iter().flatten().map(|&i| self.question(i)).collect();
				match group {
					Some(g) => {
						titled(&mut inside, &self.def(g).prompt, &questions)
					}
					None => inside.push_str(&questions),
				}
			}
			titled(&mut out, &page.name, &inside);
		}
		out + "</h:body>\n</h:html>\n"
	}

	fn question(&self, i: usize) -> String {
		let def = self.def(i);
		if let Some((a, b)) = self.place(i) {
			let label = format!("{} / {}", prompt(self.def(a)), prompt(self.def(b)));
			return format!(
				"<input ref=\"/data/{}\"><label>{}</label></input>\n",
				place_node(self.form, a),
				escaped(&label)
			);
		}
		let at = path(self.form, i);
		if let Some(text) = self.note(i) {
			return format!("<input ref=\"{at}\"><label>{text}</label></input>\n");
		}
		let label = escaped(prompt(def));
		let list = choices(def);
		if list.is_empty() || self.plan.fields[i].calculate.is_some() {
			return match def.kind {
				FieldType::Image => format!(
					"<upload ref=\"{at}\" mediatype=\"image/*\"><label>{label}</label></upload>\n"
				),
				FieldType::Multiline => format!(
					"<input ref=\"{at}\" appearance=\"multiline\"><label>{label}</label></input>\n"
				),
				_ => format!(
					"<input ref=\"{at}\"><label>{label}</label></input>\n"
				),
			};
		}
		// a long list gets a search box
		let look =
			if list.len() > 15 { " appearance=\"minimal autocomplete\"" } else { "" };
		let mut out = format!("<select1 ref=\"{at}\"{look}><label>{label}</label>");
		match self.narrowed_by(i) {
			Some((p, _)) => out.push_str(&format!(
				"<itemset nodeset=\"instance('list_{}')/root/item[of = {}]\"><value ref=\"name\"/><label ref=\"name\"/></itemset>",
				node(self.form, i),
				path(self.form, p)
			)),
			None => out.push_str(&items(&list)),
		}
		out + "</select1>\n"
	}
}

fn prompt(def: &FieldDef) -> &str {
	if def.prompt.trim().is_empty() {
		&def.name
	} else {
		&def.prompt
	}
}

fn titled(out: &mut String, title: &str, inside: &str) {
	if inside.is_empty() {
		return;
	}
	let title = escaped(title);
	out.push_str(&format!("<group><label>{title}</label>\n{inside}</group>\n"));
}

fn items(list: &[(String, String)]) -> String {
	let item = |(value, label): &(String, String)| {
		let (value, label) = (escaped(value), escaped(label));
		format!("<item><label>{label}</label><value>{value}</value></item>")
	};
	list.iter().map(item).collect()
}

/// A list question's choices, (what is sent, what is read); empty for a
/// field that is not a list.
pub fn choices(def: &FieldDef) -> Vec<(String, String)> {
	let same = |t: &str| (t.trim().to_string(), t.trim().to_string());
	let all: Vec<(String, String)> = match def.kind {
		FieldType::YesNo | FieldType::Checkbox => {
			vec![("Yes".into(), tr("Yes").into()), ("No".into(), tr("No").into())]
		}
		FieldType::Option | FieldType::LegalValues => {
			def.choices.iter().map(|c| same(c)).collect()
		}
		FieldType::CommentLegal => def
			.choices
			.iter()
			.map(|c| (comment_code(c).to_string(), c.trim().to_string()))
			.collect(),
		FieldType::Codes => def
			.code_table
			.iter()
			.skip(1)
			.filter_map(|r| r.first())
			.map(|c| same(c))
			.collect(),
		_ => Vec::new(),
	};
	let mut out: Vec<(String, String)> = Vec::new();
	for c in all {
		if !c.0.is_empty() && !out.iter().any(|(v, _)| *v == c.0) {
			out.push(c);
		}
	}
	out
}

/// Everything an answer must meet, and what to say when it does not.
fn checks(def: &FieldDef, behaviour: &Behaviour) -> (String, String) {
	let mut conditions = Vec::new();
	let mut messages = Vec::new();
	if let Some((condition, message)) = limits(def) {
		conditions.push(condition);
		messages.push(message);
	}
	if let Some((condition, message)) = &behaviour.check {
		conditions.push(format!("({condition})"));
		messages.push(if message.is_empty() {
			"This does not pass its check".into()
		} else {
			message.clone()
		});
	}
	(conditions.join(" and "), messages.join(". "))
}

/// The field's own limits: range, length, a phone number's characters.
fn limits(def: &FieldDef) -> Option<(String, String)> {
	let label = prompt(def);
	let range = |write: &dyn Fn(&str) -> Option<String>| {
		let side = |limit: &Option<String>, sign: &str| {
			let limit = limit.as_deref().and_then(write)?;
			Some(format!(". {sign} {limit}"))
		};
		let sides: Vec<String> = [side(&def.lower, ">="), side(&def.upper, "<=")]
			.into_iter()
			.flatten()
			.collect();
		(!sides.is_empty()).then(|| {
			let end = |x: &Option<String>| x.clone().unwrap_or_else(|| "…".into());
			(
				sides.join(" and "),
				format!(
					"{label} must be between {} and {}",
					end(&def.lower),
					end(&def.upper)
				),
			)
		})
	};
	match def.kind {
		FieldType::Number => {
			range(&|t| t.trim().parse::<f64>().ok().map(|x| x.to_string()))
		}
		FieldType::Date => range(&|t| Some(format!("date('{}')", Date::parse_limit(t)?))),
		FieldType::Text | FieldType::Uppercase | FieldType::Multiline => {
			let n = def.max_length?;
			Some((
				format!("string-length(.) <= {n}"),
				format!("{label} can be at most {n} characters"),
			))
		}
		FieldType::Phone => Some((
			format!("regex(., {})", quoted("([ +()-]*[0-9]){3,20}[ +()-]*").ok()?),
			"Digits, spaces, + - ( ) only".into(),
		)),
		_ => None,
	}
}

/// Whether the phone's own answer to a calculated field is kept: it used
/// the day of the visit, which is not the day the record arrives.
pub fn uses_today(rules: &[Rule], field: &str) -> bool {
	rules.iter().any(|r| {
		r.kind == RuleKind::Calculate
			&& r.field.eq_ignore_ascii_case(field)
			&& ["SYSTEMDATE", "SYSTEMTIME"]
				.iter()
				.any(|word| r.expression.to_ascii_uppercase().contains(word))
	})
}
