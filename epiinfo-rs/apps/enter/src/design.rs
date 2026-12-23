//! Design mode: make a project and forms, add pages and fields, change
//! them, with a live preview and optional page placement. Once a form has records, a field's
//! name and type are locked and fields with data cannot be deleted
//! (epi_data::project explains why when asked).

use crate::model::Entry;
use eframe::egui;
use epi_data::project::{comment_code, FieldDef, FieldType, Form, Project, RuleKind, StoredField};
use epi_data::{DataError, Dataset};
use epi_ui::icons::{self, Icon, Size};
use epi_ui::lang::tr;

/// The field being edited, as typed.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
	/// None: a new field.
	pub field_id: Option<i64>,
	pub name: String,
	pub prompt: String,
	pub kind: FieldType,
	pub required: bool,
	pub unique: bool,
	pub read_only: bool,
	pub repeat_last: bool,
	pub lower: String,
	pub upper: String,
	pub max_length: String,
	/// One choice per line.
	pub choices: String,
	/// Rules, as expressions (empty = none).
	pub show_if: String,
	pub calculate: String,
	pub check: String,
	pub check_message: String,
	pub default: String,
	/// The "show only if" builder's rows (field, comparison, value).
	pub conditions: Vec<(String, &'static str, String)>,
	/// Related form fields: the form the button opens (made if new).
	pub related: String,
	/// The name follows the question until it is typed by hand.
	pub name_auto: bool,
	/// Shown beside the previous question (same line on the page).
	pub beside: bool,
	pub group_columns: Option<usize>,
	/// The question's font and the box's (a label's text, a group's title);
	/// `None` = as stored, or the default fonts for a new field.
	pub prompt_font: Option<epi_data::project::FontSpec>,
	pub control_font: Option<epi_data::project::FontSpec>,
	/// Where the field is on the page (kept as Epi Info keeps it).
	pub top: f64,
	pub left: f64,
	/// Put the cursor in the question box (a new field just started).
	pub focus: bool,
}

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

/// The comparisons the builder offers: (label, operator).
const OPS: [(&str, &str); 6] = [
	("is", "="),
	("is not", "<>"),
	("more than", ">"),
	("at least", ">="),
	("less than", "<"),
	("at most", "<="),
];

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
		FieldType::Number => v.parse::<f64>().ok()?.to_string(),
		FieldType::Option => f.def.choices.iter().position(|c| c == v)?.to_string(),
		FieldType::CommentLegal => format!("\"{}\"", comment_code(v)),
		_ => format!("\"{}\"", v.replace('"', "")),
	};
	Some(format!("{} {op} {lit}", f.def.name))
}

/// A date limit as typed (day or month first as set under Display), kept as
/// YYYY-MM-DD so that every computer reads it the same way.
fn typed_limit(typed: &str) -> Option<String> {
	epi_data::date::typing().parse_one(typed).map(|d| d.to_string())
}

/// A saved limit for its box. Forms from Epi Info 7 hold month/day/year.
fn limit_text(kind: FieldType, saved: &Option<String>) -> String {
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
	fn limits(&self, d: &mut FieldDef) -> Result<(), String> {
		let opt = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_string());
		match self.kind {
			FieldType::Number => {
				for (what, v) in
					[("minimum", &self.lower), ("maximum", &self.upper)]
				{
					if !v.trim().is_empty() && v.trim().parse::<f64>().is_err()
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
					if !v.trim().is_empty()
						&& typed_limit(v).is_none()
					{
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
	fn lists(&self, d: &mut FieldDef) -> Result<(), String> {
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

/// Properties' Font buttons, as Epi Info 7's field dialogs: the question's
/// font (Prompt Font) and the box's (Field Font). A label's text and a
/// group's title use the second.
/// True when a font changed.
fn fonts_ui(ui: &mut egui::Ui, draft: &mut Draft) -> bool {
	let mut changed = false;
	let single = matches!(draft.kind, FieldType::Label | FieldType::Group | FieldType::Related);
	egui::CollapsingHeader::new(egui::RichText::new(tr("Fonts")).strong())
		.id_salt(("fonts", draft.field_id))
		.show(ui, |ui| {
			egui::Grid::new("field-fonts").num_columns(2).show(ui, |ui| {
				let rows: &mut [(
					&str,
					&mut Option<epi_data::project::FontSpec>,
				)] = if single {
					&mut [("Text font", &mut draft.control_font)]
				} else {
					&mut [
						("Prompt font", &mut draft.prompt_font),
						("Field font", &mut draft.control_font),
					]
				};
				for (label, font) in rows.iter_mut() {
					ui.label(*label);
					let mut f = font.clone().unwrap_or_else(
						epi_data::project::FontSpec::standard,
					);
					if crate::canvas::font_picker(ui, label, &mut f) {
						**font = Some(f);
						changed = true;
					}
					ui.end_row();
				}
			});
		});
	changed
}

/// Read the form again after a change. If that fails, the message says so
/// after what it already says (the change itself is stored).
fn reload(e: &mut Entry, d: &mut Designer) {
	if let Err(err) = e.reload() {
		d.add_message(&not_reloaded(&err));
	}
}

fn not_reloaded(err: &epi_data::DataError) -> String {
	format!("The form could not be read again, so what is shown may be old: {err}")
}

/// A saved field's new font shows on the canvas at once, the rest of the
/// draft still waiting for Save.
fn live_font(e: &mut Entry, d: &mut Designer, form: &Form) {
	let Some(id) = d.draft.field_id else { return };
	let Some(stored) = form.fields.iter().find(|f| f.field_id == id) else { return };
	let mut def = stored.def.clone();
	def.prompt_font.clone_from(&d.draft.prompt_font);
	def.control_font.clone_from(&d.draft.control_font);
	if let Err(err) = e.project.update_field(form, id, &def) {
		d.message = err.to_string();
		return;
	}
	if let Some(o) = &mut d.original {
		o.prompt_font.clone_from(&d.draft.prompt_font);
		o.control_font.clone_from(&d.draft.control_font);
	}
	reload(e, d);
}

/// How far below the last quick-added question the next one goes (page px).
const NEXT_ROW: f32 = 40.0;

/// Design state.
pub struct Designer {
	pub arrange: bool,
	/// Properties open in a panel beside the page (the page stays in view).
	pub panel: bool,
	/// The small quick-add card at a right-clicked spot is open.
	pub quick: bool,
	pub show_preview: bool,
	pub new_position: Option<(i64, egui::Pos2)>,
	pub snap: bool,
	pub tabs: super::canvas::Tabs,
	/// Fields copied or cut on the canvas, for Paste.
	pub clipboard: Vec<FieldDef>,
	pub history: super::canvas::History,
	/// Fields selected on the canvas (by id), as Epi Info 7's selection.
	pub selected: Vec<i64>,
	/// Bring the field selected in the outline into view on the canvas.
	pub reveal_field: Option<i64>,
	/// Format > Grid Settings.
	pub grid: super::canvas::GridSettings,
	/// The Format dialog that is open.
	pub format: Option<super::canvas::Format>,
	/// Hand-written Check Code, open in a window over the canvas.
	pub check_code: Option<crate::checkcode_edit::Editor>,
	/// The current canvas zoom setting.
	pub(super) zoom: crate::canvas::Zoom,
	pub draft: Draft,
	pub page: usize,
	pub page_name: String,
	pub new_form: String,
	pub new_project: std::path::PathBuf,
	pub project_name: String,
	pub clinic: bool,
	pub new_project_form: String,
	pub message: String,
	/// Why the last Create failed, shown under the button.
	pub create_error: Option<String>,
	/// A project file that already exists at the name typed (offer to open it).
	pub existing: Option<String>,
	/// What the preview holds (not saved anywhere).
	pub preview: Vec<String>,
	/// A permanent removal to confirm (the app asks).
	pub ask: Option<Ask>,
	/// The Templates list is open.
	pub templates_open: bool,
	/// Name for saving a template.
	pub template_name: String,
	/// A file to choose in the system's window: "template" or "sheet".
	pub import_draft: Option<Draft>,
	pub list_import: Option<crate::list_import::Import>,
	pub want_file: Option<&'static str>,
	/// A form about to be made from a spreadsheet.
	pub sheet: Option<SheetPlan>,
	/// A form just made: open it.
	pub switch_to: Option<String>,
	/// The field as last opened or saved, to tell whether it was changed.
	pub original: Option<Draft>,
}

/// The forms to make from a spreadsheet, waiting for "Make".
#[derive(Default)]
pub struct SheetPlan {
	pub file: std::path::PathBuf,
	pub forms: Vec<SheetForm>,
	pub sheet_count: usize,
	pub empty_sheets: Vec<String>,
	/// The open form can be removed after its replacement is made.
	pub empty_form: Option<String>,
	pub replace_empty: bool,
}

pub struct SheetForm {
	pub sheet_name: String,
	pub selected: bool,
	pub form_name: String,
	template: crate::templates::Template,
	/// A design sheet (questions) rather than a line list (data).
	design: bool,
	data: Dataset,
	ignored: Vec<String>,
	bring_rows: bool,
}

impl SheetForm {
	pub fn new(form_name: String, data: Dataset) -> Result<Self, String> {
		let (template, design, ignored) = crate::templates::from_sheet(&data, &form_name)?;
		Ok(Self {
			sheet_name: String::new(),
			selected: true,
			form_name,
			template,
			design,
			data,
			ignored,
			bring_rows: true,
		})
	}

	fn ignored_preview(&self, ui: &mut egui::Ui) {
		if !self.ignored.is_empty() {
			ui.label(tr("Not used: {items}")
				.replace("{items}", &self.ignored.join(", ")));
		}
		for note in self.data.date_notes() {
			ui.label(note);
		}
	}

	fn row_option(&mut self, ui: &mut egui::Ui) {
		if !self.design && self.data.rows() > 0 {
			ui.checkbox(
				&mut self.bring_rows,
				tr("Also bring in its {n} record(s)")
					.replace("{n}", &self.data.rows().to_string()),
			);
		}
	}
}

impl SheetPlan {
	pub fn read_workbook(
		&mut self,
		names: Vec<String>,
		taken: &mut Vec<String>,
	) -> Result<(), String> {
		self.sheet_count = names.len();
		for sheet in names {
			let data = epi_data::excel::read_sheet(&self.file, Some(&sheet))
				.map_err(|error| format!("{sheet}: {error}"))?;
			if data.columns.is_empty() {
				self.empty_sheets.push(sheet);
				continue;
			}
			let name = name_from_question(&sheet, taken);
			taken.push(name.clone());
			let mut form = SheetForm::new(name, data)
				.map_err(|error| format!("{sheet}: {error}"))?;
			form.sheet_name = sheet;
			self.forms.push(form);
		}
		Ok(())
	}
}

/// Removals that cannot be undone; the app confirms them first.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
	/// field id, its name, records with a value
	DeleteFieldData(i64, String, usize),
	DeleteForm(String),
}

fn project_file_name(name: &str) -> Result<String, &'static str> {
	let name = name.trim();
	if name.is_empty() {
		return Err("Enter a project name.");
	}
	if name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
		return Err(r#"Leave out / \ : * ? " < > |."#);
	}
	if name.to_ascii_lowercase().ends_with(".db") {
		Ok(name.into())
	} else {
		Ok(format!("{name}.db"))
	}
}

impl Default for Designer {
	fn default() -> Self {
		let grid = super::canvas::GridSettings::load();
		Designer {
			arrange: true,
			panel: false,
			quick: false,
			show_preview: false,
			new_position: None,
			snap: grid.1,
			tabs: Default::default(),
			clipboard: Vec::new(),
			history: Default::default(),
			selected: Vec::new(),
			reveal_field: None,
			grid: grid.0,
			format: None,
			check_code: None,
			// tests work in Epi Info 7's pixels
			zoom: if cfg!(test) {
				crate::canvas::Zoom::Fixed(1.0)
			} else {
				crate::canvas::Zoom::FitWidth
			},
			draft: Draft::new_field(),
			page: 0,
			page_name: String::new(),
			new_form: String::new(),
			new_project: epi_ui::settings::Defaults::load().working_folder(),
			project_name: String::new(),
			clinic: false,
			new_project_form: "Cases".into(),
			message: String::new(),
			create_error: None,
			existing: None,
			preview: Vec::new(),
			ask: None,
			templates_open: false,
			template_name: String::new(),
			import_draft: None,
			list_import: None,
			want_file: None,
			sheet: None,
			switch_to: None,
			original: None,
		}
	}
}

impl Designer {
	/// Add to the message shown, keeping what it already says.
	pub fn add_message(&mut self, more: &str) {
		if !self.message.is_empty() {
			self.message.push_str(". ");
		}
		self.message.push_str(more);
	}

	/// Start editing a field (or a new one); remember it as it was.
	pub fn open(&mut self, draft: Draft) {
		self.new_position = None;
		self.original = draft.field_id.map(|_| Draft { focus: false, ..draft.clone() });
		self.draft = draft;
	}

	/// Something typed here is not in the project yet: a new question
	/// with words in it, or an existing field changed.
	pub fn changed(&self) -> bool {
		match (&self.original, self.draft.field_id) {
			(Some(o), Some(_)) => &Draft { focus: false, ..self.draft.clone() } != o,
			_ => {
				!self.draft.prompt.trim().is_empty()
					|| !self.draft.name.trim().is_empty()
			}
		}
	}
}

/// Save what is being edited, as Epi Info's OK button does: add a new
/// field to the page, or save the changes to an existing one. Err says
/// why it cannot be saved yet; nothing is half-saved.
pub fn save_draft(e: &mut Entry, d: &mut Designer) -> Result<String, String> {
	let def = d.draft.def().and_then(|f| match d.draft.rules_problem() {
		Some(p) => Err(p),
		None => Ok(f),
	});
	let mut def = def?;
	let form = e.form.clone();
	let mut added = None;
	let msg = match d.draft.field_id {
		None => {
			let page_id = form
				.pages
				.get(d.page)
				.map(|p| p.page_id)
				.ok_or("add a page first")?;
			if let Some((_, pos)) = d.new_position.filter(|(id, _)| *id == page_id) {
				crate::canvas::place_new(
					&form,
					&mut def,
					pos,
					crate::canvas::Snap::of(d),
				);
			} else {
				place(&form, page_id, None, d.draft.beside, &mut def);
			}
			let f = make_target(e, &def)
				.and_then(|_| e.project.add_field(&form.name, page_id, &def))
				.and_then(|f| save_rules(e, &f.def.name, &d.draft).map(|_| f))
				.map_err(|err| err.to_string())?;
			added = Some(f.field_id);
			let next =
				d.new_position.map(|(pg, p)| (pg, p + egui::vec2(0.0, NEXT_ROW)));
			d.arrange |= next.is_some();
			// the next question, same type, cursor ready, one row lower
			d.open(Draft { kind: def.kind, ..Draft::new_field() });
			d.new_position = next;
			format!("{} added. Next question:", f.def.name)
		}
		Some(id) => {
			if let Some(pg) =
				form.fields.iter().find(|f| f.field_id == id).map(|f| f.page_id)
			{
				place(&form, pg, Some(id), d.draft.beside, &mut def);
			}
			let mut warning = String::new();
			if let Some(old) = form
				.fields
				.iter()
				.find(|f| f.field_id == id && f.def.name != def.name)
			{
				let code = e
					.project
					.foreign_check_code(&form)
					.map_err(|err| err.to_string())?;
				let lines: Vec<_> = code
					.lines()
					.enumerate()
					.filter(|(_, line)| {
						epi_data::project::mentions(line, &old.def.name)
					})
					.map(|(n, _)| (n + 1).to_string())
					.collect();
				if !lines.is_empty() {
					warning = format!(
						". Review {} in check code on lines {}",
						old.def.name,
						lines.join(", ")
					);
				}
			}
			make_target(e, &def)
				.and_then(|_| e.project.update_field(&form, id, &def))
				.and_then(|_| save_rules(e, &def.name, &d.draft))
				.map_err(|err| err.to_string())?;
			d.original = Some(Draft { focus: false, ..d.draft.clone() });
			format!("{} saved{warning}", def.name)
		}
	};
	let msg = match e.reload() {
		Ok(()) => msg,
		Err(err) => format!("{msg}. {}", not_reloaded(&err)),
	};
	if let Some(field) = e.form.fields.iter().find(|f| Some(f.field_id) == added) {
		d.history.added_question(field);
	}
	Ok(msg)
}

/// Leaving the field (another field, another page, Enter data, closing):
/// save it if it changed. false: it cannot be saved yet, so stay; the
/// message says why and offers Discard.
pub fn leave(e: &mut Entry, d: &mut Designer) -> bool {
	if !d.changed() {
		return true;
	}
	match save_draft(e, d) {
		Ok(m) => {
			d.message = m;
			true
		}
		Err(m) => {
			d.message =
				format!("Not saved yet: {m}. Finish it, or press Discard changes.");
			false
		}
	}
}

/// A stored field with its rules, ready to edit. Without its rules it must
/// not open: saving it would remove them.
fn stored_draft(e: &Entry, idx: usize) -> Result<Draft, String> {
	let rules = e
		.project
		.rules(&e.form)
		.map_err(|err| format!("The field's rules could not be read: {err}"))?;
	let f = &e.form.fields[idx];
	let mut draft = Draft::of(f.field_id, &f.def).with_rules(&rules);
	draft.beside = epi_data::project::beside_previous(&e.form, idx);
	Ok(draft)
}

/// Put the field back as it is in the project (or clear a new one).
pub fn discard(e: &Entry, d: &mut Designer) {
	let stored =
		d.draft.field_id
			.and_then(|id| e.form.fields.iter().position(|f| f.field_id == id));
	match stored.map(|idx| stored_draft(e, idx)) {
		Some(Ok(draft)) => d.open(draft),
		Some(Err(why)) => {
			d.message = why;
			return;
		}
		None => d.open(Draft::new_field()),
	}
	d.message = "Changes discarded".into();
}

/// What the design panel asks the app to do.
pub enum Action {
	None,
	/// Make a project (path, first form) and open it.
	NewProject(String, String),
	/// Open a project that already exists.
	Open(String),
	/// Choose the folder for the new project.
	ChooseFolder,
}

/// One field in the outline: select it to edit, or move it up or down.
fn field_row(
	ui: &mut egui::Ui,
	e: &mut Entry,
	d: &mut Designer,
	(form, fields): (&Form, &[StoredField]),
	k: usize,
	f: &StoredField,
) {
	let selected = d.draft.field_id == Some(f.field_id);
	let show_moves = selected || ui.rect_contains_pointer(ui.max_rect());
	for (up, icon, tooltip) in [
		(false, Icon::ArrowDown, "Move field down"),
		(true, Icon::ArrowUp, "Move field up"),
	] {
		let can = if up { k > 0 } else { k + 1 < fields.len() };
		let button = icons::icon_button(ui, icon);
		let response = if show_moves {
			ui.add_enabled(can, button)
				.on_disabled_hover_text(tooltip)
				.on_hover_text(tooltip)
		} else {
			ui.add_visible(false, button)
		};
		if response.clicked() {
			if let Err(err) = e.project.move_field(form, f.field_id, up) {
				d.message = err.to_string();
			}
			reload(e, d);
		}
	}
	let kind = tr(short(f.def.kind));
	let r = ui
		.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
			// name, then its type in small grey; both left, long names wrap
			let body = egui::TextStyle::Body.resolve(ui.style());
			let small = egui::TextStyle::Small.resolve(ui.style());
			let mut job = egui::text::LayoutJob::default();
			job.append(
				&f.def.name,
				0.0,
				egui::TextFormat::simple(body, ui.visuals().text_color()),
			);
			job.append(
				&format!("\n{kind}"),
				0.0,
				egui::TextFormat::simple(small, ui.visuals().weak_text_color()),
			);
			job.wrap.max_width = ui.available_width() - 2.0 * ui.spacing().button_padding.x;
			job.wrap.break_anywhere = true;
			ui.add(egui::Button::selectable(selected, job))
				.on_hover_text(format!("{}\n{kind}", f.def.name))
		})
		.inner;
	if r.clicked() {
		if !selected {
			if !leave(e, d) {
				return;
			}
			// Read again: leaving may just have saved a change.
			let Some(idx) = e.form.fields.iter().position(|x| x.field_id == f.field_id)
			else {
				return;
			};
			match stored_draft(e, idx) {
				Ok(draft) => d.open(draft),
				Err(why) => {
					d.message = why;
					return;
				}
			}
		}
		d.selected = vec![f.field_id];
		d.reveal_field = Some(f.field_id);
	}
}

fn field_list(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer, form: &Form) {
	ui.add_space(10.0);
	ui.label(egui::RichText::new(tr("Fields on this page")).strong());
	let page_id = form.pages.get(d.page).map(|p| p.page_id);
	let fields: Vec<_> =
		form.fields.iter().filter(|f| Some(f.page_id) == page_id).cloned().collect();
	if fields.is_empty() {
		ui.label(egui::RichText::new(tr("none yet")).weak());
	}
	for (k, f) in fields.iter().enumerate() {
		let size = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
		ui.allocate_ui_with_layout(
			size,
			egui::Layout::right_to_left(egui::Align::Center),
			|ui| {
				field_row(ui, e, d, (form, &fields), k, f);
			},
		);
	}
}

/// The left column: pages and their fields.
pub fn outline(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer) {
	let form = e.form.clone();
	ui.label(egui::RichText::new(tr("Pages")).strong());
	for (i, p) in form.pages.iter().enumerate() {
		if ui.selectable_label(d.page == i, format!("{}. {}", i + 1, p.name)).clicked()
			&& d.page != i && leave(e, d)
		{
			d.page = i;
			d.page_name = p.name.clone();
			d.open(Draft::new_field());
		}
	}
	ui.collapsing(tr("Page options"), |ui| {
		ui.horizontal(|ui| {
			if ui.small_button(tr("+ Page")).clicked() {
				let n = form.pages.len() + 1;
				match e.project.add_page(&form.name, &format!("Page {n}")) {
					Ok(_) => {
						d.page = form.pages.len();
						d.message = format!("Page {n} added");
					}
					Err(err) => d.message = err.to_string(),
				}
				reload(e, d);
			}
			if let Some(p) = form
				.pages
				.get(d.page)
				.filter(|_| ui.small_button(tr("Delete page")).clicked())
			{
				d.message = match e.project.delete_page(&form, p.page_id) {
					Ok(()) => {
						d.page = d.page.saturating_sub(1);
						"Page deleted".into()
					}
					Err(err) => err.to_string(),
				};
				reload(e, d);
			}
		});
		if let Some(p) = form.pages.get(d.page) {
			ui.horizontal(|ui| {
				if d.page_name.is_empty() {
					d.page_name = p.name.clone();
				}
				ui.add(egui::TextEdit::singleline(&mut d.page_name)
					.desired_width(140.0));
				if ui.small_button(tr("Rename")).clicked() {
					d.message = match e
						.project
						.rename_page(p.page_id, &d.page_name)
					{
						Ok(()) => "Page renamed".into(),
						Err(err) => err.to_string(),
					};
					reload(e, d);
				}
			});
		}
	});
	field_list(ui, e, d, &form);
	ui.add_space(6.0);
	ui.horizontal_wrapped(|ui| {
		if ui.button(tr("+ Add field")).clicked() && leave(e, d) {
			d.open(Draft::new_field());
			d.arrange = true;
			d.panel = true;
			d.show_preview = false;
			d.message = "New field: fill it in, then press Add to page".into();
		}
		ui.menu_button(tr("More fields"), |ui| {
		if ui.button(tr("+ GPS location")).on_hover_text(tr("Two number fields, Latitude (−90 to 90) and Longitude (−180 to 180); in Enter a pasted location or map link fills both")).clicked() && leave(e, d) {
			d.message = match form.pages.get(d.page) {
				Some(p) => add_gps(e, &form, p.page_id).unwrap_or_else(|err| err.to_string()),
				None => "Add a page first".into(),
			};
			reload(e, d);
		}
		if ui.button(tr("+ Case classification")).on_hover_text(tr("A list field CaseClass: Confirmed, Probable, Suspected, Not a case")).clicked() && leave(e, d) {
			d.message = match form.pages.get(d.page) {
				Some(p) => add_case_class(e, &form, p.page_id).unwrap_or_else(|err| err.to_string()),
				None => "Add a page first".into(),
			};
			reload(e, d);
		}
		});
	});
	ui.add_space(6.0);
	let head = if d.templates_open { "▾ Templates" } else { "▸ Templates" };
	if ui.selectable_label(d.templates_open, head)
		.on_hover_text(tr("Blocks of questions saved once and added to any form"))
		.clicked()
	{
		d.templates_open = !d.templates_open;
	}
	if d.templates_open {
		templates_ui(ui, e, d, &form);
	}
}

/// Add a template to this page; save this page or the form as one.
fn templates_ui(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer, form: &Form) {
	let Some(page_id) = form.pages.get(d.page).map(|p| p.page_id) else { return };
	ui.label(egui::RichText::new(tr("Add to this page")).small().weak());
	let mut chosen: Option<crate::templates::Template> = None;
	ui.horizontal_wrapped(|ui| {
		for t in crate::templates::builtin() {
			let fields: Vec<String> =
				t.pages.iter()
					.flat_map(|(_, f)| f.iter().map(|d| d.prompt.clone()))
					.collect();
			if ui.small_button(&t.name).on_hover_text(fields.join(", ")).clicked() {
				chosen = Some(t);
			}
		}
		for (name, file) in crate::templates::saved() {
			if ui.small_button(format!("{name} ★"))
				.on_hover_text(tr("your template"))
				.clicked()
			{
				match std::fs::read_to_string(&file)
					.map_err(|x| x.to_string())
					.and_then(|t| crate::templates::Template::from_json(&t))
				{
					Ok(t) => chosen = Some(t),
					Err(err) => d.message = err,
				}
			}
		}
		if ui.small_button(tr("Choose a file…")).clicked() {
			d.want_file = Some("template");
		}
	});
	if let Some(t) = chosen {
		d.message = add_template(e, &form.name, page_id, &t);
	}
	ui.label(egui::RichText::new(tr("Save as a template")).small().weak());
	ui.horizontal(|ui| {
		ui.add(egui::TextEdit::singleline(&mut d.template_name)
			.hint_text("name, e.g. Household")
			.desired_width(120.0));
		let name = d.template_name.trim().to_string();
		let ok = !name.is_empty() && !name.contains(['/', '\\']);
		for (label, page) in [("this page", Some(page_id)), ("whole form", None)] {
			if ui.add_enabled(ok, egui::Button::new(label).small()).clicked() {
				d.message = save_template(e, form, page, &name)
					.unwrap_or_else(|err| format!("Could not save the template: {err}"));
			}
		}
	});
}

/// Keep a page (or the whole form) as the user's own template.
fn save_template(
	e: &Entry,
	form: &Form,
	page: Option<i64>,
	name: &str,
) -> Result<String, epi_data::DataError> {
	let t = crate::templates::Template {
		name: name.to_string(),
		..crate::templates::Template::of_form(&e.project, form, page)?
	};
	let file = crate::templates::folder().join(format!("{name}.json"));
	epi_data::files::write_file(&file, t.to_json())?;
	Ok(format!("Template {name} saved ({}); it is listed with ★", file.display()))
}

/// Add a template's questions to a page; reports what happened.
pub fn add_template(
	e: &mut Entry,
	form: &str,
	page_id: i64,
	t: &crate::templates::Template,
) -> String {
	let r = crate::templates::apply(&mut e.project, form, page_id, t);
	let said = match r {
		Ok(n) => format!("{} added: {n} question(s)", t.name),
		Err(err) => format!("Could not add {}: {err}", t.name),
	};
	match e.reload() {
		Ok(()) => said,
		Err(err) => format!("{said}. {}", not_reloaded(&err)),
	}
}

/// The form-from-a-spreadsheet box: what will be made, then Make.
pub fn sheet_box(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer) -> Option<String> {
	let plan = d.sheet.as_mut()?;
	let workbook = plan.sheet_count > 1;
	let (mut make, mut cancel) = (false, false);
	egui::Frame::group(ui.style()).show(ui, |ui| {
		if workbook {
			workbook_preview(ui, plan);
		} else {
			single_sheet_preview(ui, &plan.file, &mut plan.forms[0]);
		}
		if let Some(empty) = &plan.empty_form {
			ui.checkbox(
				&mut plan.replace_empty,
				format!("Remove the empty form {empty}"),
			);
		}
		let count = plan.forms.iter().filter(|form| form.selected).count();
		let label = if workbook {
			tr("Make {n} forms").replace("{n}", &count.to_string())
		} else {
			tr("Make the form").to_owned()
		};
		ui.horizontal(|ui| {
			make = ui.add_enabled(count > 0, egui::Button::new(label)).clicked();
			cancel = ui.button(tr("Cancel")).clicked();
		});
	});
	if cancel {
		d.sheet = None;
		return None;
	}
	if !make {
		return None;
	}

	match make_sheet_forms(&mut e.project, plan) {
		Ok((name, message)) => {
			d.sheet = None;
			d.message = message;
			Some(name)
		}
		Err(error) => {
			if workbook {
				d.message = tr("Could not make the forms: {error}")
					.replace("{error}", &error);
			} else {
				d.sheet = None;
				d.message = format!("Could not make the form: {error}");
			}
			None
		}
	}
}

fn single_sheet_preview(ui: &mut egui::Ui, file: &std::path::Path, form: &mut SheetForm) {
	let n: usize = form.template.pages.iter().map(|(_, fields)| fields.len()).sum();
	let file = file.file_name().unwrap_or_default().to_string_lossy();
	ui.label(egui::RichText::new(format!("A form from {file}")).strong());
	ui.label(if form.design {
		format!(
			"A questionnaire sheet: {n} question(s) on {} page(s)",
			form.template.pages.len()
		)
	} else {
		format!(
			"A line list: {n} column(s) become fields; {} row(s) of data",
			form.data.rows()
		)
	});
	ui.horizontal(|ui| {
		ui.label(tr("Form name"));
		ui.add(egui::TextEdit::singleline(&mut form.form_name).desired_width(160.0));
	});
	form.row_option(ui);
	form.ignored_preview(ui);
	sheet_preview(ui, &form.template);
}

fn workbook_preview(ui: &mut egui::Ui, plan: &mut SheetPlan) {
	let heading = tr("This workbook has {n} sheets — one form each:")
		.replace("{n}", &plan.sheet_count.to_string());
	ui.label(egui::RichText::new(heading).strong());
	for form in &mut plan.forms {
		ui.horizontal_wrapped(|ui| {
			ui.checkbox(&mut form.selected, &form.sheet_name);
			ui.add_enabled(
				form.selected,
				egui::TextEdit::singleline(&mut form.form_name)
					.desired_width(160.0)
					.hint_text(tr("Form name")),
			);
		});
		if form.selected {
			form.row_option(ui);
			form.ignored_preview(ui);
		}
	}
	for name in &plan.empty_sheets {
		ui.label(tr("Empty sheet skipped: {sheet}").replace("{sheet}", name));
	}
}

/// "Starts as" as typed: for a text or list field a plain value (Iris-setosa)
/// is taken as text, quotes added; quoted text, functions and keywords
/// stay as they are.
fn starts_as(kind: FieldType, typed: &str) -> String {
	let v = typed.trim();
	let texty =
		matches!(
			kind,
			FieldType::Text
				| FieldType::Uppercase | FieldType::Multiline
				| FieldType::LegalValues | FieldType::CommentLegal
				| FieldType::Codes
		);
	let keyword = v.chars().all(|c| c.is_ascii_uppercase() || c == '_');
	if !texty || v.is_empty() || v.starts_with('"') || v.contains('(') || keyword {
		return v.to_string();
	}
	format!("\"{}\"", v.replace('"', ""))
}

/// The fields a sheet will make, with their types, before anything is made.
fn sheet_preview(ui: &mut egui::Ui, t: &crate::templates::Template) {
	let fields: Vec<_> = t.pages.iter().flat_map(|(_, f)| f).collect();
	egui::ScrollArea::vertical().max_height(220.0).id_salt("sheet-preview").show(ui, |ui| {
		egui::Grid::new("sheet-preview-grid")
			.num_columns(3)
			.spacing([16.0, 4.0])
			.striped(true)
			.show(ui, |ui| {
				for f in fields {
					ui.label(&f.name);
					ui.label(egui::RichText::new(f.kind.label()).weak());
					ui.label(egui::RichText::new(f.choices.join(", "))
						.small()
						.weak());
					ui.end_row();
				}
			});
	});
}

/// Remove an empty form (no fields, no records) after its replacement is
/// made; the note to add to the message.
fn remove_empty_form(project: &mut epi_data::project::Project, name: &str) -> String {
	let removed = project.form(name).and_then(|f| {
		let empty = f.fields.is_empty() && !project.has_records(&f)?;
		if empty {
			project.delete_form(&f)?;
		}
		Ok(empty)
	});
	match removed {
		Ok(true) => format!("; the empty form {name} was removed"),
		_ => String::new(),
	}
}

/// Add a Latitude/Longitude pair (Latitude2/Longitude2… if taken).
fn add_gps(e: &mut Entry, form: &Form, page_id: i64) -> Result<String, epi_data::DataError> {
	let taken = |n: &str| form.fields.iter().any(|f| f.def.name.eq_ignore_ascii_case(n));
	let k = (1..).find(|k| {
		let s = if *k == 1 { String::new() } else { k.to_string() };
		!taken(&format!("Latitude{s}")) && !taken(&format!("Longitude{s}"))
	});
	let s = match k {
		Some(1) | None => String::new(),
		Some(k) => k.to_string(),
	};
	for (name, prompt, lo, hi) in [
		("Latitude", "Latitude (−90 to 90)", "-90", "90"),
		("Longitude", "Longitude (−180 to 180)", "-180", "180"),
	] {
		let mut d = epi_data::project::FieldDef::new(
			&format!("{name}{s}"),
			prompt,
			FieldType::Number,
		);
		(d.lower, d.upper) = (Some(lo.into()), Some(hi.into()));
		e.project.add_field(&form.name, page_id, &d)?;
	}
	Ok(format!("Latitude{s} and Longitude{s} added"))
}

/// The case classification of an outbreak: one list field (the choices
/// can be edited like any list).
pub const CASE_CLASSES: [&str; 4] = ["Confirmed", "Probable", "Suspected", "Not a case"];

fn add_case_class(e: &mut Entry, form: &Form, page_id: i64) -> Result<String, epi_data::DataError> {
	if form.field("CaseClass").is_some() {
		return Ok("CaseClass is already on this form".into());
	}
	let mut d = epi_data::project::FieldDef::new(
		"CaseClass",
		"Case classification",
		FieldType::LegalValues,
	);
	d.choices = CASE_CLASSES.iter().map(|c| c.to_string()).collect();
	e.project.add_field(&form.name, page_id, &d)?;
	Ok("CaseClass added: Confirmed, Probable, Suspected, Not a case. In Analysis: FREQ CaseClass, or SELECT CaseClass = \"Confirmed\"".into())
}

/// A grid's columns from lines like "Dose (mg): number" or "Frequency:
/// list: daily, weekly" (no type: text).
pub fn parse_grid_columns(text: &str) -> Result<Vec<epi_data::project::GridColumn>, String> {
	let mut cols: Vec<epi_data::project::GridColumn> = Vec::new();
	for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
		let mut parts = line.splitn(3, ':').map(str::trim);
		let heading = parts.next().unwrap_or("").to_string();
		let ty = parts.next().unwrap_or("text").to_lowercase();
		let kind = match ty.replace(['/', ' '], "").as_str() {
			"" | "text" => FieldType::Text,
			"number" | "numeric" => FieldType::Number,
			"date" => FieldType::Date,
			"yesno" | "yn" => FieldType::YesNo,
			"list" | "dropdown" => FieldType::LegalValues,
			other => {
				return Err(format!(
					"column {heading}: \"{other}\" is not a type \
					 (text, number, date, yes/no, list)"
				));
			}
		};
		let choices: Vec<String> = parts
			.next()
			.map(|c| {
				c.split(',')
					.map(|x| x.trim().to_string())
					.filter(|x| !x.is_empty())
					.collect()
			})
			.unwrap_or_default();
		if kind == FieldType::LegalValues && choices.is_empty() {
			return Err(format!(
				"column {heading}: list its choices, e.g. {heading}: list: daily, weekly"
			));
		}
		let taken: Vec<String> = cols.iter().map(|c| c.name.clone()).collect();
		let name = name_from_question(&heading, &taken);
		cols.push(epi_data::project::GridColumn { name, text: heading, kind, choices });
	}
	Ok(cols)
}

/// One grid column as its line in the designer.
fn grid_column_line(c: &epi_data::project::GridColumn) -> String {
	match c.kind {
		FieldType::Number => format!("{}: number", c.text),
		FieldType::Date => format!("{}: date", c.text),
		FieldType::YesNo => format!("{}: yes/no", c.text),
		FieldType::LegalValues => format!("{}: list: {}", c.text, c.choices.join(", ")),
		_ => c.text.clone(),
	}
}

/// A code table typed or pasted: lines of cells split by tabs (from a
/// spreadsheet), else | or , ; blank lines skipped.
pub fn parse_code_table(text: &str) -> Vec<Vec<String>> {
	let sep: &[char] = if text.contains('\t') {
		&['\t']
	} else if text.contains('|') {
		&['|']
	} else {
		&[',']
	};
	text.lines()
		.filter(|l| !l.trim().is_empty())
		.map(|l| l.split(sep).map(|c| c.trim().to_string()).collect())
		.collect()
}

/// Where a field goes on its page: beside the question before it (same
/// height, further right, as Epi Info lays out) or on a line of its own.
pub fn place(
	form: &Form,
	page_id: i64,
	field_id: Option<i64>,
	beside: bool,
	def: &mut epi_data::project::FieldDef,
) {
	let on_page: Vec<&epi_data::project::StoredField> =
		form.fields.iter().filter(|f| f.page_id == page_id).collect();
	let prev = match field_id {
		Some(id) => on_page.iter().take_while(|f| f.field_id != id).last().copied(),
		None => on_page.last().copied(),
	};
	match prev {
		Some(p) if beside => {
			def.top = p.def.top;
			def.left = (p.def.left + 0.45).min(0.9);
		}
		Some(p) if def.left > 0.15 || field_id.is_none() => {
			// back on its own line (a new field goes below the rest)
			def.left = 0.0;
			def.top = if field_id.is_none() { 0.0 } else { p.def.top + 0.025 };
		}
		_ => {}
	}
}

/// A related-form field naming a form that does not exist yet: make it.
fn make_target(
	e: &mut Entry,
	def: &epi_data::project::FieldDef,
) -> Result<(), epi_data::DataError> {
	if let (FieldType::Related, Some(t)) = (def.kind, &def.related) {
		if !t.eq_ignore_ascii_case(&e.form.name)
			&& !e.project.form_names()?.iter().any(|f| f.eq_ignore_ascii_case(t))
		{
			e.project.add_form(t)?;
		}
	}
	Ok(())
}

/// A short name for a field type, for the field list.
fn short(k: FieldType) -> &'static str {
	match k {
		FieldType::Text => "text",
		FieldType::Label => "label",
		FieldType::Uppercase => "TEXT",
		FieldType::Multiline => "notes",
		FieldType::Number => "number",
		FieldType::Date => "date",
		FieldType::DateTime => "date-time",
		FieldType::Checkbox => "checkbox",
		FieldType::YesNo => "yes/no",
		FieldType::Option => "option",
		FieldType::LegalValues => "list",
		FieldType::CommentLegal => "coded list",
		FieldType::Image => "photo",
		FieldType::Related => "→ form",
		FieldType::CommandButton => "button",
		FieldType::Time => "time",
		FieldType::Phone => "phone",
		FieldType::AutoId => "auto ID",
		FieldType::Group => "group box",
		FieldType::Codes => "codes",
		FieldType::Mirror => "mirror",
		FieldType::Grid => "grid",
	}
}

/// The middle column: the field editor.
pub fn editor(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer) {
	if let Some(name) = sheet_box(ui, e, d) {
		d.switch_to = Some(name);
	}
	if d.sheet.is_some() {
		ui.add_space(10.0);
	}
	let form = e.form.clone();
	if let Some(import) = &mut d.list_import {
		let result = egui::Modal::new(egui::Id::unique("import-choices"))
			.show(ui.ctx(), |ui| import.show(ui, &mut d.draft, &form, &mut d.message));
		if result.inner {
			d.list_import = None;
		}
	}
	let new = d.draft.field_id.is_none();
	ui.label(egui::RichText::new(if new { "New field" } else { "Field" }).heading());
	let enter_adds = draft_grid(ui, e, d, &form, new);
	if d.draft.kind.has_data() {
		ui.add_space(8.0);
		// folded for a new field (fast typing of questions); open when changing one
		egui::CollapsingHeader::new(
			egui::RichText::new(
				"Rules (optional): show only if, calculate, check, starts as",
			)
			.strong(),
		)
		.id_salt(("rules", d.draft.field_id))
		.default_open(!new)
		.show(ui, |ui| rules_ui(ui, &form, &mut d.draft));
	}
	ui.add_space(4.0);
	if fonts_ui(ui, &mut d.draft) {
		live_font(e, d, &form);
	}
	ui.add_space(8.0);
	let def = d.draft.def().and_then(|f| match d.draft.rules_problem() {
		Some(p) => Err(p),
		None => Ok(f),
	});
	if let Err(m) = &def {
		ui.label(egui::RichText::new(format!("To finish: {m}")).weak());
	}
	ui.horizontal(|ui| draft_buttons(ui, e, d, &form, new, enter_adds, &def));
	if !d.message.is_empty() {
		ui.add_space(6.0);
		ui.label(egui::RichText::new(&d.message).color(ui.visuals().warn_fg_color));
	}
	ui.add_space(16.0);
	ui.separator();
	ui.horizontal_wrapped(|ui| form_tools(ui, e, d, &form));
	// a form made in Epi Info 7: its own check code, kept and run
	if !e.cc.blocks.is_empty() {
		let skipped = e.cc.skipped();
		let mut note = format!("This form has Epi Info check code ({} blocks). It runs in Enter and is kept as written when you add rules here.", e.cc.blocks.len());
		if !skipped.is_empty() {
			note.push_str(&format!(" Not run here yet: {}.", skipped.join(", ")));
		}
		if !e.cc.problems.is_empty() {
			note.push_str(&format!(
				" {} line(s) could not be read.",
				e.cc.problems.len()
			));
		}
		ui.label(egui::RichText::new(note).small().weak());
	}
	ui.add_space(8.0);
	ui.label(egui::RichText::new(tr("Another form in this project")).strong());
	ui.horizontal_wrapped(|ui| {
		ui.add(egui::TextEdit::singleline(&mut d.new_form).hint_text("e.g. Contacts").desired_width(160.0));
		if ui.button(tr("New form")).clicked() {
			d.message = match e.project.add_form(d.new_form.trim()) {
				Ok(f) => format!("Form {} made; pick it at the top", f.name),
				Err(err) => err.to_string(),
			};
		}
		if ui.button(tr("From a spreadsheet…")).on_hover_text(tr("A questionnaire sheet (Question, Type… one row per question) or a line list (one column per variable)")).clicked() {
			d.want_file = Some("sheet");
		}
	});
}

// Each type supplies its full hover text through FieldType::label.
const TYPE_GROUPS: &[(&str, &[(FieldType, &str)])] = {
	use FieldType::*;
	&[
		(
			"Text",
			&[
				(Text, "Text"),
				(Uppercase, "Uppercase"),
				(Multiline, "Multiline"),
				(Phone, "Phone"),
			],
		),
		(
			"Numbers",
			&[
				(Number, "Number"),
				(Date, "Date"),
				(Time, "Time"),
				(DateTime, "Date and time"),
				(AutoId, "Automatic ID"),
			],
		),
		(
			"Choices",
			&[
				(YesNo, "Yes/No"),
				(Checkbox, "Checkbox"),
				(Option, "Option"),
				(LegalValues, "Legal values"),
				(CommentLegal, "Comment legal"),
				(Codes, "Codes"),
			],
		),
		(
			"Layout",
			&[
				(Label, "Label/Title"),
				(Group, "Group"),
				(Grid, "Grid"),
				(Related, "Related form"),
				(CommandButton, "Button"),
				(Mirror, "Mirror"),
				(Image, "Photo"),
			],
		),
	]
};

fn field_icon(ui: &egui::Ui, kind: FieldType) -> egui::Image<'static> {
	use FieldType::*;
	let icon = match kind {
		Text => Icon::Type,
		Multiline => Icon::Text,
		Number => Icon::Hash,
		Date => Icon::Calendar,
		Time => Icon::Clock,
		DateTime => Icon::CalendarClock,
		YesNo => Icon::ToggleLeft,
		Checkbox => Icon::SquareCheck,
		Option => Icon::CircleDot,
		LegalValues => Icon::List,
		CommentLegal | Codes => Icon::ListTree,
		Label => Icon::Heading,
		Group => Icon::Group,
		Grid => Icon::Table,
		Related => Icon::Link,
		Image => Icon::Image,
		Mirror => Icon::Copy,
		AutoId => Icon::Fingerprint,
		CommandButton => Icon::MousePointerClick,
		Phone => Icon::Phone,
		Uppercase => Icon::CaseUpper,
	};
	icons::image(ui, icon, Size::Large)
}

/// One button showing the field's type; it opens the grouped choices, so
/// the question stays near the top and the page stays in view.
pub(crate) fn type_button(ui: &mut egui::Ui, kind: &mut FieldType) {
	let label = TYPE_GROUPS
		.iter()
		.flat_map(|(_, tiles)| tiles.iter())
		.find(|(t, _)| t == kind)
		.map_or_else(|| kind.label().to_string(), |(_, l)| (*l).to_string());
	let icon = field_icon(ui, *kind);
	let before = *kind;
	egui::containers::menu::MenuButton::from_button(egui::Button::image_and_text(
		icon,
		format!("{label}  ▾"),
	))
	.ui(ui, |ui| {
		ui.set_width(460.0);
		type_tiles(ui, kind, ui.max_rect().right());
		if *kind != before {
			ui.close();
		}
	})
	.0
	.on_hover_text(tr("Change the type of field"));
}

fn type_tiles(ui: &mut egui::Ui, kind: &mut FieldType, right: f32) {
	ui.set_width((right - ui.cursor().left()).max(0.0));
	for &(group, tiles) in TYPE_GROUPS {
		egui::Frame::group(ui.style()).inner_margin(6).show(ui, |ui| {
			ui.set_min_width(ui.available_width());
			type_group(ui, kind, group, tiles);
		});
	}
}

fn type_group(ui: &mut egui::Ui, kind: &mut FieldType, group: &str, tiles: &[(FieldType, &str)]) {
	ui.horizontal_top(|ui| {
		ui.allocate_ui_with_layout(
			egui::vec2(68.0, ui.spacing().interact_size.y),
			egui::Layout::left_to_right(egui::Align::Center),
			|ui| {
				ui.set_min_width(68.0);
				ui.strong(group);
			},
		);
		ui.horizontal_wrapped(|ui| {
			for &(field_type, label) in tiles {
				let icon = field_icon(ui, field_type);
				ui.selectable_value(kind, field_type, (icon, label))
					.on_hover_text(field_type.label());
			}
		});
	});
}

/// The field's settings: type, question, name and the rows for its type.
/// True when Enter was pressed in the question box (adds a new field).
fn draft_grid(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer, form: &Form, new: bool) -> bool {
	let mut enter_adds = false;
	egui::Grid::new("draft").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
		ui.label(tr("Type"));
		type_button(ui, &mut d.draft.kind);
		ui.end_row();
		// the question first, as on the paper form; the name follows it
		ui.label(if d.draft.kind == FieldType::Label { "Text" } else { "Question" });
		let q = ui.add(egui::TextEdit::singleline(&mut d.draft.prompt).hint_text("e.g. What is your age? (Enter adds it)").desired_width(320.0));
		if std::mem::take(&mut d.draft.focus) {
			q.request_focus();
		}
		if q.changed() && d.draft.name_auto && new {
			let taken: Vec<String> = form.fields.iter().map(|f| f.def.name.clone()).collect();
			d.draft.name = name_from_question(&d.draft.prompt, &taken);
		}
		if q.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && new {
			enter_adds = true;
		}
		ui.end_row();
		ui.label(tr("Name"));
		ui.horizontal(|ui| {
			let n = ui.add(egui::TextEdit::singleline(&mut d.draft.name).hint_text("made from the question").desired_width(220.0));
			if n.changed() {
				d.draft.name_auto = d.draft.name.trim().is_empty();
			}
			if d.draft.name_auto && new && !d.draft.name.is_empty() {
				ui.label(egui::RichText::new(tr("from the question; type to change")).small().weak());
			}
		});
		ui.end_row();
		if d.draft.kind.has_data() {
			ui.label("");
			ui.horizontal_wrapped(|ui| {
				ui.checkbox(&mut d.draft.required, "Required");
				if matches!(d.draft.kind, FieldType::Text | FieldType::Uppercase) { ui.checkbox(&mut d.draft.unique, "Unique"); }
				ui.checkbox(&mut d.draft.read_only, "Read only");
				if !matches!(d.draft.kind, FieldType::Image | FieldType::AutoId) {
					ui.checkbox(&mut d.draft.repeat_last, "Repeat last value").on_hover_text(tr("A new record starts with the last record's answer (same village, interviewer, date…)"));
				}
			});
			ui.end_row();
		}
		if !matches!(d.draft.kind, FieldType::Group) {
			let page_id = form.pages.get(d.page).map(|p| p.page_id);
			let has_prev = form.fields.iter().filter(|f| Some(f.page_id) == page_id).take_while(|f| Some(f.field_id) != d.draft.field_id).count() > 0;
			if has_prev {
				ui.label("");
				ui.checkbox(&mut d.draft.beside, "Beside the previous question").on_hover_text(tr("On the same line, as on a paper form"));
				ui.end_row();
			}
		}
		if matches!(d.draft.kind, FieldType::LegalValues | FieldType::CommentLegal | FieldType::Codes | FieldType::Option) {
			ui.label("");
			if ui.button(tr("Load from file…")).clicked() {
				d.import_draft = Some(d.draft.clone());
				d.want_file = Some("choices");
			}
			ui.end_row();
		}
		kind_rows(ui, e, d, form);
	});
	enter_adds
}

/// The rows that depend on the field type (ranges, choices, grid columns…).
fn kind_rows(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer, form: &Form) {
	match d.draft.kind {
		FieldType::Number | FieldType::Date => kind_number(ui, d),
		FieldType::Text | FieldType::Uppercase | FieldType::Multiline => {
			ui.label(tr("Max length"));
			ui.add(egui::TextEdit::singleline(&mut d.draft.max_length)
				.hint_text("no limit")
				.desired_width(80.0));
			ui.end_row();
		}
		FieldType::Option | FieldType::LegalValues | FieldType::CommentLegal => {
			kind_option(ui, d)
		}
		FieldType::Grid => {
			ui.label(tr("Columns"));
			ui.vertical(|ui| {
				ui.add(egui::TextEdit::multiline(&mut d.draft.choices).hint_text("Medicine\nDose (mg): number\nStarted: date\nSide effects: yes/no\nFrequency: list: daily, weekly").desired_rows(5).desired_width(320.0));
				ui.label(egui::RichText::new(tr("One column per line: heading, then : type (text, number, date, yes/no, list: choices)")).small().weak());
			});
			ui.end_row();
		}
		FieldType::Mirror => kind_mirror(ui, d, form),
		FieldType::Codes => kind_codes(ui, d, form),
		FieldType::Group => kind_group(ui, d, form),
		FieldType::Related => kind_related(ui, e, d, form),
		_ => {}
	}
}

/// Rows for Number / Date fields.
fn kind_number(ui: &mut egui::Ui, d: &mut Designer) {
	let (lo, hi, hint) = if d.draft.kind == FieldType::Number {
		("Minimum", "Maximum", "")
	} else {
		("Earliest", "Latest", epi_ui::fonts::date_order(ui.ctx()).label())
	};
	ui.label(lo);
	ui.add(egui::TextEdit::singleline(&mut d.draft.lower).hint_text(hint).desired_width(140.0));
	ui.end_row();
	ui.label(hi);
	ui.add(egui::TextEdit::singleline(&mut d.draft.upper).hint_text(hint).desired_width(140.0));
	ui.end_row();
}

/// Rows for Option / LegalValues / CommentLegal fields.
fn kind_option(ui: &mut egui::Ui, d: &mut Designer) {
	ui.label(tr("Choices"));
	let hint = if d.draft.kind == FieldType::CommentLegal {
		"1- Male\n2- Female"
	} else {
		"one per line"
	};
	ui.add(egui::TextEdit::multiline(&mut d.draft.choices)
		.hint_text(hint)
		.desired_rows(5)
		.desired_width(260.0));
	ui.end_row();
}

/// Rows for Mirror fields.
fn kind_mirror(ui: &mut egui::Ui, d: &mut Designer, form: &Form) {
	ui.label(tr("Shows"));
	let opts: Vec<String> = form
		.fields
		.iter()
		.filter(|f| f.def.kind.has_data())
		.map(|f| f.def.name.clone())
		.collect();
	let shown = if d.draft.related.is_empty() {
		"choose a field…".to_string()
	} else {
		d.draft.related.clone()
	};
	egui::ComboBox::from_id_salt("mirror-src").width(220.0).selected_text(shown).show_ui(
		ui,
		|ui| {
			for o in &opts {
				let q = form
					.field(o)
					.map(|f| f.def.prompt.clone())
					.unwrap_or_default();
				ui.selectable_value(
					&mut d.draft.related,
					o.clone(),
					format!("{o}  {q}"),
				);
			}
		},
	);
	ui.end_row();
}

/// Rows for Codes fields.
fn kind_codes(ui: &mut egui::Ui, d: &mut Designer, form: &Form) {
	ui.label(tr("Code table"));
	ui.vertical(|ui| {
		ui.add(egui::TextEdit::multiline(&mut d.draft.choices).hint_text("Township\tDistrict\tTownshipCode\nLoikaw\tLoikaw\t1101\nDemoso\tLoikaw\t1102").desired_rows(6).desired_width(360.0).font(egui::TextStyle::Monospace));
		ui.label(egui::RichText::new(tr("First line: this field, then the fields to fill (they must exist). Separate with tabs (paste from Excel), commas or |")).small().weak());
		let t = parse_code_table(&d.draft.choices);
		if let Some(head) = t.first() {
			let missing: Vec<&String> = head.iter().skip(1).filter(|h| form.field(h).is_none()).collect();
			if !missing.is_empty() {
				ui.label(egui::RichText::new(format!("No field yet called {}: add it first", missing.iter().map(|m| m.as_str()).collect::<Vec<_>>().join(", "))).small().color(ui.visuals().warn_fg_color));
			}
		}
	});
	ui.end_row();
}

/// Rows for Group fields.
fn kind_group(ui: &mut egui::Ui, d: &mut Designer, form: &Form) {
	ui.label(tr("Columns"));
	ui.horizontal(|ui| {
		ui.selectable_value(&mut d.draft.group_columns, None, "As arranged");
		for n in 1..=3 {
			ui.selectable_value(&mut d.draft.group_columns, Some(n), n.to_string());
		}
	});
	ui.end_row();
	ui.label(tr("In the box"));
	ui.vertical(|ui| {
		let page_id = form.pages.get(d.page).map(|p| p.page_id);
		let mut members: Vec<String> =
			d.draft.choices
				.lines()
				.map(str::trim)
				.filter(|l| !l.is_empty())
				.map(str::to_string)
				.collect();
		for f in form
			.fields
			.iter()
			.filter(|f| Some(f.page_id) == page_id && f.def.kind != FieldType::Group)
		{
			let mut on = members.iter().any(|m| m.eq_ignore_ascii_case(&f.def.name));
			let label = if f.def.prompt.is_empty() {
				f.def.name.clone()
			} else {
				format!("{} ({})", f.def.prompt, f.def.name)
			};
			if ui.checkbox(&mut on, label).changed() {
				if on {
					members.push(f.def.name.clone());
				} else {
					members.retain(|m| !m.eq_ignore_ascii_case(&f.def.name));
				}
				// keep the page's order
				let order = |n: &String| {
					form.fields
						.iter()
						.position(|x| x.def.name.eq_ignore_ascii_case(n))
						.unwrap_or(usize::MAX)
				};
				members.sort_by_key(order);
				d.draft.choices = members.join("\n");
			}
		}
		ui.label(egui::RichText::new(tr("The question above is the box's title"))
			.small()
			.weak());
	});
	ui.end_row();
}

/// The other forms as buttons; a click names the one to open.
fn pick_form(ui: &mut egui::Ui, related: &mut String, others: &[String]) {
	for f in others {
		if ui.selectable_label(related.eq_ignore_ascii_case(f), f).clicked() {
			*related = f.clone();
		}
	}
}

fn make_sheet_forms(project: &mut Project, plan: &SheetPlan) -> Result<(String, String), String> {
	let selected = || plan.forms.iter().filter(|form| form.selected);
	let first = selected().next().ok_or("no sheet selected")?.form_name.trim();
	let apply = |project: &mut Project| {
		selected()
			.map(|form| make_sheet_form(project, form.form_name.trim(), form))
			.collect::<Result<Vec<_>, _>>()
	};
	let messages = if plan.sheet_count > 1 {
		project.edit(|project| apply(project).map_err(DataError::Format))
			.map_err(|error| error.to_string())?
	} else {
		apply(project)?
	};
	let mut message = messages.join("; ");
	if let (Some(empty), true) = (&plan.empty_form, plan.replace_empty) {
		message.push_str(&remove_empty_form(project, empty));
	}
	Ok((first.to_owned(), message))
}

/// Make the form a spreadsheet plan describes: its fields from the
/// template, and the sheet's records when asked. Returns the message.
fn make_sheet_form(
	project: &mut epi_data::project::Project,
	name: &str,
	plan: &SheetForm,
) -> Result<String, String> {
	let f = project.add_form(name).map_err(|x| x.to_string())?;
	let n = crate::templates::apply(project, name, f.pages[0].page_id, &plan.template)?;
	let rows = if plan.bring_rows && !plan.design {
		crate::templates::import_rows(project, name, &plan.data)?
	} else {
		0
	};
	Ok(if rows > 0 {
		format!("Form {name} made: {n} fields, {rows} records")
	} else {
		format!("Form {name} made: {n} fields")
	})
}

#[test]
fn spreadsheet_limits_reach_the_form() {
	use epi_data::project::{validate, FieldValue};
	use epi_data::write::{write_xlsx, WriteMode};

	let dir = tempfile::tempdir_in(std::env::temp_dir()).unwrap();
	let file = dir.path().join("limits.xlsx");
	let mut project = Project::create(&dir.path().join("survey.db"), "Survey").unwrap();

	for (name, csv, lo, hi) in [
		("MinMax", "Question,Type,Min,Max\nAge,Number,60,110\n", "60", "110"),
		("LowerUpper", "Question,Type,Lower,Upper\nAge,Number,40,95\n", "40", "95"),
		("Range", "Question,Type,Range\nAge,Number,30-150\n", "30", "150"),
		("Signed", "Question,Type,Range\nAge,Number,-30--10\n", "-30", "-10"),
	] {
		let data = epi_data::csv_reader::read_csv(csv.as_bytes()).unwrap();
		write_xlsx(&file, None, &data, WriteMode::Replace).unwrap();
		let plan =
			SheetForm::new(name.into(), epi_data::open(&file, None).unwrap()).unwrap();
		assert!(plan.ignored.is_empty());
		make_sheet_form(&mut project, name, &plan).unwrap();
		let form = project.form(name).unwrap();
		let def = &form.field("Age").unwrap().def;
		assert_eq!((def.lower.as_deref(), def.upper.as_deref()), (Some(lo), Some(hi)));
		let (lo, hi): (f64, f64) = (lo.parse().unwrap(), hi.parse().unwrap());
		assert!(validate(def, &FieldValue::Number(lo - 1.0)).is_err());
		assert!(validate(def, &FieldValue::Number(hi + 1.0)).is_err());
		assert!(validate(def, &FieldValue::Number(lo)).is_ok());
	}
}

#[test]
fn spreadsheet_skip_rules_and_ignored_columns() {
	let csv = b"Question,Name,Type,Show only if,Notes,Colour\n\
		Drug,Drug,Text,SelfMed = (+),,\n\
		Reason,Reason,Text,SelfMed = (-),,\n\
		Food,Food,Text,Drug = aspirin,,\n\
		Details,Details,Text,SelfMed = (+) AND Drug = aspirin,,\n\
		Other,Other,Text,Unknown = 1,,\n\
		Self-medication,SelfMed,Yes/No,,,\n";
	let data = epi_data::csv_reader::read_csv(csv.as_slice()).unwrap();
	let plan = SheetForm::new("Survey".into(), data).unwrap();
	assert_eq!(
		plan.ignored,
		[
			"Notes",
			"Colour",
			"Show only if (Details): SelfMed = (+) AND Drug = aspirin",
			"Show only if (Other): Unknown = 1",
		]
	);

	let dir = tempfile::tempdir_in(std::env::temp_dir()).unwrap();
	let mut project = Project::create(&dir.path().join("survey.db"), "Test").unwrap();
	make_sheet_form(&mut project, "Survey", &plan).unwrap();
	let form = project.form("Survey").unwrap();
	let rules = project.show_if_rules(&form).unwrap();
	let code = project.check_code(&form).unwrap();
	assert_eq!(rules.len(), 3);
	for (field, expression) in [
		("Drug", "SelfMed = (+)"),
		("Reason", "SelfMed = (-)"),
		("Food", "Drug = \"aspirin\""),
	] {
		assert!(rules.contains(&(field.into(), expression.into())));
		assert!(code.contains(expression));
	}
}

#[test]
fn workbook_sheets_make_separate_forms() {
	use epi_data::write::{write_xlsx, WriteMode};
	use std::io::Write;

	let dir = tempfile::tempdir_in(std::env::temp_dir()).unwrap();
	let file = dir.path().join("forms.xlsx");
	let mut book = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
	let mut part = |name: &str, data: &[u8]| {
		book.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
		book.write_all(data).unwrap();
	};
	let mut sheets = String::new();
	let mut rels = String::new();
	for (i, (name, csv)) in [
		("Case list", "Age,Village\n24,North\n"),
		("Case-list", "Question,Name,Type\nOnset date,Onset,Date\n"),
		("Empty", ""),
	]
	.into_iter()
	.enumerate()
	{
		let sheet = i + 1;
		let source = dir.path().join(format!("{sheet}.xlsx"));
		let data = if csv.is_empty() {
			Dataset::default()
		} else {
			epi_data::csv_reader::read_csv(csv.as_bytes()).unwrap()
		};
		write_xlsx(&source, Some(name), &data, WriteMode::New).unwrap();
		let mut archive =
			zip::ZipArchive::new(std::fs::File::open(source).unwrap()).unwrap();
		let mut xml = Vec::new();
		let mut entry = archive.by_name("xl/worksheets/sheet1.xml").unwrap();
		std::io::copy(&mut entry, &mut xml).unwrap();
		part(&format!("xl/worksheets/sheet{sheet}.xml"), &xml);
		sheets.push_str(&format!(
			"<sheet name=\"{name}\" sheetId=\"{sheet}\" r:id=\"rId{sheet}\"/>"
		));
		rels.push_str(&format!("<Relationship Id=\"rId{sheet}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{sheet}.xml\"/>"));
	}
	part("xl/workbook.xml", format!("<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets>{sheets}</sheets></workbook>").as_bytes());
	part("xl/_rels/workbook.xml.rels", format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{rels}</Relationships>").as_bytes());
	book.finish().unwrap();

	let names = epi_data::excel::sheet_names(&file).unwrap();
	let mut project = Project::create(&dir.path().join("forms.db"), "Forms").unwrap();
	let mut plan = SheetPlan { file, ..Default::default() };
	plan.read_workbook(names, &mut Vec::new()).unwrap();
	assert_eq!(plan.empty_sheets, ["Empty"]);
	assert_eq!(plan.forms[1].form_name, "CaseList1");
	plan.forms[1].form_name = "CaseList".into();
	assert!(make_sheet_forms(&mut project, &plan).is_err());
	assert!(project.form_names().unwrap().is_empty());
	plan.forms[1].form_name = "Questionnaire".into();
	assert_eq!(make_sheet_forms(&mut project, &plan).unwrap().0, "CaseList");
	for (name, fields, has_records) in [
		("CaseList", &["Age", "Village"][..], true),
		("Questionnaire", &["Onset"][..], false),
	] {
		let form = project.form(name).unwrap();
		assert_eq!(
			form.fields.iter().map(|f| f.def.name.as_str()).collect::<Vec<_>>(),
			fields
		);
		assert_eq!(project.has_records(&form).unwrap(), has_records);
	}
	assert_eq!(project.form_names().unwrap().len(), 2);
}

/// Delete a field at once if it holds no data, else ask first. When that
/// cannot be told, nothing is deleted.
fn delete_field(e: &mut Entry, d: &mut Designer, form: &Form, id: i64) {
	match e.project.values_in(form, id) {
		Ok(0) => {}
		Ok(used) => {
			d.ask = Some(Ask::DeleteFieldData(id, d.draft.name.clone(), used));
			return;
		}
		Err(err) => {
			d.message = format!("Not deleted: whether it holds data could not be checked: {err}");
			return;
		}
	}
	d.message = match e.project.delete_field(form, id) {
		Ok(()) => {
			d.open(Draft::new_field());
			"Field deleted".into()
		}
		Err(err) => err.to_string(),
	};
	reload(e, d);
}

/// Rows for Related fields.
fn kind_related(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer, form: &Form) {
	ui.label(tr("Opens form"));
	ui.vertical(|ui| {
		let others: Vec<String> = match e.project.form_names() {
			Ok(names) => names
				.into_iter()
				.filter(|f| !f.eq_ignore_ascii_case(&form.name))
				.collect(),
			Err(err) => {
				d.message = format!("The project's forms could not be listed: {err}");
				return;
			}
		};
		if !others.is_empty() {
			ui.horizontal_wrapped(|ui| pick_form(ui, &mut d.draft.related, &others));
		}
		ui.add(egui::TextEdit::singleline(&mut d.draft.related).hint_text("or a new form, e.g. Members").desired_width(220.0));
		let t = d.draft.related.trim();
		if !t.is_empty() && !others.iter().any(|f| f.eq_ignore_ascii_case(t)) && !t.eq_ignore_ascii_case(&form.name) {
			ui.label(egui::RichText::new(format!("{t} will be made as a new form")).small().weak());
		}
		ui.label(egui::RichText::new(tr("In Enter the button lists that form's records for this record; new ones are linked to it.")).small().weak());
	});
	ui.end_row();
}

/// Add to page / Save changes / Discard / Delete field / New field.
fn draft_buttons(
	ui: &mut egui::Ui,
	e: &mut Entry,
	d: &mut Designer,
	form: &Form,
	new: bool,
	enter_adds: bool,
	def: &Result<FieldDef, String>,
) {
	let page_id = form.pages.get(d.page).map(|p| p.page_id);
	if new {
		let ready = def.is_ok() && page_id.is_some();
		if ui.add_enabled(ready, egui::Button::new(tr("Add to page")))
			.on_hover_text(tr("or press Enter in the question box"))
			.clicked() || (enter_adds && ready)
		{
			d.message = save_draft(e, d).unwrap_or_else(|m| m);
		} else if enter_adds {
			if let Err(m) = &def {
				d.message = format!("Not added yet: {m}");
			}
			d.draft.focus = true;
		}
		if d.changed()
			&& ui.button(tr("Discard"))
				.on_hover_text(tr("Clear this question without adding it"))
				.clicked()
		{
			discard(e, d);
		}
	} else {
		let id = d.draft.field_id.expect("existing field");
		let changed = d.changed();
		if ui
			.add_enabled(def.is_ok() && changed, egui::Button::new(tr("Save changes")))
			.on_hover_text(
				"Changes are also saved when you move to another field, to Enter data, or close",
			)
			.clicked()
		{
			d.message = save_draft(e, d).unwrap_or_else(|m| m);
		}
		if changed && ui.button(tr("Discard changes")).clicked() {
			discard(e, d);
		}
		if ui.button(tr("Delete field")).clicked() {
			delete_field(e, d, form, id);
		}
		if ui.button(tr("New field")).clicked() && leave(e, d) {
			d.open(Draft::new_field());
		}
	}
}

/// The form row: data dictionary, blank form for printing, delete form.
fn form_tools(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer, form: &Form) {
	ui.label(egui::RichText::new(format!("Form {}", form.name)).strong());
	if ui.small_button(tr("Check Code…"))
		.on_hover_text(tr("Build and edit the form's Before, After and Click code"))
		.clicked() && leave(e, d)
	{
		match e.project.foreign_check_code(form) {
			Ok(code) => {
				d.check_code = Some(crate::checkcode_edit::Editor::new(
					form.view_id,
					code,
					crate::checkcode::Scope::Form,
					crate::checkcode::When::After,
				));
			}
			Err(err) => d.message = format!("Could not open Check Code: {err}"),
		}
	}
	if ui.small_button(tr("Data dictionary")).on_hover_text(tr("Every field, its question, type, choices and rules, as a web page to read, print or share")).clicked() {
		d.message = save_dictionary(e, form)
			.unwrap_or_else(|err| format!("Could not save the dictionary: {err}"));
	}
	if ui.small_button(tr("Print blank form")).on_hover_text(tr("The form on paper: answer lines, ☐ boxes for choices, skip rules written out; opens in the browser to print")).clicked() {
		d.message = print_blank(e, form);
	}
	if ui.small_button(tr("Delete this form…")).clicked() {
		d.ask = Some(Ask::DeleteForm(form.name.clone()));
	}
}

/// A form's page for the browser: ~/Documents/EpiInfo/Project-Form-what.html,
/// and the project's name to print on it.
fn page_file(e: &Entry, form: &Form, what: &str) -> (std::path::PathBuf, String) {
	let project = e
		.project
		.path
		.file_stem()
		.map(|s| s.to_string_lossy().to_string())
		.unwrap_or_default();
	let out = epi_data::resolve(
		&std::env::current_dir().unwrap_or_default(),
		&format!("~/Documents/EpiInfo/{project}-{}-{what}.html", form.name),
	);
	(out, project)
}

fn save_dictionary(e: &Entry, form: &Form) -> Result<String, epi_data::DataError> {
	let rules = e.project.rules(form)?;
	let (out, project) = page_file(e, form, "dictionary");
	epi_data::files::write_file(&out, crate::dictionary::html(&project, form, &rules))?;
	Ok(epi_ui::files::open_with_desktop(&out))
}

/// The blank form on paper, for collecting answers in the field; opened in
/// the browser to print. Returns what happened, to show.
pub fn print_blank(e: &Entry, form: &Form) -> String {
	let save = || -> Result<std::path::PathBuf, epi_data::DataError> {
		let rules = e.project.rules(form)?;
		let (out, project) = page_file(e, form, "form");
		epi_data::files::write_file(&out, crate::printform::html(&project, form, &rules))?;
		Ok(out)
	};
	match save() {
		Ok(out) => format!(
			"{} (print it from the browser)",
			epi_ui::files::open_with_desktop(&out)
		),
		Err(err) => format!("Could not save the form: {err}"),
	}
}

/// Store the draft's rules for the field `name` (the form re-read first).
fn save_rules(e: &mut Entry, name: &str, draft: &Draft) -> Result<(), epi_data::DataError> {
	let form = e.project.form(&e.form.name)?;
	for (k, ex, m) in draft.rules() {
		let rule = (!ex.is_empty()).then_some((ex.as_str(), m.as_str()));
		e.project.set_rule(&form, name, k, rule)?;
	}
	Ok(())
}

/// One "Show only if" condition: field, operator, value and a remove
/// button. Returns (the condition changed, remove it).
fn condition_row(
	ui: &mut egui::Ui,
	form: &Form,
	others: &[&epi_data::project::StoredField],
	k: usize,
	(field, op, value): (&mut String, &mut &'static str, &mut String),
) -> (bool, bool) {
	let mut rebuild = false;
	let mut remove = false;
	if k > 0 {
		ui.label(tr("and"));
	}
	egui::ComboBox::from_id_salt(("c-field", k))
		.width(120.0)
		.selected_text(if field.is_empty() { "field…" } else { field.as_str() })
		.show_ui(ui, |ui| {
			for f in others {
				if ui.selectable_value(field, f.def.name.clone(), &f.def.name)
					.changed()
				{
					value.clear();
					rebuild = true;
				}
			}
		});
	let kind = form.field(field).map(|f| f.def.kind);
	let numeric = kind == Some(FieldType::Number);
	egui::ComboBox::from_id_salt(("c-op", k))
		.width(80.0)
		.selected_text(OPS.iter().find(|o| o.1 == *op).map_or("is", |o| o.0))
		.show_ui(ui, |ui| {
			for (label, o) in
				OPS.iter().filter(|o| numeric || o.1 == "=" || o.1 == "<>")
			{
				rebuild |= ui.selectable_value(op, *o, *label).changed();
			}
		});
	let choices: Vec<String> = match form.field(field).map(|f| (&f.def.kind, &f.def.choices)) {
		Some((FieldType::YesNo | FieldType::Checkbox, _)) => {
			vec!["Yes".into(), "No".into()]
		}
		Some((FieldType::Option | FieldType::LegalValues | FieldType::CommentLegal, c)) => {
			c.clone()
		}
		_ => Vec::new(),
	};
	if choices.is_empty() {
		rebuild |= ui.add(egui::TextEdit::singleline(value).desired_width(90.0)).changed();
	} else {
		egui::ComboBox::from_id_salt(("c-val", k))
			.width(130.0)
			.selected_text(if value.is_empty() { "value…" } else { value.as_str() })
			.show_ui(ui, |ui| {
				for c in &choices {
					rebuild |=
						ui.selectable_value(value, c.clone(), c).changed();
				}
			});
	}
	if ui.small_button(tr("✕")).clicked() {
		remove = true;
	}
	(rebuild, remove)
}

/// A condition builder, with an expression that can also be typed directly.
pub(crate) fn condition_builder(
	ui: &mut egui::Ui,
	form: &Form,
	fields: &[&epi_data::project::StoredField],
	conditions: &mut Vec<(String, &'static str, String)>,
	expression: &mut String,
) {
	let mut rebuild = false;
	let mut remove = None;
	for (k, (field, op, value)) in conditions.iter_mut().enumerate() {
		let (changed, gone) = ui
			.horizontal(|ui| condition_row(ui, form, fields, k, (field, op, value)))
			.inner;
		rebuild |= changed;
		if gone {
			remove = Some(k);
		}
	}
	if let Some(k) = remove {
		conditions.remove(k);
		rebuild = true;
	}
	if ui.small_button(tr("+ condition")).clicked() {
		conditions.push((String::new(), "=", String::new()));
	}
	if rebuild {
		*expression = conditions
			.iter()
			.filter_map(|(f, o, v)| condition_text(form, f, o, v))
			.collect::<Vec<_>>()
			.join(" AND ");
	}
	ui.horizontal(|ui| {
		ui.label(egui::RichText::new(tr("Condition")).small());
		ui.add(egui::TextEdit::singleline(expression)
			.hint_text("e.g. Ill = (+)")
			.desired_width(300.0)
			.font(egui::TextStyle::Monospace));
	});
}

/// The Rules section: show only if (with a builder), calculated as, check,
/// starts as.
fn rules_ui(ui: &mut egui::Ui, form: &Form, d: &mut Draft) {
	let others: Vec<&epi_data::project::StoredField> = form
		.fields
		.iter()
		.filter(|f| {
			f.def.kind.has_data()
				&& f.def.name != d.name && f.def.kind != FieldType::Date
				&& f.def.kind != FieldType::DateTime
		})
		.collect();
	ui.label(egui::RichText::new(tr("Show only if")).strong());
	ui.label(egui::RichText::new(
		"hidden (and skipped) when this is not true; leave empty to always show",
	)
	.small()
	.weak());
	condition_builder(ui, form, &others, &mut d.conditions, &mut d.show_if);
	ui.add_space(8.0);
	ui.label(egui::RichText::new(tr("Calculated as")).strong());
	ui.horizontal(|ui| {
		ui.add(egui::TextEdit::singleline(&mut d.calculate)
			.hint_text("e.g. YEARS(DOB, SYSTEMDATE)")
			.desired_width(300.0)
			.font(egui::TextStyle::Monospace));
	});
	ui.label(egui::RichText::new(tr("worked out from other fields, not typed: YEARS(a, b), DAYS(a, b), Weight / (Height * Height) …")).small().weak());
	ui.add_space(8.0);
	ui.label(egui::RichText::new(tr("Check")).strong());
	ui.add(egui::TextEdit::singleline(&mut d.check)
		.hint_text("must be true, e.g. Onset <= Interview")
		.desired_width(300.0)
		.font(egui::TextStyle::Monospace));
	ui.add(egui::TextEdit::singleline(&mut d.check_message)
		.hint_text("message when it is not, e.g. Onset cannot be after the interview")
		.desired_width(300.0));
	ui.add_space(8.0);
	ui.label(egui::RichText::new(tr("Starts as")).strong());
	ui.horizontal(|ui| {
		ui.add(egui::TextEdit::singleline(&mut d.default)
			.hint_text("a number, \"text\" in quotes, (+) for Yes")
			.desired_width(220.0)
			.font(egui::TextStyle::Monospace));
		if matches!(d.kind, FieldType::Date | FieldType::DateTime)
			&& ui.small_button(tr("Today")).clicked()
		{
			d.default = "SYSTEMDATE".into();
		}
	});
}

/// A blank page to start a project from, on the Form Designer's start page.
pub fn new_project_panel(ui: &mut egui::Ui, d: &mut Designer) -> Action {
	let mut act = Action::None;
	epi_ui::section(ui, "New project");
	egui::Grid::new("newproj").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
		ui.label(tr("Name"));
		ui.vertical(|ui| {
			if ui.add(egui::TextEdit::singleline(&mut d.project_name)
				.hint_text("e.g. Cholera survey"))
				.changed()
			{
				d.existing = None;
				d.create_error = None;
			}
			// Empty is not an error yet: Create just stays off.
			if let (false, Err(err)) = (
				d.project_name.trim().is_empty(),
				project_file_name(&d.project_name),
			) {
				ui.colored_label(ui.visuals().error_fg_color, err);
			}
		});
		ui.end_row();
		ui.label(tr("Save in"));
		ui.vertical(|ui| {
			ui.horizontal(|ui| {
				let folder = epi_data::home()
					.and_then(|home| d.new_project.strip_prefix(home).ok())
					.map(|rest| std::path::Path::new("~").join(rest));
				ui.label(folder
					.as_ref()
					.unwrap_or(&d.new_project)
					.display()
					.to_string());
				if ui.button(tr("Change folder…")).clicked() {
					act = Action::ChooseFolder;
				}
			});
			if let Ok(name) = project_file_name(&d.project_name) {
				ui.label(egui::RichText::new(format!("Saves as {name}"))
					.small()
					.weak());
			}
		});
		ui.end_row();
		ui.label(tr("Start with"));
		ui.horizontal(|ui| {
			ui.selectable_value(&mut d.clinic, false, "Blank form");
			ui.selectable_value(&mut d.clinic, true, "Clinic");
		});
		ui.end_row();
		ui.label(tr("First form"));
		if d.clinic {
			ui.label(tr("Patients and related Visits"));
		} else {
			ui.add(egui::TextEdit::singleline(&mut d.new_project_form)
				.desired_width(160.0));
		}
		ui.end_row();
	});
	let name = project_file_name(&d.project_name);
	let create = ui.add_enabled(name.is_ok(), egui::Button::new(tr("Create")));
	if let Ok(name) = name {
		if create.clicked() {
			act = Action::NewProject(
				d.new_project.join(name).display().to_string(),
				d.new_project_form.clone(),
			);
		}
	}
	if let Some(e) = &d.create_error {
		ui.label(egui::RichText::new(e).color(ui.visuals().error_fg_color));
	}
	if let Some(p) = d.existing.clone() {
		ui.horizontal(|ui| {
			if ui.button(tr("Open it")).clicked() {
				act = Action::Open(p.clone());
			}
			if ui.button(tr("Use a new name")).clicked() {
				d.project_name.clear();
				d.existing = None;
				d.create_error = None;
			}
		});
	}
	act
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn tiles_cover_each_field_type_once() {
		let types: Vec<_> = TYPE_GROUPS
			.iter()
			.flat_map(|(_, tiles)| tiles.iter().map(|(kind, _)| *kind))
			.collect();
		assert_eq!(types.len(), FieldType::ALL.len());
		for kind in FieldType::ALL {
			assert_eq!(
				types.iter().filter(|&&tile| tile == kind).count(),
				1,
				"{kind:?}"
			);
		}
	}

	#[test]
	fn project_file_names() {
		assert_eq!(project_file_name("Cholera survey"), Ok("Cholera survey.db".into()));
		assert_eq!(project_file_name("survey.DB"), Ok("survey.DB".into()));
		assert_eq!(project_file_name("survey.db"), Ok("survey.db".into()));
		assert!(project_file_name(" ").is_err());
		for c in r#"/\:*?"<>|"#.chars() {
			assert!(project_file_name(&format!("a{c}b")).is_err());
		}
	}

	/// A project that stops being readable (a server that went away): the
	/// form on the screen stays whole, the message says so, and a field whose
	/// data cannot be counted is not deleted.
	#[test]
	fn a_failed_read_is_said_and_loses_nothing() {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("away.db");
		crate::model::create_demo(&path).unwrap();
		let project = epi_data::project::Project::open(&path).unwrap();
		let mut e = Entry::open(project, "Outbreak").unwrap();
		let mut d = Designer::default();
		let idx = e.form.fields.iter().position(|f| f.def.name == "Age").unwrap();
		d.open(stored_draft(&e, idx).unwrap());
		let (form, id) = (e.form.clone(), e.form.fields[idx].field_id);

		let other = epi_data::db::Db::sqlite(&path).unwrap();
		other.batch("ALTER TABLE Outbreak1 RENAME TO Away1").unwrap();
		delete_field(&mut e, &mut d, &form, id);
		assert!(d.message.starts_with("Not deleted"), "{}", d.message);
		assert!(d.ask.is_none());
		other.batch("ALTER TABLE Away1 RENAME TO Outbreak1").unwrap();
		assert!(e.project.form("Outbreak").unwrap().field("Age").is_some());

		other.batch("ALTER TABLE metaPages RENAME TO awayPages").unwrap();
		d.message = "Page renamed".into();
		reload(&mut e, &mut d);
		assert!(d.message.starts_with("Page renamed. The form could not"), "{}", d.message);
		assert_eq!(e.form, form);
		assert_eq!(e.buf.len(), form.fields.len());
	}

	#[test]
	fn case_classification_field() {
		let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join("caseclass.db");
		let _ = std::fs::remove_file(&path);
		crate::model::create_demo(&path).unwrap();
		let mut e =
			Entry::open(epi_data::project::Project::open(&path).unwrap(), "Outbreak")
				.unwrap();
		let form = e.form.clone();
		let page = form.pages[0].page_id;
		assert!(add_case_class(&mut e, &form, page)
			.unwrap()
			.starts_with("CaseClass added"));
		let form = e.project.form("Outbreak").unwrap();
		let f = form.field("CaseClass").unwrap();
		assert_eq!(f.def.kind, FieldType::LegalValues);
		assert_eq!(f.def.choices, CASE_CLASSES);
		assert!(add_case_class(&mut e, &form, page).unwrap().contains("already"));
	}

	#[test]
	fn starts_as_adds_quotes_to_plain_text() {
		assert_eq!(starts_as(FieldType::LegalValues, "Iris-setosa"), "\"Iris-setosa\"");
		assert_eq!(starts_as(FieldType::Text, "\"done\""), "\"done\"");
		assert_eq!(starts_as(FieldType::Text, "SYSTEMUSER"), "SYSTEMUSER");
		assert_eq!(starts_as(FieldType::Number, "5"), "5");
		assert_eq!(starts_as(FieldType::Date, "SYSTEMDATE"), "SYSTEMDATE");
		assert_eq!(starts_as(FieldType::Text, ""), "");
	}

	/// An empty first form goes when a spreadsheet form replaces it; a
	/// form with fields stays.
	#[test]
	fn empty_form_removed_only_when_empty() {
		let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join("empty-form.db");
		let _ = std::fs::remove_file(&path);
		let mut p = epi_data::project::Project::create(&path, "Iris").unwrap();
		p.add_form("Iris").unwrap();
		p.add_form("Kept").unwrap();
		let kept = p.form("Kept").unwrap();
		p.add_field(
			"Kept",
			kept.pages[0].page_id,
			&FieldDef::new("Age", "Age", FieldType::Number),
		)
		.unwrap();
		assert!(remove_empty_form(&mut p, "Iris").contains("removed"));
		assert!(p.form("Iris").is_err());
		assert_eq!(remove_empty_form(&mut p, "Kept"), "");
		assert!(p.form("Kept").is_ok());
	}

	/// Lay the demo out like a paper form: Name beside Case ID, a box
	/// around Age, Sex and Village. (Also writes the sample for screenshots
	/// when LAYOUT_OUT is set.)
	#[test]
	fn side_by_side_and_group_boxes() {
		let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let path = std::env::var("LAYOUT_OUT")
			.map(std::path::PathBuf::from)
			.unwrap_or_else(|_| dir.join("layout.db"));
		let _ = std::fs::remove_file(&path);
		crate::model::create_demo(&path).unwrap();
		let mut p = epi_data::project::Project::open(&path).unwrap();
		let form = p.form("Outbreak").unwrap();
		let name = form.fields.iter().find(|f| f.def.name == "Name").unwrap().clone();
		let mut def = name.def.clone();
		place(&form, name.page_id, Some(name.field_id), true, &mut def);
		p.update_field(&form, name.field_id, &def).unwrap();
		let mut g = FieldDef::new("Person", "About the person", FieldType::Group);
		g.choices = vec!["Age".into(), "Sex".into(), "Village".into()];
		p.add_field("Outbreak", name.page_id, &g).unwrap();
		let form = p.form("Outbreak").unwrap();
		let idx = |n: &str| form.fields.iter().position(|f| f.def.name == n).unwrap();
		assert!(epi_data::project::beside_previous(&form, idx("Name")));
		assert!(!epi_data::project::beside_previous(&form, idx("Age")));
		assert_eq!(form.field("Person").unwrap().def.choices, ["Age", "Sex", "Village"]);
		// and back on its own line
		let name = form.fields[idx("Name")].clone();
		let mut def = name.def.clone();
		place(&form, name.page_id, Some(name.field_id), false, &mut def);
		assert!(def.left == 0.0 && def.top > form.fields[idx("CaseID")].def.top);
		if std::env::var("LAYOUT_OUT").is_err() {
			p.update_field(&form, name.field_id, &def).unwrap();
			assert!(!epi_data::project::beside_previous(
				&p.form("Outbreak").unwrap(),
				idx("Name")
			));
		}
	}

	/// As in Epi Info, there is no separate "save the form": a changed
	/// field is saved when you move on; one that cannot be saved keeps you
	/// there (nothing half-saved); Discard puts it back.
	#[test]
	fn moving_on_saves_the_field() {
		let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join("leave.db");
		let _ = std::fs::remove_file(&path);
		crate::model::create_demo(&path).unwrap();
		let p = epi_data::project::Project::open(&path).unwrap();
		let mut e = Entry::open(p, "Outbreak").unwrap();
		let mut d = Designer::default();
		let pick = |e: &Entry, n: &str| {
			let idx = e.form.fields.iter().position(|f| f.def.name == n).unwrap();
			let f = &e.form.fields[idx];
			Draft::of(f.field_id, &f.def)
				.with_rules(&e.project.rules(&e.form).unwrap_or_default())
		};
		let prompt = |e: &Entry, n: &str| {
			e.form.fields.iter().find(|f| f.def.name == n).unwrap().def.prompt.clone()
		};

		// opened, not changed: nothing to save
		d.open(pick(&e, "Age"));
		assert!(!d.changed() && leave(&mut e, &mut d));

		// changed and valid: saved on leaving
		d.draft.prompt = "Age in years".into();
		assert!(d.changed());
		assert!(leave(&mut e, &mut d), "{}", d.message);
		assert_eq!(prompt(&e, "Age"), "Age in years");
		assert!(!d.changed());

		// changed but not valid: stays, says why, saves nothing
		d.draft.prompt = "Age at onset".into();
		d.draft.name.clear();
		assert!(!leave(&mut e, &mut d));
		assert!(d.message.starts_with("Not saved yet"), "{}", d.message);
		assert_eq!(prompt(&e, "Age"), "Age in years");

		// Discard puts it back as stored
		discard(&e, &mut d);
		assert_eq!(d.draft.name, "Age");
		assert_eq!(d.draft.prompt, "Age in years");
		assert!(!d.changed());

		// a new question typed but not added yet is added on leaving
		let before = e.form.fields.len();
		d.open(Draft::new_field());
		assert!(!d.changed());
		d.draft.prompt = "Date of visit".into();
		d.draft.name = "VisitDate".into();
		d.draft.name_auto = false;
		assert!(leave(&mut e, &mut d), "{}", d.message);
		assert_eq!(e.form.fields.len(), before + 1);
		assert!(!d.changed());
	}

	#[test]
	fn names_from_questions() {
		let none: Vec<String> = Vec::new();
		assert_eq!(name_from_question("What is your age?", &none), "WhatIsYourAge");
		assert_eq!(
			name_from_question("  date of onset (dd/mm) ", &none),
			"DateOfOnsetDdMm"
		);
		assert_eq!(name_from_question("2nd dose given", &none), "N2ndDoseGiven");
		assert_eq!(name_from_question("အသက်", &none), "Field");
		assert_eq!(
			name_from_question("Age", &["age".to_string(), "Age1".to_string()]),
			"Age2"
		);
		assert_eq!(name_from_question("Rec status", &none), "FRecStatus"); // RecStatus is Epi Info's own column
		let long = name_from_question(&"word ".repeat(20), &none);
		assert!(long.len() <= 40 && epi_data::project::check_name(&long).is_ok());
	}

	fn draft(kind: FieldType, name: &str) -> Draft {
		Draft { kind, name: name.into(), ..Draft::new_field() }
	}

	#[test]
	fn date_limits_follow_the_typing_order() {
		let mut d = Draft::of(1, &FieldDef::new("Onset", "Onset", FieldType::Date));
		(d.lower, d.upper) = ("05/02/2026".into(), "25/12/2026".into());
		let def = d.def().unwrap();
		assert_eq!(def.lower.as_deref(), Some("2026-02-05"));
		assert_eq!(def.upper.as_deref(), Some("2026-12-25"));
		// a CDC form holds month/day/year and must not swap when reopened
		let cdc = FieldDef { lower: Some("5/2/2026".into()), ..def };
		assert_eq!(Draft::of(1, &cdc).lower, "2026-05-02");
		let cdc = FieldDef { lower: Some("01-15-2011".into()), ..cdc };
		assert_eq!(Draft::of(1, &cdc).lower, "2011-01-15");
		assert!(Draft::of(1, &cdc).def().is_ok(), "Save changes is not blocked");
	}

	#[test]
	fn drafts_become_fields_or_say_what_is_missing() {
		assert!(draft(FieldType::Text, "").def().unwrap_err().contains("question"));
		assert!(Draft { prompt: "Age?".into(), ..draft(FieldType::Text, "") }
			.def()
			.unwrap_err()
			.contains("name"));
		assert!(draft(FieldType::Text, "first name")
			.def()
			.unwrap_err()
			.contains("not a valid name"));
		let mut d = draft(FieldType::Number, "Age");
		(d.lower, d.upper) = ("0".into(), "abc".into());
		assert!(d.def().unwrap_err().contains("maximum must be a number"));
		d.upper = "120".into();
		let f = d.def().unwrap();
		assert_eq!(
			(f.prompt.as_str(), f.lower.as_deref(), f.upper.as_deref()),
			("Age", Some("0"), Some("120"))
		);
		let mut o = draft(FieldType::Option, "Outcome");
		assert!(o.def().unwrap_err().contains("choices"));
		o.choices = "Recovered\n\n Died \n".into();
		assert_eq!(o.def().unwrap().choices, ["Recovered", "Died"]);
		let mut c = draft(FieldType::CommentLegal, "Sex");
		c.choices = "Male\nFemale".into();
		assert!(c.def().unwrap_err().contains("code- meaning"));
		let mut t = draft(FieldType::Text, "Note");
		t.max_length = "x".into();
		assert!(t.def().is_err());
		// round trip through a stored field
		let back = Draft::of(7, &f).def().unwrap();
		assert_eq!(back, f);
	}
}
