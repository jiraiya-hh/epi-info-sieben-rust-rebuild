//! Find records, as Epi Info 7's Enter does (user guide, ch. 4, "Find
//! Records"; `Epi.Windows.Enter` FindRecords).
//!
//! Choose fields and type what to look for. A record matches when every
//! chosen field matches (AND). In one field:
//!
//! - `Smith OR Doe`: either one.
//! - `*heart*`: text containing "heart" (`*` is any letters).
//! - `<10`, `>=2009-04-01`, `<4/12/2009`: numbers and dates.
//! - `(+)`, `(-)`, `(.)`: yes, no, missing (also `yes`, `no`).
//! - anything else: the same value, not minding capitals.
//!
//! Like Epi Info, searches lean to inclusive. Beyond Epi Info: a list or
//! option field also matches its label ("Female"), not only its code.

use eframe::egui;
use epi_data::project::{comment_code, FieldDef, FieldType, FieldValue};
use epi_data::{Date, DateTime};

/// Does one stored value match what was typed for its field?
pub fn matches(def: &FieldDef, v: &FieldValue, typed: &str) -> bool {
    let typed = typed.trim();
    if typed.is_empty() {
        return true;
    }
    alternatives(typed).iter().any(|alt| one(def, v, alt))
}

/// "Smith OR Doe" → ["Smith", "Doe"] (OR in capitals or not, as a word).
fn alternatives(typed: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for w in typed.split_whitespace() {
        if w.eq_ignore_ascii_case("or") && !out.last().unwrap().is_empty() {
            out.push(String::new());
        } else {
            let last = out.last_mut().unwrap();
            if !last.is_empty() {
                last.push(' ');
            }
            last.push_str(w);
        }
    }
    out.into_iter().filter(|a| !a.is_empty()).collect()
}

fn one(def: &FieldDef, v: &FieldValue, alt: &str) -> bool {
    let low = alt.to_lowercase();
    // missing
    if low == "(.)" || low == "." {
        return matches!(v, FieldValue::Missing)
            || matches!(v, FieldValue::Text(t) if t.trim().is_empty());
    }
    // yes / no
    let yes = matches!(low.as_str(), "(+)" | "+" | "yes" | "y" | "true" | "1");
    let no = matches!(low.as_str(), "(-)" | "-" | "no" | "n" | "false" | "0");
    if matches!(def.kind, FieldType::YesNo | FieldType::Checkbox) && (yes || no) {
        return matches!(v, FieldValue::Bool(b) if *b == yes);
    }
    // comparisons
    for op in ["<=", ">=", "<>", "<", ">"] {
        if let Some(rest) = alt.strip_prefix(op) {
            return compare(v, rest.trim(), op);
        }
    }
    // wildcards
    if alt.contains('*') {
        return glob(&low, &shown(def, v).to_lowercase());
    }
    equal(def, v, alt)
}

/// The value as a person reads it (labels for lists and options).
fn shown(def: &FieldDef, v: &FieldValue) -> String {
    match v {
        FieldValue::Missing => String::new(),
        FieldValue::Text(t) => t.clone(),
        FieldValue::Number(x) => num_text(*x),
        FieldValue::Date(d) => d.to_string(),
        FieldValue::DateTime(d) => d.to_string(),
        FieldValue::Bool(b) => if *b { "Yes" } else { "No" }.into(),
        FieldValue::Choice(i) => {
            def.choices.get(*i as usize).cloned().unwrap_or_else(|| i.to_string())
        }
        FieldValue::Image(_) => String::new(),
    }
}

fn num_text(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        format!("{x}")
    }
}

fn equal(def: &FieldDef, v: &FieldValue, alt: &str) -> bool {
    let same = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b.trim());
    match v {
        FieldValue::Missing => false,
        FieldValue::Number(x) => alt.parse::<f64>().is_ok_and(|y| (x - y).abs() < 1e-9),
        FieldValue::Date(d) => Date::parse(alt).is_some_and(|y| *d == y),
        FieldValue::DateTime(d) => {
            Date::parse(alt).is_some_and(|y| d.date() == y)
                || DateTime::parse(alt).is_some_and(|y| *d == y)
        }
        // an option: its number (Epi Info counts from 0) or its label
        FieldValue::Choice(i) => {
            alt.parse::<i64>().is_ok_and(|n| n == *i) || same(&shown(def, v), alt)
        }
        FieldValue::Bool(_) => same(&shown(def, v), alt),
        // a coded list ("F- Female"): the code, the meaning or the whole
        FieldValue::Text(t) if def.kind == FieldType::CommentLegal => {
            let full = def
                .choices
                .iter()
                .find(|c| comment_code(c) == t.trim())
                .cloned()
                .unwrap_or_default();
            let meaning =
                full.split_once('-').map(|(_, m)| m.trim().to_string()).unwrap_or_default();
            same(t, alt) || same(&full, alt) || (!meaning.is_empty() && same(&meaning, alt))
        }
        FieldValue::Text(t) => same(t, alt),
        FieldValue::Image(_) => false,
    }
}

fn compare(v: &FieldValue, rest: &str, op: &str) -> bool {
    use std::cmp::Ordering::*;
    let ord = match v {
        FieldValue::Number(x) => rest.parse::<f64>().ok().and_then(|y| x.partial_cmp(&y)),
        FieldValue::Date(d) => Date::parse(rest).map(|y| d.cmp(&y)),
        FieldValue::DateTime(d) => Date::parse(rest).map(|y| d.date().cmp(&y)),
        FieldValue::Choice(i) => rest.parse::<i64>().ok().map(|y| i.cmp(&y)),
        _ => None,
    };
    match (ord, op) {
        (Some(o), "<") => o == Less,
        (Some(o), ">") => o == Greater,
        (Some(o), "<=") => o != Greater,
        (Some(o), ">=") => o != Less,
        (Some(o), "<>") => o != Equal,
        _ => false,
    }
}

/// `*` is any letters (none included).
fn glob(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    let mut at = 0;
    for (k, part) in parts.iter().enumerate() {
        if part.is_empty() {
            continue;
        }
        if k == 0 {
            if !text.starts_with(part) {
                return false;
            }
            at = part.len();
        } else if k == parts.len() - 1 {
            return text.len() >= at + part.len() && text[at..].ends_with(part);
        } else {
            match text[at..].find(part) {
                Some(i) => at += i + part.len(),
                None => return false,
            }
        }
    }
    true
}

/// The records (GlobalRecordIds, in the order given) where every chosen
/// field matches. `rows`: each record's values, in the form's data-field
/// order; `typed`: (field name, what was typed).
pub fn search<'a>(
    fields: &[FieldDef],
    rows: impl IntoIterator<Item = (&'a str, &'a [(String, FieldValue)])>,
    typed: &[(String, String)],
) -> Vec<String> {
    let wanted: Vec<(&FieldDef, &str)> = typed
        .iter()
        .filter(|(_, t)| !t.trim().is_empty())
        .filter_map(|(n, t)| {
            fields.iter().find(|f| f.name.eq_ignore_ascii_case(n)).map(|f| (f, t.as_str()))
        })
        .collect();
    rows.into_iter()
        .filter(|(_, vals)| {
            wanted.iter().all(|(def, t)| {
                let v = vals
                    .iter()
                    .find(|(n, _)| n.eq_ignore_ascii_case(&def.name))
                    .map(|(_, v)| v)
                    .unwrap_or(&FieldValue::Missing);
                matches(def, v, t)
            })
        })
        .map(|(g, _)| g.to_string())
        .collect()
}

/// One record found.
pub struct Hit {
    pub global_id: String,
    /// Its place in the form's records (1 = first), as the toolbar counts.
    pub number: usize,
    pub deleted: bool,
    pub cells: Vec<String>,
}

/// The Find window's state.
#[derive(Default)]
pub struct FindView {
    /// Chosen fields and what was typed for each.
    pub chosen: Vec<(String, String)>,
    /// The columns shown in the results.
    pub columns: Vec<String>,
    pub hits: Vec<Hit>,
    pub searched: bool,
    pub message: String,
    /// Put the cursor in the last chosen field's box.
    pub focus: bool,
}

impl FindView {
    /// Run the search over the records shown in Enter (a related form:
    /// only the parent record's).
    pub fn run(&mut self, e: &crate::model::Entry) {
        let data: Vec<FieldDef> = e
            .form
            .fields
            .iter()
            .filter(|f| f.def.kind.has_data() && f.def.kind != FieldType::Image)
            .map(|f| f.def.clone())
            .collect();
        let all = match e.project.load_all(&e.form) {
            Ok(a) => a,
            Err(err) => {
                self.message = format!("Could not read the records: {err}");
                return;
            }
        };
        let rows: Vec<(&str, &[(String, FieldValue)])> = e
            .records
            .iter()
            .filter_map(|r| all.get(&r.global_id).map(|v| (r.global_id.as_str(), v.as_slice())))
            .collect();
        let found = search(&data, rows, &self.chosen);
        // the chosen fields, then the first few others, to tell records apart
        let mut cols: Vec<String> = self.chosen.iter().map(|(n, _)| n.clone()).collect();
        for f in data.iter().filter(|f| f.kind != FieldType::Grid) {
            if cols.len() >= 6 {
                break;
            }
            if !cols.iter().any(|c| c.eq_ignore_ascii_case(&f.name)) {
                cols.push(f.name.clone());
            }
        }
        self.hits = found
            .iter()
            .filter_map(|g| {
                let k = e.records.iter().position(|r| &r.global_id == g)?;
                let vals = all.get(g)?;
                let cells = cols
                    .iter()
                    .map(|c| {
                        let def = data.iter().find(|f| f.name.eq_ignore_ascii_case(c));
                        let v =
                            vals.iter().find(|(n, _)| n.eq_ignore_ascii_case(c)).map(|(_, v)| v);
                        match (def, v) {
                            (Some(d), Some(v)) => shown(d, v),
                            _ => String::new(),
                        }
                    })
                    .collect();
                Some(Hit {
                    global_id: g.clone(),
                    number: k + 1,
                    deleted: e.records[k].deleted,
                    cells,
                })
            })
            .collect();
        self.columns = cols;
        self.searched = true;
        self.message = match self.hits.len() {
            0 => "No records match.".into(),
            1 => "1 record found. Click it to open.".into(),
            n => format!("{n} records found. Click one to open."),
        };
    }
}

/// AUTOSEARCH compares stored values literally. Find's wildcard syntax is for manual searches.
pub fn duplicates(e: &crate::model::Entry, args: &[String]) -> Result<Vec<Hit>, String> {
    let mut words = args;
    let always = words.last().is_some_and(|w| w.eq_ignore_ascii_case("ALWAYS"));
    if always {
        words = &words[..words.len() - 1];
    }
    let split =
        words.iter().position(|w| w.eq_ignore_ascii_case("DISPLAYLIST")).unwrap_or(words.len());
    let keys = &words[..split];
    if keys.is_empty() {
        return Err("AUTOSEARCH needs a field.".into());
    }
    let field = |name: &String| {
        e.form
            .fields
            .iter()
            .position(|f| f.def.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| format!("AUTOSEARCH: unknown field {name}."))
    };
    let keys = keys.iter().map(field).collect::<Result<Vec<_>, _>>()?;
    if keys.iter().any(|&k| e.buf[k].trim().is_empty()) {
        return Ok(Vec::new());
    }
    let mut display = words
        .get(split + 1..)
        .unwrap_or_default()
        .iter()
        .filter(|w| !w.eq_ignore_ascii_case("CONTINUENEW"))
        .map(field)
        .collect::<Result<Vec<_>, _>>()?;
    if display.is_empty() {
        display = keys.clone();
        for (i, f) in e.form.fields.iter().enumerate() {
            if display.len() >= 6 {
                break;
            }
            if f.def.kind.has_data()
                && !matches!(f.def.kind, FieldType::Grid | FieldType::Image)
                && !display.contains(&i)
            {
                display.push(i);
            }
        }
    }
    let all = e.project.load_all(&e.form).map_err(|err| err.to_string())?;
    let current = e.current_id();
    let mut hits = Vec::new();
    for (i, r) in e.records.iter().enumerate().filter(|(_, r)| !r.deleted) {
        let Some(values) = all.get(&r.global_id) else { continue };
        let value = |k: usize| {
            let f = &e.form.fields[k].def;
            values
                .iter()
                .find(|(n, _)| n == &f.name)
                .map(|(_, v)| crate::model::to_text(f, v))
                .unwrap_or_default()
        };
        if !keys.iter().all(|&k| value(k).trim().eq_ignore_ascii_case(e.buf[k].trim())) {
            continue;
        }
        if current.as_ref() == Some(&r.global_id) {
            if !always {
                return Ok(Vec::new());
            }
            continue;
        }
        hits.push(Hit {
            number: i + 1,
            global_id: r.global_id.clone(),
            deleted: false,
            cells: display
                .iter()
                .map(|&k| format!("{}: {}", e.form.fields[k].def.name, value(k)))
                .collect(),
        });
    }
    Ok(hits)
}

/// What the Find window asks Enter to do.
pub enum Action {
    None,
    Close,
    Open(String),
}

/// The Find window, in place of the form page.
pub fn ui(ui: &mut egui::Ui, e: &crate::model::Entry, f: &mut FindView) -> Action {
    let mut act = Action::None;
    ui.horizontal(|ui| {
        ui.heading("Find records");
        if ui.button("Back to the form").on_hover_text("Esc").clicked()
            || ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            act = Action::Close;
        }
    });
    ui.label(egui::RichText::new("Pick fields on the left, type what to look for, press Enter. All the fields must match.").weak());
    ui.label(egui::RichText::new("Smith OR Doe  ·  *heart* (contains)  ·  <10, >4/1/2009  ·  (+) yes, (-) no, (.) missing  ·  capitals do not matter").small().weak());
    ui.add_space(8.0);
    let mut run = false;
    ui.horizontal_top(|ui| {
        // the form's fields
        ui.vertical(|ui| {
            ui.set_width(220.0);
            ui.label(egui::RichText::new("Fields").strong());
            egui::ScrollArea::vertical().id_salt("find-fields").max_height(260.0).show(ui, |ui| {
                for fd in e.form.fields.iter().filter(|x| {
                    x.def.kind.has_data()
                        && !matches!(x.def.kind, FieldType::Image | FieldType::Grid)
                }) {
                    let at = f.chosen.iter().position(|(n, _)| n == &fd.def.name);
                    let label = if fd.def.prompt.trim().is_empty() || fd.def.prompt == fd.def.name {
                        fd.def.name.clone()
                    } else {
                        format!("{}  ({})", fd.def.name, fd.def.prompt)
                    };
                    if ui.selectable_label(at.is_some(), label).clicked() {
                        match at {
                            Some(k) => {
                                f.chosen.remove(k);
                            }
                            None => {
                                f.chosen.push((fd.def.name.clone(), String::new()));
                                f.focus = true;
                            }
                        }
                    }
                }
            });
        });
        // space, not a separator: a separator would stretch to the bottom
        // and push the results out of sight
        ui.add_space(24.0);
        // what to look for
        ui.vertical(|ui| {
            if f.chosen.is_empty() {
                ui.label(egui::RichText::new("Click a field to search in it.").weak());
            }
            let last = f.chosen.len().saturating_sub(1);
            let focus = std::mem::take(&mut f.focus);
            egui::Grid::new("find-boxes").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                for (k, (name, typed)) in f.chosen.iter_mut().enumerate() {
                    ui.label(name.as_str());
                    let r = ui.add(egui::TextEdit::singleline(typed).desired_width(260.0));
                    if focus && k == last {
                        r.request_focus();
                    }
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        run = true;
                    }
                    ui.end_row();
                }
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(!f.chosen.is_empty(), egui::Button::new("Search")).clicked() {
                    run = true;
                }
                if ui.button("Reset").clicked() {
                    *f = FindView::default();
                }
            });
        });
    });
    if run {
        f.run(e);
    }
    if !f.message.is_empty() {
        ui.add_space(6.0);
        ui.label(egui::RichText::new(&f.message).strong());
    }
    if !f.hits.is_empty() {
        ui.add_space(4.0);
        egui::ScrollArea::both().id_salt("find-hits").show(ui, |ui| {
            egui::Grid::new("find-results")
                .striped(true)
                .num_columns(f.columns.len() + 2)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    ui.label(egui::RichText::new("Record").strong());
                    for c in &f.columns {
                        ui.label(egui::RichText::new(c).strong());
                    }
                    ui.label("");
                    ui.end_row();
                    for h in &f.hits {
                        if ui
                            .link(format!(
                                "{}{}",
                                h.number,
                                if h.deleted { " (deleted)" } else { "" }
                            ))
                            .on_hover_text("Open this record")
                            .clicked()
                        {
                            act = Action::Open(h.global_id.clone());
                        }
                        for c in &h.cells {
                            let short: String = c.chars().take(40).collect();
                            ui.label(if c.chars().count() > 40 {
                                format!("{short}…")
                            } else {
                                short
                            });
                        }
                        if ui.small_button("Open").clicked() {
                            act = Action::Open(h.global_id.clone());
                        }
                        ui.end_row();
                    }
                });
        });
    }
    act
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(name: &str, kind: FieldType) -> FieldDef {
        FieldDef::new(name, name, kind)
    }

    #[test]
    fn the_guide_s_search_rules() {
        let text = def("LastName", FieldType::Text);
        let t = |s: &str| FieldValue::Text(s.into());
        // same value, capitals do not matter
        assert!(matches(&text, &t("Smith"), "smith"));
        assert!(!matches(&text, &t("Smithson"), "smith"));
        // OR within a field
        assert!(matches(&text, &t("Doe"), "Smith OR Doe"));
        assert!(matches(&text, &t("Doe"), "smith or doe"));
        assert!(!matches(&text, &t("Roe"), "Smith OR Doe"));
        // wildcards
        let dx = def("Diagnoses", FieldType::Multiline);
        assert!(matches(&dx, &t("Chronic heart failure"), "*heart*"));
        assert!(matches(&dx, &t("Heart attack"), "heart*"));
        assert!(!matches(&dx, &t("Heart attack"), "*failure"));
        assert!(matches(&dx, &t("Heart attack"), "h*t a*k"));
        // numbers and dates, with < >
        let age = def("Age", FieldType::Number);
        assert!(matches(&age, &FieldValue::Number(9.0), "<10"));
        assert!(!matches(&age, &FieldValue::Number(10.0), "<10"));
        assert!(matches(&age, &FieldValue::Number(10.0), "<=10"));
        assert!(matches(&age, &FieldValue::Number(42.0), "42"));
        assert!(matches(&age, &FieldValue::Number(70.0), "<5 OR >65"));
        let onset = def("Onset", FieldType::Date);
        let d = FieldValue::Date(Date::from_ymd(2009, 4, 12).unwrap());
        assert!(matches(&onset, &d, "4/12/2009"));
        assert!(matches(&onset, &d, "2009-04-12"));
        assert!(matches(&onset, &d, ">4/1/2009"));
        assert!(!matches(&onset, &d, "<2009-04-12"));
        // yes / no / missing
        let ill = def("Ill", FieldType::YesNo);
        assert!(matches(&ill, &FieldValue::Bool(true), "(+)"));
        assert!(matches(&ill, &FieldValue::Bool(false), "(-)"));
        assert!(matches(&ill, &FieldValue::Bool(true), "yes"));
        assert!(!matches(&ill, &FieldValue::Bool(false), "(+)"));
        assert!(matches(&ill, &FieldValue::Missing, "(.)"));
        assert!(!matches(&ill, &FieldValue::Missing, "(-)"));
        // options: Epi Info's number (from 0) or the label
        let mut sex = def("Sex", FieldType::Option);
        sex.choices = vec!["Male".into(), "Female".into()];
        assert!(matches(&sex, &FieldValue::Choice(1), "1"));
        assert!(matches(&sex, &FieldValue::Choice(1), "female"));
        assert!(!matches(&sex, &FieldValue::Choice(0), "Female"));
        // coded list: the code (as Epi Info), the meaning or the whole
        let mut g = def("Gender", FieldType::CommentLegal);
        g.choices = vec!["F- Female".into(), "M- Male".into()];
        assert!(matches(&g, &t("F"), "F"));
        assert!(matches(&g, &t("F"), "female"));
        assert!(matches(&g, &t("F"), "F- Female"));
        assert!(!matches(&g, &t("M"), "F"));
        // nothing typed: no condition
        assert!(matches(&text, &FieldValue::Missing, "  "));
    }

    #[test]
    fn every_chosen_field_must_match() {
        let fields = vec![def("Name", FieldType::Text), def("Age", FieldType::Number)];
        let rows: Vec<(String, Vec<(String, FieldValue)>)> = vec![
            (
                "a".into(),
                vec![
                    ("Name".into(), FieldValue::Text("Ann".into())),
                    ("Age".into(), FieldValue::Number(30.0)),
                ],
            ),
            (
                "b".into(),
                vec![
                    ("Name".into(), FieldValue::Text("Ann".into())),
                    ("Age".into(), FieldValue::Number(8.0)),
                ],
            ),
            (
                "c".into(),
                vec![
                    ("Name".into(), FieldValue::Text("Bo".into())),
                    ("Age".into(), FieldValue::Number(8.0)),
                ],
            ),
        ];
        let it = || rows.iter().map(|(g, v)| (g.as_str(), v.as_slice()));
        let q = |pairs: &[(&str, &str)]| {
            pairs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>()
        };
        assert_eq!(search(&fields, it(), &q(&[("Name", "ann")])), ["a", "b"]);
        assert_eq!(search(&fields, it(), &q(&[("Name", "ann"), ("Age", "<18")])), ["b"]);
        assert_eq!(search(&fields, it(), &q(&[("name", "ANN OR bo"), ("Age", "8")])), ["b", "c"]);
        assert_eq!(search(&fields, it(), &q(&[("Age", "")])).len(), 3);
    }
}
