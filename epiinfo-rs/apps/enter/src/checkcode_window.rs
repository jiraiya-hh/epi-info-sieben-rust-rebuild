//! The Form Designer's Check Code window.

use crate::checkcode::{same_scope, Scope, When};
use crate::checkcode_edit::{blocks, Editor, SourceBlock};
use crate::design::Designer;
use crate::model::Entry;
use eframe::egui;
use epi_data::project::{FieldType, Form};
use epi_ui::lang::tr;

#[derive(Default)]
struct Action {
	save: bool,
	close: bool,
}

fn scope_text(scope: &Scope) -> String {
	match scope {
		Scope::Form => tr("Form").into(),
		Scope::Record => tr("Record").into(),
		Scope::Page(name) => tr("Page {name}").replace("{name}", name),
		Scope::Field(name) => tr("Field {name}").replace("{name}", name),
		Scope::Sub(name) => tr("Sub {name}").replace("{name}", name),
	}
}

fn when_text(when: When) -> &'static str {
	match when {
		When::Before => "Before",
		When::After => "After",
		When::Click => "Click",
	}
}

fn event_row(
	ui: &mut egui::Ui,
	editor: &Editor,
	blocks: &[SourceBlock],
	scope: &Scope,
	when: When,
) -> Option<(Scope, When)> {
	let has_code = blocks.iter().rev().any(|b| {
		b.when == when && same_scope(&b.scope, scope) && !b.text.trim().is_empty()
	});
	let mut text = egui::RichText::new(tr(when_text(when)));
	if has_code {
		text = text.strong();
	}
	let selected = editor.is_selected(scope, when);
	ui.add(egui::Button::selectable(selected, text)).clicked().then(|| (scope.clone(), when))
}

fn field_tree(
	ui: &mut egui::Ui,
	field: &epi_data::project::StoredField,
	editor: &Editor,
	blocks: &[SourceBlock],
) -> Option<(Scope, When)> {
	let scope = Scope::Field(field.def.name.clone());
	egui::CollapsingHeader::new(&field.def.name)
		.default_open(true)
		.show(ui, |ui| {
			let mut chosen = None;
			for when in [When::Before, When::After] {
				chosen = event_row(ui, editor, blocks, &scope, when).or(chosen);
			}
			if field.def.kind == FieldType::CommandButton {
				chosen = event_row(ui, editor, blocks, &scope, When::Click)
					.or(chosen);
			}
			chosen
		})
		.body_returned
		.flatten()
}

/// The form, its pages and fields with their events. Returns the event clicked.
fn tree(
	ui: &mut egui::Ui,
	form: &Form,
	editor: &Editor,
	blocks: &[SourceBlock],
) -> Option<(Scope, When)> {
	let mut chosen = egui::CollapsingHeader::new(tr("Form"))
		.default_open(true)
		.show(ui, |ui| {
			let mut chosen = None;
			for when in [When::Before, When::After] {
				chosen = event_row(ui, editor, blocks, &Scope::Form, when)
					.or(chosen);
			}
			chosen
		})
		.body_returned
		.flatten();
	for page in &form.pages {
		let heading = tr("Page {name}").replace("{name}", &page.name);
		let page_chosen = egui::CollapsingHeader::new(heading)
			.default_open(true)
			.show(ui, |ui| {
				let mut chosen = None;
				let scope = Scope::Page(page.name.clone());
				for when in [When::Before, When::After] {
					chosen = event_row(ui, editor, blocks, &scope, when)
						.or(chosen);
				}
				for field in
					form.fields.iter().filter(|f| f.page_id == page.page_id)
				{
					chosen = field_tree(ui, field, editor, blocks).or(chosen);
				}
				chosen
			})
			.body_returned
			.flatten();
		chosen = page_chosen.or(chosen);
	}
	chosen
}

fn tree_ui(ui: &mut egui::Ui, editor: &mut Editor, form: &Form) {
	let code = editor.current_code();
	let found = blocks(&code);
	let chosen = egui::ScrollArea::vertical()
		.id_salt("check-code-tree")
		.show(ui, |ui| tree(ui, form, editor, &found))
		.inner;
	if let Some((scope, when)) = chosen {
		editor.select(scope, when);
	}
}

/// The code of the chosen event, what is wrong with it, and Save and Cancel.
fn centre_ui(ui: &mut egui::Ui, editor: &mut Editor, form: &Form, action: &mut Action) {
	let (scope, when) = editor.selected();
	let scope = scope_text(scope);
	let when = when_text(when);
	ui.label(egui::RichText::new(format!("{scope} · {}", tr(when))).strong());
	ui.add_space(4.0);
	ui.add(egui::TextEdit::multiline(editor.body())
		.id_salt(("check-code-body", scope, when))
		.font(egui::TextStyle::Monospace)
		.desired_width(f32::INFINITY)
		.desired_rows(24)
		.lock_focus(true));
	let code = editor.current_code();
	let problems = crate::checkcode_edit::problems(&code, &form.name);
	let dates = crate::checkcode_edit::date_warnings(&code);
	ui.add_space(4.0);
	if problems.is_empty() && dates.is_empty() {
		ui.label(egui::RichText::new(tr("No problems found.")).small().weak());
	}
	egui::ScrollArea::vertical().id_salt("check-code-problems").max_height(90.0).show(
		ui,
		|ui| {
			let problems =
				problems.into_iter().map(|p| (p, ui.visuals().error_fg_color));
			let dates = dates.into_iter().map(|d| (d, ui.visuals().warn_fg_color));
			for ((line, problem), colour) in problems.chain(dates).collect::<Vec<_>>() {
				ui.colored_label(
					colour,
					tr("line {line}: {problem}")
						.replace("{line}", &line.to_string())
						.replace("{problem}", &problem),
				);
			}
		},
	);
	if !editor.notice.is_empty() {
		ui.label(egui::RichText::new(&editor.notice).color(ui.visuals().warn_fg_color));
	}
	ui.add_space(6.0);
	ui.horizontal(|ui| {
		action.save |=
			ui.add_enabled(editor.changed(), egui::Button::new(tr("Save"))).clicked();
		action.close |= ui.button(tr("Cancel")).clicked();
	});
}

fn save(e: &mut Entry, editor: &mut Editor) -> bool {
	let code = editor.current_code();
	let result = e.project.write_foreign_check_code(&e.form, &code).and_then(|()| e.reload());
	match result {
		Ok(()) => {
			editor.mark_saved();
			editor.notice = tr("Saved.").into();
			true
		}
		Err(err) => {
			editor.notice =
				tr("Could not save: {error}").replace("{error}", &err.to_string());
			false
		}
	}
}

fn close_prompt(ctx: &egui::Context, e: &mut Entry, editor: &mut Editor) -> bool {
	let (mut save_now, mut discard, mut cancel) = (false, false, false);
	egui::Window::new(tr("Check Code not saved"))
		.collapsible(false)
		.resizable(false)
		.anchor(egui::Align2::CENTER_CENTER, [0.0, -40.0])
		.show(ctx, |ui| {
			ui.label(tr("Save your Check Code changes before closing?"));
			ui.add_space(8.0);
			ui.horizontal(|ui| {
				save_now = ui.button(tr("Save")).clicked();
				discard = ui.button(tr("Don't save")).clicked();
				cancel = ui.button(tr("Keep editing")).clicked()
					|| ui.input(|i| i.key_pressed(egui::Key::Escape));
			});
		});
	if cancel {
		editor.ask_close = false;
	}
	discard || (save_now && save(e, editor))
}

/// The Check Code window. Closing it with unsaved changes asks first.
pub fn show(ctx: &egui::Context, e: &mut Entry, d: &mut Designer) {
	if d.check_code.as_ref().is_some_and(|editor| editor.view_id != e.form.view_id) {
		d.check_code = None;
	}
	let Some(editor) = d.check_code.as_mut() else { return };
	let mut action = Action::default();
	let mut open = true;
	egui::Window::new(tr("Check Code — {form}").replace("{form}", &e.form.name))
		.id(egui::Id::unique("check-code-window"))
		.open(&mut open)
		.collapsible(false)
		.resizable(true)
		.default_size([1120.0, 680.0])
		.min_size([900.0, 460.0])
		.show(ctx, |ui| {
			// panels, so the editor cannot push the commands out of sight
			egui::Panel::left("check-code-tree-panel")
				.resizable(false)
				.exact_size(235.0)
				.show(ui, |ui| tree_ui(ui, editor, &e.form));
			egui::Panel::right("check-code-commands-panel")
				.resizable(false)
				.show(ui, |ui| {
					crate::checkcode_commands::command_column(ui, editor)
				});
			egui::CentralPanel::default()
				.show(ui, |ui| centre_ui(ui, editor, &e.form, &mut action));
		});
	let modal = editor.command.is_some();
	crate::checkcode_commands::show(ctx, editor, &e.form);
	let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
	if action.save || ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
		save(e, editor);
	}
	if !open || action.close || (escape && !editor.ask_close && !modal) {
		if editor.changed() {
			editor.ask_close = true;
		} else {
			d.check_code = None;
			return;
		}
	}
	if editor.ask_close && close_prompt(ctx, e, editor) {
		d.check_code = None;
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use epi_data::project::{Project, RuleKind, RULES_MARK};

	fn texts(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
		shapes.iter()
			.filter_map(|s| match &s.shape {
				egui::Shape::Text(t) => Some(t.galley.text().to_string()),
				_ => None,
			})
			.collect()
	}

	#[test]
	fn window_draws_and_save_keeps_rules() {
		let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let path = dir.join(format!("check-code-window-{}.db", std::process::id()));
		let _ = std::fs::remove_file(&path);
		crate::model::create_demo(&path).unwrap();
		let mut project = Project::open(&path).unwrap();
		let form = project.form("Outbreak").unwrap();
		project.set_rule(&form, "Age", RuleKind::Check, Some(("Age < 130", "too old")))
			.unwrap();
		let mut e = Entry::open(project, "Outbreak").unwrap();
		let code = e.project.foreign_check_code(&e.form).unwrap();
		let mut d = Designer {
			check_code: Some(Editor::new(
				e.form.view_id,
				code,
				Scope::Field("Age".into()),
				When::After,
			)),
			..Default::default()
		};
		*d.check_code.as_mut().unwrap().body() = "BEEP".into();
		let ctx = egui::Context::default();
		let input = egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(1200.0, 800.0),
			)),
			..Default::default()
		};
		let mut first = ctx.run_ui(input.clone(), |ui| show(ui.ctx(), &mut e, &mut d));
		first.textures_delta.clear();
		let mut out = ctx.run_ui(input, |ui| show(ui.ctx(), &mut e, &mut d));
		let shown = texts(&out.shapes);
		out.textures_delta.clear();
		for wanted in
			["Check Code — Outbreak", "Form", "Field Age · After", "Save", "Cancel"]
		{
			assert!(
				shown.iter().any(|text| text.contains(wanted)),
				"{wanted}: {shown:?}"
			);
		}
		assert!(save(&mut e, d.check_code.as_mut().unwrap()));
		let stored = e.project.check_code(&e.form).unwrap();
		assert!(stored.contains("Field Age\n\tAfter\n\t\tBEEP"), "{stored}");
		assert!(stored.contains(RULES_MARK) && stored.contains("Age < 130"), "{stored}");
		assert!(!d.check_code.as_ref().unwrap().changed());
		drop(e);
		std::fs::remove_file(path).unwrap();
	}
}
