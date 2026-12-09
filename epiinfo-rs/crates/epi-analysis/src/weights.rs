//! WEIGHTVAR without PSUVAR: frequency weights. A record with weight 3
//! counts as three identical records — what R's `weights=` means for glm,
//! lm, survfit and coxph.
//!
//! FREQ, TABLES, MEANS and KMSURVIVAL repeat each record by its weight, so
//! every statistic (exact limits and tests included) is that of the
//! repeated data; this needs whole-number weights. LOGISTIC, REGRESS and
//! COXPH take weights in their likelihood instead (any positive weight).
//! Records with a missing or zero weight are left out; negative weights are
//! refused. For survey sampling weights, use PSUVAR= (complex samples).

use epi_data::{ColumnData, Dataset};

/// Above this many repeated records, the weights are not frequencies.
pub const MAX_RECORDS: f64 = 2_000_000.0;

#[derive(Debug, Clone, PartialEq)]
pub enum WeightError {
    NoSuchVariable(String),
    NotNumeric(String),
    Negative(String, f64),
    NotWhole(String, f64),
    TooMany(String, f64),
}

impl std::fmt::Display for WeightError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WeightError::NoSuchVariable(v) => write!(f, "there is no variable called \"{v}\""),
            WeightError::NotNumeric(v) => write!(f, "the weight \"{v}\" must be a number"),
            WeightError::Negative(v, x) => write!(f, "the weight \"{v}\" has a negative value ({x})"),
            WeightError::NotWhole(v, x) => write!(
                f,
                "WEIGHTVAR here counts records, so \"{v}\" must be whole numbers (found {x}); for survey sampling weights add PSUVAR= (complex sample)"
            ),
            WeightError::TooMany(v, n) => write!(
                f,
                "the weights in \"{v}\" add up to {n:.0} records, too many to count one by one; for survey sampling weights add PSUVAR= (complex sample)"
            ),
        }
    }
}

impl std::error::Error for WeightError {}

/// The weights (None = left out): missing or 0 → None.
pub fn weights(data: &Dataset, var: &str) -> Result<Vec<Option<f64>>, WeightError> {
    let c = data.column(var).ok_or_else(|| WeightError::NoSuchVariable(var.into()))?;
    let ColumnData::Number(v) = &c.data else {
        return Err(WeightError::NotNumeric(c.name.clone()));
    };
    v.iter()
        .map(|w| match w {
            Some(x) if *x < 0.0 => Err(WeightError::Negative(c.name.clone(), *x)),
            Some(x) if *x > 0.0 => Ok(Some(*x)),
            _ => Ok(None),
        })
        .collect()
}

/// The dataset with each record repeated by its (whole-number) weight.
pub fn expand(data: &Dataset, var: &str) -> Result<Dataset, WeightError> {
    let w = weights(data, var)?;
    let name = data.column(var).map(|c| c.name.clone()).unwrap_or_default();
    if let Some(x) = w.iter().flatten().find(|x| (*x - x.round()).abs() > 1e-9) {
        return Err(WeightError::NotWhole(name, *x));
    }
    let total: f64 = w.iter().flatten().sum();
    if total > MAX_RECORDS {
        return Err(WeightError::TooMany(name, total));
    }
    let mut rows = Vec::with_capacity(total as usize);
    for (i, x) in w.iter().enumerate() {
        if let Some(x) = x {
            rows.extend(std::iter::repeat_n(i, x.round() as usize));
        }
    }
    Ok(data.take_rows(&rows))
}
