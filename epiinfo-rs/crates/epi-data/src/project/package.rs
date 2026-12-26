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
		FieldType::Number => FieldValue::Number(finite_number(text.trim())?),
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

pub(super) fn unreadable(record: &str, field: &str, text: &str) -> DataError {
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

	/// Write one grid row of a data package: replace the row with its ID, else add it.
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

/// CDC's MetaFieldType name for a field type (MetaFieldType.cs).
fn cdc_type(kind: FieldType) -> &'static str {
	match kind as i32 {
		3 => "TextUppercase",
		4 => "Multiline",
		5 => "Number",
		6 => "PhoneNumber",
		7 => "Date",
		8 => "Time",
		9 => "DateTime",
		10 => "Checkbox",
		11 => "YesNo",
		12 => "Option",
		14 => "Image",
		16 => "Grid",
		17 => "LegalValues",
		18 => "Codes",
		19 => "CommentLegal",
		25 => "GUID",
		_ => "Text",
	}
}

fn to_ticks(at: DateTime) -> String {
	(at.seconds * 10_000_000 + UNIX_TICKS).to_string()
}

/// A stored value as CDC's packager writes it; `None` for no value.
fn package_text(kind: FieldType, v: &FieldValue) -> Option<String> {
	Some(match v {
		FieldValue::Missing => return None,
		FieldValue::Text(t) if t.trim().is_empty() => return None,
		FieldValue::Text(t) if kind == FieldType::Time => {
			let mut parts = t.trim().split(':').map(|p| p.parse::<i64>().unwrap_or(0));
			let (h, m, s) = (
				parts.next()?,
				parts.next().unwrap_or(0),
				parts.next().unwrap_or(0),
			);
			// a time alone is a DateTime on 0001-01-01 in Epi Info 7
			((h * 3600 + m * 60 + s) * 10_000_000).to_string()
		}
		FieldValue::Text(t) => t.clone(),
		FieldValue::Number(x) => format!("{x}"),
		FieldValue::Date(d) => to_ticks(DateTime { seconds: i64::from(d.days) * 86_400 }),
		FieldValue::DateTime(d) => to_ticks(*d),
		FieldValue::Bool(b) if kind == FieldType::Checkbox => {
			if *b { "True" } else { "False" }.to_string()
		}
		FieldValue::Bool(b) => if *b { "1" } else { "0" }.to_string(),
		FieldValue::Choice(i) => i.to_string(),
		FieldValue::Image(bytes) => {
			use base64::Engine;
			base64::engine::general_purpose::STANDARD.encode(bytes)
		}
	})
}

/// What goes in a package: which records (all when `None`) and which
/// fields or grid columns ("Grid.Column") to leave out.
pub struct PackageChoice<'a> {
	pub name: &'a str,
	pub records: Option<&'a [String]>,
	pub leave_out: &'a [String],
}

impl PackageChoice<'_> {
	fn out(&self, name: &str) -> bool {
		self.leave_out.iter().any(|n| n.eq_ignore_ascii_case(name))
	}
}

impl Project {
	/// A form's records as an Epi Info 7 data package (deleted ones left out).
	pub fn package_form(
		&self,
		form: &Form,
		choice: &PackageChoice<'_>,
	) -> Result<crate::edp7::DataPackage, DataError> {
		let page = |id: i64| {
			form.pages.iter().position(|p| p.page_id == id).map(|i| i as u32 + 1)
		};
		let fields: Vec<&StoredField> = form
			.fields
			.iter()
			.filter(|f| f.def.kind.has_data() && !choice.out(&f.def.name))
			.collect();
		let wanted = |gid: &str| choice.records.is_none_or(|r| r.iter().any(|g| g == gid));
		let mut all = self.load_all(form)?;
		let mut records = Vec::new();
		for (gid, info) in self.save_info(form)? {
			if info.status == 0 || !wanted(&gid) {
				continue;
			}
			let values = all.remove(&gid).unwrap_or_default();
			records.push(package_record(&gid, &info, &values, &fields));
		}
		let ids: Vec<&str> = records.iter().map(|r| r.id.as_str()).collect();
		let mut grids = Vec::new();
		for g in form.fields.iter().filter(|f| f.def.kind == FieldType::Grid) {
			if !choice.out(&g.def.name) {
				grids.push(self.package_grid(form, g, choice, &ids)?);
			}
		}
		let form_out = crate::edp7::PackageForm {
			name: form.name.clone(),
			fields: fields
				.iter()
				.map(|f| crate::edp7::PackageFieldInfo {
					name: f.def.name.clone(),
					field_type: cdc_type(f.def.kind).into(),
					page: page(f.page_id),
				})
				.collect(),
			records,
			grids,
		};
		let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
		let now = DateTime { seconds: now.map_or(0, |d| d.as_secs() as i64) };
		let (date, (h, m, s)) = (now.date(), now.time());
		Ok(crate::edp7::DataPackage {
			name: choice.name.into(),
			// Epi Info 7's version, so its unpackager takes the package as its own
			version: "7.2.0.0".into(),
			created: format!("{date}T{h:02}:{m:02}:{s:02}"),
			id: new_guid(),
			forms: vec![form_out],
		})
	}

	/// A grid's columns and rows for a data package, without the ones left out.
	fn package_grid(
		&self,
		form: &Form,
		g: &StoredField,
		choice: &PackageChoice<'_>,
		ids: &[&str],
	) -> Result<PackageGrid, DataError> {
		let cols: Vec<&GridColumn> =
			g.def.grid
				.iter()
				.filter(|c| !choice.out(&format!("{}.{}", g.def.name, c.name)))
				.collect();
		let mut out = PackageGrid {
			name: g.def.name.clone(),
			columns: cols
				.iter()
				.map(|c| crate::edp7::PackageFieldInfo {
					name: c.name.clone(),
					field_type: cdc_type(c.kind).into(),
					page: None,
				})
				.collect(),
			records: Vec::new(),
		};
		let Some(table) = self.db.table(&grid_table(form, g.page_id, &g.def.name))? else {
			return Ok(out);
		};
		let names: String = cols.iter().map(|c| format!(", {}", q(&c.name))).collect();
		let sql = format!(
			"SELECT UniqueRowId, GlobalRecordId, FKEY{names} FROM {} WHERE COALESCE(RECSTATUS, 1) <> 0 ORDER BY UniqueKey",
			q(&table)
		);
		for row in self.db.rows(&sql, &[])? {
			let fkey = row[2].text().unwrap_or_default();
			if !ids.contains(&fkey.as_str()) {
				continue;
			}
			out.records.push(crate::edp7::PackageGridRecord {
				id: row[1].text().unwrap_or_default(),
				unique_row_id: row[0].text().unwrap_or_default(),
				fkey,
				values: cols
					.iter()
					.zip(&row[3..])
					.filter_map(|(c, v)| {
						let value = stored_value(c.kind, v.clone());
						let text = package_text(c.kind, &value)?;
						Some(crate::edp7::PackageValue {
							name: c.name.clone(),
							text,
						})
					})
					.collect(),
			});
		}
		Ok(out)
	}
}

/// One record: its save details as ticks, and the values it has.
fn package_record(
	gid: &str,
	info: &SaveInfo,
	values: &[(String, FieldValue)],
	fields: &[&StoredField],
) -> PackageRecord {
	let ticks_of = |t: &Option<String>| t.as_deref().and_then(DateTime::parse).map(to_ticks);
	let values = fields
		.iter()
		.filter_map(|f| {
			let (_, v) =
				values.iter().find(|(n, _)| n.eq_ignore_ascii_case(&f.def.name))?;
			let text = package_text(f.def.kind, v)?;
			Some(crate::edp7::PackageValue { name: f.def.name.clone(), text })
		})
		.collect();
	PackageRecord {
		id: gid.into(),
		fkey: info.fkey.clone(),
		rec_status: info.status,
		first_save_user: info.first_who.clone(),
		first_save_time: ticks_of(&info.first_time),
		last_save_user: info.last_who.clone(),
		last_save_time: ticks_of(&info.last_time),
		values,
	}
}
