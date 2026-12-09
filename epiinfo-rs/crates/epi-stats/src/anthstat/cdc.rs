//! CDC/NCHS 2000 original LMS and modified-z plausibility flags.
use super::{lms, zscore, Missing, Score, Sex, Table};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, sync::OnceLock};

#[derive(Clone, Copy, Debug)]
pub enum CdcSeries {
    InfantWeight,
    Length,
    Head,
    WeightForLength,
    ChildWeight,
    Stature,
    Bmi,
    WeightForStature,
}

impl CdcSeries {
    fn filename(self) -> &'static str {
        match self {
            Self::InfantWeight => "wtageinf.csv",
            Self::Length => "lenageinf.csv",
            Self::Head => "hcageinf.csv",
            Self::WeightForLength => "wtleninf.csv",
            Self::ChildWeight => "wtage.csv",
            Self::Stature => "statage.csv",
            Self::Bmi => "bmiagerev.csv",
            Self::WeightForStature => "wtstat.csv",
        }
    }
    fn limits(self) -> (f64, f64) {
        match self {
            Self::InfantWeight | Self::ChildWeight => (-5., 8.),
            Self::Length | Self::Stature => (-5., 4.),
            Self::Head => (-5., 5.),
            _ => (-4., 8.),
        }
    }
}

const FILES: &[(&str, &str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/cdc2000.rs"));
type Reference = HashMap<&'static str, [Table; 2]>;
fn load() -> Option<Reference> {
    let mut tables = Reference::new();
    for &(name, hash, data) in FILES {
        if format!("{:x}", Sha256::digest(data)) != hash {
            return None;
        }
        let mut rows = [Vec::new(), Vec::new()];
        for line in std::str::from_utf8(data).ok()?.lines().skip(1) {
            let mut fields = line.split(',');
            let sex = match fields.next()? {
                "1" => 0,
                "2" => 1,
                "Sex" => continue,
                _ => return None,
            };
            let mut next = || fields.next()?.parse::<f64>().ok();
            rows[sex].push([next()?, next()?, next()?, next()?]);
        }
        tables.insert(name, rows);
    }
    Some(tables)
}

pub(super) fn rows(series: CdcSeries, sex: Sex) -> Result<&'static Table, Missing> {
    static REF: OnceLock<Option<Reference>> = OnceLock::new();
    let tables = REF.get_or_init(load).as_ref().ok_or(Missing::Table)?;
    Ok(&tables.get(series.filename()).ok_or(Missing::Table)?[match sex {
        Sex::Boy => 0,
        Sex::Girl => 1,
    }])
}

/// Score a published row, or interpolate LMS at a fractional table coordinate.
/// Age series use months. Weight-by-size series use centimetres.
pub fn at(series: CdcSeries, sex: Sex, key: f64, measurement: f64) -> Result<Score, Missing> {
    let rows = rows(series, sex)?;
    if !key.is_finite() {
        return Err(Missing::OutsideReference);
    }
    if !(measurement.is_finite() && measurement > 0.) {
        return Err(Missing::Measurement);
    }
    let params = lms(rows, key).ok_or(Missing::OutsideReference)?;
    let [l, m, s] = params;
    let z = zscore(measurement, params, false);
    let side = if measurement < m { -2. } else { 2. };
    let edge = if l == 0. { m * (s * side).exp() } else { m * (1. + l * s * side).powf(1. / l) };
    let modified = 2. * (measurement - m) / (edge - m).abs();
    let (low, high) = series.limits();
    Ok(Score {
        z,
        percentile: 50. * libm::erfc(-z / std::f64::consts::SQRT_2),
        flagged: modified < low || modified > high,
        adjusted_cm: None,
    })
}

/// CDC's completed-month convention uses the midpoint of each monthly bin.
pub fn completed_month(
    series: CdcSeries,
    sex: Sex,
    months: f64,
    measurement: f64,
) -> Result<Score, Missing> {
    if matches!(series, CdcSeries::WeightForLength | CdcSeries::WeightForStature) {
        return Err(Missing::OutsideReference);
    }
    if !(0.0..=240.).contains(&months) {
        return Err(Missing::OutsideReference);
    }
    let key = if months == 0. || months == 240. { months } else { months.floor() + 0.5 };
    at(series, sex, key, measurement)
}
