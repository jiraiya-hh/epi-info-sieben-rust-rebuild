//! Reuse in form design, as in Epi Info's MakeView: templates (a block of
//! questions saved once and added to any form) and forms made from a
//! spreadsheet — either a questionnaire design sheet (one row per question:
//! Question, Name, Type, Required, Choices, Page, limits, Show only if; Epi Info's "form
//! from Excel") or a line list (one column per variable, its rows can come
//! in as records).
//!
//! A template file is JSON: {"epiinfo_template": 1, "name", "pages":
//! [{"name", "fields": [{name, question, type, required, read_only,
//! repeat_last, lower, upper, max_length, choices, related}]}], "rules":
//! [{field, kind, expression, message}]}.

use epi_data::project::{check_name, FieldDef, FieldType, Form, Project, Rule, RuleKind};
use epi_data::DataError;
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Template {
	pub name: String,
	pub pages: Vec<(String, Vec<FieldDef>)>,
	pub rules: Vec<Rule>,
}

fn kind_name(k: FieldType) -> &'static str {
	use FieldType::*;
	match k {
		Text => "text",
		Label => "label",
		Uppercase => "uppercase",
		Multiline => "multiline",
		Number => "number",
		Date => "date",
		DateTime => "datetime",
		Time => "time",
		Checkbox => "checkbox",
		YesNo => "yesno",
		Option => "option",
		LegalValues => "list",
		CommentLegal => "codedlist",
		Phone => "phone",
		AutoId => "autoid",
		Image => "photo",
		Related => "related",
		CommandButton => "button",
		Group => "group",
		Codes => "codes",
		Mirror => "mirror",
		Grid => "grid",
	}
}

/// A type as written in a template or a design sheet ("Yes/No",
/// "Numeric", "Dropdown", "Options", "GPS"…; Epi Info's words too).
pub fn kind_from(s: &str) -> Option<FieldType> {
	use FieldType::*;
	let k: String = s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
	Some(match k.as_str() {
		"text" | "string" | "textinput" => Text,
		"label" | "title" | "labeltitle" | "heading" | "note" => Label,
		"uppercase" | "textuppercase" => Uppercase,
		"multiline" | "notes" | "longtext" => Multiline,
		"number" | "numeric" | "integer" | "decimal" => Number,
		"date" => Date,
		"datetime" => DateTime,
		"time" => Time,
		"checkbox" => Checkbox,
		"yesno" | "yn" | "boolean" => YesNo,
		"option" | "options" | "radio" | "selectone" => Option,
		"list" | "legalvalues" | "dropdown" => LegalValues,
		"codedlist" | "commentlegal" => CommentLegal,
		"codes" | "codetable" => Codes,
		"mirror" => Mirror,
		"grid" | "table" => Grid,
		"phone" | "phonenumber" => Phone,
		"autoid" | "guid" | "id" => AutoId,
		"photo" | "image" => Image,
		"related" | "relate" => Related,
		"button" | "commandbutton" => CommandButton,
		"group" | "section" | "box" => Group,
		_ => return None,
	})
}

impl Template {
	pub fn to_json(&self) -> String {
		let pages: Vec<Value> = self
			.pages
			.iter()
			.map(|(name, fields)| {
				let fs: Vec<Value> = fields
					.iter()
					.map(|d| {
						json!({"name": d.name, "question": d.prompt, "type": kind_name(d.kind), "required": d.required, "read_only": d.read_only,
							   "repeat_last": d.repeat_last, "lower": d.lower, "upper": d.upper, "max_length": d.max_length, "choices": d.choices, "related": d.related, "code_table": d.code_table, "mirror_of": d.mirror_of,
							   "unique": d.unique, "group_columns": d.group_columns, "grid": d.grid.iter().map(|c| json!({"name": c.name, "heading": c.text, "type": kind_name(c.kind), "choices": c.choices})).collect::<Vec<_>>()})
					})
					.collect();
				json!({"name": name, "fields": fs})
			})
			.collect();
		let rules: Vec<Value> = self.rules.iter().map(|r| json!({"field": r.field, "kind": r.kind.name(), "expression": r.expression, "message": r.message})).collect();
		serde_json::to_string_pretty(
			&json!({"epiinfo_template": 1, "name": self.name, "pages": pages, "rules": rules}),
		)
		.unwrap_or_default()
	}

	/// One field of a template file.
	fn field_from_json(f: &Value) -> Result<FieldDef, String> {
		let s = |x: &Value, k: &str| x.get(k).and_then(Value::as_str).map(str::to_string);
		let b = |x: &Value, k: &str| x.get(k).and_then(Value::as_bool).unwrap_or(false);
		let kind = s(f, "type")
			.as_deref()
			.and_then(kind_from)
			.ok_or("a field of unknown type")?;
		let mut d = FieldDef::new(
			&s(f, "name").unwrap_or_default(),
			&s(f, "question").unwrap_or_default(),
			kind,
		);
		(d.required, d.read_only, d.repeat_last) =
			(b(f, "required"), b(f, "read_only"), b(f, "repeat_last"));
		(d.lower, d.upper, d.related, d.mirror_of) =
			(s(f, "lower"), s(f, "upper"), s(f, "related"), s(f, "mirror_of"));
		d.unique = b(f, "unique");
		d.group_columns = f
			.get("group_columns")
			.and_then(Value::as_u64)
			.filter(|n| (1..=3).contains(n))
			.map(|n| n as usize);
		d.max_length = f.get("max_length").and_then(Value::as_u64).map(|m| m as u32);
		d.choices = f
			.get("choices")
			.and_then(Value::as_array)
			.map(|a| a.iter().filter_map(|c| c.as_str().map(str::to_string)).collect())
			.unwrap_or_default();
		d.grid = f
			.get("grid")
			.and_then(Value::as_array)
			.map(|cols| {
				cols.iter()
					.map(|c| epi_data::project::GridColumn {
						name: s(c, "name").unwrap_or_default(),
						text: s(c, "heading").unwrap_or_default(),
						kind: s(c, "type")
							.as_deref()
							.and_then(kind_from)
							.unwrap_or(FieldType::Text),
						choices: c
							.get("choices")
							.and_then(Value::as_array)
							.map(|a| {
								a.iter().filter_map(|x| {
									x.as_str()
										.map(str::to_string)
								})
								.collect()
							})
							.unwrap_or_default(),
					})
					.collect()
			})
			.unwrap_or_default();
		d.code_table = f
			.get("code_table")
			.and_then(Value::as_array)
			.map(|rows| {
				rows.iter()
					.filter_map(Value::as_array)
					.map(|r| {
						r.iter().filter_map(|c| {
							c.as_str().map(str::to_string)
						})
						.collect()
					})
					.collect()
			})
			.unwrap_or_default();
		Ok(d)
	}

	pub fn from_json(text: &str) -> Result<Template, String> {
		let v: Value = serde_json::from_str(text)
			.map_err(|e| format!("not a template file: {e}"))?;
		if v.get("epiinfo_template").is_none() {
			return Err("not an Epi Info template file".into());
		}
		let s = |x: &Value, k: &str| x.get(k).and_then(Value::as_str).map(str::to_string);
		let mut t =
			Template { name: s(&v, "name").unwrap_or_default(), ..Default::default() };
		for p in v.get("pages").and_then(Value::as_array).into_iter().flatten() {
			let mut fields = Vec::new();
			for f in p.get("fields").and_then(Value::as_array).into_iter().flatten() {
				fields.push(Self::field_from_json(f)?);
			}
			t.pages.push((s(p, "name").unwrap_or_else(|| "Page".into()), fields));
		}
		for r in v.get("rules").and_then(Value::as_array).into_iter().flatten() {
			if let Some(kind) = s(r, "kind").as_deref().and_then(RuleKind::from_name) {
				t.rules.push(Rule {
					field: s(r, "field").unwrap_or_default(),
					kind,
					expression: s(r, "expression").unwrap_or_default(),
					message: s(r, "message").unwrap_or_default(),
				});
			}
		}
		Ok(t)
	}

	/// One page of a form (or all pages) as a template.
	pub fn of_form(
		project: &Project,
		form: &Form,
		page: Option<i64>,
	) -> Result<Template, DataError> {
		let rules = project.rules(form)?;
		let pages: Vec<(String, Vec<FieldDef>)> = form
			.pages
			.iter()
			.filter(|p| page.is_none_or(|id| p.page_id == id))
			.map(|p| {
				(
					p.name.clone(),
					form.fields
						.iter()
						.filter(|f| f.page_id == p.page_id)
						.map(|f| f.def.clone())
						.collect(),
				)
			})
			.collect();
		let names: Vec<&str> =
			pages.iter().flat_map(|(_, f)| f.iter().map(|d| d.name.as_str())).collect();
		let rules = rules
			.into_iter()
			.filter(|r| names.iter().any(|n| n.eq_ignore_ascii_case(&r.field)))
			.collect();
		let name = match page {
			Some(id) => form
				.pages
				.iter()
				.find(|p| p.page_id == id)
				.map(|p| p.name.clone())
				.unwrap_or_default(),
			None => form.name.clone(),
		};
		Ok(Template { name, pages, rules })
	}
}

/// Add a template to a form: a one-page template onto `page_id`, more
/// pages as new pages. A field whose name the form has already gets a
/// number (Age → Age1), and the template's rules follow the new names.
/// Returns how many fields were added.
pub fn apply(
	project: &mut Project,
	form_name: &str,
	page_id: i64,
	t: &Template,
) -> Result<usize, String> {
	let e = |x: epi_data::DataError| x.to_string();
	let mut renames: Vec<(String, String)> = Vec::new();
	let mut added = 0;
	// an empty page takes the template's first page (and its name)
	let empty =
		!project.form(form_name).map_err(e)?.fields.iter().any(|f| f.page_id == page_id);
	for (k, (page_name, fields)) in t.pages.iter().enumerate() {
		let target = if t.pages.len() == 1 {
			page_id
		} else if k == 0 && empty {
			project.rename_page(page_id, page_name).map_err(e)?;
			page_id
		} else {
			project.add_page(form_name, page_name).map_err(e)?.page_id
		};
		for d in fields {
			let form = project.form(form_name).map_err(e)?;
			let taken: Vec<String> =
				form.fields.iter().map(|f| f.def.name.clone()).collect();
			let mut def = d.clone();
			// a mirror of a field renamed earlier in this template follows it
			if let Some(m) = &def.mirror_of {
				if let Some((_, to)) =
					renames.iter().find(|(f, _)| f.eq_ignore_ascii_case(m))
				{
					def.mirror_of = Some(to.clone());
				}
			}
			if taken.iter().any(|n| n.eq_ignore_ascii_case(&d.name)) {
				def.name = (1..)
					.map(|i| format!("{}{i}", d.name))
					.find(|n| !taken.iter().any(|x| x.eq_ignore_ascii_case(n)))
					.unwrap();
				renames.push((d.name.clone(), def.name.clone()));
			}
			// a related form the project lacks: made, as the designer does
			if let (FieldType::Related, Some(r)) = (def.kind, &def.related) {
				if !project
					.form_names()
					.map_err(e)?
					.iter()
					.any(|f| f.eq_ignore_ascii_case(r))
				{
					project.add_form(r).map_err(e)?;
				}
			}
			project.add_field(form_name, target, &def).map_err(e)?;
			added += 1;
		}
	}
	let form = project.form(form_name).map_err(e)?;
	for r in &t.rules {
		let mut field = r.field.clone();
		let mut expr = r.expression.clone();
		for (from, to) in &renames {
			if field.eq_ignore_ascii_case(from) {
				field = to.clone();
			}
			expr = epi_data::project::rename_in(&expr, from, to);
		}
		project.set_rule(&form, &field, r.kind, Some((&expr, &r.message))).map_err(e)?;
	}
	Ok(added)
}

/// Ready-made templates (offered with the user's own).
pub fn builtin() -> Vec<Template> {
	vec![interview(), demographics(), symptoms(), location()]
}

/// A field of kind `k`.
fn field(name: &str, q: &str, k: FieldType) -> FieldDef {
	FieldDef::new(name, q, k)
}

/// `d` changed by `g`.
fn with(mut d: FieldDef, g: &dyn Fn(&mut FieldDef)) -> FieldDef {
	g(&mut d);
	d
}

/// A check-code rule on `field`.
fn rule(field: &str, kind: RuleKind, e: &str, m: &str) -> Rule {
	Rule { field: field.into(), kind, expression: e.into(), message: m.into() }
}

/// The Interview template.
fn interview() -> Template {
	Template {
		name: "Interview".into(),
		pages: vec![(
			"Interview".into(),
			vec![
				with(field("Interviewer", "Interviewer", FieldType::Text), &|d| {
					d.repeat_last = true
				}),
				with(
					field(
						"InterviewDate",
						"Date of interview",
						FieldType::Date,
					),
					&|d| d.required = true,
				),
				with(field("Consent", "Consent given?", FieldType::YesNo), &|d| {
					d.required = true
				}),
			],
		)],
		rules: vec![rule("InterviewDate", RuleKind::Default, "SYSTEMDATE", "")],
	}
}

/// The Demographics template.
fn demographics() -> Template {
	Template {
		name: "Demographics".into(),
		pages: vec![(
			"Person".into(),
			vec![
				field("FullName", "Name", FieldType::Text),
				with(field("Sex", "Sex", FieldType::CommentLegal), &|d| {
					d.choices = vec!["1- Male".into(), "2- Female".into()]
				}),
				field("DOB", "Date of birth", FieldType::Date),
				with(field("AgeYears", "Age (years)", FieldType::Number), &|d| {
					(d.lower, d.upper) = (Some("0".into()), Some("120".into()))
				}),
				with(field("Village", "Village / ward", FieldType::Text), &|d| {
					d.repeat_last = true
				}),
				field("Phone", "Phone", FieldType::Phone),
			],
		)],
		rules: vec![rule("AgeYears", RuleKind::Calculate, "YEARS(DOB, SYSTEMDATE)", "")],
	}
}

/// The Symptoms template.
fn symptoms() -> Template {
	Template {
		name: "Symptoms".into(),
		pages: vec![(
			"Symptoms".into(),
			vec![
				field("Fever", "Fever", FieldType::YesNo),
				field("Cough", "Cough", FieldType::YesNo),
				field("Diarrhoea", "Diarrhoea", FieldType::YesNo),
				field("Vomiting", "Vomiting", FieldType::YesNo),
				field("Rash", "Rash", FieldType::YesNo),
				field("Onset", "Date of first symptom", FieldType::Date),
			],
		)],
		rules: vec![
			rule(
				"Onset",
				RuleKind::ShowIf,
				"Fever = (+) OR Cough = (+) OR Diarrhoea = (+) OR Vomiting = (+) OR Rash = (+)",
				"",
			),
			rule(
				"Onset",
				RuleKind::Check,
				"Onset <= SYSTEMDATE",
				"The date of first symptom cannot be in the future",
			),
		],
	}
}

/// The Location template.
fn location() -> Template {
	Template {
		name: "Location".into(),
		pages: vec![(
			"Location".into(),
			vec![
				field("Address", "Address", FieldType::Multiline),
				with(
					field(
						"Latitude",
						"Latitude (−90 to 90)",
						FieldType::Number,
					),
					&|d| {
						(d.lower, d.upper) =
							(Some("-90".into()), Some("90".into()))
					},
				),
				with(
					field(
						"Longitude",
						"Longitude (−180 to 180)",
						FieldType::Number,
					),
					&|d| {
						(d.lower, d.upper) =
							(Some("-180".into()), Some("180".into()))
					},
				),
			],
		)],
		rules: Vec::new(),
	}
}

/// The folder for the user's own templates.
pub fn folder() -> std::path::PathBuf {
	epi_data::resolve(
		&std::env::current_dir().unwrap_or_default(),
		"~/Documents/EpiInfo/Templates",
	)
}

/// The user's saved templates: (name, file).
pub fn saved() -> Vec<(String, std::path::PathBuf)> {
	let mut v: Vec<(String, std::path::PathBuf)> = std::fs::read_dir(folder())
		.into_iter()
		.flatten()
		.filter_map(|e| e.ok().map(|e| e.path()))
		.filter(|p| p.extension().is_some_and(|x| x == "json"))
		.map(|p| {
			(
				p.file_stem()
					.map(|s| s.to_string_lossy().to_string())
					.unwrap_or_default(),
				p,
			)
		})
		.collect();
	v.sort();
	v
}

/// A valid field name from a spreadsheet heading ("Date of onset" →
/// DateOfOnset), not one of `taken`.
fn heading_name(h: &str, taken: &[String]) -> String {
	let n = h.trim();
	if check_name(n).is_ok() && !taken.iter().any(|t| t.eq_ignore_ascii_case(n)) {
		return n.to_string();
	}
	crate::design::name_from_question(n, taken)
}

/// A line list: one field per column, its type from the column's values
/// (text with 2 to 12 repeated values becomes a list of legal values).
fn from_line_list(d: &epi_data::Dataset, name: &str) -> Template {
	let mut taken: Vec<String> = Vec::new();
	let mut fields = Vec::new();
	for c in &d.columns {
		let fname = heading_name(&c.name, &taken);
		taken.push(fname.clone());
		let kind = match &c.data {
			epi_data::ColumnData::Number(_) => FieldType::Number,
			epi_data::ColumnData::YesNo(_) => FieldType::YesNo,
			epi_data::ColumnData::Date(_) => FieldType::Date,
			epi_data::ColumnData::DateTime(_) => FieldType::DateTime,
			epi_data::ColumnData::Text(_) => FieldType::Text,
		};
		let mut def = FieldDef::new(&fname, c.name.trim(), kind);
		if kind == FieldType::Text {
			let mut vals: Vec<String> = (0..d.rows())
				.filter_map(|i| c.data.display(i))
				.map(|s| s.trim().to_string())
				.filter(|s| !s.is_empty())
				.collect();
			let n = vals.len();
			vals.sort();
			vals.dedup();
			if (2..=12).contains(&vals.len()) && n >= 2 * vals.len() {
				def.kind = FieldType::LegalValues;
				def.choices = vals;
			}
		}
		fields.push(def);
	}
	Template { name: name.into(), pages: vec![("Page 1".into(), fields)], rules: Vec::new() }
}

/// Find a dash between two numbers, allowing signed bounds.
fn numeric_range(range: &str) -> Option<(&str, &str)> {
	range.match_indices('-').find_map(|(i, _)| {
		let (lo, hi) = (range[..i].trim(), range[i + 1..].trim());
		let finite = |s: &str| s.parse::<f64>().is_ok_and(f64::is_finite);
		(finite(lo) && finite(hi)).then_some((lo, hi))
	})
}

fn apply_sheet_range(def: &mut FieldDef, bounds: &str, ignored: &mut Vec<String>) {
	if let Some((lo, hi)) = numeric_range(bounds) {
		def.lower.get_or_insert_with(|| lo.into());
		def.upper.get_or_insert_with(|| hi.into());
	} else {
		ignored.push(format!("Range ({}): {bounds}", def.name));
	}
}

/// Accept one field-to-literal equality, using the same parser as check code.
fn sheet_condition(condition: &str, fields: &[String]) -> Option<String> {
	use epi_analysis::program::parser::{parse_expr, BinOp, Expr};

	let Expr::Bin(BinOp::Eq, left, right) = parse_expr(condition).ok()? else {
		return None;
	};
	let Expr::Var(field) = *left else { return None };
	let known = |name: &str| fields.iter().any(|f| f.eq_ignore_ascii_case(name));
	if !known(&field) {
		return None;
	}
	let quote = |value: &str| format!("\"{}\"", value.replace('"', "\"\""));
	let literal = match *right {
		Expr::Str(value) => quote(&value),
		Expr::Yes => "(+)".into(),
		Expr::No => "(-)".into(),
		Expr::Num(n) if n.is_finite() => n.to_string(),
		Expr::Neg(n) => match *n {
			Expr::Num(x) if x.is_finite() => (-x).to_string(),
			_ => return None,
		},
		Expr::Var(value)
			if !known(&value)
				&& value.chars().all(|c| c.is_alphanumeric() || c == '_') =>
		{
			quote(&value)
		}
		_ => return None,
	};
	Some(format!("{field} = {literal}"))
}

fn sheet_choices(
	text: Option<String>,
	kind: FieldType,
	question: &str,
	row: usize,
) -> Result<Vec<String>, String> {
	let choices: Vec<_> = text
		.as_deref()
		.unwrap_or_default()
		.split([';', '|', '\n', ','])
		.map(str::trim)
		.filter(|x| !x.is_empty())
		.map(str::to_owned)
		.collect();
	if matches!(kind, FieldType::Option | FieldType::LegalValues | FieldType::CommentLegal)
		&& choices.is_empty()
	{
		return Err(format!(
			"row {row}: {question} needs its choices (e.g. Rice; Fish; Salad)"
		));
	}
	Ok(choices)
}

/// A form from a spreadsheet. A design sheet (a "Question" and a "Type"
/// column) gives one field per row; any other sheet is a line list: one
/// field per column, its type from the values (numbers, dates, yes/no;
/// text with up to 12 different values becomes a drop-down list).
pub fn from_sheet(
	d: &epi_data::Dataset,
	name: &str,
) -> Result<(Template, bool, Vec<String>), String> {
	let mut used = Vec::new();
	let mut col = |names: &[&str]| {
		let (index, column) = d.columns.iter().enumerate().find(|(_, c)| {
			names.iter().any(|n| c.name.trim().eq_ignore_ascii_case(n))
		})?;
		used.push(index);
		Some(column)
	};
	if let (Some(q), Some(ty)) = (
		col(&["Question", "Prompt", "Label"]),
		col(&["Type", "Question_Type", "Field type"]),
	) {
		let name_c = col(&["Name", "Variable", "Variable_Name", "Field", "Field name"]);
		let req_c = col(&["Required"]);
		let list_c = col(&["Choices", "List", "List_Values", "Values", "Options"]);
		let page_c = col(&["Page", "PageId", "Page name"]);
		let show_c =
			col(&["Show only if", "Show if", "Show_if", "Relevant", "If_Condition"]);
		let (lower, upper) = (col(&["Lower", "Min"]), col(&["Upper", "Max"]));
		let range = col(&["Range"]);
		let mut ignored: Vec<_> = d
			.columns
			.iter()
			.enumerate()
			.filter(|(index, _)| !used.contains(index))
			.map(|(_, c)| c.name.clone())
			.collect();
		let mut pages: Vec<(String, Vec<FieldDef>)> = Vec::new();
		let mut conditions = Vec::new();
		let mut taken: Vec<String> = Vec::new();
		for i in 0..d.rows() {
			let get = |c: Option<&epi_data::Column>| {
				c.and_then(|c| c.data.display(i))
					.map(|s| s.trim().to_string())
					.filter(|s| !s.is_empty())
			};
			let Some(question) = get(Some(q)) else { continue };
			let tname = get(Some(ty)).unwrap_or_else(|| "Text".into());
			let kind = kind_from(&tname).ok_or_else(|| format!("row {}: type \"{tname}\" is not known (Text, Number, Date, Time, Yes/No, Options, Dropdown, Label…)", i + 2))?;
			let fname = match get(name_c) {
				Some(n) => heading_name(&n.replace(' ', "_"), &taken),
				None => crate::design::name_from_question(&question, &taken),
			};
			taken.push(fname.clone());
			let mut def = FieldDef::new(&fname, &question, kind);
			(def.lower, def.upper) = (get(lower), get(upper));
			if let Some(bounds) = get(range) {
				apply_sheet_range(&mut def, &bounds, &mut ignored);
			}
			def.required = get(req_c).is_some_and(|r| {
				matches!(
					r.to_lowercase().as_str(),
					"yes" | "true" | "1" | "y" | "required"
				)
			});
			def.choices = sheet_choices(get(list_c), kind, &question, i + 2)?;
			if let Some(cond) = get(show_c) {
				conditions.push((fname, cond));
			}
			let page = get(page_c)
				.map(|p| {
					if p.chars().all(|c| c.is_ascii_digit()) {
						format!("Page {p}")
					} else {
						p
					}
				})
				.unwrap_or_else(|| "Page 1".into());
			match pages.iter_mut().find(|(n, _)| *n == page) {
				Some((_, f)) => f.push(def),
				None => pages.push((page, vec![def])),
			}
		}
		if pages.is_empty() {
			return Err("the sheet has no questions".into());
		}
		let mut rules = Vec::new();
		for (field, condition) in conditions {
			if let Some(expression) = sheet_condition(&condition, &taken) {
				rules.push(rule(&field, RuleKind::ShowIf, &expression, ""));
			} else if let Some(column) = show_c {
				ignored.push(format!("{} ({field}): {condition}", column.name));
			}
		}
		return Ok((Template { name: name.into(), pages, rules }, true, ignored));
	}
	// a line list
	Ok((from_line_list(d, name), false, Vec::new()))
}

/// Bring a line list's rows into the form made from it (same order of
/// columns and fields). Returns how many records.
pub fn import_rows(
	project: &mut Project,
	form_name: &str,
	d: &epi_data::Dataset,
) -> Result<usize, String> {
	use epi_data::project::FieldValue as V;
	let form = project.form(form_name).map_err(|e| e.to_string())?;
	let fields: Vec<&epi_data::project::StoredField> =
		form.fields.iter().filter(|f| f.def.kind.has_data()).collect();
	for i in 0..d.rows() {
		let mut vals = Vec::new();
		for (c, f) in d.columns.iter().zip(&fields) {
			let v = match (&c.data, f.def.kind) {
				(epi_data::ColumnData::Number(x), _) => x[i].map(V::Number),
				(epi_data::ColumnData::YesNo(x), _) => x[i].map(V::Bool),
				(epi_data::ColumnData::Date(x), _) => x[i].map(V::Date),
				(epi_data::ColumnData::DateTime(x), _) => x[i].map(V::DateTime),
				(epi_data::ColumnData::Text(x), _) => x[i].clone().map(V::Text),
			};
			vals.push((f.def.name.clone(), v.unwrap_or(V::Missing)));
		}
		project.save(&form, None, &vals).map_err(|e| format!("row {}: {e}", i + 2))?;
	}
	Ok(d.rows())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn tmp(name: &str) -> std::path::PathBuf {
		let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let p = dir.join(name);
		let _ = std::fs::remove_file(&p);
		p
	}

	#[test]
	fn templates_round_trip_and_add_with_renames() {
		for t in builtin() {
			assert_eq!(Template::from_json(&t.to_json()).unwrap(), t, "{}", t.name);
		}
		let mut p = Project::create(&tmp("tpl.db"), "T").unwrap();
		let f = p.add_form("Cases").unwrap();
		let page = f.pages[0].page_id;
		let sym = builtin().into_iter().find(|t| t.name == "Symptoms").unwrap();
		assert_eq!(apply(&mut p, "Cases", page, &sym).unwrap(), 6);
		// again: names get numbers and the rules follow them
		apply(&mut p, "Cases", page, &sym).unwrap();
		let f = p.form("Cases").unwrap();
		assert!(f.field("Fever1").is_some() && f.field("Onset1").is_some());
		let rules = p.rules(&f).unwrap();
		assert!(
			rules.iter().any(|r| r.field == "Onset1"
				&& r.kind == RuleKind::ShowIf
				&& r.expression.contains("Fever1 = (+)")),
			"{rules:?}"
		);
		// saved from the form, read back
		let t = Template::of_form(&p, &f, Some(page)).unwrap();
		let back = Template::from_json(&t.to_json()).unwrap();
		assert_eq!(back.pages[0].1.len(), 12);
		assert!(back.rules.len() >= 4);
	}

	#[test]
	fn form_from_a_design_sheet() {
		let csv = tmp("design.csv");
		std::fs::write(&csv, "Question,Name,Type,Required,Choices,Page,Show if\nWhat is your age?,,Numeric,yes,,1,\nSex,,Dropdown,,Male;Female,1,\nPregnant?,,Yes/No,,,2,Sex = \"Female\"\nMain food,,Options,,Rice;Fish,2,\n").unwrap();
		let d = epi_data::open(&csv, None).unwrap();
		let (t, design, ignored) = from_sheet(&d, "Survey").unwrap();
		assert!(design);
		assert!(ignored.is_empty());
		assert_eq!(t.pages.len(), 2);
		let p1: Vec<&str> = t.pages[0].1.iter().map(|f| f.name.as_str()).collect();
		assert_eq!(p1, ["WhatIsYourAge", "Sex"]);
		assert!(t.pages[0].1[0].required && t.pages[0].1[0].kind == FieldType::Number);
		assert_eq!(t.pages[0].1[1].choices, ["Male", "Female"]);
		assert_eq!(t.rules[0].field, "Pregnant");
		let mut p = Project::create(&tmp("design.db"), "S").unwrap();
		let f = p.add_form("Survey").unwrap();
		apply(&mut p, "Survey", f.pages[0].page_id, &t).unwrap();
		let f = p.form("Survey").unwrap();
		assert_eq!(
			f.pages.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
			["Page 1", "Page 2"]
		); // the empty first page took the sheet's first
		let bad = tmp("bad.csv");
		std::fs::write(&bad, "Question,Type\nAge,Weird\n").unwrap();
		assert!(from_sheet(&epi_data::open(&bad, None).unwrap(), "X")
			.unwrap_err()
			.contains("Weird"));
	}

	#[test]
	fn form_and_records_from_a_line_list() {
		let csv = tmp("list.csv");
		std::fs::write(&csv, "Case no,Village,Age,Ill,Onset\n1,Loikaw,34,Yes,2026-11-20\n2,Demoso,8,No,\n3,Loikaw,61,Yes,2026-11-22\n4,Loikaw,19,No,\n").unwrap();
		let d = epi_data::open(&csv, None).unwrap();
		let (t, design, ignored) = from_sheet(&d, "Cases").unwrap();
		assert!(!design);
		assert!(ignored.is_empty());
		let kinds: Vec<(String, FieldType)> =
			t.pages[0].1.iter().map(|f| (f.name.clone(), f.kind)).collect();
		assert_eq!(
			kinds,
			vec![
				("CaseNo".into(), FieldType::Number),
				("Village".into(), FieldType::LegalValues),
				("Age".into(), FieldType::Number),
				("Ill".into(), FieldType::YesNo),
				("Onset".into(), FieldType::Date)
			]
		);
		let mut p = Project::create(&tmp("list.db"), "L").unwrap();
		let f = p.add_form("Cases").unwrap();
		apply(&mut p, "Cases", f.pages[0].page_id, &t).unwrap();
		assert_eq!(import_rows(&mut p, "Cases", &d).unwrap(), 4);
		let back = epi_data::open(p.path.as_path(), Some("Cases")).unwrap();
		assert_eq!(back.rows(), 4);
		assert_eq!(
			back.column("Village").unwrap().data.display(1).as_deref(),
			Some("Demoso")
		);
		assert_eq!(
			back.column("Onset").unwrap().data.display(2).as_deref(),
			Some("2026-11-22")
		);
	}
}
