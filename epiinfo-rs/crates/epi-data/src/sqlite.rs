//! Read SQLite databases (and Epi Info projects on PostgreSQL, through the
//! same code: a `postgresql://` address in place of the file): any table,
//! or an Epi Info 7 form.
//!
//! An Epi Info 7 form ("view") is stored as a base data table T (UniqueKey,
//! RECSTATUS, GlobalRecordId, save stamps) plus one table per page, `T<PageId>`,
//! all keyed by GlobalRecordId. T is the fields' `DataTableName` in
//! `metaFields` (often the form's name, but not always: Cholera's
//! "Questionnaire" form lives in `Questionnaire_DataEntry`). `metaFields` gives each field's
//! type, page and tab order; `metaPages` gives the page order. Records with
//! RECSTATUS = 0 are deleted and are left out, as in Epi Info's READ.

use crate::csv_reader::infer_column;
use crate::db::{Db, Val as Value};
use crate::vals;
use crate::{Column, ColumnData, DataError, Dataset, Date, DateTime, Kind, ValueLabels};
use std::collections::HashMap;
use std::path::Path;

/// A file (read only) or a postgresql:// address.
fn open(path: &Path) -> Result<Db, DataError> {
	let loc = path.to_string_lossy();
	if crate::db::is_url(&loc) {
		Db::postgres(&loc)
	} else {
		Db::sqlite_read(path)
	}
}

/// Quote an identifier for SQLite.
fn ident(name: &str) -> String {
	format!("\"{}\"", name.replace('"', "\"\""))
}

/// The tables in the database, in name order.
pub fn list_tables(path: &Path) -> Result<Vec<String>, DataError> {
	open(path)?.tables()
}

/// The Epi Info forms in the database (from `metaViews`), or none if it is
/// not an Epi Info project.
pub fn list_forms(path: &Path) -> Result<Vec<String>, DataError> {
	let conn = open(path)?;
	if !conn.has_table("metaViews")? {
		return Ok(Vec::new());
	}
	Ok(conn.rows("SELECT Name FROM metaViews ORDER BY ViewId", &[])?
		.into_iter()
		.filter_map(|r| r[0].text())
		.collect())
}

/// A form's field groups and their data fields, in their saved order. As in
/// Epi Info's combined frequency, check boxes win over numbers, then text.
pub fn field_groups(path: &Path, form: &str) -> Result<HashMap<String, Vec<String>>, DataError> {
	let conn = open(path)?;
	if !has_table(&conn, "metaFields")? || !has_table(&conn, "metaViews")? {
		return Ok(HashMap::new());
	}
	if !conn.columns("metaFields")?.iter().any(|name| name.eq_ignore_ascii_case("List")) {
		return Ok(HashMap::new());
	}
	let rows: Vec<(String, i64, String)> = conn
		.rows(
			"SELECT f.Name, f.FieldTypeId, COALESCE(f.List, '') FROM metaFields f JOIN metaViews v ON v.ViewId = f.ViewId WHERE v.Name = ?1 COLLATE NOCASE",
			&vals![form],
		)?
		.into_iter()
		.map(|row| (as_text(row[0].clone()).unwrap_or_default(), row[1].int().unwrap_or(0), as_text(row[2].clone()).unwrap_or_default()))
		.collect();
	let mut groups = HashMap::new();
	for (group, kind, list) in &rows {
		if *kind != 21 {
			continue;
		}
		let members: Vec<&str> = list
			.split("||")
			.next()
			.unwrap_or_default()
			.split(',')
			.map(str::trim)
			.filter(|name| !name.is_empty())
			.collect();
		for kinds in [&[10, 11][..], &[5][..], &[1, 3, 4, 6, 8, 12, 17, 18, 19, 25][..]] {
			let fields: Vec<String> = members
				.iter()
				.filter(|name| {
					rows.iter().any(|(field, kind, _)| {
						field.eq_ignore_ascii_case(name)
							&& kinds.contains(kind)
					})
				})
				.map(|name| (*name).to_string())
				.collect();
			if !fields.is_empty() {
				groups.insert(group.clone(), fields);
				break;
			}
		}
	}
	Ok(groups)
}

fn has_table(conn: &Db, name: &str) -> Result<bool, DataError> {
	conn.has_table(name)
}

fn as_text(v: Value) -> Option<String> {
	match v {
		Value::Null => None,
		Value::Int(i) => Some(i.to_string()),
		Value::Real(x) => Some(x.to_string()),
		Value::Text(s) if s.trim().is_empty() => None,
		Value::Text(s) => Some(s),
		Value::Blob(_) => None,
	}
}

/// The programs saved in a project's `metaPrograms` table, as (name, content);
/// none when the project has no such table. Used by Analysis RUNPGM.
pub fn read_programs(path: &Path) -> Result<Vec<(String, String)>, DataError> {
	let conn = open(path)?;
	let Some(table) = conn.table("metaPrograms")? else { return Ok(Vec::new()) };
	let cols = conn.columns(&table)?;
	let name = cols
		.iter()
		.find(|c| c.eq_ignore_ascii_case("Name"))
		.cloned()
		.unwrap_or_else(|| "Name".into());
	let content = cols
		.iter()
		.find(|c| c.eq_ignore_ascii_case("Content"))
		.cloned()
		.unwrap_or_else(|| "Content".into());
	let rows = conn.rows(
		&format!("SELECT {}, {} FROM {}", ident(&name), ident(&content), ident(&table)),
		&[],
	)?;
	Ok(rows.into_iter()
		.filter_map(|r| Some((r[0].text()?, r[1].text().unwrap_or_default())))
		.collect())
}

/// Read a whole table; each column's kind is detected from its values, as
/// for CSV files.
pub fn read_table(path: &Path, table: &str) -> Result<Dataset, DataError> {
	let conn = open(path)?;
	let actual = conn.table(table)?.unwrap_or_else(|| table.to_string());
	let (names, rows) = conn.table_rows(&format!("SELECT * FROM {}", ident(&actual)))?;
	let mut raw: Vec<Vec<Option<String>>> = vec![Vec::new(); names.len()];
	for row in rows {
		for (col, v) in raw.iter_mut().zip(row) {
			col.push(as_text(v));
		}
	}
	Ok(Dataset {
		columns: names
			.into_iter()
			.zip(raw)
			.map(|(name, values)| infer_column(name, values))
			.collect(),
	})
}

/// What kind of column an Epi Info field type becomes, or `None` for fields
/// that hold no data (labels, buttons, groups, grids, mirrors, relates...).
fn field_kind(field_type_id: i64) -> Option<Kind> {
	match field_type_id {
		5 => Some(Kind::Number),
		7 => Some(Kind::Date),
		9 => Some(Kind::DateTime),
		10 | 11 => Some(Kind::YesNo),
		1 | 3 | 4 | 6 | 8 | 12 | 17 | 18 | 19 | 25 => Some(Kind::Text),
		_ => None,
	}
}

struct Field {
	prompt: Option<String>,
	name: String,
	kind: Kind,
	table: String,
	labels: Option<ValueLabels>,
}

/// Read an Epi Info 7 form: one row per non-deleted record, one column per
/// data field in form order (pages by position, fields by tab order), plus
/// `UniqueKey` first.
pub fn read_form(path: &Path, form: &str) -> Result<Dataset, DataError> {
	read_form_scoped(path, form, Scope::Undeleted)
}

/// Which records READ takes from an Epi Info project (Analysis SET PROCESS).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
	/// Records not marked deleted (the default).
	#[default]
	Undeleted,
	/// Only records marked deleted (RECSTATUS = 0).
	Deleted,
	/// All records.
	Both,
}

/// The form's fields in page and tab order, and its base data table
/// /// (the fields' DataTableName, or the form's name if unset).
fn form_fields(conn: &Db, view_id: i64, form: &str) -> Result<(String, Vec<Field>), DataError> {
	// Older or hand-made projects may lack some metaFields columns: use NULL.
	let meta_cols = conn.columns("metaFields")?;
	let optional = |c: &str| -> Result<String, DataError> {
		Ok(if meta_cols.iter().any(|x| x.eq_ignore_ascii_case(c)) {
			format!("f.{c}")
		} else {
			"NULL".into()
		})
	};
	let (dtn, src, txt, list, prompt) = (
		optional("DataTableName")?,
		optional("SourceTableName")?,
		optional("TextColumnName")?,
		optional("List")?,
		optional("PromptText")?,
	);
	type Row = (
		String,
		i64,
		i64,
		Option<String>,
		Option<String>,
		Option<String>,
		Option<String>,
		Option<String>,
	);
	let rows: Vec<Row> = conn
		.rows(
			&format!(
					"SELECT f.Name, f.FieldTypeId, f.PageId, {dtn}, {src}, {txt}, {list}, {prompt} FROM metaFields f
             LEFT JOIN metaPages p ON p.PageId = f.PageId
             WHERE f.ViewId = ?1 AND f.PageId IS NOT NULL
             ORDER BY p.Position, f.TabIndex, f.FieldId"
				),
			&vals![view_id],
		)?
		.into_iter()
		.map(|r| {
			(
				r[0].text().unwrap_or_default(),
				r[1].int().unwrap_or(0),
				r[2].int().unwrap_or(0),
				r[3].text(),
				r[4].text(),
				r[5].text(),
				r[6].text(),
				r[7].text(),
			)
		})
		.collect();
	// The data table: the fields' DataTableName (the form's name if unset).
	let base = rows
		.iter()
		.find_map(|r| r.3.clone().filter(|t| !t.is_empty()))
		.unwrap_or_else(|| form.to_string());
	let mut fields: Vec<Field> = Vec::new();
	for (name, ty, page, _, src, txt, list, prompt) in rows {
		let Some(kind) = field_kind(ty) else { continue };
		let labels = match ty {
			19 => comment_legal_labels(conn, src.as_deref(), txt.as_deref())?,
			12 => list.as_deref().map(option_labels),
			_ => None,
		};
		fields.push(Field { name, kind, table: format!("{base}{page}"), labels, prompt });
	}
	Ok((base, fields))
}

/// Reads each page table once and places its values by GlobalRecordId:
/// /// one column of `n` values per field, keyed by lower-case field name.
fn page_values(
	conn: &Db,
	fields: &[Field],
	row_of: &HashMap<&str, usize>,
	n: usize,
) -> Result<HashMap<String, Vec<Value>>, DataError> {
	let mut by_table: HashMap<&str, Vec<&Field>> = HashMap::new();
	for f in fields {
		by_table.entry(f.table.as_str()).or_default().push(f);
	}
	let mut values: HashMap<String, Vec<Value>> = HashMap::new();
	for (table, fs) in by_table {
		let Some(actual) = conn.table(table)? else { continue };
		// the columns as stored (names match ignoring case)
		let stored = conn.columns(&actual)?;
		let cols: Vec<String> = fs
			.iter()
			.map(|f| {
				ident(stored
					.iter()
					.find(|c| c.eq_ignore_ascii_case(&f.name))
					.unwrap_or(&f.name))
			})
			.collect();
		let mut out: Vec<Vec<Value>> = vec![vec![Value::Null; n]; fs.len()];
		for row in conn.rows(
			&format!(
				"SELECT GlobalRecordId, {} FROM {}",
				cols.join(", "),
				ident(&actual)
			),
			&[],
		)? {
			let gid = row[0].text().unwrap_or_default();
			if let Some(&i) = row_of.get(gid.as_str()) {
				for (col, value) in out.iter_mut().zip(row.into_iter().skip(1)) {
					col[i] = value;
				}
			}
		}
		for (f, col) in fs.iter().zip(out) {
			values.insert(f.name.to_ascii_lowercase(), col);
		}
	}
	Ok(values)
}

/// [`read_form`], choosing deleted, undeleted or all records.
pub fn read_form_scoped(path: &Path, form: &str, scope: Scope) -> Result<Dataset, DataError> {
	let conn = open(path)?;
	let view_id: i64 = conn
		.value("SELECT ViewId FROM metaViews WHERE lower(Name) = lower(?1)", &vals![form])?
		.int()
		.ok_or_else(|| {
			DataError::Format(format!("no form called \"{form}\" in this project"))
		})?;

	let (base, fields) = form_fields(&conn, view_id, form)?;

	// A data table dropped by DELETE TABLES (the form's design stays): put
	// it back empty, as Enter does on opening the form, and read 0 records.
	let mut needed: Vec<&str> = vec![base.as_str()];
	needed.extend(fields.iter().map(|f| f.table.as_str()));
	let mut missing = false;
	for t in needed {
		if !conn.has_table(t)? {
			missing = true;
			break;
		}
	}
	if missing {
		crate::project::Project::open(path)?.form(form)?;
	}
	// Forms in a parent-child link show their keys (so RELATE can join
	// them): a parent its GlobalRecordId, a child its FKEY.
	let count =
		|q: &str| conn.value(q, &vals![view_id]).ok().and_then(|v| v.int()).unwrap_or(0);
	let is_parent =
		count("SELECT COUNT(*) FROM metaFields WHERE ViewId = ?1 AND FieldTypeId = 20") > 0;
	let is_child = count(
		"SELECT COUNT(*) FROM metaFields WHERE FieldTypeId = 20 AND RelatedViewId = ?1",
	) > 0;
	// Active records, in entry order. A form nobody has entered data into
	// yet has no data table: its columns come back with no rows.
	let records: Vec<(i64, String, Option<String>)> = if has_table(&conn, &base)? {
		let fkey = if is_child { "FKEY" } else { "NULL" };
		let base_t = conn.table(&base)?.unwrap_or_else(|| base.clone());
		conn.rows(
			&format!(
				"SELECT UniqueKey, GlobalRecordId, {fkey} FROM {} WHERE {} ORDER BY UniqueKey",
				ident(&base_t),
				match scope {
					Scope::Undeleted => "RECSTATUS <> 0 OR RECSTATUS IS NULL",
					Scope::Deleted => "RECSTATUS = 0",
					Scope::Both => "1 = 1",
				}
			),
			&[],
		)?
		.into_iter()
		.map(|r| (r[0].int().unwrap_or(0), r[1].text().unwrap_or_default(), r[2].text()))
		.collect()
	} else {
		Vec::new()
	};
	let row_of: HashMap<&str, usize> =
		records.iter().enumerate().map(|(i, (_, g, _))| (g.as_str(), i)).collect();
	let n = records.len();

	// Read each page table once, then place values by GlobalRecordId.
	let mut values = page_values(&conn, &fields, &row_of, n)?;

	let mut columns = vec![Column::new(
		"UniqueKey",
		ColumnData::Number(records.iter().map(|(k, _, _)| Some(*k as f64)).collect()),
	)];
	if is_parent {
		columns.push(Column::new(
			"GlobalRecordId",
			ColumnData::Text(records.iter().map(|(_, g, _)| Some(g.clone())).collect()),
		));
	}
	if is_child {
		columns.push(Column::new(
			"FKEY",
			ColumnData::Text(records.iter().map(|(_, _, f)| f.clone()).collect()),
		));
	}
	for f in &fields {
		let vals = match values.remove(&f.name.to_ascii_lowercase()) {
			Some(v) => v,
			None if n == 0 => Vec::new(), // no data yet: keep the column, empty
			None => continue,             // field without a data column
		};
		columns.push(Column {
			name: f.name.clone(),
			data: convert(f.kind, vals),
			labels: f.labels.clone(),
			text_order: None,
			prompt: f.prompt.clone(),
			dates: None,
			repeats: None,
			letters_guessed: false,
		});
	}
	Ok(Dataset { columns })
}

/// Labels of a comment-legal field: its code table holds entries such as
/// "1- Male"; records store the code before the hyphen ("1").
fn comment_legal_labels(
	conn: &Db,
	table: Option<&str>,
	column: Option<&str>,
) -> Result<Option<ValueLabels>, DataError> {
	let (Some(table), Some(column)) = (table, column) else { return Ok(None) };
	let Some(table) = conn.table(table)? else { return Ok(None) };
	let entries: Vec<String> = conn
		.rows(&format!("SELECT {} FROM {}", ident(column), ident(&table)), &[])?
		.into_iter()
		.filter_map(|r| r[0].text())
		.collect();
	let pairs: Vec<(String, String)> = entries
		.iter()
		.filter_map(|e| {
			let (code, label) = e.split_once('-')?;
			let (code, label) = (code.trim(), label.trim());
			(!code.is_empty() && !label.is_empty())
				.then(|| (code.to_string(), label.to_string()))
		})
		.collect();
	Ok((!pairs.is_empty()).then_some(ValueLabels(pairs)))
}

/// Labels of an option field: `List` holds "Always,Sometimes,Never||<layout>";
/// records store the chosen option's position, from 0.
fn option_labels(list: &str) -> ValueLabels {
	let names = list.split("||").next().unwrap_or("");
	ValueLabels(
		names.split(',')
			.enumerate()
			.map(|(i, n)| (i.to_string(), n.trim().to_string()))
			.collect(),
	)
}

/// Convert stored values to the field's kind. Yes/No fields hold 1 (Yes) and
/// 0 (No); checkboxes hold 1 or, from Access, -1 for checked.
fn convert(kind: Kind, vals: Vec<Value>) -> ColumnData {
	let num = |v: &Value| match v {
		Value::Int(i) => Some(*i as f64),
		Value::Real(x) => Some(*x),
		Value::Text(s) => s.trim().parse().ok(),
		_ => None,
	};
	match kind {
		Kind::Number => ColumnData::Number(vals.iter().map(num).collect()),
		Kind::YesNo => {
			ColumnData::YesNo(vals.iter().map(|v| num(v).map(|x| x != 0.0)).collect())
		}
		Kind::Date => ColumnData::Date(
			vals.into_iter()
				.map(|v| match v {
					Value::Text(s) => Date::parse(&s),
					_ => None,
				})
				.collect(),
		),
		Kind::DateTime => ColumnData::DateTime(
			vals.into_iter()
				.map(|v| match v {
					Value::Text(s) => DateTime::parse(&s),
					_ => None,
				})
				.collect(),
		),
		Kind::Text => ColumnData::Text(vals.into_iter().map(as_text).collect()),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn option_list_labels() {
		let l = option_labels(
			"Always,Sometimes,Never,Dont know||.02362:.01538,.02362:.12821",
		);
		assert_eq!(l.get("0"), Some("Always"));
		assert_eq!(l.get("3"), Some("Dont know"));
		assert_eq!(l.get("3.0"), Some("Dont know")); // stored as a number
		assert_eq!(l.get("4"), None);
	}
}
