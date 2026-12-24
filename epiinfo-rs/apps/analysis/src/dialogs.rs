//! A dialog for each Analysis command, as Epi Info has: pick variables from
//! the current dataset, see the command it will write, then insert it (and
//! run). Building the command text is separate from drawing the dialog, so
//! it is tested without a window.

mod commands;
mod pickers;
mod rows;

use commands::*;
pub(crate) use pickers::*;
use rows::*;

pub mod change;
mod clean_text;
mod cleaning;
pub mod trim;
pub mod variables;

use eframe::egui;
use epi_ui::lang::tr;

/// What the dialogs know about the current dataset.
#[derive(Debug, Clone, Default)]
pub struct Vars {
	pub list: Vec<Variable>,
	/// Distinct shown values per variable (first 30), for failure values.
	pub values: Vec<(String, Vec<String>)>,
}

#[derive(Debug, Clone)]
pub struct Variable {
	pub name: String,
	pub kind: &'static str,
	pub prompt: Option<String>,
}

impl Variable {
	pub fn matches(&self, filter: &str) -> bool {
		filter.is_empty()
			|| self.name.to_lowercase().contains(filter)
			|| self.prompt.as_ref().is_some_and(|p| p.to_lowercase().contains(filter))
	}

	pub fn label(&self, ui: &egui::Ui) -> egui::WidgetText {
		variable_label(ui, &self.name, self.prompt.as_deref())
	}
}

fn variable_label(ui: &egui::Ui, name: &str, prompt: Option<&str>) -> egui::WidgetText {
	let Some(prompt) = prompt else { return name.into() };
	let mut label = egui::text::LayoutJob::default();
	let font_id = egui::TextStyle::Body.resolve(ui.style());
	label.append(
		name,
		0.0,
		egui::TextFormat {
			font_id: font_id.clone(),
			color: egui::Color32::PLACEHOLDER,
			..Default::default()
		},
	);
	label.append(
		prompt,
		8.0,
		egui::TextFormat {
			font_id,
			color: ui.visuals().weak_text_color(),
			..Default::default()
		},
	);
	label.into()
}

pub fn prompt_hover(response: egui::Response, prompt: Option<&str>) -> egui::Response {
	match prompt {
		Some(prompt) => response.on_hover_text(prompt),
		None => response,
	}
}

/// Epi Info's own bookkeeping fields: not offered in the dialogs.
const SYSTEM_FIELDS: [&str; 5] =
	["UniqueKey", "GlobalRecordId", "RecStatus", "FKEY", "FirstSaveLogonName"];

impl Vars {
	fn names(&self, keep: fn(&str) -> bool) -> Vec<&Variable> {
		self.list
			.iter()
			.filter(|v| {
				keep(v.kind)
					&& !SYSTEM_FIELDS
						.iter()
						.any(|s| s.eq_ignore_ascii_case(&v.name))
			})
			.collect()
	}
	fn values_of(&self, var: &str) -> &[String] {
		self.values.iter().find(|(n, _)| n == var).map_or(&[], |(_, v)| v)
	}
}

/// Propose `source` + `ending` as the new name, until one is typed.
fn propose(result: &mut String, proposed: &mut String, source: &str, ending: &str) {
	if source.is_empty() || *result != *proposed {
		return;
	}
	*result = format!("{source}{ending}");
	proposed.clone_from(result);
}

fn any(_: &str) -> bool {
	true
}
fn numeric(k: &str) -> bool {
	k == "number"
}
fn time_like(k: &str) -> bool {
	matches!(k, "number" | "date" | "date-time")
}
fn binary_like(k: &str) -> bool {
	matches!(k, "number" | "yes/no")
}

/// A variable name as the command language needs it: `[With Spaces]`.
pub fn q(name: &str) -> String {
	if !name.is_empty()
		&& name.chars().all(|c| c.is_alphanumeric() || c == '_')
		&& !name.starts_with(|c: char| c.is_ascii_digit())
	{
		name.to_string()
	} else {
		format!("[{name}]")
	}
}

impl ReadD {
	/// List the file's forms, tables or sheets (picking the first).
	pub fn look(&mut self) {
		if self.path.trim().is_empty() {
			self.note = tr("Choose a file first.").into();
			return;
		}
		let here = std::env::current_dir().unwrap_or_default();
		match epi_data::parts(&epi_data::resolve(&here, &self.path)) {
			Ok(p) => {
				self.note = if p.is_empty() {
					"Nothing to choose: the file is one table.".into()
				} else {
					format!("{} found", p.len())
				};
				if !p.iter().any(|x| x.eq_ignore_ascii_case(&self.part)) {
					self.part = p.first().cloned().unwrap_or_default();
				}
				self.parts = p;
			}
			Err(e) => self.note = e.to_string(),
		}
	}
}

#[derive(Debug, Clone, Default)]
pub struct ReadD {
	pub from_program_picker: bool,
	pub several: bool,
	pub path: String,
	pub part: String,
	/// Forms/tables/sheets found in the file.
	pub parts: Vec<String>,
	pub note: String,
	/// Which row holds the headings (CSV and Excel).
	pub heading: epi_ui::heading::HeadingRow,
	/// Choose… was pressed: the window shows the system's file window.
	pub browse: bool,
	/// Files opened lately in any Sieben tool, newest first (EI7's
	/// "Recent data sources").
	pub recent: Vec<std::path::PathBuf>,
}

#[derive(Debug, Clone, Default)]
pub struct FreqD {
	pub all_except: bool,
	pub vars: Vec<String>,
	pub strata: String,
	pub survey: SurveyD,
}

/// Complex sample design (PSUVAR=, WEIGHTVAR=); with a PSU, "strata" is the
/// design's strata.
#[derive(Debug, Clone, Default)]
pub struct SurveyD {
	pub psu: String,
	pub weight: String,
}

impl SurveyD {
	fn options(&self) -> String {
		let mut s = String::new();
		if !self.weight.is_empty() {
			s.push_str(&format!(" WEIGHTVAR={}", q(&self.weight)));
		}
		if !self.psu.is_empty() {
			s.push_str(&format!(" PSUVAR={}", q(&self.psu)));
		}
		s
	}
}

#[derive(Debug, Clone, Default)]
pub struct TablesD {
	pub force_exact: bool,
	/// One or more: each gets its own table against the outcome.
	pub exposures: Vec<String>,
	pub outcome: String,
	pub strata: String,
	pub survey: SurveyD,
}

#[derive(Debug, Clone, Default)]
pub struct MeansD {
	pub var: String,
	pub by: String,
	/// Design strata (with a PSU).
	pub strata: String,
	pub survey: SurveyD,
}

/// A model term: include it, and treat a number as categories `(VAR)`.
#[derive(Debug, Clone, Default)]
pub struct ModelD {
	pub outcome: String,
	pub terms: Vec<(String, bool)>,
	/// Further terms as written, e.g. "VANILLA*SEX".
	pub extra: String,
	pub match_var: String,
	pub confidence: u32,
	/// WEIGHTVAR (frequency weights)
	pub weight: String,
	/// REGRESS: draw the residual plots (Q-Q among them).
	pub residuals: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SurvD {
	pub time: String,
	/// KMSURVIVAL: the group; COXPH: unused (terms instead).
	pub group: String,
	pub status: String,
	pub failure: String,
	pub terms: Vec<(String, bool)>,
	/// COXPH extended terms: (variable, categories, time function), written
	/// `VAR :LN(TIME):`.
	pub extended: Vec<(String, bool, String)>,
	/// The extended term being typed (variable, time function).
	pub ext_var: String,
	pub ext_fn: String,
	pub strata: String,
	/// WEIGHTVAR (frequency weights)
	pub weight: String,
}

#[derive(Debug, Clone)]
pub struct GraphD {
	pub kind: &'static str,
	pub var: String,
	/// Bars split by / scatter y.
	pub second: String,
	pub strata: String,
	pub interval_n: u32,
	pub interval_unit: &'static str,
	/// The weekday weekly bars start on; "" is the first record's day.
	pub week_start: &'static str,
	pub title: String,
	/// XTITLE / YTITLE: the axis labels; empty keeps the automatic ones.
	pub x_title: String,
	pub y_title: String,
}

impl Default for GraphD {
	fn default() -> Self {
		GraphD {
			kind: "Epi Curve",
			var: String::new(),
			second: String::new(),
			strata: String::new(),
			interval_n: 1,
			interval_unit: "Days",
			week_start: "Monday",
			title: String::new(),
			x_title: String::new(),
			y_title: String::new(),
		}
	}
}

/// "GRAPH Epi Curve" → "Epi Curve" (a bare type is kept as it is).
fn graph_type(label: &str) -> &str {
	label.strip_prefix("GRAPH ").unwrap_or(label).trim()
}

pub const GRAPH_TYPES: [&str; 9] =
	["Epi Curve", "Column", "Bar", "Line", "Area", "Pie", "Scatter", "Box Plot", "Normal Q-Q"];
const UNITS: [&str; 6] = ["Minutes", "Hours", "Days", "Weeks", "Months", "Years"];

#[derive(Debug, Clone, Default)]
pub struct SimpleD {
	/// SELECT condition / LIST variables / SORT variable.
	pub text: String,
	pub vars: Vec<String>,
	pub descending: bool,
	/// LIST: all variables except the selected ones.
	pub all_except: bool,
}

/// What a WRITE makes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WriteAs {
	#[default]
	Csv,
	Excel,
	Database,
}

impl WriteAs {
	const ALL: [(WriteAs, &'static str, &'static str); 3] = [
		(WriteAs::Csv, "CSV file", "csv"),
		(WriteAs::Excel, "Excel file (.xlsx)", "xlsx"),
		(WriteAs::Database, "Database table (.db)", "db"),
	];
}

/// WRITE: where, how, which variables.
#[derive(Debug, Clone, Default)]
pub struct WriteD {
	pub path: String,
	/// "" (new), "REPLACE", "APPEND"
	pub mode: &'static str,
	pub kind: WriteAs,
	pub table: String,
	/// empty = all
	pub vars: Vec<String>,
	/// Choose… was pressed: the window shows the system's save window.
	pub browse: bool,
}

impl WriteD {
	/// A name typed or chosen as "cases.xlsx" is an Excel file.
	pub fn follow_ending(&mut self) {
		let path = self.path.trim().to_ascii_lowercase();
		if let Some((kind, ..)) = WriteAs::ALL
			.iter()
			.find(|(_, _, ending)| path.ends_with(&format!(".{ending}")))
		{
			self.kind = *kind;
		}
	}

	/// The file's ending follows the choice under "Save as".
	fn save_as(&mut self, kind: WriteAs) {
		self.kind = kind;
		let known = WriteAs::ALL
			.iter()
			.find_map(|(_, _, ending)| {
				self.path.trim().strip_suffix(&format!(".{ending}"))
			})
			.map(str::to_owned);
		let ending = WriteAs::ALL.iter().find(|(k, ..)| *k == kind).map_or("csv", |k| k.2);
		if let Some(stem) = known {
			self.path = format!("{stem}.{ending}");
		}
	}
}

/// DIALOG: a question the program asks while it runs.
#[derive(Debug, Clone, Default)]
pub struct AskD {
	pub question: String,
	/// empty = a message only
	pub var: String,
	/// "NUMERIC", "TEXTINPUT", "YN", "DATEFORMAT"
	pub kind: &'static str,
}

/// SET: how Analysis treats records and shows results.
#[derive(Debug, Clone)]
pub struct SetD {
	/// "UNDELETED", "DELETED", "BOTH"
	pub process: &'static str,
	pub missing: bool,
	pub percents: bool,
	/// "MINIMAL", "INTERMEDIATE", "COMPLETE"
	pub statistics: &'static str,
}

impl Default for SetD {
	fn default() -> Self {
		SetD {
			process: "UNDELETED",
			missing: false,
			percents: true,
			statistics: "COMPLETE",
		}
	}
}

#[derive(Debug, Clone)]
pub enum Dialog {
	Cleaning(cleaning::Cleaning),
	/// Correct one value of one record.
	Change(Box<change::Change>),
	CleanText(Box<clean_text::CleanText>),
	Trim(trim::Trim),
	/// A Variables/Data/Output dialog and the variable names it last saw.
	Vars(Box<(variables::VarDialog, Vec<String>)>),
	Read(ReadD),
	Join(Box<super::join_dialog::JoinDialog>),
	Stack(Box<super::stack_dialog::StackDialog>),
	Freq(FreqD),
	Summarize {
		mean: String,
		group: String,
		table: String,
	},
	Tables(TablesD),
	Means(MeansD),
	/// TTEST: two measurements on the same records.
	TTest {
		first: String,
		second: String,
	},
	Logistic(ModelD),
	Regress(ModelD),
	Km(SurvD),
	Cox(SurvD),
	Graph(GraphD),
	Select(SimpleD),
	Sort(SimpleD),
	List(SimpleD),
	Write(WriteD),
	/// HEADER: a heading in the output.
	Header {
		level: u32,
		text: String,
	},
	/// TYPEOUT: the person's own text in the output.
	Typeout(String),
	/// ROUTEOUT: also write the results to a web page.
	RouteOut {
		path: String,
		append: bool,
		/// Choose… was pressed: the window shows the system's save window.
		browse: bool,
	},
	/// RUNPGM: run another saved program.
	RunPgm {
		path: String,
		/// Choose… was pressed: the window shows the system's file window.
		browse: bool,
	},
	Ask(AskD),
	Set(SetD),
}

impl Dialog {
	/// A window that needs no data read first.
	pub fn needs_data(&self) -> bool {
		!matches!(
			self,
			Dialog::Read(_)
				| Dialog::Change(_) | Dialog::CleanText(_)
				| Dialog::Trim(_) | Dialog::Stack(_)
				| Dialog::Header { .. } | Dialog::Typeout(_)
				| Dialog::RouteOut { .. } | Dialog::RunPgm { .. }
				| Dialog::Ask(_) | Dialog::Set(_)
		)
	}

	/// The dialog for a command in the list, if it has one.
	pub fn for_command(label: &str) -> Option<Dialog> {
		Some(match label {
			"MERGE" | "RELATE" => Dialog::Join(Box::new(
				super::join_dialog::JoinDialog::new(label == "MERGE"),
			)),
			super::stack_dialog::LABEL => Dialog::Stack(Box::default()),
			"Change a value" => Dialog::Change(Box::default()),
			"CLEANTEXT" => Dialog::CleanText(Box::default()),
			trim::LABEL => Dialog::Trim(trim::Trim::default()),
			"READ" => Dialog::Read(ReadD {
				recent: if cfg!(test) {
					Vec::new()
				} else {
					epi_ui::recent::list()
				},
				..Default::default()
			}),
			"SUMMARIZE" => Dialog::Summarize {
				mean: String::new(),
				group: String::new(),
				table: "Summary".into(),
			},
			"FREQ" => Dialog::Freq(FreqD::default()),
			"TABLES" => Dialog::Tables(TablesD::default()),
			"MEANS" => Dialog::Means(MeansD::default()),
			"TTEST" => Dialog::TTest { first: String::new(), second: String::new() },
			"LOGISTIC" | "LOGISTIC (matched)" => {
				Dialog::Logistic(ModelD { confidence: 95, ..Default::default() })
			}
			"REGRESS" => {
				Dialog::Regress(ModelD { confidence: 95, ..Default::default() })
			}
			"KMSURVIVAL" => Dialog::Km(SurvD::default()),
			"COXPH" => Dialog::Cox(SurvD::default()),
			"SELECT" => Dialog::Select(SimpleD::default()),
			"SORT" => Dialog::Sort(SimpleD::default()),
			"LIST" => Dialog::List(SimpleD::default()),
			"HEADER" => Dialog::Header { level: 1, text: String::new() },
			"TYPEOUT" => Dialog::Typeout(String::new()),
			"ROUTEOUT" => Dialog::RouteOut {
				path: "~/Documents/EpiInfo/report.html".into(),
				append: false,
				browse: false,
			},
			"RUNPGM" => Dialog::RunPgm { path: String::new(), browse: false },
			"DIALOG" => Dialog::Ask(AskD { kind: "NUMERIC", ..Default::default() }),
			"SET" => Dialog::Set(SetD::default()),
			"WRITE" => Dialog::Write(WriteD {
				path: "~/Documents/EpiInfo/out.csv".into(),
				mode: "REPLACE",
				..Default::default()
			}),
			// the list says "GRAPH Column": the type after the command
			g if GRAPH_TYPES.iter().any(|t| t.eq_ignore_ascii_case(graph_type(g))) => {
				let kind = GRAPH_TYPES
					.iter()
					.find(|t| t.eq_ignore_ascii_case(graph_type(g)))
					.copied()
					.unwrap_or("Epi Curve");
				Dialog::Graph(GraphD { kind, ..Default::default() })
			}
			_ => match variables::VarDialog::for_command(label) {
				Some(d) => Dialog::Vars(Box::new((d, Vec::new()))),
				None => Dialog::Cleaning(cleaning::Cleaning::for_command(label)?),
			},
		})
	}

	pub fn title(&self) -> &'static str {
		match self {
			Dialog::Read(_) => "READ: open data",
			Dialog::Join(d) => d.title(),
			Dialog::Stack(_) => super::stack_dialog::LABEL,
			Dialog::Cleaning(d) => d.title(),
			Dialog::Change(_) => "Change a value",
			Dialog::CleanText(_) => "Clean text",
			Dialog::Trim(_) => trim::LABEL,
			Dialog::Vars(d) => d.0.title(),
			Dialog::Summarize { .. } => "SUMMARIZE: count records",
			Dialog::Freq(_) => "FREQ: frequencies",
			Dialog::Tables(_) => "TABLES: cross-tabulation",
			Dialog::Means(_) => "MEANS",
			Dialog::TTest { .. } => "TTEST: paired t-test",
			Dialog::Logistic(_) => "LOGISTIC: logistic regression",
			Dialog::Regress(_) => "REGRESS: linear regression",
			Dialog::Km(_) => "KMSURVIVAL: Kaplan-Meier",
			Dialog::Cox(_) => "COXPH: Cox regression",
			Dialog::Graph(_) => "GRAPH",
			Dialog::Select(_) => "SELECT records",
			Dialog::Sort(_) => "SORT",
			Dialog::List(_) => "LIST records",
			Dialog::Write(_) => "WRITE: save the data",
			Dialog::Header { .. } => "HEADER: a heading in the output",
			Dialog::Typeout(_) => "TYPEOUT: your own text",
			Dialog::RouteOut { .. } => "ROUTEOUT: save output",
			Dialog::RunPgm { .. } => "RUNPGM: run another program",
			Dialog::Ask(_) => "DIALOG: ask a question",
			Dialog::Set(_) => "SET: options",
		}
	}

	/// The command text, or what is still missing.
	pub fn command(&self) -> Result<String, String> {
		match self {
			Dialog::Stack(d) => d.command(),
			Dialog::Cleaning(d) => d.command(),
			Dialog::Change(d) => d.command(),
			Dialog::CleanText(d) => d.command(),
			Dialog::Trim(d) => d.command(),
			Dialog::Vars(d) => d.0.command(&d.1),
			Dialog::Join(d) => d.command(),
			Dialog::Read(d) => {
				need(&d.path, "a file")?;
				let part = if d.part.is_empty() {
					String::new()
				} else {
					format!(":{}", q(&d.part))
				};
				let heading = d.heading.option()?;
				Ok(format!("READ {{{}}}{part}{heading}", d.path.trim()))
			}
			Dialog::Summarize { mean, group, table } => {
				need(table, "a name for the summary table")?;
				let average = if mean.is_empty() {
					String::new()
				} else {
					format!(", Mean::AVG({})", q(mean))
				};
				Ok(format!(
					"SUMMARIZE N::COUNT(){average} TO {}{}",
					q(table.trim()),
					opt_strata(group)
				))
			}
			Dialog::Freq(d) => freq_command(d),
			Dialog::Tables(d) => tables_command(d),
			Dialog::Means(d) => means_command(d),
			Dialog::TTest { first, second } => {
				need(first, "the first measurement")?;
				need(second, "the second measurement")?;
				Ok(format!("TTEST {} {}", q(first), q(second)))
			}
			Dialog::Logistic(d) | Dialog::Regress(d) => model_command(
				if matches!(self, Dialog::Logistic(_)) {
					"LOGISTIC"
				} else {
					"REGRESS"
				},
				d,
			),
			Dialog::Km(d) => km_command(d),
			Dialog::Cox(d) => cox_command(d),
			Dialog::Graph(d) => graph_command(d),
			Dialog::Select(d) => Ok(if d.text.trim().is_empty() {
				"SELECT".into()
			} else {
				format!("SELECT {}", d.text.trim())
			}),
			Dialog::Sort(d) => {
				need(&d.text, "a variable to sort by")?;
				Ok(format!(
					"SORT {}{}",
					q(&d.text),
					if d.descending { " DESCENDING" } else { "" }
				))
			}
			Dialog::List(d) => {
				let names =
					d.vars.iter().map(|v| q(v)).collect::<Vec<_>>().join(" ");
				let fields = match (d.all_except, names.is_empty()) {
					(true, true) => "*".into(),
					(true, false) => format!("* EXCEPT {names}"),
					(false, true) => "*".into(),
					_ => names,
				};
				Ok(format!("LIST {fields}"))
			}
			Dialog::Write(d) => write_command(d),
			_ => output_command(self),
		}
	}

	/// Draw the fields.
	pub fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		// LOGISTIC: a Yes/No or 0/1 outcome; REGRESS: a number
		let regress = matches!(self, Dialog::Regress(_));
		let outcome_kind: fn(&str) -> bool = if regress { numeric } else { binary_like };
		egui::Grid::new("dialog-grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
			match self {
				Dialog::Read(d) => read_rows(ui, d),
				Dialog::Stack(_)
				| Dialog::Join(_)
				| Dialog::Change(_)
				| Dialog::CleanText(_)
				| Dialog::Trim(_) => {}
				Dialog::Cleaning(d) => d.ui(ui, vars),
				Dialog::Vars(d) => {
					d.1 = variables::names_of(vars);
					d.0.ui(ui, vars);
				}
				Dialog::Summarize { mean, group, table } => {
					summarize_rows(ui, mean, group, table, vars)
				}
				Dialog::Freq(d) => {
					ui.checkbox(&mut d.all_except, tr("All except selected"));
					ui.end_row();
					ui.label(tr("Variables"));
					checklist(ui, "freq-vars", &mut d.vars, &vars.names(any));
					ui.end_row();
					ui.label(if d.survey.psu.is_empty() {
						"Stratify by"
					} else {
						"Design strata"
					});
					variable_combo(
						ui,
						"freq-strata",
						&mut d.strata,
						&vars.names(any),
						true,
					);
					ui.end_row();
					survey_rows(ui, "freq", &mut d.survey, vars);
				}
				Dialog::Tables(d) => tables_rows(ui, d, vars),
				Dialog::Means(d) => means_rows(ui, d, vars),
				Dialog::TTest { first, second } => {
					ttest_rows(ui, first, second, vars)
				}
				Dialog::Logistic(d) | Dialog::Regress(d) => {
					model_rows(ui, d, vars, outcome_kind, regress);
				}
				Dialog::Km(d) | Dialog::Cox(d) => survival_rows(ui, d, vars),
				Dialog::Graph(d) => graph_rows(ui, d, vars),
				Dialog::Select(d) => select_rows(ui, d, vars),
				Dialog::Sort(d) => {
					ui.label(tr("Sort by"));
					variable_combo(
						ui,
						"sort-var",
						&mut d.text,
						&vars.names(any),
						false,
					);
					ui.end_row();
					ui.label("");
					ui.checkbox(&mut d.descending, tr("Descending"));
					ui.end_row();
				}
				Dialog::List(d) => {
					ui.checkbox(&mut d.all_except, tr("All except selected"));
					ui.end_row();
					ui.label(tr("Variables"));
					checklist(ui, "list-vars", &mut d.vars, &vars.names(any));
					ui.end_row();
				}
				Dialog::Write(d) => write_rows(ui, d, vars),
				_ => output_rows(ui, self),
			}
		});
		self.model_extras(ui, vars);
	}

	/// What only some models ask for: the curves' group, the predictors, and the
	/// matched sets of a logistic regression.
	fn model_extras(&mut self, ui: &mut egui::Ui, vars: &Vars) {
		match self {
			Dialog::Km(d) => {
				ui.add_space(4.0);
				ui.horizontal(|ui| {
					ui.label(tr("Group (curves)"));
					variable_combo(
						ui,
						"km-group",
						&mut d.group,
						&vars.names(any),
						false,
					);
				});
			}
			Dialog::Cox(d) => cox_terms(ui, d, vars),
			Dialog::Logistic(d) | Dialog::Regress(d) => {
				ui.add_space(4.0);
				ui.label(egui::RichText::new(tr("Predictors: tick one or more (several = multiple regression)")).heading().size(15.0));
				ui.label(egui::RichText::new(tr(
					"\"categories\" treats a number as groups",
				))
				.small()
				.weak());
				terms(ui, "lr-terms", &mut d.terms, &vars.names(any), &d.outcome);
			}
			_ => {}
		}
		if let Dialog::Logistic(d) = self {
			ui.add_space(4.0);
			ui.horizontal(|ui| {
				ui.label(tr("Matched sets (MATCHVAR)"));
				variable_combo(
					ui,
					"lr-match",
					&mut d.match_var,
					&vars.names(any),
					true,
				);
			})
			.response
			.on_hover_text(tr(
				"For matched case-control data: conditional logistic regression",
			));
		}
	}
}

#[cfg(test)]
mod tests;
