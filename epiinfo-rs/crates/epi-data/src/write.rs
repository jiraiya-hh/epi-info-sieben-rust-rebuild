//! Write a dataset out (Analysis WRITE): a CSV file ("Text") or a table in
//! a SQLite database (Epi Info 7's own format is a database too).
//!
//! Values are written as Epi Info shows them — numbers, "Yes"/"No", dates
//! as YYYY-MM-DD, date-times as YYYY-MM-DD HH:MM:SS, empty when missing —
//! so reading the file back gives the same kinds of columns. Value labels
//! are not stored. REPLACE overwrites; APPEND adds records, matching columns
//! by name (any case); without either, an existing file or table is left
//! alone with an error, as Epi Info does.

use crate::{ColumnData, DataError, Dataset};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteMode {
	/// Fail if the file or table exists.
	New,
	Replace,
	Append,
}

fn io(e: impl std::fmt::Display) -> DataError {
	DataError::Format(e.to_string())
}

/// The record's values as text (None = missing), in column order.
fn row_text(data: &Dataset, i: usize) -> Vec<Option<String>> {
	data.columns.iter().map(|c| c.data.display(i)).collect()
}

/// For APPEND: where each of the existing columns comes from in `data`.
/// Columns of `data` the target lacks are an error (nothing is dropped
/// silently); target columns `data` lacks stay empty.
fn match_columns(existing: &[String], data: &Dataset) -> Result<Vec<Option<usize>>, DataError> {
	let extra: Vec<&str> = data
		.columns
		.iter()
		.filter(|c| !existing.iter().any(|e| e.eq_ignore_ascii_case(&c.name)))
		.map(|c| c.name.as_str())
		.collect();
	if !extra.is_empty() {
		return Err(DataError::Format(format!(
			"cannot APPEND: the target has no column for {}; use REPLACE, or leave them out of the WRITE",
			extra.join(", ")
		)));
	}
	Ok(existing
		.iter()
		.map(|e| data.columns.iter().position(|c| c.name.eq_ignore_ascii_case(e)))
		.collect())
}

/// Write `data` to a CSV file; returns the number of records written.
pub fn write_csv(path: &Path, data: &Dataset, mode: WriteMode) -> Result<usize, DataError> {
	let exists = path.exists();
	if exists && mode == WriteMode::New {
		return Err(DataError::Format(format!(
			"\"{}\" already exists; use WRITE REPLACE or WRITE APPEND",
			path.display()
		)));
	}
	let n = data.rows();
	if exists && mode == WriteMode::Append {
		let header: Vec<String> = csv::Reader::from_path(path)
			.map_err(io)?
			.headers()
			.map_err(io)?
			.iter()
			.map(str::to_string)
			.collect();
		let map = match_columns(&header, data)?;
		let file = std::fs::OpenOptions::new().append(true).open(path).map_err(io)?;
		let mut w = csv::WriterBuilder::new().has_headers(false).from_writer(file);
		for i in 0..n {
			let vals = row_text(data, i);
			w.write_record(
				map.iter().map(|m| {
					m.and_then(|j| vals[j].clone()).unwrap_or_default()
				}),
			)
			.map_err(io)?;
		}
		w.flush().map_err(io)?;
		return Ok(n);
	}
	if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
		std::fs::create_dir_all(dir).map_err(io)?;
	}
	let mut w = csv::Writer::from_path(path).map_err(io)?;
	w.write_record(data.columns.iter().map(|c| c.name.as_str())).map_err(io)?;
	for i in 0..n {
		w.write_record(row_text(data, i).into_iter().map(Option::unwrap_or_default))
			.map_err(io)?;
	}
	w.flush().map_err(io)?;
	Ok(n)
}

fn quote(name: &str) -> String {
	format!("\"{}\"", name.replace('"', "\"\""))
}

/// Write `data` as table `table` of a SQLite database (created if needed);
/// returns the number of records written. Numbers are stored as REAL,
/// everything else as TEXT.
pub fn write_sqlite(
	path: &Path,
	table: &str,
	data: &Dataset,
	mode: WriteMode,
) -> Result<usize, DataError> {
	if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
		std::fs::create_dir_all(dir).map_err(io)?;
	}
	let mut conn = rusqlite::Connection::open(path).map_err(io)?;
	let existing: Vec<String> = {
		let mut st = conn
			.prepare(&format!("PRAGMA table_info({})", quote(table)))
			.map_err(io)?;
		let cols = st
			.query_map([], |r| r.get::<_, String>(1))
			.map_err(io)?
			.collect::<Result<Vec<_>, _>>()
			.map_err(io)?;
		cols
	};
	let tx = conn.transaction().map_err(io)?;
	let names: Vec<String> = if existing.is_empty() || mode == WriteMode::Replace {
		if !existing.is_empty() {
			tx.execute(&format!("DROP TABLE {}", quote(table)), []).map_err(io)?;
		}
		let cols: Vec<String> = data
			.columns
			.iter()
			.map(|c| {
				format!(
					"{} {}",
					quote(&c.name),
					if matches!(c.data, ColumnData::Number(_)) {
						"REAL"
					} else {
						"TEXT"
					}
				)
			})
			.collect();
		tx.execute(&format!("CREATE TABLE {} ({})", quote(table), cols.join(", ")), [])
			.map_err(io)?;
		data.columns.iter().map(|c| c.name.clone()).collect()
	} else if mode == WriteMode::New {
		return Err(DataError::Format(format!(
			"table \"{table}\" already exists in \"{}\"; use WRITE REPLACE or WRITE APPEND",
			path.display()
		)));
	} else {
		existing
	};
	let map = match_columns(&names, data)?;
	{
		let marks = vec!["?"; names.len()].join(", ");
		let cols = names.iter().map(|n| quote(n)).collect::<Vec<_>>().join(", ");
		let mut ins = tx
			.prepare(&format!("INSERT INTO {} ({cols}) VALUES ({marks})", quote(table)))
			.map_err(io)?;
		for i in 0..data.rows() {
			let vals: Vec<rusqlite::types::Value> = map
				.iter()
				.map(|m| match m {
					None => rusqlite::types::Value::Null,
					Some(j) => match &data.columns[*j].data {
						ColumnData::Number(v) => v[i].map_or(
							rusqlite::types::Value::Null,
							rusqlite::types::Value::Real,
						),
						other => other.display(i).map_or(
							rusqlite::types::Value::Null,
							rusqlite::types::Value::Text,
						),
					},
				})
				.collect();
			ins.execute(rusqlite::params_from_iter(vals)).map_err(io)?;
		}
	}
	tx.commit().map_err(io)?;
	Ok(data.rows())
}

/// One spreadsheet cell: numbers and dates stay so, everything else is text.
enum Cell {
	Num(f64),
	/// Excel's day number, and whether it has a time.
	Date(f64, bool),
	Str(String),
	Empty,
}

fn cells(data: &Dataset, i: usize) -> Vec<Cell> {
	data.columns
		.iter()
		.map(|c| match &c.data {
			ColumnData::Number(v) => v[i].map_or(Cell::Empty, Cell::Num),
			ColumnData::Date(v) if v[i].is_some_and(|d| excel_day(d.days)) => {
				Cell::Date(f64::from(v[i].unwrap().days) + EXCEL_EPOCH, false)
			}
			ColumnData::DateTime(v)
				if v[i].is_some_and(|t| excel_day(t.date().days)) =>
			{
				Cell::Date(
					v[i].unwrap().seconds as f64 / 86_400.0 + EXCEL_EPOCH,
					true,
				)
			}
			d => d.display(i).map_or(Cell::Empty, Cell::Str),
		})
		.collect()
}

/// 1970-01-01 as Excel counts days.
const EXCEL_EPOCH: f64 = 25_569.0;

/// Days Excel counts right: from 1900-03-01 (it has a 29 February 1900) to
/// 9999-12-31. Others are written as text.
fn excel_day(days: i32) -> bool {
	(-25_508..=2_932_896).contains(&days)
}

fn xml_escape(s: &str) -> String {
	s.chars()
		.filter(|&c| c == '\t' || c == '\n' || c == '\r' || c >= ' ')
		.map(|c| match c {
			'&' => "&amp;".to_string(),
			'<' => "&lt;".to_string(),
			'>' => "&gt;".to_string(),
			'"' => "&quot;".to_string(),
			c => c.to_string(),
		})
		.collect()
}

/// Column letters: 0 → A, 25 → Z, 26 → AA.
fn col_ref(mut j: usize) -> String {
	let mut s = Vec::new();
	loop {
		s.push(b'A' + (j % 26) as u8);
		if j < 26 {
			break;
		}
		j = j / 26 - 1;
	}
	s.reverse();
	String::from_utf8(s).unwrap()
}

/// Write `data` as a one-sheet Excel workbook (.xlsx); returns the number
/// of records written. The sheet is named `sheet` (default "Sheet1").
/// APPEND reads the existing first sheet back and rewrites the file with
/// the new records added below, matching columns by name.
pub fn write_xlsx(
	path: &Path,
	sheet: Option<&str>,
	data: &Dataset,
	mode: WriteMode,
) -> Result<usize, DataError> {
	use std::io::Write;
	let exists = path.exists();
	if exists && mode == WriteMode::New {
		return Err(DataError::Format(format!(
			"\"{}\" already exists; use WRITE REPLACE or WRITE APPEND",
			path.display()
		)));
	}
	let n = data.rows();
	let mut sheet = sheet.map(str::to_string);
	let (header, mut rows): (Vec<String>, Vec<Vec<Cell>>) = if exists
		&& mode == WriteMode::Append
	{
		let old = crate::excel::read_sheet(path, sheet.as_deref())?;
		if sheet.is_none() {
			sheet = crate::excel::sheet_names(path)?.into_iter().next();
		}
		let header: Vec<String> = old.columns.iter().map(|c| c.name.clone()).collect();
		let map = match_columns(&header, data)?;
		let mut rows: Vec<Vec<Cell>> = (0..old.rows()).map(|i| cells(&old, i)).collect();
		for i in 0..n {
			let mut v: Vec<Option<Cell>> =
				cells(data, i).into_iter().map(Some).collect();
			rows.push(map
				.iter()
				.map(|m| m.and_then(|j| v[j].take()).unwrap_or(Cell::Empty))
				.collect());
		}
		(header, rows)
	} else {
		(
			data.columns.iter().map(|c| c.name.clone()).collect(),
			(0..n).map(|i| cells(data, i)).collect(),
		)
	};
	rows.insert(0, header.into_iter().map(Cell::Str).collect());

	let mut sx = String::from(
		"<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>",
	);
	for (r, row) in rows.iter().enumerate() {
		sx += &format!("<row r=\"{}\">", r + 1);
		for (j, c) in row.iter().enumerate() {
			let at = format!("{}{}", col_ref(j), r + 1);
			match c {
				Cell::Num(x) if x.is_finite() => {
					sx += &format!("<c r=\"{at}\"><v>{x}</v></c>")
				}
				Cell::Date(x, time) => {
					let style = if *time { 2 } else { 1 };
					sx += &format!("<c r=\"{at}\" s=\"{style}\"><v>{x}</v></c>")
				}
				Cell::Str(s) => {
					sx += &format!(
						"<c r=\"{at}\" t=\"inlineStr\">\
						 <is><t xml:space=\"preserve\">{}</t></is></c>",
						xml_escape(s)
					);
				}
				_ => {}
			}
		}
		sx += "</row>";
	}
	sx += "</sheetData></worksheet>";

	let name = xml_escape(sheet.as_deref().unwrap_or("Sheet1"));
	let parts: [(&str, String); 6] = [
		("[Content_Types].xml", "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/></Types>".into()),
		("_rels/.rels", "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>".into()),
		("xl/workbook.xml", format!("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"{name}\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>")),
		("xl/_rels/workbook.xml.rels", "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>".into()),
		("xl/styles.xml", "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><numFmts count=\"2\"><numFmt numFmtId=\"164\" formatCode=\"yyyy\\-mm\\-dd\"/><numFmt numFmtId=\"165\" formatCode=\"yyyy\\-mm\\-dd\\ hh:mm:ss\"/></numFmts><fonts count=\"1\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"3\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"164\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/><xf numFmtId=\"165\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/></cellXfs></styleSheet>".into()),
		("xl/worksheets/sheet1.xml", sx),
	];
	if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
		std::fs::create_dir_all(dir).map_err(io)?;
	}
	let mut z = zip::ZipWriter::new(std::fs::File::create(path).map_err(io)?);
	let opts = zip::write::SimpleFileOptions::default()
		.compression_method(zip::CompressionMethod::Deflated);
	for (p, body) in parts {
		z.start_file(p, opts).map_err(io)?;
		z.write_all(body.as_bytes()).map_err(io)?;
	}
	z.finish().map_err(io)?;
	Ok(n)
}
