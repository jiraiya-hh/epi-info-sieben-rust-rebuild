//! Dialogs that make, change and choose variables and records.

use super::*;

/// KEEP, DROP, HIDE, UNHIDE, UNDEFINE, DESCRIBE: a list of variables.
#[derive(Debug, Clone, Default)]
pub struct Pick {
	pub(super) command: &'static str,
	pub(super) all: bool,
	pub(super) vars: Vec<String>,
	pub(super) by: String,
}

impl CommandForm for Pick {
	fn title(&self) -> &'static str {
		crate::tree_name(self.command)
	}

	fn command(&self, _known: &[String]) -> Result<String, String> {
		if self.all {
			return Ok(match (self.command, self.by.trim()) {
				("DESCRIBE", by) if !by.is_empty() => {
					format!("DESCRIBE * BY {}", q(by))
				}
				(command, _) => format!("{command} *"),
			});
		}
		if self.vars.is_empty() {
			return Err(tr("Choose at least one variable").into());
		}
		let names = names_list(&self.vars);
		Ok(match (self.command, self.by.trim()) {
			("DESCRIBE", by) if !by.is_empty() => {
				format!("DESCRIBE {names} BY {}", q(by))
			}
			(command, _) => format!("{command} {names}"),
		})
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { command, all, vars: chosen, by } = self;
		let star = matches!(*command, "DESCRIBE" | "UNHIDE");
		if star {
			ui.label("");
			ui.checkbox(all, tr("All variables"));
			ui.end_row();
		}
		if !(star && *all) {
			ui.label(tr("Variables"));
			checklist(ui, "pick-vars", chosen, &vars.names(any));
			ui.end_row();
		}
		if *command == "DESCRIBE" {
			ui.label(tr("Grouped by"));
			variable_combo(ui, "describe-by", by, &vars.names(any), true);
			ui.end_row();
		}
		hint(ui, match *command {
			"KEEP" => "Only these variables stay; the others leave this analysis (the file is not changed).",
			"DROP" => "These variables leave this analysis (the file is not changed).",
			"HIDE" => "Still there, but left out of LIST * and other * output.",
			"UNDEFINE" => "Removes a variable made with DEFINE.",
			_ => "",
		});
	}
}

/// RENAME: a new name for one variable.
#[derive(Debug, Clone, Default)]
pub struct Rename {
	pub(super) from: String,
	pub(super) to: String,
}

impl CommandForm for Rename {
	fn title(&self) -> &'static str {
		"Rename variable"
	}

	fn command(&self, _known: &[String]) -> Result<String, String> {
		let Self { from, to } = self;
		let from = need(from, "Choose the variable to rename")?;
		let to = need(to, "Type the new name")?;
		Ok(format!("RENAME {} TO {}", q(&from), q(&to)))
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { from, to } = self;
		ui.label(tr("Variable"));
		variable_combo(ui, "rename-from", from, &vars.names(any), false);
		ui.end_row();
		ui.label(tr("New name"));
		ui.text_edit_singleline(to);
		ui.end_row();
	}
}

/// DEFINE: a new, empty variable.
#[derive(Debug, Clone, Default)]
pub struct Define {
	pub(super) name: String,
	pub(super) kind: usize,
}

impl CommandForm for Define {
	fn title(&self) -> &'static str {
		"Define"
	}

	fn command(&self, known: &[String]) -> Result<String, String> {
		let Self { name, kind } = self;
		let name = need(name, "Type a name for the new variable")?;
		exists(known, &name)?;
		Ok(format!("DEFINE {} {}", q(&name), KINDS[*kind].1))
	}

	fn ui(&mut self, ui: &mut egui::Ui, _vars: &Vars) {
		let Self { name, kind } = self;
		ui.label(tr("New variable"));
		ui.add(egui::TextEdit::singleline(name).hint_text("AgeGroup"));
		ui.end_row();
		kind_row(ui, kind);
		hint(ui, "Then use Assign or Recode to fill it in.");
	}
}

/// ASSIGN, with a DEFINE first when the target is new.
#[derive(Debug, Clone, Default)]
pub struct Assign {
	pub(super) target: String,
	pub(super) kind: usize,
	pub(super) expression: String,
	/// Round the result to this many decimals.
	pub(super) round: Option<u32>,
}

impl CommandForm for Assign {
	fn title(&self) -> &'static str {
		"Assign"
	}

	fn command(&self, known: &[String]) -> Result<String, String> {
		let Self { target, kind, expression, round } = self;
		let target = need(target, "Choose or type the variable to set")?;
		let expression = need(expression, "Type the calculation")?;
		let expression = match round {
			Some(places) => format!("ROUND({expression}, {places})"),
			None => expression,
		};
		let assign = format!("ASSIGN {} = {expression}", q(&target));
		Ok(if is_new(known, &target) {
			format!("DEFINE {} {}\n{assign}", q(&target), KINDS[*kind].1)
		} else {
			assign
		})
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { target, kind, expression, round } = self;
		ui.label(tr("Set"));
		variable_combo(ui, "assign-target", target, &vars.names(any), false);
		ui.end_row();
		ui.label("");
		ui.add(egui::TextEdit::singleline(target).hint_text(tr("or type a new name")));
		ui.end_row();
		if is_new(&names_of(vars), target) && !target.trim().is_empty() {
			kind_row(ui, kind);
		}
		ui.label(tr("To"));
		ui.add(egui::TextEdit::singleline(expression)
			.hint_text("Age * 12")
			.desired_width(280.0));
		ui.end_row();
		ui.label("");
		insert_variable(ui, expression, vars);
		ui.end_row();
		round_row(ui, round);
		hint(ui, "A calculation: + - * / ( ), or functions such as YEARS(DOB, VisitDate).");
	}
}

/// DELETE / UNDELETE: every record or those meeting a condition.
#[derive(Debug, Clone, Default)]
pub struct Delete {
	pub(super) undelete: bool,
	pub(super) all: bool,
	pub(super) condition: String,
}

impl CommandForm for Delete {
	fn title(&self) -> &'static str {
		if self.undelete {
			"Undelete Records"
		} else {
			"Delete Records"
		}
	}

	fn command(&self, _known: &[String]) -> Result<String, String> {
		let Self { undelete, all, condition } = self;
		let word = if *undelete { "UNDELETE" } else { "DELETE" };
		if *all {
			return Ok(format!("{word} *"));
		}
		let condition = need(condition, "Type which records, e.g. Age < 0")?;
		Ok(format!("{word} {condition}"))
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { undelete, all, condition } = self;
		ui.label("");
		ui.checkbox(all, tr("All records"));
		ui.end_row();
		if !*all {
			ui.label(tr("Records where"));
			ui.add(egui::TextEdit::singleline(condition)
				.hint_text("Age < 0")
				.desired_width(280.0));
			ui.end_row();
			ui.label("");
			insert_variable(ui, condition, vars);
			ui.end_row();
		}
		hint(
			ui,
			if *undelete {
				"Brings back records marked as deleted."
			} else {
				"Marks records as deleted: they are left out, and Undelete brings them back."
			},
		);
	}
}

/// Read a text column as numbers, into a new variable or in place of the
/// old one. Dates have their own dialog, Clean dates.
#[derive(Debug, Clone, Default)]
pub struct ChangeType {
	pub(super) source: String,
	pub(super) result: String,
	pub(super) replace: bool,
}

impl CommandForm for ChangeType {
	fn title(&self) -> &'static str {
		CHANGE_TYPE
	}

	fn command(&self, known: &[String]) -> Result<String, String> {
		let Self { source, result, replace } = self;
		let source = need(source, "Choose the variable to change")?;
		let new = if *replace {
			format!("{}_new", source.trim())
		} else {
			let r = need(result, "Type a name for the new variable")?;
			exists(known, &r)?;
			r
		};
		let (new, src) = (q(&new), q(&source));
		let mut c = format!("DEFINE {new} NUMERIC\nASSIGN {new} = TXTTONUM({src})");
		if *replace {
			c.push_str(&format!("\nDROP {src}\nRENAME {new} TO {src}"));
		}
		Ok(c)
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { source, result, replace } = self;
		ui.label(tr("Text to read as numbers"));
		variable_combo(ui, "change-source", source, &vars.names(any), false);
		ui.end_row();
		ui.label("");
		ui.checkbox(replace, tr("Replace the old variable (same name)"));
		ui.end_row();
		if !*replace {
			ui.label(tr("New variable"));
			ui.text_edit_singleline(result);
			ui.end_row();
		}
		preview_change(ui, vars, source);
		hint(ui, "Values that cannot be read (such as - or Not done) become missing.");
		hint(ui, "For dates, use Clean → Clean dates.");
	}
}

/// RECODE: a name for each value, or ranges into groups.
#[derive(Debug, Clone, Default)]
pub struct Recode {
	pub(super) source: String,
	pub(super) result: String,
	pub(super) rows: Vec<[String; 3]>,
	pub(super) other: String,
	/// The name last proposed, so that a typed one is left alone.
	pub(super) proposed: String,
	/// One for each value; empty when the variable needs ranges.
	pub(super) names: Vec<ValueName>,
}

impl CommandForm for Recode {
	fn title(&self) -> &'static str {
		"Recode"
	}

	fn command(&self, _known: &[String]) -> Result<String, String> {
		let Self { source, result, rows, other, names, .. } = self;
		let source = need(source, "Choose a variable")?;
		let result = need(result, "Type a name for the new variable")?;
		if !names.is_empty() {
			let (rules, text) = name_rules(names)?;
			return Ok(recode_command(&source, &result, &rules, text));
		}
		let mut lines = Vec::new();
		let mut text = false;
		for [from, to, value] in rows {
			let (from, to, value) = (from.trim(), to.trim(), value.trim());
			if from.is_empty() && to.is_empty() && value.is_empty() {
				continue;
			}
			if value.is_empty() || (from.is_empty() && to.is_empty()) {
				return Err(tr(
					"Each row needs a range (or one value) and its new value",
				)
				.into());
			}
			let word = |x: &str| !x.is_empty() && x.parse::<f64>().is_err();
			let range = if from == to || word(from) || word(to) {
				// one value: the same in both boxes, or a word such as M
				recode_value(if from.is_empty() { to } else { from })
			} else {
				format!(
					"{} - {}",
					recode_bound(from, "LOVALUE"),
					recode_bound(to, "HIVALUE")
				)
			};
			let value = recode_value(value);
			text |= value.starts_with('"');
			lines.push(format!("  {range} = {value}"));
		}
		if lines.is_empty() {
			return Err(tr("Fill in at least one row").into());
		}
		if !other.trim().is_empty() {
			let value = recode_value(other.trim());
			text |= value.starts_with('"');
			lines.push(format!("  ELSE = {value}"));
		}
		Ok(recode_command(&source, &result, &lines.join("\n"), text))
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let before = self.source.clone();
		ui.label(tr("Variable"));
		variable_combo(ui, "recode-source", &mut self.source, &vars.names(any), false);
		ui.end_row();
		let chosen = self.source != before;
		if chosen {
			self.change_source(vars);
		}
		// what to ask next depends on the variable
		if self.source.is_empty() {
			return;
		}
		if self.names.is_empty() {
			self.ranges(ui);
		} else {
			self.name_values(ui, chosen);
		}
		if self.command(&[]).is_ok_and(|c| c.contains(" ORDER=ON")) {
			hint(ui, "Tables and graphs keep this order.");
		}
		ui.label(tr("New variable"));
		ui.text_edit_singleline(&mut self.result);
		ui.end_row();
	}
}

fn recode_command(source: &str, result: &str, rules: &str, text: bool) -> String {
	let order = if text { " ORDER=ON" } else { "" };
	format!("RECODE {} TO {}{order}\n{rules}\nEND", q(source), q(result))
}

/// One value of the variable, and the name typed for it.
#[derive(Debug, Clone)]
pub(super) struct ValueName {
	value: String,
	/// The value as RECODE reads it: 1, "M" or (+).
	literal: String,
	pub(super) name: String,
}

fn quote_value(value: &str) -> String {
	format!("\"{}\"", value.replace('"', "\"\""))
}

/// One line of RECODE for each value. A value without a name keeps its own, so
/// that none turns into missing. The new variable holds numbers only when every
/// name is a number.
fn name_rules(names: &[ValueName]) -> Result<(String, bool), String> {
	if names.iter().all(|row| row.name.trim().is_empty()) {
		return Err(tr("Type at least one name.").into());
	}
	let values = names
		.iter()
		.map(|row| {
			let name = row.name.trim();
			if name.is_empty() {
				row.value.as_str()
			} else {
				name
			}
		})
		.collect::<Vec<_>>();
	let numbers = values
		.iter()
		.map(|v| v.parse::<f64>().ok().filter(|x| x.is_finite()))
		.collect::<Option<Vec<_>>>();
	let mut rules = Vec::new();
	for (i, row) in names.iter().enumerate() {
		if row.value.contains(['\r', '\n']) || values[i].contains(['\r', '\n']) {
			return Err(tr("Recode needs each value on one line.").into());
		}
		let value = match &numbers {
			Some(v) => v[i].to_string(),
			None => quote_value(values[i]),
		};
		rules.push(format!("  {} = {value}", row.literal));
	}
	Ok((rules.join("\n"), numbers.is_none()))
}

impl Recode {
	pub(super) fn change_source(&mut self, vars: &Vars) {
		self.rows = vec![Default::default(); 2];
		self.other.clear();
		self.names.clear();
		let kind = vars.list.iter().find(|v| v.name == self.source).map(|v| v.kind);
		if let Some(values) = vars.recode.get(&self.source) {
			for value in values {
				let literal = match kind {
					Some("number") => value.clone(),
					Some("yes/no") if value == "Yes" => "(+)".into(),
					Some("yes/no") => "(-)".into(),
					_ => quote_value(value),
				};
				self.names.push(ValueName {
					value: value.clone(),
					literal,
					name: String::new(),
				});
			}
		}
		let ending = if self.names.is_empty() { "Group" } else { "Name" };
		propose(&mut self.result, &mut self.proposed, &self.source, ending);
	}

	/// A name for each value; a long list scrolls. `chosen`: the variable was
	/// chosen just now, so the first name can be typed at once.
	fn name_values(&mut self, ui: &mut egui::Ui, chosen: bool) {
		ui.label(tr("Name each value"));
		ui.vertical(|ui| {
			ui.set_width(300.0);
			if self.names.len() <= 8 {
				return self.name_boxes(ui, chosen);
			}
			let scroll = egui::ScrollArea::vertical().id_salt("recode-names");
			scroll.min_scrolled_height(260.0).max_height(260.0).show(ui, |ui| {
				ui.vertical(|ui| self.name_boxes(ui, chosen));
			});
		});
		ui.end_row();
		hint(ui, "Leave a box empty to keep its value. Use the same name twice to join values.");
	}

	fn name_boxes(&mut self, ui: &mut egui::Ui, chosen: bool) {
		egui::Grid::new("value-names").min_col_width(0.0).show(ui, |ui| {
			for (i, row) in self.names.iter_mut().enumerate() {
				ui.label(&row.value);
				ui.label("=");
				let name = egui::TextEdit::singleline(&mut row.name)
					.hint_text(row.value.as_str())
					.min_size(egui::vec2(160.0, 0.0));
				let name = ui.add(name);
				if chosen && i == 0 {
					name.request_focus();
				}
				ui.end_row();
			}
		});
	}

	fn ranges(&mut self, ui: &mut egui::Ui) {
		let Self { rows, other, .. } = self;
		ui.label(tr("From – to = new value"));
		ui.vertical(|ui| {
			for (k, [from, to, value]) in rows.iter_mut().enumerate() {
				ui.push_id(k, |ui| recode_row(ui, from, to, value));
			}
			if ui.small_button(tr("+ Row")).clicked() {
				rows.push(Default::default());
			}
		});
		ui.end_row();
		ui.label(tr("Everything else"));
		ui.add(egui::TextEdit::singleline(other)
			.hint_text(tr("(leave empty: missing)"))
			.desired_width(110.0));
		ui.end_row();
		hint(ui, "Leave 'lowest' or 'highest' empty for no limit; the same number in both, or a word such as M, recodes just that value.");
	}
}

/// IF condition THEN ASSIGN … [ELSE ASSIGN …] END, one variable.
#[derive(Debug, Clone, Default)]
pub struct If {
	pub(super) condition: String,
	pub(super) target: String,
	pub(super) then: String,
	pub(super) otherwise: String,
}

impl CommandForm for If {
	fn title(&self) -> &'static str {
		"If"
	}

	fn command(&self, known: &[String]) -> Result<String, String> {
		let Self { condition, target, then, otherwise } = self;
		let condition = need(condition, "Type the condition, e.g. Age >= 15")?;
		let target = need(target, "Choose or type the variable to set")?;
		let then = need(then, "Type the value when true")?;
		let (a, b) = (recode_value(&then), recode_value(otherwise.trim()));
		let mut c = String::new();
		if is_new(known, &target) {
			let kind = if [&a, &b]
				.iter()
				.all(|v| v.is_empty() || v.parse::<f64>().is_ok())
			{
				"NUMERIC"
			} else if [&a, &b]
				.iter()
				.all(|v| v.is_empty() || matches!(v.as_str(), "(+)" | "(-)"))
			{
				"YN"
			} else {
				"TEXTINPUT"
			};
			c.push_str(&format!("DEFINE {} {kind}\n", q(&target)));
		}
		c.push_str(&format!("IF {condition} THEN\n  ASSIGN {t} = {a}\n", t = q(&target)));
		if !otherwise.trim().is_empty() {
			c.push_str(&format!("ELSE\n  ASSIGN {t} = {b}\n", t = q(&target)));
		}
		c.push_str("END");
		Ok(c)
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { condition, target, then, otherwise } = self;
		ui.label(tr("If"));
		ui.add(egui::TextEdit::singleline(condition)
			.hint_text("Age >= 15")
			.desired_width(280.0));
		ui.end_row();
		ui.label("");
		insert_variable(ui, condition, vars);
		ui.end_row();
		ui.label(tr("Set"));
		variable_combo(ui, "if-target", target, &vars.names(any), false);
		ui.end_row();
		ui.label("");
		ui.add(egui::TextEdit::singleline(target).hint_text(tr("or type a new name")));
		ui.end_row();
		ui.label(tr("To"));
		ui.add(egui::TextEdit::singleline(then).hint_text("Adult").desired_width(160.0));
		ui.end_row();
		ui.label(tr("Otherwise"));
		ui.add(egui::TextEdit::singleline(otherwise)
			.hint_text(tr("(leave empty: unchanged)"))
			.desired_width(220.0));
		ui.end_row();
		hint(ui, "A record with a missing value does not meet the condition, so it goes to Otherwise (as in Epi Info 7).");
		hint(ui, "For more than one command inside IF, edit the program after Insert.");
	}
}

/// CLEANAGE: ages written as text, as one number.
#[derive(Debug, Clone, Default)]
pub struct CleanAge {
	pub(super) source: String,
	pub(super) result: String,
	/// The name proposed for `result`, replaced while nobody has typed one.
	pub(super) proposed: String,
	pub(super) months: bool,
}

impl CommandForm for CleanAge {
	fn title(&self) -> &'static str {
		"Clean ages"
	}

	fn command(&self, known: &[String]) -> Result<String, String> {
		let Self { source, result, months, .. } = self;
		let source = need(source, "Choose the age variable")?;
		let result = need(result, "Type a name for the new variable")?;
		exists(known, &result)?;
		let unit = if *months { " MONTHS" } else { "" };
		Ok(format!("CLEANAGE {} TO {}{unit}", q(&source), q(&result)))
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { source, result, proposed, months } = self;
		ui.label(tr("Age as written"));
		variable_combo(ui, "age-source", source, &vars.names(any), false);
		ui.end_row();
		ui.label(tr("New variable"));
		propose(result, proposed, source, if *months { "Months" } else { "Years" });
		ui.text_edit_singleline(result);
		ui.end_row();
		ui.label(tr("Give age in"));
		ui.horizontal(|ui| {
			ui.radio_value(months, false, tr("years"));
			ui.radio_value(months, true, tr("months"));
		});
		ui.end_row();
		hint(ui, "Reads 32, 8 MONTH, 1yr 3months, 18/12, Miezi 8, ၈ လ. Unclear values (1/3 MONTH, adult) become missing and are listed.");
	}
}

/// One line of Recode: lowest – highest = new value.
fn recode_row(ui: &mut egui::Ui, from: &mut String, to: &mut String, value: &mut String) {
	let cell = |ui: &mut egui::Ui, text: &mut String, hint: &str, width| {
		ui.add(egui::TextEdit::singleline(text).hint_text(hint).desired_width(width));
	};
	ui.horizontal(|ui| {
		cell(ui, from, tr("lowest"), 70.0);
		ui.label("–");
		cell(ui, to, tr("highest"), 70.0);
		ui.label("=");
		cell(ui, value, "\"Child\"", 110.0);
	});
}

/// A RECODE bound: a number as is, empty → LOVALUE/HIVALUE.
fn recode_bound(s: &str, open: &str) -> String {
	if s.is_empty() {
		open.to_string()
	} else {
		recode_value(s)
	}
}

/// A RECODE value: numbers and quoted text as typed, other words quoted.
fn recode_value(s: &str) -> String {
	if s.parse::<f64>().is_ok() || s.starts_with('"') || matches!(s, "(+)" | "(-)" | "(.)") {
		s.to_string()
	} else {
		format!("\"{}\"", s.replace('"', ""))
	}
}

fn kind_row(ui: &mut egui::Ui, kind: &mut usize) {
	ui.label(tr("Type"));
	ui.horizontal(|ui| {
		for (k, (label, _)) in KINDS.iter().enumerate() {
			ui.radio_value(kind, k, tr(label));
		}
	});
	ui.end_row();
}

/// "Round the result", off until ticked, then the decimal places.
fn round_row(ui: &mut egui::Ui, round: &mut Option<u32>) {
	ui.label("");
	ui.horizontal(|ui| {
		let mut on = round.is_some();
		if ui.checkbox(&mut on, tr("Round the result")).changed() {
			*round = on.then_some(1);
		}
		if let Some(places) = round {
			ui.label(tr("Decimal places"));
			ui.add(egui::DragValue::new(places).range(0..=15));
		}
	});
	ui.end_row();
}

fn add_word(text: &mut String, word: &str) {
	if !text.is_empty() && !text.ends_with(' ') {
		text.push(' ');
	}
	text.push_str(word);
}

/// "Insert a variable ▾": adds the chosen name at the end of `text`.
fn insert_variable(ui: &mut egui::Ui, text: &mut String, vars: &Vars) {
	ui.menu_button(tr("Insert a variable"), |ui| {
		egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
			for v in vars.names(any) {
				if ui.button(v.label(ui)).clicked() {
					add_word(text, &q(&v.name));
					ui.close();
				}
			}
		});
	});
}

/// How the first values would read ("12.5 → 12.5"), and which would become
/// missing.
fn preview_change(ui: &mut egui::Ui, vars: &Vars, source: &str) {
	let values = vars.values_of(source.trim());
	if values.is_empty() {
		return;
	}
	ui.label(tr("First values"));
	ui.vertical(|ui| {
		for v in values.iter().take(6) {
			let read = match v.trim().parse::<f64>() {
				Ok(number) => number.to_string(),
				Err(_) => tr("missing").to_string(),
			};
			ui.label(egui::RichText::new(format!("{v}  →  {read}"))
				.monospace()
				.small());
		}
	});
	ui.end_row();
}
