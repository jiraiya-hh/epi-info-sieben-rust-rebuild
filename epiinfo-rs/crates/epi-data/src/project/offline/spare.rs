//! A spare of the base in every form file: the project without records, and
//! its key closed with a password. With the file and the password, any
//! computer can be the base when the first one is lost.

use super::design::Design;
use super::packet::BASE_KEY;
use super::SETTINGS;
use crate::project::{now_text, Form, Project};
use crate::{vals, DataError};
use base64::{engine::general_purpose::STANDARD, Engine};
use epi_phone::locked::{self, Refused};
use serde::{Deserialize, Serialize};
use std::path::Path;

const SPARE: &str = "SpareKey";
const SPARE_MADE: &str = "SpareKeyMade";
/// In a copy: what the form file brought.
const COPY: &str = "CREATE TABLE IF NOT EXISTS SiebenSpareKey (Closed TEXT NOT NULL)";
/// So that a later program can tell an older spare.
const VERSION: u32 = 1;

/// What travels, for all forms of the base.
#[derive(Serialize, Deserialize)]
struct Spare {
	version: u32,
	/// Phones know their base by it.
	project: String,
	closed: String,
	made: String,
	design: Design,
}

/// The fewest letters of a password for the spare key.
pub const SHORTEST: usize = 12;

/// Capitals and extra spaces do not matter: the words are read from paper.
fn plain(password: &str) -> String {
	password.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

pub fn long_enough(password: &str) -> bool {
	plain(password).chars().count() >= SHORTEST
}

impl Project {
	/// At the base: close a spare of the key with this password. Form files
	/// from now on carry it; older ones keep theirs.
	pub fn set_base_password(&self, password: &str) -> Result<(), DataError> {
		if !long_enough(password) {
			return Err(DataError::Format("The password is too short.".into()));
		}
		self.file_lock()?;
		let key = self.file_key()?.ok_or_else(no_spare)?;
		let closed =
			locked::close_key(&key, &plain(password)).map_err(DataError::Format)?;
		let tx = self.db.begin_writing()?;
		self.set_setting(SPARE, &STANDARD.encode(closed))?;
		self.set_setting(SPARE_MADE, &now_text())?;
		tx.commit()
	}

	/// When the password for the spare key was chosen, if it was.
	pub fn base_password_made(&self) -> Result<Option<String>, DataError> {
		self.setting(SPARE_MADE)
	}

	fn setting(&self, name: &str) -> Result<Option<String>, DataError> {
		if !self.db.has_table("SiebenSettings")? {
			return Ok(None);
		}
		let sql = "SELECT Value FROM SiebenSettings WHERE Name = ?1";
		Ok(self.db.value(sql, &vals![name])?.text())
	}

	fn set_setting(&self, name: &str, value: &str) -> Result<(), DataError> {
		self.db.batch(SETTINGS)?;
		self.db.exec(
			"INSERT INTO SiebenSettings (Name, Value) VALUES (?1, ?2)
			ON CONFLICT (Name) DO UPDATE SET Value = excluded.Value",
			&vals![name, value],
		)?;
		Ok(())
	}

	/// The spare as text: made here at the base, once it has a password, or
	/// what the form file brought to this copy.
	pub fn spare(&self) -> Result<Option<String>, DataError> {
		if self.is_shared() {
			return Ok(None);
		}
		if self.offline_source()?.is_some() {
			let kept = self.db.has_table("SiebenSpareKey")?;
			let sql = "SELECT Closed FROM SiebenSpareKey";
			return Ok(if kept { self.db.value(sql, &[])?.text() } else { None });
		}
		let (Some(closed), Some(made)) = (self.setting(SPARE)?, self.setting(SPARE_MADE)?)
		else {
			return Ok(None);
		};
		let forms: Vec<Form> = self
			.form_names()?
			.iter()
			.map(|name| self.form(name))
			.collect::<Result<_, _>>()?;
		let design = Design::read(self, &forms)?;
		let project = self.identity()?.0;
		let spare = Spare { version: VERSION, project, closed, made, design };
		let packed = locked::pack(&spare).map_err(DataError::Format)?;
		Ok(Some(STANDARD.encode(packed)))
	}

	pub(super) fn keep_spare(&self, spare: Option<&str>) -> Result<(), DataError> {
		let Some(spare) = spare else { return Ok(()) };
		self.db.batch(COPY)?;
		self.db.exec("DELETE FROM SiebenSpareKey", &[])?;
		self.db.exec("INSERT INTO SiebenSpareKey VALUES (?1)", &vals![spare])?;
		Ok(())
	}

	/// At a copy, when the base lost its records: all records wait to be sent
	/// again. What the base had confirmed counts as sent but not answered, so
	/// a base that still has a record knows it. Returns how many wait now.
	pub fn send_all_again(&self) -> Result<usize, DataError> {
		self.require_offline_source()?;
		if !self.can_make_file()? {
			return Err(no_spare());
		}
		let tx = self.db.begin_writing()?;
		self.db.exec(
			"INSERT INTO SiebenFileAttempts (GlobalRecordId, SavedAt, Answers)
			SELECT GlobalRecordId, '', Agreed FROM SiebenSendLog WHERE Agreed IS NOT NULL",
			&[],
		)?;
		self.db.exec("UPDATE SiebenSendLog SET Agreed = NULL", &[])?;
		tx.commit()?;
		Ok(self.offline_status()?.pending)
	}
}

/// Make a new base at `destination` from a spare: all forms, no records, and
/// the key of the lost base. The others go on with their files as they are.
pub fn new_base(spare: &str, password: &str, destination: &Path) -> Result<Project, DataError> {
	let packed = STANDARD.decode(spare).map_err(|_| no_spare())?;
	let spare: Spare = locked::unpack(&packed).map_err(|why| match why {
		Refused::Wrong => no_spare(),
		Refused::OtherVersion => newer(),
	})?;
	if spare.version > VERSION {
		return Err(newer());
	}
	let closed = STANDARD.decode(&spare.closed).map_err(|_| no_spare())?;
	let key = locked::open_key(&closed, &plain(password)).ok_or_else(|| {
		DataError::Format("This is not the password for the spare key.".into())
	})?;
	let name = destination.file_stem().unwrap_or_default().to_string_lossy();
	Project::create_with(destination, &name, |base| {
		spare.design.install(base)?;
		base.db.exec("UPDATE metaDbInfo SET ProjectId = ?1", &vals![&spare.project])?;
		base.set_setting(BASE_KEY, &key)?;
		base.set_setting(SPARE, &spare.closed)?;
		base.set_setting(SPARE_MADE, &spare.made)
	})
}

fn no_spare() -> DataError {
	DataError::Format("This file has no spare key.".into())
}

fn newer() -> DataError {
	DataError::Format(
		"This file is from a newer Epi Info Sieben. Update this one first.".into(),
	)
}
