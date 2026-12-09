//! SUMMARIZE, MERGE and RELATE: making a dataset from groups, or from two
//! datasets. Plain data operations; the command language calls them.
//!
//! Keys are compared as shown (so the number 1 and the text "1" match; text
//! ignores case and surrounding spaces). Values keep their kind where they
//! can: a field in both datasets keeps the current dataset's kind, and the
//! other's values are converted to it (text always works).

use crate::values::key;
use epi_data::{Column, ColumnData, Dataset, Date, DateTime};

/// An aggregate of SUMMARIZE: `name::FUNC(var)`.
#[derive(Debug, Clone, PartialEq)]
pub struct Aggregate {
    pub name: String,
    /// COUNT, SUM, AVG, MIN, MAX, FIRST, LAST, STDEV, VAR (any case).
    pub func: String,
    /// None for COUNT() (records).
    pub var: Option<String>,
}

fn column<'a>(d: &'a Dataset, name: &str) -> Result<&'a Column, String> {
    d.column(name).ok_or_else(|| format!("there is no variable called \"{name}\""))
}

fn as_number(c: &ColumnData, i: usize) -> Option<f64> {
    match c {
        ColumnData::Number(v) => v[i],
        ColumnData::YesNo(v) => v[i].map(|b| if b { 1.0 } else { 0.0 }),
        ColumnData::Date(v) => v[i].map(|d| d.days as f64),
        ColumnData::DateTime(v) => v[i].map(|d| d.seconds as f64),
        ColumnData::Text(v) => v[i].as_deref().and_then(|t| t.trim().parse().ok()),
    }
}

/// SUMMARIZE: one row per group of `strata` (all records as one group when
/// none), with each aggregate. Group columns keep their kind and labels.
pub fn summarize(d: &Dataset, aggs: &[Aggregate], strata: &[String]) -> Result<Dataset, String> {
    let scols: Vec<&Column> = strata.iter().map(|s| column(d, s)).collect::<Result<_, _>>()?;
    for a in aggs {
        let f = a.func.to_ascii_uppercase();
        if !["COUNT", "SUM", "AVG", "MIN", "MAX", "FIRST", "LAST", "STDEV", "VAR"]
            .contains(&f.as_str())
        {
            return Err(format!("{}() is not a SUMMARIZE function (COUNT, SUM, AVG, MIN, MAX, FIRST, LAST, STDEV, VAR)", a.func));
        }
        match &a.var {
            Some(v) => {
                column(d, v)?;
            }
            None if f != "COUNT" => {
                return Err(format!("{}() needs a variable, e.g. {}(AGE)", f, f))
            }
            None => {}
        }
    }
    // groups in Epi Info order (stored values ascending)
    let mut rows: Vec<usize> = (0..d.rows()).collect();
    let keys = |i: usize| scols.iter().map(|c| key(&c.data, i)).collect::<Vec<_>>();
    rows.sort_by(|&a, &b| {
        keys(a)
            .iter()
            .zip(keys(b).iter())
            .map(|(x, y)| x.cmp(y))
            .find(|o| o.is_ne())
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.cmp(&b))
    });
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in rows {
        match groups.last_mut() {
            Some(g) if keys(g[0]) == keys(i) => g.push(i),
            _ => groups.push(vec![i]),
        }
    }
    if strata.is_empty() && groups.is_empty() {
        groups.push(Vec::new());
    }
    let firsts: Vec<usize> = groups.iter().filter_map(|g| g.first().copied()).collect();
    let mut out = Dataset { columns: Vec::new() };
    for c in &scols {
        let mut col = d
            .take_rows(&firsts)
            .columns
            .into_iter()
            .find(|x| x.name == c.name)
            .expect("strata column");
        col.name = c.name.clone();
        out.columns.push(col);
    }
    for a in aggs {
        let f = a.func.to_ascii_uppercase();
        let col = a.var.as_deref().map(|v| d.column(v).expect("checked"));
        let data = match (f.as_str(), col) {
            ("FIRST" | "LAST", Some(c)) => {
                let pick: Vec<usize> = groups
                    .iter()
                    .map(|g| if f == "FIRST" { g[0] } else { g[g.len() - 1] })
                    .collect();
                one(d, &c.name).take_rows(&pick).columns.remove(0).data
            }
            ("MIN" | "MAX", Some(c))
                if matches!(c.data, ColumnData::Date(_) | ColumnData::DateTime(_)) =>
            {
                let pick: Vec<Option<usize>> = groups
                    .iter()
                    .map(|g| {
                        let present = g.iter().copied().filter(|&i| !c.data.is_missing(i));
                        if f == "MIN" {
                            present.min_by_key(|&i| as_number(&c.data, i).unwrap_or(0.0) as i64)
                        } else {
                            present.max_by_key(|&i| as_number(&c.data, i).unwrap_or(0.0) as i64)
                        }
                    })
                    .collect();
                one(d, &c.name).take_rows_opt(&pick).columns.remove(0).data
            }
            _ => ColumnData::Number(
                groups
                    .iter()
                    .map(|g| {
                        let vals: Vec<f64> = match col {
                            Some(c) => g.iter().filter_map(|&i| as_number(&c.data, i)).collect(),
                            None => vec![1.0; g.len()],
                        };
                        let n = vals.len() as f64;
                        let mean = vals.iter().sum::<f64>() / n;
                        let var = vals.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0);
                        match f.as_str() {
                            "COUNT" => Some(n),
                            _ if vals.is_empty() => None,
                            "SUM" => Some(vals.iter().sum()),
                            "AVG" => Some(mean),
                            "MIN" => vals.iter().copied().reduce(f64::min),
                            "MAX" => vals.iter().copied().reduce(f64::max),
                            "VAR" => (n > 1.0).then_some(var),
                            _ => (n > 1.0).then(|| var.sqrt()),
                        }
                    })
                    .collect(),
            ),
        };
        out.columns.push(Column::new(a.name.clone(), data));
    }
    Ok(out)
}

/// A dataset of just one column (to take rows from).
fn one(d: &Dataset, name: &str) -> Dataset {
    Dataset { columns: d.column(name).into_iter().cloned().collect() }
}

/// The match text of record `i`'s key (several fields joined).
fn key_text(d: &Dataset, cols: &[String], i: usize) -> Option<String> {
    let mut parts = Vec::new();
    for c in cols {
        let t = d.column(c)?.data.display(i)?;
        parts.push(t.trim().to_lowercase());
    }
    Some(parts.join("\u{1f}"))
}

/// Put `src[j]` into `dst[i]`, converting to `dst`'s kind; false if it
/// cannot be converted.
fn set_from(dst: &mut ColumnData, i: usize, src: &ColumnData, j: usize) -> bool {
    let text = src.display(j);
    match dst {
        ColumnData::Text(v) => v[i] = text,
        ColumnData::Number(v) => match (src, &text) {
            (ColumnData::Number(s), _) => v[i] = s[j],
            (_, None) => v[i] = None,
            (_, Some(t)) => match t.trim().parse() {
                Ok(x) => v[i] = Some(x),
                Err(_) => return false,
            },
        },
        ColumnData::YesNo(v) => match (src, &text) {
            (ColumnData::YesNo(s), _) => v[i] = s[j],
            (_, None) => v[i] = None,
            (_, Some(t)) => match t.trim().to_ascii_lowercase().as_str() {
                "yes" | "1" | "true" => v[i] = Some(true),
                "no" | "0" | "false" => v[i] = Some(false),
                _ => return false,
            },
        },
        ColumnData::Date(v) => match &text {
            None => v[i] = None,
            Some(t) => match Date::parse(t).or_else(|| DateTime::parse(t).map(|d| d.date())) {
                Some(d) => v[i] = Some(d),
                None => return false,
            },
        },
        ColumnData::DateTime(v) => match &text {
            None => v[i] = None,
            Some(t) => match DateTime::parse(t) {
                Some(d) => v[i] = Some(d),
                None => return false,
            },
        },
    }
    true
}

/// A column of `n` missing values of the same kind as `like`.
fn empty_like(like: &ColumnData, n: usize) -> ColumnData {
    match like {
        ColumnData::Number(_) => ColumnData::Number(vec![None; n]),
        ColumnData::Text(_) => ColumnData::Text(vec![None; n]),
        ColumnData::YesNo(_) => ColumnData::YesNo(vec![None; n]),
        ColumnData::Date(_) => ColumnData::Date(vec![None; n]),
        ColumnData::DateTime(_) => ColumnData::DateTime(vec![None; n]),
    }
}

fn grow(c: &mut ColumnData, extra: usize) {
    match c {
        ColumnData::Number(v) => v.extend(std::iter::repeat_n(None, extra)),
        ColumnData::Text(v) => v.extend(std::iter::repeat_n(None, extra)),
        ColumnData::YesNo(v) => v.extend(std::iter::repeat_n(None, extra)),
        ColumnData::Date(v) => v.extend(std::iter::repeat_n(None, extra)),
        ColumnData::DateTime(v) => v.extend(std::iter::repeat_n(None, extra)),
    }
}

/// What MERGE does with the other file's records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeMode {
    /// Matched records get the other's values; unmatched are added (the
    /// default).
    Both,
    /// Only fill in matched records.
    Update,
    /// Only add the unmatched records.
    Append,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MergeReport {
    pub updated: usize,
    pub appended: usize,
    /// Values that could not be converted to the field's kind (field, count).
    pub not_converted: Vec<(String, usize)>,
}

/// MERGE: records of `other` update the matching records of `cur` (by key)
/// and/or are added to it. `keys` pairs (current field, other field).
pub fn merge(
    cur: &Dataset,
    other: &Dataset,
    keys: &[(String, String)],
    mode: MergeMode,
) -> Result<(Dataset, MergeReport), String> {
    let (kc, ko): (Vec<String>, Vec<String>) = keys.iter().cloned().unzip();
    for k in &kc {
        column(cur, k)?;
    }
    for k in &ko {
        column(other, k)?;
    }
    let n = cur.rows();
    let mut out = cur.clone();
    // new fields from the other dataset
    for c in &other.columns {
        if out.column(&c.name).is_none() && !ko.iter().any(|k| k.eq_ignore_ascii_case(&c.name)) {
            out.columns.push(Column {
                name: c.name.clone(),
                data: empty_like(&c.data, n),
                labels: c.labels.clone(),
            });
        }
    }
    let mut index: std::collections::HashMap<String, Vec<usize>> = std::collections::HashMap::new();
    for i in 0..n {
        if let Some(k) = key_text(cur, &kc, i) {
            index.entry(k).or_default().push(i);
        }
    }
    let mut report = MergeReport::default();
    let mut bad: std::collections::BTreeMap<String, usize> = Default::default();
    let mut appended_rows: Vec<usize> = Vec::new();
    for j in 0..other.rows() {
        let k = key_text(other, &ko, j);
        match k.as_ref().and_then(|k| index.get(k)) {
            Some(targets) => {
                if mode == MergeMode::Append {
                    continue;
                }
                for &i in targets {
                    for c in &other.columns {
                        if ko.iter().any(|x| x.eq_ignore_ascii_case(&c.name))
                            || c.data.is_missing(j)
                        {
                            continue;
                        }
                        let dst = out
                            .columns
                            .iter_mut()
                            .find(|x| x.name.eq_ignore_ascii_case(&c.name))
                            .expect("added above");
                        if !set_from(&mut dst.data, i, &c.data, j) {
                            *bad.entry(c.name.clone()).or_default() += 1;
                        }
                    }
                }
                report.updated += targets.len();
            }
            None => {
                if mode != MergeMode::Update {
                    appended_rows.push(j);
                }
            }
        }
    }
    // appended records: the other's values (keys mapped to the current names)
    let start = out.rows();
    for c in out.columns.iter_mut() {
        grow(&mut c.data, appended_rows.len());
    }
    for (r, &j) in appended_rows.iter().enumerate() {
        for c in &other.columns {
            let target = match ko.iter().position(|x| x.eq_ignore_ascii_case(&c.name)) {
                Some(p) => kc[p].clone(),
                None => c.name.clone(),
            };
            if let Some(dst) = out.columns.iter_mut().find(|x| x.name.eq_ignore_ascii_case(&target))
            {
                if !set_from(&mut dst.data, start + r, &c.data, j) {
                    *bad.entry(c.name.clone()).or_default() += 1;
                }
            }
        }
    }
    report.appended = appended_rows.len();
    report.not_converted = bad.into_iter().collect();
    Ok((out, report))
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct RelateReport {
    /// Current records with at least one match.
    pub matched: usize,
    /// Current records with none.
    pub unmatched: usize,
    /// Records in the result.
    pub rows: usize,
}

/// RELATE: each record of `cur` with the fields of the matching records of
/// `other` (a record repeats for each match). `all` keeps records without a
/// match (their related fields empty); otherwise only matched ones stay.
/// A field name already in `cur` gets `prefix` and a dot.
pub fn relate(
    cur: &Dataset,
    other: &Dataset,
    keys: &[(String, String)],
    all: bool,
    prefix: &str,
) -> Result<(Dataset, RelateReport), String> {
    let (kc, ko): (Vec<String>, Vec<String>) = keys.iter().cloned().unzip();
    for k in &kc {
        column(cur, k)?;
    }
    for k in &ko {
        column(other, k)?;
    }
    let mut index: std::collections::HashMap<String, Vec<usize>> = std::collections::HashMap::new();
    for j in 0..other.rows() {
        if let Some(k) = key_text(other, &ko, j) {
            index.entry(k).or_default().push(j);
        }
    }
    let (mut left, mut right): (Vec<usize>, Vec<Option<usize>>) = (Vec::new(), Vec::new());
    let mut report = RelateReport::default();
    for i in 0..cur.rows() {
        match key_text(cur, &kc, i).and_then(|k| index.get(&k)) {
            Some(js) => {
                report.matched += 1;
                for &j in js {
                    left.push(i);
                    right.push(Some(j));
                }
            }
            None => {
                report.unmatched += 1;
                if all {
                    left.push(i);
                    right.push(None);
                }
            }
        }
    }
    let mut out = cur.take_rows(&left);
    let rel = other.take_rows_opt(&right);
    for mut c in rel.columns {
        if ko.iter().any(|k| k.eq_ignore_ascii_case(&c.name)) {
            continue;
        }
        if out.column(&c.name).is_some() {
            c.name = format!("{prefix}.{}", c.name);
        }
        out.columns.push(c);
    }
    report.rows = out.rows();
    Ok((out, report))
}
