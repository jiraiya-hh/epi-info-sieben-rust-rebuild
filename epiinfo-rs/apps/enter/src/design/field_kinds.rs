//! The settings each type of question has.

use super::*;
use epi_data::project::GridColumn;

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

/// Keep column identities while the designer edits their headings and order.
pub(super) fn keep_grid_names(cols: &mut [GridColumn], old: &[GridColumn]) {
	let mut unmatched: Vec<_> = old.iter().enumerate().collect();
	let mut new = Vec::new();
	for (i, col) in cols.iter_mut().enumerate() {
		if let Some(j) = unmatched.iter().position(|(_, c)| c.text.trim() == col.text) {
			col.name.clone_from(&unmatched.remove(j).1.name);
		} else {
			new.push(i);
		}
	}
	if let ([i], [(j, previous)]) = (new.as_slice(), unmatched.as_slice()) {
		if i == j && cols[*i].kind == previous.kind {
			cols[*i].name.clone_from(&previous.name);
			return;
		}
	}
	let mut taken: Vec<_> = old.iter().map(|c| c.name.clone()).collect();
	for i in new {
		cols[i].name = name_from_question(&cols[i].text, &taken);
		taken.push(cols[i].name.clone());
	}
}

/// One grid column as its line in the designer.
pub(super) fn grid_column_line(c: &epi_data::project::GridColumn) -> String {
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

/// A short name for a field type, for the field list.
pub(super) fn short(k: FieldType) -> &'static str {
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

pub(super) fn field_icon(ui: &egui::Ui, kind: FieldType) -> egui::Image<'static> {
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

pub(super) fn type_tiles(ui: &mut egui::Ui, kind: &mut FieldType, right: f32) {
	ui.set_width((right - ui.cursor().left()).max(0.0));
	for &(group, tiles) in TYPE_GROUPS {
		egui::Frame::group(ui.style()).inner_margin(6).show(ui, |ui| {
			ui.set_min_width(ui.available_width());
			type_group(ui, kind, group, tiles);
		});
	}
}

pub(super) fn type_group(
	ui: &mut egui::Ui,
	kind: &mut FieldType,
	group: &str,
	tiles: &[(FieldType, &str)],
) {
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
pub(super) fn draft_grid(
	ui: &mut egui::Ui,
	e: &mut Entry,
	d: &mut Designer,
	form: &Form,
	new: bool,
) -> bool {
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
pub(super) fn kind_rows(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer, form: &Form) {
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
pub(super) fn kind_number(ui: &mut egui::Ui, d: &mut Designer) {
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
pub(super) fn kind_option(ui: &mut egui::Ui, d: &mut Designer) {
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
pub(super) fn kind_mirror(ui: &mut egui::Ui, d: &mut Designer, form: &Form) {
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
pub(super) fn kind_codes(ui: &mut egui::Ui, d: &mut Designer, form: &Form) {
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
pub(super) fn kind_group(ui: &mut egui::Ui, d: &mut Designer, form: &Form) {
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
pub(super) fn pick_form(ui: &mut egui::Ui, related: &mut String, others: &[String]) {
	for f in others {
		if ui.selectable_label(related.eq_ignore_ascii_case(f), f).clicked() {
			*related = f.clone();
		}
	}
}

/// Rows for Related fields.
pub(super) fn kind_related(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer, form: &Form) {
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
