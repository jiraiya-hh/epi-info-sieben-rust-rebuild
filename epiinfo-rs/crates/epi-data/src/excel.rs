//! Read spreadsheets (.xlsx, .xls, .xlsb, .ods) with calamine.
//!
//! The first row of a sheet gives the column names. Each column's kind comes
//! from its cells: all booleans → yes/no, all numbers → number, all dates →
//! date; anything mixed is read as text and then detected as for CSV (so a
//! column typed "Yes"/"No" still becomes yes/no). Empty and error cells are
//! missing.

use crate::csv_reader::infer;
use crate::{Column, ColumnData, DataError, Dataset, Date, DateTime};
use calamine::{open_workbook_auto, Data, Reader};
use std::path::Path;

/// Excel's day 0 is 1899-12-30, so 1970-01-01 is day 25,569.
const EXCEL_EPOCH_OFFSET: f64 = 25_569.0;

fn err(e: impl std::fmt::Display) -> DataError {
    DataError::Format(format!("spreadsheet: {e}"))
}

pub fn sheet_names(path: &Path) -> Result<Vec<String>, DataError> {
    Ok(open_workbook_auto(path).map_err(err)?.sheet_names())
}

/// Read one sheet (the first if `sheet` is `None`).
pub fn read_sheet(path: &Path, sheet: Option<&str>) -> Result<Dataset, DataError> {
    let mut wb = open_workbook_auto(path).map_err(err)?;
    let name = match sheet {
        Some(s) => wb
            .sheet_names()
            .into_iter()
            .find(|n| n.eq_ignore_ascii_case(s))
            .ok_or_else(|| DataError::Format(format!("no sheet called \"{s}\"")))?,
        None => wb
            .sheet_names()
            .into_iter()
            .next()
            .ok_or_else(|| DataError::Format("the workbook has no sheets".into()))?,
    };
    let range = wb.worksheet_range(&name).map_err(err)?;
    let mut rows = range.rows();
    let Some(header) = rows.next() else { return Ok(Dataset::default()) };

    // Keep the workbook's cells in place. Convert one column at a time.
    let rows: Vec<_> = rows.filter(|row| row.iter().any(|c| !matches!(c, Data::Empty))).collect();
    let mut columns = Vec::new();
    for (j, h) in header.iter().enumerate() {
        let col = || rows.iter().map(|row| &row[j]);
        let name = match h {
            Data::Empty => {
                if col().all(|c| matches!(c, Data::Empty)) {
                    continue;
                }
                format!("Column{}", j + 1)
            }
            other => cell_text(other).unwrap_or_else(|| format!("Column{}", j + 1)),
        };
        columns.push(Column::new(name, column(col())));
    }
    Ok(Dataset { columns })
}

fn cell_text(c: &Data) -> Option<String> {
    match c {
        Data::Empty | Data::Error(_) => None,
        Data::String(s) if s.trim().is_empty() => None,
        Data::String(s) => Some(s.trim().to_string()),
        Data::Int(i) => Some(i.to_string()),
        Data::Float(x) => Some(if x.fract() == 0.0 && x.abs() < 1e15 {
            (*x as i64).to_string()
        } else {
            x.to_string()
        }),
        Data::Bool(b) => Some(if *b { "Yes" } else { "No" }.into()),
        Data::DateTime(d) if d.as_f64().fract() != 0.0 => {
            Some(excel_datetime(d.as_f64()).to_string())
        }
        Data::DateTime(d) => Some(excel_date(d.as_f64()).to_string()),
        Data::DateTimeIso(s) | Data::DurationIso(s) => Some(s.clone()),
    }
}

fn excel_datetime(serial: f64) -> DateTime {
    DateTime { seconds: ((serial - EXCEL_EPOCH_OFFSET) * 86_400.0).round() as i64 }
}

fn excel_date(serial: f64) -> Date {
    Date { days: (serial - EXCEL_EPOCH_OFFSET).floor() as i32 }
}

fn column<'a>(col: impl Iterator<Item = &'a Data> + Clone) -> ColumnData {
    let present = || {
        col.clone().filter(|c| match c {
            Data::Empty | Data::Error(_) => false,
            Data::String(s) => !s.trim().is_empty(),
            _ => true,
        })
    };
    if present().next().is_some() {
        if present().all(|c| matches!(c, Data::Bool(_))) {
            return ColumnData::YesNo(
                col.clone().map(|c| if let Data::Bool(b) = c { Some(*b) } else { None }).collect(),
            );
        }
        if present().all(|c| matches!(c, Data::Int(_) | Data::Float(_))) {
            return ColumnData::Number(
                col.clone()
                    .map(|c| match c {
                        Data::Int(i) => Some(*i as f64),
                        Data::Float(x) => Some(*x),
                        _ => None,
                    })
                    .collect(),
            );
        }
        if present().all(|c| matches!(c, Data::DateTime(_))) {
            // Any time of day (a fractional serial) makes it a date-time column.
            if present().any(|c| matches!(c, Data::DateTime(d) if d.as_f64().fract() != 0.0)) {
                return ColumnData::DateTime(
                    col.clone()
                        .map(|c| {
                            if let Data::DateTime(d) = c {
                                Some(excel_datetime(d.as_f64()))
                            } else {
                                None
                            }
                        })
                        .collect(),
                );
            }
            return ColumnData::Date(
                col.clone()
                    .map(|c| {
                        if let Data::DateTime(d) = c {
                            Some(excel_date(d.as_f64()))
                        } else {
                            None
                        }
                    })
                    .collect(),
            );
        }
    }
    infer(
        col.clone()
            .map(cell_text)
            .map(|t| t.filter(|s| !matches!(s.as_str(), "NA" | "." | "(.)")))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excel_serials() {
        assert_eq!(excel_date(25_569.0).to_string(), "1970-01-01");
        assert_eq!(excel_date(14_719.0).to_string(), "1940-04-18"); // Oswego supper
        assert_eq!(excel_date(45_000.75).to_string(), "2023-03-15"); // date part
        assert_eq!(excel_datetime(45_000.75).to_string(), "2023-03-15 18:00");
    }
}

/// Literal choices from a heading row and data rows, before Analysis type inference.
pub fn list_rows(path: &Path) -> Result<(Vec<String>, Vec<Vec<String>>), DataError> {
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "csv" {
        let mut reader = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .from_path(path)
            .map_err(|e| DataError::Csv(e.to_string()))?;
        let columns = |r: &csv::StringRecord| r.iter().map(str::to_owned).collect::<Vec<_>>();
        let headers = columns(reader.headers().map_err(|e| DataError::Csv(e.to_string()))?);
        let rows = reader
            .records()
            .map(|r| r.map(|r| columns(&r)).map_err(|e| DataError::Csv(e.to_string())))
            .collect::<Result<_, _>>()?;
        return Ok((headers, rows));
    }
    if !matches!(ext.as_str(), "xlsx" | "ods") {
        return Err(DataError::Format("Choose a CSV, XLSX or ODS file".into()));
    }
    let mut wb = open_workbook_auto(path).map_err(err)?;
    let range = wb.worksheet_range_at(0).ok_or_else(|| err("no sheets"))?.map_err(err)?;
    let mut rows = range
        .rows()
        .map(|r| r.iter().map(|c| cell_text(c).unwrap_or_default()).collect::<Vec<_>>());
    Ok((rows.next().unwrap_or_default(), rows.collect()))
}
