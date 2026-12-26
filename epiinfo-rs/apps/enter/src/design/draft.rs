//! The field being edited, before it is saved.

use super::*;

/// A field name from the question, as Epi Info makes it: the words joined
/// with capitals ("What is your age?" → WhatIsYourAge), only letters and
/// digits (A–Z), "N" in front of a leading digit, at most 40 characters,
/// and a number added if the form has the name already. A question with
/// no Latin letters (e.g. Burmese) gives Field, Field1, …
pub fn name_from_question(question: &str, taken: &[String]) -> String {
	let mut name: String = question
		.split(|c: char| !c.is_ascii_alphanumeric())
		.filter(|w| !w.is_empty())
		.map(|w| {
			let mut c = w.chars();
			let first = c.next().unwrap().to_ascii_uppercase();
			std::iter::once(first).chain(c).collect::<String>()
		})
		.collect();
	if name.is_empty() {
		name = "Field".into();
	}
	if name.starts_with(|c: char| c.is_ascii_digit()) {
		name.insert(0, 'N');
	}
	name.truncate(40);
	if epi_data::project::check_name(&name).is_err() {
		name = format!("F{name}"); // a reserved word such as Date
	}
	let used = |n: &str| taken.iter().any(|t| t.eq_ignore_ascii_case(n));
	if !used(&name) {
		return name;
	}
	(1..).map(|k| format!("{name}{k}")).find(|n| !used(n)).unwrap()
}

/// One builder row as an expression, e.g. Ill = (+), Sex = "2", Age >= 12.
pub fn condition_text(form: &Form, field: &str, op: &str, value: &str) -> Option<String> {
	let f = form.field(field)?;
	let v = value.trim();
	if v.is_empty() {
		return None;
	}
	let lit = match f.def.kind {
		FieldType::YesNo | FieldType::Checkbox => {
			if v == "Yes" {
				"(+)".into()
			} else {
				"(-)".into()
			}
		}
		FieldType::Number => epi_data::project::finite_number(v)?.to_string(),
		FieldType::Option => f.def.choices.iter().position(|c| c == v)?.to_string(),
		FieldType::CommentLegal => format!("\"{}\"", comment_code(v)),
		_ => format!("\"{}\"", v.replace('"', "")),
	};
	Some(format!("{} {op} {lit}", f.def.name))
}

/// A date limit as typed (day or month first as set under Display), kept as
/// YYYY-MM-DD so that every computer reads it the same way.
pub(super) fn typed_limit(typed: &str) -> Option<String> {
	epi_data::date::typing().parse_one(typed).map(|d| d.to_string())
}

/// A saved limit for its box. Forms from Epi Info 7 hold month/day/year.
pub(super) fn limit_text(kind: FieldType, saved: &Option<String>) -> String {
	let saved = saved.clone().unwrap_or_default();
	match (kind, epi_data::Date::parse_limit(&saved)) {
		(FieldType::Date, Some(day)) => day.to_string(),
		_ => saved,
	}
}

impl Draft {
	pub fn new_field() -> Draft {
		Draft {
			field_id: None,
			name: String::new(),
			prompt: String::new(),
			kind: FieldType::Text,
			required: false,
			unique: false,
			read_only: false,
			repeat_last: false,
			lower: String::new(),
			upper: String::new(),
			max_length: String::new(),
			choices: String::new(),
			old_grid: Vec::new(),
			show_if: String::new(),
			calculate: String::new(),
			check: String::new(),
			check_message: String::new(),
			default: String::new(),
			conditions: Vec::new(),
			related: String::new(),
			name_auto: true,
			focus: true,
			beside: false,
			group_columns: None,
			prompt_font: crate::canvas::default_font(false),
			control_font: crate::canvas::default_font(true),
			top: 0.0,
			left: 0.0,
		}
	}

	/// Load the field's rules from the project's list.
	pub fn with_rules(mut self, rules: &[epi_data::project::Rule]) -> Draft {
		for r in rules.iter().filter(|r| r.field.eq_ignore_ascii_case(&self.name)) {
			match r.kind {
				RuleKind::ShowIf => self.show_if = r.expression.clone(),
				RuleKind::Calculate => self.calculate = r.expression.clone(),
				RuleKind::Check => {
					self.check = r.expression.clone();
					self.check_message = r.message.clone();
				}
				RuleKind::Default => self.default = r.expression.clone(),
			}
		}
		self
	}

	/// The rules as (kind, expression, message); empty expressions remove.
	pub fn rules(&self) -> Vec<(RuleKind, String, String)> {
		vec![
			(RuleKind::ShowIf, self.show_if.trim().to_string(), String::new()),
			(RuleKind::Calculate, self.calculate.trim().to_string(), String::new()),
			(
				RuleKind::Check,
				self.check.trim().to_string(),
				self.check_message.trim().to_string(),
			),
			(RuleKind::Default, starts_as(self.kind, &self.default), String::new()),
		]
	}

	/// A problem with the rules as typed (each must be a valid expression).
	pub fn rules_problem(&self) -> Option<String> {
		for (k, e, m) in self.rules() {
			if e.is_empty() {
				continue;
			}
			if let Err(err) = epi_analysis::program::parse_expr(&e) {
				let what = match k {
					RuleKind::ShowIf => "Show only if",
					RuleKind::Calculate => "Calculated as",
					RuleKind::Check => "Check",
					RuleKind::Default => "Starts as",
				};
				return Some(format!("{what}: {}", err.message));
			}
			if k == RuleKind::Check && m.is_empty() {
				return Some(
					"Check: write the message to show when it fails".into()
				);
			}
		}
		None
	}

	pub fn of(field_id: i64, d: &FieldDef) -> Draft {
		Draft {
			field_id: Some(field_id),
			name: d.name.clone(),
			prompt: d.prompt.clone(),
			kind: d.kind,
			required: d.required,
			unique: d.unique,
			read_only: d.read_only,
			repeat_last: d.repeat_last,
			group_columns: d.group_columns,
			lower: limit_text(d.kind, &d.lower),
			upper: limit_text(d.kind, &d.upper),
			max_length: d.max_length.map(|m| m.to_string()).unwrap_or_default(),
			old_grid: d.grid.clone(),
			choices: if d.kind == FieldType::Grid {
				d.grid.iter().map(grid_column_line).collect::<Vec<_>>().join("\n")
			} else if d.kind == FieldType::Codes {
				d.code_table
					.iter()
					.map(|r| r.join("\t"))
					.collect::<Vec<_>>()
					.join("\n")
			} else {
				d.choices.join("\n")
			},
			related: d
				.related
				.clone()
				.or_else(|| d.mirror_of.clone())
				.unwrap_or_default(),
			name_auto: false,
			focus: false,
			top: d.top,
			left: d.left,
			prompt_font: d.prompt_font.clone(),
			control_font: d.control_font.clone(),
			..Draft::new_field()
		}
	}

	/// Limits of number, date and text fields.
	pub(super) fn limits(&self, d: &mut FieldDef) -> Result<(), String> {
		let opt = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_string());
		match self.kind {
			FieldType::Number => {
				for (what, v) in
					[("minimum", &self.lower), ("maximum", &self.upper)]
				{
					if !v.trim().is_empty()
						&& epi_data::project::finite_number(v.trim())
							.is_none()
					{
						return Err(format!("the {what} must be a number"));
					}
				}
				(d.lower, d.upper) = (opt(&self.lower), opt(&self.upper));
			}
			FieldType::Date => {
				for (what, v) in
					[("earliest", &self.lower), ("latest", &self.upper)]
				{
					if !v.trim().is_empty() && typed_limit(v).is_none() {
						return Err(format!("the {what} date must be a date, e.g. 2026-01-01"));
					}
				}
				(d.lower, d.upper) =
					(typed_limit(&self.lower), typed_limit(&self.upper));
			}
			FieldType::Text | FieldType::Uppercase | FieldType::Multiline
				if !self.max_length.trim().is_empty() =>
			{
				d.max_length =
					Some(self.max_length.trim().parse().map_err(|_| {
						"the maximum length must be a whole number"
							.to_string()
					})?);
			}
			_ => {}
		}
		Ok(())
	}

	/// Choices, grid columns, mirror, codes, group and related-form settings.
	pub(super) fn lists(&self, d: &mut FieldDef) -> Result<(), String> {
		match self.kind {
			FieldType::Option | FieldType::LegalValues | FieldType::CommentLegal => {
				d.choices = self
					.choices
					.lines()
					.map(str::trim)
					.filter(|l| !l.is_empty())
					.map(str::to_string)
					.collect();
				if d.choices.is_empty() {
					return Err("type the choices, one per line".into());
				}
				if self.kind == FieldType::CommentLegal
					&& d.choices.iter().any(|c| !c.contains('-'))
				{
					return Err("comment legal choices are \"code- meaning\", e.g. 1- Male".into());
				}
			}
			FieldType::Grid => {
				d.grid = parse_grid_columns(&self.choices)?;
				keep_grid_names(&mut d.grid, &self.old_grid);
				if d.grid.is_empty() {
					return Err("type the columns, one per line, e.g. Medicine, Dose: number, Started: date".into());
				}
			}
			FieldType::Mirror => {
				let src = self.related.trim();
				if src.is_empty() {
					return Err("choose the field whose answer it shows".into());
				}
				d.mirror_of = Some(src.to_string());
			}
			FieldType::Codes => {
				d.code_table = parse_code_table(&self.choices);
				if d.code_table.len() < 2 {
					return Err("type the code table: a heading line (this field, then the fields it fills), then one line per choice".into());
				}
				let w = d.code_table[0].len();
				if let Some(k) = d.code_table.iter().position(|r| r.len() != w) {
					return Err(format!(
						"line {} has {} parts; the heading has {w}",
						k + 1,
						d.code_table[k].len()
					));
				}
			}
			FieldType::Group => {
				d.group_columns = self.group_columns;
				d.choices = self
					.choices
					.lines()
					.map(str::trim)
					.filter(|l| !l.is_empty())
					.map(str::to_string)
					.collect();
				if d.choices.is_empty() {
					return Err("tick the questions that go in the box".into());
				}
			}
			FieldType::Related => {
				let t = self.related.trim();
				if t.is_empty() {
					return Err(
						"choose the form the button opens, or type a new form's name".into()
					);
				}
				epi_data::project::check_name(t)?;
				d.related = Some(t.to_string());
			}
			_ => {}
		}
		Ok(())
	}

	/// The field definition, or what is wrong with the draft.
	pub fn def(&self) -> Result<FieldDef, String> {
		let name = self.name.trim();
		if name.is_empty() {
			return Err(if self.prompt.trim().is_empty() {
				"type the question".into()
			} else {
				"give the field a name (letters, digits, _; e.g. Age)".into()
			});
		}
		epi_data::project::check_name(name)?;
		let mut d = FieldDef::new(
			name,
			if self.prompt.trim().is_empty() { name } else { self.prompt.trim() },
			self.kind,
		);
		d.unique =
			self.unique && matches!(self.kind, FieldType::Text | FieldType::Uppercase);
		d.required = self.required && self.kind.has_data();
		d.read_only = self.read_only || self.kind == FieldType::AutoId;
		(d.top, d.left) = (self.top, self.left);
		d.prompt_font.clone_from(&self.prompt_font);
		d.control_font.clone_from(&self.control_font);
		d.repeat_last = self.repeat_last
			&& self.kind.has_data()
			&& !matches!(self.kind, FieldType::Image | FieldType::AutoId);
		self.limits(&mut d)?;
		self.lists(&mut d)?;
		Ok(d)
	}
}
