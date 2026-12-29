//! Local copies of shared forms. Records in the copy stay ordinary SQLite records.

mod conflicts;
mod design;
mod family;
mod line;
mod log;
mod packet;
mod preview;
mod send;
mod spare;
mod update;

pub(super) use send::CONFLICTS;

pub use conflicts::Conflict;
pub use line::{ask_forms, refusal, take_form, Arrived, Asking, Taken};
pub use packet::{save_whole, FilePreview, Opened, RecordsFile};
pub use preview::{OfflineStatus, SendCounts, SendOutcome, SendPreview};
pub use spare::{long_enough, new_base};

use super::{grid_table, new_guid, now_text, q, FieldType, Form, Project, StoredField};
use crate::db::{Db, Val};
use crate::{postgres_security, vals, DataError};
use std::path::Path;

const SOURCE: &str = "CREATE TABLE SiebenOfflineSource (
	CopyId TEXT PRIMARY KEY, CopyName TEXT NOT NULL, Form TEXT NOT NULL,
	Address TEXT NOT NULL, Fingerprint TEXT NOT NULL, CopiedAt TEXT NOT NULL, SendingHours TEXT)";

/// The clinic's password, when the base chose to put it in the clinic file.
const KEY: &str = "CREATE TABLE SiebenOfflineKey (Password TEXT NOT NULL)";

/// How to find the base from any network. The words are the program's that
/// opens the line; here they are only kept.
const LINE: &str = "CREATE TABLE SiebenOfflineLine (Line TEXT NOT NULL)";

/// Settings shared by all clinic copies of a project.
pub(super) const SETTINGS: &str =
	"CREATE TABLE IF NOT EXISTS SiebenSettings (Name TEXT PRIMARY KEY, Value TEXT NOT NULL)";

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OfflineSource {
	pub copy_id: String,
	pub copy_name: String,
	pub form: String,
	pub address: String,
	pub fingerprint: String,
	pub copied_at: String,
	pub sending_hours: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LocalCopy {
	#[default]
	FormOnly,
	FormAndRecords,
}

/// How clinics reach the base, for [`Project::save_clinic_file`].
#[derive(Default)]
pub struct WayToBase<'a> {
	pub address: &'a str,
	/// Empty: each clinic types it.
	pub password: &'a str,
}

/// What a local copy remembers about the server and itself.
struct CopyDetails<'a> {
	/// Empty in a clinic file: the clinic gives the name on first opening.
	name: &'a str,
	address: String,
	password: &'a str,
	line: Option<&'a str>,
}

impl Project {
	/// Make the file the base sends to its clinics: the form without records,
	/// the clinics' address and, unless empty, their password. One file serves
	/// all clinics; see [`Self::name_copy`].
	pub fn save_clinic_file(
		&self,
		form_name: &str,
		destination: &Path,
		way: &WayToBase,
	) -> Result<(), DataError> {
		let details = CopyDetails {
			name: "",
			address: postgres_security::stored_address(way.address),
			password: way.password,
			line: None,
		};
		if self.is_shared() {
			for form in family::family(self, form_name)? {
				for field in grids(&form) {
					self.grant_clinic_grid_access(&design::check_grid_table(
						self, &form, field,
					)?)?;
				}
			}
		}
		self.copy_to(form_name, destination, LocalCopy::FormOnly, &details).map(drop)
	}

	/// The clinic or computer a clinic file is used at. From then on it is a
	/// copy of its own: the base tells its records from the other clinics'.
	pub fn name_copy(&self, name: &str) -> Result<(), DataError> {
		let name = name.trim();
		if name.is_empty() {
			return Err(DataError::Format("Type a name for this place.".into()));
		}
		let tx = self.db.begin()?;
		let named = self.db.exec(
			"UPDATE SiebenOfflineSource SET CopyId = ?1, CopyName = ?2 WHERE CopyName = ''",
			&vals![new_guid(), name],
		)?;
		if named > 0 {
			self.make_own_key()?;
		}
		tx.commit()
	}

	/// The password the base put in this clinic file, if any.
	pub fn offline_password(&self) -> Result<Option<String>, DataError> {
		if self.is_shared() || !self.db.has_table("SiebenOfflineKey")? {
			return Ok(None);
		}
		Ok(self.db.value("SELECT Password FROM SiebenOfflineKey", &[])?.text())
	}

	/// How to open the line to the base, if it was given a key.
	pub fn offline_line(&self) -> Result<Option<String>, DataError> {
		if self.is_shared() || !self.db.has_table("SiebenOfflineLine")? {
			return Ok(None);
		}
		Ok(self.db.value("SELECT Line FROM SiebenOfflineLine", &[])?.text())
	}

	/// Create a new SQLite file from one consistent server snapshot.
	pub fn take_local_copy(
		&self,
		form_name: &str,
		destination: &Path,
		choice: LocalCopy,
	) -> Result<Project, DataError> {
		let name = destination.file_stem().unwrap_or_default().to_string_lossy();
		let address = postgres_security::stored_address(&self.path.to_string_lossy());
		let details = CopyDetails { name: &name, address, password: "", line: None };
		self.copy_to(form_name, destination, choice, &details)
	}

	fn copy_to(
		&self,
		form_name: &str,
		destination: &Path,
		choice: LocalCopy,
		details: &CopyDetails,
	) -> Result<Project, DataError> {
		if self.offline_source()?.is_some()
			|| crate::db::is_url(&destination.to_string_lossy())
		{
			return Err(DataError::Format(
				"Choose a local file for the shared form.".into(),
			));
		}
		// a base on a server takes no files: its copies send to the server
		let lock = if self.is_shared() { None } else { Some(self.file_lock()?) };
		let spare = self.spare()?;
		let tx = self.db.begin_reading()?;
		let forms = family::family(self, form_name)?;
		design::check_supported(self, &forms)?;
		let design = design::Design::read(self, &forms)?;
		let project_name = destination.file_stem().unwrap_or_default().to_string_lossy();
		let hours = sending_hours(&self.db)?;
		let fingerprint = design.fingerprint()?;
		let copied_at = now_text();
		let lock = lock.as_deref();
		let copy = Project::create_with(destination, &project_name, |copy| {
			design.install(copy)?;
			copy.db.batch(SOURCE)?;
			copy.db.batch(log::SCHEMA)?;
			copy.db.exec(
				"INSERT INTO SiebenOfflineSource VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
				&vals![new_guid(), details.name, form_name, &details.address, fingerprint, copied_at, hours],
			)?;
			if !details.password.is_empty() {
				copy.db.batch(KEY)?;
				copy.db.exec(
					"INSERT INTO SiebenOfflineKey VALUES (?1)",
					&vals![details.password],
				)?;
			}
			if let Some(line) = details.line {
				copy.db.batch(LINE)?;
				copy.db.exec(
					"INSERT INTO SiebenOfflineLine VALUES (?1)",
					&vals![line],
				)?;
			}
			if let Some(lock) = lock {
				copy.set_file_lock(lock)?;
				copy.keep_spare(spare.as_deref())?;
			}
			if choice == LocalCopy::FormAndRecords {
				for form in &forms {
					copy_records(self, copy, form)?;
				}
			}
			Ok(())
		})?;
		// This transaction is read-only. The complete local snapshot is already durable.
		drop(tx);
		Ok(copy)
	}

	/// Whether this connection can manage the base's offline settings.
	pub fn can_manage_offline(&self) -> Result<bool, DataError> {
		if !self.is_shared() {
			return Ok(false);
		}
		let sql = if self.db.has_table("SiebenSettings")? {
			"SELECT has_table_privilege('siebensettings', 'UPDATE')"
		} else {
			"SELECT has_schema_privilege(current_schema(), 'CREATE')"
		};
		Ok(self.db.value(sql, &[])?.int() == Some(1))
	}

	pub fn sending_hours(&self) -> Result<Option<String>, DataError> {
		sending_hours(&self.db)
	}

	/// An empty note removes the hours from subsequent clinic copies and sends.
	pub fn set_sending_hours(&self, hours: &str) -> Result<(), DataError> {
		if !self.is_shared() {
			return Err(DataError::Format(
				"Open the shared project to edit sending hours.".into(),
			));
		}
		let hours = hours.trim();
		let tx = self.db.begin()?;
		if !self.db.has_table("SiebenSettings")? {
			self.db.batch(SETTINGS)?;
		}
		if hours.is_empty() {
			self.db.exec(
				"DELETE FROM SiebenSettings WHERE Name = 'SendingHours'",
				&[],
			)?;
		} else {
			self.db.exec("INSERT INTO SiebenSettings (Name, Value) VALUES ('SendingHours', ?1)
				ON CONFLICT (Name) DO UPDATE SET Value = excluded.Value", &vals![hours])?;
		}
		tx.commit()
	}

	pub(super) fn check_record_removal(&self) -> Result<(), DataError> {
		if self.offline_source()?.is_some() {
			return Err(DataError::Format(
				"Records cannot be deleted or restored in a local copy.".into(),
			));
		}
		Ok(())
	}

	pub fn offline_source(&self) -> Result<Option<OfflineSource>, DataError> {
		if self.is_shared() || !self.db.has_table("SiebenOfflineSource")? {
			return Ok(None);
		}
		Ok(self.db.row("SELECT CopyId, CopyName, Form, Address, Fingerprint, CopiedAt, SendingHours FROM SiebenOfflineSource", &[])?
			.map(|row| OfflineSource {
				copy_id: super::txt(&row[0]),
				copy_name: super::txt(&row[1]),
				form: super::txt(&row[2]),
				address: super::txt(&row[3]),
				fingerprint: super::txt(&row[4]),
				copied_at: super::txt(&row[5]),
				sending_hours: row[6].text(),
			}))
	}
}

fn grids(form: &Form) -> impl Iterator<Item = &StoredField> {
	form.fields.iter().filter(|field| field.def.kind == FieldType::Grid)
}

fn copy_records(server: &Project, copy: &Project, form: &Form) -> Result<(), DataError> {
	let main = q(&form.name);
	let active = format!("SELECT GlobalRecordId FROM {main} WHERE COALESCE(RECSTATUS, 1) <> 0");
	let sql = format!(
		"SELECT * FROM {main} WHERE GlobalRecordId IN ({active}) ORDER BY UniqueKey"
	);
	let (columns, rows) = server.db.table_rows(&sql)?;
	insert_rows(&copy.db, &form.name, &columns, &rows)?;
	for page in &form.pages {
		let table = form.page_table(page.page_id);
		let (columns, rows) = server.db.table_rows(&format!(
			"SELECT * FROM {} WHERE GlobalRecordId IN ({active})",
			q(&table)
		))?;
		insert_rows(&copy.db, &table, &columns, &rows)?;
	}
	for field in grids(form) {
		let table = grid_table(form, field.page_id, &field.def.name);
		let cols = log::cell_columns(&server.db, &table, field)?;
		let (columns, rows) = server.db.table_rows(&format!(
			"SELECT UniqueRowId, GlobalRecordId, RECSTATUS, FKEY{} FROM {} WHERE FKEY IN ({active}) AND COALESCE(RECSTATUS, 1) <> 0 ORDER BY UniqueKey",
			log::select_cells(&cols), q(&table)
		))?;
		insert_rows(&copy.db, &table, &columns, &rows)?;
	}
	for (id, record) in log::read_records(&copy.db, form)? {
		let agreed = encode_record(&id, &record)?;
		copy.db.exec(
			"INSERT INTO SiebenSendLog (GlobalRecordId, Agreed) VALUES (?1, ?2)",
			&vals![id, agreed],
		)?;
	}
	Ok(())
}

fn insert_rows(db: &Db, table: &str, cols: &[String], rows: &[Vec<Val>]) -> Result<(), DataError> {
	let columns = cols.iter().map(|c| q(c)).collect::<Vec<_>>().join(", ");
	let marks = (1..=cols.len()).map(|i| format!("?{i}")).collect::<Vec<_>>().join(", ");
	let sql = format!("INSERT INTO {} ({columns}) VALUES ({marks})", q(table));
	for row in rows {
		db.exec(&sql, row)?;
	}
	Ok(())
}

fn sending_hours(db: &Db) -> Result<Option<String>, DataError> {
	if !db.has_table("SiebenSettings")? {
		return Ok(None);
	}
	Ok(db.value("SELECT Value FROM SiebenSettings WHERE Name = 'SendingHours'", &[])?
		.text()
		.filter(|hours| !hours.trim().is_empty()))
}

/// A record for the log. JSON has no infinite numbers: it would write them as
/// empty, and the record could never be read back.
fn encode_record(id: &str, record: &log::Record) -> Result<String, DataError> {
	let cells = record.grids.values().flatten().flat_map(|row| &row.cells);
	for (field, value) in record.answers.iter().chain(cells) {
		if let Val::Real(x) = value {
			if !x.is_finite() {
				return Err(super::package::unreadable(id, field, &x.to_string()));
			}
		}
	}
	encode(record)
}

fn encode(value: &impl serde::Serialize) -> Result<String, DataError> {
	serde_json::to_string(value).map_err(|e| DataError::Format(e.to_string()))
}

#[cfg(test)]
mod family_tests;
#[cfg(test)]
mod grid_tests;
#[cfg(test)]
mod line_tests;
#[cfg(test)]
mod packet_tests;
#[cfg(test)]
mod spare_tests;
#[cfg(test)]
mod tests;
