//! The entry logic without the window: the record being edited as text
//! boxes, turned into values and checked on save; moving between records;
//! a demo project. Tested on its own.

use epi_analysis::program::{eval, parse_expr, DefineScope, Expr, Val};
use epi_data::project::{
    comment_code, parse_entry, validate, FieldDef, FieldType, FieldValue, Form, Project, RecordId,
    RuleKind,
};
use epi_data::DataError;
use epi_data::{Column, ColumnData, Dataset};
use std::path::Path;

/// What is typed in each field of the form (same order as `form.fields`):
/// text as typed; "Yes"/"No"/"" for yes/no and checkboxes; the option's
/// position for options; the full entry for comment legal.
pub type Buffer = Vec<String>;

/// A field's stored value as the text the entry widget shows.
pub fn to_text(def: &FieldDef, v: &FieldValue) -> String {
    match v {
        FieldValue::Missing => String::new(),
        FieldValue::Text(t) if def.kind == FieldType::CommentLegal => {
            // stored as the code; shown as the whole "code- meaning"
            def.choices
                .iter()
                .find(|c| comment_code(c) == t.trim())
                .cloned()
                .unwrap_or_else(|| t.clone())
        }
        FieldValue::Text(t) => t.clone(),
        FieldValue::Number(x) => {
            if x.fract() == 0.0 && x.abs() < 1e15 {
                format!("{}", *x as i64)
            } else {
                format!("{x}")
            }
        }
        FieldValue::Date(d) => d.to_string(),
        FieldValue::DateTime(d) => d.to_string(),
        FieldValue::Bool(b) => if *b { "Yes" } else { "No" }.into(),
        FieldValue::Choice(i) => i.to_string(),
        FieldValue::Image(b) => stored_photo(b.len()),
    }
}

/// What an image field's box holds for a picture already in the record.
pub fn stored_photo(bytes: usize) -> String {
    format!("{STORED}{} KB)", bytes.div_ceil(1000))
}
pub const STORED: &str = "(photo in record, ";

/// Read a picture file for an image field: it must be a picture this app
/// can show (JPEG, PNG, WebP) and at most 10 MB.
pub fn read_picture(path: &str) -> Result<Vec<u8>, String> {
    let p = epi_data::resolve(&std::env::current_dir().unwrap_or_default(), path.trim());
    let meta = std::fs::metadata(&p).map_err(|_| format!("there is no file {}", p.display()))?;
    if meta.len() as usize > epi_data::project::MAX_IMAGE {
        return Err(format!(
            "the picture is {} MB; at most 10 MB (make it smaller first)",
            meta.len() / 1_000_000
        ));
    }
    let b = std::fs::read(&p).map_err(|e| e.to_string())?;
    match image::guess_format(&b) {
        Ok(image::ImageFormat::Jpeg | image::ImageFormat::Png | image::ImageFormat::WebP) => Ok(b),
        _ => Err("not a picture this can take (JPEG, PNG or WebP)".into()),
    }
}

/// An empty record.
pub fn blank(form: &Form) -> Buffer {
    vec![String::new(); form.fields.len()]
}

/// Load a record into a buffer.
pub fn load(project: &Project, form: &Form, global_id: &str) -> Result<Buffer, DataError> {
    let vals = project.load(form, global_id)?;
    form.fields
        .iter()
        .map(|f| {
            if f.def.kind == FieldType::Grid {
                return project.grid_rows(form, &f.def.name, global_id).map(|r| grid_text(&r));
            }
            Ok(vals
                .iter()
                .find(|(n, _)| *n == f.def.name)
                .map(|(_, v)| to_text(&f.def, v))
                .unwrap_or_default())
        })
        .collect()
}

/// A grid's rows as its buffer text: rows on lines, cells split by tabs.
pub fn grid_text(rows: &[Vec<String>]) -> String {
    rows.iter()
        .map(|r| r.iter().map(|c| c.replace(['\t', '\n'], " ")).collect::<Vec<_>>().join("\t"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A grid buffer back into rows of `n` cells.
pub fn grid_rows(text: &str, n: usize) -> Vec<Vec<String>> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split('\n')
        .map(|l| {
            let mut r: Vec<String> = l.split('\t').map(str::to_string).collect();
            r.resize(n, String::new());
            r
        })
        .collect()
}

/// What is wrong in a grid's cells, if anything.
pub fn grid_problem(def: &epi_data::project::FieldDef, text: &str) -> Option<String> {
    for (r, row) in grid_rows(text, def.grid.len()).iter().enumerate() {
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        for (c, cell) in def.grid.iter().zip(row) {
            let t = cell.trim();
            if t.is_empty() {
                continue;
            }
            let ok = match c.kind {
                FieldType::Number => t.parse::<f64>().is_ok(),
                FieldType::Date => epi_data::Date::parse(t).is_some(),
                FieldType::YesNo => {
                    matches!(t.to_lowercase().as_str(), "yes" | "no" | "y" | "n" | "1" | "0")
                }
                FieldType::LegalValues => c.choices.is_empty() || c.choices.iter().any(|x| x == t),
                _ => true,
            };
            if !ok {
                return Some(format!("row {}, {}: \"{t}\" is not right", r + 1, c.text));
            }
        }
    }
    None
}

/// Turn the buffer into values, checking each field. Errors are per field
/// (index into `form.fields`, message).
/// Turn the buffer into values, checking each field (errors per field:
/// index into `form.fields`, message). Hidden fields are saved empty and
/// not checked.
pub fn values_shown(
    form: &Form,
    buf: &Buffer,
    shown: &[bool],
) -> Result<Vec<(String, FieldValue)>, Vec<(usize, String)>> {
    let (mut out, mut errs) = (Vec::new(), Vec::new());
    for (i, f) in form.fields.iter().enumerate() {
        if !f.def.kind.has_data() {
            continue;
        }
        if !shown.get(i).copied().unwrap_or(true) {
            out.push((f.def.name.clone(), FieldValue::Missing));
            continue;
        }
        if f.def.kind == FieldType::Image {
            let t = buf[i].trim();
            if t.starts_with(STORED) {
                continue; // the picture already in the record stays
            }
            match if t.is_empty() {
                Ok(FieldValue::Missing)
            } else {
                read_picture(t).map(FieldValue::Image)
            }
            .and_then(|v| validate(&f.def, &v).map(|_| v))
            {
                Ok(v) => out.push((f.def.name.clone(), v)),
                Err(e) => errs.push((i, e)),
            }
            continue;
        }
        match parse_entry(f.def.kind, &buf[i]).and_then(|v| validate(&f.def, &v).map(|_| v)) {
            Ok(v) => out.push((f.def.name.clone(), v)),
            Err(e) => errs.push((i, e)),
        }
    }
    if errs.is_empty() {
        Ok(out)
    } else {
        Err(errs)
    }
}

/// Where the editor is: a saved record (its position in `records`) or a
/// new one not saved yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Record(usize),
    New,
}

/// The state of entry into one form.
pub struct Entry {
    pub project: Project,
    pub form: Form,
    pub records: Vec<RecordId>,
    pub at: Position,
    pub buf: Buffer,
    /// What the buffer held when loaded (to know whether it changed).
    pub saved: Buffer,
    pub errors: Vec<(usize, String)>,
    pub page: usize,
    /// The form's rules, ready to evaluate: (field index, kind, expression, message).
    pub rules: Vec<(usize, RuleKind, Expr, String)>,
    /// Rules that could not be read (field, problem), to show in Design.
    pub rule_problems: Vec<(String, String)>,
    /// The rules' expressions as written (field index, kind, text).
    rule_texts: Vec<(usize, RuleKind, String)>,
    /// A related form opened from a parent record: that record's
    /// GlobalRecordId. Only its records are shown; new ones link to it.
    pub parent: Option<String>,
    /// Per field: how many linked records a related-form button has.
    pub child_counts: Vec<usize>,
    /// Pictures in the record shown (field index → bytes).
    pub photos: std::collections::HashMap<usize, Vec<u8>>,
    /// The form's own Epi Info check code (not our rules), and its state.
    pub cc: crate::checkcode::Program,
    pub cc_vars: Vec<(String, String)>,
    /// Per field: disabled, hidden, highlighted by check code.
    pub cc_disabled: Vec<bool>,
    pub cc_hidden: Vec<bool>,
    pub cc_high: Vec<bool>,
    /// What runs left for the window to do: messages, GOTO, NEWRECORD…
    pub cc_out: crate::checkcode::Effects,
    /// Where the waiting DIALOG question's block runs (for its GOTO rule).
    pub cc_pending_scope: Option<crate::checkcode::Scope>,
    /// Which record is on screen: a new number each time another record
    /// (or a fresh new one) is shown, unique across forms and projects.
    /// Saving in place keeps it, so check code's record blocks run once
    /// per record shown.
    pub shown: u64,
    /// When this form was opened (a `shown` number), for Form Before.
    pub opened: u64,
    /// The values when Codes fields were last looked at: their targets
    /// change only when a choice changes, not when a record is opened.
    pub codes_seen: Vec<String>,
}

/// The next `Entry::shown` number.
fn next_shown() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// A field chosen from a list (Codes, legal values, coded list).
fn is_list(k: FieldType) -> bool {
    matches!(k, FieldType::Codes | FieldType::LegalValues | FieldType::CommentLegal)
}

/// The distinct values of column `k` in the code table's rows for `chosen`.
fn matching(table: &[Vec<String>], chosen: &str, k: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in table.iter().skip(1).filter(|r| r.first().is_some_and(|c| c.trim() == chosen)) {
        if let Some(v) = r.get(k).map(|v| v.trim()).filter(|v| !v.is_empty()) {
            if !out.iter().any(|x| x == v) {
                out.push(v.to_string());
            }
        }
    }
    out
}

/// Codes fields, as Epi Info, when a choice changes (compared with
/// `before`; a record just opened is left as stored):
///
/// - a plain field it fills gets the value when exactly one row matches,
///   and is cleared otherwise — never left from an earlier choice;
/// - a field that is itself a list (a state's counties) is narrowed, not
///   filled; its choice is cleared if the new parent no longer allows it.
///
/// Changes cascade (a county cleared clears its code). True if anything
/// changed.
pub fn fill_codes(form: &Form, buf: &mut [String], before: &[String]) -> bool {
    let mut changed = false;
    // what each round compares with: first the values before, then the
    // values at the start of the round before (so a field changed in one
    // round has its own targets handled in the next: State → County → code)
    let mut prev: Vec<String> = before.to_vec();
    for _ in 0..4 {
        let start = buf.to_vec();
        let mut round = false;
        for (i, f) in form.fields.iter().enumerate().filter(|(_, f)| f.def.kind == FieldType::Codes)
        {
            let now = buf.get(i).map(|t| t.trim().to_string()).unwrap_or_default();
            if prev.get(i).map(|t| t.trim()) == Some(now.as_str()) {
                continue;
            }
            let Some(head) = f.def.code_table.first() else { continue };
            for (k, target) in head.iter().enumerate().skip(1) {
                let Some(j) =
                    form.fields.iter().position(|x| x.def.name.eq_ignore_ascii_case(target))
                else {
                    continue;
                };
                if j >= buf.len() {
                    continue;
                }
                let v = if is_list(form.fields[j].def.kind) {
                    // keep the child's choice only if the new parent allows it
                    let allowed = matching(&f.def.code_table, &now, k);
                    if now.is_empty() || !allowed.iter().any(|a| a == buf[j].trim()) {
                        String::new()
                    } else {
                        buf[j].clone()
                    }
                } else if now.is_empty() {
                    String::new()
                } else {
                    match matching(&f.def.code_table, &now, k).as_slice() {
                        [one] => one.clone(),
                        _ => String::new(),
                    }
                };
                if buf[j] != v {
                    buf[j] = v;
                    changed = true;
                    round = true;
                }
            }
        }
        if !round {
            break;
        }
        prev = start;
    }
    changed
}

/// A list narrowed by another Codes field (a state's counties): the
/// choices allowed now, or None when not narrowed.
pub fn narrowed(form: &Form, buf: &[String], i: usize) -> Option<Vec<String>> {
    let name = &form.fields.get(i)?.def.name;
    for (p, f) in
        form.fields.iter().enumerate().filter(|(p, f)| *p != i && f.def.kind == FieldType::Codes)
    {
        let Some(k) = f
            .def
            .code_table
            .first()
            .and_then(|h| h.iter().skip(1).position(|t| t.eq_ignore_ascii_case(name)))
        else {
            continue;
        };
        let chosen = buf.get(p).map(|t| t.trim()).unwrap_or("");
        if !chosen.is_empty() {
            return Some(matching(&f.def.code_table, chosen, k + 1));
        }
    }
    None
}

/// The fields a Codes field fills (by index), with the field filling them.
pub fn filled_by(form: &Form) -> Vec<Option<usize>> {
    let mut by = vec![None; form.fields.len()];
    for (i, f) in form.fields.iter().enumerate().filter(|(_, f)| f.def.kind == FieldType::Codes) {
        for target in f.def.code_table.first().into_iter().flatten().skip(1) {
            // a list it narrows is still chosen by hand
            if let Some(j) = form
                .fields
                .iter()
                .position(|x| x.def.name.eq_ignore_ascii_case(target) && !is_list(x.def.kind))
            {
                by[j] = Some(i);
            }
        }
    }
    by
}

/// How a page is laid out: blocks of rows, each block plain or inside a
/// Group box (the group field's index); a row is one field or several side
/// by side. Only fields `visible` says are shown; group fields themselves
/// are titles, not rows.
pub fn page_blocks(
    form: &Form,
    page_id: Option<i64>,
    visible: impl Fn(usize) -> bool,
) -> Vec<(Option<usize>, Vec<Vec<usize>>)> {
    let vis: Vec<usize> = (0..form.fields.len())
        .filter(|&i| Some(form.fields[i].page_id) == page_id && visible(i))
        .collect();
    // which group box each field is in (Epi Info's Group lists its fields)
    let mut group_of: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for &g in vis.iter().filter(|&&g| form.fields[g].def.kind == FieldType::Group) {
        for name in &form.fields[g].def.choices {
            if let Some(j) =
                vis.iter().copied().find(|&j| form.fields[j].def.name.eq_ignore_ascii_case(name))
            {
                group_of.insert(j, g);
            }
        }
    }
    let mut blocks: Vec<(Option<usize>, Vec<Vec<usize>>)> = Vec::new();
    for &i in vis.iter().filter(|&&i| form.fields[i].def.kind != FieldType::Group) {
        let g = group_of.get(&i).copied();
        if blocks.last().is_none_or(|b| b.0 != g) {
            blocks.push((g, Vec::new()));
        }
        let rows = &mut blocks.last_mut().expect("pushed").1;
        let columns = g.and_then(|g| form.fields[g].def.group_columns);
        match rows.last_mut() {
            Some(row)
                if columns.map_or_else(
                    || epi_data::project::beside_previous(form, i),
                    |n| row.len() < n,
                ) =>
            {
                row.push(i)
            }
            _ => rows.push(vec![i]),
        }
    }
    blocks
}

/// GPS locations: pairs of number fields (latitude, longitude) such as
/// Latitude/Longitude or HomeLat/HomeLong, by field index.
pub fn gps_pairs(form: &Form) -> Vec<(usize, usize)> {
    fn stem(name: &str, ends: &[&str]) -> Option<String> {
        let l = name.to_lowercase();
        ends.iter().find_map(|e| l.strip_suffix(e).map(str::to_string))
    }
    let mut out = Vec::new();
    for (i, f) in form.fields.iter().enumerate() {
        if f.def.kind != FieldType::Number {
            continue;
        }
        let Some(s) = stem(&f.def.name, &["latitude", "lat"]) else { continue };
        let long = form.fields.iter().position(|g| {
            g.def.kind == FieldType::Number
                && stem(&g.def.name, &["longitude", "long", "lon", "lng"]).as_deref()
                    == Some(s.as_str())
        });
        if let Some(j) = long {
            out.push((i, j));
        }
    }
    out
}

/// A location pasted as one piece: "16.68, 97.21", "16.68N 97.21E", a map
/// link (".../@16.68,97.21,15z", "?q=16.68,97.21", "geo:16.68,97.21").
/// None unless it holds a latitude and a longitude in range.
pub fn parse_location(text: &str) -> Option<(f64, f64)> {
    let t = text.trim();
    let t = if let Some(i) = t.find('@') { &t[i + 1..] } else { t };
    let t = ["q=", "query=", "ll=", "geo:", "mlat="]
        .iter()
        .find_map(|k| t.find(k).map(|i| &t[i + k.len()..]))
        .unwrap_or(t);
    let t = t.replace("&mlon=", ",");
    // numbers, each with an optional hemisphere letter after it
    let mut nums: Vec<f64> = Vec::new();
    let chars: Vec<char> = t.chars().collect();
    let mut i = 0;
    while i < chars.len() && nums.len() < 2 {
        let c = chars[i];
        if c.is_ascii_digit()
            || ((c == '-' || c == '+') && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit()))
        {
            let start = i;
            i += 1;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            let mut v: f64 = chars[start..i].iter().collect::<String>().parse().ok()?;
            let mut j = i;
            while j < chars.len() && chars[j] == ' ' {
                j += 1;
            }
            match chars.get(j).map(|c| c.to_ascii_uppercase()) {
                Some('S') | Some('W') => {
                    v = -v.abs();
                    i = j + 1;
                }
                Some('N') | Some('E') => i = j + 1,
                _ => {}
            }
            nums.push(v);
        } else {
            i += 1;
        }
    }
    match nums[..] {
        [lat, long] if (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&long) => {
            Some((lat, long))
        }
        _ => None,
    }
}

/// A form's records; with a parent, only those linked to it.
fn fetch(project: &Project, form: &Form, parent: Option<&str>) -> Result<Vec<RecordId>, DataError> {
    let mut r = project.records(form)?;
    if let Some(p) = parent {
        r.retain(|x| x.fkey.as_deref() == Some(p));
    }
    Ok(r)
}

/// One record as a dataset (one row), for evaluating rules. A field whose
/// text is not (yet) a valid value counts as missing.
pub fn record_dataset(form: &Form, buf: &Buffer) -> Dataset {
    let columns = form
        .fields
        .iter()
        .enumerate()
        .filter(|(_, f)| f.def.kind.has_data())
        .map(|(i, f)| {
            let v = parse_entry(f.def.kind, buf.get(i).map(String::as_str).unwrap_or(""))
                .unwrap_or(FieldValue::Missing);
            let data = match f.def.kind {
                FieldType::Number | FieldType::Option => ColumnData::Number(vec![match v {
                    FieldValue::Number(x) => Some(x),
                    FieldValue::Choice(c) => Some(c as f64),
                    _ => None,
                }]),
                FieldType::YesNo | FieldType::Checkbox => {
                    ColumnData::YesNo(vec![if let FieldValue::Bool(b) = v {
                        Some(b)
                    } else {
                        None
                    }])
                }
                FieldType::Date => {
                    ColumnData::Date(vec![if let FieldValue::Date(d) = v { Some(d) } else { None }])
                }
                FieldType::DateTime => {
                    ColumnData::DateTime(vec![if let FieldValue::DateTime(d) = v {
                        Some(d)
                    } else {
                        None
                    }])
                }
                FieldType::CommentLegal => ColumnData::Text(vec![if let FieldValue::Text(t) = v {
                    Some(comment_code(&t).to_string())
                } else {
                    None
                }]),
                _ => {
                    ColumnData::Text(vec![if let FieldValue::Text(t) = v { Some(t) } else { None }])
                }
            };
            Column::new(f.def.name.clone(), data)
        })
        .collect();
    Dataset { columns }
}

/// A calculated value as the text its field shows.
pub fn val_text(kind: FieldType, v: &Val) -> String {
    match v {
        Val::Missing => String::new(),
        Val::Num(x) if kind == FieldType::Number => {
            let r = (x * 1e6).round() / 1e6;
            if r.fract() == 0.0 {
                format!("{}", r as i64)
            } else {
                format!("{r}")
            }
        }
        Val::Num(x) if matches!(kind, FieldType::YesNo | FieldType::Checkbox) => {
            if *x != 0.0 { "Yes" } else { "No" }.into()
        }
        Val::Num(x) => format!("{x}"),
        Val::Bool(b) => if *b { "Yes" } else { "No" }.into(),
        Val::Text(t) => t.clone(),
        Val::Date(d) => d.to_string(),
        Val::DateTime(d) => {
            if kind == FieldType::Date {
                d.date().to_string()
            } else {
                d.to_string()
            }
        }
    }
}

impl Entry {
    pub fn open(project: Project, form_name: &str) -> Result<Entry, DataError> {
        Entry::open_with(project, form_name, None)
    }

    /// Open a form; with `parent`, only the records linked to that record.
    pub fn open_with(
        project: Project,
        form_name: &str,
        parent: Option<String>,
    ) -> Result<Entry, DataError> {
        let form = project.form(form_name)?;
        let records = fetch(&project, &form, parent.as_deref())?;
        let mut e = Entry {
            buf: blank(&form),
            saved: blank(&form),
            project,
            form,
            records,
            at: Position::New,
            errors: Vec::new(),
            page: 0,
            rules: Vec::new(),
            rule_problems: Vec::new(),
            rule_texts: Vec::new(),
            parent,
            child_counts: Vec::new(),
            photos: Default::default(),
            cc: Default::default(),
            cc_vars: Vec::new(),
            cc_disabled: Vec::new(),
            cc_hidden: Vec::new(),
            cc_high: Vec::new(),
            cc_out: Default::default(),
            cc_pending_scope: None,
            shown: next_shown(),
            opened: next_shown(),
            codes_seen: Vec::new(),
        };
        e.load_rules()?;
        if e.records.is_empty() {
            e.apply_defaults();
        }
        if !e.records.is_empty() {
            e.go(Position::Record(e.records.len() - 1))?;
        }
        e.count_children();
        Ok(e)
    }

    pub fn parent_values(&self) -> Vec<(String, String)> {
        self.form
            .fields
            .iter()
            .zip(&self.buf)
            .filter(|(f, _)| f.def.kind.has_data())
            .map(|(f, v)| {
                let value = if f.def.kind == FieldType::CommentLegal {
                    comment_code(v).to_string()
                } else {
                    v.clone()
                };
                (f.def.name.clone(), value)
            })
            .collect()
    }

    pub fn inherit_parent(&mut self, values: Vec<(String, String)>) {
        for (name, value) in values {
            if !self.form.fields.iter().any(|f| f.def.name.eq_ignore_ascii_case(&name))
                && !self.cc_vars.iter().any(|(n, _)| n.eq_ignore_ascii_case(&name))
            {
                self.cc_vars.push((name, value));
            }
        }
    }

    /// The GlobalRecordId of the record shown (None for an unsaved one).
    pub fn current_id(&self) -> Option<String> {
        match self.at {
            Position::Record(i) => self.records.get(i).map(|r| r.global_id.clone()),
            Position::New => None,
        }
    }

    /// Show the record with this GlobalRecordId (if it is here).
    pub fn go_to_id(&mut self, gid: &str) -> Result<bool, DataError> {
        match self.records.iter().position(|r| r.global_id == gid) {
            Some(i) => self.go(Position::Record(i)),
            None => Ok(true),
        }
    }

    /// Save the record shown, even a blank new one, so records of a related
    /// form can link to it. None (errors shown) if it cannot be saved.
    pub fn save_for_link(&mut self) -> Result<Option<String>, DataError> {
        if !self.save()? {
            return Ok(None);
        }
        if self.at == Position::New {
            let vals = match self.checked_values() {
                Ok(v) => v,
                Err(errs) => {
                    self.errors = errs;
                    return Ok(None);
                }
            };
            let grids = self.grid_values();
            let (gid, records) = self.project.save_with_details(
                &self.form,
                None,
                &vals,
                &grids,
                self.parent.as_deref(),
            )?;
            self.records = records;
            self.at = Position::Record(
                self.records
                    .iter()
                    .position(|r| r.global_id == gid)
                    .expect("record returned by save"),
            );
            self.saved = self.buf.clone();
        }
        Ok(self.current_id())
    }

    pub fn can_place_pin(&self, pair: (usize, usize)) -> bool {
        let calculated = super::calculated(&self.form, &self.rules);
        let visible = self.visible();
        gps_pairs(&self.form).contains(&pair)
            && [pair.0, pair.1].into_iter().all(|i| {
                visible[i]
                    && !self.form.fields[i].def.read_only
                    && !calculated[i]
                    && !self.cc_disabled.get(i).copied().unwrap_or(false)
            })
    }

    pub fn place_pin(&mut self, pair: (usize, usize), (lat, lon): (f64, f64)) {
        if self.can_place_pin(pair)
            && (-90.0..=90.0).contains(&lat)
            && (-180.0..=180.0).contains(&lon)
        {
            (self.buf[pair.0], self.buf[pair.1]) = (format!("{lat:.6}"), format!("{lon:.6}"));
        }
    }

    /// A whole location typed or pasted into a latitude box goes into both
    /// boxes of its pair. True if something was split.
    pub fn split_locations(&mut self) -> bool {
        let mut done = false;
        for (lat, long) in gps_pairs(&self.form) {
            let Some(t) = self.buf.get(lat) else { continue };
            // one number alone is just a latitude
            if t.trim().parse::<f64>().is_ok() {
                continue;
            }
            if let Some((a, b)) = parse_location(t) {
                self.buf[lat] = format!("{a}");
                if let Some(x) = self.buf.get_mut(long) {
                    *x = format!("{b}");
                }
                done = true;
            }
        }
        done
    }

    /// The grids' rows for this record (blank rows left out).
    fn grid_values(&self) -> Vec<(String, Vec<Vec<String>>)> {
        self.form
            .fields
            .iter()
            .enumerate()
            .filter(|(_, f)| f.def.kind == FieldType::Grid)
            .map(|(i, f)| (f.def.name.clone(), grid_rows(&self.buf[i], f.def.grid.len())))
            .collect()
    }

    /// Refresh the record counts shown on related-form buttons, and the
    /// record's pictures.
    pub fn count_children(&mut self) {
        let gid = self.current_id();
        self.photos.clear();
        if let Some(g) = &gid {
            if self.form.fields.iter().any(|f| f.def.kind == FieldType::Image) {
                if let Ok(vals) = self.project.load(&self.form, g) {
                    for (i, f) in self.form.fields.iter().enumerate() {
                        if let Some((_, FieldValue::Image(b))) =
                            vals.iter().find(|(n, _)| *n == f.def.name)
                        {
                            self.photos.insert(i, b.clone());
                        }
                    }
                }
            }
        }
        self.child_counts = self
            .form
            .fields
            .iter()
            .map(|f| match (&f.def.related, &gid) {
                (Some(t), Some(g)) if f.def.kind == FieldType::Related => {
                    self.project.children(t, g).unwrap_or(0)
                }
                _ => 0,
            })
            .collect();
    }

    /// The expression text of field `i`'s rule of `kind` (empty if none).
    fn project_rule_text(&self, i: usize, kind: RuleKind) -> String {
        self.rule_texts
            .iter()
            .find(|(j, k, _)| *j == i && *k == kind)
            .map(|(_, _, t)| t.clone())
            .unwrap_or_default()
    }

    fn load_rules(&mut self) -> Result<(), DataError> {
        // the form's own check code, made in Epi Info 7
        let code = self.project.foreign_check_code(&self.form)?;
        self.cc = crate::checkcode::parse(&code, &self.form.name);
        for d in &self.cc.defines {
            if !self.cc_vars.iter().any(|(n, _)| n.eq_ignore_ascii_case(&d.name)) {
                self.cc_vars.push((d.name.clone(), String::new()));
            }
        }
        self.load_permanent_values();
        self.cc_reset();
        self.rules.clear();
        self.rule_texts.clear();
        self.rule_problems.clear();
        for r in self.project.rules(&self.form)? {
            let Some(i) =
                self.form.fields.iter().position(|f| f.def.name.eq_ignore_ascii_case(&r.field))
            else {
                continue;
            };
            self.rule_texts.push((i, r.kind, r.expression.clone()));
            match parse_expr(&r.expression) {
                Ok(e) => self.rules.push((i, r.kind, e, r.message)),
                Err(err) => {
                    self.rule_problems.push((r.field, format!("{}: {}", r.expression, err.message)))
                }
            }
        }
        Ok(())
    }

    /// PERMANENT variables shared with Analysis: reload their values from
    /// the shared file into this form's slots (a define in the form declares
    /// which ones this form uses).
    fn load_permanent_values(&mut self) {
        let map = epi_analysis::program::load_permanents();
        for (name, (_, value)) in map {
            if let Some(slot) = self.cc_vars.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(&name))
            {
                slot.1 = val_text(FieldType::Text, &value);
            }
        }
    }

    /// STANDARD defines belong to the record being entered: opening another
    /// record starts them empty again (GLOBAL and PERMANENT keep theirs).
    fn reset_standard_defines(&mut self) {
        for d in self.cc.defines.iter().filter(|d| d.scope == DefineScope::Standard) {
            if let Some(slot) =
                self.cc_vars.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(&d.name))
            {
                slot.1.clear();
            }
        }
    }

    /// This form's GLOBAL defines and their values, to carry into a related form.
    pub fn globals(&self) -> Vec<(String, String)> {
        self.cc_vars
            .iter()
            .filter(|(n, _)| {
                self.cc
                    .defines
                    .iter()
                    .any(|d| d.name.eq_ignore_ascii_case(n) && d.scope == DefineScope::Global)
            })
            .cloned()
            .collect()
    }

    /// Take GLOBAL values from the form that opened this related form.
    pub fn adopt_globals(&mut self, globals: &[(String, String)]) {
        for (name, value) in globals {
            if let Some(slot) = self.cc_vars.iter_mut().find(|(n, _)| n.eq_ignore_ascii_case(name))
            {
                slot.1 = value.clone();
            } else {
                self.cc_vars.push((name.clone(), value.clone()));
            }
        }
    }

    /// Which fields show now (the "show only if" rules on what is typed).
    /// Fields hidden by a rule are left empty when saved.
    pub fn shown(&self) -> Vec<bool> {
        shown_for(&self.form, &self.rules, &self.buf)
    }

    /// Which fields are drawn: the rules, and check code's HIDE (which,
    /// as in Epi Info, keeps the value).
    pub fn visible(&self) -> Vec<bool> {
        let mut v = self.shown();
        for (k, h) in self.cc_hidden.iter().enumerate() {
            if *h && k < v.len() {
                v[k] = false;
            }
        }
        v
    }

    /// Every field enabled, shown, not highlighted (a record opens).
    pub fn cc_reset(&mut self) {
        let n = self.form.fields.len();
        self.cc_disabled = vec![false; n];
        self.cc_hidden = vec![false; n];
        self.cc_high = vec![false; n];
    }

    /// Run a block of the form's check code on the record shown.
    pub fn cc_run(&mut self, scope: &crate::checkcode::Scope, when: crate::checkcode::When) {
        if self.cc.blocks.is_empty() {
            return;
        }
        if self.cc_disabled.len() != self.form.fields.len() {
            self.cc_reset();
        }
        let fx = self.with_record(|cc, rec| crate::checkcode::run(cc, scope, when, rec));
        self.cc_apply(fx, scope);
    }

    /// The record as check code sees it (with ISUNIQUE's search), for `f`.
    fn with_record<R>(
        &mut self,
        f: impl FnOnce(&crate::checkcode::Program, &mut crate::checkcode::Record) -> R,
    ) -> R {
        let current = self.current_id();
        let (project, form, records) = (&self.project, &self.form, &self.records);
        // ISUNIQUE: no other saved (not deleted) record has the same values,
        // compared as AUTOSEARCH compares them
        let is_unique = |keys: &[(usize, String)]| -> Result<bool, String> {
            let all = project.load_all(form).map_err(|e| e.to_string())?;
            for r in records.iter().filter(|r| !r.deleted && Some(&r.global_id) != current.as_ref())
            {
                let Some(values) = all.get(&r.global_id) else { continue };
                let same = keys.iter().all(|(k, v)| {
                    let f = &form.fields[*k].def;
                    values
                        .iter()
                        .find(|(n, _)| n == &f.name)
                        .map(|(_, x)| to_text(f, x))
                        .unwrap_or_default()
                        .trim()
                        .eq_ignore_ascii_case(v.trim())
                });
                if same {
                    return Ok(false);
                }
            }
            Ok(true)
        };
        f(
            &self.cc,
            &mut crate::checkcode::Record {
                form: &self.form,
                buf: &mut self.buf,
                vars: &mut self.cc_vars,
                record_count: self.records.len(),
                is_unique: Some(&is_unique),
            },
        )
    }

    /// A DIALOG question was answered (None = Cancel): put the answer in and
    /// run the rest of the block.
    pub fn cc_answer(&mut self, answer: Option<String>) {
        let Some(pending) = self.cc_out.pending.take() else { return };
        let scope = self.cc_pending_scope.clone().unwrap_or(crate::checkcode::Scope::Record);
        let fx = self.with_record(|cc, rec| crate::checkcode::resume(cc, pending, answer, rec));
        self.cc_apply(fx, &scope);
    }

    /// Show what a block changed: enabled, hidden, highlighted fields and the
    /// things Enter does after it.
    fn cc_apply(&mut self, fx: crate::checkcode::Effects, scope: &crate::checkcode::Scope) {
        let pos =
            |n: &str| self.form.fields.iter().position(|f| f.def.name.eq_ignore_ascii_case(n));
        for (n, on) in &fx.enabled {
            if let Some(i) = pos(n) {
                self.cc_disabled[i] = !on;
            }
        }
        for (n, on) in &fx.hidden {
            if let Some(i) = pos(n) {
                self.cc_hidden[i] = *on;
            }
        }
        for (n, on) in &fx.highlighted {
            if let Some(i) = pos(n) {
                self.cc_high[i] = *on;
            }
        }
        let out = &mut self.cc_out;
        out.dialogs.extend(fx.dialogs);
        out.problems.extend(fx.problems);
        out.notes.extend(fx.notes);
        if fx.goto.is_some() && !matches!(scope, crate::checkcode::Scope::Record) {
            out.goto = fx.goto;
        }
        out.launches.extend(fx.launches);
        out.beep |= fx.beep;
        if fx.auto_search.is_some() {
            out.auto_search = fx.auto_search;
        }
        out.new_record |= fx.new_record;
        out.save_record |= fx.save_record;
        if fx.goto_form.is_some() {
            out.goto_form = fx.goto_form;
        }
        if fx.pending.is_some() {
            out.pending = fx.pending;
            self.cc_pending_scope = Some(scope.clone());
        }
        out.quit |= fx.quit;
    }

    /// Work out calculated fields from what is typed; true if any changed.
    pub fn calculate(&mut self) -> bool {
        if self.codes_seen.len() != self.buf.len() {
            self.codes_seen = self.buf.clone();
        }
        let mut changed = fill_codes(&self.form, &mut self.buf, &self.codes_seen);
        self.codes_seen = self.buf.clone();
        for (i, k, e, _) in &self.rules {
            if *k != RuleKind::Calculate {
                continue;
            }
            let d = record_dataset(&self.form, &self.buf);
            let t = eval(e, &d, 0)
                .map(|v| val_text(self.form.fields[*i].def.kind, &v))
                .unwrap_or_default();
            if self.buf[*i] != t {
                self.buf[*i] = t;
                changed = true;
            }
        }
        changed
    }

    /// Fill a new record's defaults (they do not count as typing).
    fn apply_defaults(&mut self) {
        // "Repeat last value": the last record's value (same village, interviewer…)
        if self.form.fields.iter().any(|f| f.def.repeat_last) {
            if let Some(last) = self.records.iter().rev().find(|r| !r.deleted) {
                if let Ok(vals) = self.project.load(&self.form, &last.global_id) {
                    for (i, f) in self.form.fields.iter().enumerate() {
                        if f.def.repeat_last
                            && f.def.kind != FieldType::Image
                            && self.buf[i].is_empty()
                        {
                            if let Some((_, v)) = vals.iter().find(|(n, _)| *n == f.def.name) {
                                self.buf[i] = to_text(&f.def, v);
                            }
                        }
                    }
                }
            }
        }
        // automatic IDs: made for each new record
        for (i, f) in self.form.fields.iter().enumerate() {
            if f.def.kind == FieldType::AutoId && self.buf[i].is_empty() {
                self.buf[i] = epi_data::project::new_guid();
            }
        }
        let d = record_dataset(&self.form, &self.buf);
        for (i, k, e, _) in &self.rules {
            if *k == RuleKind::Default && self.buf[*i].is_empty() {
                if let Ok(v) = eval(e, &d, 0) {
                    self.buf[*i] = val_text(self.form.fields[*i].def.kind, &v);
                }
            }
        }
        self.calculate();
        self.saved = self.buf.clone();
    }

    /// The record's values with every rule applied: hidden fields empty,
    /// calculated fields worked out, and the cross-field checks.
    pub fn checked_values(&mut self) -> Result<Vec<(String, FieldValue)>, Vec<(usize, String)>> {
        self.calculate();
        let shown = self.shown();
        // grids: every cell of the right kind
        let grid_errs: Vec<(usize, String)> = self
            .form
            .fields
            .iter()
            .enumerate()
            .filter(|(i, f)| {
                f.def.kind == FieldType::Grid && shown.get(*i).copied().unwrap_or(true)
            })
            .filter_map(|(i, f)| grid_problem(&f.def, &self.buf[i]).map(|m| (i, m)))
            .collect();
        let vals = match values_shown(&self.form, &self.buf, &shown) {
            Ok(v) if grid_errs.is_empty() => v,
            Ok(_) => return Err(grid_errs),
            Err(mut e) => {
                e.extend(grid_errs);
                return Err(e);
            }
        };
        let mut cleared = self.buf.clone();
        for (i, s) in shown.iter().enumerate() {
            if !s {
                cleared[i].clear();
            }
        }
        let d = record_dataset(&self.form, &cleared);
        // a check waits until every field it mentions has a value
        let complete = |i: usize| {
            let r = self.project_rule_text(i, RuleKind::Check);
            self.form.fields.iter().enumerate().all(|(j, f)| {
                !epi_data::project::mentions(&r, &f.def.name) || !cleared[j].trim().is_empty()
            })
        };
        let errs: Vec<(usize, String)> = self
            .rules
            .iter()
            .filter(|(i, k, _, _)| *k == RuleKind::Check && shown[*i] && complete(*i))
            .filter_map(|(i, _, e, m)| match eval(e, &d, 0) {
                // not yet decidable (a field is empty): no complaint
                Ok(Val::Missing) | Err(_) => None,
                Ok(Val::Bool(true)) => None,
                Ok(Val::Num(x)) if x != 0.0 => None,
                _ => Some((
                    *i,
                    if m.is_empty() {
                        "this does not pass its check".to_string()
                    } else {
                        m.clone()
                    },
                )),
            })
            .collect();
        if errs.is_empty() {
            Ok(vals)
        } else {
            Err(errs)
        }
    }

    /// Re-read the form after its design changed; stays on the same record.
    pub fn reload(&mut self) -> Result<(), DataError> {
        self.form = self.project.form(&self.form.name)?;
        self.load_rules()?;
        self.records = fetch(&self.project, &self.form, self.parent.as_deref())?;
        self.errors.clear();
        self.page = self.page.min(self.form.pages.len().saturating_sub(1));
        let at = match self.at {
            Position::Record(i) if i < self.records.len() => Position::Record(i),
            Position::Record(_) if !self.records.is_empty() => {
                Position::Record(self.records.len() - 1)
            }
            _ => Position::New,
        };
        self.at = at;
        self.buf = match at {
            Position::Record(i) => load(&self.project, &self.form, &self.records[i].global_id)?,
            Position::New => blank(&self.form),
        };
        self.saved = if at == Position::New { blank(&self.form) } else { self.buf.clone() };
        self.count_children();
        Ok(())
    }

    pub fn changed(&self) -> bool {
        self.buf != self.saved
    }

    /// Save the record being edited (if it changed). On a problem, the
    /// field errors are kept and `false` returned.
    pub fn save(&mut self) -> Result<bool, DataError> {
        if !self.changed() {
            self.errors.clear();
            return Ok(true);
        }
        // Epi Info's Record After, before the record is saved. Its changes
        // stand only if the save does: a failed save (fields in red, or a
        // write error) puts the values back, so a retry runs it once again,
        // not twice over (a counter goes up by one)
        let before = (
            self.buf.clone(),
            self.cc_vars.clone(),
            self.cc_disabled.clone(),
            self.cc_hidden.clone(),
            self.cc_high.clone(),
            self.cc_out.clone(),
            self.codes_seen.clone(),
        );
        self.cc_run(&crate::checkcode::Scope::Record, crate::checkcode::When::After);
        let vals = match self.checked_values() {
            Ok(v) => v,
            Err(errs) => {
                self.errors = errs;
                (
                    self.buf,
                    self.cc_vars,
                    self.cc_disabled,
                    self.cc_hidden,
                    self.cc_high,
                    self.cc_out,
                    self.codes_seen,
                ) = before;
                return Ok(false);
            }
        };
        let gid = match self.at {
            Position::Record(i) => Some(self.records[i].global_id.clone()),
            Position::New => None,
        };
        let grids = self.grid_values();
        let (gid, records) = match self.project.save_with_details(
            &self.form,
            gid.as_deref(),
            &vals,
            &grids,
            self.parent.as_deref(),
        ) {
            Ok(r) => r,
            Err(err) => {
                (
                    self.buf,
                    self.cc_vars,
                    self.cc_disabled,
                    self.cc_hidden,
                    self.cc_high,
                    self.cc_out,
                    self.codes_seen,
                ) = before;
                return Err(err);
            }
        };
        self.records = records;
        self.at = Position::Record(
            self.records.iter().position(|r| r.global_id == gid).expect("record returned by save"),
        );
        if vals.iter().any(|(_, v)| matches!(v, FieldValue::Image(_)))
            || self.form.fields.iter().enumerate().any(|(i, f)| {
                f.def.kind == FieldType::Image
                    && self.buf[i].is_empty()
                    && self.photos.contains_key(&i)
            })
        {
            // pictures just attached or removed: show them as stored
            self.buf = load(&self.project, &self.form, &gid)?;
            self.count_children();
        }
        self.saved = self.buf.clone();
        self.errors.clear();
        Ok(true)
    }

    /// Move to another record (or a new one), saving this one first. Stays
    /// put (with errors shown) if it cannot be saved.
    pub fn go(&mut self, to: Position) -> Result<bool, DataError> {
        if !self.save()? {
            return Ok(false);
        }
        self.show_record(to)
    }

    /// Switch after the user has chosen to leave a duplicate draft.
    pub fn show_record(&mut self, to: Position) -> Result<bool, DataError> {
        self.buf = match to {
            Position::Record(i) => load(&self.project, &self.form, &self.records[i].global_id)?,
            Position::New => blank(&self.form),
        };
        self.at = to;
        self.errors.clear();
        self.saved = if to == Position::New { blank(&self.form) } else { self.buf.clone() };
        // a record just shown: its Codes values are as stored, not choices
        self.codes_seen = self.buf.clone();
        self.page = 0;
        self.reset_standard_defines();
        if to == Position::New {
            self.apply_defaults();
        }
        self.count_children();
        self.shown = next_shown();
        Ok(true)
    }

    pub fn next(&mut self) -> Result<bool, DataError> {
        match self.at {
            Position::Record(i) if i + 1 < self.records.len() => self.go(Position::Record(i + 1)),
            Position::Record(_) => self.go(Position::New),
            // a filled-in new record: save it and start the next one
            Position::New if self.changed() => self.go(Position::New),
            Position::New => Ok(true),
        }
    }

    pub fn previous(&mut self) -> Result<bool, DataError> {
        match self.at {
            Position::Record(i) if i > 0 => self.go(Position::Record(i - 1)),
            Position::New if !self.records.is_empty() => {
                self.go(Position::Record(self.records.len() - 1))
            }
            _ => Ok(true),
        }
    }

    /// Mark the current record deleted, or restore it.
    pub fn toggle_deleted(&mut self) -> Result<(), DataError> {
        if let Position::Record(i) = self.at {
            let r = self.records[i].clone();
            self.project.set_deleted(&self.form, &r.global_id, !r.deleted)?;
            self.records = fetch(&self.project, &self.form, self.parent.as_deref())?;
        }
        Ok(())
    }

    /// "Record 3 of 12", "New record".
    pub fn position_text(&self) -> String {
        match self.at {
            Position::Record(i) => format!("Record {} of {}", i + 1, self.records.len()),
            Position::New => format!("New record ({} saved)", self.records.len()),
        }
    }

    pub fn current_deleted(&self) -> bool {
        matches!(self.at, Position::Record(i) if self.records[i].deleted)
    }
}

/// Which fields of a record show, given the rules.
pub fn shown_for(
    form: &Form,
    rules: &[(usize, RuleKind, Expr, String)],
    buf: &Buffer,
) -> Vec<bool> {
    let mut shown = vec![true; form.fields.len()];
    if rules.iter().any(|r| r.1 == RuleKind::ShowIf) {
        let d = record_dataset(form, buf);
        for (i, k, e, _) in rules {
            if *k == RuleKind::ShowIf {
                shown[*i] = matches!(eval(e, &d, 0), Ok(Val::Bool(true)))
                    || matches!(eval(e, &d, 0), Ok(Val::Num(x)) if x != 0.0);
            }
        }
    }
    shown
}

/// A small outbreak form to try entry with (two pages, every field kind).
pub fn create_demo(path: &Path) -> Result<(), DataError> {
    let mut p = Project::create(path, "Demo")?;
    let f = p.add_form("Outbreak")?;
    let p1 = f.pages[0].page_id;
    let mut add = |page: i64, mut d: FieldDef, f: &dyn Fn(&mut FieldDef)| {
        f(&mut d);
        p.add_field("Outbreak", page, &d).map(|_| ())
    };
    add(p1, FieldDef::new("Heading1", "Case information", FieldType::Label), &|_| {})?;
    add(p1, FieldDef::new("CaseID", "Case ID", FieldType::Uppercase), &|d| {
        d.required = true;
        d.max_length = Some(12)
    })?;
    add(p1, FieldDef::new("Name", "Name", FieldType::Text), &|_| {})?;
    add(p1, FieldDef::new("Age", "Age (years)", FieldType::Number), &|d| {
        d.lower = Some("0".into());
        d.upper = Some("120".into())
    })?;
    add(p1, FieldDef::new("Sex", "Sex", FieldType::CommentLegal), &|d| {
        d.choices = vec!["1- Male".into(), "2- Female".into()]
    })?;
    add(p1, FieldDef::new("Village", "Village", FieldType::LegalValues), &|d| {
        d.choices = vec!["Loikaw".into(), "Demoso".into(), "Hpruso".into(), "Shadaw".into()]
    })?;
    let p2 = {
        drop(add);
        p.add_page("Outbreak", "Illness")?.page_id
    };
    let mut add = |page: i64, mut d: FieldDef, f: &dyn Fn(&mut FieldDef)| {
        f(&mut d);
        p.add_field("Outbreak", page, &d).map(|_| ())
    };
    add(p2, FieldDef::new("Ill", "Ill?", FieldType::YesNo), &|_| {})?;
    add(p2, FieldDef::new("Onset", "Date of onset", FieldType::Date), &|d| {
        d.lower = Some("2026-01-01".into());
        d.upper = Some("2026-12-31".into())
    })?;
    add(p2, FieldDef::new("Fever", "Fever", FieldType::Checkbox), &|_| {})?;
    add(p2, FieldDef::new("Outcome", "Outcome", FieldType::Option), &|d| {
        d.choices = vec!["Recovered".into(), "Still ill".into(), "Died".into()]
    })?;
    add(p2, FieldDef::new("Notes", "Notes", FieldType::Multiline), &|_| {})?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn demo(name: &str) -> Entry {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        let _ = std::fs::remove_file(&p);
        create_demo(&p).unwrap();
        Entry::open(Project::open(&p).unwrap(), "Outbreak").unwrap()
    }

    #[test]
    fn autosearch_keeps_the_new_record_unsaved() {
        let mut e = demo("autosearch.db");
        e.go(Position::New).unwrap();
        set(&mut e, "Name", "A*Test");
        set(&mut e, "CaseID", "CHECK");
        assert!(e.save().unwrap());
        let gid = e.current_id().unwrap();
        e.go(Position::New).unwrap();
        set(&mut e, "Name", "a*test");
        let keys = vec!["Name".into(), "DISPLAYLIST".into(), "CaseID".into()];
        let hits = crate::find::duplicates(&e, &keys).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].global_id, gid);
        assert_eq!(hits[0].cells, ["CaseID: CHECK"]);
        assert!(e.current_id().is_none());
        assert_eq!(get(&e, "Name"), "a*test");
        set(&mut e, "Name", "*");
        assert!(crate::find::duplicates(&e, &keys).unwrap().is_empty());
    }

    #[test]
    fn dialog_question_waits_for_the_answer_then_runs_the_rest() {
        use crate::checkcode::{AskKind, Scope, When};
        let mut e = demo("cc-ask.db");
        e.cc = crate::checkcode::parse(
            "Record\nAfter\nIF 1 = 1 THEN\nDIALOG \"Age in years?\" Age NUMERIC TITLETEXT=\"Check\"\nASSIGN Name = \"asked\"\nEND-IF\nASSIGN CaseID = \"after\"\nEnd-After\nEnd-Record",
            "Outbreak",
        );
        assert!(e.cc.skipped().is_empty(), "{:?}", e.cc.skipped());
        e.go(Position::New).unwrap();
        e.cc_run(&Scope::Record, When::After);
        let ask = e.cc_out.pending.as_ref().expect("the question waits").ask.clone();
        assert_eq!(
            (ask.var.as_str(), ask.prompt.as_str(), ask.title.as_str(), ask.kind),
            ("Age", "Age in years?", "Check", AskKind::Number)
        );
        // nothing after the question has run yet
        assert_eq!(get(&e, "Name"), "");
        e.cc_answer(Some("42".into()));
        assert_eq!(get(&e, "Age"), "42");
        assert_eq!(get(&e, "Name"), "asked");
        assert_eq!(get(&e, "CaseID"), "after");
        assert!(e.cc_out.pending.is_none());

        // Cancel leaves the field as it was and still runs the rest
        set(&mut e, "Age", "7");
        set(&mut e, "CaseID", "");
        e.cc_run(&Scope::Record, When::After);
        e.cc_answer(None);
        assert_eq!(get(&e, "Age"), "7");
        assert_eq!(get(&e, "CaseID"), "after");
    }

    #[test]
    fn dialog_question_kinds_and_quit() {
        use crate::checkcode::{AskKind, Stmt};
        let p = crate::checkcode::parse(
            "Record\nAfter\nDIALOG \"Name?\" Name TEXTINPUT\nDIALOG \"Sick?\" Ill YN\nDIALOG \"Pick\" Name \"North\",\"South\"\nDIALOG \"When?\" D DATEFORMAT\nDIALOG \"How many?\" N\nQUIT\nEnd-After\nEnd-Record",
            "Outbreak",
        );
        let kinds: Vec<AskKind> = p.blocks[0]
            .body
            .iter()
            .filter_map(|s| if let Stmt::Ask(a) = s { Some(a.kind.clone()) } else { None })
            .collect();
        assert_eq!(
            kinds,
            [
                AskKind::Text,
                AskKind::YesNo,
                AskKind::Choice(vec!["North".into(), "South".into()]),
                AskKind::Date,
                AskKind::Number
            ]
        );
        assert!(matches!(p.blocks[0].body.last(), Some(Stmt::Quit)));

        let mut e = demo("cc-quit.db");
        e.cc = crate::checkcode::parse(
            "Record\nAfter\nQUIT\nASSIGN Name = \"not reached\"\nEnd-After\nEnd-Record",
            "Outbreak",
        );
        e.go(Position::New).unwrap();
        e.cc_run(&crate::checkcode::Scope::Record, crate::checkcode::When::After);
        assert!(e.cc_out.quit);
        assert_eq!(get(&e, "Name"), "");
    }

    #[test]
    fn isunique_checks_the_other_saved_records() {
        use crate::checkcode::{Scope, When};
        let mut e = demo("cc-isunique.db");
        e.cc = crate::checkcode::parse(
            "Record\nAfter\nIF ISUNIQUE(CaseID) = (-) THEN\nASSIGN Age = 1\nELSE\nASSIGN Age = 2\nEND-IF\nEnd-After\nEnd-Record",
            "Outbreak",
        );
        e.go(Position::New).unwrap();
        set(&mut e, "Name", "First");
        set(&mut e, "CaseID", "C1");
        assert!(e.save().unwrap());
        // the saved record does not count against itself
        e.cc_run(&Scope::Record, When::After);
        assert_eq!(get(&e, "Age"), "2");
        // a new record with the same ID (any case) is not unique
        e.go(Position::New).unwrap();
        set(&mut e, "CaseID", "c1");
        e.cc_run(&Scope::Record, When::After);
        assert_eq!(get(&e, "Age"), "1");
        set(&mut e, "CaseID", "C2");
        e.cc_run(&Scope::Record, When::After);
        assert_eq!(get(&e, "Age"), "2");
    }

    #[test]
    fn historical_nutrition_score_in_check_code() {
        use crate::checkcode::{Scope, When};
        let mut e = demo("cc-nchs.db");
        e.cc = crate::checkcode::parse(
            "Record\nAfter\nASSIGN Age = PFROMZ(ZSCORE(\"WHO 1978\", \"WtHt\", 7.5, 65, 1))\nEnd-After\nEnd-Record",
            "Outbreak",
        );
        e.cc_run(&Scope::Record, When::After);
        assert_eq!(get(&e, "Age").parse::<f64>().unwrap(), 50.);
    }

    #[test]
    fn define_standard_resets_and_global_survives_a_new_record() {
        use crate::checkcode::{Scope, When};
        let mut e = demo("define-scope.db");
        e.cc = crate::checkcode::parse(
            "Record\nBefore\nDEFINE G GLOBAL NUMERIC\nASSIGN G = 5\nDEFINE S STANDARD NUMERIC\nASSIGN S = 10\nEnd-Before\nEnd-Record",
            "Outbreak",
        );
        for d in &e.cc.defines {
            if !e.cc_vars.iter().any(|(n, _)| n.eq_ignore_ascii_case(&d.name)) {
                e.cc_vars.push((d.name.clone(), String::new()));
            }
        }
        let var = |e: &Entry, name: &str| {
            e.cc_vars
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };

        assert!(e.go(Position::New).unwrap());
        e.cc_run(&Scope::Record, When::Before);
        assert_eq!(var(&e, "G"), "5");
        assert_eq!(var(&e, "S"), "10");

        // Opening the next record resets the STANDARD define; GLOBAL keeps its value.
        assert!(e.go(Position::New).unwrap());
        assert_eq!(var(&e, "G"), "5");
        assert_eq!(var(&e, "S"), "");
        e.cc_run(&Scope::Record, When::Before);
        assert_eq!(var(&e, "S"), "10");
    }

    #[test]
    fn nutrition_visits_recalculate_on_a_copy() {
        use crate::checkcode::{Scope, When};
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let source = root.join("../../../cdc-epi-info-7/Epi.Core/Projects/Nutrition/Nutrition.mdb");
        let dir = root.join("../../target/tmp-enter-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let dest = dir.join(format!("nutrition-{}.db", epi_data::project::new_guid()));
        let project = Project::import_mdb(&source, &dest).unwrap();
        let mut parents = Entry::open(project, "Nutrition").unwrap();
        assert_eq!(parents.records.len(), 3);
        let mut count = 0;
        let mut example = false;
        for i in 0..parents.records.len() {
            parents.go(Position::Record(i)).unwrap();
            let parent = &parents.records[i];
            let mut child = Entry::open_with(
                Project::open(&dest).unwrap(),
                "PatientVisits",
                Some(parent.global_id.clone()),
            )
            .unwrap();
            child.inherit_parent(parents.parent_values());
            assert!(child.cc.problems.is_empty(), "{:?}", child.cc.problems);
            for i in 0..child.records.len() {
                assert!(child.go(Position::Record(i)).unwrap(), "{:?}", child.errors);
                let original = get(&child, "BMIZ");
                let age = get(&child, "AgeMonths");
                if age == "73" {
                    assert_eq!(original.parse::<f64>().unwrap(), 0.33);
                    assert_eq!(get(&child, "BMIP").parse::<f64>().unwrap(), 62.93);
                }
                child.cc_run(&Scope::Sub("LoadVariables".into()), When::Before);
                child.cc_run(&Scope::Field("AgeMonths".into()), When::After);
                assert!(child.cc_out.problems.is_empty(), "{:?}", child.cc_out.problems);
                let new = get(&child, "BMIZ");
                if original.is_empty() {
                    assert!(new.is_empty());
                } else {
                    assert!(
                        (new.parse::<f64>().unwrap() - original.parse::<f64>().unwrap()).abs()
                            < 0.011,
                        "age {age}: {new} vs {original}"
                    );
                }
                if age == "73" {
                    assert!((get(&child, "BMI").parse::<f64>().unwrap() - 15.8448812).abs() < 1e-6);
                    assert_eq!(new.parse::<f64>().unwrap(), 0.34);
                    assert_eq!(get(&child, "BMIP").parse::<f64>().unwrap(), 63.31);
                    let record = child.current_id().unwrap();
                    let prior = child.project.load(&child.form, &record).unwrap();
                    set(&mut child, "WeightPounds", "invalid");
                    let pending = crate::recovery::Pending {
                        project: dest.display().to_string(),
                        form: "PatientVisits".into(),
                        record: Some(record.clone()),
                        values: child
                            .form
                            .fields
                            .iter()
                            .zip(&child.buf)
                            .map(|(f, v)| (f.def.name.clone(), v.clone()))
                            .collect(),
                    };
                    let recovery = dest.with_extension("json");
                    crate::recovery::keep_in(&recovery, &pending);
                    assert!(!child.save().unwrap());
                    assert_eq!(get(&child, "WeightPounds"), "invalid");
                    assert_eq!(child.project.load(&child.form, &record).unwrap(), prior);
                    assert_eq!(crate::recovery::read_in(&recovery), Some(pending));
                    std::fs::remove_file(recovery).unwrap();
                    set(&mut child, "WeightPounds", "47.9");
                    assert!(child.save().unwrap());
                    example = true;
                }
                count += 1;
            }
        }
        assert!(example);
        assert_eq!(count, 11);
        drop(parents);
        std::fs::remove_file(dest).unwrap();
    }

    #[test]
    fn clinic_entry_and_analysis() {
        use epi_analysis::program::{parse, Session};
        let id = epi_data::project::new_guid().replace('-', "");
        let database = format!("epitest_clinic_{id}");
        let mut admin = None;
        let sample = std::env::var_os("CLINIC_OUT").map(std::path::PathBuf::from);
        let path = if let Ok(server) = std::env::var("EPI_PG") {
            let connection = epi_data::db::Db::postgres(&format!("{server}postgres")).unwrap();
            connection.batch(&format!("CREATE DATABASE {database}")).unwrap();
            admin = Some(connection);
            std::path::PathBuf::from(format!("{server}{database}"))
        } else {
            sample.clone().unwrap_or_else(|| std::env::temp_dir().join(format!("clinic-{id}.db")))
        };
        let project = Project::create_with(&path, "Clinic", crate::clinic::install).unwrap();
        let mut p = Entry::open(project, "Patients").unwrap();
        assert!(epi_data::Date::parse(&get(&p, "RegistrationDate")).is_some());
        set(&mut p, "PatientID", "p01");
        set(&mut p, "AgeValue", "18");
        set(&mut p, "AgeUnit", "Months");
        p.calculate();
        assert_eq!((get(&p, "AgeYears"), get(&p, "AgeMonths")), ("1".into(), "18".into()));
        set(&mut p, "DateOfBirth", "2020-03-02");
        set(&mut p, "RegistrationDate", "2025-03-01");
        set(&mut p, "HeadVillage", "Other / new village");
        p.calculate();
        assert!(
            p.visible()[p.form.fields.iter().position(|f| f.def.name == "NewVillage").unwrap()]
        );
        assert_eq!(get(&p, "VillageID"), "Other");
        set(&mut p, "HeadVillage", "North");
        set(&mut p, "SubVillage", "Hill");
        set(&mut p, "Village", "Pine");
        let gid = p.save_for_link().unwrap().unwrap();
        assert_eq!(get(&p, "VillageID"), "V001");
        assert_eq!((get(&p, "AgeYears"), get(&p, "AgeMonths")), ("4".into(), "59".into()));
        p.go(Position::New).unwrap();
        set(&mut p, "PatientID", "P01");
        assert!(p.save().unwrap_err().to_string().contains("already exists"));
        assert_eq!(p.records.len(), 1);
        let mut v = Entry::open_with(p.project, "Visits", Some(gid)).unwrap();
        assert!(epi_data::Date::parse(&get(&v, "VisitDate")).is_some());
        set(&mut v, "VisitDate", "2025-08-01");
        set(&mut v, "FollowUpDate", "2025-07-31");
        set(&mut v, "DiagnosisCode", "J00");
        set(&mut v, "ClinicalDiagnosis", "Runny nose");
        assert!(!v.save().unwrap());
        set(&mut v, "FollowUpDate", "2025-08-01");
        assert!(v.save().unwrap());
        assert_eq!(get(&v, "DiagnosisName"), "Common cold");
        drop(v);
        let mut session = Session::new(path.parent().unwrap());
        for (form, field, value) in
            [("Patients", "VillageID", "V001"), ("Visits", "DiagnosisCode", "J00")]
        {
            session
                .run(&parse(&format!("READ {{{}}}:{form}\nFREQ {field}", path.display())).unwrap())
                .unwrap();
            assert!(session.output.lines().any(|l| {
                let mut cells = l.split_whitespace();
                cells.next() == Some(value) && cells.next() == Some("1")
            }));
        }
        if let Some(connection) = admin {
            connection.batch(&format!("DROP DATABASE {database}")).unwrap();
        } else if sample.is_none() {
            std::fs::remove_file(path).unwrap();
        }
    }

    fn set(e: &mut Entry, field: &str, text: &str) {
        let i = e.form.fields.iter().position(|f| f.def.name == field).unwrap();
        e.buf[i] = text.into();
    }

    fn get(e: &Entry, field: &str) -> String {
        e.buf[e.form.fields.iter().position(|f| f.def.name == field).unwrap()].clone()
    }

    /// Epi Info's cascading Codes (H1N1's state and county): a state fills
    /// its code, narrows the county list, and never picks a county itself.
    #[test]
    fn codes_fill_only_one_answer_and_narrow_lists() {
        use epi_data::project::{Page, StoredField};
        let mut state = FieldDef::new("State", "State", FieldType::Codes);
        state.code_table = vec![
            vec!["State".into(), "StateFIPS".into(), "County".into()],
            vec!["AL".into(), "01".into(), "Autauga".into()],
            vec!["AL".into(), "01".into(), "Baldwin".into()],
            vec!["AK".into(), "02".into(), "Aleutians".into()],
        ];
        let mut county = FieldDef::new("County", "County", FieldType::Codes);
        county.code_table = vec![
            vec!["County".into(), "CountyFIPS".into()],
            vec!["Autauga".into(), "001".into()],
            vec!["Baldwin".into(), "003".into()],
            vec!["Aleutians".into(), "013".into()],
        ];
        let defs = [
            state,
            FieldDef::new("StateFIPS", "", FieldType::Text),
            county,
            FieldDef::new("CountyFIPS", "", FieldType::Text),
        ];
        let form = Form {
            view_id: 1,
            name: "F".into(),
            pages: vec![Page { page_id: 1, name: "P".into(), position: 0 }],
            fields: defs
                .into_iter()
                .enumerate()
                .map(|(k, d)| StoredField {
                    field_id: k as i64,
                    page_id: 1,
                    tab_index: k as i64,
                    def: d,
                })
                .collect(),
        };
        let mut buf = vec![String::new(); 4];
        // each step: what was there before, then the change
        let step = |buf: &mut Vec<String>, k: usize, v: &str| {
            let before = buf.clone();
            buf[k] = v.into();
            fill_codes(&form, buf, &before)
        };
        assert_eq!(narrowed(&form, &buf, 2), None);
        assert!(step(&mut buf, 0, "AL"));
        assert_eq!(buf, ["AL", "01", "", ""]);
        assert_eq!(
            narrowed(&form, &buf, 2),
            Some(vec!["Autauga".to_string(), "Baldwin".to_string()])
        );
        step(&mut buf, 2, "Baldwin");
        assert_eq!(buf, ["AL", "01", "Baldwin", "003"]);
        // the county is chosen by hand, not filled
        assert_eq!(filled_by(&form), [None, Some(0), None, Some(2)]);
        // another state: Baldwin is not in it, so the county and its code go
        step(&mut buf, 0, "AK");
        assert_eq!(buf, ["AK", "02", "", ""]);
        // a county in the new state: its own code is filled
        step(&mut buf, 2, "Aleutians");
        assert_eq!(buf[3], "013");
        step(&mut buf, 0, "");
        assert_eq!(buf, ["", "", "", ""]);
        // a record as stored, inconsistent or not, is left alone when opened
        let mut old = vec!["AK".to_string(), "99".into(), "Autauga".into(), "777".into()];
        let same = old.clone();
        assert!(!fill_codes(&form, &mut old, &same));
        assert_eq!(old, same);
    }

    /// A form made in Epi Info 7 runs its own check code in Enter: Page
    /// Before disables, Click assigns, Record After runs on save.
    #[test]
    fn epi_info_check_code_runs_in_enter() {
        use crate::checkcode::{Scope, When};
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("cc-enter.db");
        let _ = std::fs::remove_file(&p);
        create_demo(&p).unwrap();
        let code = "Page [Page 1]\n\tBefore\n\t\tIF Age < 15 THEN\n\t\t\tDISABLE Village\n\t\tELSE\n\t\t\tENABLE Village\n\t\tEND\n\t\tHIDE Name\n\tEnd-Before\nEnd-Page\nField Sex\n\tClick\n\t\tIF Sex = \"2\" THEN\n\t\t\tASSIGN Name = \"(female)\"\n\t\tEND\n\tEnd-Click\nEnd-Field\nRecord\n\tAfter\n\t\tIF Age > 100 THEN\n\t\t\tDIALOG \"Over 100: check\"\n\t\tEND\n\tEnd-After\nEnd-Record";
        let db = epi_data::db::Db::open(&p.display().to_string()).unwrap();
        db.exec(
            "UPDATE metaViews SET CheckCode = ?1 WHERE Name = 'Outbreak'",
            &[epi_data::db::Val::Text(code.into())],
        )
        .unwrap();
        drop(db);
        let mut e = Entry::open(Project::open(&p).unwrap(), "Outbreak").unwrap();
        assert_eq!(e.cc.blocks.len(), 3);
        let idx = |e: &Entry, n: &str| e.form.fields.iter().position(|f| f.def.name == n).unwrap();
        let page = Scope::Page(e.form.pages[0].name.clone());
        set(&mut e, "Age", "9");
        e.cc_run(&page, When::Before);
        assert!(e.cc_disabled[idx(&e, "Village")]);
        assert!(e.cc_hidden[idx(&e, "Name")] && !e.visible()[idx(&e, "Name")]);
        // HIDE keeps the value (unlike a show-only-if rule)
        assert!(e.shown()[idx(&e, "Name")]);
        set(&mut e, "Age", "30");
        e.cc_run(&page, When::Before);
        assert!(!e.cc_disabled[idx(&e, "Village")]);
        set(&mut e, "Sex", "2- Female");
        e.cc_run(&Scope::Field("Sex".into()), When::Click);
        assert_eq!(get(&e, "Name"), "(female)");
        // Record After on save
        set(&mut e, "CaseID", "A1");
        set(&mut e, "Age", "101");
        assert!(e.save().unwrap(), "{:?}", e.errors);
        assert_eq!(e.cc_out.dialogs, [(String::new(), "Over 100: check".to_string())]);
    }

    /// Record After on a save that fails: its change is undone, so the
    /// retry adds one, not two.
    #[test]
    fn record_after_counts_once_across_a_failed_save() {
        let mut e = demo("after-retry.db");
        e.cc = crate::checkcode::parse("Record\n\tAfter\n\t\tASSIGN Age = Age + 1\n\t\tDIALOG \"saved\"\n\t\tHIDE Name\n\tEnd-After\nEnd-Record", "Outbreak");
        e.go(Position::New).unwrap();
        set(&mut e, "Age", "10");
        // CaseID is required: this save fails
        assert!(!e.save().unwrap());
        assert_eq!(get(&e, "Age"), "10", "the failed save left Age as typed");
        assert!(e.cc_out.dialogs.is_empty());
        assert!(!e.cc_hidden.iter().any(|x| *x));
        set(&mut e, "CaseID", "A1");
        assert!(e.save().unwrap());
        assert_eq!(e.cc_out.dialogs.len(), 1);
        assert_eq!(get(&e, "Age"), "11", "one increment, not two");
    }

    /// Check code's record blocks run once per record shown: saving keeps
    /// the record's number; New after New, and any move, give a new one;
    /// a failed move keeps it.
    #[test]
    fn each_record_shown_has_its_own_number() {
        let mut e = demo("shown.db");
        e.go(Position::New).unwrap();
        let first = e.shown;
        set(&mut e, "CaseID", "A1");
        assert!(e.save().unwrap());
        assert_eq!(e.shown, first, "saving in place is the same record");
        e.go(Position::New).unwrap();
        let second = e.shown;
        assert_ne!(second, first);
        e.go(Position::New).unwrap();
        assert_ne!(e.shown, second, "New after New is a fresh record");
        let third = e.shown;
        set(&mut e, "Age", "500"); // out of range: cannot be saved
        assert!(!e.go(Position::Record(0)).unwrap());
        assert_eq!(e.shown, third, "a failed move stays on the record");
        assert_ne!(e.opened, 0);
    }

    /// Find on a real project: values from both pages (two tables), a
    /// coded list by its meaning, a date range, and deleted records shown
    /// as such.
    #[test]
    fn find_records_in_a_project() {
        let mut e = demo("find.db");
        for (id, name, age, sex, village, onset) in [
            ("A1", "Aye Aye", "34", "2- Female", "Loikaw", "2026-03-02"),
            ("A2", "Ba Ba", "8", "1- Male", "Demoso", "2026-03-10"),
            ("A3", "Cho Cho", "15", "2- Female", "Loikaw", "2026-04-01"),
        ] {
            e.go(Position::New).unwrap();
            for (f, v) in [
                ("CaseID", id),
                ("Name", name),
                ("Age", age),
                ("Sex", sex),
                ("Village", village),
                ("Onset", onset),
            ] {
                set(&mut e, f, v);
            }
            assert!(e.save().unwrap(), "{:?}", e.errors);
        }
        let find = |e: &Entry, q: &[(&str, &str)]| {
            let mut f = crate::find::FindView::default();
            f.chosen = q.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
            f.run(e);
            f.hits.iter().map(|h| (h.number, h.deleted)).collect::<Vec<_>>()
        };
        assert_eq!(find(&e, &[("Sex", "female")]), [(1, false), (3, false)]);
        assert_eq!(find(&e, &[("Sex", "female"), ("Age", "<18")]), [(3, false)]);
        assert_eq!(find(&e, &[("Onset", "<3/15/2026")]), [(1, false), (2, false)]);
        assert_eq!(find(&e, &[("Name", "*cho*"), ("Village", "loikaw")]), [(3, false)]);
        assert_eq!(find(&e, &[("Village", "Demoso OR Hpruso")]), [(2, false)]);
        // a deleted record is still found, and says so
        e.go(Position::Record(1)).unwrap();
        e.toggle_deleted().unwrap();
        assert_eq!(find(&e, &[("Age", "8")]), [(2, true)]);
        // the found record opens
        let mut f = crate::find::FindView::default();
        f.chosen = vec![("CaseID".into(), "a3".into())];
        f.run(&e);
        let gid = f.hits[0].global_id.clone();
        e.go_to_id(&gid).unwrap();
        assert_eq!(get(&e, "Name"), "Cho Cho");
    }

    #[test]
    fn enter_fix_move_and_come_back() {
        let mut e = demo("flow.db");
        assert_eq!(e.at, Position::New);
        // required Case ID missing, age out of range: not saved, both marked
        set(&mut e, "Age", "150");
        set(&mut e, "Name", "Ma Hla");
        assert!(!e.next().unwrap());
        let marked: Vec<&str> =
            e.errors.iter().map(|(i, _)| e.form.fields[*i].def.name.as_str()).collect();
        assert_eq!(marked, ["CaseID", "Age"]);
        assert!(e.records.is_empty());
        // fix them; the rest of the record too
        set(&mut e, "CaseID", "lk-001");
        set(&mut e, "Age", "34");
        set(&mut e, "Sex", "2- Female");
        set(&mut e, "Village", "Loikaw");
        set(&mut e, "Ill", "Yes");
        set(&mut e, "Onset", "2026-11-28");
        set(&mut e, "Fever", "Yes");
        set(&mut e, "Outcome", "0");
        assert!(e.go(Position::New).unwrap()); // moving saves
        assert_eq!(e.records.len(), 1);
        assert!(!e.changed());
        // a second record, then back to the first
        set(&mut e, "CaseID", "LK-002");
        assert!(e.previous().unwrap());
        assert_eq!(e.records.len(), 2);
        assert_eq!(e.position_text(), "Record 1 of 2");
        assert_eq!(get(&e, "CaseID"), "LK-001"); // uppercase field
        assert_eq!(get(&e, "Sex"), "2- Female"); // stored as 2, shown whole
        assert_eq!(get(&e, "Onset"), "2026-11-28");
        assert_eq!(get(&e, "Outcome"), "0");
        // edit and save in place
        set(&mut e, "Age", "35");
        assert!(e.save().unwrap());
        assert_eq!(e.records.len(), 2);
        // Analysis reads it
        let d = epi_data::open(&e.project.path, Some("Outbreak")).unwrap();
        assert_eq!(d.rows(), 2);
        assert_eq!(d.column("Sex").unwrap().label(0).as_deref(), Some("Female"));
        assert_eq!(d.column("Outcome").unwrap().label(0).as_deref(), Some("Recovered"));
        // delete and restore
        e.toggle_deleted().unwrap();
        assert!(e.current_deleted());
        assert_eq!(epi_data::open(&e.project.path, Some("Outbreak")).unwrap().rows(), 1);
        e.toggle_deleted().unwrap();
        assert!(!e.current_deleted());
    }

    #[test]
    fn bad_typing_is_explained() {
        let mut e = demo("typing.db");
        set(&mut e, "CaseID", "X1");
        set(&mut e, "Age", "thirty");
        set(&mut e, "Onset", "28/13/2026");
        assert!(!e.save().unwrap());
        let msgs: Vec<&str> = e.errors.iter().map(|(_, m)| m.as_str()).collect();
        assert!(msgs.iter().any(|m| m.contains("not a number")), "{msgs:?}");
        assert!(msgs.iter().any(|m| m.contains("not a date")), "{msgs:?}");
        set(&mut e, "Age", "30");
        set(&mut e, "Onset", "2025-06-01"); // before the allowed range
        assert!(!e.save().unwrap());
        assert!(e.errors[0].1.contains("between 2026-01-01 and 2026-12-31"), "{:?}", e.errors);
    }

    #[test]
    fn locations_are_read_and_split() {
        for (t, want) in [
            ("16.6741, 97.2096", Some((16.6741, 97.2096))),
            ("16.6741 97.2096", Some((16.6741, 97.2096))),
            ("19.4326 N, 99.1332 W", Some((19.4326, -99.1332))),
            ("-33.86,151.21", Some((-33.86, 151.21))),
            ("https://www.google.com/maps/@16.6741,97.2096,15z", Some((16.6741, 97.2096))),
            ("https://maps.google.com/?q=16.6741,97.2096", Some((16.6741, 97.2096))),
            ("geo:16.6741,97.2096", Some((16.6741, 97.2096))),
            (
                "https://www.openstreetmap.org/?mlat=16.6741&mlon=97.2096#map=16/16.6741/97.2096",
                Some((16.6741, 97.2096)),
            ),
            ("97.2, 16.6", None), // latitude out of range
            ("16.67", None),
            ("", None),
        ] {
            assert_eq!(parse_location(t), want, "{t}");
        }
        let mut e = demo("gps.db");
        let page = e.form.pages[0].page_id;
        for (n, lo, hi) in [("HomeLat", "-90", "90"), ("HomeLong", "-180", "180")] {
            let mut d = FieldDef::new(n, n, FieldType::Number);
            (d.lower, d.upper) = (Some(lo.into()), Some(hi.into()));
            e.project.add_field("Outbreak", page, &d).unwrap();
        }
        e.reload().unwrap();
        assert_eq!(gps_pairs(&e.form).len(), 1);
        set(&mut e, "HomeLat", "16.6741, 97.2096");
        assert!(e.split_locations());
        assert_eq!((get(&e, "HomeLat"), get(&e, "HomeLong")), ("16.6741".into(), "97.2096".into()));
        let pair = gps_pairs(&e.form)[0];
        let before = e.buf.clone();
        let mut picker =
            super::super::pin::Picker::open(std::path::Path::new(epi_map::COUNTRIES), pair, None)
                .unwrap();
        picker.location = Some((19.5, 97.2));
        drop(picker);
        assert_eq!(e.buf, before);
        e.place_pin(pair, (19.5, 97.2));
        set(&mut e, "CaseID", "");
        assert!(!e.save().unwrap());
        assert_eq!((&e.buf[pair.0][..], &e.buf[pair.1][..]), ("19.500000", "97.200000"));
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
        let recovery = dir.join("gps-recovery.json");
        let snapshot = crate::recovery::Pending {
            project: dir.join("gps.db").display().to_string(),
            form: e.form.name.clone(),
            record: e.current_id(),
            values: e
                .form
                .fields
                .iter()
                .zip(&e.buf)
                .map(|(f, v)| (f.def.name.clone(), v.clone()))
                .collect(),
        };
        crate::recovery::keep_in(&recovery, &snapshot);
        assert_eq!(crate::recovery::read_in(&recovery).unwrap(), snapshot);
        set(&mut e, "CaseID", "PIN1");
        assert!(e.save().unwrap());
        // a plain latitude is left alone
        set(&mut e, "HomeLat", "16.5");
        assert!(!e.split_locations());
    }

    #[test]
    fn photos_are_kept_in_the_record() {
        let mut e = demo("photo.db");
        let page = e.form.pages[0].page_id;
        e.project
            .add_field(
                "Outbreak",
                page,
                &FieldDef::new("Photo", "Photo of the rash", FieldType::Image),
            )
            .unwrap();
        e.reload().unwrap();
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
        let png = dir.join("rash.png");
        image::RgbaImage::from_pixel(40, 30, image::Rgba([200, 60, 60, 255])).save(&png).unwrap();
        std::fs::write(dir.join("notes.txt"), "not a picture").unwrap();

        set(&mut e, "CaseID", "P1");
        set(&mut e, "Photo", dir.join("notes.txt").to_str().unwrap());
        assert!(!e.save().unwrap()); // not a picture
        assert!(e.errors[0].1.contains("not a picture"), "{:?}", e.errors);
        set(&mut e, "Photo", png.to_str().unwrap());
        assert!(e.save().unwrap());
        let i = e.form.fields.iter().position(|f| f.def.name == "Photo").unwrap();
        let bytes = std::fs::read(&png).unwrap();
        assert_eq!(e.photos.get(&i), Some(&bytes));
        assert!(get(&e, "Photo").starts_with(STORED));
        assert!(!e.changed());

        // changing another field keeps the picture
        set(&mut e, "Name", "Ma Hla");
        assert!(e.save().unwrap());
        let gid = e.current_id().unwrap();
        assert!(
            matches!(e.project.load(&e.form, &gid).unwrap().iter().find(|(n, _)| n == "Photo"), Some((_, FieldValue::Image(b))) if *b == bytes)
        );
        // Analysis reads the form without the picture
        let d = epi_data::open(&dir.join("photo.db"), Some("Outbreak")).unwrap();
        assert!(d.column("Photo").is_none() && d.column("Name").is_some());
        // Remove
        set(&mut e, "Photo", "");
        assert!(e.save().unwrap());
        assert!(e.photos.is_empty());
        assert!(!e
            .project
            .load(&e.form, &gid)
            .unwrap()
            .iter()
            .any(|(_, v)| matches!(v, FieldValue::Image(_))));
    }

    #[test]
    fn repeat_last_value_and_automatic_ids() {
        let mut e = demo("repeat.db");
        let page = e.form.pages[0].page_id;
        let mut village = e.form.fields.iter().find(|f| f.def.name == "Village").unwrap().clone();
        village.def.repeat_last = true;
        e.project.update_field(&e.form.clone(), village.field_id, &village.def).unwrap();
        e.project
            .add_field(
                "Outbreak",
                page,
                &FieldDef::new("CaseUID", "Case ID (automatic)", FieldType::AutoId),
            )
            .unwrap();
        e.project
            .add_field("Outbreak", page, &FieldDef::new("Seen", "Time seen", FieldType::Time))
            .unwrap();
        e.project
            .add_field("Outbreak", page, &FieldDef::new("Phone", "Phone", FieldType::Phone))
            .unwrap();
        e.reload().unwrap();
        e.go(Position::New).unwrap();
        let id1 = get(&e, "CaseUID");
        assert_eq!(id1.len(), 36);
        assert!(!e.changed()); // starting values are not typing
        set(&mut e, "CaseID", "R1");
        set(&mut e, "Village", "Demoso");
        set(&mut e, "Seen", "9:05 pm");
        set(&mut e, "Phone", "+95 9 123 456");
        assert!(e.next().unwrap());
        // the next record: same village, a new ID
        assert_eq!(get(&e, "Village"), "Demoso");
        assert_ne!(get(&e, "CaseUID"), id1);
        assert_eq!(get(&e, "Name"), "");
        e.go(Position::Record(e.records.len() - 1)).unwrap();
        assert_eq!(
            (get(&e, "Seen"), get(&e, "Phone"), get(&e, "CaseUID")),
            ("21:05".into(), "+95 9 123 456".into(), id1)
        );
        e.go(Position::New).unwrap();
        set(&mut e, "CaseID", "R2");
        set(&mut e, "Phone", "call me");
        assert!(!e.save().unwrap());
        assert!(e.errors.iter().any(|(_, m)| m.contains("phone")));
    }

    #[test]
    fn codes_fill_other_fields() {
        let mut e = demo("codes.db");
        let page = e.form.pages[0].page_id;
        e.project
            .add_field("Outbreak", page, &FieldDef::new("District", "District", FieldType::Text))
            .unwrap();
        e.project
            .add_field("Outbreak", page, &FieldDef::new("TsCode", "Township code", FieldType::Text))
            .unwrap();
        let mut ts = FieldDef::new("Township", "Township", FieldType::Codes);
        ts.code_table = crate::design::parse_code_table("Township\tDistrict\tTsCode\nLoikaw\tLoikaw\t1101\nDemoso\tLoikaw\t1102\nHpasawng\tBawlakhe\t1201\n");
        e.project.add_field("Outbreak", page, &ts).unwrap();
        e.reload().unwrap();
        // read back from the database as it was written
        let t = &e.form.field("Township").unwrap().def.code_table;
        assert_eq!(t[0], ["Township", "District", "TsCode"]);
        assert_eq!(t[3], ["Hpasawng", "Bawlakhe", "1201"]);
        e.go(Position::New).unwrap();
        set(&mut e, "CaseID", "C1");
        set(&mut e, "Township", "Hpasawng");
        e.calculate();
        assert_eq!((get(&e, "District"), get(&e, "TsCode")), ("Bawlakhe".into(), "1201".into()));
        set(&mut e, "Township", "Demoso");
        e.calculate();
        assert_eq!(get(&e, "TsCode"), "1102");
        assert!(e.save().unwrap());
        let d = epi_data::open(&e.project.path, Some("Outbreak")).unwrap();
        assert_eq!(d.column("District").unwrap().data.display(0).as_deref(), Some("Loikaw"));
        assert_eq!(d.column("Township").unwrap().data.display(0).as_deref(), Some("Demoso"));
        // not in the table: refused
        e.go(Position::New).unwrap();
        set(&mut e, "CaseID", "C2");
        set(&mut e, "Township", "Nowhere");
        assert!(!e.save().unwrap());
        // a template keeps the table
        let t = crate::templates::Template::of_form(&e.project, &e.form, Some(page));
        let back = crate::templates::Template::from_json(&t.to_json()).unwrap();
        assert_eq!(
            back.pages[0].1.iter().find(|f| f.name == "Township").unwrap().code_table.len(),
            4
        );
    }

    #[test]
    fn mirror_shows_an_earlier_answer() {
        let mut e = demo("mirror.db");
        let page2 = e.form.pages[1].page_id;
        let mut m = FieldDef::new("MirrorCase", "Case ID", FieldType::Mirror);
        assert!(e.project.add_field("Outbreak", page2, &m).is_err()); // which field?
        m.mirror_of = Some("CaseID".into());
        e.project.add_field("Outbreak", page2, &m).unwrap();
        e.reload().unwrap();
        assert_eq!(e.form.field("MirrorCase").unwrap().def.mirror_of.as_deref(), Some("CaseID"));
        // holds no data: Analysis does not list it
        set(&mut e, "CaseID", "M1");
        assert!(e.save().unwrap());
        let d = epi_data::open(&e.project.path, Some("Outbreak")).unwrap();
        assert!(d.column("MirrorCase").is_none() && d.column("CaseID").is_some());
    }

    #[test]
    fn grid_rows_are_kept_with_their_record() {
        let mut e = demo("grid.db");
        let page = e.form.pages[1].page_id;
        let mut g = FieldDef::new("Meds", "Medicines", FieldType::Grid);
        g.grid = crate::design::parse_grid_columns("Medicine\nDose (mg): number\nStarted: date\nSide effects: yes/no\nFrequency: list: daily, weekly").unwrap();
        e.project.add_field("Outbreak", page, &g).unwrap();
        e.reload().unwrap();
        let cols: Vec<&str> =
            e.form.field("Meds").unwrap().def.grid.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(cols, ["Medicine", "DoseMg", "Started", "SideEffects", "Frequency"]);
        e.go(Position::New).unwrap();
        set(&mut e, "CaseID", "G1");
        let rows = vec![
            vec![
                "Paracetamol".into(),
                "500".into(),
                "2026-11-20".into(),
                "No".into(),
                "daily".into(),
            ],
            vec!["ORS".into(), "".into(), "".into(), "".into(), "".into()],
            vec!["".into(); 5],
        ];
        set(&mut e, "Meds", &grid_text(&rows));
        assert!(e.save().unwrap());
        let gid = e.current_id().unwrap();
        // back from the database: the blank row is gone
        let back = e.project.grid_rows(&e.form, "Meds", &gid).unwrap();
        assert_eq!(back.len(), 2);
        assert_eq!(back[0], ["Paracetamol", "500", "2026-11-20", "No", "daily"]);
        e.go(Position::New).unwrap();
        e.go(Position::Record(0)).unwrap();
        assert_eq!(grid_rows(&get(&e, "Meds"), 5).len(), 2);
        // a bad cell is explained and nothing is saved
        set(
            &mut e,
            "Meds",
            &grid_text(&[vec!["X".into(), "lots".into(), "".into(), "".into(), "".into()]]),
        );
        assert!(!e.save().unwrap());
        assert!(e.errors.iter().any(|(_, m)| m.contains("Dose (mg)")), "{:?}", e.errors);
        // Analysis reads the grid's table and relates it to the form
        let tables = epi_data::sqlite::list_tables(&e.project.path).unwrap();
        let t = tables.iter().find(|t| t.ends_with("Meds")).unwrap().clone();
        let d = epi_data::open(&e.project.path, Some(&t)).unwrap();
        assert_eq!(d.rows(), 2);
        assert_eq!(d.column("FKEY").unwrap().data.display(0).as_deref(), Some(gid.as_str()));
        // rows count as the field's data when deleting it
        let f = e.form.clone();
        let id = f.field("Meds").unwrap().field_id;
        assert_eq!(e.project.values_in(&f, id).unwrap(), 1);
        assert!(e.project.delete_field(&f, id).is_err());
    }

    #[test]
    fn related_form_records_link_to_their_parent() {
        let mut e = demo("related.db");
        let page = e.form.pages[0].page_id;
        e.project.add_form("Contacts").unwrap();
        let c = e.project.form("Contacts").unwrap();
        e.project
            .add_field(
                "Contacts",
                c.pages[0].page_id,
                &FieldDef::new("Contact", "Contact name", FieldType::Text),
            )
            .unwrap();
        let mut b = FieldDef::new("ContactList", "Contacts", FieldType::Related);
        b.related = Some("Contacts".into());
        e.project.add_field("Outbreak", page, &b).unwrap();
        e.reload().unwrap();
        let btn = e.form.fields.iter().position(|f| f.def.name == "ContactList").unwrap();

        // a case must pass its checks before contacts can link to it
        set(&mut e, "Age", "30");
        assert_eq!(e.save_for_link().unwrap(), None);
        assert!(!e.errors.is_empty());
        set(&mut e, "CaseID", "C1");
        let case1 = e.save_for_link().unwrap().expect("saved");
        let mut child = Entry::open_with(e.project, "Contacts", Some(case1.clone())).unwrap();
        assert!(child.records.is_empty());
        for n in ["Mya", "Hla"] {
            set(&mut child, "Contact", n);
            assert!(child.next().unwrap());
        }
        assert_eq!(child.records.len(), 2);
        // back to the case: the button counts 2
        let mut e = Entry::open_with(child.project, "Outbreak", None).unwrap();
        e.go_to_id(&case1).unwrap();
        assert_eq!(e.child_counts[btn], 2);
        // a second case has its own (none yet)
        e.go(Position::New).unwrap();
        set(&mut e, "CaseID", "C2");
        let case2 = e.save_for_link().unwrap().unwrap();
        assert_ne!(case1, case2);
        assert_eq!(e.child_counts.get(btn).copied().unwrap_or(0), 0);
        let child = Entry::open_with(e.project, "Contacts", Some(case2)).unwrap();
        assert!(child.records.is_empty());
    }
}

#[cfg(test)]
mod rule_tests {
    use super::*;
    use epi_data::project::FieldDef;
    use std::path::PathBuf;

    /// The demo form with rules: Onset and Fever only for the ill; an
    /// Interview date starting as today; Onset not after Interview;
    /// AgeMonths worked out from Age.
    fn with_rules(name: &str) -> Entry {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp-enter-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        let _ = std::fs::remove_file(&p);
        create_demo(&p).unwrap();
        let mut pr = Project::open(&p).unwrap();
        let f = pr.form("Outbreak").unwrap();
        let page2 = f.pages[1].page_id;
        pr.add_field(
            "Outbreak",
            page2,
            &FieldDef::new("Interview", "Interview date", FieldType::Date),
        )
        .unwrap();
        pr.add_field(
            "Outbreak",
            f.pages[0].page_id,
            &FieldDef::new("AgeMonths", "Age in months", FieldType::Number),
        )
        .unwrap();
        let f = pr.form("Outbreak").unwrap();
        pr.set_rule(&f, "Onset", RuleKind::ShowIf, Some(("Ill = (+)", ""))).unwrap();
        pr.set_rule(&f, "Fever", RuleKind::ShowIf, Some(("Ill = (+)", ""))).unwrap();
        pr.set_rule(&f, "Interview", RuleKind::Default, Some(("SYSTEMDATE", ""))).unwrap();
        pr.set_rule(
            &f,
            "Onset",
            RuleKind::Check,
            Some(("Onset <= Interview", "Onset cannot be after the interview")),
        )
        .unwrap();
        pr.set_rule(&f, "AgeMonths", RuleKind::Calculate, Some(("Age * 12", ""))).unwrap();
        Entry::open(pr, "Outbreak").unwrap()
    }

    fn idx(e: &Entry, n: &str) -> usize {
        e.form.fields.iter().position(|f| f.def.name == n).unwrap()
    }

    #[test]
    fn skip_default_check_calculate() {
        let mut e = with_rules("rules.db");
        assert!(e.rule_problems.is_empty(), "{:?}", e.rule_problems);
        // a new record: the interview date starts as today, and that alone is no change
        let today = epi_data::DateTime::local_now().date().to_string();
        assert_eq!(e.buf[idx(&e, "Interview")], today);
        assert!(!e.changed());
        // not ill: Onset and Fever hidden
        let (ill, onset, fever) = (idx(&e, "Ill"), idx(&e, "Onset"), idx(&e, "Fever"));
        let k = idx(&e, "CaseID");
        e.buf[k] = "A1".into();
        e.buf[ill] = "No".into();
        e.buf[onset] = "2026-11-01".into(); // typed before answering Ill
        assert!(!e.shown()[onset] && !e.shown()[fever]);
        // calculated
        let k = idx(&e, "Age");
        e.buf[k] = "30".into();
        e.calculate();
        assert_eq!(e.buf[idx(&e, "AgeMonths")], "360");
        assert!(e.save().unwrap());
        let g = e.records.last().unwrap().global_id.clone();
        let stored = e.project.load(&e.form, &g).unwrap();
        // the hidden Onset was cleared; AgeMonths stored
        assert!(stored.contains(&("Onset".to_string(), FieldValue::Missing)));
        assert!(stored.contains(&("AgeMonths".to_string(), FieldValue::Number(360.0))));
        // ill: Onset shows, and must not be after the interview
        e.buf[ill] = "Yes".into();
        assert!(e.shown()[onset]);
        e.buf[onset] = "2026-12-30".into();
        let k = idx(&e, "Interview");
        e.buf[k] = "2026-12-01".into();
        assert!(!e.save().unwrap());
        assert_eq!(e.errors, vec![(onset, "Onset cannot be after the interview".to_string())]);
        e.buf[onset] = "2026-11-28".into();
        assert!(e.save().unwrap());
        // an empty Onset cannot be checked yet: no complaint
        e.buf[onset].clear();
        assert!(e.save().unwrap(), "{:?}", e.errors);
    }

    #[test]
    fn builder_writes_conditions() {
        let e = with_rules("builder.db");
        use crate::design::condition_text as c;
        assert_eq!(c(&e.form, "Ill", "=", "Yes").as_deref(), Some("Ill = (+)"));
        assert_eq!(c(&e.form, "Sex", "=", "2- Female").as_deref(), Some("Sex = \"2\""));
        assert_eq!(c(&e.form, "Age", ">=", "12").as_deref(), Some("Age >= 12"));
        assert_eq!(c(&e.form, "Outcome", "<>", "Died").as_deref(), Some("Outcome <> 2"));
        assert_eq!(c(&e.form, "Village", "=", "Loikaw").as_deref(), Some("Village = \"Loikaw\""));
        assert!(c(&e.form, "Age", ">=", "twelve").is_none());
        // each parses
        for t in ["Ill = (+)", "Sex = \"2\" AND Age >= 12", "Outcome <> 2"] {
            epi_analysis::program::parse_expr(t).unwrap();
        }
    }
}
