//! Keeping a project's data safe and moving it about, for field teams:
//! a dated backup copy, records brought in from a copy of the project on
//! another laptop, and the records as people read them (for Excel).

use super::*;
use crate::{Column, ColumnData, Dataset};
use std::collections::HashMap;

/// When each backup was made and where it went (one row per backup).
const BACKUPS: &str =
	"CREATE TABLE IF NOT EXISTS metaBackups (Time TEXT NOT NULL, Location TEXT NOT NULL);";

/// How to handle matching and new GlobalRecordIds when importing one form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportRules {
	pub update_matches: bool,
	pub append_new: bool,
}

/// What bringing in records did to one form.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FormMerge {
	pub form: String,
	/// Records this project did not have.
	pub added: usize,
	/// Matching records overwritten by the selected rule.
	pub updated: usize,
	/// Records skipped by the selected rule.
	pub kept: usize,
	/// Fields only the other copy has (or of another type): not brought in.
	pub fields_left_out: Vec<String>,
	/// Records left out because a unique field's value (an ID) is already
	/// used by another record here, e.g. "PatientID X1": the same person
	/// entered on two laptops. Still in the other file; resolve by hand.
	pub clashes: Vec<String>,
}

impl FormMerge {
	pub fn skipped(&self) -> usize {
		self.kept + self.clashes.len()
	}
}

/// What bringing in records did, form by form.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MergeReport {
	pub forms: Vec<FormMerge>,
	/// Forms only the other copy has: not brought in.
	pub forms_left_out: Vec<String>,
}

impl MergeReport {
	/// One plain paragraph for the person who pressed the button.
	pub fn summary(&self) -> String {
		let mut parts: Vec<String> = self
			.forms
			.iter()
			.map(|f| {
				let mut s = format!(
					"{}: {} added, {} updated, {} already here",
					f.form, f.added, f.updated, f.kept
				);
				if !f.fields_left_out.is_empty() {
					s += &format!(
						" (left out: {})",
						f.fields_left_out.join(", ")
					);
				}
				if !f.clashes.is_empty() {
					s += &format!(
						". Not brought in, the ID is already used here (check for duplicates): {}",
						f.clashes.join(", ")
					);
				}
				s
			})
			.collect();
		if !self.forms_left_out.is_empty() {
			parts.push(format!(
				"Forms not in this project, left out: {}",
				self.forms_left_out.join(", ")
			));
		}
		parts.join(". ")
	}
}

/// SQL for the compatible grid tables of a pair of forms. Grid row IDs and
/// deletion marks travel with the parent; UniqueKey is local entry order.
struct GridCopy {
	read: String,
	clear: String,
	insert: String,
	/// Columns only this project has: (read them by row, write one back).
	own: Option<(String, String)>,
}

impl GridCopy {
	/// Which columns go from one grid (table, design) to the other. Columns
	/// with answers that have no place there are added to `left_out`. None if
	/// one of the two has no table that can be copied.
	fn prepare(
		src: &Db,
		dst: &Db,
		from: (&str, &FieldDef),
		to: (&str, &FieldDef),
		left_out: &mut Vec<String>,
	) -> Result<Option<Self>, DataError> {
		let (Some(table), Some(local)) = (src.table(from.0)?, dst.table(to.0)?) else {
			return Ok(None);
		};
		let columns = src.columns(&table)?;
		let target = dst.columns(&local)?;
		let mut read = Vec::new();
		let mut write = Vec::new();
		for name in ["UniqueRowId", "GlobalRecordId", "RECSTATUS", "FKEY"] {
			let (Some(src), Some(dst)) =
				(column_name(&columns, name), column_name(&target, name))
			else {
				return Ok(None);
			};
			read.push(q(src));
			write.push(q(dst));
		}
		if column_name(&columns, "UniqueKey").is_none()
			|| from.1.grid.iter().any(|c| column_name(&columns, &c.name).is_none())
		{
			return Ok(None);
		}
		for name in &columns {
			if name.eq_ignore_ascii_case("UniqueKey") || read.contains(&q(name)) {
				continue;
			}
			let col = from.1.grid.iter().find(|c| c.name.eq_ignore_ascii_case(name));
			let compatible = col.is_some_and(|c| {
				to.1.grid.iter().any(|t| super::fields::same_grid_column(c, t))
			});
			if let Some(dest) = column_name(&target, name).filter(|_| compatible) {
				read.push(q(name));
				write.push(q(dest));
			} else if holds_answers(src, &table, name, col.is_none())? {
				let heading = col.map_or(name, |c| &c.text);
				left_out.push(format!("{}.{heading}", from.1.name));
			}
		}
		let marks =
			(1..=write.len()).map(|n| format!("?{n}")).collect::<Vec<_>>().join(", ");
		Ok(Some(Self {
			read: format!(
				"SELECT {} FROM {} WHERE FKEY = ?1 ORDER BY UniqueKey",
				read.join(", "),
				q(&table)
			),
			own: own_cells(&local, &target, &write),
			clear: format!("DELETE FROM {} WHERE FKEY = ?1", q(&local)),
			insert: format!(
				"INSERT INTO {} ({}) VALUES ({marks})",
				q(&local),
				write.join(", ")
			),
		}))
	}

	fn copy(&self, src: &Db, dst: &Db, gid: &str) -> Result<(), DataError> {
		let rows = src.rows(&self.read, &vals![gid])?;
		let own = match &self.own {
			Some((read, _)) => dst.rows(read, &vals![gid])?,
			None => Vec::new(),
		};
		dst.exec(&self.clear, &vals![gid])?;
		for row in rows {
			dst.exec(&self.insert, &row)?;
		}
		for (cells, (_, write)) in
			own.iter().flat_map(|row| Some(row).zip(self.own.as_ref()))
		{
			dst.exec(write, cells)?;
		}
		Ok(())
	}
}

/// Has a grid's column any answer? Rows marked as deleted count too, but not
/// (`active_only`) for a column that is no longer in the form.
fn holds_answers(db: &Db, table: &str, column: &str, active_only: bool) -> Result<bool, DataError> {
	let active = if active_only { " AND COALESCE(RECSTATUS, 1) <> 0" } else { "" };
	let sql = format!(
		"SELECT 1 FROM {} WHERE {} IS NOT NULL{active} LIMIT 1",
		q(table),
		q(column)
	);
	Ok(db.row(&sql, &[])?.is_some())
}

/// The statements that carry a grid's cells in columns the other project does
/// not have over to the rows that replace them.
fn own_cells(table: &str, columns: &[String], copied: &[String]) -> Option<(String, String)> {
	let own: Vec<String> = columns
		.iter()
		.filter(|name| !name.eq_ignore_ascii_case("UniqueKey"))
		.map(|name| q(name))
		.filter(|name| !copied.contains(name))
		.collect();
	let sets: Vec<String> =
		own.iter().enumerate().map(|(i, name)| format!("{name} = ?{}", i + 2)).collect();
	(!own.is_empty()).then(|| {
		let table = q(table);
		(
			format!(
				"SELECT UniqueRowId, {} FROM {table} WHERE FKEY = ?1",
				own.join(", ")
			),
			format!("UPDATE {table} SET {} WHERE UniqueRowId = ?1", sets.join(", ")),
		)
	})
}

fn column_name<'a>(columns: &'a [String], name: &str) -> Option<&'a str> {
	columns.iter().find(|c| c.eq_ignore_ascii_case(name)).map(String::as_str)
}

/// How a record was saved: deleted mark, parent link, who and when.
pub(super) struct SaveInfo {
	pub(super) status: i64,
	pub(super) fkey: Option<String>,
	pub(super) first_who: Option<String>,
	pub(super) first_time: Option<String>,
	pub(super) last_who: Option<String>,
	pub(super) last_time: Option<String>,
}

fn opt(v: &Option<String>) -> Val {
	v.as_ref().map_or(Val::Null, |s| Val::Text(s.clone()))
}

/// The other copy was saved later than this one.
fn newer(theirs: &Option<String>, mine: &Option<String>) -> bool {
	let at = |t: &Option<String>| t.as_deref().and_then(crate::DateTime::parse);
	match (at(theirs), at(mine)) {
		(Some(a), Some(b)) => a.seconds > b.seconds,
		(Some(_), None) => true,
		_ => false,
	}
}

/// A column of dates, or of dates with a time. `None` if it holds anything
/// else, such as a date that does not exist: that stays as it was typed.
fn dates(values: &[FieldValue]) -> Option<ColumnData> {
	let kept = || values.iter().filter(|v| !matches!(v, FieldValue::Missing));
	kept().next()?;
	if kept().all(|v| matches!(v, FieldValue::Date(_))) {
		let day = |v: &FieldValue| match v {
			FieldValue::Date(d) => Some(*d),
			_ => None,
		};
		return Some(ColumnData::Date(values.iter().map(day).collect()));
	}
	if kept().all(|v| matches!(v, FieldValue::DateTime(_))) {
		let time = |v: &FieldValue| match v {
			FieldValue::DateTime(d) => Some(*d),
			_ => None,
		};
		return Some(ColumnData::DateTime(values.iter().map(time).collect()));
	}
	None
}

/// A value as a person reads it: Yes/No, an option's or list's label.
fn readable(def: &FieldDef, v: &FieldValue) -> Option<String> {
	Some(match v {
		FieldValue::Missing | FieldValue::Image(_) => return None,
		FieldValue::Bool(b) => if *b { "Yes" } else { "No" }.to_string(),
		FieldValue::Choice(i) => {
			def.choices.get(*i as usize).cloned().unwrap_or_else(|| i.to_string())
		}
		FieldValue::Text(t) if def.kind == FieldType::CommentLegal => def
			.choices
			.iter()
			.find(|c| comment_code(c) == t)
			.cloned()
			.unwrap_or_else(|| t.clone()),
		FieldValue::Text(t) => t.clone(),
		FieldValue::Number(x) => crate::number_text(*x),
		FieldValue::Date(d) => d.to_string(),
		FieldValue::DateTime(d) => d.to_string(),
	})
}

impl Project {
	/// Copy the whole project to `to`, a new file. The copy is consistent
	/// even while the project is open (SQLite VACUUM INTO), and the time
	/// is remembered as the last backup.
	pub fn backup_to(&self, to: &Path) -> Result<(), DataError> {
		if self.db.is_pg() {
			return Err(DataError::Format(
				"a project on a server is backed up on the server (pg_dump)".into(),
			));
		}
		if to.exists() {
			return Err(DataError::Format(format!(
				"{} already exists; choose another name",
				to.display()
			)));
		}
		let target = to.display().to_string().replace('\'', "''");
		self.db.batch(&format!("VACUUM INTO '{target}'"))?;
		self.db.batch(BACKUPS)?;
		self.db.exec(
			"INSERT INTO metaBackups (Time, Location) VALUES (?1, ?2)",
			&vals![now_text(), to.display().to_string()],
		)?;
		Ok(())
	}

	/// When the project was last backed up; None if never.
	pub fn last_backup(&self) -> Result<Option<crate::DateTime>, DataError> {
		if self.db.table("metaBackups")?.is_none() {
			return Ok(None);
		}
		let times = self.db.rows("SELECT Time FROM metaBackups", &[])?;
		Ok(times.iter()
			.filter_map(|r| r[0].text().and_then(|t| crate::DateTime::parse(&t)))
			.max_by_key(|d| d.seconds))
	}

	/// Bring in the records of `other`, a copy of this project used on
	/// another laptop. Forms match by name, records by GlobalRecordId (so
	/// bringing in the same file twice adds nothing); a record both have
	/// takes the copy saved last. All or nothing: one transaction.
	pub fn merge_from(&self, other: &Project) -> Result<MergeReport, DataError> {
		self.merge_with(other, true)
	}

	/// [`Self::merge_from`]; `update`: false leaves records this project
	/// already has as they are (only new ones come in).
	pub fn merge_with(&self, other: &Project, update: bool) -> Result<MergeReport, DataError> {
		let tx = self.db.begin()?;
		let report = self.merge_all(other, update)?;
		tx.commit()?;
		Ok(report)
	}

	/// What [`Self::merge_with`] would do, without changing anything.
	pub fn preview_merge(
		&self,
		other: &Project,
		update: bool,
	) -> Result<MergeReport, DataError> {
		let _tx = self.db.begin()?;
		self.merge_all(other, update)
	}

	pub(super) fn merge_all(
		&self,
		other: &Project,
		update: bool,
	) -> Result<MergeReport, DataError> {
		let mine = self.form_names()?;
		let names = other.form_names()?;
		let mut report = MergeReport::default();
		// Make every target view before resolving a Related field by name.
		for name in &names {
			if !mine.iter().any(|local| local.eq_ignore_ascii_case(name)) {
				self.create_form(name)?;
			}
		}
		for name in names {
			let from = other.form(&name)?;
			let existing = mine.iter().find(|local| local.eq_ignore_ascii_case(&name));
			let local = existing.unwrap_or(&name);
			let to = self.form(local)?;
			if existing.is_none() {
				self.copy_design(other, &from, &to)?;
			} else {
				self.merge_links(&from, &to)?;
			}
			report.forms.push(self.merge_form(
				&self.form(local)?,
				other,
				&from,
				None,
				update,
			)?);
		}
		Ok(report)
	}

	/// Run the same record checks and writes as the import, then roll them back.
	pub fn preview_import(
		&self,
		target: &str,
		source: &Project,
		form: &str,
		rules: ImportRules,
	) -> Result<FormMerge, DataError> {
		let _tx = self.db.begin()?;
		self.import_form(target, source, form, rules)
	}

	/// Keep a backup before applying the preview. If the counts or skipped
	/// fields/IDs have changed, roll back and require a fresh preview.
	pub fn apply_import(
		&self,
		source: &Project,
		form: &str,
		rules: ImportRules,
		preview: &FormMerge,
		backup: &Path,
	) -> Result<FormMerge, DataError> {
		self.backup_to(backup)?;
		let tx = self.db.begin()?;
		let result = self.import_form(&preview.form, source, form, rules)?;
		if result != *preview {
			return Err(DataError::Format(
				"The destination changed. Preview the import again.".into(),
			));
		}
		tx.commit()?;
		Ok(result)
	}

	fn import_form(
		&self,
		target: &str,
		source: &Project,
		form: &str,
		rules: ImportRules,
	) -> Result<FormMerge, DataError> {
		self.merge_form(&self.form(target)?, source, &source.form(form)?, Some(rules), true)
	}

	fn merge_links(&self, from: &Form, to: &Form) -> Result<(), DataError> {
		for link in from.fields.iter().filter(|f| f.def.kind == FieldType::Related) {
			if let Some(local) = to.field(&link.def.name) {
				if local.def.kind == FieldType::Related
					&& local.def
						.related
						.as_ref()
						.zip(link.def.related.as_ref())
						.is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
				{
					continue;
				}
				return Err(DataError::Format(format!(
					"{}.{} opens a different form here",
					to.name, link.def.name
				)));
			}
			let page = from
				.pages
				.iter()
				.find(|p| p.page_id == link.page_id)
				.and_then(|source| {
					to.pages.iter()
						.find(|p| p.name.eq_ignore_ascii_case(&source.name))
				})
				.ok_or_else(|| {
					DataError::Format(format!(
						"{}.{} needs its original page",
						to.name, link.def.name
					))
				})?;
			self.create_field(&to.name, page.page_id, &link.def, None)?;
		}
		Ok(())
	}

	/// Keep design properties, replacing only IDs and table references made here.
	fn copy_properties(
		&self,
		other: &Project,
		table: &str,
		id: &str,
		pair: (i64, i64),
		skip: &[&str],
	) -> Result<(), DataError> {
		let source =
			other.db.table(table)?
				.ok_or_else(|| DataError::Format(format!("missing {table}")))?;
		let dest =
			self.db.table(table)?
				.ok_or_else(|| DataError::Format(format!("missing {table}")))?;
		let available = self.db.columns(&dest)?;
		let mut cols = Vec::new();
		let mut sets = Vec::new();
		for c in other.db.columns(&source)? {
			if c.eq_ignore_ascii_case(id)
				|| skip.iter().any(|n| c.eq_ignore_ascii_case(n))
			{
				continue;
			}
			let local = available
				.iter()
				.find(|s| s.eq_ignore_ascii_case(&c))
				.ok_or_else(|| {
					DataError::Format(format!(
						"cannot copy {table}.{c} into this project"
					))
				})?;
			cols.push(q(&c));
			sets.push(format!("{} = ?{}", q(local), cols.len()));
		}
		let sql = format!("SELECT {} FROM {} WHERE {id} = ?1", cols.join(", "), q(&source));
		let mut row = other.db.row(&sql, &vals![pair.0])?.ok_or_else(|| {
			DataError::Format(format!("missing {table} row {}", pair.0))
		})?;
		row.push(Val::Int(pair.1));
		self.db.exec(
			&format!(
				"UPDATE {} SET {} WHERE {id} = ?{}",
				q(&dest),
				sets.join(", "),
				row.len()
			),
			&row,
		)?;
		Ok(())
	}

	/// Copy another project's pages, fields and rules into a new, empty form.
	fn copy_design(&self, other: &Project, from: &Form, to: &Form) -> Result<(), DataError> {
		self.copy_properties(
			other,
			"metaViews",
			"ViewId",
			(from.view_id, to.view_id),
			&[],
		)?;
		let count =
			other.db.value(
				"SELECT COUNT(*) FROM metaFields WHERE ViewId = ?1",
				&vals![from.view_id],
			)?
			.int();
		if count != Some(from.fields.len() as i64) || from.pages.is_empty() {
			return Err(DataError::Format(format!(
				"{} has an unsupported form design",
				from.name
			)));
		}
		for (i, page) in from.pages.iter().enumerate() {
			let local = if i == 0 {
				to.pages[0].page_id
			} else {
				self.create_page(&to.name, &page.name)?.page_id
			};
			self.copy_properties(
				other,
				"metaPages",
				"PageId",
				(page.page_id, local),
				&["ViewId"],
			)?;
			for f in from.fields.iter().filter(|f| f.page_id == page.page_id) {
				self.check_design_tables(to, local, &f.def)?;
				let added = self.create_field(&to.name, local, &f.def, None)?;
				self.copy_properties(
					other,
					"metaFields",
					"FieldId",
					(f.field_id, added.field_id),
					&[
						"PageId",
						"ViewId",
						"DataTableName",
						"SourceTableName",
						"TextColumnName",
						"CodeColumnName",
						"RelatedViewId",
						"SourceFieldId",
						"RelateCondition",
					],
				)?;
			}
		}
		if other.db.has_table("metaRules")? {
			self.ensure_rules()?;
			for r in other.rules(from)? {
				self.put_rule(
					to.view_id,
					&r.field,
					r.kind,
					&r.expression,
					&r.message,
				)?;
			}
		}
		Ok(())
	}

	/// The designer replaces generated choice tables. A merge must never replace
	/// an unrelated table that happens to have the same generated name.
	fn check_design_tables(
		&self,
		form: &Form,
		page: i64,
		f: &FieldDef,
	) -> Result<(), DataError> {
		let prefix = format!("code{}{}", form.name, f.name);
		let mut names = Vec::new();
		if matches!(
			f.kind,
			FieldType::Codes | FieldType::LegalValues | FieldType::CommentLegal
		) {
			names.push(prefix.clone());
		}
		if f.kind == FieldType::Grid {
			names.push(grid_table(form, page, &f.name));
			names.extend(f
				.grid
				.iter()
				.filter(|c| c.kind == FieldType::LegalValues)
				.map(|c| format!("{prefix}{}", c.name)));
		}
		for name in names {
			if self.db.has_table(&name)? {
				return Err(DataError::Format(format!(
					"cannot import {}.{}: table {name} already exists",
					form.name, f.name
				)));
			}
		}
		Ok(())
	}

	fn check_linked_clash(&self, from: &Form, gid: &str, clash: &str) -> Result<(), DataError> {
		for child in from.fields.iter().filter_map(|f| f.def.related.as_deref()) {
			if self.children(child, gid)? > 0 {
				return Err(DataError::Format(format!(
					"{}: {clash} conflicts with a local record and has linked records in {child}", from.name
				)));
			}
		}
		Ok(())
	}

	/// Bring another copy's records into a form. Fields and grids that do not match
	/// are left out and named, and a record whose unique value is already used here
	/// is listed as a clash, not written. `rules` says what to do with new and
	/// matching records; without rules (`update`), a newer copy of a record here
	/// replaces it.
	fn merge_form(
		&self,
		to: &Form,
		other: &Project,
		from: &Form,
		rules: Option<ImportRules>,
		// without rules: a newer copy of a record here replaces it
		update: bool,
	) -> Result<FormMerge, DataError> {
		let mut m = FormMerge { form: to.name.clone(), ..Default::default() };
		let mut common = Vec::new();
		for f in from.fields.iter().filter(|f| f.def.kind.has_data()) {
			match to.field(&f.def.name) {
				Some(t) if t.def.kind == f.def.kind => {
					common.push(t.def.name.clone())
				}
				_ => m.fields_left_out.push(f.def.name.clone()),
			}
		}
		let mut grids = Vec::new();
		for f in from.fields.iter().filter(|f| f.def.kind == FieldType::Grid) {
			let target =
				to.field(&f.def.name).filter(|t| t.def.kind == FieldType::Grid);
			let plan = match target {
				Some(t) => GridCopy::prepare(
					&other.db,
					&self.db,
					(&grid_table(from, f.page_id, &f.def.name), &f.def),
					(&grid_table(to, t.page_id, &t.def.name), &t.def),
					&mut m.fields_left_out,
				)?,
				None => None,
			};
			match plan {
				Some(plan) => grids.push(plan),
				None => m.fields_left_out.push(f.def.name.clone()),
			}
		}
		if rules.is_some() && common.is_empty() && grids.is_empty() {
			return Err(DataError::Format(
				"The forms have no compatible data fields.".into(),
			));
		}
		let ours: HashMap<String, SaveInfo> = self.save_info(to)?.into_iter().collect();
		let values = other.load_all(from)?;
		for (gid, info) in other.save_info(from)? {
			let existing = ours.get(&gid);
			if rules.is_some_and(|r| {
				if existing.is_some() {
					!r.update_matches
				} else {
					!r.append_new
				}
			}) {
				m.kept += 1;
				continue;
			}
			let vals: Vec<(String, FieldValue)> = values
				.get(&gid)
				.into_iter()
				.flatten()
				.filter_map(|(n, v)| {
					let n = common
						.iter()
						.find(|c| c.eq_ignore_ascii_case(n))?;
					Some((n.clone(), v.clone()))
				})
				.collect();
			if let Some(clash) = self.unique_clash(to, &gid, &vals)? {
				if rules.is_none() {
					other.check_linked_clash(from, &gid, &clash)?;
				}
				m.clashes.push(clash);
				continue;
			}
			match existing {
				None => {
					self.insert_copy(to, &gid, &info)?;
					self.write_values(to, &gid, &vals)?;
					m.added += 1;
				}
				Some(mine)
					if rules.is_some()
						|| (update
							&& newer(
								&info.last_time,
								&mine.last_time,
							)) =>
				{
					self.write_values(to, &gid, &vals)?;
					self.set_save_info(to, &gid, &info)?;
					m.updated += 1;
				}
				Some(_) => {
					m.kept += 1;
					continue;
				}
			}
			for grid in &grids {
				grid.copy(&other.db, &self.db, &gid)?;
			}
		}
		Ok(m)
	}

	/// Each record's save details, in entry order.
	pub(super) fn save_info(&self, form: &Form) -> Result<Vec<(String, SaveInfo)>, DataError> {
		let rows = self.db.rows(
			&format!(
				"SELECT GlobalRecordId, COALESCE(RECSTATUS, 1), FKEY, FirstSaveLogonName, FirstSaveTime, LastSaveLogonName, LastSaveTime FROM {} ORDER BY UniqueKey",
				q(&form.name)
			),
			&[],
		)?;
		Ok(rows.iter()
			.map(|r| {
				(
					txt(&r[0]),
					SaveInfo {
						status: r[1].int().unwrap_or(1),
						fkey: r[2].text(),
						first_who: r[3].text(),
						first_time: r[4].text(),
						last_who: r[5].text(),
						last_time: r[6].text(),
					},
				)
			})
			.collect())
	}

	/// A record from the other copy: same GlobalRecordId, parent link and
	/// save details, a new place at the end; empty page rows for values.
	pub(super) fn insert_copy(
		&self,
		form: &Form,
		gid: &str,
		s: &SaveInfo,
	) -> Result<(), DataError> {
		let table = q(&form.name);
		let (key_column, key_value) =
			if self.is_shared() {
				("", String::new())
			} else {
				("UniqueKey, ", format!("(SELECT COALESCE(MAX(UniqueKey), 0) + 1 FROM {table}), "))
			};
		self.db.exec(
			&format!(
				"INSERT INTO {table} ({key_column}RECSTATUS, GlobalRecordId, FKEY,
				FirstSaveLogonName, FirstSaveTime, LastSaveLogonName, LastSaveTime)
				VALUES ({key_value}?1, ?2, ?3, ?4, ?5, ?6, ?7)"
			),
			&[
				Val::Int(s.status),
				Val::Text(gid.to_string()),
				opt(&s.fkey),
				opt(&s.first_who),
				opt(&s.first_time),
				opt(&s.last_who),
				opt(&s.last_time),
			],
		)?;
		for p in &form.pages {
			self.db.exec(
				&format!(
					"INSERT INTO {} (GlobalRecordId) VALUES (?1)",
					q(&form.page_table(p.page_id))
				),
				&vals![gid],
			)?;
		}
		Ok(())
	}

	pub(super) fn set_save_info(
		&self,
		form: &Form,
		gid: &str,
		s: &SaveInfo,
	) -> Result<(), DataError> {
		self.db.exec(
			&format!(
				"UPDATE {} SET RECSTATUS = ?1, LastSaveLogonName = ?2, LastSaveTime = ?3, FKEY = ?5 WHERE GlobalRecordId = ?4",
				q(&form.name)
			),
			&[Val::Int(s.status), opt(&s.last_who), opt(&s.last_time), Val::Text(gid.to_string()), opt(&s.fkey)],
		)?;
		Ok(())
	}

	/// A unique field whose value another record here already has
	/// ("PatientID X1"), if any.
	pub(super) fn unique_clash(
		&self,
		form: &Form,
		gid: &str,
		vals: &[(String, FieldValue)],
	) -> Result<Option<String>, DataError> {
		for (name, v) in vals {
			let (Some(f), FieldValue::Text(text)) = (form.field(name), v) else {
				continue;
			};
			if !f.def.unique || text.trim().is_empty() {
				continue;
			}
			let used =
				self.db.value(
					&format!(
						"SELECT COUNT(*) FROM {} WHERE {} = ?1 AND GlobalRecordId <> ?2",
						q(&form.page_table(f.page_id)),
						q(name)
					),
					&vals![text, gid],
				)?
				.int()
				.unwrap_or(0);
			if used > 0 {
				return Ok(Some(format!("{name} {text}")));
			}
		}
		Ok(None)
	}

	/// The form's records (deleted ones left out) as people read them:
	/// Yes/No, option and list labels, numbers and dates; one column per
	/// field, in form order. For an Excel file to send on.
	pub fn readable_dataset(&self, form: &Form) -> Result<Dataset, DataError> {
		let all = self.load_all(form)?;
		let recs: Vec<_> = self.records(form)?.into_iter().filter(|r| !r.deleted).collect();
		let value = |r: &RecordId, name: &str| {
			all.get(&r.global_id)
				.and_then(|v| v.iter().find(|(n, _)| n == name))
				.map_or(FieldValue::Missing, |(_, v)| v.clone())
		};
		let fields = form
			.fields
			.iter()
			.filter(|f| f.def.kind.has_data() && f.def.kind != FieldType::Image);
		let columns = fields
			.map(|f| {
				let name = &f.def.name;
				let data = match f.def.kind {
					FieldType::Number => ColumnData::Number(
						recs.iter()
							.map(|r| match value(r, name) {
								FieldValue::Number(x) => Some(x),
								_ => None,
							})
							.collect(),
					),
					_ => {
						let values: Vec<_> = recs
							.iter()
							.map(|r| value(r, name))
							.collect();
						let words = |v| readable(&f.def, v);
						dates(&values).unwrap_or_else(|| {
							ColumnData::Text(
								values.iter().map(words).collect(),
							)
						})
					}
				};
				Column::new(name.clone(), data)
			})
			.collect();
		Ok(Dataset { columns })
	}
}
