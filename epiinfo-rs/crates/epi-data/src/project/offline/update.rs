use super::design::{check_supported, Design};
use super::log::{self, Record};
use super::preview::{matching_forms, server_outcome};
use super::{encode, family, sending_hours, OfflineSource, SendOutcome};
use crate::db::Val;
use crate::project::{
	comment_code, fields::same_grid_column, q, FieldDef, FieldType, Form, GridColumn, Project,
};
use crate::{vals, DataError};
use std::path::Path;

impl Project {
	/// Replace the design of a copy's forms while preserving its records and send history.
	pub fn update_offline_form(
		&self,
		password: Option<&str>,
		backup: &Path,
	) -> Result<SendOutcome<bool>, DataError> {
		server_outcome(self.update_form_from_server(password, backup))
	}

	/// Give the local copy the server's form design and keep the answers, after a
	/// backup. False when the design has not changed; nothing is changed when an
	/// answer would not fit the new design.
	fn update_form_from_server(
		&self,
		password: Option<&str>,
		backup: &Path,
	) -> Result<SendOutcome<bool>, DataError> {
		let source = self.require_offline_source()?;
		let server = source.connect(password)?;
		self.update_form_from(&source, &server, backup)
	}

	/// The same from a form file of the same base, known by its lock.
	pub fn update_from_form_file(
		&self,
		file: &Path,
		backup: &Path,
	) -> Result<SendOutcome<bool>, DataError> {
		let source = self.require_offline_source()?;
		let base = Project::open(file)?;
		let lock = base.base_lock()?;
		// one that knows no base could take the wrong one here
		if lock.is_none() || lock != self.base_lock()? {
			return Err(DataError::Format(
				"This form file comes from another project.".into(),
			));
		}
		self.keep_spare(base.spare()?.as_deref())?;
		self.update_form_from(&source, &base, backup)
	}

	/// The same from any project that has the base's design.
	pub(super) fn update_form_from(
		&self,
		source: &OfflineSource,
		server: &Project,
		backup: &Path,
	) -> Result<SendOutcome<bool>, DataError> {
		let _snapshot = server.db.begin_reading()?;
		if !server.form_names()?.contains(&source.form) {
			return Ok(SendOutcome::FormChanged);
		}
		let next = family::family(server, &source.form)?;
		check_supported(server, &next)?;
		let design = Design::read(server, &next)?;
		let fingerprint = design.fingerprint()?;
		if fingerprint == source.fingerprint {
			return Ok(SendOutcome::Ready(false));
		}
		self.backup_to(backup)?;
		let tx = self.db.begin()?;
		let Some(old) = matching_forms(self, source)? else {
			return Ok(SendOutcome::LocalFormChanged);
		};
		if self.form_names()?.len() != old.len()
			|| self.offline_source()?.as_ref() != Some(source)
		{
			return Ok(SendOutcome::LocalFormChanged);
		}
		let records = match migrate_answers(self, &old, &next)? {
			Contents::Compatible(records) => records,
			Contents::Incompatible(field) => {
				return Ok(SendOutcome::IncompatibleForm(field))
			}
		};
		Design::read(self, &old)?.remove(self, &old)?;
		for form in &old {
			for page in &form.pages {
				let table = q(&form.page_table(page.page_id));
				self.db.batch(&format!("DROP TABLE {table}"))?;
			}
			if !next.iter().any(|kept| kept.name == form.name) {
				// it holds no records: migrate_answers has looked
				self.db.batch(&format!("DROP TABLE {}", q(&form.name)))?;
			}
		}
		design.install(self)?;
		for (form, records) in next.iter().zip(records) {
			for (id, record) in records {
				super::send::write_answers(self, form, &id, None, &record)?;
			}
		}
		self.db.exec(
			"UPDATE SiebenOfflineSource SET Fingerprint = ?1, SendingHours = ?2",
			&vals![fingerprint, sending_hours(&server.db)?],
		)?;
		tx.commit()?;
		Ok(SendOutcome::Ready(true))
	}
}

enum Contents {
	/// For each form of the new design, the records with their answers.
	Compatible(Vec<Vec<(String, Record)>>),
	Incompatible(String),
}

/// Fit the answers here to the new design. The first field, or form, whose
/// answers would be lost is named instead.
fn migrate_answers(project: &Project, old: &[Form], next: &[Form]) -> Result<Contents, DataError> {
	let mut fitted: Vec<Vec<(String, Record)>> = next.iter().map(|_| Vec::new()).collect();
	for before in old {
		let mut records: Vec<_> =
			log::read_records(&project.db, before)?.into_iter().collect();
		let Some(at) = next.iter().position(|after| after.name == before.name) else {
			if records.is_empty() {
				continue;
			}
			return Ok(Contents::Incompatible(before.name.clone()));
		};
		for (id, record) in &mut records {
			let fits = project_answers(record, before, &next[at]);
			if let Err(field) = fits.and(migrate_log(project, id, before, &next[at])?) {
				return Ok(Contents::Incompatible(field));
			}
		}
		fitted[at] = records;
	}
	Ok(Contents::Compatible(fitted))
}

/// The same for what the send log keeps of a record.
fn migrate_log(
	project: &Project,
	id: &str,
	old: &Form,
	next: &Form,
) -> Result<Result<(), String>, DataError> {
	if let Err(field) = migrate_attempts(project, id, old, next)? {
		return Ok(Err(field));
	}
	let Some(row) = project.db.row(
		"SELECT Agreed, Attempted FROM SiebenSendLog WHERE GlobalRecordId = ?1",
		&vals![id],
	)?
	else {
		return Ok(Ok(()));
	};
	let mut agreed = log::decode(&row[0])?;
	let mut attempted = log::decode(&row[1])?;
	for record in [&mut agreed, &mut attempted].into_iter().flatten() {
		if let Err(field) = project_answers(record, old, next) {
			return Ok(Err(field));
		}
	}
	project.db.exec(
		"UPDATE SiebenSendLog SET Agreed = ?1, Attempted = ?2 WHERE GlobalRecordId = ?3",
		&vals![
			agreed.as_ref().map(encode).transpose()?,
			attempted.as_ref().map(encode).transpose()?,
			id
		],
	)?;
	Ok(Ok(()))
}

/// The same for the versions that went into files.
fn migrate_attempts(
	project: &Project,
	id: &str,
	old: &Form,
	next: &Form,
) -> Result<Result<(), String>, DataError> {
	if !project.can_make_file()? {
		return Ok(Ok(()));
	}
	let sql = "SELECT rowid, Answers FROM SiebenFileAttempts WHERE GlobalRecordId = ?1";
	for row in project.db.rows(sql, &vals![id])? {
		let Some(mut record) = log::decode(&row[1])? else { continue };
		if let Err(field) = project_answers(&mut record, old, next) {
			return Ok(Err(field));
		}
		project.db.exec(
			"UPDATE SiebenFileAttempts SET Answers = ?1 WHERE rowid = ?2",
			&vals![encode(&record)?, row[0].clone()],
		)?;
	}
	Ok(Ok(()))
}

/// Fit a record of a copy that has an older form to the form here now, with
/// all that the copy keeps about it. The first field whose answer would be
/// lost is named instead.
pub(super) fn fit(pending: &mut log::Pending, old: &[Form], next: &[Form]) -> Result<(), String> {
	let named = |forms: &[Form]| forms.iter().position(|form| form.name == pending.form);
	let (Some(old), Some(next)) = (named(old).map(|i| &old[i]), named(next).map(|i| &next[i]))
	else {
		return Err(pending.form.clone());
	};
	let log = &mut pending.log;
	let versions = [&mut log.agreed, &mut log.attempted].into_iter().flatten();
	versions.chain(&mut log.attempts)
		.chain([&mut pending.local])
		.try_for_each(|record| project_answers(record, old, next))
}

pub(super) fn project_answers(record: &mut Record, old: &Form, next: &Form) -> Result<(), String> {
	for (name, value) in &record.answers {
		if matches!(value, Val::Null) {
			continue;
		}
		let compatible =
			old.field(name).zip(next.field(name)).is_some_and(|(before, after)| {
				before.field_id == after.field_id
					&& before.def.name == after.def.name
					&& before.def.kind == after.def.kind
					&& same_meaning(&before.def, &after.def, value)
			});
		if !compatible {
			return Err(name.clone());
		}
	}
	let mut answers = std::mem::take(&mut record.answers);
	record.answers = next
		.fields
		.iter()
		.filter(|field| field.def.kind.has_data())
		.map(|field| {
			let name = &field.def.name;
			(name.clone(), answers.remove(name).unwrap_or(Val::Null))
		})
		.collect();
	project_grids(record, old, next)
}

/// The same for its grids: each filled cell needs its column in the new form.
fn project_grids(record: &mut Record, old: &Form, next: &Form) -> Result<(), String> {
	for (name, mut rows) in std::mem::take(&mut record.grids) {
		let id = |form: &Form| form.field(&name).map(|f| f.field_id);
		if next.field(&name).is_some() && id(old) != id(next) {
			// another grid that only has the same name
			return Err(name);
		}
		let columns = |form: &Form| {
			form.field(&name)
				.filter(|f| f.def.kind == FieldType::Grid)
				.map(|f| f.def.grid.clone())
		};
		let (before, after) = (columns(old).unwrap_or_default(), columns(next));
		for row in &mut rows {
			for (column, value) in std::mem::take(&mut row.cells) {
				let from = before.iter().find(|c| c.name == column);
				let new = after.as_deref().unwrap_or_default();
				let Some(to) = from.and_then(|c| same_place(c, new, &value)) else {
					let heading = from.map_or(&column, |c| &c.text);
					return Err(format!("{name}.{heading}"));
				};
				row.cells.insert(to.name.clone(), value);
			}
		}
		if let Some(field) = next.field(&name).filter(|_| after.is_some()) {
			record.grids.insert(field.def.name.clone(), rows);
		}
	}
	Ok(())
}

/// The column of the new form that takes this cell with the same meaning.
fn same_place<'a>(old: &GridColumn, new: &'a [GridColumn], cell: &Val) -> Option<&'a GridColumn> {
	let text = cell.text().unwrap_or_default();
	let listed = |c: &GridColumn| c.choices.contains(&text);
	new.iter().find(|c| same_grid_column(old, c) && listed(old) == listed(c))
}

fn same_meaning(before: &FieldDef, after: &FieldDef, value: &Val) -> bool {
	let text = value.text().unwrap_or_default();
	match before.kind {
		FieldType::Option => {
			let choice = |choices: &[String]| {
				value.int()
					.and_then(|i| usize::try_from(i).ok())
					.and_then(|i| choices.get(i))
					.cloned()
			};
			choice(&before.choices) == choice(&after.choices)
		}
		FieldType::CommentLegal => {
			let choice = |choices: &[String]| {
				choices.iter().find(|choice| comment_code(choice) == text).cloned()
			};
			choice(&before.choices) == choice(&after.choices)
		}
		FieldType::LegalValues => {
			before.choices.contains(&text) == after.choices.contains(&text)
		}
		_ => true,
	}
}
