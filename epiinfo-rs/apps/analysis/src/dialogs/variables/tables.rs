//! Dialogs for tables and for the shape of the data.

use super::*;

/// TABLE1: the summary table of a paper.
#[derive(Debug, Clone, Default)]
pub struct Table1 {
	pub(super) vars: Vec<String>,
	/// The numbers that look like codes: count each value, or not.
	pub(super) grouped: std::collections::BTreeMap<String, bool>,
	pub(super) by: String,
	pub(super) median: bool,
	pub(super) pvalue: bool,
}

impl CommandForm for Table1 {
	fn title(&self) -> &'static str {
		"Table 1"
	}

	fn command(&self, _known: &[String]) -> Result<String, String> {
		let Self { vars: chosen, grouped, by, median, pvalue } = self;
		if chosen.is_empty() {
			return Err(tr("Choose at least one variable").into());
		}
		let names = chosen
			.iter()
			.map(|v| {
				let name = q(v);
				if grouped.get(v) == Some(&true) {
					format!("({name})")
				} else {
					name
				}
			})
			.collect::<Vec<_>>();
		let mut c = format!("TABLE1 {}", names.join(" "));
		if !by.trim().is_empty() {
			c.push_str(&format!(" BY {}", q(by.trim())));
		}
		if *median {
			c.push_str(" STATISTIC=MEDIAN");
		}
		if *pvalue && !by.trim().is_empty() {
			c.push_str(" PVALUE");
		}
		Ok(c)
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { vars: chosen, grouped, by, median, pvalue } = self;
		ui.label(tr("Variables"));
		checklist(ui, "table1-vars", chosen, &vars.names(any));
		ui.end_row();
		code_boxes(ui, chosen, grouped, vars);
		ui.label(tr("Columns by"));
		variable_combo(ui, "table1-by", by, &vars.names(any), true);
		ui.end_row();
		ui.label("");
		ui.checkbox(median, tr("Median (IQR) for numbers, instead of mean (SD)"));
		ui.end_row();
		if !by.trim().is_empty() {
			ui.label("");
			ui.checkbox(pvalue, tr("p-value column"));
			ui.end_row();
		}
	}
}

/// Ask which chosen numbers are codes. They start ticked, as in R's gtsummary:
/// the mean of a code says nothing.
fn code_boxes(
	ui: &mut egui::Ui,
	chosen: &[String],
	grouped: &mut std::collections::BTreeMap<String, bool>,
	vars: &Vars,
) {
	grouped.retain(|v, _| chosen.contains(v) && vars.codes.contains_key(v));
	for name in chosen.iter().filter(|v| vars.codes.contains_key(*v)) {
		grouped.entry(name.clone()).or_insert(true);
	}
	if grouped.is_empty() {
		return;
	}
	ui.label("");
	ui.vertical(|ui| {
		ui.label(tr("Codes for groups? Ticked ones are counted, not averaged."));
		for name in chosen {
			let Some(on) = grouped.get_mut(name) else { continue };
			let values = vars.codes[name].join(", ");
			ui.checkbox(on, format!("{name} ({values})"));
		}
	});
	ui.end_row();
}

/// MATCH: matched pairs or sets.
#[derive(Debug, Clone, Default)]
pub struct Match {
	pub(super) exposure: String,
	pub(super) outcome: String,
	pub(super) set: String,
}

impl CommandForm for Match {
	fn title(&self) -> &'static str {
		"Match"
	}

	fn command(&self, _known: &[String]) -> Result<String, String> {
		let Self { exposure, outcome, set } = self;
		let exposure = need(exposure, "Choose the exposure")?;
		let outcome = need(outcome, "Choose the case/control variable")?;
		let set = need(set, "Choose the matched-set variable")?;
		Ok(format!("MATCH {} {} MATCHVAR = {}", q(&exposure), q(&outcome), q(&set)))
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { exposure, outcome, set } = self;
		ui.label(tr("Exposure (risk factor)"));
		variable_combo(ui, "match-exp", exposure, &vars.names(any), false);
		ui.end_row();
		ui.label(tr("Case or control"));
		variable_combo(ui, "match-out", outcome, &vars.names(any), false);
		ui.end_row();
		ui.label(tr("Matched set"));
		variable_combo(ui, "match-set", set, &vars.names(any), false);
		ui.end_row();
	}
}

/// RESHAPE LONG (columns → rows) or WIDE (rows → columns).
#[derive(Debug, Clone, Default)]
pub struct Reshape {
	pub(super) long: bool,
	pub(super) vars: Vec<String>,
	pub(super) names: String,
	pub(super) values: String,
	pub(super) value: String,
	pub(super) by: String,
	pub(super) id: String,
}

pub(super) fn value_column(chosen: &[String], vars: &Vars) -> &'static str {
	let number =
		|name: &String| vars.list.iter().any(|v| v.name == *name && v.kind == "number");
	if !chosen.is_empty() && chosen.iter().all(number) {
		"Column for the numbers"
	} else {
		"Column for the values"
	}
}

impl CommandForm for Reshape {
	fn title(&self) -> &'static str {
		"Reshape"
	}

	fn command(&self, _known: &[String]) -> Result<String, String> {
		let Self { long, vars: chosen, names, values, value, by, id } = self;
		let id = need(id, "Choose the ID that identifies each person or place")?;
		if *long {
			if chosen.len() < 2 {
				return Err(tr("Choose the columns to stack (at least two)").into());
			}
			let names = need(names, "Name the column for the old headings")?;
			let values = need(values, "Name the column for the values")?;
			let cols = names_list(chosen);
			Ok(format!(
				"RESHAPE LONG {cols} TO {} {} ID={}",
				q(&names),
				q(&values),
				q(&id)
			))
		} else {
			let value = need(value, "Choose the value to spread")?;
			let by = need(by, "Choose the column whose values become new columns")?;
			Ok(format!("RESHAPE WIDE {} BY {} ID={}", q(&value), q(&by), q(&id)))
		}
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { long, vars: chosen, names, values, value, by, id } = self;
		ui.label(tr("Direction"));
		ui.vertical(|ui| {
			ui.radio_value(long, true, tr("Columns to rows (long): Temp_D0 Temp_D3 … become one Temp column"));
			ui.radio_value(long, false, tr("Rows to columns (wide): one row per ID"));
		});
		ui.end_row();
		ui.label(tr("ID"));
		variable_combo(ui, "reshape-id", id, &vars.names(any), false);
		ui.end_row();
		if *long {
			ui.label(tr("Columns to stack"));
			checklist(ui, "reshape-vars", chosen, &vars.names(any));
			ui.end_row();
			ui.label(tr("Column for the old headings"));
			ui.text_edit_singleline(names);
			ui.end_row();
			ui.label(tr(value_column(chosen, vars)));
			ui.text_edit_singleline(values);
			ui.end_row();
		} else {
			ui.label(tr("Value"));
			variable_combo(ui, "reshape-value", value, &vars.names(any), false);
			ui.end_row();
			ui.label(tr("New columns from"));
			variable_combo(ui, "reshape-by", by, &vars.names(any), false);
			ui.end_row();
		}
	}
}
