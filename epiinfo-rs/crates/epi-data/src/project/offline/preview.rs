use super::{conflicts, design::Design, family, log, sending_hours, OfflineSource};
use crate::db::Db;
use crate::project::{base, Form, Project};
use crate::{vals, DataError};
use percent_encoding::{utf8_percent_encode, NON_ALPHANUMERIC};
use std::collections::{BTreeMap, BTreeSet};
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

#[derive(Debug, PartialEq)]
pub struct SendPreview {
	pub(super) rows: Vec<PreviewRow>,
	pub(super) copy_id: String,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct PreviewRow {
	pub(super) pending: log::Pending,
	pub(super) remote: Option<log::Record>,
	pub(super) resolution: Option<Chosen>,
	/// The record it belongs to is deleted or missing at the base. Sent, it
	/// would be out of sight there: the base decides instead.
	pub(super) orphan: bool,
}

/// What the base decided about a conflict: this record, or none.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Chosen {
	pub(super) record: Option<log::Record>,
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
		Self::count(&self.rows)
	}

	pub(super) fn count(rows: &[PreviewRow]) -> SendCounts {
		let mut counts = SendCounts::default();
		for row in rows {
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
			(None, None) if !self.orphan => Action::Insert,
			(Some(base), Some(server)) if base == server && server.status != 0 => {
				if server.same_answers(&self.pending.local) {
					Action::Confirm
				} else if self.orphan {
					Action::Conflict
				} else {
					Action::Update
				}
			}
			_ => Action::Conflict,
		}
	}
}

impl Project {
	/// How many records of this copy, in all its forms, wait to be sent.
	pub fn offline_status(&self) -> Result<OfflineStatus, DataError> {
		let source = self.require_offline_source()?;
		let pending = log::pending(&self.db, &family::family(self, &source.form)?)?;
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
		let Some(local_forms) = matching_forms(self, &source)? else {
			return Ok(SendOutcome::LocalFormChanged);
		};
		let server = source.connect(password, self.way.get())?;
		let tx = server.db.begin_reading()?;
		let hours = sending_hours(&server.db)?;
		self.cache_hours(&hours)?;
		let Some(server_forms) = matching_forms(&server, &source)? else {
			return Ok(SendOutcome::FormChanged);
		};
		let local_tx = self.db.begin()?;
		let pending = log::pending(&self.db, &local_forms)?;
		let rows = beside_server(&server.db, &server_forms, &source, pending, false)?;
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

/// Each waiting record beside the server's version of it, what the base has
/// decided about it, and whether the record it belongs to is there. `lock`
/// keeps all that as it is until the transaction ends.
pub(super) fn beside_server(
	db: &Db,
	forms: &[Form],
	source: &OfflineSource,
	pending: Vec<log::Pending>,
	lock: bool,
) -> Result<Vec<PreviewRow>, DataError> {
	let mut remote = BTreeMap::new();
	let mut resolved = BTreeMap::new();
	for form in forms {
		let ids = pending.iter().filter(|p| p.form == form.name).map(|p| p.id.clone());
		remote.extend(log::read_selected(db, form, ids, lock)?);
		resolved.extend(conflicts::resolutions(db, &form.name, &source.copy_id)?);
	}
	let parents = pending.iter().filter_map(|p| p.local.fkey.clone()).collect();
	let alive = family::alive(db, forms, &parents, lock)?;
	let mut rows: Vec<PreviewRow> = pending
		.into_iter()
		.map(|pending| PreviewRow {
			remote: remote.remove(&pending.id),
			resolution: resolved
				.remove(&pending.id)
				.filter(|(reported, _)| reported == &pending.local)
				.map(|(_, record)| Chosen { record }),
			pending,
			orphan: false,
		})
		.collect();
	mark_orphans(&mut rows, alive);
	Ok(rows)
}

/// A parent is there when the server has it, or when it goes in the same
/// send. One that stays behind keeps its own children behind too.
fn mark_orphans(rows: &mut [PreviewRow], on_server: BTreeSet<String>) {
	loop {
		let mut there = on_server.clone();
		there.extend(rows
			.iter()
			.filter(|row| row.action() == Action::Insert)
			.map(|row| row.pending.id.clone()));
		let mut more = false;
		for row in rows.iter_mut().filter(|row| !row.orphan) {
			row.orphan =
				row.pending.local.fkey.as_ref().is_some_and(|p| !there.contains(p));
			more |= row.orphan;
		}
		if !more {
			return;
		}
	}
}

/// The copy's forms in this project, when their design is still the copied one.
pub(super) fn matching_forms(
	project: &Project,
	source: &OfflineSource,
) -> Result<Option<Vec<Form>>, DataError> {
	if !project.db.has_table("metaViews")? || !project.form_names()?.contains(&source.form) {
		return Ok(None);
	}
	let forms = family::family(project, &source.form)?;
	let fingerprint = Design::read(project, &forms)?.fingerprint()?;
	Ok((fingerprint == source.fingerprint).then_some(forms))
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
