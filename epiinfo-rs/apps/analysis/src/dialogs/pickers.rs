//! Shared controls: variable lists, checklists and model terms.

use super::*;

/// Replace the selection (character offsets, as used by egui), preserving the rest.
pub(super) fn insert_field(text: &mut String, range: Option<(usize, usize)>, field: &str) -> usize {
	let end = text.chars().count();
	let (a, b) = range.unwrap_or((end, end));
	let (start, stop) = (a.min(b).min(end), a.max(b).min(end));
	let byte = |i| text.char_indices().nth(i).map_or(text.len(), |(n, _)| n);
	let (left, right) = (byte(start), byte(stop));
	let mut name = q(field);
	if text[..left].ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == ']') {
		name.insert(0, ' ');
	}
	if text[right..].starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '[') {
		name.push(' ');
	}
	text.replace_range(left..right, &name);
	start + name.chars().count()
}

/// A form, table or sheet picker.
pub(crate) fn combo(
	ui: &mut egui::Ui,
	id: &str,
	value: &mut String,
	names: &[String],
	optional: bool,
) {
	combo_choices(ui, id, value, names.iter().map(|n| (n.as_str(), None)), optional);
}

pub(crate) fn variable_combo(
	ui: &mut egui::Ui,
	id: &str,
	value: &mut String,
	variables: &[&Variable],
	optional: bool,
) {
	combo_choices(
		ui,
		id,
		value,
		variables.iter().map(|v| (v.name.as_str(), v.prompt.as_deref())),
		optional,
	);
}

/// A picker with free text when there are no choices yet.
pub(super) fn combo_choices<'a>(
	ui: &mut egui::Ui,
	id: &str,
	value: &mut String,
	choices: impl ExactSizeIterator<Item = (&'a str, Option<&'a str>)> + Clone,
	optional: bool,
) {
	if choices.len() == 0 {
		ui.add(egui::TextEdit::singleline(value)
			.hint_text(tr("variable name"))
			.desired_width(220.0));
		return;
	}
	let shown = if value.is_empty() {
		if optional {
			"(none)"
		} else {
			"choose…"
		}
	} else {
		value.as_str()
	};
	let prompt = choices
		.clone()
		.find(|(name, _)| name.eq_ignore_ascii_case(shown))
		.and_then(|(_, prompt)| prompt);
	let label = variable_label(ui, shown, prompt);
	let result = egui::ComboBox::from_id_salt(id)
		.width(220.0)
		.truncate()
		.selected_text(label)
		.show_ui(ui, |ui| {
			if optional {
				ui.selectable_value(value, String::new(), tr("(none)"));
			}
			ui.set_width(300.0);
			ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
			for (name, prompt) in choices {
				let label = variable_label(ui, name, prompt);
				prompt_hover(
					ui.selectable_value(value, name.to_owned(), label),
					prompt,
				);
			}
		});
	prompt_hover(result.response, prompt);
}

/// Tick several variables, in the dataset's order.
pub(super) fn checklist(
	ui: &mut egui::Ui,
	id: &str,
	chosen: &mut Vec<String>,
	names: &[&Variable],
) {
	if names.is_empty() {
		let mut text = chosen.join(" ");
		if ui.add(egui::TextEdit::singleline(&mut text)
			.hint_text(tr("variable names, separated by spaces")))
			.changed()
		{
			*chosen = text.split_whitespace().map(str::to_string).collect();
		}
		return;
	}
	egui::ScrollArea::vertical().id_salt(id).min_scrolled_height(160.0).max_height(180.0).show(
		ui,
		|ui| {
			ui.vertical(|ui| {
				ui.set_width(300.0);
				ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
				for var in names {
					let n = &var.name;
					let mut on = chosen.contains(n);
					if prompt_hover(
						ui.checkbox(&mut on, var.label(ui)),
						var.prompt.as_deref(),
					)
					.changed()
					{
						toggle(
							chosen,
							on,
							n,
							names,
							|| n.clone(),
							|c| c.as_str(),
						);
					}
				}
			});
		},
	);
}

/// Add or remove variable `n`, keeping the dataset's order.
pub(super) fn toggle<T>(
	chosen: &mut Vec<T>,
	on: bool,
	n: &str,
	names: &[&Variable],
	new: impl FnOnce() -> T,
	name: impl Fn(&T) -> &str,
) {
	if on {
		chosen.push(new());
		chosen.sort_by_key(|c| names.iter().position(|x| x.name == name(c)));
	} else {
		chosen.retain(|c| name(c) != n);
	}
}

/// Model terms: tick a variable to include it; "categories" writes (VAR).
pub(super) fn terms(
	ui: &mut egui::Ui,
	id: &str,
	chosen: &mut Vec<(String, bool)>,
	references: &mut References,
	vars: &Vars,
	exclude: &str,
) {
	let names = &vars.names(any);
	if names.is_empty() {
		let mut text = chosen
			.iter()
			.map(|(v, c)| if *c { format!("({v})") } else { v.clone() })
			.collect::<Vec<_>>()
			.join(" ");
		if ui.add(egui::TextEdit::singleline(&mut text).hint_text("AGE (AGEGROUP) SEX"))
			.changed()
		{
			*chosen = text
				.split_whitespace()
				.map(|t| {
					(
						t.trim_matches(|c| c == '(' || c == ')')
							.to_string(),
						t.starts_with('('),
					)
				})
				.collect();
		}
		return;
	}
	// what is in the model so far, and a search for long variable lists
	let picked = if chosen.is_empty() {
		tr("none yet: tick one or more").to_string()
	} else {
		chosen.iter()
			.map(|(v, c)| if *c { format!("({v})") } else { v.clone() })
			.collect::<Vec<_>>()
			.join(" + ")
	};
	ui.label(egui::RichText::new(format!("{} {picked}", tr("In the model:"))).strong());
	let find_id = egui::Id::unique((id, "find"));
	let mut find: String = ui.data_mut(|d| d.get_temp(find_id).unwrap_or_default());
	if names.len() > 8
		&& ui.add(egui::TextEdit::singleline(&mut find)
			.hint_text(tr("Find a variable"))
			.desired_width(200.0))
			.changed()
	{
		ui.data_mut(|d| d.insert_temp(find_id, find.clone()));
	}
	let find = find.to_lowercase();
	egui::ScrollArea::vertical().id_salt(id).min_scrolled_height(180.0).max_height(200.0).show(
		ui,
		|ui| {
			egui::Grid::new(format!("{id}-grid"))
				.num_columns(3)
				.max_col_width(300.0)
				.show(ui, |ui| {
					ui.style_mut().wrap_mode =
						Some(egui::TextWrapMode::Truncate);
					for var in names
						.iter()
						.filter(|v| v.name != exclude && v.matches(&find))
					{
						term_row(ui, var, names, chosen, references, vars);
						ui.end_row();
					}
				});
		},
	);
	ask_about_codes(ui, chosen, vars);
}

fn term_row(
	ui: &mut egui::Ui,
	var: &Variable,
	names: &[&Variable],
	chosen: &mut Vec<(String, bool)>,
	refs: &mut References,
	vars: &Vars,
) {
	let name = &var.name;
	let mut on = chosen.iter().any(|(v, _)| v == name);
	if prompt_hover(ui.checkbox(&mut on, var.label(ui)), var.prompt.as_deref()).changed() {
		toggle(chosen, on, name, names, || (name.clone(), false), |(v, _)| v.as_str());
	}
	let Some((_, cat)) = chosen.iter_mut().find(|(v, _)| v == name) else {
		refs.remove(name);
		ui.label("");
		ui.label("");
		return;
	};
	// text is always groups, so there is nothing to ask
	let text = var.kind == "text";
	if text {
		ui.label("");
	} else {
		ui.checkbox(cat, tr("categories"))
			.on_hover_text(tr("Treat this number as categories: (VAR)"));
	}
	let eligible = text || (*cat && numeric(var.kind));
	let Some(groups) =
		vars.groups.get(name).filter(|g| eligible && (2..=MOST_VALUES).contains(&g.len()))
	else {
		refs.remove(name);
		ui.label("");
		return;
	};
	ui.horizontal(|ui| {
		ui.label(tr("Compare with"));
		let mut selected = refs.get(name).unwrap_or(&groups[0]).clone();
		egui::ComboBox::from_id_salt(("reference", name))
			.width(135.)
			.truncate()
			.selected_text(&selected)
			.show_ui(ui, |ui| {
				for group in groups {
					ui.selectable_value(
						&mut selected,
						group.clone(),
						group.as_str(),
					);
				}
			});
		if selected == groups[0] {
			refs.remove(name);
		} else {
			refs.insert(name.clone(), selected);
		}
	});
}

/// Ask about ticked numbers that look like codes. The user decides: ticking
/// "categories" changes the model.
fn ask_about_codes(ui: &mut egui::Ui, chosen: &[(String, bool)], vars: &Vars) {
	for (name, grouped) in chosen.iter() {
		if *grouped {
			continue;
		}
		let Some(values) = vars.codes.get(name).filter(|v| v.len() >= 3) else { continue };
		let hint = tr(
			"{name} holds {values}. If these are codes for groups, tick categories.",
		)
		.replace("{name}", name)
		.replace("{values}", &values.join(", "));
		ui.label(egui::RichText::new(hint).small());
	}
}
