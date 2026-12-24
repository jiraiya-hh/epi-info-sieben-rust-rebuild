//! Guided Epi Info Check Code commands and their small editor dialogs.

use crate::checkcode_edit::Editor;
use eframe::egui;
use epi_data::project::{FieldType, Form, StoredField};
use epi_ui::lang::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandKind {
	Assign,
	Clear,
	Define,
	Dialog,
	Disable,
	Enable,
	GoTo,
	Hide,
	Unhide,
	Highlight,
	Unhighlight,
	If,
	NewRecord,
	SetRequired,
	SetNotRequired,
	AutoSearch,
	Beep,
}

impl CommandKind {
	pub const ALL: [Self; 17] = [
		Self::Assign,
		Self::Clear,
		Self::Define,
		Self::Dialog,
		Self::Disable,
		Self::Enable,
		Self::GoTo,
		Self::Hide,
		Self::Unhide,
		Self::Highlight,
		Self::Unhighlight,
		Self::If,
		Self::NewRecord,
		Self::SetRequired,
		Self::SetNotRequired,
		Self::AutoSearch,
		Self::Beep,
	];

	pub fn label(self) -> &'static str {
		match self {
			Self::Assign => "Assign",
			Self::Clear => "Clear",
			Self::Define => "Define",
			Self::Dialog => "Dialog",
			Self::Disable => "Disable",
			Self::Enable => "Enable",
			Self::GoTo => "GoTo",
			Self::Hide => "Hide",
			Self::Unhide => "Unhide",
			Self::Highlight => "Highlight",
			Self::Unhighlight => "Unhighlight",
			Self::If => "If",
			Self::NewRecord => "New Record",
			Self::SetRequired => "Set Required",
			Self::SetNotRequired => "Set Not Required",
			Self::AutoSearch => "Auto Search",
			Self::Beep => "Beep",
		}
	}
}

/// The choices in one command dialog, before it is inserted into the editor.
pub struct CommandDraft {
	pub kind: CommandKind,
	pub selected: Vec<String>,
	pub search: String,
	pub expression: String,
	pub name: String,
	pub scope: &'static str,
	pub data_type: &'static str,
	pub prompt: String,
	pub title: String,
	pub question: bool,
	pub condition: String,
	pub conditions: Vec<(String, &'static str, String)>,
	pub then_text: String,
	pub else_text: String,
	pub has_else: bool,
	pub page: bool,
	pub page_number: usize,
	pub display: Vec<String>,
	pub display_search: String,
	pub always: bool,
}

impl CommandDraft {
	pub fn new(kind: CommandKind) -> Self {
		Self {
			kind,
			selected: Vec::new(),
			search: String::new(),
			expression: String::new(),
			name: String::new(),
			scope: "STANDARD",
			data_type: if kind == CommandKind::Dialog {
				"TEXTINPUT"
			} else {
				"NUMERIC"
			},
			prompt: String::new(),
			title: String::new(),
			question: false,
			condition: String::new(),
			conditions: Vec::new(),
			then_text: String::new(),
			else_text: String::new(),
			has_else: false,
			page: false,
			page_number: 1,
			display: Vec::new(),
			display_search: String::new(),
			always: false,
		}
	}
}

fn field_ref(name: &str) -> String {
	let name = name.trim();
	if name.contains(char::is_whitespace) {
		format!("[{name}]")
	} else {
		name.to_string()
	}
}

fn fields_text(fields: &[String]) -> String {
	fields.iter().map(|f| field_ref(f)).collect::<Vec<_>>().join(" ")
}

fn quoted(text: &str) -> String {
	format!("\"{}\"", text.trim().replace('"', "'"))
}

fn if_text(draft: &CommandDraft) -> String {
	let mut out = format!("IF {} THEN", draft.condition.trim());
	for line in draft.then_text.lines() {
		out.push('\n');
		if !line.trim().is_empty() {
			out.push('\t');
		}
		out.push_str(line);
	}
	if draft.has_else {
		out.push_str("\nELSE");
		for line in draft.else_text.lines() {
			out.push('\n');
			if !line.trim().is_empty() {
				out.push('\t');
			}
			out.push_str(line);
		}
	}
	out.push_str("\nEND-IF");
	out
}

/// The exact Check Code text that Insert adds, before block indentation.
pub fn preview(draft: &CommandDraft) -> String {
	let word = match draft.kind {
		CommandKind::Clear => "CLEAR",
		CommandKind::Disable => "DISABLE",
		CommandKind::Enable => "ENABLE",
		CommandKind::Hide => "HIDE",
		CommandKind::Unhide => "UNHIDE",
		CommandKind::Highlight => "HIGHLIGHT",
		CommandKind::Unhighlight => "UNHIGHLIGHT",
		CommandKind::SetRequired => "SET-REQUIRED",
		CommandKind::SetNotRequired => "SET-NOT-REQUIRED",
		_ => "",
	};
	if !word.is_empty() {
		return format!("{word} {}", fields_text(&draft.selected));
	}
	match draft.kind {
		CommandKind::Assign => format!(
			"ASSIGN {} = {}",
			field_ref(draft.selected.first().map_or("", String::as_str)),
			draft.expression
				.trim()
				.strip_prefix('=')
				.unwrap_or(draft.expression.trim())
				.trim()
		),
		CommandKind::Define => define_text(draft),
		CommandKind::Dialog => dialog_text(draft),
		CommandKind::GoTo if draft.page => format!("GOTO {}", draft.page_number),
		CommandKind::GoTo => format!(
			"GOTO {}",
			field_ref(draft.selected.first().map_or("", String::as_str))
		),
		CommandKind::If => if_text(draft),
		CommandKind::NewRecord => "NEWRECORD".into(),
		CommandKind::AutoSearch => auto_search_text(draft),
		CommandKind::Beep => "BEEP".into(),
		_ => unreachable!("plain commands returned above"),
	}
}

fn define_text(draft: &CommandDraft) -> String {
	[
		"DEFINE".to_string(),
		field_ref(&draft.name),
		if draft.scope == "STANDARD" { String::new() } else { draft.scope.to_string() },
		draft.data_type.to_string(),
	]
	.into_iter()
	.filter(|part| !part.is_empty())
	.collect::<Vec<_>>()
	.join(" ")
}

fn dialog_text(draft: &CommandDraft) -> String {
	let mut out = format!("DIALOG {}", quoted(&draft.prompt));
	if draft.question {
		out.push_str(&format!(
			" {} {}",
			field_ref(draft.selected.first().map_or("", String::as_str)),
			draft.data_type
		));
	}
	out.push_str(&format!(" TITLETEXT={}", quoted(&draft.title)));
	out
}

fn auto_search_text(draft: &CommandDraft) -> String {
	let mut out = format!("AUTOSEARCH {}", fields_text(&draft.selected));
	if !draft.display.is_empty() {
		out.push_str(&format!(" DISPLAYLIST {}", fields_text(&draft.display)));
	}
	if draft.always {
		out.push_str(" ALWAYS");
	}
	out
}

/// What still has to be filled in before the command can be added.
fn validate(draft: &CommandDraft) -> Result<(), &'static str> {
	use CommandKind as K;
	match draft.kind {
		K::Assign | K::GoTo if draft.kind != K::GoTo || !draft.page => {
			if draft.selected.is_empty() {
				return Err(tr("Choose a field."));
			}
		}
		K::Clear
		| K::Disable
		| K::Enable
		| K::Hide
		| K::Unhide
		| K::Highlight
		| K::Unhighlight
		| K::SetRequired
		| K::SetNotRequired
		| K::AutoSearch
			if draft.selected.is_empty() =>
		{
			return Err(tr("Choose at least one field."));
		}
		K::Define if draft.name.trim().is_empty() => {
			return Err(tr("Enter a variable name."))
		}
		K::Dialog if draft.prompt.trim().is_empty() => return Err(tr("Enter a prompt.")),
		K::Dialog if draft.question && draft.selected.is_empty() => {
			return Err(tr("Choose a field for the answer."));
		}
		K::If if draft.condition.trim().is_empty() => return Err(tr("Enter a condition.")),
		K::If if draft.then_text.trim().is_empty() => {
			return Err(tr("Enter a Then command."))
		}
		_ => {}
	}
	if draft.kind == K::Assign
		&& draft.expression.trim().trim_start_matches('=').trim().is_empty()
	{
		return Err(tr("Enter an expression."));
	}
	Ok(())
}

fn choice(
	ui: &mut egui::Ui,
	label: &'static str,
	id: &str,
	value: &mut &'static str,
	options: &[(&'static str, &'static str)],
) {
	ui.label(tr(label));
	egui::ComboBox::from_id_salt(id)
		.selected_text(options.iter().find(|o| o.1 == *value).map_or(*value, |o| tr(o.0)))
		.width(260.0)
		.show_ui(ui, |ui| {
			for (text, word) in options {
				ui.selectable_value(value, *word, tr(text));
			}
		});
}

fn fields_for(form: &Form, kind: CommandKind) -> Vec<&StoredField> {
	form.fields
		.iter()
		.filter(|f| {
			f.def.kind.has_data()
				&& (kind != CommandKind::AutoSearch
					|| !matches!(
						f.def.kind,
						FieldType::Image | FieldType::Grid
					))
		})
		.collect()
}

fn field_picker(
	ui: &mut egui::Ui,
	fields: &[&StoredField],
	search: &mut String,
	selected: &mut Vec<String>,
	multiple: bool,
) {
	ui.label(tr("Search fields"));
	ui.add(egui::TextEdit::singleline(search)
		.hint_text(tr("name or prompt"))
		.desired_width(260.0));
	let search = search.to_lowercase();
	egui::ScrollArea::vertical().id_salt("command-fields").max_height(155.0).show(ui, |ui| {
		for field in fields.iter().filter(|f| {
			f.def.name.to_lowercase().contains(&search)
				|| f.def.prompt.to_lowercase().contains(&search)
		}) {
			let chosen = selected.contains(&field.def.name);
			if ui.selectable_label(chosen, &field.def.name).clicked() {
				toggle(selected, &field.def.name, chosen, multiple);
			}
		}
	});
}

/// Pick or unpick one field; a single-field command keeps only the last one.
fn toggle(selected: &mut Vec<String>, name: &str, chosen: bool, multiple: bool) {
	if chosen {
		selected.retain(|n| n != name);
		return;
	}
	if !multiple {
		selected.clear();
	}
	selected.push(name.to_string());
}

fn options_ui(ui: &mut egui::Ui, draft: &mut CommandDraft, form: &Form) {
	let fields = fields_for(form, draft.kind);
	match draft.kind {
		CommandKind::Assign => {
			ui.label(tr("Field to assign"));
			field_picker(ui, &fields, &mut draft.search, &mut draft.selected, false);
			ui.label(tr("Expression"));
			ui.add(egui::TextEdit::singleline(&mut draft.expression)
				.hint_text(tr("e.g. Age + 1"))
				.desired_width(280.0));
		}
		CommandKind::Clear
		| CommandKind::Disable
		| CommandKind::Enable
		| CommandKind::Hide
		| CommandKind::Unhide
		| CommandKind::Highlight
		| CommandKind::Unhighlight
		| CommandKind::SetRequired
		| CommandKind::SetNotRequired => {
			ui.label(tr("Fields (choose one or more)"));
			field_picker(ui, &fields, &mut draft.search, &mut draft.selected, true);
		}
		CommandKind::Define => define_ui(ui, draft),
		CommandKind::Dialog => dialog_ui(ui, draft, &fields),
		CommandKind::GoTo => goto_ui(ui, draft, form, &fields),
		CommandKind::If => if_ui(ui, draft, form, &fields),
		CommandKind::AutoSearch => auto_search_ui(ui, draft, &fields),
		CommandKind::NewRecord => {
			ui.label(tr("Finish this record and start a new one."));
		}
		CommandKind::Beep => {
			ui.label(tr("Play the system notification sound."));
		}
	}
}

fn define_ui(ui: &mut egui::Ui, draft: &mut CommandDraft) {
	ui.label(tr("Variable name"));
	ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(260.0));
	choice(
		ui,
		"Scope",
		"define-scope",
		&mut draft.scope,
		&[
			("Standard (this record)", "STANDARD"),
			("Global (this project)", "GLOBAL"),
			("Permanent (until Enter closes)", "PERMANENT"),
		],
	);
	choice(
		ui,
		"Type",
		"define-type",
		&mut draft.data_type,
		&[
			("Number", "NUMERIC"),
			("Text", "TEXTINPUT"),
			("Yes / No", "YN"),
			("Date", "DATEFORMAT"),
		],
	);
}

fn dialog_ui(ui: &mut egui::Ui, draft: &mut CommandDraft, fields: &[&StoredField]) {
	ui.checkbox(&mut draft.question, tr("Ask for a value"));
	if draft.question {
		ui.label(tr("Field for the answer"));
		field_picker(ui, fields, &mut draft.search, &mut draft.selected, false);
		choice(
			ui,
			"Answer type",
			"dialog-type",
			&mut draft.data_type,
			&[
				("Text", "TEXTINPUT"),
				("Number", "NUMERIC"),
				("Yes / No", "YN"),
				("Date", "DATEFORMAT"),
			],
		);
	}
	ui.label(tr("Prompt"));
	ui.add(egui::TextEdit::multiline(&mut draft.prompt).desired_rows(2).desired_width(280.0));
	ui.label(tr("Title"));
	ui.add(egui::TextEdit::singleline(&mut draft.title).desired_width(280.0));
}

fn goto_ui(ui: &mut egui::Ui, draft: &mut CommandDraft, form: &Form, fields: &[&StoredField]) {
	ui.checkbox(&mut draft.page, tr("Go to a page"));
	if draft.page {
		ui.label(tr("Page"));
		egui::ComboBox::from_id_salt("goto-page")
			.selected_text(draft.page_number.to_string())
			.show_ui(ui, |ui| {
				for (k, page) in form.pages.iter().enumerate() {
					ui.selectable_value(
						&mut draft.page_number,
						k + 1,
						format!("{} — {}", k + 1, page.name),
					);
				}
			});
		return;
	}
	ui.label(tr("Field to go to"));
	field_picker(ui, fields, &mut draft.search, &mut draft.selected, false);
}

fn if_ui(ui: &mut egui::Ui, draft: &mut CommandDraft, form: &Form, fields: &[&StoredField]) {
	crate::design::condition_builder(
		ui,
		form,
		fields,
		&mut draft.conditions,
		&mut draft.condition,
	);
	ui.label(tr("Then commands"));
	ui.add(egui::TextEdit::multiline(&mut draft.then_text)
		.font(egui::TextStyle::Monospace)
		.desired_rows(3)
		.desired_width(280.0));
	ui.checkbox(&mut draft.has_else, tr("Else"));
	if draft.has_else {
		ui.add(egui::TextEdit::multiline(&mut draft.else_text)
			.font(egui::TextStyle::Monospace)
			.desired_rows(3)
			.desired_width(280.0));
	}
}

fn auto_search_ui(ui: &mut egui::Ui, draft: &mut CommandDraft, fields: &[&StoredField]) {
	ui.label(tr("Fields to match"));
	field_picker(ui, fields, &mut draft.search, &mut draft.selected, true);
	ui.label(tr("Fields to show in matches (optional)"));
	ui.push_id("auto-search-display", |ui| {
		field_picker(ui, fields, &mut draft.display_search, &mut draft.display, true);
	});
	ui.checkbox(&mut draft.always, tr("Run even if this record already matches (ALWAYS)"));
}

fn command_ui(ui: &mut egui::Ui, draft: &mut CommandDraft, form: &Form) {
	options_ui(ui, draft, form);
	ui.add_space(6.0);
	ui.label(egui::RichText::new(tr("Preview")).strong());
	ui.add(egui::TextEdit::multiline(&mut preview(draft).as_str())
		.font(egui::TextStyle::Monospace)
		.interactive(false)
		.desired_width(300.0));
	if let Err(error) = validate(draft) {
		ui.colored_label(ui.visuals().error_fg_color, error);
	}
}

pub fn command_column(ui: &mut egui::Ui, editor: &mut Editor) {
	ui.label(egui::RichText::new(tr("Commands")).strong());
	egui::ScrollArea::vertical().id_salt("check-code-commands").show(ui, |ui| {
		for kind in CommandKind::ALL {
			if ui.add(egui::Button::new(tr(kind.label()))
				.min_size(egui::vec2(140.0, 0.0)))
				.clicked()
			{
				editor.command = Some(CommandDraft::new(kind));
			}
		}
	});
}

pub fn show(ctx: &egui::Context, editor: &mut Editor, form: &Form) {
	let Some(mut draft) = editor.command.take() else { return };
	let mut open = true;
	let mut insert = false;
	let mut cancel = false;
	egui::Window::new(tr(draft.kind.label()))
		.id(egui::Id::unique("check-code-command"))
		.open(&mut open)
		.collapsible(false)
		.resizable(false)
		.default_width(330.0)
		.show(ctx, |ui| {
			command_ui(ui, &mut draft, form);
			ui.add_space(6.0);
			ui.horizontal(|ui| {
				insert = ui
					.add_enabled(
						validate(&draft).is_ok(),
						egui::Button::new(tr("Insert")),
					)
					.clicked();
				cancel = ui.button(tr("Cancel")).clicked();
				ui.label(egui::RichText::new("Ctrl+Enter").small().weak());
			});
		});
	if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter)) {
		insert = validate(&draft).is_ok();
	}
	if insert {
		editor.insert(&preview(&draft));
	} else if open && !cancel && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
		editor.command = Some(draft);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::checkcode::{Scope, When};
	use epi_data::project::{FieldDef, Page};

	fn form() -> Form {
		let fields = [
			("Age", FieldType::Number),
			("Name", FieldType::Text),
			("CaseID", FieldType::Text),
		];
		Form {
			paper: (780, 1016),
			landscape: false,
			label_beside: false,
			view_id: 1,
			name: "Case".into(),
			pages: vec![Page {
				page_id: 1,
				name: "One".into(),
				position: 0,
				background: None,
			}],
			fields: fields
				.into_iter()
				.enumerate()
				.map(|(k, (name, kind))| StoredField {
					layout_index: None,
					field_id: k as i64,
					page_id: 1,
					tab_index: k as i64,
					def: FieldDef::new(name, name, kind),
				})
				.collect(),
		}
	}

	fn prepared(kind: CommandKind) -> CommandDraft {
		let mut d = CommandDraft::new(kind);
		d.selected = vec!["Age".into()];
		d.expression = "= Age + 1".into();
		d.name = "Answer".into();
		d.scope = "GLOBAL";
		d.prompt = "Continue?".into();
		d.title = "Check".into();
		d.question = true;
		d.data_type = "YN";
		d.condition = "Age > 0".into();
		d.then_text = "BEEP".into();
		d.else_text = "CLEAR Name".into();
		d.has_else = true;
		if kind == CommandKind::Define {
			d.data_type = "NUMERIC";
		}
		if kind == CommandKind::AutoSearch {
			d.selected.push("Name".into());
			d.display = vec!["CaseID".into()];
			d.always = true;
		}
		d
	}

	#[test]
	fn all_command_previews_parse_without_skipped_commands() {
		let expected = [
			"ASSIGN Age = Age + 1",
			"CLEAR Age",
			"DEFINE Answer GLOBAL NUMERIC",
			"DIALOG \"Continue?\" Age YN TITLETEXT=\"Check\"",
			"DISABLE Age",
			"ENABLE Age",
			"GOTO Age",
			"HIDE Age",
			"UNHIDE Age",
			"HIGHLIGHT Age",
			"UNHIGHLIGHT Age",
			"IF Age > 0 THEN\n\tBEEP\nELSE\n\tCLEAR Name\nEND-IF",
			"NEWRECORD",
			"SET-REQUIRED Age",
			"SET-NOT-REQUIRED Age",
			"AUTOSEARCH Age Name DISPLAYLIST CaseID ALWAYS",
			"BEEP",
		];
		let mut editor =
			Editor::new(1, String::new(), Scope::Field("Age".into()), When::After);
		for (kind, expected) in CommandKind::ALL.into_iter().zip(expected) {
			assert_eq!(preview(&prepared(kind)), expected, "{kind:?}");
			editor.insert(&preview(&prepared(kind)));
		}
		let program = crate::checkcode::parse(&editor.current_code(), "Case");
		assert!(program.problems.is_empty(), "{:?}", program.problems);
		assert!(program.skipped().is_empty(), "{:?}", program.skipped());
	}

	#[test]
	fn pages_optional_else_and_multiple_fields_are_written() {
		let mut d = prepared(CommandKind::GoTo);
		d.page = true;
		d.page_number = 2;
		assert_eq!(preview(&d), "GOTO 2");
		let mut d = prepared(CommandKind::If);
		d.has_else = false;
		assert_eq!(preview(&d), "IF Age > 0 THEN\n\tBEEP\nEND-IF");
		let mut d = prepared(CommandKind::Clear);
		d.selected = vec!["Age".into(), "Full Name".into()];
		assert_eq!(preview(&d), "CLEAR Age [Full Name]");
		let mut d = CommandDraft::new(CommandKind::Define);
		d.name = "Answer".into();
		assert_eq!(preview(&d), "DEFINE Answer NUMERIC");
		let mut d = prepared(CommandKind::Dialog);
		d.question = false;
		assert_eq!(preview(&d), "DIALOG \"Continue?\" TITLETEXT=\"Check\"");
	}

	#[test]
	fn insertion_indents_if_and_keeps_unknown_text() {
		let code = "Field Age\n\tAfter\n\t\t// unfamiliar ? text\n\tEnd-After\nEnd-Field\n";
		let mut editor =
			Editor::new(1, code.into(), Scope::Field("Age".into()), When::After);
		editor.insert(&preview(&prepared(CommandKind::If)));
		let code = editor.current_code();
		assert!(code.contains("// unfamiliar ? text"), "{code}");
		assert!(code.contains("\t\tIF Age > 0 THEN\n\t\t\tBEEP\n\t\tELSE\n\t\t\tCLEAR Name\n\t\tEND-IF\n"), "{code}");
	}

	#[test]
	fn two_frame_dialog_previews_and_inserts() {
		let form = form();
		let mut editor =
			Editor::new(1, String::new(), Scope::Field("Age".into()), When::After);
		editor.command = Some(prepared(CommandKind::Assign));
		let ctx = egui::Context::default();
		let input = egui::RawInput {
			screen_rect: Some(egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(600.0, 600.0),
			)),
			..Default::default()
		};
		let mut first = ctx.run_ui(input.clone(), |ui| {
			command_column(ui, &mut editor);
			show(ui.ctx(), &mut editor, &form);
		});
		let events = vec![
			egui::Event::ModifiersChanged(egui::Modifiers::COMMAND),
			egui::Event::Key {
				key: egui::Key::Enter,
				physical_key: None,
				pressed: true,
				repeat: false,
				modifiers: egui::Modifiers::COMMAND,
			},
		];
		let mut out = ctx.run_ui(egui::RawInput { events, ..input }, |ui| {
			show(ui.ctx(), &mut editor, &form);
		});
		let preview_seen = first.shapes.iter().chain(&out.shapes).any(|s| match &s.shape {
			egui::Shape::Text(t) => t.galley.text().contains("ASSIGN Age = Age + 1"),
			_ => false,
		});
		first.textures_delta.clear();
		out.textures_delta.clear();
		assert!(preview_seen, "the live preview is drawn");
		assert_eq!(editor.body(), "\t\tASSIGN Age = Age + 1\n");
		assert!(editor.command.is_none());
	}
}
