//! Design mode: make a project and forms, add pages and fields, change
//! them, with a live preview. A plain list of fields per page (no
//! drag-and-drop): simple and tidy. Once a form has records, a field's
//! name and type are locked and fields with data cannot be deleted
//! (epi_data::project explains why when asked).

use crate::model::Entry;
use eframe::egui;
use epi_data::project::{comment_code, FieldDef, FieldType, Form, RuleKind};

/// The field being edited, as typed.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    /// None: a new field.
    pub field_id: Option<i64>,
    pub name: String,
    pub prompt: String,
    pub kind: FieldType,
    pub required: bool,
    pub unique: bool,
    pub read_only: bool,
    pub repeat_last: bool,
    pub lower: String,
    pub upper: String,
    pub max_length: String,
    /// One choice per line.
    pub choices: String,
    /// Rules, as expressions (empty = none).
    pub show_if: String,
    pub calculate: String,
    pub check: String,
    pub check_message: String,
    pub default: String,
    /// The "show only if" builder's rows (field, comparison, value).
    pub conditions: Vec<(String, &'static str, String)>,
    /// Related form fields: the form the button opens (made if new).
    pub related: String,
    /// The name follows the question until it is typed by hand.
    pub name_auto: bool,
    /// Shown beside the previous question (same line on the page).
    pub beside: bool,
    pub group_columns: Option<usize>,
    /// Where the field is on the page (kept as Epi Info keeps it).
    pub top: f64,
    pub left: f64,
    /// Put the cursor in the question box (a new field just started).
    pub focus: bool,
}

/// A field name from the question, as Epi Info makes it: the words joined
/// with capitals ("What is your age?" → WhatIsYourAge), only letters and
/// digits (A–Z), "N" in front of a leading digit, at most 40 characters,
/// and a number added if the form has the name already. A question with
/// no Latin letters (e.g. Burmese) gives Field, Field1, …
pub fn name_from_question(question: &str, taken: &[String]) -> String {
    let mut name: String = question
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            let first = c.next().unwrap().to_ascii_uppercase();
            std::iter::once(first).chain(c).collect::<String>()
        })
        .collect();
    if name.is_empty() {
        name = "Field".into();
    }
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        name.insert(0, 'N');
    }
    name.truncate(40);
    if epi_data::project::check_name(&name).is_err() {
        name = format!("F{name}"); // a reserved word such as Date
    }
    let used = |n: &str| taken.iter().any(|t| t.eq_ignore_ascii_case(n));
    if !used(&name) {
        return name;
    }
    (1..).map(|k| format!("{name}{k}")).find(|n| !used(n)).unwrap()
}

/// The comparisons the builder offers: (label, operator).
const OPS: [(&str, &str); 6] = [
    ("is", "="),
    ("is not", "<>"),
    ("more than", ">"),
    ("at least", ">="),
    ("less than", "<"),
    ("at most", "<="),
];

/// One builder row as an expression, e.g. Ill = (+), Sex = "2", Age >= 12.
pub fn condition_text(form: &Form, field: &str, op: &str, value: &str) -> Option<String> {
    let f = form.field(field)?;
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    let lit = match f.def.kind {
        FieldType::YesNo | FieldType::Checkbox => {
            if v == "Yes" {
                "(+)".into()
            } else {
                "(-)".into()
            }
        }
        FieldType::Number => v.parse::<f64>().ok()?.to_string(),
        FieldType::Option => f.def.choices.iter().position(|c| c == v)?.to_string(),
        FieldType::CommentLegal => format!("\"{}\"", comment_code(v)),
        _ => format!("\"{}\"", v.replace('"', "")),
    };
    Some(format!("{} {op} {lit}", f.def.name))
}

impl Draft {
    pub fn new_field() -> Draft {
        Draft {
            field_id: None,
            name: String::new(),
            prompt: String::new(),
            kind: FieldType::Text,
            required: false,
            unique: false,
            read_only: false,
            repeat_last: false,
            lower: String::new(),
            upper: String::new(),
            max_length: String::new(),
            choices: String::new(),
            show_if: String::new(),
            calculate: String::new(),
            check: String::new(),
            check_message: String::new(),
            default: String::new(),
            conditions: Vec::new(),
            related: String::new(),
            name_auto: true,
            focus: true,
            beside: false,
            group_columns: None,
            top: 0.0,
            left: 0.0,
        }
    }

    /// Load the field's rules from the project's list.
    pub fn with_rules(mut self, rules: &[epi_data::project::Rule]) -> Draft {
        for r in rules.iter().filter(|r| r.field.eq_ignore_ascii_case(&self.name)) {
            match r.kind {
                RuleKind::ShowIf => self.show_if = r.expression.clone(),
                RuleKind::Calculate => self.calculate = r.expression.clone(),
                RuleKind::Check => {
                    self.check = r.expression.clone();
                    self.check_message = r.message.clone();
                }
                RuleKind::Default => self.default = r.expression.clone(),
            }
        }
        self
    }

    /// The rules as (kind, expression, message); empty expressions remove.
    pub fn rules(&self) -> Vec<(RuleKind, String, String)> {
        vec![
            (RuleKind::ShowIf, self.show_if.trim().to_string(), String::new()),
            (RuleKind::Calculate, self.calculate.trim().to_string(), String::new()),
            (RuleKind::Check, self.check.trim().to_string(), self.check_message.trim().to_string()),
            (RuleKind::Default, self.default.trim().to_string(), String::new()),
        ]
    }

    /// A problem with the rules as typed (each must be a valid expression).
    pub fn rules_problem(&self) -> Option<String> {
        for (k, e, m) in self.rules() {
            if e.is_empty() {
                continue;
            }
            if let Err(err) = epi_analysis::program::parse_expr(&e) {
                let what = match k {
                    RuleKind::ShowIf => "Show only if",
                    RuleKind::Calculate => "Calculated as",
                    RuleKind::Check => "Check",
                    RuleKind::Default => "Starts as",
                };
                return Some(format!("{what}: {}", err.message));
            }
            if k == RuleKind::Check && m.is_empty() {
                return Some("Check: write the message to show when it fails".into());
            }
        }
        None
    }

    pub fn of(field_id: i64, d: &FieldDef) -> Draft {
        Draft {
            field_id: Some(field_id),
            name: d.name.clone(),
            prompt: d.prompt.clone(),
            kind: d.kind,
            required: d.required,
            unique: d.unique,
            read_only: d.read_only,
            repeat_last: d.repeat_last,
            group_columns: d.group_columns,
            lower: d.lower.clone().unwrap_or_default(),
            upper: d.upper.clone().unwrap_or_default(),
            max_length: d.max_length.map(|m| m.to_string()).unwrap_or_default(),
            choices: if d.kind == FieldType::Grid {
                d.grid.iter().map(grid_column_line).collect::<Vec<_>>().join("\n")
            } else if d.kind == FieldType::Codes {
                d.code_table.iter().map(|r| r.join("\t")).collect::<Vec<_>>().join("\n")
            } else {
                d.choices.join("\n")
            },
            related: d.related.clone().or_else(|| d.mirror_of.clone()).unwrap_or_default(),
            name_auto: false,
            focus: false,
            top: d.top,
            left: d.left,
            ..Draft::new_field()
        }
    }

    /// The field definition, or what is wrong with the draft.
    pub fn def(&self) -> Result<FieldDef, String> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(if self.prompt.trim().is_empty() {
                "type the question".into()
            } else {
                "give the field a name (letters, digits, _; e.g. Age)".into()
            });
        }
        epi_data::project::check_name(name)?;
        let mut d = FieldDef::new(
            name,
            if self.prompt.trim().is_empty() { name } else { self.prompt.trim() },
            self.kind,
        );
        d.unique = self.unique && matches!(self.kind, FieldType::Text | FieldType::Uppercase);
        d.required = self.required && self.kind.has_data();
        d.read_only = self.read_only || self.kind == FieldType::AutoId;
        (d.top, d.left) = (self.top, self.left);
        d.repeat_last = self.repeat_last
            && self.kind.has_data()
            && !matches!(self.kind, FieldType::Image | FieldType::AutoId);
        let opt = |s: &str| (!s.trim().is_empty()).then(|| s.trim().to_string());
        match self.kind {
            FieldType::Number => {
                for (what, v) in [("minimum", &self.lower), ("maximum", &self.upper)] {
                    if !v.trim().is_empty() && v.trim().parse::<f64>().is_err() {
                        return Err(format!("the {what} must be a number"));
                    }
                }
                (d.lower, d.upper) = (opt(&self.lower), opt(&self.upper));
            }
            FieldType::Date => {
                for (what, v) in [("earliest", &self.lower), ("latest", &self.upper)] {
                    if !v.trim().is_empty() && epi_data::Date::parse(v).is_none() {
                        return Err(format!("the {what} date must be a date, e.g. 2026-01-01"));
                    }
                }
                (d.lower, d.upper) = (opt(&self.lower), opt(&self.upper));
            }
            FieldType::Text | FieldType::Uppercase | FieldType::Multiline => {
                if !self.max_length.trim().is_empty() {
                    d.max_length =
                        Some(self.max_length.trim().parse().map_err(|_| {
                            "the maximum length must be a whole number".to_string()
                        })?);
                }
            }
            FieldType::Option | FieldType::LegalValues | FieldType::CommentLegal => {
                d.choices = self
                    .choices
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_string)
                    .collect();
                if d.choices.is_empty() {
                    return Err("type the choices, one per line".into());
                }
                if self.kind == FieldType::CommentLegal
                    && d.choices.iter().any(|c| !c.contains('-'))
                {
                    return Err("comment legal choices are \"code- meaning\", e.g. 1- Male".into());
                }
            }
            FieldType::Grid => {
                d.grid = parse_grid_columns(&self.choices)?;
                if d.grid.is_empty() {
                    return Err("type the columns, one per line, e.g. Medicine, Dose: number, Started: date".into());
                }
            }
            FieldType::Mirror => {
                let src = self.related.trim();
                if src.is_empty() {
                    return Err("choose the field whose answer it shows".into());
                }
                d.mirror_of = Some(src.to_string());
            }
            FieldType::Codes => {
                d.code_table = parse_code_table(&self.choices);
                if d.code_table.len() < 2 {
                    return Err("type the code table: a heading line (this field, then the fields it fills), then one line per choice".into());
                }
                let w = d.code_table[0].len();
                if let Some(k) = d.code_table.iter().position(|r| r.len() != w) {
                    return Err(format!(
                        "line {} has {} parts; the heading has {w}",
                        k + 1,
                        d.code_table[k].len()
                    ));
                }
            }
            FieldType::Group => {
                d.group_columns = self.group_columns;
                d.choices = self
                    .choices
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_string)
                    .collect();
                if d.choices.is_empty() {
                    return Err("tick the questions that go in the box".into());
                }
            }
            FieldType::Related => {
                let t = self.related.trim();
                if t.is_empty() {
                    return Err(
                        "choose the form the button opens, or type a new form's name".into()
                    );
                }
                epi_data::project::check_name(t)?;
                d.related = Some(t.to_string());
            }
            _ => {}
        }
        Ok(d)
    }
}

/// Design state.
pub struct Designer {
    pub draft: Draft,
    pub page: usize,
    pub page_name: String,
    pub new_form: String,
    pub new_project: String,
    pub clinic: bool,
    pub new_project_form: String,
    pub message: String,
    /// Why the last Create failed, shown under the button.
    pub create_error: Option<String>,
    /// A project file that already exists at the name typed (offer to open it).
    pub existing: Option<String>,
    /// What the preview holds (not saved anywhere).
    pub preview: Vec<String>,
    /// A permanent removal to confirm (the app asks).
    pub ask: Option<Ask>,
    /// The Templates list is open.
    pub templates_open: bool,
    /// Name for saving a template.
    pub template_name: String,
    /// A file to choose in the system's window: "template" or "sheet".
    pub import_draft: Option<Draft>,
    pub list_import: Option<crate::list_import::Import>,
    pub want_file: Option<&'static str>,
    /// A form about to be made from a spreadsheet.
    pub sheet: Option<SheetPlan>,
    /// A form just made: open it.
    pub switch_to: Option<String>,
    /// The field as last opened or saved, to tell whether it was changed.
    pub original: Option<Draft>,
}

/// A form to make from a spreadsheet, waiting for "Make".
pub struct SheetPlan {
    pub file: std::path::PathBuf,
    pub form_name: String,
    pub template: crate::templates::Template,
    /// A design sheet (questions) rather than a line list (data).
    pub design: bool,
    pub data: epi_data::Dataset,
    pub bring_rows: bool,
}

/// Removals that cannot be undone; the app confirms them first.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    /// field id, its name, records with a value
    DeleteFieldData(i64, String, usize),
    DeleteForm(String),
}

/// The first project name not taken yet: survey.db, survey2.db, ...
pub fn free_project_name() -> String {
    let here = std::env::current_dir().unwrap_or_default();
    (1..1000)
        .map(|n| {
            if n == 1 {
                "~/Documents/EpiInfo/survey.db".to_string()
            } else {
                format!("~/Documents/EpiInfo/survey{n}.db")
            }
        })
        .find(|p| !epi_data::resolve(&here, p).exists())
        .unwrap_or_else(|| "~/Documents/EpiInfo/new.db".into())
}

impl Default for Designer {
    fn default() -> Self {
        Designer {
            draft: Draft::new_field(),
            page: 0,
            page_name: String::new(),
            new_form: String::new(),
            new_project: free_project_name(),
            clinic: false,
            new_project_form: "Cases".into(),
            message: String::new(),
            create_error: None,
            existing: None,
            preview: Vec::new(),
            ask: None,
            templates_open: false,
            template_name: String::new(),
            import_draft: None,
            list_import: None,
            want_file: None,
            sheet: None,
            switch_to: None,
            original: None,
        }
    }
}

impl Designer {
    /// Start editing a field (or a new one); remember it as it was.
    pub fn open(&mut self, draft: Draft) {
        self.original = draft.field_id.map(|_| Draft { focus: false, ..draft.clone() });
        self.draft = draft;
    }

    /// Something typed here is not in the project yet: a new question
    /// with words in it, or an existing field changed.
    pub fn changed(&self) -> bool {
        match (&self.original, self.draft.field_id) {
            (Some(o), Some(_)) => &Draft { focus: false, ..self.draft.clone() } != o,
            _ => !self.draft.prompt.trim().is_empty() || !self.draft.name.trim().is_empty(),
        }
    }
}

/// Save what is being edited, as Epi Info's OK button does: add a new
/// field to the page, or save the changes to an existing one. Err says
/// why it cannot be saved yet; nothing is half-saved.
pub fn save_draft(e: &mut Entry, d: &mut Designer) -> Result<String, String> {
    let def = d.draft.def().and_then(|f| match d.draft.rules_problem() {
        Some(p) => Err(p),
        None => Ok(f),
    });
    let mut def = def?;
    let form = e.form.clone();
    let msg = match d.draft.field_id {
        None => {
            let page_id = form.pages.get(d.page).map(|p| p.page_id).ok_or("add a page first")?;
            place(&form, page_id, None, d.draft.beside, &mut def);
            let f = make_target(e, &def)
                .and_then(|_| e.project.add_field(&form.name, page_id, &def))
                .and_then(|f| save_rules(e, &f.def.name, &d.draft).map(|_| f))
                .map_err(|err| err.to_string())?;
            // the next question, same type, cursor ready
            d.open(Draft { kind: def.kind, ..Draft::new_field() });
            format!("{} added. Next question:", f.def.name)
        }
        Some(id) => {
            if let Some(pg) = form.fields.iter().find(|f| f.field_id == id).map(|f| f.page_id) {
                place(&form, pg, Some(id), d.draft.beside, &mut def);
            }
            let mut warning = String::new();
            if let Some(old) =
                form.fields.iter().find(|f| f.field_id == id && f.def.name != def.name)
            {
                let code = e.project.foreign_check_code(&form).map_err(|err| err.to_string())?;
                let lines: Vec<_> = code
                    .lines()
                    .enumerate()
                    .filter(|(_, line)| epi_data::project::mentions(line, &old.def.name))
                    .map(|(n, _)| (n + 1).to_string())
                    .collect();
                if !lines.is_empty() {
                    warning = format!(
                        ". Review {} in check code on lines {}",
                        old.def.name,
                        lines.join(", ")
                    );
                }
            }
            make_target(e, &def)
                .and_then(|_| e.project.update_field(&form, id, &def))
                .and_then(|_| save_rules(e, &def.name, &d.draft))
                .map_err(|err| err.to_string())?;
            d.original = Some(Draft { focus: false, ..d.draft.clone() });
            format!("{} saved{warning}", def.name)
        }
    };
    let _ = e.reload();
    Ok(msg)
}

/// Leaving the field (another field, another page, Enter data, closing):
/// save it if it changed. false: it cannot be saved yet, so stay; the
/// message says why and offers Discard.
pub fn leave(e: &mut Entry, d: &mut Designer) -> bool {
    if !d.changed() {
        return true;
    }
    match save_draft(e, d) {
        Ok(m) => {
            d.message = m;
            true
        }
        Err(m) => {
            d.message = format!("Not saved yet: {m}. Finish it, or press Discard changes.");
            false
        }
    }
}

/// Put the field back as it is in the project (or clear a new one).
pub fn discard(e: &Entry, d: &mut Designer) {
    let form = &e.form;
    let back =
        d.draft.field_id.and_then(|id| form.fields.iter().position(|f| f.field_id == id)).map(
            |idx| {
                let f = &form.fields[idx];
                let rules = e.project.rules(form).unwrap_or_default();
                let mut dr = Draft::of(f.field_id, &f.def).with_rules(&rules);
                dr.beside = epi_data::project::beside_previous(form, idx);
                dr
            },
        );
    d.open(back.unwrap_or_else(Draft::new_field));
    d.message = "Changes discarded".into();
}

/// What the design panel asks the app to do.
pub enum Action {
    None,
    /// Make a project (path, first form) and open it.
    NewProject(String, String),
    /// Open a project that already exists.
    Open(String),
    /// Choose the new project's file in the system's save window.
    ChooseNew,
}

/// The left column: pages and their fields.
pub fn outline(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer) {
    let form = e.form.clone();
    ui.label(egui::RichText::new("Pages").strong());
    for (i, p) in form.pages.iter().enumerate() {
        if ui.selectable_label(d.page == i, format!("{}. {}", i + 1, p.name)).clicked()
            && d.page != i
            && leave(e, d)
        {
            d.page = i;
            d.page_name = p.name.clone();
            d.open(Draft::new_field());
        }
    }
    ui.horizontal(|ui| {
        if ui.small_button("+ Page").clicked() {
            let n = form.pages.len() + 1;
            match e.project.add_page(&form.name, &format!("Page {n}")) {
                Ok(_) => {
                    d.page = form.pages.len();
                    d.message = format!("Page {n} added");
                }
                Err(err) => d.message = err.to_string(),
            }
            let _ = e.reload();
        }
        if let Some(p) = form.pages.get(d.page) {
            if ui.small_button("Delete page").clicked() {
                d.message = match e.project.delete_page(&form, p.page_id) {
                    Ok(()) => {
                        d.page = d.page.saturating_sub(1);
                        "Page deleted".into()
                    }
                    Err(err) => err.to_string(),
                };
                let _ = e.reload();
            }
        }
    });
    if let Some(p) = form.pages.get(d.page) {
        ui.horizontal(|ui| {
            if d.page_name.is_empty() {
                d.page_name = p.name.clone();
            }
            ui.add(egui::TextEdit::singleline(&mut d.page_name).desired_width(140.0));
            if ui.small_button("Rename").clicked() {
                d.message = match e.project.rename_page(p.page_id, &d.page_name) {
                    Ok(()) => "Page renamed".into(),
                    Err(err) => err.to_string(),
                };
                let _ = e.reload();
            }
        });
    }
    ui.add_space(10.0);
    ui.label(egui::RichText::new("Fields on this page").strong());
    let page_id = form.pages.get(d.page).map(|p| p.page_id);
    let fields: Vec<_> =
        form.fields.iter().filter(|f| Some(f.page_id) == page_id).cloned().collect();
    if fields.is_empty() {
        ui.label(egui::RichText::new("none yet").weak());
    }
    for (k, f) in fields.iter().enumerate() {
        ui.horizontal(|ui| {
            let selected = d.draft.field_id == Some(f.field_id);
            let r = ui
                .selectable_label(
                    selected,
                    egui::RichText::new(format!("{}  ·  {}", f.def.name, short(f.def.kind))),
                )
                .on_hover_text(f.def.kind.label());
            if r.clicked() && !selected && leave(e, d) {
                // read again: leaving may just have saved a change
                let form = e.form.clone();
                let rules = e.project.rules(&form).unwrap_or_default();
                if let Some(idx) = form.fields.iter().position(|x| x.field_id == f.field_id) {
                    let mut dr = Draft::of(f.field_id, &form.fields[idx].def).with_rules(&rules);
                    dr.beside = epi_data::project::beside_previous(&form, idx);
                    d.open(dr);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (up, sym) in [(false, "↓"), (true, "↑")] {
                    let can = if up { k > 0 } else { k + 1 < fields.len() };
                    if ui.add_enabled(can, egui::Button::new(sym).small()).clicked() {
                        if let Err(err) = e.project.move_field(&form, f.field_id, up) {
                            d.message = err.to_string();
                        }
                        let _ = e.reload();
                    }
                }
            });
        });
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("+ Add field").clicked() && leave(e, d) {
            d.open(Draft::new_field());
            d.message = "New field: fill it in, then press Add to page".into();
        }
        if ui.button("+ GPS location").on_hover_text("Two number fields, Latitude (−90 to 90) and Longitude (−180 to 180); in Enter a pasted location or map link fills both").clicked() && leave(e, d) {
            d.message = match form.pages.get(d.page) {
                Some(p) => add_gps(e, &form, p.page_id).unwrap_or_else(|err| err.to_string()),
                None => "Add a page first".into(),
            };
            let _ = e.reload();
        }
    });
    ui.add_space(6.0);
    let head = if d.templates_open { "▾ Templates" } else { "▸ Templates" };
    if ui
        .selectable_label(d.templates_open, head)
        .on_hover_text("Blocks of questions saved once and added to any form")
        .clicked()
    {
        d.templates_open = !d.templates_open;
    }
    if d.templates_open {
        templates_ui(ui, e, d, &form);
    }
}

/// Add a template to this page; save this page or the form as one.
fn templates_ui(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer, form: &Form) {
    let Some(page_id) = form.pages.get(d.page).map(|p| p.page_id) else { return };
    ui.label(egui::RichText::new("Add to this page").small().weak());
    let mut chosen: Option<crate::templates::Template> = None;
    ui.horizontal_wrapped(|ui| {
        for t in crate::templates::builtin() {
            let fields: Vec<String> =
                t.pages.iter().flat_map(|(_, f)| f.iter().map(|d| d.prompt.clone())).collect();
            if ui.small_button(&t.name).on_hover_text(fields.join(", ")).clicked() {
                chosen = Some(t);
            }
        }
        for (name, file) in crate::templates::saved() {
            if ui.small_button(format!("{name} ★")).on_hover_text("your template").clicked() {
                match std::fs::read_to_string(&file)
                    .map_err(|x| x.to_string())
                    .and_then(|t| crate::templates::Template::from_json(&t))
                {
                    Ok(t) => chosen = Some(t),
                    Err(err) => d.message = err,
                }
            }
        }
        if ui.small_button("Choose a file…").clicked() {
            d.want_file = Some("template");
        }
    });
    if let Some(t) = chosen {
        d.message = add_template(e, &form.name, page_id, &t);
    }
    ui.label(egui::RichText::new("Save as a template").small().weak());
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut d.template_name)
                .hint_text("name, e.g. Household")
                .desired_width(120.0),
        );
        let name = d.template_name.trim().to_string();
        let ok = !name.is_empty() && !name.contains(['/', '\\']);
        for (label, page) in [("this page", Some(page_id)), ("whole form", None)] {
            if ui.add_enabled(ok, egui::Button::new(label).small()).clicked() {
                let t = crate::templates::Template {
                    name: name.clone(),
                    ..crate::templates::Template::of_form(&e.project, form, page)
                };
                let dir = crate::templates::folder();
                let file = dir.join(format!("{name}.json"));
                d.message = match std::fs::create_dir_all(&dir)
                    .and_then(|_| std::fs::write(&file, t.to_json()))
                {
                    Ok(()) => {
                        format!("Template {name} saved ({}); it is listed with ★", file.display())
                    }
                    Err(err) => format!("Could not save the template: {err}"),
                };
            }
        }
    });
}

/// Add a template's questions to a page; reports what happened.
pub fn add_template(
    e: &mut Entry,
    form: &str,
    page_id: i64,
    t: &crate::templates::Template,
) -> String {
    let r = crate::templates::apply(&mut e.project, form, page_id, t);
    let _ = e.reload();
    match r {
        Ok(n) => format!("{} added: {n} question(s)", t.name),
        Err(err) => format!("Could not add {}: {err}", t.name),
    }
}

/// The form-from-a-spreadsheet box: what will be made, then Make.
pub fn sheet_box(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer) -> Option<String> {
    let plan = d.sheet.as_mut()?;
    let mut made = None;
    let mut cancel = false;
    egui::Frame::group(ui.style()).show(ui, |ui| {
        let n: usize = plan.template.pages.iter().map(|(_, f)| f.len()).sum();
        ui.label(
            egui::RichText::new(format!(
                "A form from {}",
                plan.file.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()
            ))
            .strong(),
        );
        ui.label(if plan.design {
            format!(
                "A questionnaire sheet: {n} question(s) on {} page(s)",
                plan.template.pages.len()
            )
        } else {
            format!("A line list: {n} column(s) become fields; {} row(s) of data", plan.data.rows())
        });
        ui.horizontal(|ui| {
            ui.label("Form name");
            ui.add(egui::TextEdit::singleline(&mut plan.form_name).desired_width(160.0));
        });
        if !plan.design && plan.data.rows() > 0 {
            ui.checkbox(
                &mut plan.bring_rows,
                format!("Also bring in its {} record(s)", plan.data.rows()),
            );
        }
        ui.horizontal(|ui| {
            if ui.button("Make the form").clicked() {
                let name = plan.form_name.trim().to_string();
                let r = e.project.add_form(&name).map_err(|x| x.to_string()).and_then(|f| {
                    let n = crate::templates::apply(
                        &mut e.project,
                        &name,
                        f.pages[0].page_id,
                        &plan.template,
                    )?;
                    let rows = if plan.bring_rows && !plan.design {
                        crate::templates::import_rows(&mut e.project, &name, &plan.data)?
                    } else {
                        0
                    };
                    Ok(if rows > 0 {
                        format!("Form {name} made: {n} fields, {rows} records")
                    } else {
                        format!("Form {name} made: {n} fields")
                    })
                });
                made = Some((name, r));
            }
            if ui.button("Cancel").clicked() {
                cancel = true;
            }
        });
    });
    if cancel {
        d.sheet = None;
    }
    let (name, r) = made?;
    d.sheet = None;
    match r {
        Ok(m) => {
            d.message = m;
            Some(name)
        }
        Err(err) => {
            d.message = format!("Could not make the form: {err}");
            None
        }
    }
}

/// Add a Latitude/Longitude pair (Latitude2/Longitude2… if taken).
fn add_gps(e: &mut Entry, form: &Form, page_id: i64) -> Result<String, epi_data::DataError> {
    let taken = |n: &str| form.fields.iter().any(|f| f.def.name.eq_ignore_ascii_case(n));
    let k = (1..).find(|k| {
        let s = if *k == 1 { String::new() } else { k.to_string() };
        !taken(&format!("Latitude{s}")) && !taken(&format!("Longitude{s}"))
    });
    let s = match k {
        Some(1) | None => String::new(),
        Some(k) => k.to_string(),
    };
    for (name, prompt, lo, hi) in [
        ("Latitude", "Latitude (−90 to 90)", "-90", "90"),
        ("Longitude", "Longitude (−180 to 180)", "-180", "180"),
    ] {
        let mut d =
            epi_data::project::FieldDef::new(&format!("{name}{s}"), prompt, FieldType::Number);
        (d.lower, d.upper) = (Some(lo.into()), Some(hi.into()));
        e.project.add_field(&form.name, page_id, &d)?;
    }
    Ok(format!("Latitude{s} and Longitude{s} added"))
}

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
            .map(|c| c.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect())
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

/// One grid column as its line in the designer.
fn grid_column_line(c: &epi_data::project::GridColumn) -> String {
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

/// Where a field goes on its page: beside the question before it (same
/// height, further right, as Epi Info lays out) or on a line of its own.
pub fn place(
    form: &Form,
    page_id: i64,
    field_id: Option<i64>,
    beside: bool,
    def: &mut epi_data::project::FieldDef,
) {
    let on_page: Vec<&epi_data::project::StoredField> =
        form.fields.iter().filter(|f| f.page_id == page_id).collect();
    let prev = match field_id {
        Some(id) => on_page.iter().take_while(|f| f.field_id != id).last().copied(),
        None => on_page.last().copied(),
    };
    match prev {
        Some(p) if beside => {
            def.top = p.def.top;
            def.left = (p.def.left + 0.45).min(0.9);
        }
        Some(p) if def.left > 0.15 || field_id.is_none() => {
            // back on its own line (a new field goes below the rest)
            def.left = 0.0;
            def.top = if field_id.is_none() { 0.0 } else { p.def.top + 0.025 };
        }
        _ => {}
    }
}

/// A related-form field naming a form that does not exist yet: make it.
fn make_target(
    e: &mut Entry,
    def: &epi_data::project::FieldDef,
) -> Result<(), epi_data::DataError> {
    if let (FieldType::Related, Some(t)) = (def.kind, &def.related) {
        if !t.eq_ignore_ascii_case(&e.form.name)
            && !e.project.form_names()?.iter().any(|f| f.eq_ignore_ascii_case(t))
        {
            e.project.add_form(t)?;
        }
    }
    Ok(())
}

/// A short name for a field type, for the field list.
fn short(k: FieldType) -> &'static str {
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
        FieldType::Time => "time",
        FieldType::Phone => "phone",
        FieldType::AutoId => "auto ID",
        FieldType::Group => "group box",
        FieldType::Codes => "codes",
        FieldType::Mirror => "mirror",
        FieldType::Grid => "grid",
    }
}

/// The middle column: the field editor.
pub fn editor(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer) {
    if let Some(name) = sheet_box(ui, e, d) {
        d.switch_to = Some(name);
    }
    if d.sheet.is_some() {
        ui.add_space(10.0);
    }
    let form = e.form.clone();
    if let Some(import) = &mut d.list_import {
        let result = egui::Modal::new(egui::Id::unique("import-choices"))
            .show(ui.ctx(), |ui| import.show(ui, &mut d.draft, &form, &mut d.message));
        if result.inner {
            d.list_import = None;
        }
    }
    let new = d.draft.field_id.is_none();
    ui.label(egui::RichText::new(if new { "New field" } else { "Field" }).heading());
    let enter_adds = draft_grid(ui, e, d, &form, new);
    if d.draft.kind.has_data() {
        ui.add_space(8.0);
        // folded for a new field (fast typing of questions); open when changing one
        egui::CollapsingHeader::new(
            egui::RichText::new("Rules (optional): show only if, calculate, check, starts as")
                .strong(),
        )
        .id_salt(("rules", d.draft.field_id))
        .default_open(!new)
        .show(ui, |ui| rules_ui(ui, &form, &mut d.draft));
    }
    ui.add_space(8.0);
    let def = d.draft.def().and_then(|f| match d.draft.rules_problem() {
        Some(p) => Err(p),
        None => Ok(f),
    });
    if let Err(m) = &def {
        ui.label(egui::RichText::new(format!("To finish: {m}")).weak());
    }
    ui.horizontal(|ui| draft_buttons(ui, e, d, &form, new, enter_adds, &def));
    if !d.message.is_empty() {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(&d.message).color(ui.visuals().warn_fg_color));
    }
    ui.add_space(16.0);
    ui.separator();
    ui.horizontal(|ui| form_tools(ui, e, d, &form));
    // a form made in Epi Info 7: its own check code, kept and run
    if !e.cc.blocks.is_empty() {
        let skipped = e.cc.skipped();
        let mut note = format!("This form has Epi Info check code ({} blocks). It runs in Enter and is kept as written when you add rules here.", e.cc.blocks.len());
        if !skipped.is_empty() {
            note.push_str(&format!(" Not run here yet: {}.", skipped.join(", ")));
        }
        if !e.cc.problems.is_empty() {
            note.push_str(&format!(" {} line(s) could not be read.", e.cc.problems.len()));
        }
        ui.label(egui::RichText::new(note).small().weak());
    }
    ui.add_space(8.0);
    ui.label(egui::RichText::new("Another form in this project").strong());
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut d.new_form).hint_text("e.g. Contacts").desired_width(160.0));
        if ui.button("New form").clicked() {
            d.message = match e.project.add_form(d.new_form.trim()) {
                Ok(f) => format!("Form {} made; pick it at the top", f.name),
                Err(err) => err.to_string(),
            };
        }
        if ui.button("From a spreadsheet…").on_hover_text("A questionnaire sheet (Question, Type… one row per question) or a line list (one column per variable)").clicked() {
            d.want_file = Some("sheet");
        }
    });
}

/// The field's settings: type, question, name and the rows for its type.
/// True when Enter was pressed in the question box (adds a new field).
fn draft_grid(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer, form: &Form, new: bool) -> bool {
    let mut enter_adds = false;
    egui::Grid::new("draft").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
        ui.label("Type");
        egui::ComboBox::from_id_salt("kind").width(220.0).selected_text(d.draft.kind.label()).show_ui(ui, |ui| {
            for k in FieldType::ALL {
                let icon = match k {
                    FieldType::Number | FieldType::AutoId => "#",
                    FieldType::Date | FieldType::Time | FieldType::DateTime => "◷",
                    FieldType::Group | FieldType::Grid => "▦",
                    FieldType::YesNo | FieldType::Checkbox => "☑",
                    FieldType::Related | FieldType::Mirror => "→",
                    FieldType::LegalValues | FieldType::Codes | FieldType::CommentLegal | FieldType::Option => "≡",
                    FieldType::Image => "▣",
                    _ => "Aa",
                };
                ui.selectable_value(&mut d.draft.kind, k, format!("{icon}  {}", k.label()));
            }
        });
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
        ui.label("Name");
        ui.horizontal(|ui| {
            let n = ui.add(egui::TextEdit::singleline(&mut d.draft.name).hint_text("made from the question").desired_width(220.0));
            if n.changed() {
                d.draft.name_auto = d.draft.name.trim().is_empty();
            }
            if d.draft.name_auto && new && !d.draft.name.is_empty() {
                ui.label(egui::RichText::new("from the question; type to change").small().weak());
            }
        });
        ui.end_row();
        if d.draft.kind.has_data() {
            ui.label("");
            ui.horizontal(|ui| {
                ui.checkbox(&mut d.draft.required, "Required");
                if matches!(d.draft.kind, FieldType::Text | FieldType::Uppercase) { ui.checkbox(&mut d.draft.unique, "Unique"); }
                ui.checkbox(&mut d.draft.read_only, "Read only");
                if !matches!(d.draft.kind, FieldType::Image | FieldType::AutoId) {
                    ui.checkbox(&mut d.draft.repeat_last, "Repeat last value").on_hover_text("A new record starts with the last record's answer (same village, interviewer, date…)");
                }
            });
            ui.end_row();
        }
        if !matches!(d.draft.kind, FieldType::Group) {
            let page_id = form.pages.get(d.page).map(|p| p.page_id);
            let has_prev = form.fields.iter().filter(|f| Some(f.page_id) == page_id).take_while(|f| Some(f.field_id) != d.draft.field_id).count() > 0;
            if has_prev {
                ui.label("");
                ui.checkbox(&mut d.draft.beside, "Beside the previous question").on_hover_text("On the same line, as on a paper form");
                ui.end_row();
            }
        }
        if matches!(d.draft.kind, FieldType::LegalValues | FieldType::CommentLegal | FieldType::Codes | FieldType::Option) {
            ui.label("");
            if ui.button("Load from file…").clicked() {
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
fn kind_rows(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer, form: &Form) {
    match d.draft.kind {
        FieldType::Number | FieldType::Date => kind_number(ui, d),
        FieldType::Text | FieldType::Uppercase | FieldType::Multiline => {
            ui.label("Max length");
            ui.add(
                egui::TextEdit::singleline(&mut d.draft.max_length)
                    .hint_text("no limit")
                    .desired_width(80.0),
            );
            ui.end_row();
        }
        FieldType::Option | FieldType::LegalValues | FieldType::CommentLegal => kind_option(ui, d),
        FieldType::Grid => {
            ui.label("Columns");
            ui.vertical(|ui| {
                ui.add(egui::TextEdit::multiline(&mut d.draft.choices).hint_text("Medicine\nDose (mg): number\nStarted: date\nSide effects: yes/no\nFrequency: list: daily, weekly").desired_rows(5).desired_width(320.0));
                ui.label(egui::RichText::new("One column per line: heading, then : type (text, number, date, yes/no, list: choices)").small().weak());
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
fn kind_number(ui: &mut egui::Ui, d: &mut Designer) {
    let (lo, hi, hint) = if d.draft.kind == FieldType::Number {
        ("Minimum", "Maximum", "")
    } else {
        ("Earliest", "Latest", "YYYY-MM-DD")
    };
    ui.label(lo);
    ui.add(egui::TextEdit::singleline(&mut d.draft.lower).hint_text(hint).desired_width(140.0));
    ui.end_row();
    ui.label(hi);
    ui.add(egui::TextEdit::singleline(&mut d.draft.upper).hint_text(hint).desired_width(140.0));
    ui.end_row();
}

/// Rows for Option / LegalValues / CommentLegal fields.
fn kind_option(ui: &mut egui::Ui, d: &mut Designer) {
    ui.label("Choices");
    let hint =
        if d.draft.kind == FieldType::CommentLegal { "1- Male\n2- Female" } else { "one per line" };
    ui.add(
        egui::TextEdit::multiline(&mut d.draft.choices)
            .hint_text(hint)
            .desired_rows(5)
            .desired_width(260.0),
    );
    ui.end_row();
}

/// Rows for Mirror fields.
fn kind_mirror(ui: &mut egui::Ui, d: &mut Designer, form: &Form) {
    ui.label("Shows");
    let opts: Vec<String> =
        form.fields.iter().filter(|f| f.def.kind.has_data()).map(|f| f.def.name.clone()).collect();
    let shown = if d.draft.related.is_empty() {
        "choose a field…".to_string()
    } else {
        d.draft.related.clone()
    };
    egui::ComboBox::from_id_salt("mirror-src").width(220.0).selected_text(shown).show_ui(
        ui,
        |ui| {
            for o in &opts {
                let q = form.field(o).map(|f| f.def.prompt.clone()).unwrap_or_default();
                ui.selectable_value(&mut d.draft.related, o.clone(), format!("{o}  {q}"));
            }
        },
    );
    ui.end_row();
}

/// Rows for Codes fields.
fn kind_codes(ui: &mut egui::Ui, d: &mut Designer, form: &Form) {
    ui.label("Code table");
    ui.vertical(|ui| {
        ui.add(egui::TextEdit::multiline(&mut d.draft.choices).hint_text("Township\tDistrict\tTownshipCode\nLoikaw\tLoikaw\t1101\nDemoso\tLoikaw\t1102").desired_rows(6).desired_width(360.0).font(egui::TextStyle::Monospace));
        ui.label(egui::RichText::new("First line: this field, then the fields to fill (they must exist). Separate with tabs (paste from Excel), commas or |").small().weak());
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
fn kind_group(ui: &mut egui::Ui, d: &mut Designer, form: &Form) {
    ui.label("Columns");
    ui.horizontal(|ui| {
        ui.selectable_value(&mut d.draft.group_columns, None, "As arranged");
        for n in 1..=3 {
            ui.selectable_value(&mut d.draft.group_columns, Some(n), n.to_string());
        }
    });
    ui.end_row();
    ui.label("In the box");
    ui.vertical(|ui| {
        let page_id = form.pages.get(d.page).map(|p| p.page_id);
        let mut members: Vec<String> = d
            .draft
            .choices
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
        ui.label(egui::RichText::new("The question above is the box's title").small().weak());
    });
    ui.end_row();
}

/// Rows for Related fields.
fn kind_related(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer, form: &Form) {
    ui.label("Opens form");
    ui.vertical(|ui| {
        let others: Vec<String> = e.project.form_names().unwrap_or_default().into_iter().filter(|f| !f.eq_ignore_ascii_case(&form.name)).collect();
        if !others.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for f in &others {
                    if ui.selectable_label(d.draft.related.eq_ignore_ascii_case(f), f).clicked() {
                        d.draft.related = f.clone();
                    }
                }
            });
        }
        ui.add(egui::TextEdit::singleline(&mut d.draft.related).hint_text("or a new form, e.g. Members").desired_width(220.0));
        let t = d.draft.related.trim();
        if !t.is_empty() && !others.iter().any(|f| f.eq_ignore_ascii_case(t)) && !t.eq_ignore_ascii_case(&form.name) {
            ui.label(egui::RichText::new(format!("{t} will be made as a new form")).small().weak());
        }
        ui.label(egui::RichText::new("In Enter the button lists that form's records for this record; new ones are linked to it.").small().weak());
    });
    ui.end_row();
}

/// Add to page / Save changes / Discard / Delete field / New field.
fn draft_buttons(
    ui: &mut egui::Ui,
    e: &mut Entry,
    d: &mut Designer,
    form: &Form,
    new: bool,
    enter_adds: bool,
    def: &Result<FieldDef, String>,
) {
    let page_id = form.pages.get(d.page).map(|p| p.page_id);
    if new {
        let ready = def.is_ok() && page_id.is_some();
        if ui
            .add_enabled(ready, egui::Button::new("Add to page"))
            .on_hover_text("or press Enter in the question box")
            .clicked()
            || (enter_adds && ready)
        {
            d.message = save_draft(e, d).unwrap_or_else(|m| m);
        } else if enter_adds {
            if let Err(m) = &def {
                d.message = format!("Not added yet: {m}");
            }
            d.draft.focus = true;
        }
        if d.changed()
            && ui.button("Discard").on_hover_text("Clear this question without adding it").clicked()
        {
            discard(e, d);
        }
    } else {
        let id = d.draft.field_id.expect("existing field");
        let changed = d.changed();
        if ui
            .add_enabled(def.is_ok() && changed, egui::Button::new("Save changes"))
            .on_hover_text(
                "Changes are also saved when you move to another field, to Enter data, or close",
            )
            .clicked()
        {
            d.message = save_draft(e, d).unwrap_or_else(|m| m);
        }
        if changed && ui.button("Discard changes").clicked() {
            discard(e, d);
        }
        if ui.button("Delete field").clicked() {
            let used = e.project.values_in(&form, id).unwrap_or(0);
            if used > 0 {
                // it holds data: ask before removing it with its data
                d.ask = Some(Ask::DeleteFieldData(id, d.draft.name.clone(), used));
            } else {
                d.message = match e.project.delete_field(&form, id) {
                    Ok(()) => {
                        d.open(Draft::new_field());
                        "Field deleted".into()
                    }
                    Err(err) => err.to_string(),
                };
                let _ = e.reload();
            }
        }
        if ui.button("New field").clicked() && leave(e, d) {
            d.open(Draft::new_field());
        }
    }
}

/// The form row: data dictionary, blank form for printing, delete form.
fn form_tools(ui: &mut egui::Ui, e: &mut Entry, d: &mut Designer, form: &Form) {
    ui.label(egui::RichText::new(format!("Form {}", form.name)).strong());
    if ui.small_button("Data dictionary").on_hover_text("Every field, its question, type, choices and rules, as a web page to read, print or share").clicked() {
        let rules = e.project.rules(&form).unwrap_or_default();
        let project = e.project.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let html = crate::dictionary::html(&project, &form, &rules);
        let out = epi_data::resolve(&std::env::current_dir().unwrap_or_default(), &format!("~/Documents/EpiInfo/{}-{}-dictionary.html", project, form.name));
        if let Some(dir) = out.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        d.message = match std::fs::write(&out, html) {
            Ok(()) => epi_ui::files::open_with_desktop(&out),
            Err(err) => format!("Could not save the dictionary: {err}"),
        };
    }
    if ui.small_button("Print blank form").on_hover_text("The form on paper: answer lines, ☐ boxes for choices, skip rules written out; opens in the browser to print").clicked() {
        let rules = e.project.rules(&form).unwrap_or_default();
        let project = e.project.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let out = epi_data::resolve(&std::env::current_dir().unwrap_or_default(), &format!("~/Documents/EpiInfo/{}-{}-form.html", project, form.name));
        if let Some(dir) = out.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        d.message = match std::fs::write(&out, crate::printform::html(&project, &form, &rules)) {
            Ok(()) => format!("{} (print it from the browser)", epi_ui::files::open_with_desktop(&out)),
            Err(err) => format!("Could not save the form: {err}"),
        };
    }
    if ui.small_button("Delete this form…").clicked() {
        d.ask = Some(Ask::DeleteForm(form.name.clone()));
    }
}

/// Store the draft's rules for the field `name` (the form re-read first).
fn save_rules(e: &mut Entry, name: &str, draft: &Draft) -> Result<(), epi_data::DataError> {
    let form = e.project.form(&e.form.name)?;
    for (k, ex, m) in draft.rules() {
        let rule = (!ex.is_empty()).then_some((ex.as_str(), m.as_str()));
        e.project.set_rule(&form, name, k, rule)?;
    }
    Ok(())
}

/// The Rules section: show only if (with a builder), calculated as, check,
/// starts as.
fn rules_ui(ui: &mut egui::Ui, form: &Form, d: &mut Draft) {
    let others: Vec<&epi_data::project::StoredField> = form
        .fields
        .iter()
        .filter(|f| {
            f.def.kind.has_data()
                && f.def.name != d.name
                && f.def.kind != FieldType::Date
                && f.def.kind != FieldType::DateTime
        })
        .collect();
    ui.label(egui::RichText::new("Show only if").strong());
    ui.label(
        egui::RichText::new(
            "hidden (and skipped) when this is not true; leave empty to always show",
        )
        .small()
        .weak(),
    );
    let mut rebuild = false;
    let mut remove = None;
    for (k, (field, op, value)) in d.conditions.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            if k > 0 {
                ui.label("and");
            }
            egui::ComboBox::from_id_salt(("c-field", k))
                .width(120.0)
                .selected_text(if field.is_empty() { "field…" } else { field.as_str() })
                .show_ui(ui, |ui| {
                    for f in &others {
                        if ui.selectable_value(field, f.def.name.clone(), &f.def.name).changed() {
                            value.clear();
                            rebuild = true;
                        }
                    }
                });
            let kind = form.field(field).map(|f| f.def.kind);
            let numeric = kind == Some(FieldType::Number);
            egui::ComboBox::from_id_salt(("c-op", k))
                .width(80.0)
                .selected_text(OPS.iter().find(|o| o.1 == *op).map_or("is", |o| o.0))
                .show_ui(ui, |ui| {
                    for (label, o) in OPS.iter().filter(|o| numeric || o.1 == "=" || o.1 == "<>") {
                        rebuild |= ui.selectable_value(op, *o, *label).changed();
                    }
                });
            let choices: Vec<String> =
                match form.field(field).map(|f| (&f.def.kind, &f.def.choices)) {
                    Some((FieldType::YesNo | FieldType::Checkbox, _)) => {
                        vec!["Yes".into(), "No".into()]
                    }
                    Some((
                        FieldType::Option | FieldType::LegalValues | FieldType::CommentLegal,
                        c,
                    )) => c.clone(),
                    _ => Vec::new(),
                };
            if choices.is_empty() {
                rebuild |= ui.add(egui::TextEdit::singleline(value).desired_width(90.0)).changed();
            } else {
                egui::ComboBox::from_id_salt(("c-val", k))
                    .width(130.0)
                    .selected_text(if value.is_empty() { "value…" } else { value.as_str() })
                    .show_ui(ui, |ui| {
                        for c in &choices {
                            rebuild |= ui.selectable_value(value, c.clone(), c).changed();
                        }
                    });
            }
            if ui.small_button("✕").clicked() {
                remove = Some(k);
            }
        });
    }
    if let Some(k) = remove {
        d.conditions.remove(k);
        rebuild = true;
    }
    if ui.small_button("+ condition").clicked() {
        d.conditions.push((String::new(), "=", String::new()));
    }
    if rebuild {
        d.show_if = d
            .conditions
            .iter()
            .filter_map(|(f, o, v)| condition_text(form, f, o, v))
            .collect::<Vec<_>>()
            .join(" AND ");
    }
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Condition").small());
        ui.add(
            egui::TextEdit::singleline(&mut d.show_if)
                .hint_text("e.g. Ill = (+)")
                .desired_width(300.0)
                .font(egui::TextStyle::Monospace),
        );
    });
    ui.add_space(8.0);
    ui.label(egui::RichText::new("Calculated as").strong());
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut d.calculate)
                .hint_text("e.g. YEARS(DOB, SYSTEMDATE)")
                .desired_width(300.0)
                .font(egui::TextStyle::Monospace),
        );
    });
    ui.label(egui::RichText::new("worked out from other fields, not typed: YEARS(a, b), DAYS(a, b), Weight / (Height * Height) …").small().weak());
    ui.add_space(8.0);
    ui.label(egui::RichText::new("Check").strong());
    ui.add(
        egui::TextEdit::singleline(&mut d.check)
            .hint_text("must be true, e.g. Onset <= Interview")
            .desired_width(300.0)
            .font(egui::TextStyle::Monospace),
    );
    ui.add(
        egui::TextEdit::singleline(&mut d.check_message)
            .hint_text("message when it is not, e.g. Onset cannot be after the interview")
            .desired_width(300.0),
    );
    ui.add_space(8.0);
    ui.label(egui::RichText::new("Starts as").strong());
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut d.default)
                .hint_text("a number, \"text\" in quotes, (+) for Yes")
                .desired_width(220.0)
                .font(egui::TextStyle::Monospace),
        );
        if matches!(d.kind, FieldType::Date | FieldType::DateTime)
            && ui.small_button("Today").clicked()
        {
            d.default = "SYSTEMDATE".into();
        }
    });
}

/// A blank page to start a project from (shown when nothing is open, and
/// in Design mode for a new project).
pub fn new_project_panel(ui: &mut egui::Ui, d: &mut Designer) -> Action {
    let mut act = Action::None;
    ui.label(egui::RichText::new("New project").strong());
    egui::Grid::new("newproj").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
        ui.label("File");
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut d.new_project)
                    .hint_text("~/Documents/EpiInfo/survey.db")
                    .desired_width(300.0),
            );
            if ui.button("Choose…").on_hover_text("Pick the folder and name").clicked() {
                act = Action::ChooseNew;
            }
        });
        ui.end_row();
        ui.label("Start with");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut d.clinic, false, "Blank form");
            ui.selectable_value(&mut d.clinic, true, "Clinic");
        });
        ui.end_row();
        ui.label("First form");
        if d.clinic {
            ui.label("Patients and related Visits");
        } else {
            ui.add(egui::TextEdit::singleline(&mut d.new_project_form).desired_width(160.0));
        }
        ui.end_row();
    });
    if ui.button("Create").clicked() {
        act = Action::NewProject(d.new_project.clone(), d.new_project_form.clone());
    }
    if let Some(e) = &d.create_error {
        ui.label(egui::RichText::new(e).color(ui.visuals().error_fg_color));
    }
    if let Some(p) = d.existing.clone() {
        ui.horizontal(|ui| {
            if ui.button("Open it").clicked() {
                act = Action::Open(p.clone());
            }
            if ui.button("Use a new name").clicked() {
                d.new_project = free_project_name();
                d.existing = None;
                d.create_error = None;
            }
        });
    }
    act
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lay the demo out like a paper form: Name beside Case ID, a box
    /// around Age, Sex and Village. (Also writes the sample for screenshots
    /// when LAYOUT_OUT is set.)
    #[test]
    fn side_by_side_and_group_boxes() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp-enter-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = std::env::var("LAYOUT_OUT")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|_| dir.join("layout.db"));
        let _ = std::fs::remove_file(&path);
        crate::model::create_demo(&path).unwrap();
        let mut p = epi_data::project::Project::open(&path).unwrap();
        let form = p.form("Outbreak").unwrap();
        let name = form.fields.iter().find(|f| f.def.name == "Name").unwrap().clone();
        let mut def = name.def.clone();
        place(&form, name.page_id, Some(name.field_id), true, &mut def);
        p.update_field(&form, name.field_id, &def).unwrap();
        let mut g = FieldDef::new("Person", "About the person", FieldType::Group);
        g.choices = vec!["Age".into(), "Sex".into(), "Village".into()];
        p.add_field("Outbreak", name.page_id, &g).unwrap();
        let form = p.form("Outbreak").unwrap();
        let idx = |n: &str| form.fields.iter().position(|f| f.def.name == n).unwrap();
        assert!(epi_data::project::beside_previous(&form, idx("Name")));
        assert!(!epi_data::project::beside_previous(&form, idx("Age")));
        assert_eq!(form.field("Person").unwrap().def.choices, ["Age", "Sex", "Village"]);
        // and back on its own line
        let name = form.fields[idx("Name")].clone();
        let mut def = name.def.clone();
        place(&form, name.page_id, Some(name.field_id), false, &mut def);
        assert!(def.left == 0.0 && def.top > form.fields[idx("CaseID")].def.top);
        if std::env::var("LAYOUT_OUT").is_err() {
            p.update_field(&form, name.field_id, &def).unwrap();
            assert!(!epi_data::project::beside_previous(&p.form("Outbreak").unwrap(), idx("Name")));
        }
    }

    /// As in Epi Info, there is no separate "save the form": a changed
    /// field is saved when you move on; one that cannot be saved keeps you
    /// there (nothing half-saved); Discard puts it back.
    #[test]
    fn moving_on_saves_the_field() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/tmp-enter-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("leave.db");
        let _ = std::fs::remove_file(&path);
        crate::model::create_demo(&path).unwrap();
        let p = epi_data::project::Project::open(&path).unwrap();
        let mut e = Entry::open(p, "Outbreak").unwrap();
        let mut d = Designer::default();
        let pick = |e: &Entry, n: &str| {
            let idx = e.form.fields.iter().position(|f| f.def.name == n).unwrap();
            let f = &e.form.fields[idx];
            Draft::of(f.field_id, &f.def).with_rules(&e.project.rules(&e.form).unwrap_or_default())
        };
        let prompt = |e: &Entry, n: &str| {
            e.form.fields.iter().find(|f| f.def.name == n).unwrap().def.prompt.clone()
        };

        // opened, not changed: nothing to save
        d.open(pick(&e, "Age"));
        assert!(!d.changed() && leave(&mut e, &mut d));

        // changed and valid: saved on leaving
        d.draft.prompt = "Age in years".into();
        assert!(d.changed());
        assert!(leave(&mut e, &mut d), "{}", d.message);
        assert_eq!(prompt(&e, "Age"), "Age in years");
        assert!(!d.changed());

        // changed but not valid: stays, says why, saves nothing
        d.draft.prompt = "Age at onset".into();
        d.draft.name.clear();
        assert!(!leave(&mut e, &mut d));
        assert!(d.message.starts_with("Not saved yet"), "{}", d.message);
        assert_eq!(prompt(&e, "Age"), "Age in years");

        // Discard puts it back as stored
        discard(&e, &mut d);
        assert_eq!(d.draft.name, "Age");
        assert_eq!(d.draft.prompt, "Age in years");
        assert!(!d.changed());

        // a new question typed but not added yet is added on leaving
        let before = e.form.fields.len();
        d.open(Draft::new_field());
        assert!(!d.changed());
        d.draft.prompt = "Date of visit".into();
        d.draft.name = "VisitDate".into();
        d.draft.name_auto = false;
        assert!(leave(&mut e, &mut d), "{}", d.message);
        assert_eq!(e.form.fields.len(), before + 1);
        assert!(!d.changed());
    }

    #[test]
    fn names_from_questions() {
        let none: Vec<String> = Vec::new();
        assert_eq!(name_from_question("What is your age?", &none), "WhatIsYourAge");
        assert_eq!(name_from_question("  date of onset (dd/mm) ", &none), "DateOfOnsetDdMm");
        assert_eq!(name_from_question("2nd dose given", &none), "N2ndDoseGiven");
        assert_eq!(name_from_question("အသက်", &none), "Field");
        assert_eq!(name_from_question("Age", &["age".to_string(), "Age1".to_string()]), "Age2");
        assert_eq!(name_from_question("Rec status", &none), "FRecStatus"); // RecStatus is Epi Info's own column
        let long = name_from_question(&"word ".repeat(20), &none);
        assert!(long.len() <= 40 && epi_data::project::check_name(&long).is_ok());
    }

    fn draft(kind: FieldType, name: &str) -> Draft {
        Draft { kind, name: name.into(), ..Draft::new_field() }
    }

    #[test]
    fn drafts_become_fields_or_say_what_is_missing() {
        assert!(draft(FieldType::Text, "").def().unwrap_err().contains("question"));
        assert!(Draft { prompt: "Age?".into(), ..draft(FieldType::Text, "") }
            .def()
            .unwrap_err()
            .contains("name"));
        assert!(draft(FieldType::Text, "first name")
            .def()
            .unwrap_err()
            .contains("not a valid name"));
        let mut d = draft(FieldType::Number, "Age");
        (d.lower, d.upper) = ("0".into(), "abc".into());
        assert!(d.def().unwrap_err().contains("maximum must be a number"));
        d.upper = "120".into();
        let f = d.def().unwrap();
        assert_eq!(
            (f.prompt.as_str(), f.lower.as_deref(), f.upper.as_deref()),
            ("Age", Some("0"), Some("120"))
        );
        let mut o = draft(FieldType::Option, "Outcome");
        assert!(o.def().unwrap_err().contains("choices"));
        o.choices = "Recovered\n\n Died \n".into();
        assert_eq!(o.def().unwrap().choices, ["Recovered", "Died"]);
        let mut c = draft(FieldType::CommentLegal, "Sex");
        c.choices = "Male\nFemale".into();
        assert!(c.def().unwrap_err().contains("code- meaning"));
        let mut t = draft(FieldType::Text, "Note");
        t.max_length = "x".into();
        assert!(t.def().is_err());
        // round trip through a stored field
        let back = Draft::of(7, &f).def().unwrap();
        assert_eq!(back, f);
    }
}
