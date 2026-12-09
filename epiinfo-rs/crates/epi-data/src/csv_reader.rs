//! Read a CSV file (with a header row) into a [`Dataset`].
//!
//! Each column's kind is detected from its non-missing values, in this order:
//! yes/no (only Yes/No/True/False/Y/N, any case), number, date-time (dates
//! with a time of day), date, otherwise text. 1/0 columns stay numbers. Missing: an empty cell, `NA`, `.` or `(.)`.

use crate::{Column, ColumnData, DataError, Dataset, Date, DateTime};
use std::io::Read;
use std::path::Path;

pub fn read_csv_path(path: &Path) -> Result<Dataset, DataError> {
    read_csv(std::fs::File::open(path)?)
}

pub fn read_csv(reader: impl Read) -> Result<Dataset, DataError> {
    let mut rdr =
        csv::ReaderBuilder::new().flexible(false).trim(csv::Trim::All).from_reader(reader);
    let headers: Vec<String> = rdr
        .headers()
        .map_err(|e| DataError::Csv(e.to_string()))?
        .iter()
        .map(str::to_string)
        .collect();
    if headers.is_empty() {
        return Err(DataError::Format("the file has no header row".into()));
    }
    // Keep each raw column in a contiguous buffer until its type is known.
    let mut raw = vec![csv::StringRecord::new(); headers.len()];
    let mut row = csv::StringRecord::new();
    while rdr.read_record(&mut row).map_err(|e| DataError::Csv(e.to_string()))? {
        for (col, cell) in raw.iter_mut().zip(row.iter()) {
            col.push_field(if is_missing(cell) { "" } else { cell });
        }
    }
    let columns = headers
        .into_iter()
        .zip(raw)
        .enumerate()
        .map(|(i, (name, col))| {
            let values = col.iter().map(|s| (!s.is_empty()).then_some(s));
            let data = infer_typed(values.clone()).unwrap_or_else(|| {
                ColumnData::Text(values.map(|v| v.map(str::to_owned)).collect())
            });
            Column::new(unique_name(&name, i), data)
        })
        .collect();
    Ok(Dataset { columns })
}

fn unique_name(name: &str, i: usize) -> String {
    if name.is_empty() {
        format!("Column{}", i + 1)
    } else {
        name.to_string()
    }
}

fn is_missing(s: &str) -> bool {
    matches!(s, "" | "NA" | "." | "(.)")
}

fn yes_no(s: &str) -> Option<bool> {
    match s.to_ascii_lowercase().as_str() {
        "yes" | "true" | "y" => Some(true),
        "no" | "false" | "n" => Some(false),
        _ => None,
    }
}

/// Pick the column's kind from its values.
pub fn infer(values: Vec<Option<String>>) -> ColumnData {
    let typed = infer_typed(values.iter().map(Option::as_deref));
    typed.unwrap_or(ColumnData::Text(values))
}

fn infer_typed<'a>(values: impl Iterator<Item = Option<&'a str>> + Clone) -> Option<ColumnData> {
    let present = || values.clone().flatten();
    present().next()?;
    if present().all(|s| yes_no(s).is_some()) {
        return Some(ColumnData::YesNo(values.map(|v| v.and_then(yes_no)).collect()));
    }
    // Preserve the original spelling of IDs such as 007.
    let number = |s: &str| {
        let digits = s.trim().trim_start_matches(['-', '+']).as_bytes();
        if digits.first() == Some(&b'0') && digits.get(1).is_some_and(u8::is_ascii_digit) {
            return None;
        }
        s.parse::<f64>().ok().filter(|v| v.is_finite())
    };
    let numbers: Option<Vec<_>> = values
        .clone()
        .map(|v| match v {
            None => Some(None),
            Some(s) => number(s).map(Some),
        })
        .collect();
    if let Some(numbers) = numbers {
        return Some(ColumnData::Number(numbers));
    }
    if present().all(|v| DateTime::parse(v).is_some()) && present().any(DateTime::has_time) {
        return Some(ColumnData::DateTime(values.map(|v| v.and_then(DateTime::parse)).collect()));
    }
    if present().all(|v| Date::parse(v).is_some()) {
        return Some(ColumnData::Date(values.map(|v| v.and_then(Date::parse)).collect()));
    }
    None
}
