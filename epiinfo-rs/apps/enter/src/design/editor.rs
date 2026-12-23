//! The panel that edits one field, its rules and the form's tools.

use super::*;

/// Properties' Font buttons, as Epi Info 7's field dialogs: the question's
/// font (Prompt Font) and the box's (Field Font). A label's text and a
/// group's title use the second.
/// True when a font changed.
pub(super) fn fonts_ui(ui: &mut egui::Ui, draft: &mut Draft) -> bool {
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

/// Delete a field at once if it holds no data, else ask first. When that
/// cannot be told, nothing is deleted.
pub(super) fn delete_field(e: &mut Entry, d: &mut Designer, form: &Form, id: i64) {
	match e.project.values_in(form, id) {
		Ok(0) => {}
		Ok(used) => {
			d.ask = Some(Ask::DeleteFieldData(id, d.draft.name.clone(), used));
			return;
		}
		Err(err) => {
			d.message = format!(
				"Not deleted: whether it holds data could not be checked: {err}"
			);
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

/// Add to page / Save changes / Discard / Delete field / New field.
pub(super) fn draft_buttons(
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
pub(super) fn form_tools(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer, form: &Form) {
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
pub(super) fn page_file(e: &Entry, form: &Form, what: &str) -> (std::path::PathBuf, String) {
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

pub(super) fn save_dictionary(e: &Entry, form: &Form) -> Result<String, epi_data::DataError> {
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
pub(super) fn save_rules(
	e: &mut Entry,
	name: &str,
	draft: &Draft,
) -> Result<(), epi_data::DataError> {
	let form = e.project.form(&e.form.name)?;
	for (k, ex, m) in draft.rules() {
		let rule = (!ex.is_empty()).then_some((ex.as_str(), m.as_str()));
		e.project.set_rule(&form, name, k, rule)?;
	}
	Ok(())
}

/// One "Show only if" condition: field, operator, value and a remove
/// button. Returns (the condition changed, remove it).
pub(super) fn condition_row(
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
pub(super) fn rules_ui(ui: &mut egui::Ui, form: &Form, d: &mut Draft) {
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
