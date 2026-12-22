//! Dialogs for the Variables, Data and Output commands that used to drop a
//! template into the program: pick from lists, type only names and values.
//! Each writes the same command a user would type (Epi Info 7's way: the
//! program shows what ran).

use super::{any, checklist, egui, q, tr, variable_combo, Vars};

/// The new-variable types DEFINE knows, as shown and as written.
pub const KINDS: [(&str, &str); 4] = [
	("Number", "NUMERIC"),
	("Text", "TEXTINPUT"),
	("Date", "DATEFORMAT"),
	("Yes/No", "YN"),
];

#[derive(Debug, Clone)]
pub enum VarDialog {
	/// KEEP, DROP, HIDE, UNHIDE, UNDEFINE, DESCRIBE: a list of variables.
	Pick { command: &'static str, all: bool, vars: Vec<String>, by: String },
	Rename { from: String, to: String },
	Define { name: String, kind: usize },
	/// ASSIGN, with a DEFINE first when the target is new.
	Assign { target: String, kind: usize, expression: String },
	/// DELETE / UNDELETE: every record or those meeting a condition.
	Delete { undelete: bool, all: bool, condition: String },
	/// Read a text column as dates or numbers, into a new variable or
	/// in place of the old one.
	ChangeType { source: String, to_number: bool, result: String, replace: bool, serials: bool },
	Recode { source: String, result: String, rows: Vec<[String; 3]>, other: String },
	Table1 { vars: Vec<String>, by: String, median: bool, pvalue: bool },
	Match { exposure: String, outcome: String, set: String },
	CleanAge { source: String, result: String, months: bool },
	/// IF condition THEN ASSIGN … [ELSE ASSIGN …] END, one variable.
	If { condition: String, target: String, then: String, otherwise: String },
	/// RESHAPE LONG (columns → rows) or WIDE (rows → columns).
	Reshape { long: bool, vars: Vec<String>, names: String, values: String, value: String, by: String, id: String },
	MapAreas { area: String, file: String, key: String, browse: bool },
	MapPoints { lat: String, lon: String, group: String },
	Nearest { lat: String, lon: String, file: String, distance: String, place: String, field: String, browse: bool },
	Clusters { lat: String, lon: String, date: String, result: String, km: String, days: String, least: String },
}

fn pick(command: &'static str) -> VarDialog {
	VarDialog::Pick { command, all: false, vars: Vec::new(), by: String::new() }
}

impl VarDialog {
	pub(super) fn for_command(label: &str) -> Option<Self> {
		Some(match label {
			"KEEP" => pick("KEEP"),
			"DROP" => pick("DROP"),
			"HIDE" => pick("HIDE"),
			"UNHIDE" => pick("UNHIDE"),
			"UNDEFINE" => pick("UNDEFINE"),
			"DESCRIBE" => VarDialog::Pick { command: "DESCRIBE", all: true, vars: Vec::new(), by: String::new() },
			"RENAME" => Self::Rename { from: String::new(), to: String::new() },
			"DEFINE" => Self::Define { name: String::new(), kind: 0 },
			"ASSIGN" => Self::Assign { target: String::new(), kind: 0, expression: String::new() },
			"DELETE" => Self::Delete { undelete: false, all: false, condition: String::new() },
			"UNDELETE" => Self::Delete { undelete: true, all: true, condition: String::new() },
			CHANGE_TYPE => Self::ChangeType {
				source: String::new(),
				to_number: false,
				result: String::new(),
				replace: true,
				serials: false,
			},
			"RECODE" => Self::Recode {
				source: String::new(),
				result: String::new(),
				rows: vec![Default::default(), Default::default()],
				other: String::new(),
			},
			"TABLE1" => Self::Table1 { vars: Vec::new(), by: String::new(), median: false, pvalue: true },
			"MATCH" => Self::Match { exposure: String::new(), outcome: String::new(), set: String::new() },
			"CLEANAGE" => Self::CleanAge { source: String::new(), result: String::new(), months: false },
			"IF" => Self::If { condition: String::new(), target: String::new(), then: String::new(), otherwise: String::new() },
			"RESHAPE" => Self::Reshape {
				long: true,
				vars: Vec::new(),
				names: "Visit".into(),
				values: "Value".into(),
				value: String::new(),
				by: String::new(),
				id: String::new(),
			},
			"MAP (areas)" => Self::MapAreas { area: String::new(), file: String::new(), key: String::new(), browse: false },
			"MAP (points)" => Self::MapPoints { lat: String::new(), lon: String::new(), group: String::new() },
			"NEAREST" => Self::Nearest {
				lat: String::new(),
				lon: String::new(),
				file: String::new(),
				distance: "DistKm".into(),
				place: "NearestFacility".into(),
				field: String::new(),
				browse: false,
			},
			"CLUSTERS" => Self::Clusters {
				lat: String::new(),
				lon: String::new(),
				date: String::new(),
				result: "ClusterID".into(),
				km: "1".into(),
				days: "14".into(),
				least: String::new(),
			},
			_ => return None,
		})
	}

	pub(super) fn title(&self) -> &'static str {
		match self {
			Self::Pick { command, .. } => super::super::tree_name(command),
			Self::Rename { .. } => "Rename variable",
			Self::Define { .. } => "Define",
			Self::Assign { .. } => "Assign",
			Self::Delete { undelete: false, .. } => "Delete Records",
			Self::Delete { undelete: true, .. } => "Undelete Records",
			Self::ChangeType { .. } => CHANGE_TYPE,
			Self::Recode { .. } => "Recode",
			Self::Table1 { .. } => "Table 1",
			Self::Match { .. } => "Match",
			Self::CleanAge { .. } => "Clean ages",
			Self::If { .. } => "If",
			Self::Reshape { .. } => "Reshape",
			Self::MapAreas { .. } => "Map (Areas)",
			Self::MapPoints { .. } => "Map (Points)",
			Self::Nearest { .. } => "Nearest",
			Self::Clusters { .. } => "Space-time clusters",
		}
	}

	pub(super) fn command(&self, known: &[String]) -> Result<String, String> {
		let need = |s: &str, what: &str| {
			if s.trim().is_empty() { Err(tr(what).to_string()) } else { Ok(s.trim().to_string()) }
		};
		match self {
			Self::Pick { command, all: true, by, .. } => Ok(match (*command, by.trim()) {
				("DESCRIBE", by) if !by.is_empty() => format!("DESCRIBE * BY {}", q(by)),
				(c, _) => format!("{c} *"),
			}),
			Self::Pick { vars: chosen, .. } if chosen.is_empty() => Err(tr("Choose at least one variable").into()),
			Self::Pick { command, vars: chosen, by, .. } => {
				let names = chosen.iter().map(|n| q(n)).collect::<Vec<_>>().join(" ");
				Ok(match by.trim() {
					b if *command == "DESCRIBE" && !b.is_empty() => format!("DESCRIBE {names} BY {}", q(b)),
					_ => format!("{command} {names}"),
				})
			}
			Self::Rename { from, to } => {
				let from = need(from, "Choose the variable to rename")?;
				let to = need(to, "Type the new name")?;
				Ok(format!("RENAME {} TO {}", q(&from), q(&to)))
			}
			Self::Define { name, kind } => {
				let name = need(name, "Type a name for the new variable")?;
				exists(known, &name)?;
				Ok(format!("DEFINE {} {}", q(&name), KINDS[*kind].1))
			}
			Self::Assign { target, kind, expression } => {
				let target = need(target, "Choose or type the variable to set")?;
				let expression = need(expression, "Type the calculation")?;
				let assign = format!("ASSIGN {} = {expression}", q(&target));
				Ok(if is_new(known, &target) {
					format!("DEFINE {} {}\n{assign}", q(&target), KINDS[*kind].1)
				} else {
					assign
				})
			}
			Self::Delete { undelete, all, condition } => {
				let word = if *undelete { "UNDELETE" } else { "DELETE" };
				if *all {
					return Ok(format!("{word} *"));
				}
				let condition = need(condition, "Type which records, e.g. Age < 0")?;
				Ok(format!("{word} {condition}"))
			}
			Self::ChangeType { source, to_number, result, replace, serials } => {
				let source = need(source, "Choose the variable to change")?;
				let (kind, function) = if *to_number { ("NUMERIC", "TXTTONUM") } else { ("DATEFORMAT", "TXTTODATE") };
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
					c.push_str(&format!("\nDROP {src}\nRENAME {new} TO {src}", src = q(&source), new = q(&new)));
				}
				Ok(c)
			}
			Self::Recode { source, result, rows, other } => {
				let source = need(source, "Choose the variable to group")?;
				let result = need(result, "Type a name for the new variable")?;
				let mut lines = Vec::new();
				for [from, to, value] in rows {
					let (from, to, value) = (from.trim(), to.trim(), value.trim());
					if from.is_empty() && to.is_empty() && value.is_empty() {
						continue;
					}
					if value.is_empty() || (from.is_empty() && to.is_empty()) {
						return Err(tr("Each row needs a range (or one value) and its new value").into());
					}
					let word = |x: &str| !x.is_empty() && x.parse::<f64>().is_err();
					let range = if from == to || word(from) || word(to) {
						// one value: the same in both boxes, or a word such as M
						recode_value(if from.is_empty() { to } else { from })
					} else {
						format!("{} - {}", recode_bound(from, "LOVALUE"), recode_bound(to, "HIVALUE"))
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
			Self::Table1 { vars: chosen, by, median, pvalue } => {
				if chosen.is_empty() {
					return Err(tr("Choose at least one variable").into());
				}
				let mut c = format!("TABLE1 {}", chosen.iter().map(|n| q(n)).collect::<Vec<_>>().join(" "));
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
			Self::Match { exposure, outcome, set } => {
				let exposure = need(exposure, "Choose the exposure")?;
				let outcome = need(outcome, "Choose the case/control variable")?;
				let set = need(set, "Choose the matched-set variable")?;
				Ok(format!("MATCH {} {} MATCHVAR = {}", q(&exposure), q(&outcome), q(&set)))
			}
			Self::CleanAge { source, result, months } => {
				let source = need(source, "Choose the age variable")?;
				let result = need(result, "Type a name for the new variable")?;
				exists(known, &result)?;
				let unit = if *months { " MONTHS" } else { "" };
				Ok(format!("CLEANAGE {} TO {}{unit}", q(&source), q(&result)))
			}
			Self::If { condition, target, then, otherwise } => {
				let condition = need(condition, "Type the condition, e.g. Age >= 15")?;
				let target = need(target, "Choose or type the variable to set")?;
				let then = need(then, "Type the value when true")?;
				let (a, b) = (recode_value(&then), recode_value(otherwise.trim()));
				let mut c = String::new();
				if is_new(known, &target) {
					let kind = if [&a, &b].iter().all(|v| v.is_empty() || v.parse::<f64>().is_ok()) {
						"NUMERIC"
					} else if [&a, &b].iter().all(|v| v.is_empty() || matches!(v.as_str(), "(+)" | "(-)")) {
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
			Self::Reshape { long, vars: chosen, names, values, value, by, id } => {
				let id = need(id, "Choose the ID that identifies each person or place")?;
				if *long {
					if chosen.len() < 2 {
						return Err(tr("Choose the columns to stack (at least two)").into());
					}
					let names = need(names, "Type a name for the new label column")?;
					let values = need(values, "Type a name for the new value column")?;
					let cols = chosen.iter().map(|n| q(n)).collect::<Vec<_>>().join(" ");
					Ok(format!("RESHAPE LONG {cols} TO {} {} ID={}", q(&names), q(&values), q(&id)))
				} else {
					let value = need(value, "Choose the value to spread")?;
					let by = need(by, "Choose the column whose values become new columns")?;
					Ok(format!("RESHAPE WIDE {} BY {} ID={}", q(&value), q(&by), q(&id)))
				}
			}
			Self::MapAreas { area, file, key, .. } => {
				let area = need(area, "Choose the area variable (district, ward…)")?;
				let file = need(file, "Choose the boundary file")?;
				let key = need(key, "Type the area name field in the boundary file")?;
				Ok(format!("MAP COUNT({a}) {a} :: {{{file}}} : {}", q(&key), a = q(&area)))
			}
			Self::MapPoints { lat, lon, group } => {
				let lat = need(lat, "Choose the latitude")?;
				let lon = need(lon, "Choose the longitude")?;
				let mut c = format!("MAP POINTS {} {}", q(&lat), q(&lon));
				if !group.trim().is_empty() {
					c.push_str(&format!(" * {}", q(group.trim())));
				}
				Ok(c)
			}
			Self::Nearest { lat, lon, file, distance, place, field, .. } => {
				let lat = need(lat, "Choose the latitude")?;
				let lon = need(lon, "Choose the longitude")?;
				let file = need(file, "Choose the facilities file")?;
				let distance = need(distance, "Type a name for the distance variable")?;
				exists(known, &distance)?;
				let mut c = format!("NEAREST {}", q(&distance));
				if !place.trim().is_empty() {
					exists(known, place.trim())?;
					c.push_str(&format!(" {}", q(place.trim())));
				}
				c.push_str(&format!(" = {} {} :: {{{file}}}", q(&lat), q(&lon)));
				if !field.trim().is_empty() {
					c.push_str(&format!(" FACILITYNAME=\"{}\"", field.trim()));
				}
				Ok(c)
			}
			Self::Clusters { lat, lon, date, result, km, days, least } => {
				let lat = need(lat, "Choose the latitude")?;
				let lon = need(lon, "Choose the longitude")?;
				let date = need(date, "Choose the date (onset)")?;
				let result = need(result, "Type a name for the new variable")?;
				exists(known, &result)?;
				let num = |s: &str, what: &str| {
					s.trim().parse::<f64>().ok().filter(|n| *n > 0.0).map(|_| s.trim().to_string()).ok_or_else(|| tr(what).to_string())
				};
				let km = num(km, "Distance in km must be a number above 0")?;
				let days = num(days, "Days must be a number above 0")?;
				let mut c = format!("CLUSTERS {} = {} {} {} KM={km} DAYS={days}", q(&result), q(&lat), q(&lon), q(&date));
				if !least.trim().is_empty() {
					c.push_str(&format!(" MINCASES={}", num(least, "Smallest cluster must be a number above 0")?));
				}
				Ok(c)
			}
		}
	}

	pub(super) fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		match self {
			Self::Pick { command, all, vars: chosen, by } => {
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
			Self::Rename { from, to } => {
				ui.label(tr("Variable"));
				variable_combo(ui, "rename-from", from, &vars.names(any), false);
				ui.end_row();
				ui.label(tr("New name"));
				ui.text_edit_singleline(to);
				ui.end_row();
			}
			Self::Define { name, kind } => {
				ui.label(tr("New variable"));
				ui.add(egui::TextEdit::singleline(name).hint_text("AgeGroup"));
				ui.end_row();
				kind_row(ui, kind);
				hint(ui, "Then use Assign or Recode to fill it in.");
			}
			Self::Assign { target, kind, expression } => {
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
				ui.add(egui::TextEdit::singleline(expression).hint_text("Age * 12").desired_width(280.0));
				ui.end_row();
				ui.label("");
				insert_variable(ui, expression, vars);
				ui.end_row();
				hint(ui, "A calculation: + - * / ( ), or functions such as ROUND(Weight, 1), YEARS(DOB, VisitDate).");
			}
			Self::Delete { undelete, all, condition } => {
				ui.label("");
				ui.checkbox(all, tr("All records"));
				ui.end_row();
				if !*all {
					ui.label(tr("Records where"));
					ui.add(egui::TextEdit::singleline(condition).hint_text("Age < 0").desired_width(280.0));
					ui.end_row();
					ui.label("");
					insert_variable(ui, condition, vars);
					ui.end_row();
				}
				hint(ui, if *undelete {
					"Brings back records marked as deleted."
				} else {
					"Marks records as deleted: they are left out, and Undelete brings them back."
				});
			}
			Self::ChangeType { source, to_number, result, replace, serials } => {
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
			Self::Recode { source, result, rows, other } => {
				ui.label(tr("Group"));
				variable_combo(ui, "recode-source", source, &vars.names(any), false);
				ui.end_row();
				ui.label(tr("Into new variable"));
				ui.add(egui::TextEdit::singleline(result).hint_text("AgeGroup"));
				ui.end_row();
				ui.label(tr("From – to = new value"));
				ui.vertical(|ui| {
					for (k, [from, to, value]) in rows.iter_mut().enumerate() {
						ui.horizontal(|ui| {
							ui.push_id(k, |ui| {
								ui.add(egui::TextEdit::singleline(from).hint_text(tr("lowest")).desired_width(70.0));
								ui.label("–");
								ui.add(egui::TextEdit::singleline(to).hint_text(tr("highest")).desired_width(70.0));
								ui.label("=");
								ui.add(egui::TextEdit::singleline(value).hint_text("\"Child\"").desired_width(110.0));
							});
						});
					}
					if ui.small_button(tr("+ Row")).clicked() {
						rows.push(Default::default());
					}
				});
				ui.end_row();
				ui.label(tr("Everything else"));
				ui.add(egui::TextEdit::singleline(other).hint_text(tr("(leave empty: missing)")).desired_width(110.0));
				ui.end_row();
				hint(ui, "Leave 'lowest' or 'highest' empty for no limit; the same number in both, or a word such as M, recodes just that value.");
			}
			Self::Table1 { vars: chosen, by, median, pvalue } => {
				ui.label(tr("Variables"));
				checklist(ui, "table1-vars", chosen, &vars.names(any));
				ui.end_row();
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
			Self::Match { exposure, outcome, set } => {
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
			Self::CleanAge { source, result, months } => {
				ui.label(tr("Age as written"));
				variable_combo(ui, "age-source", source, &vars.names(any), false);
				ui.end_row();
				ui.label(tr("New variable"));
				ui.add(egui::TextEdit::singleline(result).hint_text("age_years"));
				ui.end_row();
				ui.label(tr("Give age in"));
				ui.horizontal(|ui| {
					ui.radio_value(months, false, tr("years"));
					ui.radio_value(months, true, tr("months"));
				});
				ui.end_row();
				hint(ui, "Reads 32, 8 MONTH, 1yr 3months, 18/12, Miezi 8, ၈ လ. Unclear values (1/3 MONTH, adult) become missing and are listed.");
			}
			Self::If { condition, target, then, otherwise } => {
				ui.label(tr("If"));
				ui.add(egui::TextEdit::singleline(condition).hint_text("Age >= 15").desired_width(280.0));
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
				ui.add(egui::TextEdit::singleline(otherwise).hint_text(tr("(leave empty: unchanged)")).desired_width(220.0));
				ui.end_row();
				hint(ui, "A record with a missing value does not meet the condition, so it goes to Otherwise (as in Epi Info 7).");
				hint(ui, "For more than one command inside IF, edit the program after Insert.");
			}
			Self::Reshape { long, vars: chosen, names, values, value, by, id } => {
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
					ui.label(tr("New label column"));
					ui.text_edit_singleline(names);
					ui.end_row();
					ui.label(tr("New value column"));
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
			Self::MapAreas { area, file, key, browse } => {
				ui.label(tr("Area"));
				variable_combo(ui, "map-area", area, &vars.names(any), false);
				ui.end_row();
				file_row(ui, file, browse, "Boundary file");
				ui.label(tr("Name field in the file"));
				ui.add(egui::TextEdit::singleline(key).hint_text("Name"));
				ui.end_row();
				hint(ui, "Shades each area by its number of records. The name field holds the same area names as your data.");
			}
			Self::MapPoints { lat, lon, group } => {
				ui.label(tr("Latitude"));
				variable_combo(ui, "pts-lat", lat, &vars.names(numeric_like), false);
				ui.end_row();
				ui.label(tr("Longitude"));
				variable_combo(ui, "pts-lon", lon, &vars.names(numeric_like), false);
				ui.end_row();
				ui.label(tr("Colour by"));
				variable_combo(ui, "pts-group", group, &vars.names(any), true);
				ui.end_row();
			}
			Self::Nearest { lat, lon, file, distance, place, field, browse } => {
				ui.label(tr("Latitude"));
				variable_combo(ui, "near-lat", lat, &vars.names(numeric_like), false);
				ui.end_row();
				ui.label(tr("Longitude"));
				variable_combo(ui, "near-lon", lon, &vars.names(numeric_like), false);
				ui.end_row();
				file_row(ui, file, browse, "Facilities file");
				ui.label(tr("Facility name column"));
				ui.add(egui::TextEdit::singleline(field).hint_text("name"));
				ui.end_row();
				ui.label(tr("New: distance (km)"));
				ui.text_edit_singleline(distance);
				ui.end_row();
				ui.label(tr("New: nearest facility"));
				ui.add(egui::TextEdit::singleline(place).hint_text(tr("(optional)")));
				ui.end_row();
			}
			Self::Clusters { lat, lon, date, result, km, days, least } => {
				ui.label(tr("Latitude"));
				variable_combo(ui, "cl-lat", lat, &vars.names(numeric_like), false);
				ui.end_row();
				ui.label(tr("Longitude"));
				variable_combo(ui, "cl-lon", lon, &vars.names(numeric_like), false);
				ui.end_row();
				ui.label(tr("Date"));
				variable_combo(ui, "cl-date", date, &vars.names(any), false);
				ui.end_row();
				ui.label(tr("Linked within"));
				ui.horizontal(|ui| {
					ui.add(egui::TextEdit::singleline(km).desired_width(50.0));
					ui.label(tr("km and"));
					ui.add(egui::TextEdit::singleline(days).desired_width(50.0));
					ui.label(tr("days"));
				});
				ui.end_row();
				ui.label(tr("Smallest cluster"));
				ui.add(egui::TextEdit::singleline(least).hint_text(tr("cases (optional)")).desired_width(150.0));
				ui.end_row();
				ui.label(tr("New variable"));
				ui.text_edit_singleline(result);
				ui.end_row();
			}
		}
	}
}

/// Latitude/longitude pickers: numbers (and text that may hold numbers).
fn numeric_like(k: &str) -> bool {
	matches!(k, "number" | "text")
}

/// A file path with Choose… (the app opens its file window).
fn file_row(ui: &mut egui::Ui, file: &mut String, browse: &mut bool, label: &str) {
	ui.label(tr(label));
	ui.horizontal(|ui| {
		if ui.button(tr("Choose…")).clicked() {
			*browse = true;
		}
		ui.add(egui::TextEdit::singleline(file).desired_width(260.0));
	});
	ui.end_row();
}

impl VarDialog {
	/// The file window this dialog asked for, if any: (title, file types).
	pub fn take_browse(&mut self) -> Option<(&'static str, (&'static str, &'static [&'static str]))> {
		match self {
			Self::MapAreas { browse, .. } if *browse => {
				*browse = false;
				Some(("Choose the boundary file", epi_ui::files::MAPS))
			}
			Self::Nearest { browse, .. } if *browse => {
				*browse = false;
				Some(("Choose the facilities file", epi_ui::files::DATA))
			}
			_ => None,
		}
	}

	/// The file chosen in the file window.
	pub fn set_file(&mut self, path: String) {
		if let Self::MapAreas { file, .. } | Self::Nearest { file, .. } = self {
			*file = path;
		}
	}
}

/// The menu label for the type-change dialog (added in Sieben).
pub const CHANGE_TYPE: &str = "Change type";

/// The dataset's variable names, kept with the dialog for its checks.
pub fn names_of(vars: &Vars) -> Vec<String> {
	vars.list.iter().map(|v| v.name.clone()).collect()
}

fn exists(known: &[String], name: &str) -> Result<(), String> {
	if is_new(known, name) {
		Ok(())
	} else {
		Err(tr("{name} already exists: choose another name").replace("{name}", name))
	}
}

fn is_new(known: &[String], name: &str) -> bool {
	!known.iter().any(|v| v.eq_ignore_ascii_case(name.trim()))
}

/// A RECODE bound: a number as is, empty → LOVALUE/HIVALUE.
fn recode_bound(s: &str, open: &str) -> String {
	if s.is_empty() { open.to_string() } else { recode_value(s) }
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

/// A grey line of help under the fields (only when there is one).
fn hint(ui: &mut egui::Ui, text: &str) {
	if text.is_empty() {
		return;
	}
	ui.label("");
	// wrapped at a calm width, so a long hint never stretches the dialog
	ui.scope(|ui| {
		ui.set_max_width(360.0);
		ui.add(egui::Label::new(egui::RichText::new(tr(text)).small().weak()).wrap());
	});
	ui.end_row();
}

/// "Insert a variable ▾": adds the chosen name at the end of `text`.
fn insert_variable(ui: &mut egui::Ui, text: &mut String, vars: &Vars) {
	ui.menu_button(tr("Insert a variable"), |ui| {
		egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
			for v in vars.names(any) {
				if ui.button(v.label(ui)).clicked() {
					if !text.is_empty() && !text.ends_with(' ') {
						text.push(' ');
					}
					text.push_str(&q(&v.name));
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
					.or_else(|| number.filter(|n| (10_000.0..80_000.0).contains(n)).map(|n| epi_data::Date { days: (n.floor() - 25_569.0) as i32 }))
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

#[cfg(test)]
mod tests {
	use super::*;
	use crate::dialogs::{Variable, Vars};

	fn vars() -> Vars {
		let v = |name: &str, kind| Variable { name: name.into(), kind, prompt: None };
		Vars {
			list: vec![v("Age", "number"), v("Onset Date", "text"), v("ILL", "yes/no")],
			values: vec![("Onset Date".into(), vec!["18-Dec-17".into(), "-".into()])],
		}
	}

	#[test]
	fn dialogs_write_the_commands_users_type() {
		let vs = names_of(&vars());
		let cmd = |d: VarDialog| d.command(&vs);
		assert_eq!(
			cmd(VarDialog::Pick { command: "KEEP", all: false, vars: vec!["Age".into(), "Onset Date".into()], by: String::new() }),
			Ok("KEEP Age [Onset Date]".into())
		);
		assert_eq!(
			cmd(VarDialog::Pick { command: "DESCRIBE", all: true, vars: vec![], by: "ILL".into() }),
			Ok("DESCRIBE * BY ILL".into())
		);
		assert_eq!(cmd(VarDialog::Define { name: "AgeGroup".into(), kind: 1 }), Ok("DEFINE AgeGroup TEXTINPUT".into()));
		assert!(cmd(VarDialog::Define { name: "age".into(), kind: 0 }).is_err());
		assert_eq!(
			cmd(VarDialog::Assign { target: "Months".into(), kind: 0, expression: "Age * 12".into() }),
			Ok("DEFINE Months NUMERIC\nASSIGN Months = Age * 12".into())
		);
		assert_eq!(
			cmd(VarDialog::Assign { target: "Age".into(), kind: 0, expression: "Age + 1".into() }),
			Ok("ASSIGN Age = Age + 1".into())
		);
		assert_eq!(
			cmd(VarDialog::ChangeType { source: "Onset Date".into(), to_number: false, result: String::new(), replace: true, serials: false }),
			Ok("DEFINE [Onset Date_new] DATEFORMAT\nASSIGN [Onset Date_new] = TXTTODATE([Onset Date])\nDROP [Onset Date]\nRENAME [Onset Date_new] TO [Onset Date]".into())
		);
		assert_eq!(
			cmd(VarDialog::Recode {
				source: "Age".into(),
				result: "AgeGroup".into(),
				rows: vec![["".into(), "14".into(), "Child".into()], ["15".into(), "".into(), "Adult".into()], Default::default()],
				other: String::new(),
			}),
			Ok("RECODE Age TO AgeGroup\n  LOVALUE - 14 = \"Child\"\n  15 - HIVALUE = \"Adult\"\nEND".into())
		);
		assert_eq!(cmd(VarDialog::Delete { undelete: false, all: false, condition: "Age < 0".into() }), Ok("DELETE Age < 0".into()));
		assert_eq!(cmd(VarDialog::Delete { undelete: true, all: true, condition: String::new() }), Ok("UNDELETE *".into()));
		assert_eq!(
			cmd(VarDialog::Table1 { vars: vec!["Age".into()], by: "ILL".into(), median: true, pvalue: true }),
			Ok("TABLE1 Age BY ILL STATISTIC=MEDIAN PVALUE".into())
		);
		assert_eq!(
			cmd(VarDialog::Match { exposure: "Age".into(), outcome: "ILL".into(), set: "Pair".into() }),
			Ok("MATCH Age ILL MATCHVAR = Pair".into())
		);
	}

	#[test]
	fn generated_commands_parse() {
		let vs = names_of(&vars());
		for label in ["KEEP", "DESCRIBE", "DEFINE", "ASSIGN", "DELETE", "UNDELETE", CHANGE_TYPE, "RECODE", "TABLE1", "MATCH", "RENAME", "CLEANAGE", "IF", "RESHAPE", "MAP (areas)", "MAP (points)", "NEAREST", "CLUSTERS"] {
			let mut d = VarDialog::for_command(label).unwrap();
			match &mut d {
				VarDialog::Pick { vars, .. } | VarDialog::Table1 { vars, .. } => vars.push("Age".into()),
				VarDialog::Rename { from, to } => (*from, *to) = ("Age".into(), "Years".into()),
				VarDialog::Define { name, .. } => *name = "X".into(),
				VarDialog::Assign { target, expression, .. } => (*target, *expression) = ("X".into(), "Age * 2".into()),
				VarDialog::Delete { condition, .. } => *condition = "Age < 0".into(),
				VarDialog::ChangeType { source, .. } => *source = "Onset Date".into(),
				VarDialog::Recode { source, result, rows, .. } => {
					(*source, *result) = ("Age".into(), "G".into());
					rows[0] = ["0".into(), "14".into(), "Child".into()];
				}
				VarDialog::Match { exposure, outcome, set } => (*exposure, *outcome, *set) = ("Age".into(), "ILL".into(), "Pair".into()),
				VarDialog::CleanAge { source, result, .. } => (*source, *result) = ("Onset Date".into(), "AgeYears".into()),
				VarDialog::If { condition, target, then, otherwise } => {
					(*condition, *target, *then, *otherwise) = ("Age >= 15".into(), "Adult".into(), "Yes".into(), "No".into())
				}
				VarDialog::Reshape { vars, id, .. } => {
					*vars = vec!["Age".into(), "ILL".into()];
					*id = "Age".into();
				}
				VarDialog::MapAreas { area, file, key, .. } => (*area, *file, *key) = ("ILL".into(), "d.kml".into(), "Name".into()),
				VarDialog::MapPoints { lat, lon, .. } => (*lat, *lon) = ("Age".into(), "Age".into()),
				VarDialog::Nearest { lat, lon, file, .. } => (*lat, *lon, *file) = ("Age".into(), "Age".into(), "f.csv".into()),
				VarDialog::Clusters { lat, lon, date, .. } => (*lat, *lon, *date) = ("Age".into(), "Age".into(), "Onset Date".into()),
			}
			let c = d.command(&vs).unwrap_or_else(|e| panic!("{label}: {e}"));
			epi_analysis::program::parser::parse(&c).unwrap_or_else(|e| panic!("{label}: {c}\n{e:?}"));
		}
	}
}
