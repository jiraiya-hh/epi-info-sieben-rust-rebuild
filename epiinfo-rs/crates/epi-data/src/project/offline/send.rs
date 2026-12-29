use super::log::{self, Record};
use super::preview::{beside_server, matching_forms, server_outcome, Action, PreviewRow};
use super::{
	conflicts, encode, encode_record, grids, sending_hours, OfflineSource, SendCounts,
	SendOutcome, SendPreview,
};
use crate::db::{Db, Tx, Val};
use crate::project::{
	grid_table, keep::SaveInfo, new_guid, now_text, q, records, Form, Project, StoredField,
};
use crate::{vals, DataError};
use std::collections::BTreeMap;
use std::path::Path;

pub(in crate::project) const CONFLICTS: &str = "CREATE TABLE IF NOT EXISTS SiebenConflicts (
	Form TEXT NOT NULL, GlobalRecordId TEXT NOT NULL, CopyId TEXT NOT NULL, CopyName TEXT NOT NULL,
	LocalAnswers TEXT NOT NULL, ServerAnswers TEXT, DifferingFields TEXT NOT NULL, ReportedAt TEXT NOT NULL,
	PRIMARY KEY (Form, GlobalRecordId, CopyId))";

impl Project {
	/// Back up the local copy and send exactly the records in the preview.
	pub fn send_offline(
		&self,
		preview: &SendPreview,
		password: Option<&str>,
		backup: &Path,
	) -> Result<SendOutcome<SendCounts>, DataError> {
		server_outcome(self.send_with_commit(preview, password, backup, |tx| tx.commit()))
	}

	/// Send what the person saw in the preview, in one server transaction, after a
	/// backup. If either side changed since the preview, nothing is sent. What will
	/// be written is recorded here first, so a lost connection can be sorted out
	/// later ([`prepare`]). Tests pass their own `commit` to make it fail.
	pub(super) fn send_with_commit(
		&self,
		preview: &SendPreview,
		password: Option<&str>,
		backup: &Path,
		commit: impl FnOnce(Tx<'_>) -> Result<(), DataError>,
	) -> Result<SendOutcome<SendCounts>, DataError> {
		let source = self.require_offline_source()?;
		if source.copy_id != preview.copy_id {
			return Ok(SendOutcome::PreviewChanged);
		}
		let counts = preview.counts();
		if preview.rows.is_empty() {
			return Ok(SendOutcome::Ready(counts));
		}
		let server = source.connect(password)?;
		let tx = server.db.begin_writing()?;
		let Some(server_forms) = matching_forms(&server, &source)? else {
			return Ok(SendOutcome::FormChanged);
		};
		check_grid_rights(&server.db, &server_forms, &preview.rows)?;
		self.backup_to(backup)?;
		self.cache_hours(&sending_hours(&server.db)?)?;
		let local_tx = self.db.begin()?;
		let Some(local_forms) = matching_forms(self, &source)? else {
			return Ok(SendOutcome::LocalFormChanged);
		};
		let pending = log::pending(&self.db, &local_forms)?;
		if beside_server(&server.db, &server_forms, &source, pending, true)? != preview.rows
		{
			return Ok(SendOutcome::PreviewChanged);
		}
		let batch = new_guid();
		let time = now_text();
		let attempted = prepare(&self.db, &preview.rows, &batch, &time)?;
		local_tx.commit()?;
		let sent = Sent { source: &source, rows: &preview.rows, attempted: &attempted };
		if !write_rows(&server, &server_forms, &sent, &time)? {
			return Ok(SendOutcome::PreviewChanged);
		}
		commit(tx)?;
		confirm(self, &local_forms, &preview.rows, &attempted, &batch)?;
		Ok(SendOutcome::Ready(counts))
	}
}

/// What a copy sends: the rows it saw in the preview, and beside each what is
/// to be written.
pub(super) struct Sent<'a> {
	pub(super) source: &'a OfflineSource,
	pub(super) rows: &'a [PreviewRow],
	pub(super) attempted: &'a [Option<Record>],
}

/// Write them at the base, in the transaction that is open there. False when
/// a record came in meanwhile that the preview did not show.
pub(super) fn write_rows(
	server: &Project,
	forms: &[Form],
	sent: &Sent,
	time: &str,
) -> Result<bool, DataError> {
	let conflicts = sent.rows.iter().any(|row| row.action() == Action::Conflict);
	if conflicts && !server.db.has_table("SiebenConflicts")? {
		server.db.batch(CONFLICTS)?;
	}
	let who = sender(&sent.source.copy_name);
	for (row, attempt) in sent.rows.iter().zip(sent.attempted) {
		let (action, id) = (row.action(), &row.pending.id);
		match action {
			Action::Insert | Action::Update => {
				let form = form_of(forms, row)?;
				let attempt = attempt.as_ref().ok_or_else(|| {
					DataError::Format(format!(
						"Record {id} came without answers."
					))
				})?;
				if !write_record(server, form, &who, id, row.baseline(), attempt)? {
					return Ok(false);
				}
			}
			Action::Conflict => store_conflict(&server.db, sent.source, row, time)?,
			Action::Confirm | Action::Resolved => {}
		}
		let settled = matches!(action, Action::Insert | Action::Update | Action::Confirm);
		if row.pending.log.needs_check && settled {
			server.db.exec("DELETE FROM SiebenConflicts WHERE Form = ?1 AND GlobalRecordId = ?2 AND CopyId = ?3",
				&vals![&row.pending.form, id, &sent.source.copy_id])?;
		}
	}
	Ok(true)
}

/// A base made before grids could be sent gave the clinics no right to write
/// their rows. Say so before anything is written.
fn check_grid_rights(db: &Db, forms: &[Form], rows: &[PreviewRow]) -> Result<(), DataError> {
	for form in forms {
		for field in grids(form) {
			let name = &field.def.name;
			let writes = rows.iter().any(|row| {
				row.pending.form == form.name
					&& matches!(row.action(), Action::Insert | Action::Update)
					&& log::grid_rows(row.baseline(), name)
						!= log::grid_rows(Some(&row.pending.local), name)
			});
			if !writes {
				continue;
			}
			let table = q(&grid_table(form, field.page_id, name));
			let allowed = db.value("SELECT has_table_privilege(?1, 'INSERT') AND has_table_privilege(?1, 'DELETE') AND COALESCE(has_sequence_privilege(pg_get_serial_sequence(?1, 'uniquekey'), 'USAGE'), true)", &vals![table])?;
			if allowed.int() != Some(1) {
				return Err(DataError::Format(
					DataError::CLINIC_GRID_ACCESS.into(),
				));
			}
		}
	}
	Ok(())
}

/// Persist what will be written before sending anything. A retry can
/// recognize the server's committed answers even if the reply was lost.
pub(super) fn prepare(
	db: &Db,
	rows: &[PreviewRow],
	batch: &str,
	time: &str,
) -> Result<Vec<Option<Record>>, DataError> {
	let mut attempted = Vec::with_capacity(rows.len());
	for row in rows {
		let attempt = match row.action() {
			Action::Insert | Action::Update => Some(Record {
				saved_at: Some(time.to_owned()),
				..row.pending.local.clone()
			}),
			Action::Conflict => row.pending.log.attempted.clone(),
			Action::Confirm | Action::Resolved => None,
		};
		let agreed = row.baseline().map(encode).transpose()?;
		let saved =
			attempt.as_ref().map(|r| encode_record(&row.pending.id, r)).transpose()?;
		db.exec("INSERT INTO SiebenSendLog (GlobalRecordId, Agreed, Attempted, Batch) VALUES (?1, ?2, ?3, ?4)
			ON CONFLICT (GlobalRecordId) DO UPDATE SET Agreed = excluded.Agreed, Attempted = excluded.Attempted, Batch = excluded.Batch",
			&vals![&row.pending.id, agreed, saved, batch])?;
		attempted.push(attempt);
	}
	Ok(attempted)
}

/// After the server has committed: record the version both sides now agree on. A
/// conflict keeps its old one and is marked to be checked; a conflict settled at
/// the base is taken over here, unless the record has changed since.
pub(super) fn confirm(
	project: &Project,
	forms: &[Form],
	rows: &[PreviewRow],
	attempts: &[Option<Record>],
	batch: &str,
) -> Result<(), DataError> {
	let db = &project.db;
	let tx = db.begin()?;
	let mut current = BTreeMap::new();
	for form in forms {
		let ids = rows
			.iter()
			.filter(|row| row.resolution.is_some() && row.pending.form == form.name)
			.map(|row| row.pending.id.clone());
		current.extend(log::read_selected(db, form, ids, false)?);
	}
	for (row, attempt) in rows.iter().zip(attempts) {
		let conflict = row.action() == Action::Conflict;
		let agreed = if let Some(chosen) = &row.resolution {
			if current.get(&row.pending.id) != Some(&row.pending.local) {
				continue;
			}
			conflicts::apply_resolution(
				project,
				form_of(forms, row)?,
				&row.pending.id,
				&row.pending.local,
				chosen.record.as_ref(),
			)?;
			chosen.record.as_ref()
		} else if conflict {
			row.baseline()
		} else {
			attempt.as_ref().or(row.remote.as_ref())
		};
		db.exec("UPDATE SiebenSendLog SET Agreed = ?1, Attempted = NULL, NeedsCheck = ?2, Batch = NULL
			WHERE GlobalRecordId = ?3 AND Batch = ?4",
			&vals![agreed.map(encode).transpose()?, conflict, &row.pending.id, batch])?;
		if !row.pending.log.attempts.is_empty() {
			// what lies in older files is behind this now
			db.exec(
				"DELETE FROM SiebenFileAttempts WHERE GlobalRecordId = ?1",
				&vals![&row.pending.id],
			)?;
		}
	}
	tx.commit()
}

fn form_of<'a>(forms: &'a [Form], row: &PreviewRow) -> Result<&'a Form, DataError> {
	let name = &row.pending.form;
	forms.iter()
		.find(|form| &form.name == name)
		.ok_or_else(|| DataError::Format(format!("no form {name}")))
}

/// Who the base sees as the one who saved a record: only the place. The name
/// of an account on a computer is often a person's, and nobody is asked for it.
pub(super) fn sender(place: &str) -> String {
	format!("from {place}")
}

pub(super) fn write_record(
	server: &Project,
	form: &Form,
	who: &str,
	id: &str,
	base: Option<&Record>,
	attempt: &Record,
) -> Result<bool, DataError> {
	if base.is_none() {
		let inserted = server.insert_copy(
			form,
			id,
			&SaveInfo {
				status: attempt.status,
				fkey: attempt.fkey.clone(),
				first_who: Some(who.to_string()),
				first_time: attempt.saved_at.clone(),
				last_who: Some(who.to_string()),
				last_time: attempt.saved_at.clone(),
			},
		);
		if matches!(&inserted, Err(DataError::Postgres(error)) if error.code().is_some_and(|code| code.code() == "23505"))
		{
			// An ID absent when we locked the batch may have been inserted concurrently.
			return Ok(false);
		}
		inserted?;
	} else {
		server.db.exec(&format!("UPDATE {} SET LastSaveLogonName = ?1, LastSaveTime = ?2, RECSTATUS = ?4, FKEY = ?5 WHERE GlobalRecordId = ?3", q(&form.name)),
			&vals![who, &attempt.saved_at, id, attempt.status, &attempt.fkey])?;
	}
	write_answers(server, form, id, base, attempt)?;
	Ok(true)
}

/// Write the answers and grids of a record that are not as in `base`.
pub(super) fn write_answers(
	project: &Project,
	form: &Form,
	id: &str,
	base: Option<&Record>,
	record: &Record,
) -> Result<(), DataError> {
	for page in &form.pages {
		let mut values = vec![Val::from(id)];
		let mut sets = Vec::new();
		for field in form.fields.iter().filter(|field| field.page_id == page.page_id) {
			let name = &field.def.name;
			let Some(value) = record.answers.get(name) else { continue };
			if base.and_then(|record| record.answers.get(name)) != Some(value) {
				values.push(value.clone());
				sets.push(format!("{} = ?{}", q(name), values.len()));
			}
		}
		if !sets.is_empty() {
			let updated = project.db.exec(
				&format!(
					"UPDATE {} SET {} WHERE GlobalRecordId = ?1",
					q(&form.page_table(page.page_id)),
					sets.join(", ")
				),
				&values,
			)?;
			if updated != 1 {
				return Err(DataError::Format(format!(
					"Record {id} is missing a page."
				)));
			}
		}
	}
	write_grids(project, form, id, base, record)
}

/// Replace the rows of each grid that is not as in `base`.
fn write_grids(
	project: &Project,
	form: &Form,
	id: &str,
	base: Option<&Record>,
	record: &Record,
) -> Result<(), DataError> {
	for field in grids(form) {
		let name = &field.def.name;
		let rows = log::grid_rows(Some(record), name);
		if log::grid_rows(base, name) == rows {
			continue;
		}
		let table = grid_table(form, field.page_id, name);
		let cols = records::grid_columns(&project.db, &table, field)?;
		let old = records::read_grid(&project.db, &table, id, &cols)?;
		let values: Vec<_> =
			rows.iter().map(|row| stored_row(row, field, &old, cols.len())).collect();
		records::replace_grid(&project.db, &table, id, &cols, &old, &values)?;
	}
	Ok(())
}

/// A grid row as its table takes it: IDs, RECSTATUS, `n` cells. A row that is
/// there already keeps what it holds in columns that left the form.
fn stored_row(row: &log::GridRow, field: &StoredField, old: &[Vec<Val>], n: usize) -> Vec<Val> {
	let mut values = vals![&row.row_id, &row.global_id, 1i64].to_vec();
	let cell = |name: &String| row.cells.get(name).cloned().unwrap_or(Val::Null);
	values.extend(field.def.grid.iter().map(|col| cell(&col.name)));
	let stored = old.iter().find(|v| row.row_id.is_some() && v[0].text() == row.row_id);
	if let Some(stored) = stored {
		values[2] = stored[2].clone();
		values.extend_from_slice(&stored[values.len()..]);
	}
	values.resize(n + 3, Val::Null);
	values
}

fn store_conflict(
	db: &Db,
	source: &OfflineSource,
	row: &PreviewRow,
	time: &str,
) -> Result<(), DataError> {
	let local = &row.pending.local;
	let remote = row.remote.as_ref();
	let mut fields: Vec<_> = local
		.answers
		.iter()
		.filter(|(field, value)| remote.and_then(|r| r.answers.get(*field)) != Some(*value))
		.map(|(field, _)| field.as_str())
		.collect();
	let grid_names: std::collections::BTreeSet<_> =
		local.grids.keys().chain(remote.into_iter().flat_map(|r| r.grids.keys())).collect();
	fields.extend(grid_names
		.into_iter()
		.filter(|name| {
			!log::same_cells(
				log::grid_rows(Some(local), name),
				log::grid_rows(remote, name),
			)
		})
		.map(String::as_str));
	if remote.is_none_or(|r| r.status != local.status) {
		fields.push("RECSTATUS");
	}
	if remote.is_some_and(|r| r.fkey != local.fkey) {
		fields.push("FKEY");
	}
	db.exec(
		"INSERT INTO SiebenConflicts (Form, GlobalRecordId, CopyId, CopyName, LocalAnswers, ServerAnswers, DifferingFields, ReportedAt)
		VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
		ON CONFLICT (Form, GlobalRecordId, CopyId) DO UPDATE SET
		LocalAnswers = excluded.LocalAnswers, ServerAnswers = excluded.ServerAnswers,
		DifferingFields = excluded.DifferingFields, ReportedAt = excluded.ReportedAt
		WHERE SiebenConflicts.LocalAnswers IS DISTINCT FROM excluded.LocalAnswers
			OR SiebenConflicts.ServerAnswers IS DISTINCT FROM excluded.ServerAnswers
			OR SiebenConflicts.DifferingFields IS DISTINCT FROM excluded.DifferingFields",
		&vals![&row.pending.form, &row.pending.id, &source.copy_id, &source.copy_name, encode_record(&row.pending.id, local)?,
			remote.map(|r| encode_record(&row.pending.id, r)).transpose()?, encode(&fields)?, time],
	)?;
	Ok(())
}
