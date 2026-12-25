use super::log::{self, Record};
use super::{encode, send};
use crate::db::{Db, Val};
use crate::project::{logon, now_text, Form, Project};
use crate::{vals, DataError};
use std::collections::{BTreeMap, BTreeSet};

// DifferingFields contains a JSON array for open reports. A resolved report
// keeps its clinic snapshot and the selected answers for acknowledgement.
const RESOLVED: &str = "resolved";

#[derive(Clone)]
pub struct Conflict {
	pub id: String,
	pub clinic: String,
	pub reported_at: String,
	copy_id: String,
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
		names.into_iter()
			.map(|name| {
				(
					name.as_str(),
					base.and_then(|values| values.get(name))
						.and_then(Val::text),
					self.local.answers.get(name).and_then(Val::text),
				)
			})
			.collect()
	}

	/// None means there is no server record for this ID.
	pub fn base_deleted(&self) -> Option<bool> {
		self.base.as_ref().map(|record| record.status == 0)
	}
}

impl Project {
	pub fn conflict_count(&self, form: &Form) -> Result<usize, DataError> {
		if !self.is_shared() || !self.db.has_table("SiebenConflicts")? {
			return Ok(0);
		}
		Ok(self.db.value(
			"SELECT COUNT(*) FROM SiebenConflicts WHERE Form = ?1 AND DifferingFields <> ?2",
			&vals![&form.name, RESOLVED],
		)?.int().unwrap_or(0) as usize)
	}

	pub fn conflicts(&self, form: &Form) -> Result<Vec<Conflict>, DataError> {
		if !self.is_shared() || !self.db.has_table("SiebenConflicts")? {
			return Ok(Vec::new());
		}
		let tx = self.db.begin()?;
		self.db.batch("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")?;
		let rows = self.db.rows(
			"SELECT GlobalRecordId, CopyId, CopyName, LocalAnswers, ReportedAt FROM SiebenConflicts
			WHERE Form = ?1 AND DifferingFields <> ?2 ORDER BY ReportedAt, GlobalRecordId, CopyId",
			&vals![&form.name, RESOLVED],
		)?;
		let records = log::read_selected(
			&self.db,
			form,
			rows.iter().filter_map(|r| r[0].text()),
			false,
		)?;
		let conflicts = rows
			.into_iter()
			.map(|row| {
				let id = row[0].text().unwrap_or_default();
				Ok(Conflict {
					base: records.get(&id).cloned(),
					id,
					copy_id: row[1].text().unwrap_or_default(),
					clinic: row[2].text().unwrap_or_default(),
					local: log::decode(&row[3])?.ok_or_else(stale)?,
					reported_at: row[4].text().unwrap_or_default(),
				})
			})
			.collect();
		tx.commit()?;
		conflicts
	}

	/// Lock the record before the report, in the same order as a send.
	pub fn resolve_conflict(
		&self,
		form: &Form,
		conflict: &Conflict,
		use_clinic: bool,
	) -> Result<(), DataError> {
		let tx = self.db.begin()?;
		self.db.batch("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")?;
		let current_form = self.load_form(&form.name)?;
		super::design::check_supported(self, &current_form)?;
		let current = log::read_selected(
			&self.db,
			&current_form,
			std::iter::once(conflict.id.clone()),
			true,
		)?
		.remove(&conflict.id);
		let report = self.db.rows(
			"SELECT LocalAnswers FROM SiebenConflicts WHERE Form = ?1 AND GlobalRecordId = ?2
			AND CopyId = ?3 AND DifferingFields <> ?4 FOR UPDATE",
			&vals![&form.name, &conflict.id, &conflict.copy_id, RESOLVED],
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
				&form.name,
				&conflict.id,
				&conflict.copy_id
			],
		)?;
		tx.commit()
	}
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
