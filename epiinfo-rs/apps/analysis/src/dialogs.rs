//! A dialog for each Analysis command, as Epi Info has: pick variables from
//! the current dataset, see the command it will write, then insert it (and
//! run). Building the command text is separate from drawing the dialog, so
//! it is tested without a window.

mod cleaning;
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

/// A failure value as written in brackets: (1), ("dead"), (+).
fn value_lit(v: &str) -> String {
	let v = v.trim();
	match v.to_ascii_lowercase().as_str() {
		"yes" | "(+)" | "+" => "(+)".into(),
		"no" | "(-)" | "-" => "(-)".into(),
		_ if v.parse::<f64>().is_ok() => format!("({v})"),
		_ => format!("(\"{}\")", v.replace('"', "\"\"")),
	}
}

fn need(v: &str, what: &str) -> Result<(), String> {
	if v.trim().is_empty() {
		Err(format!("choose {what}"))
	} else {
		Ok(())
	}
}

fn opt_strata(s: &str) -> String {
	if s.is_empty() {
		String::new()
	} else {
		format!(" STRATAVAR={}", q(s))
	}
}

impl ReadD {
	/// List the file's forms, tables or sheets (picking the first).
	pub fn look(&mut self) {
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
	pub exposure: String,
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
	/// TYPEOUT: a line of text in the output.
	Typeout(String),
	/// ROUTEOUT: also save the output to a web page.
	RouteOut {
		path: String,
		append: bool,
	},
	/// RUNPGM: run another saved program.
	RunPgm(String),
	Ask(AskD),
	Set(SetD),
}

impl Dialog {
	/// A window that needs no data read first.
	pub fn needs_data(&self) -> bool {
		!matches!(
			self,
			Dialog::Read(_)
				| Dialog::Stack(_) | Dialog::Header { .. }
				| Dialog::Typeout(_) | Dialog::RouteOut { .. }
				| Dialog::RunPgm(_) | Dialog::Ask(_)
				| Dialog::Set(_)
		)
	}

	/// The dialog for a command in the list, if it has one.
	pub fn for_command(label: &str) -> Option<Dialog> {
		Some(match label {
			"MERGE" | "RELATE" => Dialog::Join(Box::new(
				super::join_dialog::JoinDialog::new(label == "MERGE"),
			)),
			super::stack_dialog::LABEL => Dialog::Stack(Box::default()),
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
			},
			"RUNPGM" => Dialog::RunPgm(String::new()),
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
			Dialog::Typeout(_) => "TYPEOUT: a note in the output",
			Dialog::RouteOut { .. } => "ROUTEOUT: save output",
			Dialog::RunPgm(_) => "RUNPGM: run another program",
			Dialog::Ask(_) => "DIALOG: ask a question",
			Dialog::Set(_) => "SET: options",
		}
	}

	/// The command text, or what is still missing.
	pub fn command(&self) -> Result<String, String> {
		match self {
			Dialog::Stack(d) => d.command(),
			Dialog::Cleaning(d) => d.command(),
			Dialog::Vars(d) => d.0.command(&d.1),
			Dialog::Join(d) => d.command(),
			Dialog::Read(d) => {
				need(&d.path, "a file")?;
				let part = if d.part.is_empty() {
					String::new()
				} else {
					format!(":{}", q(&d.part))
				};
				Ok(format!("READ {{{}}}{part}", d.path.trim()))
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
			Dialog::Tables(d) => {
				need(&d.exposure, "the exposure")?;
				need(&d.outcome, "the outcome")?;
				Ok(format!(
					"TABLES {} {}{}{}{}",
					q(&d.exposure),
					q(&d.outcome),
					opt_strata(&d.strata),
					d.survey.options(),
					if d.force_exact
						&& !d.strata.is_empty() && d.survey.psu.is_empty()
					{
						" EXACT=ON"
					} else {
						""
					}
				))
			}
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
				Dialog::Stack(_) | Dialog::Join(_) => {}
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
			{
				ui.add_space(4.0);
				ui.horizontal(|ui| {
					ui.label(tr("Matched sets (MATCHVAR)"));
					variable_combo(ui, "lr-match", &mut d.match_var, &vars.names(any), true);
				})
				.response
				.on_hover_text(tr("For matched case-control data: conditional logistic regression"));
			}
		}
	}
}

fn freq_command(d: &FreqD) -> Result<String, String> {
	if d.vars.is_empty() && !d.all_except {
		return Err("choose at least one variable".into());
	}
	let names = d.vars.iter().map(|v| q(v)).collect::<Vec<_>>().join(" ");
	let fields = match (d.all_except, names.is_empty()) {
		(true, true) => "*".into(),
		(true, false) => format!("* EXCEPT {names}"),
		_ => names,
	};
	Ok(format!("FREQ {fields}{}{}", opt_strata(&d.strata), d.survey.options()))
}

fn means_command(d: &MeansD) -> Result<String, String> {
	need(&d.var, "a numeric variable")?;
	let base = if d.by.is_empty() {
		format!("MEANS {}", q(&d.var))
	} else {
		format!("MEANS {} {}", q(&d.var), q(&d.by))
	};
	let strata = if d.survey.psu.is_empty() { String::new() } else { opt_strata(&d.strata) };
	Ok(format!("{base}{strata}{}", d.survey.options()))
}

fn model_command(cmd: &str, d: &ModelD) -> Result<String, String> {
	need(&d.outcome, "the outcome")?;
	let mut terms: Vec<String> =
		d.terms.iter()
			.map(|(v, cat)| if *cat { format!("({})", q(v)) } else { q(v) })
			.collect();
	terms.extend(d.extra.split_whitespace().map(str::to_string));
	if terms.is_empty() {
		return Err("choose at least one term".into());
	}
	let mut s = format!("{cmd} {} = {}", q(&d.outcome), terms.join(" "));
	if cmd == "LOGISTIC" && !d.match_var.is_empty() {
		s.push_str(&format!(" MATCHVAR={}", q(&d.match_var)));
	}
	if cmd == "REGRESS" && d.residuals {
		s.push_str(" RESIDUALS");
	}
	if !d.weight.is_empty() {
		s.push_str(&format!(" WEIGHTVAR={}", q(&d.weight)));
	}
	if d.confidence != 95 && d.confidence > 0 {
		s.push_str(&format!(" PVALUE={}%", d.confidence));
	}
	Ok(s)
}

fn km_command(d: &SurvD) -> Result<String, String> {
	need(&d.time, "the time variable")?;
	need(&d.group, "the group variable")?;
	need(&d.status, "the status variable")?;
	need(&d.failure, "the value that means failure")?;
	let w = if d.weight.is_empty() {
		String::new()
	} else {
		format!(" WEIGHTVAR={}", q(&d.weight))
	};
	Ok(format!(
		"KMSURVIVAL {} = {} * {} {}{w}",
		q(&d.time),
		q(&d.group),
		q(&d.status),
		value_lit(&d.failure)
	))
}

fn cox_command(d: &SurvD) -> Result<String, String> {
	need(&d.time, "the time variable")?;
	need(&d.status, "the status variable")?;
	need(&d.failure, "the value that means failure")?;
	if d.terms.is_empty() && d.extended.is_empty() {
		return Err("choose at least one term".into());
	}
	let var = |v: &str, cat: bool| if cat { format!("({})", q(v)) } else { q(v) };
	let mut terms: Vec<String> = d.terms.iter().map(|(v, cat)| var(v, *cat)).collect();
	terms.extend(d.extended.iter().map(|(v, cat, f)| format!("{} :{f}:", var(v, *cat))));
	let w = if d.weight.is_empty() {
		String::new()
	} else {
		format!(" WEIGHTVAR={}", q(&d.weight))
	};
	Ok(format!(
		"COXPH {} = {} * {} {}{}{w}",
		q(&d.time),
		terms.join(" "),
		q(&d.status),
		value_lit(&d.failure),
		opt_strata(&d.strata)
	))
}

fn graph_command(d: &GraphD) -> Result<String, String> {
	need(&d.var, "the variable to graph")?;
	let mut s = format!("GRAPH {}", q(&d.var));
	if d.kind == "Scatter" {
		need(&d.second, "the variable for the vertical axis")?;
		s.push_str(&format!(" {}", q(&d.second)));
	} else if !d.second.is_empty() && d.kind != "Pie" {
		s.push_str(&format!(" * {}", q(&d.second)));
	}
	s.push_str(&format!(" GRAPHTYPE=\"{}\"", d.kind));
	if d.kind == "Epi Curve" {
		s.push_str(&format!(" INTERVAL=\"{} {}\"", d.interval_n.max(1), d.interval_unit));
	}
	s.push_str(&opt_strata(&d.strata));
	if !d.title.trim().is_empty() {
		s.push_str(&format!(" TITLETEXT=\"{}\"", d.title.trim().replace('"', "'")));
	}
	for (key, text) in [("XTITLE", &d.x_title), ("YTITLE", &d.y_title)] {
		if d.kind != "Pie" && !text.trim().is_empty() {
			s.push_str(&format!(" {key}=\"{}\"", text.trim().replace('"', "'")));
		}
	}
	Ok(s)
}

fn write_command(d: &WriteD) -> Result<String, String> {
	need(&d.path, "the file")?;
	let database = d.kind == WriteAs::Database;
	if database {
		need(&d.table, "the table name")?;
	}
	let mode = if d.mode.is_empty() { String::new() } else { format!("{} ", d.mode) };
	let target = if database {
		format!("{{{}}}:{}", d.path.trim(), q(&d.table))
	} else {
		format!("{{{}}}", d.path.trim())
	};
	let vars = if d.vars.is_empty() {
		"*".to_string()
	} else {
		d.vars.iter().map(|v| q(v)).collect::<Vec<_>>().join(" ")
	};
	let format = match d.kind {
		WriteAs::Csv => "Text",
		WriteAs::Excel => "Excel",
		WriteAs::Database => "Epi7",
	};
	Ok(format!("WRITE {mode}\"{format}\" {target} {vars}"))
}

/// Read dialog: its rows.
fn read_rows(ui: &mut egui::Ui, d: &mut ReadD) {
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
	if !d.note.is_empty() {
		ui.label("");
		ui.label(egui::RichText::new(&d.note).weak());
		ui.end_row();
	}
}

/// Tables dialog: its rows.
fn tables_rows(ui: &mut egui::Ui, d: &mut TablesD, vars: &Vars) {
	ui.label(tr("Exposure (risk factor)"));
	variable_combo(ui, "t-exp", &mut d.exposure, &vars.names(any), false);
	ui.end_row();
	ui.label(tr("Outcome"));
	variable_combo(ui, "t-out", &mut d.outcome, &vars.names(any), false);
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

/// TTest dialog: the two measurements, numbers only.
fn ttest_rows(ui: &mut egui::Ui, first: &mut String, second: &mut String, vars: &Vars) {
	ui.label(tr("First measurement"));
	variable_combo(ui, "tt-first", first, &vars.names(numeric), false);
	ui.end_row();
	ui.label(tr("Second measurement"));
	variable_combo(ui, "tt-second", second, &vars.names(numeric), false);
	ui.end_row();
}

/// Means dialog: its rows.
fn means_rows(ui: &mut egui::Ui, d: &mut MeansD, vars: &Vars) {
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
	}
}

/// Logistic / Regress dialog: its rows.
fn model_rows(
	ui: &mut egui::Ui,
	d: &mut ModelD,
	vars: &Vars,
	outcome_kind: fn(&str) -> bool,
	regress: bool,
) {
	ui.label(tr("Outcome"));
	variable_combo(ui, "lr-out", &mut d.outcome, &vars.names(outcome_kind), false);
	ui.end_row();
	ui.label(tr("More terms"));
	ui.add(egui::TextEdit::singleline(&mut d.extra)
		.hint_text(tr("interactions, e.g. VANILLA*SEX")));
	ui.end_row();
	ui.label(tr("Confidence %"));
	ui.add(egui::DragValue::new(&mut d.confidence).range(50..=99));
	ui.end_row();
	weight_row(ui, "lr-weight", &mut d.weight, vars);
	if regress {
		ui.label("");
		ui.checkbox(&mut d.residuals, tr("Residual plots (Q-Q, fitted vs residuals)"));
		ui.end_row();
	}
}

/// Km / Cox dialog: its rows.
fn survival_rows(ui: &mut egui::Ui, d: &mut SurvD, vars: &Vars) {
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
	weight_row(ui, "s-weight", &mut d.weight, vars);
}

/// Graph dialog: its rows.
fn graph_rows(ui: &mut egui::Ui, d: &mut GraphD, vars: &Vars) {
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
fn select_rows(ui: &mut egui::Ui, d: &mut SimpleD, vars: &Vars) {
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

/// HEADER, TYPEOUT, ROUTEOUT, RUNPGM, DIALOG and SET: the command text.
fn output_command(d: &Dialog) -> Result<String, String> {
	match d {
		Dialog::Header { level, text } => {
			need(text, "the heading")?;
			Ok(format!("HEADER {level} \"{}\"", quoted(text)))
		}
		Dialog::Typeout(text) => {
			need(text, "the text")?;
			Ok(format!("TYPEOUT \"{}\"", quoted(text)))
		}
		Dialog::RouteOut { path, append } => {
			need(path, "the file")?;
			let how = if *append { "APPEND" } else { "REPLACE" };
			Ok(format!("ROUTEOUT {{{}}} {how}", path.trim()))
		}
		Dialog::RunPgm(path) => {
			need(path, "the program file")?;
			Ok(format!("RUNPGM {{{}}}", path.trim()))
		}
		Dialog::Ask(d) => {
			need(&d.question, "the question")?;
			let ask = format!("DIALOG \"{}\"", quoted(&d.question));
			Ok(if d.var.trim().is_empty() {
				ask
			} else {
				format!("{ask} {} {}", d.var.trim(), d.kind)
			})
		}
		Dialog::Set(d) => {
			let on = |b: bool| if b { "ON" } else { "OFF" };
			Ok(format!(
				"SET PROCESS = {} MISSING = {} PERCENTS = {} STATISTICS = {}",
				d.process,
				on(d.missing),
				on(d.percents),
				d.statistics
			))
		}
		_ => Err("this window writes no command".into()),
	}
}

/// Summarize dialog: its rows.
fn summarize_rows(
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

/// A quoted text: its own quotes become single ones.
fn quoted(text: &str) -> String {
	text.trim().replace('"', "'")
}

/// Output, program and option windows: their rows.
fn output_rows(ui: &mut egui::Ui, d: &mut Dialog) {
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
			ui.add(egui::TextEdit::singleline(text)
				.hint_text(tr("e.g. Data cleaned on 3 May"))
				.desired_width(300.0));
			ui.end_row();
		}
		Dialog::RouteOut { path, append } => {
			ui.label(tr("Web page"));
			ui.add(egui::TextEdit::singleline(path).desired_width(300.0));
			ui.end_row();
			ui.label(tr("If it exists"));
			ui.horizontal(|ui| {
				ui.radio_value(append, false, tr("Replace"));
				ui.radio_value(append, true, tr("Add to it"));
			});
			ui.end_row();
			ui.label("");
			ui.label(egui::RichText::new(tr(
				"Results after this line also go to the file, until CLOSEOUT.",
			))
			.small()
			.weak());
			ui.end_row();
		}
		Dialog::RunPgm(path) => {
			ui.label(tr("Program file"));
			ui.add(egui::TextEdit::singleline(path)
				.hint_text("~/Documents/EpiInfo/clean.pgm7")
				.desired_width(300.0));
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
fn write_rows(ui: &mut egui::Ui, d: &mut WriteD, vars: &Vars) {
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
fn cox_terms(ui: &mut egui::Ui, d: &mut SurvD, vars: &Vars) {
	ui.add_space(4.0);
	ui.label(egui::RichText::new(tr("Predictors: tick one or more")).heading().size(15.0));
	terms(ui, "cox-terms", &mut d.terms, &vars.names(any), &d.time);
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
	ui.horizontal(|ui| {
		ui.label(tr("Stratify by"));
		variable_combo(ui, "cox-strata", &mut d.strata, &vars.names(any), true);
	});
}

/// Weight and complex sample design: without a PSU the weight counts
/// records (frequency weight); with a PSU it is the survey's sampling weight.
/// Weight and survey design, folded under "More options" until opened (or
/// already filled in): most analyses never need them.
fn survey_rows(ui: &mut egui::Ui, id: &str, d: &mut SurveyD, vars: &Vars) {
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
fn weight_row(ui: &mut egui::Ui, id: &str, weight: &mut String, vars: &Vars) {
	ui.label(tr("Weight"));
	variable_combo(ui, id, weight, &vars.names(numeric), true);
	ui.end_row();
}

/// Replace the selection (character offsets, as used by egui), preserving the rest.
fn insert_field(text: &mut String, range: Option<(usize, usize)>, field: &str) -> usize {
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
pub(super) fn combo(
	ui: &mut egui::Ui,
	id: &str,
	value: &mut String,
	names: &[String],
	optional: bool,
) {
	combo_choices(ui, id, value, names.iter().map(|n| (n.as_str(), None)), optional);
}

pub(super) fn variable_combo(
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
fn combo_choices<'a>(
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
fn checklist(ui: &mut egui::Ui, id: &str, chosen: &mut Vec<String>, names: &[&Variable]) {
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
fn toggle<T>(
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
fn terms(
	ui: &mut egui::Ui,
	id: &str,
	chosen: &mut Vec<(String, bool)>,
	names: &[&Variable],
	exclude: &str,
) {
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
				.num_columns(2)
				.max_col_width(300.0)
				.show(ui, |ui| {
					ui.style_mut().wrap_mode =
						Some(egui::TextWrapMode::Truncate);
					for var in names
						.iter()
						.filter(|v| v.name != exclude && v.matches(&find))
					{
						let n = &var.name;
						let pos = chosen.iter().position(|(c, _)| c == n);
						let mut on = pos.is_some();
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
								|| (n.clone(), false),
								|(c, _)| c.as_str(),
							);
						}
						if let Some(i) =
							chosen.iter().position(|(c, _)| c == n)
						{
							ui.checkbox(&mut chosen[i].1, tr("categories"))
							.on_hover_text(tr(
							"Treat this number as categories: (VAR)",
						));
						} else {
							ui.label("");
						}
						ui.end_row();
					}
				});
		},
	);
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn select_picker_replaces_only_the_selected_variable() {
		let mut text = "အသက် > 18 AND Old = 1".to_string();
		let at = text.find("Old").unwrap();
		let start = text[..at].chars().count();
		insert_field(&mut text, Some((start + 3, start)), "Visit date");
		assert_eq!(text, "အသက် > 18 AND [Visit date] = 1");
	}

	#[test]
	fn names_with_spaces_are_bracketed() {
		assert_eq!(q("AGE"), "AGE");
		assert_eq!(q("Age in years"), "[Age in years]");
		assert_eq!(q("2nd"), "[2nd]");
	}

	#[test]
	fn commands_are_written_as_epi_info_reads_them() {
		let d = Dialog::Tables(TablesD {
			exposure: "VANILLA".into(),
			outcome: "ILL".into(),
			strata: "SEX".into(),
			..Default::default()
		});
		assert_eq!(d.command().unwrap(), "TABLES VANILLA ILL STRATAVAR=SEX");
		let d = Dialog::Freq(FreqD {
			vars: vec!["ILL".into(), "Onset time".into()],
			..Default::default()
		});
		assert_eq!(d.command().unwrap(), "FREQ ILL [Onset time]");
		let d = Dialog::Logistic(ModelD {
			outcome: "ILL".into(),
			terms: vec![("VANILLA".into(), false), ("AGEGROUP".into(), true)],
			extra: "VANILLA*SEX".into(),
			match_var: String::new(),
			confidence: 90,
			weight: String::new(),
			residuals: false,
		});
		assert_eq!(
			d.command().unwrap(),
			"LOGISTIC ILL = VANILLA (AGEGROUP) VANILLA*SEX PVALUE=90%"
		);
		let d = Dialog::Km(SurvD {
			time: "SURVTIME".into(),
			group: "TREATMENT".into(),
			status: "CENSORED".into(),
			failure: "0".into(),
			..Default::default()
		});
		assert_eq!(d.command().unwrap(), "KMSURVIVAL SURVTIME = TREATMENT * CENSORED (0)");
		let d = Dialog::Cox(SurvD {
			time: "T".into(),
			status: "DIED".into(),
			failure: "Yes".into(),
			terms: vec![("CLINIC".into(), true)],
			strata: "SITE".into(),
			..Default::default()
		});
		assert_eq!(d.command().unwrap(), "COXPH T = (CLINIC) * DIED (+) STRATAVAR=SITE");
		let d = Dialog::Cox(SurvD {
			time: "T".into(),
			status: "DIED".into(),
			failure: "1".into(),
			terms: vec![("AGE".into(), false)],
			extended: vec![
				("AGE".into(), false, "LN(T)".into()),
				("CLINIC".into(), true, "T >= 365".into()),
			],
			..Default::default()
		});
		assert_eq!(
			d.command().unwrap(),
			"COXPH T = AGE AGE :LN(T): (CLINIC) :T >= 365: * DIED (1)"
		);
		epi_analysis::program::parse(&d.command().unwrap()).unwrap();
		assert_other_command_syntax();
	}

	fn assert_other_command_syntax() {
		let d = Dialog::Graph(GraphD {
			var: "DATEONSET".into(),
			second: "SEX".into(),
			interval_n: 2,
			interval_unit: "Hours",
			title: "Onset".into(),
			..Default::default()
		});
		assert_eq!(d.command().unwrap(), "GRAPH DATEONSET * SEX GRAPHTYPE=\"Epi Curve\" INTERVAL=\"2 Hours\" TITLETEXT=\"Onset\"");
		// axis labels: written when given, never for a pie
		let mut g = GraphD {
			kind: "Column",
			var: "AGE".into(),
			x_title: "Age group".into(),
			y_title: "Cases".into(),
			..Default::default()
		};
		let c = Dialog::Graph(g.clone()).command().unwrap();
		assert!(c.ends_with(" XTITLE=\"Age group\" YTITLE=\"Cases\""), "{c}");
		epi_analysis::program::parse(&c).unwrap();
		g.kind = "Pie";
		assert!(!Dialog::Graph(g).command().unwrap().contains("XTITLE"));
		let t = Dialog::for_command("TTEST").unwrap();
		assert!(t.command().is_err(), "both measurements are needed");
		let t = Dialog::TTest { first: "BEFORE".into(), second: "AFTER".into() };
		assert_eq!(t.command().unwrap(), "TTEST BEFORE AFTER");
		epi_analysis::program::parse(&t.command().unwrap()).unwrap();
		let d = Dialog::Graph(GraphD {
			kind: "Scatter",
			var: "AGE".into(),
			second: "DOSE".into(),
			..Default::default()
		});
		assert_eq!(d.command().unwrap(), "GRAPH AGE DOSE GRAPHTYPE=\"Scatter\"");
		let d = Dialog::Read(ReadD {
			path: "/data/Sample.mdb".into(),
			part: "Oswego".into(),
			..Default::default()
		});
		assert_eq!(d.command().unwrap(), "READ {/data/Sample.mdb}:Oswego");
		assert_eq!(Dialog::List(SimpleD::default()).command().unwrap(), "LIST *");
		assert_eq!(
			Dialog::List(SimpleD {
				all_except: true,
				vars: vec!["AGE".into(), "SEX".into()],
				..Default::default()
			})
			.command()
			.unwrap(),
			"LIST * EXCEPT AGE SEX"
		);
		let d = Dialog::Means(MeansD {
			var: "NUMCIGAR".into(),
			by: "SEX".into(),
			strata: "STRATA".into(),
			survey: SurveyD { psu: "PSUID".into(), weight: "SAMPW".into() },
		});
		assert_eq!(
			d.command().unwrap(),
			"MEANS NUMCIGAR SEX STRATAVAR=STRATA WEIGHTVAR=SAMPW PSUVAR=PSUID"
		);
	}

	#[test]
	fn missing_fields_are_named() {
		assert_eq!(
			Dialog::Tables(TablesD::default()).command().unwrap_err(),
			"choose the exposure"
		);
		assert!(Dialog::Freq(FreqD::default()).command().is_err());
	}

	/// Statistics dialogs with strata and survey designs.
	fn design_dialogs() -> Vec<Dialog> {
		vec![
			Dialog::Tables(TablesD {
				exposure: "A".into(),
				outcome: "B".into(),
				strata: "C".into(),
				..Default::default()
			}),
			Dialog::Freq(FreqD {
				all_except: false,
				vars: vec!["VAC".into()],
				strata: "S".into(),
				survey: SurveyD { psu: "CLUSTER".into(), weight: "POPW".into() },
			}),
			Dialog::Means(MeansD {
				var: "NUMCIGAR".into(),
				by: "SEX".into(),
				strata: "STRATA".into(),
				survey: SurveyD { psu: "PSUID".into(), weight: "SAMPW".into() },
			}),
			Dialog::Means(MeansD {
				var: "AGE".into(),
				by: "ILL".into(),
				..Default::default()
			}),
			Dialog::Logistic(ModelD {
				outcome: "ILL".into(),
				terms: vec![("VANILLA".into(), false)],
				weight: "COUNT".into(),
				confidence: 90,
				..Default::default()
			}),
			Dialog::Km(SurvD {
				time: "T".into(),
				group: "G".into(),
				status: "S".into(),
				failure: "1".into(),
				weight: "N".into(),
				..Default::default()
			}),
			Dialog::Cox(SurvD {
				time: "T".into(),
				status: "S".into(),
				failure: "1".into(),
				terms: vec![("X".into(), false)],
				weight: "N".into(),
				..Default::default()
			}),
		]
	}

	/// Weighted and matched models, graphs and data commands.
	fn other_dialogs() -> Vec<Dialog> {
		vec![
			Dialog::Freq(FreqD {
				vars: vec!["ILL".into()],
				survey: SurveyD { psu: String::new(), weight: "COUNT".into() },
				..Default::default()
			}),
			Dialog::Regress(ModelD {
				outcome: "Y".into(),
				terms: vec![("X".into(), true)],
				residuals: true,
				confidence: 95,
				..Default::default()
			}),
			Dialog::Logistic(ModelD {
				outcome: "Y".into(),
				terms: vec![("X".into(), false)],
				match_var: "SET".into(),
				confidence: 95,
				..Default::default()
			}),
			Dialog::Km(SurvD {
				time: "T".into(),
				group: "G".into(),
				status: "S".into(),
				failure: "dead".into(),
				..Default::default()
			}),
			Dialog::Cox(SurvD {
				time: "T".into(),
				status: "S".into(),
				failure: "1".into(),
				terms: vec![("X".into(), false)],
				..Default::default()
			}),
			Dialog::Graph(GraphD {
				kind: "Pie",
				var: "SEX".into(),
				second: "ILL".into(),
				..Default::default()
			}),
			Dialog::Sort(SimpleD {
				text: "AGE".into(),
				descending: true,
				..Default::default()
			}),
			Dialog::Select(SimpleD { text: "AGE > 10".into(), ..Default::default() }),
			Dialog::Write(WriteD {
				path: "~/out.csv".into(),
				mode: "REPLACE",
				..Default::default()
			}),
			Dialog::Write(WriteD {
				path: "/data/p.db".into(),
				mode: "APPEND",
				kind: WriteAs::Database,
				table: "Cases".into(),
				vars: vec!["AGE".into(), "Onset date".into()],
				browse: false,
			}),
			Dialog::Header { level: 2, text: "Say \"hi\"".into() },
			Dialog::Typeout("Cleaned".into()),
			Dialog::RouteOut { path: "~/r.html".into(), append: true },
			Dialog::RunPgm("~/clean.pgm7".into()),
			Dialog::Ask(AskD {
				question: "Age?".into(),
				var: "MAXAGE".into(),
				kind: "NUMERIC",
			}),
			Dialog::Ask(AskD { question: "Done".into(), ..Default::default() }),
			Dialog::Set(SetD::default()),
		]
	}

	#[test]
	fn write_dialog_saves_excel_files() {
		let mut d = WriteD {
			path: "/data/out.csv".into(),
			mode: "REPLACE",
			..Default::default()
		};
		d.save_as(WriteAs::Excel);
		assert_eq!(
			write_command(&d).unwrap(),
			"WRITE REPLACE \"Excel\" {/data/out.xlsx} *"
		);
		epi_analysis::program::parse(&write_command(&d).unwrap()).unwrap();
		d.path = "/data/click.csv".into();
		d.follow_ending();
		assert_eq!(d.kind, WriteAs::Csv);
		d.path = "/data/click.xlsx".into();
		d.follow_ending();
		assert_eq!(d.kind, WriteAs::Excel);
	}

	/// Every command a dialog writes must parse.
	#[test]
	fn written_commands_parse() {
		let all = design_dialogs().into_iter().chain(other_dialogs());
		for d in all {
			let c = d.command().unwrap();
			epi_analysis::program::parse(&c).unwrap_or_else(|e| panic!("{c}: {e}"));
		}
	}
}
