//! Child growth measurements (Epi Info 7 AnthStat/NutriDataCalc.cs).
pub mod cdc;
pub mod enter;
use calamine::{DataType, Reader, Xlsx};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, io::Cursor, sync::OnceLock};

#[derive(Debug, Clone, Copy)]
pub enum Sex {
    Boy,
    Girl,
}
#[derive(Debug, Clone, Copy)]
pub enum Position {
    Recumbent,
    Standing,
}
#[derive(Debug, Clone, Copy)]
pub enum Indicator {
    WeightForAge,
    HeightForAge,
    WeightForSize,
    BmiForAge,
    HeadForAge,
    ArmForAge,
    TricepsForAge,
    SubscapularForAge,
}
#[derive(Default, Clone, Copy)]
pub struct Visit {
    pub sex: Option<Sex>,
    pub age_days: Option<f64>,
    pub kg: Option<f64>,
    pub head_cm: Option<f64>,
    pub arm_cm: Option<f64>,
    pub triceps_mm: Option<f64>,
    pub subscapular_mm: Option<f64>,
    pub cm: Option<f64>,
    pub position: Option<Position>,
    pub oedema: bool,
}
#[derive(Debug, PartialEq)]
pub enum Missing {
    UseWho2006,
    Sex,
    Age,
    Measurement,
    OutsideReference,
    Oedema,
    Table,
}
#[derive(Debug)]
pub struct Score {
    pub z: f64,
    pub percentile: f64,
    pub flagged: bool,
    pub adjusted_cm: Option<f64>,
}

type Table = Vec<[f64; 4]>;
type Tables = HashMap<&'static str, Table>;
const FILES: &[(&str, &str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/who2006.rs"));

fn load(files: &'static [(&str, &str, &[u8])]) -> Option<Tables> {
    let mut tables = Tables::new();
    for &(name, hash, bytes) in files {
        if format!("{:x}", Sha256::digest(bytes)) != hash {
            return None;
        }
        let mut book = Xlsx::new(Cursor::new(bytes)).ok()?;
        let sheet = book.worksheet_range_at(0)?.ok()?;
        let mut rows = Vec::new();
        for row in sheet.rows().skip(1) {
            rows.push([
                row.first()?.as_f64()?,
                row.get(1)?.as_f64()?,
                row.get(2)?.as_f64()?,
                row.get(3)?.as_f64()?,
            ]);
        }
        tables.insert(name.split("-z").next()?, rows);
    }
    Some(tables)
}

fn lms(rows: &Table, key: f64) -> Option<[f64; 3]> {
    let i = rows.partition_point(|r| r[0] < key);
    let &[x, l, m, s] = rows.get(i)?;
    if x == key {
        return Some([l, m, s]);
    }
    let prev = rows.get(i.checked_sub(1)?)?;
    let f = (key - prev[0]) / (x - prev[0]);
    Some([prev[1] + f * (l - prev[1]), prev[2] + f * (m - prev[2]), prev[3] + f * (s - prev[3])])
}

fn zscore(x: f64, [l, m, s]: [f64; 3], restricted: bool) -> f64 {
    let log_ratio = (x / m).ln();
    let z = if l == 0. { log_ratio / s } else { (l * log_ratio).exp_m1() / (l * s) };
    if !restricted || z.abs() <= 3. {
        return z;
    }
    let at = |k: f64| {
        if l == 0. {
            m * (s * k).exp()
        } else {
            m * (1. + l * s * k).powf(1. / l)
        }
    };
    let side = z.signum();
    let edge = at(3. * side);
    3. * side + (x - edge) / (edge - at(2. * side)).abs()
}

pub fn who2006(v: Visit, indicator: Indicator) -> Result<Score, Missing> {
    if v.age_days.is_some_and(|a| a >= 60. * 30.4375) {
        return Err(Missing::OutsideReference);
    }
    who2006_published(v, indicator)
}

/// Expanded national health-card tables include the final completed month.
pub fn who2006_published(v: Visit, indicator: Indicator) -> Result<Score, Missing> {
    let tables = who2006_tables()?;
    let sex = match v.sex.ok_or(Missing::Sex)? {
        Sex::Boy => "boys",
        Sex::Girl => "girls",
    };
    let age = v.age_days.ok_or(Missing::Age)?;
    if age < 0. || !(0.0..=1856.).contains(&age.round()) {
        return Err(Missing::OutsideReference);
    }
    let day = age.round();
    let adjusted_cm = v.cm.filter(|x| x.is_finite() && *x > 0.).map(|x| match v.position {
        Some(Position::Standing) if age >= 9. * 30.4375 && day < 731. => x + 0.7,
        Some(Position::Recumbent) if day >= 731. => x - 0.7,
        _ => x,
    });
    if v.oedema
        && matches!(
            indicator,
            Indicator::WeightForAge | Indicator::WeightForSize | Indicator::BmiForAge
        )
    {
        return Err(Missing::Oedema);
    }
    let (series, key, x, low, high, restricted) = match indicator {
        Indicator::BmiForAge => (
            "bfa",
            day,
            v.kg.zip(adjusted_cm).map(|(kg, cm)| kg / (cm / 100.).powi(2)),
            -5.,
            5.,
            true,
        ),
        Indicator::HeadForAge => ("hcfa", day, v.head_cm, -5., 5., false),
        Indicator::ArmForAge => ("acfa", day, v.arm_cm, -5., 5., true),
        Indicator::TricepsForAge => ("tsfa", day, v.triceps_mm, -5., 5., true),
        Indicator::SubscapularForAge => ("ssfa", day, v.subscapular_mm, -5., 5., true),
        Indicator::WeightForAge => ("wfa", day, v.kg, -6., 5., true),
        Indicator::HeightForAge => ("lhfa", day, adjusted_cm, -6., 6., false),
        Indicator::WeightForSize => (
            if day < 731. { "wfl" } else { "wfh" },
            adjusted_cm.ok_or(Missing::Measurement)?,
            v.kg,
            -5.,
            5.,
            true,
        ),
    };
    let x = x.filter(|x| x.is_finite() && *x > 0.).ok_or(Missing::Measurement)?;
    let rows = tables.get(format!("{series}-{sex}").as_str()).ok_or(Missing::Table)?;
    let z = zscore(x, lms(rows, key).ok_or(Missing::OutsideReference)?, restricted);
    let rounded = (z * 100.).round_ties_even() / 100.;
    Ok(Score {
        z,
        percentile: 50. * libm::erfc(-z / std::f64::consts::SQRT_2),
        flagged: rounded < low || rounded > high,
        adjusted_cm,
    })
}

impl Missing {
    pub fn message(&self) -> &'static str {
        match self {
            Self::UseWho2006 => {
                "WHO 2007 starts at 61 months. Use WHO 2006 for children up to five years."
            }
            Self::Sex => "Select a sex.",
            Self::Age => "Enter the age.",
            Self::Measurement => "Enter a positive measurement.",
            Self::OutsideReference => "Outside this reference table.",
            Self::Oedema => "Oedema prevents a weight-based assessment.",
            Self::Table => "The growth reference table is missing or damaged.",
        }
    }
}

pub fn who2007(
    sex: Sex,
    months: f64,
    indicator: Indicator,
    value: f64,
    oedema: bool,
) -> Result<Score, Missing> {
    let tables = who2007_tables()?;
    if months >= 0. && months < 61. {
        return Err(Missing::UseWho2006);
    }
    let (series, last, lo, hi, restricted) = match indicator {
        Indicator::HeightForAge => ("hfa", 228., -6., 6., false),
        Indicator::WeightForAge => ("wfa", 120., -6., 5., true),
        Indicator::BmiForAge => ("bmi", 228., -5., 5., true),
        _ => return Err(Missing::OutsideReference),
    };
    if !(61.0..last + 1.).contains(&months) {
        return Err(Missing::OutsideReference);
    }
    if restricted && oedema {
        return Err(Missing::Oedema);
    }
    if !value.is_finite() || value <= 0. {
        return Err(Missing::Measurement);
    }
    let sex = match sex {
        Sex::Boy => "boys",
        Sex::Girl => "girls",
    };
    let rows = tables.get(format!("{series}-{sex}").as_str()).ok_or(Missing::Table)?;
    // The final completed month has constant LMS in the WHO software reference.
    let z =
        zscore(value, lms(rows, months.min(last)).ok_or(Missing::OutsideReference)?, restricted);
    let rounded = (z * 100.).round_ties_even() / 100.;
    Ok(Score {
        z,
        percentile: 50. * libm::erfc(-z / std::f64::consts::SQRT_2),
        flagged: rounded < lo || rounded > hi,
        adjusted_cm: None,
    })
}

pub mod curves;

fn who2006_tables() -> Result<&'static Tables, Missing> {
    static TABLES: OnceLock<Option<Tables>> = OnceLock::new();
    TABLES.get_or_init(|| load(FILES)).as_ref().ok_or(Missing::Table)
}

fn who2007_tables() -> Result<&'static Tables, Missing> {
    const FILES: &[(&str, &str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/who2007.rs"));
    static TABLES: OnceLock<Option<Tables>> = OnceLock::new();
    TABLES.get_or_init(|| load(FILES)).as_ref().ok_or(Missing::Table)
}
