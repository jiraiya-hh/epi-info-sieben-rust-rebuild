use super::log::{self, Record};
use super::{encode, family, send};
use crate::db::{Db, Val};
use crate::project::{logon, now_text, Form, Project};
use crate::{vals, DataError};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

// DifferingFields contains a JSON array for open reports. A resolved report
// keeps its clinic snapshot and the selected answers for acknowledgement.
const RESOLVED: &str = "resolved";

#[derive(Clone)]
pub struct Conflict {
	pub form: String,
	pub id: String,
	/// The record it belongs to is deleted or missing at the base.
	pub parent_missing: bool,
	pub clinic: String,
	pub reported_at: String,
	copy_id: String,
	design: Arc<Form>,
	local: Record,
	base: Option<Record>,
}

impl Conflict {
	pub fn fields(&self) -> Vec<(&str, Option<String>, Option<String>)> {
		let base = self.base.as_ref().map(|r| &r.answers);
		let names: BTreeSet<_> = self
			.local
			.answers
			.keys()
			.chain(base.into_iter().flat_map(BTreeMap::keys))
			.collect();
		let mut fields: Vec<_> = names
			.into_iter()
			.map(|name| {
				(
					name.as_str(),
					base.and_then(|values| values.get(name))
						.and_then(Val::text),
					self.local.answers.get(name).and_then(Val::text),
				)
			})
			.collect();
		let names: BTreeSet<_> = self
			.local
			.grids
			.keys()
			.chain(self.base.iter().flat_map(|r| r.grids.keys()))
			.collect();
		fields.extend(names.into_iter().map(|name| {
			let show = |record| {
				grid_text(log::grid_rows(record, name), &self.design, name)
			};
			(name.as_str(), show(self.base.as_ref()), show(Some(&self.local)))
		}));
		fields
	}

	/// None means there is no server record for this ID.
	pub fn base_deleted(&self) -> Option<bool> {
		self.base.as_ref().map(|record| record.status == 0)
	}
}

/// A grid's rows to read, one on each line, with the headings of the form.
fn grid_text(rows: &[log::GridRow], form: &Form, name: &str) -> Option<String> {
	if rows.is_empty() {
		return None;
	}
	let columns = form.field(name).map_or(&[][..], |field| field.def.grid.as_slice());
	let lines = rows
		.iter()
		.enumerate()
		.map(|(i, row)| {
			let mut cells: Vec<_> = row
				.cells
				.iter()
				.filter_map(|(name, val)| {
					let at = columns.iter().position(|c| c.name == *name);
					let heading = at.map_or(name, |index| &columns[index].text);
					Some((
						at.unwrap_or(usize::MAX),
						format!("{heading}: {}", val.text()?),
					))
				})
				.collect();
			cells.sort_by_key(|(at, _)| *at);
			let cells = cells
				.into_iter()
				.map(|(_, text)| text)
				.collect::<Vec<_>>()
				.join("; ");
			format!("{}. {cells}", i + 1)
		})
		.collect::<Vec<_>>();
	Some(lines.join("\n"))
}

impl Project {
	/// A number that changes when another program has written into this file.
	pub fn file_version(&self) -> Result<i64, DataError> {
		Ok(self.db.value("PRAGMA data_version", &[])?.int().unwrap_or(0))
	}

	/// Records from clinics that wait for a decision, in all forms.
	pub fn conflict_count(&self) -> Result<usize, DataError> {
		if !self.db.has_table("SiebenConflicts")? {
			return Ok(0);
		}
		Ok(self.db
			.value(
				"SELECT COUNT(*) FROM SiebenConflicts WHERE DifferingFields <> ?1",
				&vals![RESOLVED],
			)?
			.int()
			.unwrap_or(0) as usize)
	}

	/// Those records, form by form.
	pub fn conflicts(&self) -> Result<Vec<Conflict>, DataError> {
		if !self.db.has_table("SiebenConflicts")? {
			return Ok(Vec::new());
		}
		let tx = self.db.begin_reading()?;
		let mut conflicts = Vec::new();
		for name in self.form_names()? {
			self.conflicts_in(&name, &mut conflicts)?;
		}
		tx.commit()?;
		Ok(conflicts)
	}

	fn conflicts_in(&self, name: &str, found: &mut Vec<Conflict>) -> Result<(), DataError> {
		let rows = self.db.rows(
			"SELECT GlobalRecordId, CopyId, CopyName, LocalAnswers, ReportedAt FROM SiebenConflicts
			WHERE Form = ?1 AND DifferingFields <> ?2 ORDER BY ReportedAt, GlobalRecordId, CopyId",
			&vals![name, RESOLVED],
		)?;
		if rows.is_empty() {
			return Ok(());
		}
		let forms = family::family(self, name)?;
		let form = Arc::new(self.load_form(name)?);
		let ids = rows.iter().filter_map(|r| r[0].text());
		let records = log::read_selected(&self.db, &form, ids, false)?;
		let locals: Vec<Record> = rows
			.iter()
			.map(|row| log::decode(&row[3])?.ok_or_else(stale))
			.collect::<Result<_, _>>()?;
		let parents = locals.iter().filter_map(|r| r.fkey.clone()).collect();
		let there = family::alive(&self.db, &forms, &parents, false)?;
		found.extend(rows.into_iter().zip(locals).map(|(row, local)| {
			let id = row[0].text().unwrap_or_default();
			Conflict {
				form: name.to_string(),
				design: form.clone(),
				parent_missing: local
					.fkey
					.as_ref()
					.is_some_and(|p| !there.contains(p)),
				base: records.get(&id).cloned(),
				id,
				copy_id: row[1].text().unwrap_or_default(),
				clinic: row[2].text().unwrap_or_default(),
				local,
				reported_at: row[4].text().unwrap_or_default(),
			}
		}));
		Ok(())
	}

	/// Lock the record before the report, in the same order as a send.
	pub fn resolve_conflict(
		&self,
		conflict: &Conflict,
		use_clinic: bool,
	) -> Result<(), DataError> {
		let tx = self.db.begin_writing()?;
		let current_form = self.load_form(&conflict.form)?;
		super::design::check_supported(self, std::slice::from_ref(&current_form))?;
		let current = log::read_selected(
			&self.db,
			&current_form,
			std::iter::once(conflict.id.clone()),
			true,
		)?
		.remove(&conflict.id);
		let report = self.db.rows(
			&format!(
				"SELECT LocalAnswers FROM SiebenConflicts WHERE Form = ?1 AND GlobalRecordId = ?2
				AND CopyId = ?3 AND DifferingFields <> ?4{}",
				self.db.locking(" FOR UPDATE")
			),
			&vals![&conflict.form, &conflict.id, &conflict.copy_id, RESOLVED],
		)?;
		if current != conflict.base
			|| report
				.first()
				.map(|r| log::decode(&r[0]))
				.transpose()?
				.flatten()
				.as_ref() != Some(&conflict.local)
		{
			return Err(stale());
		}
		let chosen = if use_clinic {
			check_grids(&conflict.local, &current_form)?;
			let attempt =
				Record { saved_at: Some(now_text()), ..conflict.local.clone() };
			if !send::write_record(
				self,
				&current_form,
				&format!("{}: {}", conflict.clinic, logon()),
				&conflict.id,
				current.as_ref(),
				&attempt,
			)? {
				return Err(stale());
			}
			Some(attempt)
		} else {
			current
		};
		self.db.exec(
			"UPDATE SiebenConflicts SET DifferingFields = ?1, ServerAnswers = ?2
			WHERE Form = ?3 AND GlobalRecordId = ?4 AND CopyId = ?5",
			&vals![
				RESOLVED,
				chosen.as_ref().map(encode).transpose()?,
				&conflict.form,
				&conflict.id,
				&conflict.copy_id
			],
		)?;
		tx.commit()
	}
}

/// The clinic's rows go in whole: refuse them when a column they fill is gone.
fn check_grids(record: &Record, form: &Form) -> Result<(), DataError> {
	for (name, rows) in &record.grids {
		let columns = form.field(name).map_or(&[][..], |f| f.def.grid.as_slice());
		let mut cells = rows.iter().flat_map(|row| row.cells.keys());
		if let Some(gone) = cells.find(|cell| !columns.iter().any(|c| c.name == **cell)) {
			return Err(DataError::Format(format!(
				"The form no longer has the grid column {name}.{gone}."
			)));
		}
	}
	Ok(())
}

fn stale() -> DataError {
	DataError::Format("The record or report changed. Open it again before deciding.".into())
}

type Resolutions = BTreeMap<String, (Record, Option<Record>)>;

pub(super) fn resolutions(db: &Db, form: &str, copy: &str) -> Result<Resolutions, DataError> {
	let mut resolved = BTreeMap::new();
	if db.has_table("SiebenConflicts")? {
		for row in db.rows(
			"SELECT GlobalRecordId, LocalAnswers, ServerAnswers FROM SiebenConflicts
			WHERE Form = ?1 AND CopyId = ?2 AND DifferingFields = ?3",
			&vals![form, copy, RESOLVED],
		)? {
			if let Some(local) = log::decode(&row[1])? {
				resolved.insert(
					row[0].text().unwrap_or_default(),
					(local, log::decode(&row[2])?),
				);
			}
		}
	}
	Ok(resolved)
}

pub(super) fn apply_resolution(
	project: &Project,
	form: &Form,
	id: &str,
	local: &Record,
	chosen: Option<&Record>,
) -> Result<(), DataError> {
	let deleted = Record { status: 0, ..local.clone() };
	send::write_record(project, form, &logon(), id, Some(local), chosen.unwrap_or(&deleted))?;
	Ok(())
}
