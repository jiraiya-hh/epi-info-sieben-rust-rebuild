//! Complex sample analysis on a dataset: FREQ, TABLES and MEANS with
//! PSUVAR= (and STRATAVAR=, WEIGHTVAR=), as Epi Info 7 runs them — its
//! "Complex Sample Frequencies / Tables / Means". With PSUVAR, STRATAVAR
//! names the design's strata (not a split of the table).
//!
//! The statistics are `epi_stats::survey`. Records missing the PSU, the
//! stratum or the weight, or with a weight ≤ 0, are left out of the design;
//! records missing an analysis variable are left out of that analysis.

use crate::values::{key, yes_first, Key};
use epi_data::{ColumnData, Dataset};
use epi_stats::survey::{
    freq, mean, mean_difference, two_by_two, Design, Estimate, FreqRow, TwoByTwoSurvey,
};

/// The sample design's variables.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SurveySpec {
    pub psu: String,
    pub strata: Option<String>,
    pub weight: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SurveyError {
    NoSuchVariable(String),
    NotNumeric(String),
    NoData,
}

impl std::fmt::Display for SurveyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SurveyError::NoSuchVariable(v) => write!(f, "there is no variable called \"{v}\""),
            SurveyError::NotNumeric(v) => write!(f, "\"{v}\" must be a number"),
            SurveyError::NoData => write!(f, "no records with a valid PSU, stratum and weight"),
        }
    }
}

impl std::error::Error for SurveyError {}

/// The design over the records it accepts.
struct Built {
    rows: Vec<usize>,
    weight: Vec<f64>,
    stratum: Vec<usize>,
    psu: Vec<usize>,
    /// Records left out of the design.
    excluded: u64,
}

impl Built {
    fn design(&self) -> Design<'_> {
        Design { weight: &self.weight, stratum: &self.stratum, psu: &self.psu }
    }
}

fn index_of(keys: &mut Vec<Key>, k: Key) -> usize {
    keys.iter().position(|x| *x == k).unwrap_or_else(|| {
        keys.push(k);
        keys.len() - 1
    })
}

fn build(data: &Dataset, spec: &SurveySpec) -> Result<Built, SurveyError> {
    let col = |n: &str| data.column(n).ok_or_else(|| SurveyError::NoSuchVariable(n.into()));
    let pc = col(&spec.psu)?;
    let sc = match &spec.strata {
        Some(s) => Some(col(s)?),
        None => None,
    };
    let wv = match &spec.weight {
        Some(w) => {
            let c = col(w)?;
            let ColumnData::Number(v) = &c.data else {
                return Err(SurveyError::NotNumeric(c.name.clone()));
            };
            Some(v)
        }
        None => None,
    };
    let (mut skeys, mut pkeys) = (Vec::new(), Vec::new());
    let mut b = Built {
        rows: Vec::new(),
        weight: Vec::new(),
        stratum: Vec::new(),
        psu: Vec::new(),
        excluded: 0,
    };
    for i in 0..data.rows() {
        let w = match wv {
            Some(v) => v[i].filter(|w| *w > 0.0),
            None => Some(1.0),
        };
        let (Some(w), false, false) =
            (w, pc.data.is_missing(i), sc.is_some_and(|s| s.data.is_missing(i)))
        else {
            b.excluded += 1;
            continue;
        };
        b.rows.push(i);
        b.weight.push(w);
        b.stratum.push(sc.map_or(0, |s| index_of(&mut skeys, key(&s.data, i))));
        b.psu.push(index_of(&mut pkeys, key(&pc.data, i)));
    }
    if b.rows.is_empty() {
        return Err(SurveyError::NoData);
    }
    Ok(b)
}

/// Levels of a variable over `rows`, in Epi Info order (Yes first for
/// yes/no and 0/1), with labels; and each row's level.
fn levels(c: &epi_data::Column, rows: &[usize]) -> (Vec<String>, Vec<Option<usize>>) {
    let mut lv: Vec<(Key, usize)> = Vec::new();
    for &i in rows {
        let k = key(&c.data, i);
        if k != Key::Missing && !lv.iter().any(|(l, _)| *l == k) {
            lv.push((k, i));
        }
    }
    lv.sort_by(|a, b| a.0.cmp(&b.0));
    if yes_first(&c.data) {
        lv.reverse();
    }
    let of = rows.iter().map(|&i| {
        let k = key(&c.data, i);
        lv.iter().position(|(l, _)| *l == k)
    });
    (lv.iter().map(|(_, r)| c.label(*r).unwrap_or_default()).collect(), of.collect())
}

/// Facts about the design shown with every result.
#[derive(Debug, Clone, PartialEq)]
pub struct DesignInfo {
    pub spec: SurveySpec,
    pub records: usize,
    pub psus: usize,
    pub strata: usize,
    pub df: usize,
    /// The limits' multiplier (t with df, or 1.96).
    pub multiplier: f64,
    pub excluded: u64,
}

fn info(spec: &SurveySpec, b: &Built, confidence: f64) -> DesignInfo {
    let d = b.design();
    let (psus, strata) = d.sizes();
    DesignInfo {
        spec: spec.clone(),
        records: b.rows.len(),
        psus,
        strata,
        df: d.df(),
        multiplier: d.multiplier(confidence),
        excluded: b.excluded,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CsFreq {
    pub variable: String,
    pub rows: Vec<(String, FreqRow)>,
    pub missing: u64,
    pub design: DesignInfo,
}

pub fn cs_freq(
    data: &Dataset,
    var: &str,
    spec: &SurveySpec,
    confidence: f64,
) -> Result<CsFreq, SurveyError> {
    let c = data.column(var).ok_or_else(|| SurveyError::NoSuchVariable(var.into()))?;
    let b = build(data, spec)?;
    let (labels, cat) = levels(c, &b.rows);
    let all = vec![true; b.rows.len()];
    let rows = freq(&cat, labels.len(), &all, &b.design(), confidence);
    Ok(CsFreq {
        variable: c.name.clone(),
        missing: cat.iter().filter(|x| x.is_none()).count() as u64,
        rows: labels.into_iter().zip(rows).collect(),
        design: info(spec, &b, confidence),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct CsTables {
    pub exposure: String,
    pub outcome: String,
    pub outcome_levels: Vec<String>,
    /// For each exposure level: its outcome distribution (row percents);
    /// last, "Total".
    pub rows: Vec<(String, Vec<FreqRow>)>,
    /// With two levels each: OR, RR, RD (exposure's first level = exposed,
    /// outcome's first = ill; Yes first, as TABLES).
    pub two_by_two: Option<TwoByTwoSurvey>,
    pub missing: u64,
    pub design: DesignInfo,
}

pub fn cs_tables(
    data: &Dataset,
    exposure: &str,
    outcome: &str,
    spec: &SurveySpec,
    confidence: f64,
) -> Result<CsTables, SurveyError> {
    let ec = data.column(exposure).ok_or_else(|| SurveyError::NoSuchVariable(exposure.into()))?;
    let oc = data.column(outcome).ok_or_else(|| SurveyError::NoSuchVariable(outcome.into()))?;
    let b = build(data, spec)?;
    let d = b.design();
    let (elabels, ex) = levels(ec, &b.rows);
    let (olabels, out) = levels(oc, &b.rows);
    let both: Vec<bool> = (0..b.rows.len()).map(|r| ex[r].is_some() && out[r].is_some()).collect();
    let mut rows: Vec<(String, Vec<FreqRow>)> = elabels
        .iter()
        .enumerate()
        .map(|(k, l)| {
            let dom: Vec<bool> = (0..b.rows.len()).map(|r| both[r] && ex[r] == Some(k)).collect();
            (l.clone(), freq(&out, olabels.len(), &dom, &d, confidence))
        })
        .collect();
    rows.push(("Total".into(), freq(&out, olabels.len(), &both, &d, confidence)));
    let two_by_two = (elabels.len() == 2 && olabels.len() == 2).then(|| {
        let e: Vec<Option<bool>> = ex
            .iter()
            .zip(&both)
            .map(|(x, ok)| if *ok { x.map(|k| k == 0) } else { None })
            .collect();
        let o: Vec<Option<bool>> = out
            .iter()
            .zip(&both)
            .map(|(x, ok)| if *ok { x.map(|k| k == 0) } else { None })
            .collect();
        two_by_two(&e, &o, &d, confidence)
    });
    Ok(CsTables {
        exposure: ec.name.clone(),
        outcome: oc.name.clone(),
        outcome_levels: olabels,
        rows,
        two_by_two,
        missing: both.iter().filter(|x| !**x).count() as u64,
        design: info(spec, &b, confidence),
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeansRow {
    pub label: String,
    pub count: usize,
    pub mean: Estimate,
    pub min: f64,
    pub max: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CsMeans {
    pub variable: String,
    pub by: Option<String>,
    /// One row per group (and "Total" with groups), or a single row.
    pub rows: Vec<MeansRow>,
    /// First group minus second, with exactly two groups.
    pub difference: Option<Estimate>,
    pub missing: u64,
    pub design: DesignInfo,
}

pub fn cs_means(
    data: &Dataset,
    var: &str,
    by: Option<&str>,
    spec: &SurveySpec,
    confidence: f64,
) -> Result<CsMeans, SurveyError> {
    let c = data.column(var).ok_or_else(|| SurveyError::NoSuchVariable(var.into()))?;
    let ColumnData::Number(v) = &c.data else {
        return Err(SurveyError::NotNumeric(c.name.clone()));
    };
    let b = build(data, spec)?;
    let d = b.design();
    let y: Vec<f64> = b.rows.iter().map(|&i| v[i].unwrap_or(0.0)).collect();
    let has_y: Vec<bool> = b.rows.iter().map(|&i| v[i].is_some()).collect();
    let row = |label: String, dom: &[bool]| -> Option<MeansRow> {
        let vals: Vec<f64> = (0..y.len()).filter(|&r| dom[r]).map(|r| y[r]).collect();
        Some(MeansRow {
            label,
            count: vals.len(),
            mean: mean(&y, dom, &d, confidence)?,
            min: vals.iter().copied().fold(f64::INFINITY, f64::min),
            max: vals.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        })
    };
    let (rows, difference, missing) = match by {
        None => (
            row(c.name.clone(), &has_y).into_iter().collect(),
            None,
            has_y.iter().filter(|x| !**x).count() as u64,
        ),
        Some(bn) => {
            let bc = data.column(bn).ok_or_else(|| SurveyError::NoSuchVariable(bn.into()))?;
            let (labels, g) = levels(bc, &b.rows);
            let ok: Vec<bool> = (0..y.len()).map(|r| has_y[r] && g[r].is_some()).collect();
            let doms: Vec<Vec<bool>> = (0..labels.len())
                .map(|k| (0..y.len()).map(|r| ok[r] && g[r] == Some(k)).collect())
                .collect();
            let mut rows: Vec<MeansRow> =
                labels.iter().zip(&doms).filter_map(|(l, dom)| row(l.clone(), dom)).collect();
            rows.extend(row("Total".into(), &ok));
            let diff = if doms.len() == 2 {
                mean_difference(&y, &doms[0], &doms[1], &d, confidence)
            } else {
                None
            };
            (rows, diff, ok.iter().filter(|x| !**x).count() as u64)
        }
    };
    if rows.is_empty() {
        return Err(SurveyError::NoData);
    }
    Ok(CsMeans {
        variable: c.name.clone(),
        by: by.map(str::to_string),
        rows,
        difference,
        missing,
        design: info(spec, &b, confidence),
    })
}
