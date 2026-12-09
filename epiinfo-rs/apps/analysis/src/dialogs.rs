//! A dialog for each Analysis command, as Epi Info has: pick variables from
//! the current dataset, see the command it will write, then insert it (and
//! run). Building the command text is separate from drawing the dialog, so
//! it is tested without a window.

use eframe::egui;

/// What the dialogs know about the current dataset.
#[derive(Debug, Clone, Default)]
pub struct Vars {
    /// (name, kind): kind is "number", "text", "yes/no", "date", "date-time".
    pub list: Vec<(String, &'static str)>,
    /// Distinct shown values per variable (first 30), for failure values.
    pub values: Vec<(String, Vec<String>)>,
}

/// Epi Info's own bookkeeping fields: not offered in the dialogs.
const SYSTEM_FIELDS: [&str; 5] =
    ["UniqueKey", "GlobalRecordId", "RecStatus", "FKEY", "FirstSaveLogonName"];

impl Vars {
    fn names(&self, keep: fn(&str) -> bool) -> Vec<String> {
        self.list
            .iter()
            .filter(|(n, k)| keep(k) && !SYSTEM_FIELDS.iter().any(|s| s.eq_ignore_ascii_case(n)))
            .map(|(n, _)| n.clone())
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
    pub path: String,
    pub part: String,
    /// Forms/tables/sheets found in the file.
    pub parts: Vec<String>,
    pub note: String,
    /// Choose… was pressed: the window shows the system's file window.
    pub browse: bool,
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
        }
    }
}

pub const GRAPH_TYPES: [&str; 8] =
    ["Epi Curve", "Column", "Bar", "Line", "Area", "Pie", "Scatter", "Box Plot"];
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

/// WRITE: where, how, which variables.
#[derive(Debug, Clone, Default)]
pub struct WriteD {
    pub path: String,
    /// "" (new), "REPLACE", "APPEND"
    pub mode: &'static str,
    /// a database table (.db) instead of CSV
    pub database: bool,
    pub table: String,
    /// empty = all
    pub vars: Vec<String>,
    /// Choose… was pressed: the window shows the system's save window.
    pub browse: bool,
}

#[derive(Debug, Clone)]
pub enum Dialog {
    Read(ReadD),
    Freq(FreqD),
    Summarize { mean: String, group: String, table: String },
    Tables(TablesD),
    Means(MeansD),
    Logistic(ModelD),
    Regress(ModelD),
    Km(SurvD),
    Cox(SurvD),
    Graph(GraphD),
    Select(SimpleD),
    Sort(SimpleD),
    List(SimpleD),
    Write(WriteD),
}

impl Dialog {
    /// The dialog for a command in the list, if it has one.
    pub fn for_command(label: &str) -> Option<Dialog> {
        Some(match label {
            "READ" => Dialog::Read(ReadD::default()),
            "SUMMARIZE" => Dialog::Summarize {
                mean: String::new(),
                group: String::new(),
                table: "Summary".into(),
            },
            "FREQ" => Dialog::Freq(FreqD::default()),
            "TABLES" => Dialog::Tables(TablesD::default()),
            "MEANS" => Dialog::Means(MeansD::default()),
            "LOGISTIC" | "LOGISTIC (matched)" => {
                Dialog::Logistic(ModelD { confidence: 95, ..Default::default() })
            }
            "REGRESS" => Dialog::Regress(ModelD { confidence: 95, ..Default::default() }),
            "KMSURVIVAL" => Dialog::Km(SurvD::default()),
            "COXPH" => Dialog::Cox(SurvD::default()),
            "SELECT" => Dialog::Select(SimpleD::default()),
            "SORT" => Dialog::Sort(SimpleD::default()),
            "LIST" => Dialog::List(SimpleD::default()),
            "WRITE" => Dialog::Write(WriteD {
                path: "~/Documents/EpiInfo/out.csv".into(),
                mode: "REPLACE",
                ..Default::default()
            }),
            g if GRAPH_TYPES.iter().any(|t| t.eq_ignore_ascii_case(g)) || g == "Epi curve" => {
                let kind = GRAPH_TYPES
                    .iter()
                    .find(|t| t.eq_ignore_ascii_case(g))
                    .copied()
                    .unwrap_or("Epi Curve");
                Dialog::Graph(GraphD { kind, ..Default::default() })
            }
            _ => return None,
        })
    }

    pub fn title(&self) -> &'static str {
        match self {
            Dialog::Read(_) => "READ: open data",
            Dialog::Summarize { .. } => "SUMMARIZE: count records",
            Dialog::Freq(_) => "FREQ: frequencies",
            Dialog::Tables(_) => "TABLES: cross-tabulation",
            Dialog::Means(_) => "MEANS",
            Dialog::Logistic(_) => "LOGISTIC: logistic regression",
            Dialog::Regress(_) => "REGRESS: linear regression",
            Dialog::Km(_) => "KMSURVIVAL: Kaplan-Meier",
            Dialog::Cox(_) => "COXPH: Cox regression",
            Dialog::Graph(_) => "GRAPH",
            Dialog::Select(_) => "SELECT records",
            Dialog::Sort(_) => "SORT",
            Dialog::List(_) => "LIST records",
            Dialog::Write(_) => "WRITE: save the data",
        }
    }

    /// The command text, or what is still missing.
    pub fn command(&self) -> Result<String, String> {
        match self {
            Dialog::Read(d) => {
                need(&d.path, "a file")?;
                let part =
                    if d.part.is_empty() { String::new() } else { format!(":{}", q(&d.part)) };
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
            Dialog::Freq(d) => {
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
            Dialog::Tables(d) => {
                need(&d.exposure, "the exposure")?;
                need(&d.outcome, "the outcome")?;
                Ok(format!(
                    "TABLES {} {}{}{}",
                    q(&d.exposure),
                    q(&d.outcome),
                    opt_strata(&d.strata),
                    d.survey.options()
                ))
            }
            Dialog::Means(d) => {
                need(&d.var, "a numeric variable")?;
                let base = if d.by.is_empty() {
                    format!("MEANS {}", q(&d.var))
                } else {
                    format!("MEANS {} {}", q(&d.var), q(&d.by))
                };
                let strata =
                    if d.survey.psu.is_empty() { String::new() } else { opt_strata(&d.strata) };
                Ok(format!("{base}{strata}{}", d.survey.options()))
            }
            Dialog::Logistic(d) | Dialog::Regress(d) => {
                let cmd = if matches!(self, Dialog::Logistic(_)) { "LOGISTIC" } else { "REGRESS" };
                need(&d.outcome, "the outcome")?;
                let mut terms: Vec<String> = d
                    .terms
                    .iter()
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
                if !d.weight.is_empty() {
                    s.push_str(&format!(" WEIGHTVAR={}", q(&d.weight)));
                }
                if d.confidence != 95 && d.confidence > 0 {
                    s.push_str(&format!(" PVALUE={}%", d.confidence));
                }
                Ok(s)
            }
            Dialog::Km(d) => {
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
            Dialog::Cox(d) => {
                need(&d.time, "the time variable")?;
                need(&d.status, "the status variable")?;
                need(&d.failure, "the value that means failure")?;
                if d.terms.is_empty() && d.extended.is_empty() {
                    return Err("choose at least one term".into());
                }
                let var = |v: &str, cat: bool| if cat { format!("({})", q(v)) } else { q(v) };
                let mut terms: Vec<String> = d.terms.iter().map(|(v, cat)| var(v, *cat)).collect();
                terms
                    .extend(d.extended.iter().map(|(v, cat, f)| format!("{} :{f}:", var(v, *cat))));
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
            Dialog::Graph(d) => {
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
                    s.push_str(&format!(
                        " INTERVAL=\"{} {}\"",
                        d.interval_n.max(1),
                        d.interval_unit
                    ));
                }
                s.push_str(&opt_strata(&d.strata));
                if !d.title.trim().is_empty() {
                    s.push_str(&format!(" TITLETEXT=\"{}\"", d.title.trim().replace('"', "'")));
                }
                Ok(s)
            }
            Dialog::Select(d) => Ok(if d.text.trim().is_empty() {
                "SELECT".into()
            } else {
                format!("SELECT {}", d.text.trim())
            }),
            Dialog::Sort(d) => {
                need(&d.text, "a variable to sort by")?;
                Ok(format!("SORT {}{}", q(&d.text), if d.descending { " DESCENDING" } else { "" }))
            }
            Dialog::List(d) => {
                let names = d.vars.iter().map(|v| q(v)).collect::<Vec<_>>().join(" ");
                let fields = match (d.all_except, names.is_empty()) {
                    (true, true) => "*".into(),
                    (true, false) => format!("* EXCEPT {names}"),
                    (false, true) => "*".into(),
                    _ => names,
                };
                Ok(format!("LIST {fields}"))
            }
            Dialog::Write(d) => {
                need(&d.path, "the file")?;
                if d.database {
                    need(&d.table, "the table name")?;
                }
                let mode = if d.mode.is_empty() { String::new() } else { format!("{} ", d.mode) };
                let target = if d.database {
                    format!("{{{}}}:{}", d.path.trim(), q(&d.table))
                } else {
                    format!("{{{}}}", d.path.trim())
                };
                let vars = if d.vars.is_empty() {
                    "*".to_string()
                } else {
                    d.vars.iter().map(|v| q(v)).collect::<Vec<_>>().join(" ")
                };
                Ok(format!(
                    "WRITE {mode}\"{}\" {target} {vars}",
                    if d.database { "Epi7" } else { "Text" }
                ))
            }
        }
    }

    /// Draw the fields.
    pub fn ui(&mut self, ui: &mut egui::Ui, vars: &Vars) {
        // LOGISTIC: a Yes/No or 0/1 outcome; REGRESS: a number
        let outcome_kind: fn(&str) -> bool =
            if matches!(self, Dialog::Regress(_)) { numeric } else { binary_like };
        egui::Grid::new("dialog-grid").num_columns(2).spacing([12.0, 8.0]).show(
            ui,
            |ui| match self {
                Dialog::Read(d) => {
                    ui.label("File");
                    ui.horizontal(|ui| {
                        if ui
                            .button("Choose…")
                            .on_hover_text("Pick the file: CSV, Excel, Epi Info project")
                            .clicked()
                        {
                            d.browse = true;
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut d.path)
                                .hint_text(".csv  .xlsx  .db  .mdb  .accdb")
                                .desired_width(300.0),
                        );
                        if ui
                            .button("Look inside")
                            .on_hover_text("List the forms, tables or sheets")
                            .clicked()
                        {
                            d.look();
                        }
                    });
                    ui.end_row();
                    if !d.parts.is_empty() {
                        ui.label("Form / table");
                        combo(ui, "read-part", &mut d.part, &d.parts, true);
                        ui.end_row();
                    }
                    if !d.note.is_empty() {
                        ui.label("");
                        ui.label(egui::RichText::new(&d.note).weak());
                        ui.end_row();
                    }
                }
                Dialog::Summarize { mean, group, table } => {
                    ui.label("Group by");
                    combo(ui, "summary-group", group, &vars.names(any), true);
                    ui.end_row();
                    ui.label("Also average");
                    combo(ui, "summary-mean", mean, &vars.names(numeric), true);
                    ui.end_row();
                    ui.label("Output table");
                    ui.text_edit_singleline(table);
                    ui.end_row();
                }
                Dialog::Freq(d) => {
                    ui.checkbox(&mut d.all_except, "All except selected");
                    ui.end_row();
                    ui.label("Variables");
                    checklist(ui, "freq-vars", &mut d.vars, &vars.names(any));
                    ui.end_row();
                    ui.label(if d.survey.psu.is_empty() { "Stratify by" } else { "Design strata" });
                    combo(ui, "freq-strata", &mut d.strata, &vars.names(any), true);
                    ui.end_row();
                    survey_rows(ui, "freq", &mut d.survey, vars);
                }
                Dialog::Tables(d) => {
                    ui.label("Exposure");
                    combo(ui, "t-exp", &mut d.exposure, &vars.names(any), false);
                    ui.end_row();
                    ui.label("Outcome");
                    combo(ui, "t-out", &mut d.outcome, &vars.names(any), false);
                    ui.end_row();
                    ui.label(if d.survey.psu.is_empty() { "Stratify by" } else { "Design strata" });
                    combo(ui, "t-strata", &mut d.strata, &vars.names(any), true);
                    ui.end_row();
                    survey_rows(ui, "tables", &mut d.survey, vars);
                }
                Dialog::Means(d) => {
                    ui.label("Means of");
                    combo(ui, "m-var", &mut d.var, &vars.names(numeric), false);
                    ui.end_row();
                    ui.label("Grouped by");
                    combo(ui, "m-by", &mut d.by, &vars.names(any), true);
                    ui.end_row();
                    survey_rows(ui, "means", &mut d.survey, vars);
                    if !d.survey.psu.is_empty() {
                        ui.label("Design strata");
                        combo(ui, "m-strata", &mut d.strata, &vars.names(any), true);
                        ui.end_row();
                    }
                }
                Dialog::Logistic(d) | Dialog::Regress(d) => {
                    ui.label("Outcome");
                    combo(ui, "lr-out", &mut d.outcome, &vars.names(outcome_kind), false);
                    ui.end_row();
                    ui.label("More terms");
                    ui.add(
                        egui::TextEdit::singleline(&mut d.extra)
                            .hint_text("interactions, e.g. VANILLA*SEX"),
                    );
                    ui.end_row();
                    ui.label("Confidence %");
                    ui.add(egui::DragValue::new(&mut d.confidence).range(50..=99));
                    ui.end_row();
                    weight_row(ui, "lr-weight", &mut d.weight, vars);
                }
                Dialog::Km(d) | Dialog::Cox(d) => {
                    ui.label("Time");
                    combo(ui, "s-time", &mut d.time, &vars.names(numeric), false);
                    ui.end_row();
                    ui.label("Status (censoring)");
                    combo(ui, "s-status", &mut d.status, &vars.names(any), false);
                    ui.end_row();
                    ui.label("Failure value");
                    let suggestions = vars.values_of(&d.status).to_vec();
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut d.failure)
                                .desired_width(90.0)
                                .hint_text("1"),
                        );
                        for v in suggestions.iter().take(6) {
                            if ui.small_button(v).clicked() {
                                d.failure = v.clone();
                            }
                        }
                    });
                    ui.end_row();
                    weight_row(ui, "s-weight", &mut d.weight, vars);
                }
                Dialog::Graph(d) => {
                    ui.label("Type");
                    egui::ComboBox::from_id_salt("g-type").selected_text(d.kind).show_ui(
                        ui,
                        |ui| {
                            for t in GRAPH_TYPES {
                                ui.selectable_value(&mut d.kind, t, t);
                            }
                        },
                    );
                    ui.end_row();
                    let (main_label, keep): (&str, fn(&str) -> bool) = match d.kind {
                        "Epi Curve" => ("Date or time", time_like),
                        "Scatter" => ("Horizontal (x)", numeric),
                        "Box Plot" => ("Number", numeric),
                        _ => ("Variable", any),
                    };
                    ui.label(main_label);
                    combo(ui, "g-var", &mut d.var, &vars.names(keep), false);
                    ui.end_row();
                    match d.kind {
                        "Pie" => {}
                        "Scatter" => {
                            ui.label("Vertical (y)");
                            combo(ui, "g-second", &mut d.second, &vars.names(numeric), false);
                            ui.end_row();
                        }
                        _ => {
                            ui.label(if d.kind == "Epi Curve" { "Stack by" } else { "Split by" });
                            combo(ui, "g-second", &mut d.second, &vars.names(any), true);
                            ui.end_row();
                        }
                    }
                    if d.kind == "Epi Curve" {
                        ui.label("Interval");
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
                        ui.label("One graph per");
                        combo(ui, "g-strata", &mut d.strata, &vars.names(any), true);
                        ui.end_row();
                    }
                    ui.label("Title");
                    ui.text_edit_singleline(&mut d.title);
                    ui.end_row();
                }
                Dialog::Select(d) => {
                    let id = ui.make_persistent_id("select-condition");
                    let names = vars.names(any);
                    if !names.is_empty() {
                        ui.label("Variable");
                        let mut picked = String::new();
                        combo(ui, "select-variable", &mut picked, &names, false);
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
                    ui.label("Keep records where");
                    ui.add(
                        egui::TextEdit::singleline(&mut d.text)
                            .id(id)
                            .hint_text("Leave empty for all records")
                            .desired_width(340.0),
                    );
                    ui.end_row();
                }
                Dialog::Sort(d) => {
                    ui.label("Sort by");
                    combo(ui, "sort-var", &mut d.text, &vars.names(any), false);
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut d.descending, "Descending");
                    ui.end_row();
                }
                Dialog::List(d) => {
                    ui.checkbox(&mut d.all_except, "All except selected");
                    ui.end_row();
                    ui.label("Variables");
                    checklist(ui, "list-vars", &mut d.vars, &vars.names(any));
                    ui.end_row();
                }
                Dialog::Write(d) => {
                    ui.label("Save as");
                    ui.horizontal(|ui| {
                        if ui.radio(!d.database, "CSV file").clicked() {
                            d.database = false;
                            if d.path.ends_with(".db") {
                                d.path = format!("{}.csv", d.path.trim_end_matches(".db"));
                            }
                        }
                        if ui.radio(d.database, "Database table (.db)").clicked() {
                            d.database = true;
                            if d.path.ends_with(".csv") {
                                d.path = format!("{}.db", d.path.trim_end_matches(".csv"));
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("File");
                    ui.horizontal(|ui| {
                        if ui.button("Choose…").on_hover_text("Pick where to write").clicked() {
                            d.browse = true;
                        }
                        ui.add(egui::TextEdit::singleline(&mut d.path).desired_width(300.0));
                    });
                    ui.end_row();
                    if d.database {
                        ui.label("Table");
                        ui.add(
                            egui::TextEdit::singleline(&mut d.table)
                                .hint_text("e.g. Cases")
                                .desired_width(200.0),
                        );
                        ui.end_row();
                    }
                    ui.label("If it exists");
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut d.mode, "REPLACE", "Replace");
                        ui.radio_value(&mut d.mode, "APPEND", "Add records");
                        ui.radio_value(&mut d.mode, "", "Stop");
                    });
                    ui.end_row();
                    ui.label("Variables");
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(
                                "none ticked = all; only selected records are written",
                            )
                            .small()
                            .weak(),
                        );
                        checklist(ui, "write-vars", &mut d.vars, &vars.names(any));
                    });
                    ui.end_row();
                }
            },
        );
        // survival terms and models' match variable below the grid
        match self {
            Dialog::Km(d) => {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Group (curves)");
                    combo(ui, "km-group", &mut d.group, &vars.names(any), false);
                });
            }
            Dialog::Cox(d) => {
                ui.add_space(4.0);
                ui.label("Terms");
                terms(ui, "cox-terms", &mut d.terms, &vars.names(any), &d.time);
                ui.add_space(4.0);
                ui.label("Extended terms (a term times a function of time)")
                    .on_hover_text("For hazards that change over time: the term is multiplied by the function at each failure time. The function may use only the time variable.");
                let mut remove = None;
                for (i, (v, cat, f)) in d.extended.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(if *cat {
                            format!("({v}) × {f}")
                        } else {
                            format!("{v} × {f}")
                        });
                        if ui.small_button("Remove").clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    d.extended.remove(i);
                }
                ui.horizontal(|ui| {
                    combo(ui, "cox-ext-var", &mut d.ext_var, &vars.names(any), true);
                    let hint = if d.time.is_empty() {
                        "LN(time)".to_string()
                    } else {
                        format!("LN({})", d.time)
                    };
                    ui.add(
                        egui::TextEdit::singleline(&mut d.ext_fn)
                            .hint_text(hint)
                            .desired_width(160.0),
                    );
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
                    ui.label("Stratify by");
                    combo(ui, "cox-strata", &mut d.strata, &vars.names(any), true);
                });
            }
            Dialog::Logistic(d) | Dialog::Regress(d) => {
                ui.add_space(4.0);
                ui.label("Terms (tick to include; \"categories\" treats a number as groups)");
                terms(ui, "lr-terms", &mut d.terms, &vars.names(any), &d.outcome);
            }
            _ => {}
        }
        if let Dialog::Logistic(d) = self {
            {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Matched sets (MATCHVAR)");
                    combo(ui, "lr-match", &mut d.match_var, &vars.names(any), true);
                })
                .response
                .on_hover_text("For matched case-control data: conditional logistic regression");
            }
        }
    }
}

/// Weight and complex sample design: without a PSU the weight counts
/// records (frequency weight); with a PSU it is the survey's sampling weight.
fn survey_rows(ui: &mut egui::Ui, id: &str, d: &mut SurveyD, vars: &Vars) {
    ui.label("Weight");
    combo(ui, &format!("{id}-weight"), &mut d.weight, &vars.names(numeric), true);
    ui.end_row();
    ui.label("");
    ui.label(
        egui::RichText::new(if d.psu.is_empty() {
            "a record counts this many times (e.g. a column of counts)"
        } else {
            "the survey's sampling weight"
        })
        .small()
        .weak(),
    );
    ui.end_row();
    ui.label("PSU (cluster)");
    combo(ui, &format!("{id}-psu"), &mut d.psu, &vars.names(any), true);
    ui.end_row();
    ui.label("");
    ui.label(
        egui::RichText::new("complex sample: cluster or stratified surveys; leave empty otherwise")
            .small()
            .weak(),
    );
    ui.end_row();
}

/// A weight picker for the models: frequency weights.
fn weight_row(ui: &mut egui::Ui, id: &str, weight: &mut String, vars: &Vars) {
    ui.label("Weight");
    combo(ui, id, weight, &vars.names(numeric), true);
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

/// A variable picker; free text when there is no dataset yet.
fn combo(ui: &mut egui::Ui, id: &str, value: &mut String, names: &[String], optional: bool) {
    if names.is_empty() {
        ui.add(egui::TextEdit::singleline(value).hint_text("variable name").desired_width(220.0));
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
    egui::ComboBox::from_id_salt(id).width(220.0).selected_text(shown).show_ui(ui, |ui| {
        if optional {
            ui.selectable_value(value, String::new(), "(none)");
        }
        for n in names {
            ui.selectable_value(value, n.clone(), n);
        }
    });
}

/// Tick several variables, in the dataset's order.
fn checklist(ui: &mut egui::Ui, id: &str, chosen: &mut Vec<String>, names: &[String]) {
    if names.is_empty() {
        let mut text = chosen.join(" ");
        if ui
            .add(
                egui::TextEdit::singleline(&mut text)
                    .hint_text("variable names, separated by spaces"),
            )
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
                for n in names {
                    let mut on = chosen.contains(n);
                    if ui.checkbox(&mut on, n).changed() {
                        if on {
                            chosen.push(n.clone());
                            chosen.sort_by_key(|c| names.iter().position(|x| x == c));
                        } else {
                            chosen.retain(|c| c != n);
                        }
                    }
                }
            });
        },
    );
}

/// Model terms: tick a variable to include it; "categories" writes (VAR).
fn terms(
    ui: &mut egui::Ui,
    id: &str,
    chosen: &mut Vec<(String, bool)>,
    names: &[String],
    exclude: &str,
) {
    if names.is_empty() {
        let mut text = chosen
            .iter()
            .map(|(v, c)| if *c { format!("({v})") } else { v.clone() })
            .collect::<Vec<_>>()
            .join(" ");
        if ui.add(egui::TextEdit::singleline(&mut text).hint_text("AGE (AGEGROUP) SEX")).changed() {
            *chosen = text
                .split_whitespace()
                .map(|t| (t.trim_matches(|c| c == '(' || c == ')').to_string(), t.starts_with('(')))
                .collect();
        }
        return;
    }
    egui::ScrollArea::vertical().id_salt(id).min_scrolled_height(180.0).max_height(200.0).show(
        ui,
        |ui| {
            egui::Grid::new(format!("{id}-grid")).num_columns(2).show(ui, |ui| {
                for n in names.iter().filter(|n| n.as_str() != exclude) {
                    let pos = chosen.iter().position(|(c, _)| c == n);
                    let mut on = pos.is_some();
                    if ui.checkbox(&mut on, n).changed() {
                        if on {
                            chosen.push((n.clone(), false));
                            chosen.sort_by_key(|(c, _)| names.iter().position(|x| x == c));
                        } else {
                            chosen.retain(|(c, _)| c != n);
                        }
                    }
                    if let Some(i) = chosen.iter().position(|(c, _)| c == n) {
                        ui.checkbox(&mut chosen[i].1, "categories")
                            .on_hover_text("Treat this number as categories: (VAR)");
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
        let d = Dialog::Graph(GraphD {
            var: "DATEONSET".into(),
            second: "SEX".into(),
            interval_n: 2,
            interval_unit: "Hours",
            title: "Onset".into(),
            ..Default::default()
        });
        assert_eq!(d.command().unwrap(), "GRAPH DATEONSET * SEX GRAPHTYPE=\"Epi Curve\" INTERVAL=\"2 Hours\" TITLETEXT=\"Onset\"");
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

    /// Every command a dialog writes must parse.
    #[test]
    fn written_commands_parse() {
        let all = [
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
            Dialog::Means(MeansD { var: "AGE".into(), by: "ILL".into(), ..Default::default() }),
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
            Dialog::Freq(FreqD {
                vars: vec!["ILL".into()],
                survey: SurveyD { psu: String::new(), weight: "COUNT".into() },
                ..Default::default()
            }),
            Dialog::Regress(ModelD {
                outcome: "Y".into(),
                terms: vec![("X".into(), true)],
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
            Dialog::Sort(SimpleD { text: "AGE".into(), descending: true, ..Default::default() }),
            Dialog::Select(SimpleD { text: "AGE > 10".into(), ..Default::default() }),
            Dialog::Write(WriteD {
                path: "~/out.csv".into(),
                mode: "REPLACE",
                ..Default::default()
            }),
            Dialog::Write(WriteD {
                path: "/data/p.db".into(),
                mode: "APPEND",
                database: true,
                table: "Cases".into(),
                vars: vec!["AGE".into(), "Onset date".into()],
                browse: false,
            }),
        ];
        for d in all {
            let c = d.command().unwrap();
            epi_analysis::program::parse(&c).unwrap_or_else(|e| panic!("{c}: {e}"));
        }
    }
}
