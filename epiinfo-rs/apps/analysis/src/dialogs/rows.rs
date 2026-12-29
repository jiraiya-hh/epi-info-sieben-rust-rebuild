//! The rows of controls each dialog shows.

use super::*;

/// Read dialog: its rows.
pub(super) fn read_rows(ui: &mut egui::Ui, d: &mut ReadD) {
	if d.from_program_picker {
		ui.label("");
		ui.weak(tr("This is a data file, so it opens with Read data."));
		ui.end_row();
	}
	if !d.recent.is_empty() {
		ui.label(tr("Recent data sources"));
		let mut picked = None;
		egui::ComboBox::from_id_salt("read-recent")
			.selected_text("choose…")
			.width(300.0)
			.show_ui(ui, |ui| {
				for p in &d.recent {
					let name = p.file_name().map_or_else(
						|| p.display().to_string(),
						|n| n.to_string_lossy().into_owned(),
					);
					if ui.selectable_label(false, name)
						.on_hover_text(p.display().to_string())
						.clicked()
					{
						picked = Some(p.display().to_string());
					}
				}
			});
		if let Some(p) = picked {
			d.path = p;
			d.look();
		}
		ui.end_row();
	}
	ui.label(tr("File"));
	ui.horizontal(|ui| {
		if ui.button(tr("Choose…"))
			.on_hover_text(tr("Pick the file: CSV, Excel, Epi Info project"))
			.clicked()
		{
			d.browse = true;
		}
		ui.add(egui::TextEdit::singleline(&mut d.path)
			.hint_text(".csv  .xlsx  .db  .mdb  .accdb")
			.desired_width(300.0));
		if ui.button(tr("Look inside"))
			.on_hover_text(tr("List the forms, tables or sheets"))
			.clicked()
		{
			d.look();
		}
	});
	ui.end_row();
	if epi_data::db::is_url(&d.path) {
		ui.label("");
		ui.vertical(|ui| epi_ui::postgres::edit(ui, &mut d.path));
		ui.end_row();
	}
	ui.label("");
	if ui.button(tr("Pick several files")).clicked() {
		d.several = true;
	}
	ui.end_row();
	if !d.parts.is_empty() {
		ui.label(tr("Form / table"));
		combo(ui, "read-part", &mut d.part, &d.parts, true);
		ui.end_row();
	}
	d.heading.rows(ui, d.path.trim(), &d.part);
	if !d.note.is_empty() {
		ui.label("");
		ui.label(egui::RichText::new(&d.note).weak());
		ui.end_row();
	}
}

/// Tables dialog: its rows.
pub(super) fn tables_rows(ui: &mut egui::Ui, d: &mut TablesD, vars: &Vars) {
	// the outcome is not offered as its own exposure
	let mut names = vars.names(any);
	names.retain(|v| v.name != d.outcome);
	ui.label(tr("Exposures (risk factors)"));
	checklist(ui, "t-exp", &mut d.exposures, &names);
	ui.end_row();
	if d.strata.is_empty() && d.survey.psu.is_empty() {
		ui.label("");
		ui.label(egui::RichText::new(tr(
			"tick several to compare them in one attack-rate table",
		))
		.small()
		.weak());
		ui.end_row();
	}
	ui.label(tr("Outcome"));
	variable_combo(ui, "t-out", &mut d.outcome, &vars.names(any), false);
	d.exposures.retain(|e| *e != d.outcome);
	ui.end_row();
	ui.label(if d.survey.psu.is_empty() { "Stratify by" } else { "Design strata" });
	variable_combo(ui, "t-strata", &mut d.strata, &vars.names(any), true);
	ui.end_row();
	survey_rows(ui, "tables", &mut d.survey, vars);
	if !d.strata.is_empty() && d.survey.psu.is_empty() {
		ui.checkbox(&mut d.force_exact, tr("Force exact adjusted odds-ratio limits"));
		ui.end_row();
	}
}

/// The offer to check what a method assumes.
pub(super) fn checks_row(ui: &mut egui::Ui, checks: &mut bool) {
	ui.label("");
	ui.checkbox(checks, tr("Check the assumptions, and show what to use instead"));
	ui.end_row();
}

/// Means dialog: its rows.
pub(super) fn means_rows(ui: &mut egui::Ui, d: &mut MeansD, vars: &Vars) {
	ui.label(tr("Means of"));
	variable_combo(ui, "m-var", &mut d.var, &vars.names(numeric), false);
	ui.end_row();
	ui.label(tr("Grouped by"));
	variable_combo(ui, "m-by", &mut d.by, &vars.names(any), true);
	ui.end_row();
	survey_rows(ui, "means", &mut d.survey, vars);
	if !d.survey.psu.is_empty() {
		ui.label(tr("Design strata"));
		variable_combo(ui, "m-strata", &mut d.strata, &vars.names(any), true);
		ui.end_row();
	} else if !d.by.is_empty() {
		checks_row(ui, &mut d.checks);
	}
}

/// Logistic / Regress dialog: the outcome.
pub(super) fn outcome_row(
	ui: &mut egui::Ui,
	d: &mut ModelD,
	vars: &Vars,
	outcome_kind: fn(&str) -> bool,
) {
	ui.label(tr("Outcome"));
	variable_combo(ui, "lr-out", &mut d.outcome, &vars.names(outcome_kind), false);
	ui.end_row();
}

/// Logistic / Regress dialog: the predictors.
pub(super) fn predictors(ui: &mut egui::Ui, d: &mut ModelD, vars: &Vars) {
	ui.add_space(4.0);
	let title = tr("Predictors: tick one or more (several = multiple regression)");
	ui.label(egui::RichText::new(title).heading().size(15.0));
	let note = tr("\"categories\" treats a number as groups");
	ui.label(egui::RichText::new(note).small().weak());
	terms(ui, "lr-terms", &mut d.terms, &mut d.references, vars, &d.outcome);
	ui.add_space(epi_ui::fonts::SPACE_S);
}

/// Logistic / Regress dialog: what follows the predictors.
pub(super) fn model_options(ui: &mut egui::Ui, d: &mut ModelD, vars: &Vars, regress: bool) {
	egui::Grid::new("model-options").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
		ui.label(tr("More terms"));
		ui.add(egui::TextEdit::singleline(&mut d.extra)
			.hint_text(tr("interactions, e.g. VANILLA*SEX")));
		ui.end_row();
		if !regress {
			ui.label(tr("Matched sets (MATCHVAR)")).on_hover_text(tr(
				"For matched case-control data: conditional logistic regression",
			));
			variable_combo(ui, "lr-match", &mut d.match_var, &vars.names(any), true);
			ui.end_row();
		}
		weight_row(ui, "lr-weight", &mut d.weight, vars);
		ui.label(tr("Confidence %"));
		ui.add(egui::DragValue::new(&mut d.confidence).range(50..=99));
		ui.end_row();
		if d.weight.is_empty() && (regress || d.match_var.is_empty()) {
			checks_row(ui, &mut d.checks);
		} else if regress {
			// the checks do not work with weights; the two plots do
			ui.label("");
			ui.checkbox(
				&mut d.residuals,
				tr("Residual plots (Q-Q, fitted vs residuals)"),
			);
			ui.end_row();
		}
	});
}

/// Km dialog: its rows.
pub(super) fn km_rows(ui: &mut egui::Ui, d: &mut SurvD, vars: &Vars) {
	survival_rows(ui, d, vars);
	ui.label(tr("Group (curves)"));
	variable_combo(ui, "km-group", &mut d.group, &vars.names(any), false);
	ui.end_row();
	weight_row(ui, "s-weight", &mut d.weight, vars);
}

/// Km / Cox dialog: the time and the event.
pub(super) fn survival_rows(ui: &mut egui::Ui, d: &mut SurvD, vars: &Vars) {
	ui.label(tr("Time"));
	variable_combo(ui, "s-time", &mut d.time, &vars.names(numeric), false);
	ui.end_row();
	ui.label(tr("Status (censoring)"));
	variable_combo(ui, "s-status", &mut d.status, &vars.names(any), false);
	ui.end_row();
	ui.label(tr("Failure value"));
	let suggestions = vars.values_of(&d.status).to_vec();
	ui.horizontal(|ui| {
		ui.add(egui::TextEdit::singleline(&mut d.failure)
			.desired_width(90.0)
			.hint_text("1"));
		for v in suggestions.iter().take(6) {
			if ui.small_button(v).clicked() {
				d.failure = v.clone();
			}
		}
	});
	ui.end_row();
}

/// Which weekday weekly bars start on, so that they are epi weeks.
fn week_start_row(ui: &mut egui::Ui, start: &mut &'static str) {
	const STARTS: [(&str, &str); 3] = [
		("Monday", "Monday (WHO)"),
		("Sunday", "Sunday (CDC)"),
		("", "Day of the first case"),
	];
	let shown = STARTS.iter().find(|(day, _)| day == start).map_or("", |(_, label)| label);
	ui.label(tr("Weeks start on"));
	egui::ComboBox::from_id_salt("g-week-start").selected_text(tr(shown)).show_ui(ui, |ui| {
		for (day, label) in STARTS {
			ui.selectable_value(start, day, tr(label));
		}
	});
	ui.end_row();
}

/// Graph dialog: its rows.
pub(super) fn graph_rows(ui: &mut egui::Ui, d: &mut GraphD, vars: &Vars) {
	ui.label(tr("Type"));
	egui::ComboBox::from_id_salt("g-type").selected_text(d.kind).show_ui(ui, |ui| {
		for t in GRAPH_TYPES {
			ui.selectable_value(&mut d.kind, t, t);
		}
	});
	ui.end_row();
	let (main_label, keep): (&str, fn(&str) -> bool) = match d.kind {
		"Epi Curve" => ("Date or time", time_like),
		"Scatter" => ("Horizontal (x)", numeric),
		"Box Plot" | "Normal Q-Q" => ("Number", numeric),
		_ => ("Variable", any),
	};
	ui.label(main_label);
	variable_combo(ui, "g-var", &mut d.var, &vars.names(keep), false);
	ui.end_row();
	match d.kind {
		"Pie" => {}
		"Scatter" => {
			ui.label(tr("Vertical (y)"));
			variable_combo(ui, "g-second", &mut d.second, &vars.names(numeric), false);
			ui.end_row();
		}
		_ => {
			ui.label(if d.kind == "Epi Curve" { "Stack by" } else { "Split by" });
			variable_combo(ui, "g-second", &mut d.second, &vars.names(any), true);
			ui.end_row();
		}
	}
	if d.kind == "Epi Curve" {
		ui.label(tr("Interval"));
		ui.horizontal(|ui| {
			ui.add(egui::DragValue::new(&mut d.interval_n).range(1..=1000));
			egui::ComboBox::from_id_salt("g-unit")
				.selected_text(d.interval_unit)
				.show_ui(ui, |ui| {
					for u in UNITS {
						ui.selectable_value(&mut d.interval_unit, u, u);
					}
				});
		});
		ui.end_row();
		if d.interval_unit == "Weeks" {
			week_start_row(ui, &mut d.week_start);
		}
	}
	if d.kind != "Scatter" {
		ui.label(tr("One graph per"));
		variable_combo(ui, "g-strata", &mut d.strata, &vars.names(any), true);
		ui.end_row();
	}
	ui.label(tr("Title"));
	ui.text_edit_singleline(&mut d.title);
	ui.end_row();
	if d.kind != "Pie" {
		for (label, text) in
			[("X-axis label", &mut d.x_title), ("Y-axis label", &mut d.y_title)]
		{
			ui.label(tr(label));
			ui.add(egui::TextEdit::singleline(text).hint_text(tr("automatic")));
			ui.end_row();
		}
	}
}

/// Select dialog: its rows.
pub(super) fn select_rows(ui: &mut egui::Ui, d: &mut SimpleD, vars: &Vars) {
	let id = ui.make_persistent_id("select-condition");
	let names = vars.names(any);
	if !names.is_empty() {
		ui.label(tr("Variable"));
		let mut picked = String::new();
		variable_combo(ui, "select-variable", &mut picked, &names, false);
		if !picked.is_empty() {
			let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id)
				.unwrap_or_default();
			let range = state
				.cursor
				.char_range()
				.map(|r| (r.primary.index.0, r.secondary.index.0));
			let next = insert_field(&mut d.text, range, &picked);
			state.cursor.set_char_range(Some(egui::text::CCursorRange::one(
				egui::text::CCursor::new(next),
			)));
			state.store(ui.ctx(), id);
			ui.memory_mut(|m| m.request_focus(id));
		}
		ui.end_row();
	}
	ui.label(tr("Keep records where"));
	ui.add(egui::TextEdit::singleline(&mut d.text)
		.id(id)
		.hint_text(tr("Leave empty for all records"))
		.desired_width(340.0));
	ui.end_row();
}

/// Summarize dialog: its rows.
pub(super) fn summarize_rows(
	ui: &mut egui::Ui,
	mean: &mut String,
	group: &mut String,
	table: &mut String,
	vars: &Vars,
) {
	ui.label(tr("Group by"));
	variable_combo(ui, "summary-group", group, &vars.names(any), true);
	ui.end_row();
	ui.label(tr("Also average"));
	variable_combo(ui, "summary-mean", mean, &vars.names(numeric), true);
	ui.end_row();
	ui.label(tr("Output table"));
	ui.text_edit_singleline(table);
	ui.end_row();
}

/// Choose… and the file's path beside it. Returns whether Choose… was pressed.
fn file_row(ui: &mut egui::Ui, path: &mut String, example: &str) -> bool {
	ui.horizontal(|ui| {
		let pressed = ui.button(tr("Choose…")).clicked();
		ui.add(egui::TextEdit::singleline(path).hint_text(example).desired_width(300.0));
		pressed
	})
	.inner
}

/// Output, program and option windows: their rows.
pub(super) fn output_rows(ui: &mut egui::Ui, d: &mut Dialog) {
	match d {
		Dialog::Header { level, text } => {
			ui.label(tr("Heading"));
			ui.text_edit_singleline(text);
			ui.end_row();
			ui.label(tr("Size"));
			ui.horizontal(|ui| {
				ui.radio_value(level, 1, tr("Title"));
				ui.radio_value(level, 2, tr("Section"));
				ui.radio_value(level, 3, tr("Small"));
			});
			ui.end_row();
		}
		Dialog::Typeout(text) => {
			ui.label(tr("Text"));
			ui.add(egui::TextEdit::multiline(text)
				.hint_text(tr("e.g. Data cleaned on 3 May"))
				.desired_rows(4)
				.desired_width(420.0));
			ui.end_row();
		}
		Dialog::RunPgm { path, browse } => {
			ui.label(tr("Program file"));
			*browse |= file_row(ui, path, "~/Documents/EpiInfo/clean.pgm7");
			ui.end_row();
		}
		Dialog::Ask(a) => {
			ui.label(tr("Question"));
			ui.add(egui::TextEdit::singleline(&mut a.question)
				.hint_text(tr("e.g. Oldest age to include?"))
				.desired_width(300.0));
			ui.end_row();
			ui.label(tr("Keep the answer in"));
			ui.add(egui::TextEdit::singleline(&mut a.var)
				.hint_text(tr("a new name; empty = message only"))
				.desired_width(200.0));
			ui.end_row();
			if !a.var.trim().is_empty() {
				ui.label(tr("Answer is"));
				ui.horizontal(|ui| {
					for (k, l) in [
						("NUMERIC", "a number"),
						("TEXTINPUT", "text"),
						("YN", "Yes/No"),
						("DATEFORMAT", "a date"),
					] {
						ui.radio_value(&mut a.kind, k, tr(l));
					}
				});
				ui.end_row();
			}
		}
		Dialog::Set(s) => {
			ui.label(tr("Records"));
			ui.horizontal(|ui| {
				ui.radio_value(&mut s.process, "UNDELETED", tr("Not deleted"));
				ui.radio_value(&mut s.process, "DELETED", tr("Deleted only"));
				ui.radio_value(&mut s.process, "BOTH", tr("All"));
			});
			ui.end_row();
			ui.label("");
			ui.checkbox(&mut s.missing, tr("Count missing values in tables"));
			ui.end_row();
			ui.label("");
			ui.checkbox(&mut s.percents, tr("Show percents"));
			ui.end_row();
			ui.label(tr("Statistics"));
			ui.horizontal(|ui| {
				ui.radio_value(&mut s.statistics, "MINIMAL", tr("Few"));
				ui.radio_value(&mut s.statistics, "INTERMEDIATE", tr("Some"));
				ui.radio_value(&mut s.statistics, "COMPLETE", tr("All"));
			});
			ui.end_row();
		}
		_ => {}
	}
}

/// Write dialog: its rows.
pub(super) fn write_rows(ui: &mut egui::Ui, d: &mut WriteD, vars: &Vars) {
	ui.label(tr("Save as"));
	ui.horizontal(|ui| {
		for (kind, label, _) in WriteAs::ALL {
			if ui.radio(d.kind == kind, tr(label)).clicked() {
				d.save_as(kind);
			}
		}
	});
	ui.end_row();
	ui.label(tr("File"));
	ui.horizontal(|ui| {
		if ui.button(tr("Choose…")).on_hover_text(tr("Pick where to write")).clicked() {
			d.browse = true;
		}
		if ui.add(egui::TextEdit::singleline(&mut d.path).desired_width(300.0)).changed() {
			d.follow_ending();
		}
	});
	ui.end_row();
	if d.kind == WriteAs::Database {
		ui.label(tr("Table"));
		ui.add(egui::TextEdit::singleline(&mut d.table)
			.hint_text(tr("e.g. Cases"))
			.desired_width(200.0));
		ui.end_row();
	}
	ui.label(tr("If it exists"));
	ui.horizontal(|ui| {
		ui.radio_value(&mut d.mode, "REPLACE", tr("Replace"));
		ui.radio_value(&mut d.mode, "APPEND", tr("Add records"));
		ui.radio_value(&mut d.mode, "", tr("Stop"));
	});
	ui.end_row();
	ui.label(tr("Variables"));
	ui.vertical(|ui| {
		ui.label(egui::RichText::new(tr(
			"none ticked = all; only selected records are written",
		))
		.small()
		.weak());
		checklist(ui, "write-vars", &mut d.vars, &vars.names(any));
	});
	ui.end_row();
}

/// Cox dialog: its terms below the grid.
pub(super) fn cox_terms(ui: &mut egui::Ui, d: &mut SurvD, vars: &Vars) {
	ui.add_space(4.0);
	ui.label(egui::RichText::new(tr("Predictors: tick one or more")).heading().size(15.0));
	terms(ui, "cox-terms", &mut d.terms, &mut d.references, vars, &d.time);
	ui.add_space(4.0);
	ui.horizontal(|ui| {
		ui.label(tr("Stratify by"));
		variable_combo(ui, "cox-strata", &mut d.strata, &vars.names(any), true);
	});
	ui.add_space(4.0);
	ui.label(tr("Extended terms (a term times a function of time)"))
	.on_hover_text(tr("For hazards that change over time: the term is multiplied by the function at each failure time. The function may use only the time variable."));
	let mut remove = None;
	for (i, (v, cat, f)) in d.extended.iter().enumerate() {
		ui.horizontal(|ui| {
			ui.label(if *cat {
				format!("({v}) × {f}")
			} else {
				format!("{v} × {f}")
			});
			if ui.small_button(tr("Remove")).clicked() {
				remove = Some(i);
			}
		});
	}
	if let Some(i) = remove {
		d.extended.remove(i);
	}
	ui.horizontal(|ui| {
		variable_combo(ui, "cox-ext-var", &mut d.ext_var, &vars.names(any), true);
		let hint = if d.time.is_empty() {
			"LN(time)".to_string()
		} else {
			format!("LN({})", d.time)
		};
		ui.add(egui::TextEdit::singleline(&mut d.ext_fn)
			.hint_text(hint)
			.desired_width(160.0));
		let ready = !d.ext_var.trim().is_empty() && !d.ext_fn.trim().is_empty();
		if ui.add_enabled(ready, egui::Button::new("Add")).clicked() {
			let cat = d.terms.iter().any(|(t, c)| *c && *t == d.ext_var);
			d.extended.push((
				d.ext_var.trim().to_string(),
				cat,
				d.ext_fn.trim().trim_matches(':').to_string(),
			));
			d.ext_fn.clear();
		}
	});
	ui.add_space(4.0);
	ui.horizontal(|ui| {
		weight_row(ui, "s-weight", &mut d.weight, vars);
	});
	if d.weight.is_empty() && d.extended.is_empty() {
		ui.checkbox(
			&mut d.checks,
			tr("Check the assumptions, and show what to use instead"),
		);
	}
}

/// Weight and complex sample design: without a PSU the weight counts
/// records (frequency weight); with a PSU it is the survey's sampling weight.
/// Weight and survey design, folded under "More options" until opened (or
/// already filled in): most analyses never need them.
pub(super) fn survey_rows(ui: &mut egui::Ui, id: &str, d: &mut SurveyD, vars: &Vars) {
	let key = egui::Id::unique(format!("{id}-more-options"));
	let filled = !d.weight.is_empty() || !d.psu.is_empty();
	let mut open = filled || ui.data(|m| m.get_temp::<bool>(key).unwrap_or(false));
	ui.label("");
	let arrow = if open { "▾" } else { "▸" };
	if ui.add_enabled(
		!filled,
		egui::Button::new(format!("{arrow} {}", tr("More options: weight, survey design")))
			.frame(false),
	)
	.clicked()
	{
		open = !open;
	}
	ui.data_mut(|m| m.insert_temp(key, open));
	ui.end_row();
	if !open {
		return;
	}
	ui.label(tr("Weight"));
	variable_combo(ui, &format!("{id}-weight"), &mut d.weight, &vars.names(numeric), true);
	ui.end_row();
	ui.label("");
	ui.label(egui::RichText::new(if d.psu.is_empty() {
		"a record counts this many times (e.g. a column of counts)"
	} else {
		"the survey's sampling weight"
	})
	.small()
	.weak());
	ui.end_row();
	ui.label(tr("PSU (cluster)"));
	variable_combo(ui, &format!("{id}-psu"), &mut d.psu, &vars.names(any), true);
	ui.end_row();
	ui.label("");
	ui.label(egui::RichText::new(tr(
		"complex sample: cluster or stratified surveys; leave empty otherwise",
	))
	.small()
	.weak());
	ui.end_row();
}

/// A weight picker for the models: frequency weights.
pub(super) fn weight_row(ui: &mut egui::Ui, id: &str, weight: &mut String, vars: &Vars) {
	ui.label(tr("Weight"));
	variable_combo(ui, id, weight, &vars.names(numeric), true);
	ui.end_row();
}
