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
}

impl CommandForm for Assign {
	fn title(&self) -> &'static str {
		"Assign"
	}

	fn command(&self, known: &[String]) -> Result<String, String> {
		let Self { target, kind, expression } = self;
		let target = need(target, "Choose or type the variable to set")?;
		let expression = need(expression, "Type the calculation")?;
		let assign = format!("ASSIGN {} = {expression}", q(&target));
		Ok(if is_new(known, &target) {
			format!("DEFINE {} {}\n{assign}", q(&target), KINDS[*kind].1)
		} else {
			assign
		})
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { target, kind, expression } = self;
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
		hint(ui, "A calculation: + - * / ( ), or functions such as ROUND(Weight, 1), YEARS(DOB, VisitDate).");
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

/// Read a text column as dates or numbers, into a new variable or
/// in place of the old one.
#[derive(Debug, Clone, Default)]
pub struct ChangeType {
	pub(super) source: String,
	pub(super) to_number: bool,
	pub(super) result: String,
	pub(super) replace: bool,
	pub(super) serials: bool,
}

impl CommandForm for ChangeType {
	fn title(&self) -> &'static str {
		CHANGE_TYPE
	}

	fn command(&self, known: &[String]) -> Result<String, String> {
		let Self { source, to_number, result, replace, serials } = self;
		let source = need(source, "Choose the variable to change")?;
		let (kind, function) = if *to_number {
			("NUMERIC", "TXTTONUM")
		} else {
			("DATEFORMAT", "TXTTODATE")
		};
		let new = if *replace {
			format!("{}_new", source.trim())
		} else {
			let r = need(result, "Type a name for the new variable")?;
			exists(known, &r)?;
			r
		};
		let mut c = format!(
			"DEFINE {new} {kind}\nASSIGN {new} = {function}({src})",
			new = q(&new),
			src = q(&source)
		);
		if *serials && !*to_number {
			// Excel day numbers (45514) mixed in with typed dates
			c.push_str(&format!(
				"\nIF {new} = (.) THEN\n  ASSIGN {new} = EXCELDATE(TXTTONUM({src}))\nEND",
				new = q(&new),
				src = q(&source)
			));
		}
		if *replace {
			c.push_str(&format!(
				"\nDROP {src}\nRENAME {new} TO {src}",
				src = q(&source),
				new = q(&new)
			));
		}
		Ok(c)
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { source, to_number, result, replace, serials } = self;
		*serials = has_serials(vars, source);
		ui.label(tr("Variable"));
		variable_combo(ui, "change-source", source, &vars.names(any), false);
		ui.end_row();
		ui.label(tr("Read it as"));
		ui.horizontal(|ui| {
			ui.radio_value(to_number, false, tr("Date"));
			ui.radio_value(to_number, true, tr("Number"));
		});
		ui.end_row();
		ui.label("");
		ui.checkbox(replace, tr("Replace the old variable (same name)"));
		ui.end_row();
		if !*replace {
			ui.label(tr("New variable"));
			ui.text_edit_singleline(result);
			ui.end_row();
		}
		preview_change(ui, vars, source, *to_number);
		hint(ui, "Values that cannot be read (such as - or Not done) become missing.");
	}
}

/// RECODE: ranges or single values into groups.
#[derive(Debug, Clone, Default)]
pub struct Recode {
	pub(super) source: String,
	pub(super) result: String,
	pub(super) rows: Vec<[String; 3]>,
	pub(super) other: String,
}

impl CommandForm for Recode {
	fn title(&self) -> &'static str {
		"Recode"
	}

	fn command(&self, _known: &[String]) -> Result<String, String> {
		let Self { source, result, rows, other } = self;
		let source = need(source, "Choose the variable to group")?;
		let result = need(result, "Type a name for the new variable")?;
		let mut lines = Vec::new();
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
			lines.push(format!("  {range} = {}", recode_value(value)));
		}
		if lines.is_empty() {
			return Err(tr("Fill in at least one row").into());
		}
		if !other.trim().is_empty() {
			lines.push(format!("  ELSE = {}", recode_value(other.trim())));
		}
		Ok(format!("RECODE {} TO {}\n{}\nEND", q(&source), q(&result), lines.join("\n")))
	}

	fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		let Self { source, result, rows, other } = self;
		ui.label(tr("Group"));
		variable_combo(ui, "recode-source", source, &vars.names(any), false);
		ui.end_row();
		ui.label(tr("Into new variable"));
		ui.add(egui::TextEdit::singleline(result).hint_text("AgeGroup"));
		ui.end_row();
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

/// Whether the shown values include Excel day numbers (45514 is 2024-08-11).
fn has_serials(vars: &Vars, source: &str) -> bool {
	vars.values_of(source.trim())
		.iter()
		.any(|v| v.trim().parse::<f64>().is_ok_and(|n| (10_000.0..80_000.0).contains(&n)))
}

/// How the first values would read: "18-Dec-17 → 2017-12-18", and which
/// would become missing.
fn preview_change(ui: &mut egui::Ui, vars: &Vars, source: &str, to_number: bool) {
	let values = vars.values_of(source.trim());
	if values.is_empty() {
		return;
	}
	ui.label(tr("First values"));
	ui.vertical(|ui| {
		for v in values.iter().take(6) {
			let number = v.trim().parse::<f64>().ok();
			let read = if to_number {
				number.map(|n| n.to_string())
			} else {
				epi_data::DateOrder::DayMonthYear
					.read(v.split(' ').next().unwrap_or_default())
					.or_else(|| epi_data::DateTime::parse(v).map(|t| t.date()))
					.or_else(|| {
						number.filter(|n| (10_000.0..80_000.0).contains(n))
							.map(|n| epi_data::Date {
								days: (n.floor() - 25_569.0) as i32,
							})
					})
					// written as Display shows dates elsewhere
					.map(|d| epi_ui::fonts::date_order(ui.ctx()).write(d))
			};
			let text = match read {
				Some(r) => format!("{v}  →  {r}"),
				None => format!("{v}  →  {}", tr("missing")),
			};
			ui.label(egui::RichText::new(text).monospace().small());
		}
	});
	ui.end_row();
}
