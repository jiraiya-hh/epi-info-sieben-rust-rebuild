//! Historical month and half-centimetre lookups for saved Epi Info programs.
// generated tables: values such as -0.5236 are data, not rounded π, and
// the table functions are long by nature
#![allow(clippy::approx_constant, clippy::too_many_lines)]
use super::{zscore, Sex};
include!(concat!(env!("OUT_DIR"), "/enter_tables.rs"));

pub fn percentile(z: f64) -> Option<f64> {
    z.is_finite().then(|| {
        ((5000. * libm::erfc(-z / std::f64::consts::SQRT_2)).round_ties_even() / 100.).min(99.99)
    })
}

pub fn score(
    reference: &str,
    metric: &str,
    x: f64,
    key: f64,
    sex: Sex,
) -> Result<Option<f64>, String> {
    let reference = match reference.trim().to_ascii_uppercase().as_str() {
        "WHO 2006" | "WHO CGS" | "WHO GROWTH STANDARDS" | "WHO CHILD GROWTH STANDARDS" => "WHO2006",
        "WHO 2007" | "WHO GROWTH REFERENCE" => "WHO2007",
        "CDC 2000" => "CDC",
        "NCHS 1977" | "WHO 1977" | "WHO 1978" | "CDC/WHO 1978" => "WHO1978",
        _ => return Ok(None),
    };
    let metric = match metric.trim().to_ascii_lowercase().as_str() {
        "bodymassindex" | "bmi" => "BMI",
        "headcircumference" | "headcircum" | "head" => "Head",
        "heightage" | "htage" => "HtAge",
        "lengthage" | "lgthage" => "LgthAge",
        "weightage" | "wtage" => "WtAge",
        "weightheight" | "wtht" => "WtHt",
        "weightlength" | "wtlgth" => "WtLgth",
        "ssf" => "SSF",
        "tsf" => "TSF",
        _ => return Ok(None),
    };
    let cdc = reference == "CDC";
    let size = matches!(metric, "WtHt" | "WtLgth");
    let (x, key) = if size && cdc { (key, x) } else { (x, key) };
    if !x.is_finite() || x <= 0. || !key.is_finite() || key < 0. {
        return Ok(None);
    }
    let valid = match (reference, metric) {
        ("WHO1978", "HtAge") => (24.0..=119.).contains(&key),
        ("WHO1978", "LgthAge") => key <= 23.,
        ("WHO1978", "WtAge") => key <= 119.,
        ("WHO1978", "WtHt") => (65.0..=137.).contains(&key),
        ("WHO1978", "WtLgth") => (49.0..=100.).contains(&key),
        ("CDC", "WtHt") => (77.0..121.5).contains(&key),
        ("CDC", "WtLgth") => (45.0..=103.5).contains(&key),
        ("CDC", "BMI" | "HtAge") => (24.0..=240.).contains(&key),
        ("CDC", "WtAge") => key <= 240.,
        ("CDC", "LgthAge") => key <= 37.,
        ("CDC", "Head") => key <= 36.,
        ("WHO2006", "WtHt") => (65.0..=120.).contains(&key),
        ("WHO2006", "WtLgth") => (45.0..=110.).contains(&key),
        ("WHO2006", "LgthAge") => key < 24.,
        ("WHO2006", "SSF" | "TSF") => (3.0..=60.).contains(&key),
        ("WHO2006", _) => key <= 60.,
        ("WHO2007", "BMI" | "HtAge") => (61.0..=228.).contains(&key),
        ("WHO2007", "WtAge") => (61.0..=120.).contains(&key),
        _ => false,
    };
    if !valid {
        return Ok(None);
    }
    if reference == "WHO1978" {
        let rows = nchs_rows(&format!("WHO1978{metric}")).ok_or("Missing NCHS table")?;
        return Ok(nchs_z(rows, sex, key, x));
    }
    if cdc && metric == "WtLgth" {
        return match super::cdc::at(super::cdc::CdcSeries::WeightForLength, sex, key, x) {
            Ok(s) => Ok(Some(s.z)),
            Err(super::Missing::Table) => Err(super::Missing::Table.message().into()),
            Err(_) => Ok(None),
        };
    }
    let metric = if reference == "WHO2006" && metric == "LgthAge" {
        "HtAge"
    } else {
        metric
    };
    let rows =
        historical_rows(&format!("{reference}{metric}")).ok_or("Missing Epi Info growth table")?;
    let gender = match sex {
        Sex::Boy => 1.,
        Sex::Girl => 2.,
    };
    let lookup = |k: f64| {
        rows.iter()
            .find(|r| r[0] == gender && r[1] == k)
            .map(|r| [r[2], r[3], r[4]])
    };
    let params = if let Some(row) = lookup(key) {
        row
    } else {
        let step = if !cdc && size { 0.5 } else { 1. };
        let lower = if cdc {
            (key - 0.5).floor() + 0.5
        } else {
            (key / step).floor() * step
        };
        let upper = lower + step;
        let lower = lower.max(0.);
        let (Some(lo), Some(hi)) = (lookup(lower), lookup(upper)) else {
            return Ok(None);
        };
        let f = (key - lower) / (upper - lower);
        std::array::from_fn(|i| lo[i] + f * (hi[i] - lo[i]))
    };
    Ok(Some(zscore(x, params, !cdc)).filter(|z| z.is_finite()))
}

fn nchs_z(rows: &[[f64; 9]], sex: Sex, key: f64, x: f64) -> Option<f64> {
    let gender = match sex {
        Sex::Boy => 1.,
        Sex::Girl => 2.,
    };
    let lookup = |k| {
        let r = rows.iter().find(|r| r[0] == gender && r[1] == k)?;
        let m = r[5];
        let lower = ((m - r[2]) / 1.65 + (m - r[3]) / 1.28 + (m - r[4]) / 0.67) / 3.;
        let upper = ((r[8] - m) / 1.65 + (r[7] - m) / 1.28 + (r[6] - m) / 0.67) / 3.;
        Some([m, lower, upper])
    };
    let lo = lookup(key.floor())?;
    let hi = lookup(key.ceil())?;
    let f = key.fract();
    let [median, lower, upper] = std::array::from_fn(|i| lo[i] * (1. - f) + hi[i] * f);
    let z = (x - median) / if x < median { lower } else { upper };
    z.is_finite().then_some(z)
}

pub(super) fn nchs_percentiles(metric: &str, sex: Sex) -> Option<Vec<[f64; 4]>> {
    let gender = match sex { Sex::Boy => 1., Sex::Girl => 2. };
    Some(nchs_rows(&format!("WHO1978{metric}"))?.iter()
        .filter(|r| r[0] == gender)
        .map(|r| [r[1], r[2], r[5], r[8]])
        .collect())
}
