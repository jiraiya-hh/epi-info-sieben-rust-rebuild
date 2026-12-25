use super::{conflicts, design::Design, log, sending_hours, OfflineSource};
use crate::db::Db;
use crate::project::{base, Form, Project};
use crate::{vals, DataError};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use std::path::PathBuf;

#[derive(Debug, PartialEq, Eq)]
pub enum SendOutcome<T> {
	Ready(T),
	NotReachable,
	PasswordRequired,
	FormChanged,
	LocalFormChanged,
	IncompatibleForm(String),
	PreviewChanged,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OfflineStatus {
	pub pending: usize,
	pub needs_check: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SendCounts {
	pub new: usize,
	pub changed: usize,
	pub conflicts: usize,
	pub already_received: usize,
}

#[derive(Debug)]
pub struct SendPreview {
	pub(super) rows: Vec<PreviewRow>,
	pub(super) copy_id: String,
}

#[derive(Debug, PartialEq)]
pub(super) struct PreviewRow {
	pub(super) pending: log::Pending,
	pub(super) remote: Option<log::Record>,
	pub(super) resolution: Option<Option<log::Record>>,
}

#[derive(PartialEq, Eq)]
pub(super) enum Action {
	Insert,
	Update,
	Conflict,
	Confirm,
	Resolved,
}

impl SendPreview {
	pub fn counts(&self) -> SendCounts {
		let mut counts = SendCounts::default();
		for row in &self.rows {
			match row.action() {
				Action::Insert => counts.new += 1,
				Action::Update => counts.changed += 1,
				Action::Conflict => counts.conflicts += 1,
				Action::Confirm | Action::Resolved => counts.already_received += 1,
			}
		}
		counts
	}
}

impl PreviewRow {
	pub(super) fn baseline(&self) -> Option<&log::Record> {
		let log = &self.pending.log;
		log.attempted
			.as_ref()
			.filter(|attempt| Some(*attempt) == self.remote.as_ref())
			.or(log.agreed.as_ref())
	}

	pub(super) fn action(&self) -> Action {
		if self.resolution.is_some() {
			return Action::Resolved;
		}
		match (self.baseline(), self.remote.as_ref()) {
			(None, None) => Action::Insert,
			(Some(base), Some(server)) if base == server && server.status != 0 => {
				if server.same_answers(&self.pending.local) {
					Action::Confirm
				} else {
					Action::Update
				}
			}
			_ => Action::Conflict,
		}
	}
}

impl Project {
	pub fn offline_status(&self, form: &Form) -> Result<OfflineStatus, DataError> {
		let pending = log::pending(&self.db, form)?;
		Ok(OfflineStatus {
			pending: pending.len(),
			needs_check: pending.iter().filter(|r| r.log.needs_check).count(),
		})
	}

	/// Read the server's version and pending rows without taking write locks.
	pub fn preview_send(
		&self,
		password: Option<&str>,
	) -> Result<SendOutcome<SendPreview>, DataError> {
		server_outcome(self.read_send_preview(password))
	}

	/// What sending would do now: each record waiting here beside the server's own
	/// version of it. Nothing is changed on the server.
	fn read_send_preview(
		&self,
		password: Option<&str>,
	) -> Result<SendOutcome<SendPreview>, DataError> {
		let source = self.require_offline_source()?;
		let Some(local_form) = matching_form(self, &source)? else {
			return Ok(SendOutcome::LocalFormChanged);
		};
		let server = source.connect(password, self.way.get())?;
		let tx = server.db.begin()?;
		server.db.batch("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")?;
		let hours = sending_hours(&server.db)?;
		self.cache_hours(&hours)?;
		let Some(server_form) = matching_form(&server, &source)? else {
			return Ok(SendOutcome::FormChanged);
		};
		let local_tx = self.db.begin()?;
		let pending = log::pending(&self.db, &local_form)?;
		let mut remote = log::read_selected(
			&server.db,
			&server_form,
			pending.iter().map(|r| r.id.clone()),
			false,
		)?;
		let mut resolved =
			conflicts::resolutions(&server.db, &source.form, &source.copy_id)?;
		let rows = pending
			.into_iter()
			.map(|pending| PreviewRow {
				remote: remote.remove(&pending.id),
				resolution: resolved
					.remove(&pending.id)
					.filter(|(reported, _)| reported == &pending.local)
					.map(|(_, chosen)| chosen),
				pending,
			})
			.collect();
		local_tx.commit()?;
		tx.commit()?;
		Ok(SendOutcome::Ready(SendPreview { rows, copy_id: source.copy_id }))
	}

	pub(super) fn require_offline_source(&self) -> Result<OfflineSource, DataError> {
		self.offline_source()?.ok_or_else(|| {
			DataError::Format("Open a local copy to send records.".into())
		})
	}

	pub(super) fn cache_hours(&self, hours: &Option<String>) -> Result<(), DataError> {
		self.db.exec("UPDATE SiebenOfflineSource SET SendingHours = ?1 WHERE SendingHours IS NOT ?1", &vals![hours])?;
		Ok(())
	}
}

impl OfflineSource {
	/// `way`: the port of the open line; without one the address itself.
	pub(super) fn connect(
		&self,
		password: Option<&str>,
		way: Option<u16>,
	) -> Result<Project, DataError> {
		let mut address = match way {
			Some(port) => base::address_through(&self.address, port)?,
			None => self.address.clone(),
		};
		if let Some(password) = password.filter(|password| !password.is_empty()) {
			address.push(if address.contains('?') { '&' } else { '?' });
			address.push_str("password=");
			address.push_str(
				&utf8_percent_encode(password, NON_ALPHANUMERIC).to_string(),
			);
		}
		let db = Db::postgres(&address)?;
		Ok(Project { path: PathBuf::from(&self.address), db, way: None.into() })
	}
}

pub(super) fn matching_form(
	project: &Project,
	source: &OfflineSource,
) -> Result<Option<Form>, DataError> {
	if !project.db.has_table("metaViews")? || !project.form_names()?.contains(&source.form) {
		return Ok(None);
	}
	let form = project.load_form(&source.form)?;
	let fingerprint = Design::read(project, &form)?.fingerprint()?;
	Ok((fingerprint == source.fingerprint).then_some(form))
}

pub(super) fn server_outcome<T>(
	outcome: Result<SendOutcome<T>, DataError>,
) -> Result<SendOutcome<T>, DataError> {
	match outcome {
		Err(DataError::ServerNotReachable) => Ok(SendOutcome::NotReachable),
		Err(DataError::ServerSignIn) => Ok(SendOutcome::PasswordRequired),
		Err(DataError::Postgres(ref error))
			if error.is_closed()
				|| error.code().is_some_and(|c| {
					matches!(c.code(), "57P01" | "57P02" | "57P03")
				}) =>
		{
			Ok(SendOutcome::NotReachable)
		}
		Err(DataError::Postgres(ref error))
			if error.code().is_some_and(|c| matches!(c.code(), "40001" | "40P01")) =>
		{
			Ok(SendOutcome::PreviewChanged)
		}
		other => other,
	}
}
