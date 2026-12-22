//! WRITE round trips: a dataset with every kind of column written to CSV
//! and to SQLite and read back unchanged; APPEND, REPLACE and the refusal
//! to overwrite.

use epi_data::write::{write_csv, write_sqlite, WriteMode};
use epi_data::{Column, ColumnData, Dataset, Date, DateTime};
use std::path::PathBuf;

fn sample() -> Dataset {
	let d = |y, m, dd| Date::from_ymd(y, m, dd);
	Dataset {
		columns: vec![
			Column::new("AGE", ColumnData::Number(vec![Some(34.0), Some(7.25), None])),
			Column::new(
				"NAME",
				ColumnData::Text(vec![
					Some("Smith, \"Jo\"".into()),
					Some("မောင်မောင်".into()),
					None,
				]),
			),
			Column::new("ILL", ColumnData::YesNo(vec![Some(true), Some(false), None])),
			Column::new(
				"ONSET",
				ColumnData::Date(vec![d(1940, 4, 18), None, d(2026, 11, 30)]),
			),
			Column::new(
				"SUPPER",
				ColumnData::DateTime(vec![
					DateTime::new(d(1940, 4, 18).unwrap(), 19, 30, 0),
					None,
					DateTime::new(d(1940, 4, 18).unwrap(), 22, 0, 0),
				]),
			),
		],
	}
}

fn tmp(name: &str) -> PathBuf {
	let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("write-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let p = dir.join(name);
	let _ = std::fs::remove_file(&p);
	p
}

#[test]
fn csv_round_trip() {
	let p = tmp("round.csv");
	assert_eq!(write_csv(&p, &sample(), WriteMode::New).unwrap(), 3);
	let back = epi_data::open(&p, None).unwrap();
	assert_eq!(back, sample());
}

#[test]
fn sqlite_round_trip() {
	let p = tmp("round.db");
	write_sqlite(&p, "Cases", &sample(), WriteMode::New).unwrap();
	let back = epi_data::open(&p, Some("Cases")).unwrap();
	assert_eq!(back, sample());
}

#[test]
fn append_replace_and_refuse() {
	for sqlite in [false, true] {
		let p = tmp(if sqlite { "modes.db" } else { "modes.csv" });
		let w = |mode| {
			if sqlite {
				write_sqlite(&p, "T", &sample(), mode)
			} else {
				write_csv(&p, &sample(), mode)
			}
		};
		let read = || epi_data::open(&p, sqlite.then_some("T")).unwrap();
		w(WriteMode::New).unwrap();
		let e = w(WriteMode::New).unwrap_err().to_string();
		assert!(e.contains("already exists") && e.contains("REPLACE"), "{e}");
		w(WriteMode::Append).unwrap();
		assert_eq!(read().rows(), 6);
		w(WriteMode::Replace).unwrap();
		assert_eq!(read().rows(), 3);
		// APPEND with a column the target lacks: refused, nothing dropped
		let mut more = sample();
		more.columns.push(Column::new("EXTRA", ColumnData::Number(vec![Some(1.0); 3])));
		let e = if sqlite {
			write_sqlite(&p, "T", &more, WriteMode::Append)
		} else {
			write_csv(&p, &more, WriteMode::Append)
		}
		.unwrap_err()
		.to_string();
		assert!(e.contains("EXTRA"), "{e}");
		// APPEND with fewer columns: the rest stay empty
		let fewer = Dataset { columns: sample().columns[..1].to_vec() };
		if sqlite {
			write_sqlite(&p, "T", &fewer, WriteMode::Append)
		} else {
			write_csv(&p, &fewer, WriteMode::Append)
		}
		.unwrap();
		let back = read();
		assert_eq!(back.rows(), 6);
		assert!(back.column("NAME").unwrap().data.is_missing(4));
	}
}

/// Dates go to Excel as dates, and come back as the same dates.
#[test]
fn excel_dates_are_dates() {
	use epi_data::{Column, ColumnData, Dataset, Date, DateTime};
	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("dates.xlsx");
	let day = |s: &str| Date::parse(s);
	let data = Dataset {
		columns: vec![
			Column::new("Onset", ColumnData::Date(vec![day("2026-05-02"), None])),
			Column::new(
				"Seen",
				ColumnData::DateTime(vec![
					DateTime::parse("2026-05-02 14:30:05"),
					None,
				]),
			),
			Column::new("Age", ColumnData::Number(vec![Some(4.0), Some(5.0)])),
		],
	};
	epi_data::write::write_xlsx(&path, None, &data, epi_data::write::WriteMode::Replace)
		.unwrap();
	epi_data::write::write_xlsx(&path, None, &data, epi_data::write::WriteMode::Append)
		.unwrap();
	let back = epi_data::excel::read_sheet(&path, None).unwrap();
	assert_eq!(back.rows(), 4);
	for row in [0, 2] {
		assert_eq!(
			back.column("Onset").unwrap().data.display(row).as_deref(),
			Some("2026-05-02")
		);
		assert_eq!(
			back.column("Seen").unwrap().data.display(row).as_deref(),
			Some("2026-05-02 14:30:05")
		);
	}
	assert!(matches!(back.column("Onset").unwrap().data, ColumnData::Date(_)));
}
