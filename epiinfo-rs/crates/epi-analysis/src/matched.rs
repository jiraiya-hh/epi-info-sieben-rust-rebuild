//! MATCH: a matched case-control analysis. Records sharing the MATCHVAR
//! value(s) form a matched set (a case and its controls).
//!
//! Epi Info 7 lists MATCH in its grammar but never implemented it
//! (`Rule_Match.cs` prints "Match command NOT yet implemented"). Here it
//! gives what a matched study needs:
//! - the sets: how many, cases and controls, the matching ratio;
//! - when every set is one case and one control, the matched-pair table
//!   with the pair odds ratio, Taylor and exact limits, McNemar tests
//!   (as StatCalc's matched pair analysis, `epi_stats::matched`);
//! - the Mantel-Haenszel odds ratio over the sets, with Robins-Breslow-
//!   Greenland limits (R's `mantelhaen.test`);
//! - the conditional maximum-likelihood odds ratio (R's
//!   `clogit(method = "exact")`).
//! Sets without both a case and a control carry no information.

use epi_data::{ColumnData, Dataset};
use epi_stats::logistic::{conditional_logistic, Term};
use epi_stats::matched::{MatchedPairs, MatchedResult};

#[derive(Debug, Clone, PartialEq)]
pub struct MatchResult {
    pub exposure: String,
    pub outcome: String,
    pub match_vars: Vec<String>,
    /// Sets with a case and a control.
    pub sets: usize,
    pub cases: usize,
    pub controls: usize,
    /// Sets left out: only cases or only controls.
    pub uninformative: usize,
    /// Records left out for a missing exposure, outcome or match value.
    pub missing: usize,
    /// "1:1", "1:2", "1:1 to 1:4", "varies" (cases per set > 1).
    pub ratio: String,
    /// 1:1 only: case exposed & control exposed, case exposed & control
    /// not (X), case not & control exposed (Y), neither; and the analysis.
    pub pairs: Option<([u64; 4], Option<MatchedResult>)>,
    /// Mantel-Haenszel odds ratio and 95% limits (None when undefined).
    pub mh: Option<(f64, Option<(f64, f64)>)>,
    /// Conditional MLE, or why it could not be fitted.
    pub conditional: Result<Term, String>,
}

/// Yes/no as true/false: yes/no fields, 1/0, "Yes"/"No", (+)/(-).
fn binary(c: &ColumnData, i: usize, name: &str) -> Result<Option<bool>, String> {
    let bad = || format!("{name} must be yes/no or 1/0 for MATCH");
    Ok(match c {
        ColumnData::YesNo(v) => v[i],
        ColumnData::Number(v) => match v[i] {
            None => None,
            Some(x) if x == 1.0 => Some(true),
            Some(x) if x == 0.0 => Some(false),
            Some(_) => return Err(bad()),
        },
        ColumnData::Text(v) => match v[i].as_deref().map(|s| s.trim().to_ascii_lowercase()) {
            None => None,
            Some(s) if s.is_empty() => None,
            Some(s) => match s.as_str() {
                "yes" | "y" | "1" | "(+)" | "true" => Some(true),
                "no" | "n" | "0" | "(-)" | "false" => Some(false),
                _ => return Err(bad()),
            },
        },
        _ => return Err(bad()),
    })
}

pub fn match_analysis(
    data: &Dataset,
    exposure: &str,
    outcome: &str,
    match_vars: &[String],
) -> Result<MatchResult, String> {
    let col =
        |n: &str| data.column(n).ok_or_else(|| format!("there is no variable called \"{n}\""));
    let (e, o) = (col(exposure)?, col(outcome)?);
    let m: Vec<_> = match_vars.iter().map(|v| col(v)).collect::<Result<_, _>>()?;
    if m.is_empty() {
        return Err("MATCH needs MATCHVAR = the variable naming each matched set".into());
    }
    // sets in order of first appearance: (key, [(case, exposed)])
    let mut sets: Vec<(Vec<String>, Vec<(bool, bool)>)> = Vec::new();
    let mut missing = 0;
    for i in 0..data.rows() {
        let key: Option<Vec<String>> = m.iter().map(|c| c.data.display(i)).collect();
        let (Some(key), Some(ex), Some(case)) =
            (key, binary(&e.data, i, &e.name)?, binary(&o.data, i, &o.name)?)
        else {
            missing += 1;
            continue;
        };
        match sets.iter_mut().find(|(k, _)| *k == key) {
            Some((_, r)) => r.push((case, ex)),
            None => sets.push((key, vec![(case, ex)])),
        }
    }
    let total = sets.len();
    sets.retain(|(_, r)| r.iter().any(|x| x.0) && r.iter().any(|x| !x.0));
    let uninformative = total - sets.len();
    if sets.is_empty() {
        return Err("no matched set has both a case and a control".into());
    }
    let count = |r: &[(bool, bool)], case: bool| r.iter().filter(|x| x.0 == case).count();
    let cases: usize = sets.iter().map(|(_, r)| count(r, true)).sum();
    let controls: usize = sets.iter().map(|(_, r)| count(r, false)).sum();
    let one_case = sets.iter().all(|(_, r)| count(r, true) == 1);
    let ks: Vec<usize> = sets.iter().map(|(_, r)| count(r, false)).collect();
    let (kmin, kmax) = (*ks.iter().min().unwrap(), *ks.iter().max().unwrap());
    let ratio = match (one_case, kmin == kmax) {
        (true, true) => format!("1:{kmin}"),
        (true, false) => format!("1:{kmin} to 1:{kmax}"),
        (false, _) => "varies (some sets have more than one case)".into(),
    };

    let pairs = (one_case && kmax == 1).then(|| {
        let mut t = [0u64; 4];
        for (_, r) in &sets {
            let case = r.iter().find(|x| x.0).unwrap().1;
            let ctrl = r.iter().find(|x| !x.0).unwrap().1;
            t[match (case, ctrl) {
                (true, true) => 0,
                (true, false) => 1,
                (false, true) => 2,
                (false, false) => 3,
            }] += 1;
        }
        let r = MatchedPairs { x: t[1], y: t[2] }.analyze();
        (t, r)
    });

    // Mantel-Haenszel over sets, RGB variance
    let (mut rs, mut ss, mut pr, mut psqr, mut qs) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (_, r) in &sets {
        let n = r.len() as f64;
        let c = |case: bool, ex: bool| r.iter().filter(|x| **x == (case, ex)).count() as f64;
        let (a, b, cc, d) = (c(true, true), c(true, false), c(false, true), c(false, false));
        let (p, q, rr, s) = ((a + d) / n, (b + cc) / n, a * d / n, b * cc / n);
        rs += rr;
        ss += s;
        pr += p * rr;
        psqr += p * s + q * rr;
        qs += q * s;
    }
    let mh = (ss > 0.0).then(|| {
        let or = rs / ss;
        let ci = (rs > 0.0).then(|| {
            let v = pr / (2.0 * rs * rs) + psqr / (2.0 * rs * ss) + qs / (2.0 * ss * ss);
            let h = 1.959963984540054 * v.sqrt(); // qnorm(0.975), as R
            ((or.ln() - h).exp(), (or.ln() + h).exp())
        });
        (or, ci)
    });

    let (mut y, mut x, mut set) = (Vec::new(), Vec::new(), Vec::new());
    for (k, (_, r)) in sets.iter().enumerate() {
        for (case, ex) in r {
            y.push(if *case { 1.0 } else { 0.0 });
            x.push(vec![if *ex { 1.0 } else { 0.0 }]);
            set.push(k);
        }
    }
    let conditional = conditional_logistic(&y, &x, &set, &[exposure.to_string()], 0.95)
        .map_err(|e| e.to_string())
        .and_then(|f| f.terms.into_iter().next().ok_or_else(|| "no estimate".to_string()));

    Ok(MatchResult {
        exposure: e.name.clone(),
        outcome: o.name.clone(),
        match_vars: m.iter().map(|c| c.name.clone()).collect(),
        sets: sets.len(),
        cases,
        controls,
        uninformative,
        missing,
        ratio,
        pairs,
        mh,
        conditional,
    })
}
