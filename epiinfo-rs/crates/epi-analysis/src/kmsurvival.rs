//! KMSURVIVAL: Kaplan–Meier survival by group, with log-rank and Wilcoxon
//! tests.
//!
//! Replaces the data handling of `StatisticsRepository/EIKaplanMeierSurvival.vb`:
//! `KMSURVIVAL time = group * status (failure value)`. Records whose status
//! equals the failure value failed at their time; the others are censored.
//! Groups are in Epi Info's order (stored value ascending), with value
//! labels. Records missing the time, group or status are left out.
//!
//! Difference from Epi Info: a time of 0 is accepted (R's `survfit` does);
//! Epi Info refuses times ≤ 0. Negative times are refused.

use crate::values::{key, Key};
use epi_data::{ColumnData, Dataset};
use epi_stats::survival::{compare, kaplan_meier, GroupTest, KmCurve};

#[derive(Debug, Clone, PartialEq)]
pub struct KmResult {
    pub time: String,
    pub group: Option<String>,
    /// (group label, curve); one unlabelled entry without a group.
    pub groups: Vec<(String, KmCurve)>,
    /// (log-rank, Wilcoxon) with two or more groups.
    pub tests: Option<(GroupTest, GroupTest)>,
    pub missing: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum KmError {
    NoSuchVariable(String),
    NotNumeric(String),
    NegativeTime(String, f64),
    /// No record has the failure value.
    NoFailures(String, String),
    NoData,
}

impl std::fmt::Display for KmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            KmError::NoSuchVariable(v) => write!(f, "there is no variable called \"{v}\""),
            KmError::NotNumeric(v) => write!(f, "the survival time \"{v}\" must be a number"),
            KmError::NegativeTime(v, t) => write!(f, "\"{v}\" has a negative time ({t}); survival times must be 0 or more"),
            KmError::NoFailures(v, x) => write!(f, "no record has {v} = {x}, so there are no failures; check the failure value in brackets"),
            KmError::NoData => write!(f, "no complete records"),
        }
    }
}

impl std::error::Error for KmError {}

/// Does the stored value equal the failure value as written in the command:
/// a number, text (ignoring case), or (+)/(-)/Yes/No for yes/no fields.
pub(crate) fn is_failure(c: &epi_data::Column, row: usize, failure: &str) -> bool {
    let f = failure.trim().trim_matches('"');
    match (&c.data, key(&c.data, row)) {
        (ColumnData::YesNo(_), Key::Num(v)) => {
            let yes = matches!(f.to_ascii_lowercase().as_str(), "(+)" | "+" | "yes" | "true" | "1");
            (v == 1.0) == yes
        }
        (_, Key::Num(v)) => {
            f.parse::<f64>().is_ok_and(|x| x == v)
                || c.label(row).is_some_and(|l| l.eq_ignore_ascii_case(f))
        }
        (_, Key::Text(s)) => {
            s.eq_ignore_ascii_case(f) || c.label(row).is_some_and(|l| l.eq_ignore_ascii_case(f))
        }
        (_, Key::Missing) => false,
    }
}

pub fn kmsurvival(
    data: &Dataset,
    time: &str,
    group: Option<&str>,
    status: &str,
    failure: &str,
    confidence: f64,
) -> Result<KmResult, KmError> {
    let col = |n: &str| data.column(n).ok_or_else(|| KmError::NoSuchVariable(n.into()));
    let tc = col(time)?;
    let ColumnData::Number(tv) = &tc.data else {
        return Err(KmError::NotNumeric(tc.name.clone()));
    };
    let sc = col(status)?;
    let gc = match group {
        Some(g) => Some(col(g)?),
        None => None,
    };
    let rows: Vec<usize> = (0..data.rows())
        .filter(|&i| {
            tv[i].is_some() && !sc.data.is_missing(i) && gc.is_none_or(|g| !g.data.is_missing(i))
        })
        .collect();
    let missing = (data.rows() - rows.len()) as u64;
    if rows.is_empty() {
        return Err(KmError::NoData);
    }
    let t: Vec<f64> = rows.iter().map(|&i| tv[i].expect("filtered")).collect();
    if let Some(&neg) = t.iter().find(|&&x| x < 0.0) {
        return Err(KmError::NegativeTime(tc.name.clone(), neg));
    }
    let ev: Vec<bool> = rows.iter().map(|&i| is_failure(sc, i, failure)).collect();
    if !ev.iter().any(|&e| e) {
        return Err(KmError::NoFailures(sc.name.clone(), failure.to_string()));
    }
    // group index per record, groups in stored-value order
    let (labels, gi): (Vec<String>, Vec<usize>) = match gc {
        None => (vec![String::new()], vec![0; rows.len()]),
        Some(g) => {
            let mut levels: Vec<(Key, usize)> = Vec::new();
            for &i in &rows {
                let k = key(&g.data, i);
                if !levels.iter().any(|(l, _)| *l == k) {
                    levels.push((k, i));
                }
            }
            levels.sort_by(|a, b| a.0.cmp(&b.0));
            let gi = rows
                .iter()
                .map(|&i| levels.iter().position(|(l, _)| *l == key(&g.data, i)).expect("level"))
                .collect();
            (levels.iter().map(|(_, r)| g.label(*r).unwrap_or_default()).collect(), gi)
        }
    };
    let groups = labels
        .iter()
        .enumerate()
        .map(|(k, l)| {
            let (gt, ge): (Vec<f64>, Vec<bool>) =
                (0..rows.len()).filter(|&r| gi[r] == k).map(|r| (t[r], ev[r])).unzip();
            (l.clone(), kaplan_meier(&gt, &ge, confidence))
        })
        .collect();
    let tests = compare(&t, &ev, &gi, labels.len());
    Ok(KmResult {
        time: tc.name.clone(),
        group: gc.map(|g| g.name.clone()),
        groups,
        tests,
        missing,
    })
}

/// KMSURVIVAL OUTTABLE: the life table, one row per group and time, with
/// the columns of the report (a tidy table to READ, WRITE or GRAPH).
pub fn km_table(r: &KmResult) -> Dataset {
    use epi_data::Column;
    let mut grp = Vec::new();
    let mut stats: Vec<Vec<Option<f64>>> = vec![Vec::new(); 8];
    for (label, c) in &r.groups {
        for k in &c.rows {
            grp.push(Some(label.clone()));
            let vals =
                [k.time, k.at_risk, k.failures, k.censored, k.survival, k.se, k.lower, k.upper];
            for (col, v) in stats.iter_mut().zip(vals) {
                col.push(v.is_finite().then_some(v));
            }
        }
    }
    let mut columns = Vec::new();
    if let Some(g) = &r.group {
        columns.push(Column::new(g, ColumnData::Text(grp)));
    }
    let names =
        [r.time.as_str(), "AtRisk", "Failures", "Censored", "Survival", "StdErr", "Lower", "Upper"];
    for (n, c) in names.iter().zip(stats) {
        columns.push(Column::new(*n, ColumnData::Number(c)));
    }
    Dataset { columns }
}
