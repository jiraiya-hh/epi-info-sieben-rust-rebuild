//! Records from an Epi Info 7 data package (.edp7) into a form: the same
//! update / append rules, unique-ID check and backup as an Epi Info 7
//! import. As CDC's unpackager does, a value the package leaves out (or
//! leaves empty) never overwrites what is here; grid rows match by their
//! UniqueRowId.

use super::keep::SaveInfo;
use super::*;
use crate::edp7::{PackageForm, PackageGrid, PackageRecord};
use keep::{FormMerge, ImportRules};
use std::collections::HashMap;

/// .NET ticks (100 ns since 0001-01-01) at 1970-01-01.
const UNIX_TICKS: i64 = 621_355_968_000_000_000;

/// A .NET DateTime's ticks as Sieben's date-time (whole seconds).
fn ticks(text: &str) -> Option<DateTime> {
	let t: i64 = text.trim().parse().ok()?;
	Some(DateTime { seconds: (t - UNIX_TICKS).div_euclid(10_000_000) })
}

/// One package value as this field stores it; `None` when it cannot be read.
fn field_value(kind: FieldType, text: &str) -> Option<FieldValue> {
	let yes = |t: &str| match t.trim().to_ascii_lowercase().as_str() {
		"1" | "true" | "yes" => Some(true),
		"0" | "false" | "no" => Some(false),
		_ => None,
	};
	Some(match kind {
		FieldType::Number => FieldValue::Number(text.trim().parse().ok()?),
		FieldType::Date => FieldValue::Date(ticks(text)?.date()),
		FieldType::DateTime => FieldValue::DateTime(ticks(text)?),
		FieldType::Time => FieldValue::Text(clock(ticks(text)?)),
		FieldType::YesNo | FieldType::Checkbox => FieldValue::Bool(yes(text)?),
		FieldType::Option => FieldValue::Choice(text.trim().parse().ok()?),
		FieldType::Image => {
			use base64::Engine;
			let bytes = base64::engine::general_purpose::STANDARD
				.decode(text.trim())
				.ok()?;
			FieldValue::Image(bytes)
		}
		_ => FieldValue::Text(text.to_string()),
	})
}

/// The time of day, as the Time field shows it.
fn clock(at: DateTime) -> String {
	let s = at.seconds.rem_euclid(86_400);
	let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
	if s == 0 {
		format!("{h:02}:{m:02}")
	} else {
		format!("{h:02}:{m:02}:{s:02}")
	}
}

/// A grid cell as the grid table stores it.
fn cell_value(kind: FieldType, text: &str) -> Option<Val> {
	Some(match field_value(kind, text)? {
		FieldValue::Number(x) => Val::Real(x),
		FieldValue::Date(d) => Val::Text(d.to_string()),
		FieldValue::DateTime(d) => Val::Text(d.to_string()),
		FieldValue::Bool(b) => Val::Int(b as i64),
		FieldValue::Choice(i) => Val::Int(i),
		FieldValue::Text(t) => Val::Text(t),
		_ => return None,
	})
}

fn unreadable(record: &str, field: &str, text: &str) -> DataError {
	DataError::Format(format!("Record {record}: {field} \"{text}\" cannot be read here."))
}

fn save_info(r: &PackageRecord) -> SaveInfo {
	let when = |t: &Option<String>| t.as_deref().and_then(ticks).map(|d| d.to_string());
	SaveInfo {
		status: r.rec_status,
		fkey: r.fkey.clone().filter(|k| !k.is_empty()),
		first_who: r.first_save_user.clone(),
		first_time: when(&r.first_save_time),
		last_who: r.last_save_user.clone(),
		last_time: when(&r.last_save_time),
	}
}

impl Project {
	/// What receiving the package's records into `target` would do; nothing
	/// is changed.
	pub fn preview_package(
		&self,
		target: &str,
		package: &PackageForm,
		rules: ImportRules,
	) -> Result<FormMerge, DataError> {
		let _tx = self.db.begin()?;
		self.merge_package(&self.form(target)?, package, rules)
	}

	/// Back up, then receive the records. If the result differs from the
	/// preview, nothing is kept and a fresh preview is needed.
	pub fn apply_package(
		&self,
		package: &PackageForm,
		rules: ImportRules,
		preview: &FormMerge,
		backup: &Path,
	) -> Result<FormMerge, DataError> {
		self.backup_to(backup)?;
		let tx = self.db.begin()?;
		let result = self.merge_package(&self.form(&preview.form)?, package, rules)?;
		if result != *preview {
			return Err(DataError::Format(
				"The destination changed. Preview the import again.".into(),
			));
		}
		tx.commit()?;
		Ok(result)
	}

	fn merge_package(
		&self,
		to: &Form,
		package: &PackageForm,
		rules: ImportRules,
	) -> Result<FormMerge, DataError> {
		let mut m = FormMerge { form: to.name.clone(), ..Default::default() };
		let has = |name: &str| to.field(name).is_some_and(|f| f.def.kind.has_data());
		for f in package.fields.iter().filter(|f| !has(&f.name)) {
			m.fields_left_out.push(f.name.clone());
		}
		let grids: Vec<&PackageGrid> = package
			.grids
			.iter()
			.filter(|g| {
				let ok = to
					.field(&g.name)
					.is_some_and(|f| f.def.kind == FieldType::Grid);
				if !ok {
					m.fields_left_out.push(g.name.clone());
				}
				ok
			})
			.collect();
		let ours: HashMap<String, SaveInfo> = self.save_info(to)?.into_iter().collect();
		for r in &package.records {
			if !self.merge_record(to, r, &ours, rules, &mut m)? {
				continue;
			}
			for g in &grids {
				self.merge_grid_rows(to, g, &r.id)?;
			}
		}
		Ok(m)
	}

	/// One record; true when it was added or updated.
	fn merge_record(
		&self,
		to: &Form,
		r: &PackageRecord,
		ours: &HashMap<String, SaveInfo>,
		rules: ImportRules,
		m: &mut FormMerge,
	) -> Result<bool, DataError> {
		let existing = ours.contains_key(&r.id);
		if (existing && !rules.update_matches) || (!existing && !rules.append_new) {
			m.kept += 1;
			return Ok(false);
		}
		let mut vals = Vec::new();
		for v in r.values.iter().filter(|v| !v.text.trim().is_empty()) {
			let Some(f) = to.field(&v.name).filter(|f| f.def.kind.has_data()) else {
				continue;
			};
			let value = field_value(f.def.kind, &v.text)
				.ok_or_else(|| unreadable(&r.id, &v.name, &v.text))?;
			vals.push((f.def.name.clone(), value));
		}
		if let Some(clash) = self.unique_clash(to, &r.id, &vals)? {
			m.clashes.push(clash);
			return Ok(false);
		}
		let info = save_info(r);
		if existing {
			self.set_save_info(to, &r.id, &info)?;
			m.updated += 1;
		} else {
			self.insert_copy(to, &r.id, &info)?;
			m.added += 1;
		}
		self.write_values(to, &r.id, &vals)?;
		Ok(true)
	}

	/// The package's rows of one grid for one record: a row with the same
	/// UniqueRowId is updated (its empty cells left as they are), others added.
	fn merge_grid_rows(
		&self,
		to: &Form,
		g: &PackageGrid,
		record: &str,
	) -> Result<(), DataError> {
		let Some(f) = to.field(&g.name) else { return Ok(()) };
		let table = grid_table(to, f.page_id, &f.def.name);
		let Some(actual) = self.db.table(&table)? else { return Ok(()) };
		for row in g.records.iter().filter(|row| row.fkey == record) {
			let mut cells = Vec::new();
			for v in row.values.iter().filter(|v| !v.text.trim().is_empty()) {
				let Some(c) =
					f.def.grid
						.iter()
						.find(|c| c.name.eq_ignore_ascii_case(&v.name))
				else {
					continue;
				};
				let val = cell_value(c.kind, &v.text)
					.ok_or_else(|| unreadable(record, &v.name, &v.text))?;
				cells.push((q(&c.name), val));
			}
			self.put_grid_row(&actual, row, cells)?;
		}
		Ok(())
	}

	fn put_grid_row(
		&self,
		table: &str,
		row: &crate::edp7::PackageGridRecord,
		cells: Vec<(String, Val)>,
	) -> Result<(), DataError> {
		let found =
			self.db.value(
				&format!(
					"SELECT COUNT(*) FROM {} WHERE UniqueRowId = ?1",
					q(table)
				),
				&vals![row.unique_row_id.clone()],
			)?
			.int()
			.unwrap_or(0);
		let (names, mut params): (Vec<String>, Vec<Val>) = cells.into_iter().unzip();
		if found > 0 {
			if names.is_empty() {
				return Ok(());
			}
			let sets: Vec<String> = names
				.iter()
				.enumerate()
				.map(|(i, n)| format!("{n} = ?{}", i + 2))
				.collect();
			let sql = format!(
				"UPDATE {} SET {} WHERE UniqueRowId = ?1",
				q(table),
				sets.join(", ")
			);
			params.insert(0, Val::Text(row.unique_row_id.clone()));
			self.db.exec(&sql, &params)?;
			return Ok(());
		}
		let marks: Vec<String> =
			(0..names.len()).map(|i| format!(", ?{}", i + 4)).collect();
		let cols: String = names.iter().map(|n| format!(", {n}")).collect();
		let sql = format!(
			"INSERT INTO {} (UniqueRowId, GlobalRecordId, FKEY{cols}) VALUES (?1, ?2, ?3{})",
			q(table),
			marks.concat()
		);
		let mut all =
			vals![row.unique_row_id.clone(), row.id.clone(), row.fkey.clone()].to_vec();
		all.append(&mut params);
		self.db.exec(&sql, &all)?;
		Ok(())
	}
}
