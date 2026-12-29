//! Reading and saving records.

use super::*;

/// The columns every grid table has beside its own.
const GRID_KEYS: [&str; 5] = ["UniqueKey", "UniqueRowId", "GlobalRecordId", "RECSTATUS", "FKEY"];

impl Project {
	/// A grid's rows for one record, as the text Enter shows (one Vec per
	/// row, cells in column order).
	pub fn grid_rows(
		&self,
		form: &Form,
		field: &str,
		record: &str,
	) -> Result<Vec<Vec<String>>, DataError> {
		let mut rows = self.grid_rows_with_ids(form, field, record)?;
		for row in &mut rows {
			row.pop();
		}
		Ok(rows)
	}

	/// Grid cells in column order, with the row ID in the final slot.
	pub fn grid_rows_with_ids(
		&self,
		form: &Form,
		field: &str,
		record: &str,
	) -> Result<Vec<Vec<String>>, DataError> {
		let f = grid_field(form, field)?;
		let Some(table) = self.db.table(&grid_table(form, f.page_id, &f.def.name))? else {
			return Ok(Vec::new());
		};
		let cols = grid_columns(&self.db, &table, f)?;
		Ok(read_grid(&self.db, &table, record, &cols)?
			.iter()
			.map(|row| {
				let mut cells = shown_cells(f, row);
				cells.push(txt(&row[0]));
				cells
			})
			.collect())
	}

	/// Replace a record's grid rows (blank rows dropped). Each cell is
	/// checked: numbers, dates, yes/no, list values.
	pub fn save_grid(
		&mut self,
		form: &Form,
		field: &str,
		record: &str,
		rows: &[Vec<String>],
	) -> Result<(), DataError> {
		let tx = self.db.begin()?;
		self.write_grid(form, field, record, rows)?;
		tx.commit()
	}

	/// Rows may carry their stored ID after the last cell. An empty ID
	/// marks a new row; without that slot, match equal stored rows in order.
	pub(super) fn write_grid(
		&self,
		form: &Form,
		field: &str,
		record: &str,
		rows: &[Vec<String>],
	) -> Result<(), DataError> {
		let f = grid_field(form, field)?;
		let table = self
			.db
			.table(&grid_table(form, f.page_id, &f.def.name))?
			.ok_or_else(|| DataError::Format(format!("{field} has no table yet")))?;
		let cols = grid_columns(&self.db, &table, f)?;
		let old = read_grid(&self.db, &table, record, &cols)?;
		let shown: Vec<_> = old.iter().map(|row| shown_cells(f, row)).collect();
		let mut values = Vec::new();
		for (r, (row, at)) in rows.iter().zip(same_rows(&old, &shown, rows)).enumerate() {
			let cells = &row[..row.len().min(f.def.grid.len())];
			if at.is_none() && cells.iter().all(|c| c.trim().is_empty()) {
				continue;
			}
			let mut v = match at {
				Some(i) => old[i][..3].to_vec(),
				None => vals![new_guid(), new_guid(), 1i64].to_vec(),
			};
			for (j, c) in f.def.grid.iter().enumerate() {
				let text = cells.get(j).map_or("", String::as_str);
				let kept = at.filter(|&i| grid_cell_unchanged(&shown[i][j], text));
				v.push(match kept.map(|i| &old[i][j + 3]) {
					// a number stored as "inf" is not kept
					Some(value) if !matches!(value, Val::Real(x) if !x.is_finite()) => {
						value.clone()
					}
					_ => parse_grid_cell(f, r, c, text)?,
				});
			}
			match at {
				Some(i) => v.extend_from_slice(&old[i][v.len()..]),
				None => v.resize(cols.len() + 3, Val::Null),
			}
			values.push(v);
		}
		replace_grid(&self.db, &table, record, &cols, &old, &values)
	}

	/// The form's records in entry order (deleted ones too, marked).
	pub fn records(&self, form: &Form) -> Result<Vec<RecordId>, DataError> {
		Ok(self
			.db
			.rows(&format!("SELECT UniqueKey, GlobalRecordId, COALESCE(RECSTATUS, 1), FKEY FROM {} ORDER BY UniqueKey", q(&form.name)), &[])?
			.iter()
			.map(|r| RecordId { unique_key: r[0].int().unwrap_or(0), global_id: txt(&r[1]), deleted: r[2].int() == Some(0), fkey: r[3].text() })
			.collect())
	}

	/// Save a record: a new one (`global_id` None) or changes to an
	/// existing one. Only the given fields change. Returns its GlobalRecordId.
	pub fn save(
		&mut self,
		form: &Form,
		global_id: Option<&str>,
		values: &[(String, FieldValue)],
	) -> Result<String, DataError> {
		let tx = self.db.begin()?;
		let gid = self.write_record(form, global_id, values)?;
		tx.commit()?;
		Ok(gid)
	}

	/// Save the form, its grids, and a new record's parent link together.
	pub fn save_with_details(
		&mut self,
		form: &Form,
		global_id: Option<&str>,
		values: &[(String, FieldValue)],
		grids: &[(String, Vec<Vec<String>>)],
		parent: Option<&str>,
	) -> Result<(String, Vec<RecordId>), DataError> {
		let tx = self.db.begin()?;
		let gid = self.write_record(form, global_id, values)?;
		for (field, rows) in grids {
			self.write_grid(form, field, &gid, rows)?;
		}
		if let (None, Some(parent)) = (global_id, parent) {
			self.set_parent(form, &gid, parent)?;
		}
		let mut records = self.records(form)?;
		if let Some(parent) = parent {
			records.retain(|r| r.fkey.as_deref() == Some(parent));
		}
		if !records.iter().any(|r| r.global_id == gid) {
			return Err(DataError::Format(format!(
				"record {gid} disappeared from {}",
				form.name
			)));
		}
		tx.commit()?;
		Ok((gid, records))
	}

	/// Save a record, new when `global_id` is `None`, and return its ID. Values are
	/// checked first, and a unique value must not be in another record.
	pub(super) fn write_record(
		&self,
		form: &Form,
		global_id: Option<&str>,
		values: &[(String, FieldValue)],
	) -> Result<String, DataError> {
		for (name, v) in values {
			let f = form.field(name).ok_or_else(|| {
				DataError::Format(format!(
					"no field called \"{name}\" in {}",
					form.name
				))
			})?;
			if let FieldValue::Text(text) = v {
				if f.def.unique
					&& self.db
						.value(
							&format!(
								"SELECT COUNT(*) FROM {} WHERE {} = ?1 AND GlobalRecordId <> ?2",
								q(&form.page_table(f.page_id)),
								q(name)
							),
							&vals![text, global_id.unwrap_or("")],
						)?
						.int()
						.unwrap_or(0) > 0
				{
					return Err(DataError::Format(format!(
						"{name} already exists. Find the existing record or enter a different ID."
					)));
				}
			}
			validate(&f.def, v).map_err(DataError::Format)?;
		}
		let gid = match global_id {
			Some(g) => {
				self.db.exec(&format!("UPDATE {} SET LastSaveLogonName = ?1, LastSaveTime = ?2 WHERE GlobalRecordId = ?3", q(&form.name)), &vals![logon(), now_text(), g])?;
				g.to_string()
			}
			None => {
				let g = new_guid();
				let (who, when) = (logon(), now_text());
				self.insert_copy(
					form,
					&g,
					&keep::SaveInfo {
						status: 1,
						fkey: None,
						first_who: Some(who.clone()),
						first_time: Some(when.clone()),
						last_who: Some(who),
						last_time: Some(when),
					},
				)?;
				g
			}
		};
		self.write_values(form, &gid, values)?;
		Ok(gid)
	}

	/// Store `values` in an existing record's page rows (no checks: the
	/// caller has checked them, or copies them from another project).
	pub(super) fn write_values(
		&self,
		form: &Form,
		gid: &str,
		values: &[(String, FieldValue)],
	) -> Result<(), DataError> {
		for (name, v) in values {
			let Some(f) = form.field(name) else { continue };
			if !f.def.kind.has_data() {
				continue;
			}
			let val = match v {
				FieldValue::Missing => Val::Null,
				FieldValue::Text(t) if t.trim().is_empty() => Val::Null,
				FieldValue::Text(t) if f.def.kind == FieldType::CommentLegal => {
					Val::Text(comment_code(t).to_string())
				}
				FieldValue::Text(t) => Val::Text(t.clone()),
				FieldValue::Number(x) => Val::Real(*x),
				FieldValue::Date(d) => Val::Text(d.to_string()),
				FieldValue::DateTime(d) => Val::Text(d.to_string()),
				FieldValue::Bool(b) => Val::Int(*b as i64),
				FieldValue::Choice(i) => Val::Int(*i),
				FieldValue::Image(b) => Val::Blob(b.clone()),
			};
			let n = self.db.exec(
				&format!(
					"UPDATE {} SET {} = ?1 WHERE GlobalRecordId = ?2",
					q(&form.page_table(f.page_id)),
					q(&f.def.name)
				),
				&[val, Val::Text(gid.to_string())],
			)?;
			if n == 0 {
				return Err(DataError::Format(format!(
					"no record {gid} in {}",
					form.name
				)));
			}
		}
		Ok(())
	}

	/// Who saved a record first: a user name, "phone" and its ID, or
	/// "from" and a place (before 0.12.1 the place, ": " and a user name).
	pub fn first_saved_by(
		&self,
		form: &Form,
		global_id: &str,
	) -> Result<Option<String>, DataError> {
		let sql = format!(
			"SELECT FirstSaveLogonName FROM {} WHERE GlobalRecordId = ?1",
			q(&form.name)
		);
		Ok(self.db.value(&sql, &vals![global_id])?.text().filter(|who| !who.is_empty()))
	}

	/// A record's values, field by field (fields with data only).
	pub fn load(
		&self,
		form: &Form,
		global_id: &str,
	) -> Result<Vec<(String, FieldValue)>, DataError> {
		let mut out = Vec::new();
		for f in form.fields.iter().filter(|f| f.def.kind.has_data()) {
			let v = self.db.value(
				&format!(
					"SELECT {} FROM {} WHERE GlobalRecordId = ?1",
					q(&f.def.name),
					q(&form.page_table(f.page_id))
				),
				&vals![global_id],
			)?;
			out.push((f.def.name.clone(), stored_value(f.def.kind, v)));
		}
		Ok(out)
	}

	/// Every record's values at once (for Find and lists): one query per
	/// page table, not one per field and record. Keyed by GlobalRecordId;
	/// values in the form's field order, data fields only.
	pub fn load_all(
		&self,
		form: &Form,
	) -> Result<std::collections::HashMap<String, Vec<(String, FieldValue)>>, DataError> {
		let mut out: std::collections::HashMap<String, Vec<(String, FieldValue)>> =
			std::collections::HashMap::new();
		for r in self.records(form)? {
			out.insert(r.global_id, Vec::new());
		}
		let data: Vec<&StoredField> =
			form.fields.iter().filter(|f| f.def.kind.has_data()).collect();
		let mut by_page: Vec<(i64, Vec<&StoredField>)> = Vec::new();
		for f in &data {
			match by_page.iter_mut().find(|(p, _)| *p == f.page_id) {
				Some((_, v)) => v.push(f),
				None => by_page.push((f.page_id, vec![f])),
			}
		}
		let mut cells: std::collections::HashMap<(String, String), FieldValue> =
			std::collections::HashMap::new();
		for (page, fields) in &by_page {
			let cols: Vec<String> = fields.iter().map(|f| q(&f.def.name)).collect();
			let sql = format!(
				"SELECT GlobalRecordId, {} FROM {}",
				cols.join(", "),
				q(&form.page_table(*page))
			);
			for row in self.db.rows(&sql, &[])? {
				let gid = txt(&row[0]);
				for (k, f) in fields.iter().enumerate() {
					cells.insert(
						(gid.clone(), f.def.name.clone()),
						stored_value(f.def.kind, row[k + 1].clone()),
					);
				}
			}
		}
		for (gid, vals) in out.iter_mut() {
			for f in &data {
				let v = cells
					.remove(&(gid.clone(), f.def.name.clone()))
					.unwrap_or(FieldValue::Missing);
				vals.push((f.def.name.clone(), v));
			}
		}
		Ok(out)
	}

	/// Mark a record deleted (or restore it). It stays in the file.
	pub fn set_deleted(
		&mut self,
		form: &Form,
		global_id: &str,
		deleted: bool,
	) -> Result<(), DataError> {
		self.check_record_removal()?;
		let n = self.db.exec(
			&format!(
				"UPDATE {} SET RECSTATUS = ?1 WHERE GlobalRecordId = ?2",
				q(&form.name)
			),
			&vals![if deleted { 0i64 } else { 1 }, global_id],
		)?;
		if n == 0 {
			return Err(DataError::Format(format!(
				"no record {global_id} in {}",
				form.name
			)));
		}
		Ok(())
	}

	/// Whether the form has any record (deleted ones count).
	pub fn has_records(&self, form: &Form) -> Result<bool, DataError> {
		Ok(self.db
			.value(&format!("SELECT COUNT(*) FROM {}", q(&form.name)), &[])?
			.int()
			.unwrap_or(0) > 0)
	}
}

/// The grid called `field`.
fn grid_field<'a>(form: &'a Form, field: &str) -> Result<&'a StoredField, DataError> {
	form.field(field).ok_or_else(|| DataError::Format(format!("no field {field}")))
}

/// The quoted names of a grid's columns, as the table spells them. After them
/// come columns only the table has: a column taken out of the form by an older
/// version may still hold answers, and they stay with their row.
pub(super) fn grid_columns(
	db: &Db,
	table: &str,
	f: &StoredField,
) -> Result<Vec<String>, DataError> {
	let stored = db.columns(table)?;
	let known = |name: &str| {
		GRID_KEYS.iter().any(|key| key.eq_ignore_ascii_case(name))
			|| f.def.grid.iter().any(|c| c.name.eq_ignore_ascii_case(name))
	};
	let shown = f.def.grid.iter().map(|c| {
		q(stored.iter().find(|s| s.eq_ignore_ascii_case(&c.name)).unwrap_or(&c.name))
	});
	Ok(shown.chain(stored.iter().filter(|s| !known(s)).map(|s| q(s))).collect())
}

/// The active rows of a record: UniqueRowId, GlobalRecordId, RECSTATUS, cells.
pub(super) fn read_grid(
	db: &Db,
	table: &str,
	record: &str,
	cols: &[String],
) -> Result<Vec<Vec<Val>>, DataError> {
	let cells: String = cols.iter().map(|c| format!(", {c}")).collect();
	db.rows(&format!("SELECT UniqueRowId, GlobalRecordId, RECSTATUS{cells} FROM {} WHERE FKEY = ?1 AND COALESCE(RECSTATUS, 1) <> 0 ORDER BY UniqueKey", q(table)), &vals![record])
}

/// Write `rows` in place of `old`, unless they are the same. All are written
/// anew, because the order of the rows is the order of their UniqueKey.
pub(super) fn replace_grid(
	db: &Db,
	table: &str,
	record: &str,
	cols: &[String],
	old: &[Vec<Val>],
	rows: &[Vec<Val>],
) -> Result<(), DataError> {
	if old == rows {
		return Ok(());
	}
	let table = q(table);
	db.exec(
		&format!("DELETE FROM {table} WHERE FKEY = ?1 AND COALESCE(RECSTATUS, 1) <> 0"),
		&vals![record],
	)?;
	let cells: String = cols.iter().map(|c| format!(", {c}")).collect();
	let marks: String = (2..=cols.len() + 4).map(|i| format!(", ?{i}")).collect();
	let sql = format!("INSERT INTO {table} (FKEY, UniqueRowId, GlobalRecordId, RECSTATUS{cells}) VALUES (?1{marks})");
	for row in rows {
		let mut params = vals![record].to_vec();
		params.extend_from_slice(row);
		db.exec(&sql, &params)?;
	}
	Ok(())
}

/// A stored row's cells as Enter shows them.
fn shown_cells(f: &StoredField, row: &[Val]) -> Vec<String> {
	row[3..].iter()
		.zip(&f.def.grid)
		.map(|(v, c)| match (c.kind, v) {
			(FieldType::YesNo, Val::Int(i)) => {
				if *i != 0 { "Yes" } else { "No" }.into()
			}
			(FieldType::Number, Val::Real(x)) if x.fract() == 0.0 && x.abs() < 1e15 => {
				format!("{}", *x as i64)
			}
			(_, v) => v.text().unwrap_or_default(),
		})
		.collect()
}

/// For each row to be saved, the stored row it is: the one whose ID it carries,
/// or for a row without an ID slot, the next one with the same cells.
fn same_rows(old: &[Vec<Val>], shown: &[Vec<String>], rows: &[Vec<String>]) -> Vec<Option<usize>> {
	let mut free = vec![true; old.len()];
	let mut next = 0;
	rows.iter()
		.map(|row| {
			let at = (0..old.len()).filter(|&i| free[i]).find(|&i| {
				let n = shown[i].len();
				match row.get(n) {
					Some(id) => !id.is_empty() && txt(&old[i][0]) == *id,
					None => i >= next && same_cells(&shown[i], row),
				}
			})?;
			free[at] = false;
			next = at + 1;
			Some(at)
		})
		.collect()
}

fn same_cells(before: &[String], after: &[String]) -> bool {
	before.len() == after.len()
		&& before.iter().zip(after).all(|(b, a)| grid_cell_unchanged(b, a))
}

/// Enter shows tabs and line breaks in a cell as spaces.
fn grid_cell_unchanged(before: &str, after: &str) -> bool {
	before == after || before.replace(['\t', '\n'], " ") == after
}

/// A typed cell as it is stored. `r`: the row, for the message.
fn parse_grid_cell(
	f: &StoredField,
	r: usize,
	c: &GridColumn,
	text: &str,
) -> Result<Val, DataError> {
	let bad = |what: &str| {
		DataError::Format(format!(
			"{} row {}: {}: \"{}\" {what}",
			f.def.prompt,
			r + 1,
			c.text,
			text.trim()
		))
	};
	let t = text.trim();
	Ok(match c.kind {
		_ if t.is_empty() => Val::Null,
		FieldType::Number => {
			Val::Real(finite_number(t).ok_or_else(|| bad("is not a number"))?)
		}
		FieldType::Date => Val::Text(
			crate::date::typing()
				.parse_one(t)
				.ok_or_else(|| bad("is not a date (YYYY-MM-DD)"))?
				.to_string(),
		),
		FieldType::YesNo => Val::Int(match t.to_lowercase().as_str() {
			"yes" | "y" | "1" | "(+)" => 1,
			"no" | "n" | "0" | "(-)" => 0,
			_ => return Err(bad("is not Yes or No")),
		}),
		FieldType::LegalValues
			if !c.choices.is_empty() && !c.choices.iter().any(|x| x == t) =>
		{
			return Err(bad("is not one of its choices"))
		}
		_ => Val::Text(t.to_string()),
	})
}
