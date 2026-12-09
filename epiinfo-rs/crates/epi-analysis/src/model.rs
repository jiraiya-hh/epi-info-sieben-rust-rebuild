//! Terms of a regression model (LOGISTIC, REGRESS) turned into columns,
//! as `StatisticsRepository/EIDummyVariables.vb` does.
//!
//! * Yes/No → 1 for Yes, named "VAR (Yes/No)".
//! * Two values → 1 for the higher, "VAR (high/low)".
//! * Text with more values, or a number written in parentheses `(VAR)` →
//!   one dummy per value except the lowest (the reference), "VAR (value/ref)".
//! * Other numbers (and dates, as day numbers) are continuous.
//! * `A*B` is an interaction: the products of A's and B's columns.
//! * Without the constant (REGRESS/LOGISTIC NOINTERCEPT), the first
//!   single-variable categorical term keeps every level, "VAR (value)", as
//!   R codes `y ~ x - 1`; later terms keep a reference level as usual.
//!
//! A record missing the outcome or any term is left out. (Epi Info's
//! LOGISTIC lets a missing value of a `(VAR)` term slip into the reference
//! group; here it is left out like the others.)

use crate::values::{key, Key};
use epi_data::{ColumnData, Dataset};
use epi_stats::linear::LinearError;
use epi_stats::logistic::FitError;

/// One term of the model: a variable, or an interaction `A*B*...`.
#[derive(Debug, Clone, PartialEq)]
pub struct TermSpec {
    /// (variable, written in parentheses = treat as categorical)
    pub vars: Vec<(String, bool)>,
}

impl TermSpec {
    /// "AGE", "(AGEGROUP)", "VANILLA*SEX".
    pub fn parse(text: &str) -> TermSpec {
        let vars = text
            .split('*')
            .map(|p| {
                let p = p.trim();
                let discrete = p.starts_with('(') && p.ends_with(')');
                let name = p
                    .trim_matches(|c| c == '(' || c == ')')
                    .trim()
                    .trim_matches(|c| c == '[' || c == ']');
                (name.to_string(), discrete)
            })
            .collect();
        TermSpec { vars }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ModelError {
    NoSuchVariable(String),
    /// The outcome is not Yes/No or 0/1.
    OutcomeNotBinary(String),
    /// COXPH: no record has the failure value.
    NoFailures(String, String),
    /// REGRESS: the outcome is not a number.
    OutcomeNotNumeric(String),
    /// A term has a single value.
    OneValue(String),
    NoTerms,
    /// Logistic fit failed.
    Fit(FitError),
    /// Linear fit failed.
    Linear(LinearError),
    /// WEIGHTVAR problem.
    Weight(String),
    /// COXPH time function problem (the message says what).
    TimeFunction(String),
}

impl std::fmt::Display for ModelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ModelError::NoSuchVariable(v) => write!(f, "there is no variable called \"{v}\""),
            ModelError::TimeFunction(m) => write!(f, "{m}"),
            ModelError::OutcomeNotBinary(v) => {
                write!(f, "the outcome \"{v}\" must be Yes/No or a number holding only 0 and 1; recode it first")
            }
            ModelError::NoFailures(v, x) => write!(f, "no record has {v} = {x}, so there are no failures; check the failure value in brackets"),
            ModelError::OutcomeNotNumeric(v) => write!(f, "the outcome \"{v}\" must be a number for REGRESS"),
            ModelError::OneValue(v) => write!(f, "\"{v}\" has only one value among the records used, so it cannot be a term"),
            ModelError::NoTerms => write!(f, "name at least one term after the ="),
            ModelError::Fit(e) => write!(f, "{e}"),
            ModelError::Linear(e) => write!(f, "{e}"),
            ModelError::Weight(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ModelError {}

/// A model column built from one variable: name and value per used row.
struct Coded {
    name: String,
    values: Vec<f64>,
}

/// The model's columns over the records used.
pub(crate) struct Design<'a> {
    pub outcome: &'a epi_data::Column,
    /// Rows with no missing value in the outcome or any term.
    pub rows: Vec<usize>,
    pub names: Vec<String>,
    /// One row per record, predictors in term order (no intercept).
    pub x: Vec<Vec<f64>>,
    /// For each column of `x`, the index of the term it came from.
    pub term_of: Vec<usize>,
    pub missing: u64,
    /// Set when NOINTERCEPT used R's cell-means coding for the first term.
    pub note: Option<String>,
}

/// Frequency weights for the design's rows (WEIGHTVAR); a record missing its
/// weight was already left out (the weight is one of the design's extras).
pub(crate) fn row_weights(
    data: &Dataset,
    d: &Design,
    weight: Option<&str>,
) -> Result<Option<Vec<f64>>, ModelError> {
    let Some(w) = weight else { return Ok(None) };
    let all = crate::weights::weights(data, w).map_err(|e| ModelError::Weight(e.to_string()))?;
    Ok(Some(d.rows.iter().map(|&i| all[i].unwrap_or(0.0)).collect()))
}

/// Records missing any of `extra` (MATCHVAR) are left out too; the constant
/// is kept (intercept = true).
pub(crate) fn design_with<'a>(
    data: &'a Dataset,
    outcome: &str,
    terms: &[TermSpec],
    extra: &[&str],
) -> Result<Design<'a>, ModelError> {
    design_full(data, outcome, terms, extra, true)
}

/// As [`design_with`]; `intercept = false` applies R's `y ~ x - 1` coding to
/// the first single-variable categorical term (one column per level, no
/// reference). Later categorical terms keep reference coding as usual.
pub(crate) fn design_full<'a>(
    data: &'a Dataset,
    outcome: &str,
    terms: &[TermSpec],
    extra: &[&str],
    intercept: bool,
) -> Result<Design<'a>, ModelError> {
    if terms.is_empty() {
        return Err(ModelError::NoTerms);
    }
    let col = |n: &str| data.column(n).ok_or_else(|| ModelError::NoSuchVariable(n.into()));
    let out = col(outcome)?;
    let mut used = vec![out];
    for e in extra {
        used.push(col(e)?);
    }
    for t in terms {
        for (v, _) in &t.vars {
            let c = col(v)?;
            if !used.iter().any(|u| u.name == c.name) {
                used.push(c);
            }
        }
    }
    let rows: Vec<usize> =
        (0..data.rows()).filter(|&i| used.iter().all(|c| !c.data.is_missing(i))).collect();
    let missing = (data.rows() - rows.len()) as u64;
    let mut names = Vec::new();
    let mut term_of = Vec::new();
    let mut columns: Vec<Vec<f64>> = Vec::new();
    let mut full_coded = false;
    let mut note = None;
    for (ti, t) in terms.iter().enumerate() {
        // cartesian product of each variable's columns
        let mut acc: Vec<Coded> =
            vec![Coded { name: String::new(), values: vec![1.0; rows.len()] }];
        for (v, discrete) in &t.vars {
            let c = data.column(v).expect("checked above");
            let all_levels = !intercept
                && !full_coded
                && t.vars.len() == 1
                && is_categorical(c, &rows, *discrete);
            if all_levels {
                full_coded = true;
                note = Some(format!(
                    "No constant: {v} has one row per value, as R's lm/glm(y ~ {v} - 1) codes it."
                ));
            }
            let coded = code(c, &rows, *discrete, all_levels)?;
            acc = acc
                .iter()
                .flat_map(|a| {
                    coded.iter().map(move |b| Coded {
                        name: if a.name.is_empty() {
                            b.name.clone()
                        } else {
                            format!("{} * {}", a.name, b.name)
                        },
                        values: a.values.iter().zip(&b.values).map(|(p, q)| p * q).collect(),
                    })
                })
                .collect();
        }
        for c in acc {
            names.push(c.name);
            term_of.push(ti);
            columns.push(c.values);
        }
    }
    let x = (0..rows.len()).map(|r| columns.iter().map(|c| c[r]).collect()).collect();
    Ok(Design { outcome: out, rows, names, x, term_of, missing, note })
}

/// Whether [`code`] turns this variable into dummies (Yes/No, two values,
/// text, or a number written in parentheses) rather than one continuous
/// column. A single value counts here too, so `code` can report it as before.
fn is_categorical(c: &epi_data::Column, rows: &[usize], discrete: bool) -> bool {
    if let ColumnData::YesNo(_) = &c.data {
        return true;
    }
    let mut levels: Vec<Key> = Vec::new();
    for &i in rows {
        let k = key(&c.data, i);
        if !levels.iter().any(|l| *l == k) {
            levels.push(k);
        }
    }
    let is_text = matches!(c.data, ColumnData::Text(_));
    !(!is_text && !discrete && levels.len() > 2)
}

/// The model columns for one variable over the used rows. With `all_levels`
/// (the first categorical term under NOINTERCEPT) every level becomes a 0/1
/// column named "VAR (value)"; otherwise reference coding is kept.
fn code(
    c: &epi_data::Column,
    rows: &[usize],
    discrete: bool,
    all_levels: bool,
) -> Result<Vec<Coded>, ModelError> {
    if let ColumnData::YesNo(v) = &c.data {
        if all_levels {
            let no = Coded {
                name: format!("{} (No)", c.name),
                values: rows.iter().map(|&i| if v[i] == Some(false) { 1.0 } else { 0.0 }).collect(),
            };
            let yes = Coded {
                name: format!("{} (Yes)", c.name),
                values: rows.iter().map(|&i| if v[i] == Some(true) { 1.0 } else { 0.0 }).collect(),
            };
            return Ok(vec![no, yes]);
        }
        let values = rows.iter().map(|&i| if v[i] == Some(true) { 1.0 } else { 0.0 }).collect();
        return Ok(vec![Coded { name: format!("{} (Yes/No)", c.name), values }]);
    }
    // distinct values, in Epi Info's order
    let mut levels: Vec<(Key, usize)> = Vec::new();
    for &i in rows {
        let k = key(&c.data, i);
        if !levels.iter().any(|(l, _)| *l == k) {
            levels.push((k, i));
        }
    }
    levels.sort_by(|a, b| a.0.cmp(&b.0));
    if levels.len() < 2 {
        return Err(ModelError::OneValue(c.name.clone()));
    }
    let shown = |row: usize| c.label(row).unwrap_or_default();
    if all_levels {
        return Ok(levels
            .iter()
            .map(|(k, r)| Coded {
                name: format!("{} ({})", c.name, shown(*r)),
                values: rows
                    .iter()
                    .map(|&i| if key(&c.data, i) == *k { 1.0 } else { 0.0 })
                    .collect(),
            })
            .collect());
    }
    let is_text = matches!(c.data, ColumnData::Text(_));
    if !is_text && !discrete && levels.len() > 2 {
        let values = rows
            .iter()
            .map(|&i| if let Key::Num(v) = key(&c.data, i) { v } else { f64::NAN })
            .collect();
        return Ok(vec![Coded { name: c.name.clone(), values }]);
    }
    let base = &levels[0];
    if levels.len() == 2 {
        let hi = &levels[1];
        let name = format!("{} ({}/{})", c.name, shown(hi.1), shown(base.1));
        let values =
            rows.iter().map(|&i| if key(&c.data, i) == hi.0 { 1.0 } else { 0.0 }).collect();
        return Ok(vec![Coded { name, values }]);
    }
    Ok(levels[1..]
        .iter()
        .map(|(k, r)| Coded {
            name: format!("{} ({}/{})", c.name, shown(*r), shown(base.1)),
            values: rows.iter().map(|&i| if key(&c.data, i) == *k { 1.0 } else { 0.0 }).collect(),
        })
        .collect())
}
