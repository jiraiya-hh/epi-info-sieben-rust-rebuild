//! Sending without a line: the records travel in a locked file, by any way
//! people have. Only the base can open it. A file holds everything the base
//! has not confirmed yet, so one that is lost, late or opened twice does no
//! harm. The base answers with a receipt, a file as well; only then are the
//! records known to have arrived.
//!
//! A file is JSON, compressed, in an age file (age-encryption.org).

use super::design::{check_supported, Design};
use super::log::{self, Pending, Record};
use super::preview::{beside_server, matching_forms, Action, PreviewRow};
use super::send::{write_rows, Sent};
use super::{
	conflicts, encode, encode_record, family, update, CopyDetails, LocalCopy, OfflineSource,
	SendCounts, SendPreview, SETTINGS,
};
use crate::project::{new_guid, now_text, Form, Project};
use crate::{vals, DataError, DateTime};
use epi_phone::locked::{self, new_key, Refused};
use epi_phone::packet::{self, PhoneFile, PhoneReceipt};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

/// So that a later program can tell an older file.
const VERSION: u32 = 1;
pub(super) const BASE_KEY: &str = "FileKey";

/// In a copy: the base's lock, what opens the receipts, and the word the
/// base knows this copy by.
const WAY: &str = "CREATE TABLE IF NOT EXISTS SiebenFileWay (
	Base TEXT NOT NULL, Own TEXT NOT NULL, Word TEXT NOT NULL,
	Made TEXT NOT NULL DEFAULT '', Received TEXT NOT NULL DEFAULT '')";
/// What went into files and is not confirmed.
const ATTEMPTS: &str = "CREATE TABLE IF NOT EXISTS SiebenFileAttempts (
	GlobalRecordId TEXT NOT NULL, SavedAt TEXT NOT NULL, Answers TEXT NOT NULL)";
/// At the base: the newest that each copy sent.
const SENDERS: &str = "CREATE TABLE IF NOT EXISTS SiebenSenders (
	CopyId TEXT PRIMARY KEY, Word TEXT, Made TEXT NOT NULL)";

#[derive(Serialize, Deserialize)]
enum Packet {
	Records(Box<RecordsFile>),
	Receipt(Receipt),
	Phone(Box<PhoneFile>),
}

/// What a file that others sent holds.
pub enum Opened {
	Records(Box<RecordsFile>),
	Phone(Box<PhoneFile>),
}

/// The records of one copy, opened at the base and not yet taken in.
#[derive(Serialize, Deserialize)]
pub struct RecordsFile {
	version: u32,
	source: OfflineSource,
	word: String,
	made: String,
	/// The lock for the receipt.
	reply_to: String,
	pending: Vec<Pending>,
	/// The form as it is there: the base may have a newer one.
	design: Design,
}

#[derive(Serialize, Deserialize)]
pub struct Receipt {
	version: u32,
	copy_id: String,
	word: String,
	made: String,
	rows: Vec<Settled>,
}

#[derive(Serialize, Deserialize)]
struct Settled {
	form: String,
	id: String,
	outcome: Outcome,
}

#[derive(Serialize, Deserialize)]
enum Outcome {
	/// The base has the version with this fingerprint, and saved it at this
	/// time.
	Kept { version: String, at: Option<String> },
	/// The base must decide.
	Check,
	/// It has decided about `local`: this record, or none.
	Decided { local: Record, record: Option<Record> },
}

/// What a file would change at the base.
pub struct FilePreview {
	pub from: String,
	pub counts: SendCounts,
	/// Nothing came from this copy before.
	pub first: bool,
	/// They have an older form than the base.
	pub older_form: bool,
	rows: Vec<PreviewRow>,
}

impl RecordsFile {
	/// When it was made, at the computer that sent it.
	pub fn made(&self) -> &str {
		&self.made
	}
}

fn wrong_file() -> DataError {
	DataError::Format(
		"This file cannot be opened here. It was locked for another project, or it is damaged."
			.into(),
	)
}

fn other_version() -> DataError {
	DataError::Format("The two computers have different versions of Epi Info Sieben. Install the newest on both.".into())
}

/// Files of older programs are read; one of a newer program cannot be.
fn newer_version() -> DataError {
	DataError::Format("This file was made with a newer Epi Info Sieben. Install the newest on this computer, then open the file again.".into())
}

fn io(error: impl std::fmt::Display) -> DataError {
	DataError::Format(error.to_string())
}

/// A file for others is there whole, or not at all.
pub fn save_whole(to: &Path, bytes: &[u8]) -> Result<(), DataError> {
	let folder = to.parent().filter(|f| !f.as_os_str().is_empty()).unwrap_or(Path::new("."));
	let mut new = tempfile::NamedTempFile::new_in(folder).map_err(DataError::Io)?;
	new.write_all(bytes).map_err(DataError::Io)?;
	new.persist(to).map_err(|e| DataError::Io(e.error))?;
	Ok(())
}

fn lock(packet: &Packet, to: &str) -> Result<Vec<u8>, DataError> {
	locked::lock(packet, to).map_err(io)
}

fn unlock(file: &[u8], own: &str) -> Result<Packet, DataError> {
	locked::unlock(file, own).map_err(|why| match why {
		Refused::Wrong => wrong_file(),
		Refused::OtherVersion => other_version(),
	})
}

/// Two versions with the same time are still told apart.
fn fingerprint(version: Option<&Record>) -> Result<String, DataError> {
	Ok(format!("{:x}", Sha1::digest(encode(&version)?)))
}

fn public(own: &str) -> Result<String, DataError> {
	locked::public(own).map_err(io)
}

/// A time as records have it, always after the one before: files are told
/// apart by it, also when the clock was set back.
fn time_after(before: &str) -> String {
	let now = now_text();
	if now.as_str() > before {
		return now;
	}
	let next = DateTime::parse(before).map(|t| DateTime { seconds: t.seconds + 1 });
	next.map_or(now, |t| t.to_string())
}

/// At the base: the records that came in files of each phone.
const PHONES: &str = "CREATE TABLE IF NOT EXISTS SiebenPhoneRecords (
	Sender TEXT NOT NULL, GlobalRecordId TEXT NOT NULL, PRIMARY KEY (Sender, GlobalRecordId))";

/// The base's side.
impl Project {
	/// The receipt for a phone: every record that ever came from it, these
	/// among them, so that a lost receipt does no harm.
	pub fn phone_receipt(
		&self,
		file: &PhoneFile,
		saved: &[String],
	) -> Result<Vec<u8>, DataError> {
		let tx = self.db.begin_writing()?;
		self.db.batch(PHONES)?;
		for id in saved {
			let sql = "INSERT INTO SiebenPhoneRecords (Sender, GlobalRecordId) VALUES (?1, ?2) ON CONFLICT DO NOTHING";
			self.db.exec(sql, &vals![&file.sender, id])?;
		}
		let sql = "SELECT GlobalRecordId FROM SiebenPhoneRecords WHERE Sender = ?1";
		let rows = self.db.rows(sql, &vals![&file.sender])?;
		let receipt = PhoneReceipt {
			version: packet::VERSION,
			form: file.form.clone(),
			sender: file.sender.clone(),
			ids: rows.iter().filter_map(|row| row[0].text()).collect(),
		};
		tx.commit()?;
		locked::lock(&receipt, &file.reply_to).map_err(io)
	}

	/// Whether files came from this phone before.
	pub fn knows_phone(&self, sender: &str) -> Result<bool, DataError> {
		if !self.db.has_table("SiebenPhoneRecords")? {
			return Ok(false);
		}
		let sql = "SELECT 1 FROM SiebenPhoneRecords WHERE Sender = ?1 LIMIT 1";
		Ok(self.db.row(sql, &vals![sender])?.is_some())
	}

	/// The lock others close their files with. What opens them stays in this
	/// project, and is made the first time.
	pub fn file_lock(&self) -> Result<String, DataError> {
		if let Some(own) = self.file_key()? {
			return public(&own);
		}
		let own = new_key();
		self.db.batch(SETTINGS)?;
		self.db.exec(
			"INSERT INTO SiebenSettings (Name, Value) VALUES (?1, ?2)",
			&vals![BASE_KEY, &own],
		)?;
		public(&own)
	}

	pub(super) fn file_key(&self) -> Result<Option<String>, DataError> {
		if !self.db.has_table("SiebenSettings")? {
			return Ok(None);
		}
		let sql = "SELECT Value FROM SiebenSettings WHERE Name = ?1";
		Ok(self.db.value(sql, &vals![BASE_KEY])?.text())
	}

	/// The file the base gives to others: the form without records, and the
	/// lock. Whoever has it can send records, and read none.
	pub fn save_form_file(&self, form: &str, destination: &Path) -> Result<(), DataError> {
		let details =
			CopyDetails { name: "", address: String::new(), password: "", line: None };
		self.copy_to(form, destination, LocalCopy::FormOnly, &details).map(drop)
	}

	/// Open a file that others locked for this project: records of a copy,
	/// or of a phone.
	pub fn open_locked_file(&self, file: &[u8]) -> Result<Opened, DataError> {
		let own = self.file_key()?.ok_or_else(wrong_file)?;
		match unlock(file, &own)? {
			Packet::Records(r) if r.version <= VERSION => Ok(Opened::Records(r)),
			Packet::Phone(p) if p.version <= packet::VERSION => Ok(Opened::Phone(p)),
			Packet::Records(_) | Packet::Phone(_) => Err(newer_version()),
			Packet::Receipt(_) => Err(wrong_file()),
		}
	}

	/// What the file would change here. Nothing is written.
	pub fn preview_records_file(&self, file: &RecordsFile) -> Result<FilePreview, DataError> {
		let _snapshot = self.db.begin_reading()?;
		self.look_into(file, false)
	}

	fn look_into(&self, file: &RecordsFile, lock: bool) -> Result<FilePreview, DataError> {
		let first = self.check_sender(file)?;
		let (forms, pending, older_form) = self.fitted(file)?;
		let rows = beside_server(&self.db, &forms, &file.source, pending, lock)?;
		let counts = SendPreview::count(&rows);
		let from = file.source.copy_name.clone();
		Ok(FilePreview { from, counts, first, older_form, rows })
	}

	/// The forms here, the records as they fit them, and whether the other
	/// place has an older form. Nothing is taken when an answer has no place.
	fn fitted(&self, file: &RecordsFile) -> Result<(Vec<Form>, Vec<Pending>, bool), DataError> {
		let mut pending = file.pending.clone();
		if let Some(forms) = matching_forms(self, &file.source)? {
			return Ok((forms, pending, false));
		}
		if !self.form_names()?.contains(&file.source.form) {
			return Err(no_place(&file.source.form));
		}
		let old = file.forms()?;
		let next = family::family(self, &file.source.form)?;
		check_supported(self, &next)?;
		for row in &mut pending {
			update::fit(row, &old, &next).map_err(|field| no_place(&field))?;
		}
		Ok((next, pending, true))
	}

	/// Whether nothing came from this copy yet. A copy is known by its word,
	/// and an older file than the last one has nothing to add.
	fn check_sender(&self, file: &RecordsFile) -> Result<bool, DataError> {
		if !self.db.has_table("SiebenSenders")? {
			return Ok(true);
		}
		let sql = "SELECT Word, Made FROM SiebenSenders WHERE CopyId = ?1";
		let Some(row) = self.db.row(sql, &vals![&file.source.copy_id])? else {
			return Ok(true);
		};
		if row[0].text().is_some_and(|word| word != file.word) {
			return Err(DataError::Format("This file does not come from the computer it names. Ask that team before you take it in.".into()));
		}
		if row[1].text().is_some_and(|made| file.made < made) {
			return Err(DataError::Format("Newer records from this computer are here already. This older file has nothing to add.".into()));
		}
		Ok(false)
	}

	/// Remember the newest that came from a copy, by a file or by the line.
	pub(super) fn note_sender(
		&self,
		copy_id: &str,
		word: Option<&str>,
		made: &str,
	) -> Result<(), DataError> {
		self.db.batch(SENDERS)?;
		self.db.exec(
			"INSERT INTO SiebenSenders (CopyId, Word, Made) VALUES (?1, ?2, ?3)
			ON CONFLICT (CopyId) DO UPDATE SET Word = COALESCE(SiebenSenders.Word, excluded.Word),
			Made = MAX(SiebenSenders.Made, excluded.Made)",
			&vals![copy_id, word, made],
		)?;
		Ok(())
	}

	/// Take the records in as the preview showed them, all or nothing. The
	/// receipt comes back, locked for the sender; None when the base changed
	/// since the preview.
	pub fn take_records_file(
		&self,
		file: &RecordsFile,
		shown: &FilePreview,
	) -> Result<Option<Vec<u8>>, DataError> {
		let tx = self.db.begin_writing()?;
		let now = self.look_into(file, true)?;
		if now.rows != shown.rows {
			return Ok(None);
		}
		let (forms, ..) = self.fitted(file)?;
		let attempted: Vec<_> = now.rows.iter().map(to_write).collect();
		let sent = Sent { source: &file.source, rows: &now.rows, attempted: &attempted };
		let written = write_rows(self, &forms, &sent, &now_text());
		if !written.map_err(super::line::used_already)? {
			return Ok(None);
		}
		self.note_sender(&file.source.copy_id, Some(&file.word), &file.made)?;
		let receipt = Receipt {
			version: VERSION,
			copy_id: file.source.copy_id.clone(),
			word: file.word.clone(),
			made: file.made.clone(),
			rows: self.settled(file, &now, &attempted)?,
		};
		let receipt = lock(&Packet::Receipt(receipt), &file.reply_to)?;
		tx.commit()?;
		Ok(Some(receipt))
	}
}

/// The version the copy noted for this file.
fn to_write(row: &PreviewRow) -> Option<Record> {
	match row.action() {
		Action::Insert | Action::Update => row.pending.log.attempts.last().cloned(),
		Action::Conflict | Action::Confirm | Action::Resolved => None,
	}
}

fn no_place(what: &str) -> DataError {
	DataError::Format(format!("The form here has changed, and answers in this file have no place in it now: {what}. Put it back as it was, then open the file again. Nothing was added."))
}

impl RecordsFile {
	/// The forms as they are at the other place.
	fn forms(&self) -> Result<Vec<Form>, DataError> {
		if self.design.fingerprint()? != self.source.fingerprint {
			return Err(wrong_file());
		}
		let folder = tempfile::tempdir().map_err(DataError::Io)?;
		let there = Project::create(&folder.path().join("form.db"), "Form")?;
		self.design.install(&there)?;
		family::family(&there, &self.source.form)
	}
}

impl Project {
	/// What the sender is told about each record.
	fn settled(
		&self,
		file: &RecordsFile,
		now: &FilePreview,
		attempted: &[Option<Record>],
	) -> Result<Vec<Settled>, DataError> {
		let decided = now.rows.iter().any(|row| row.resolution.is_some());
		let back = if now.older_form && decided {
			let here = family::family(self, &file.source.form)?;
			Some((here, file.forms()?))
		} else {
			None
		};
		let rows = now.rows.iter().zip(attempted).zip(&file.pending);
		rows.map(|((row, attempt), sent)| {
			let outcome = outcome(row, attempt.as_ref(), sent, back.as_ref())?;
			Ok(Settled { form: sent.form.clone(), id: sent.id.clone(), outcome })
		})
		.collect()
	}
}

/// `back`: the forms here and there, when those differ. The sender compares
/// and saves in its own form.
fn outcome(
	row: &PreviewRow,
	attempt: Option<&Record>,
	sent: &Pending,
	back: Option<&(Vec<Form>, Vec<Form>)>,
) -> Result<Outcome, DataError> {
	Ok(match (row.action(), &row.resolution) {
		(_, Some(chosen)) => {
			let mut record = chosen.record.clone();
			if let (Some(record), Some((here, there))) = (&mut record, back) {
				let named = |forms: &[Form]| {
					forms.iter().find(|f| f.name == sent.form).cloned()
				};
				let fits = named(here).zip(named(there)).is_some_and(|(a, b)| {
					update::project_answers(record, &a, &b).is_ok()
				});
				if !fits {
					// it waits until they have the new form
					return Ok(Outcome::Check);
				}
			}
			Outcome::Decided { local: sent.local.clone(), record }
		}
		(Action::Conflict, _) => Outcome::Check,
		_ => {
			let there = attempt.or(row.remote.as_ref());
			Outcome::Kept {
				version: fingerprint(sent.log.attempts.last())?,
				at: there.and_then(|record| record.saved_at.clone()),
			}
		}
	})
}

/// The copy's side.
impl Project {
	/// Whether this copy has the base's lock, and so can make files for it.
	pub fn can_make_file(&self) -> Result<bool, DataError> {
		Ok(!self.is_shared() && self.db.has_table("SiebenFileWay")?)
	}

	/// Keep the base's lock in this copy. One that is there stays: records
	/// for one base must not go to another.
	pub(super) fn set_file_lock(&self, base: &str) -> Result<(), DataError> {
		if self.can_make_file()? {
			return Ok(());
		}
		self.db.batch(WAY)?;
		self.db.batch(ATTEMPTS)?;
		self.db.exec(
			"INSERT INTO SiebenFileWay (Base, Own, Word) VALUES (?1, ?2, ?3)",
			&vals![base, new_key(), new_guid()],
		)?;
		Ok(())
	}

	/// Everyone starts from the same form file. From its name on, a copy has
	/// a key and a word that no other copy knows.
	pub(super) fn make_own_key(&self) -> Result<(), DataError> {
		if self.can_make_file()? {
			let sql = "UPDATE SiebenFileWay SET Own = ?1, Word = ?2";
			self.db.exec(sql, &vals![new_key(), new_guid()])?;
		}
		Ok(())
	}

	pub(super) fn base_lock(&self) -> Result<Option<String>, DataError> {
		if !self.can_make_file()? {
			return Ok(None);
		}
		Ok(self.db.value("SELECT Base FROM SiebenFileWay", &[])?.text())
	}

	/// Write the locked file with every record the base has not confirmed.
	/// Returns how many those are; None, and no file, when it has them all.
	pub fn make_records_file(&self, to: &Path) -> Result<Option<usize>, DataError> {
		let source = self.require_offline_source()?;
		let way = self.file_way()?;
		let tx = self.db.begin_writing()?;
		let forms = matching_forms(self, &source)?
			.ok_or_else(|| DataError::Format("The local form has changed.".into()))?;
		let made = time_after(&way.made);
		self.note_attempts(&log::pending(&self.db, &forms)?, &made)?;
		let pending = log::pending(&self.db, &forms)?;
		if pending.is_empty() {
			return Ok(None);
		}
		let count = pending.len();
		let file = RecordsFile {
			version: VERSION,
			source,
			word: way.word,
			made: made.clone(),
			reply_to: public(&way.own)?,
			pending,
			design: Design::read(self, &forms)?,
		};
		let bytes = lock(&Packet::Records(Box::new(file)), &way.base)?;
		self.db.exec("UPDATE SiebenFileWay SET Made = ?1", &vals![made])?;
		save_whole(to, &bytes)?;
		tx.commit()?;
		Ok(Some(count))
	}

	/// Note what goes into the file before it leaves: when the base has it
	/// and the receipt is lost, the next file still knows its own records.
	fn note_attempts(&self, pending: &[Pending], made: &str) -> Result<(), DataError> {
		for row in pending {
			let last = row.log.attempts.last();
			if last.is_some_and(|last| last.same_answers(&row.local)) {
				continue;
			}
			let record = Record { saved_at: Some(made.into()), ..row.local.clone() };
			self.db.exec(
				"INSERT INTO SiebenFileAttempts VALUES (?1, ?2, ?3)",
				&vals![&row.id, made, encode_record(&row.id, &record)?],
			)?;
		}
		Ok(())
	}

	/// Read the base's receipt: its records are no longer waiting, and what
	/// the base decided is taken over. Returns how many it confirmed.
	pub fn take_receipt(&self, file: &[u8]) -> Result<usize, DataError> {
		let source = self.require_offline_source()?;
		let way = self.file_way()?;
		let receipt = match unlock(file, &way.own)? {
			Packet::Receipt(receipt) if receipt.version <= VERSION => receipt,
			Packet::Receipt(_) => return Err(newer_version()),
			Packet::Records(_) | Packet::Phone(_) => return Err(wrong_file()),
		};
		if receipt.copy_id != source.copy_id || receipt.word != way.word {
			return Err(wrong_file());
		}
		if receipt.made < way.received {
			return Err(DataError::Format(
				"A newer receipt was read already. This one has nothing to add."
					.into(),
			));
		}
		let tx = self.db.begin_writing()?;
		let attempts = attempts(&self.db)?;
		for row in &receipt.rows {
			self.settle(row, attempts.get(&row.id), &receipt.made)?;
		}
		self.db.exec("UPDATE SiebenFileWay SET Received = ?1", &vals![&receipt.made])?;
		tx.commit()?;
		let open = |row: &&Settled| !matches!(row.outcome, Outcome::Check);
		Ok(receipt.rows.iter().filter(open).count())
	}

	fn settle(
		&self,
		row: &Settled,
		attempts: Option<&Vec<Record>>,
		made: &str,
	) -> Result<(), DataError> {
		match &row.outcome {
			Outcome::Kept { version, at } => {
				let mut kept = None;
				for attempt in attempts.into_iter().flatten() {
					if fingerprint(Some(attempt))? == *version {
						kept = Some(attempt);
					}
				}
				// not from this copy as it is now: it was put back from
				// a backup, and goes to the base again
				let Some(kept) = kept else { return Ok(()) };
				let agreed = Record { saved_at: at.clone(), ..kept.clone() };
				self.agree(&row.id, Some(&encode(&agreed)?), false)?;
			}
			Outcome::Check => self.agree(&row.id, None, true)?,
			Outcome::Decided { local, record } => {
				let form = self.form(&row.form)?;
				let id = std::iter::once(row.id.clone());
				let now = log::read_selected(&self.db, &form, id, false)?;
				if now.get(&row.id) != Some(local) {
					// changed here since: it goes to the base again
					return Ok(());
				}
				conflicts::apply_resolution(
					self,
					&form,
					&row.id,
					local,
					record.as_ref(),
				)?;
				let agreed = record.as_ref().map(encode).transpose()?;
				self.agree(&row.id, agreed.as_deref(), false)?;
			}
		}
		self.db.exec(
			"DELETE FROM SiebenFileAttempts WHERE GlobalRecordId = ?1 AND SavedAt <= ?2",
			&vals![&row.id, made],
		)?;
		Ok(())
	}

	/// The version both sides have now; without one the old stays.
	fn agree(&self, id: &str, agreed: Option<&str>, check: bool) -> Result<(), DataError> {
		self.db.exec("INSERT INTO SiebenSendLog (GlobalRecordId, Agreed, NeedsCheck) VALUES (?1, ?2, ?3)
			ON CONFLICT (GlobalRecordId) DO UPDATE SET Agreed = COALESCE(excluded.Agreed, SiebenSendLog.Agreed),
			Attempted = NULL, NeedsCheck = excluded.NeedsCheck, Batch = NULL",
			&vals![id, agreed, check])?;
		Ok(())
	}

	fn file_way(&self) -> Result<Way, DataError> {
		let row = if self.can_make_file()? {
			let sql = "SELECT Base, Own, Word, Made, Received FROM SiebenFileWay";
			self.db.row(sql, &[])?
		} else {
			None
		};
		let row = row.ok_or_else(|| {
			DataError::Format("This project does not know how to lock a file for the base. Ask the base for a form file, and open it here.".into())
		})?;
		let text = |i: usize| row[i].text().unwrap_or_default();
		Ok(Way {
			base: text(0),
			own: text(1),
			word: text(2),
			made: text(3),
			received: text(4),
		})
	}
}

struct Way {
	base: String,
	own: String,
	word: String,
	made: String,
	received: String,
}

/// What went into files and is not confirmed, by record, the oldest first.
pub(super) fn attempts(db: &crate::db::Db) -> Result<BTreeMap<String, Vec<Record>>, DataError> {
	let mut attempts: BTreeMap<String, Vec<Record>> = BTreeMap::new();
	if db.is_pg() || !db.has_table("SiebenFileAttempts")? {
		return Ok(attempts);
	}
	let sql = "SELECT GlobalRecordId, Answers FROM SiebenFileAttempts ORDER BY rowid";
	for row in db.rows(sql, &[])? {
		if let (Some(id), Some(record)) = (row[0].text(), log::decode(&row[1])?) {
			attempts.entry(id).or_default().push(record);
		}
	}
	Ok(attempts)
}
