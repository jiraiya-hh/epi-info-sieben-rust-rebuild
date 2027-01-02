//! Design mode: make a project and forms, add pages and fields, change
//! them, with a live preview and optional page placement. Once a form has records, a field's
//! name and type are locked and fields with data cannot be deleted
//! (epi_data::project explains why when asked).

mod draft;
mod editor;
mod field_kinds;
mod outline;
mod sheets;

pub use draft::*;
pub use editor::*;
pub use field_kinds::*;
pub use outline::*;
pub use sheets::*;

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
	old_grid: Vec<epi_data::project::GridColumn>,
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

/// The comparisons the builder offers: (label, operator).
const OPS: [(&str, &str); 6] = [
	("is", "="),
	("is not", "<>"),
	("more than", ">"),
	("at least", ">="),
	("less than", "<"),
	("at most", "<="),
];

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

fn field_edit_error(error: DataError) -> String {
	match error {
		DataError::GridColumnHasAnswers(heading) => {
			tr(DataError::GRID_COLUMN_HAS_ANSWERS).replace("{heading}", &heading)
		}
		_ => error.to_string(),
	}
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
		d.message = field_edit_error(err);
		return;
	}
	if let Some(o) = &mut d.original {
		o.prompt_font.clone_from(&d.draft.prompt_font);
		o.control_font.clone_from(&d.draft.control_font);
	}
	reload(e, d);
}

/// Design state.
pub struct Designer {
	pub arrange: bool,
	/// Properties open in a panel beside the page (the page stays in view).
	pub panel: bool,
	/// The small quick-add card at a right-clicked spot is open.
	pub quick: bool,
	pub show_preview: bool,
	/// Only the page and its tools, on the whole screen.
	pub full: bool,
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
		for note in self.data.letter_note().into_iter().chain(self.data.date_notes()) {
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
	/// A designer showing the page, with the grid as the person last set it.
	fn default() -> Self {
		let grid = super::canvas::GridSettings::load();
		Designer {
			arrange: true,
			panel: false,
			quick: false,
			show_preview: false,
			full: false,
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
			let next = d.new_position.and_then(|(pg, _)| {
				let step = d.grid.size.max(2.0);
				Some((pg, crate::canvas::next_spot(&form, pg, &def, step)?))
			});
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
				.map_err(field_edit_error)?;
			d.draft.old_grid.clone_from(&def.grid);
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
		d.draft.field_id.and_then(|id| e.form.fields.iter().position(|f| f.field_id == id));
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

/// The case classification of an outbreak: one list field (the choices
/// can be edited like any list).
pub const CASE_CLASSES: [&str; 4] = ["Confirmed", "Probable", "Suspected", "Not a case"];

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
mod tests;
