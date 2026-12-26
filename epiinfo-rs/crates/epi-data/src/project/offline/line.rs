//! A base without a server: another computer asks, and the Enter that has the
//! project open answers. Here are the questions and the answers; how they
//! travel is the program's business. Records are compared, written and
//! recorded exactly as with a server.

use super::log::{self, Record};
use super::preview::{beside_server, matching_forms, server_outcome, PreviewRow, SendPreview};
use super::send::{confirm, prepare, write_rows, Sent};
use super::{
	encode_record, sending_hours, CopyDetails, LocalCopy, OfflineSource, SendCounts,
	SendOutcome, LINE, SETTINGS,
};
use crate::project::{new_guid, now_text, Project};
use crate::{vals, DataError};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Carries a question to the base and brings its answer.
/// [`DataError::ServerNotReachable`] when the base is not there.
pub type Asking<'a> = &'a dyn Fn(&[u8]) -> Result<Vec<u8>, DataError>;

#[derive(Serialize, Deserialize)]
enum Question {
	/// Which forms are there?
	Forms,
	/// This form, without records, as a project file.
	Take { form: String },
	/// What does the base have beside these records?
	Look { source: OfflineSource, pending: Vec<log::Pending> },
	/// Write what the preview showed.
	Send(Delivery),
}

#[derive(Serialize, Deserialize)]
struct Delivery {
	source: OfflineSource,
	rows: Vec<PreviewRow>,
	attempted: Vec<Option<Record>>,
	time: String,
}

#[derive(Serialize, Deserialize)]
enum Answer {
	Forms(Vec<String>),
	/// The file, in base64.
	File(String),
	Beside {
		rows: Vec<PreviewRow>,
		hours: Option<String>,
	},
	Written,
	FormChanged,
	PreviewChanged,
	Refused(String),
}

/// What an answered question changed at the base, to show there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arrived {
	FormTaken(String),
	Records { from: String, counts: SendCounts },
}

/// The form another computer takes from the base.
pub struct Taken<'a> {
	pub form: &'a str,
	/// The name of the place where records will be entered.
	pub place: &'a str,
	/// How to find the base again; see [`Project::offline_line`].
	pub line: &'a str,
}

/// The answer to a question that may not be asked.
pub fn refusal(why: &str) -> Vec<u8> {
	pack(&Answer::Refused(why.into())).unwrap_or_default()
}

fn pack(value: &impl Serialize) -> Result<Vec<u8>, DataError> {
	serde_json::to_vec(value).map_err(|e| DataError::Format(e.to_string()))
}

/// Ask, and read the answer. A refusal comes back as the error it is.
fn ask(asking: Asking, question: &Question) -> Result<Answer, DataError> {
	match serde_json::from_slice(&asking(&pack(question)?)?) {
		Ok(Answer::Refused(why)) => Err(DataError::Format(why)),
		Ok(answer) => Ok(answer),
		Err(_) => Err(unclear()),
	}
}

fn unclear() -> DataError {
	DataError::Format("The two computers have different versions of Epi Info Sieben. Install the newest on both.".into())
}

/// The names of the base's forms.
pub fn ask_forms(asking: Asking) -> Result<Vec<String>, DataError> {
	match ask(asking, &Question::Forms)? {
		Answer::Forms(names) => Ok(names),
		_ => Err(unclear()),
	}
}

fn fetch(asking: Asking, form: &str, destination: &Path) -> Result<Project, DataError> {
	let Answer::File(text) = ask(asking, &Question::Take { form: form.into() })? else {
		return Err(unclear());
	};
	let file = base64::engine::general_purpose::STANDARD.decode(text);
	std::fs::write(destination, file.map_err(|_| unclear())?).map_err(DataError::Io)?;
	Project::open(destination)
}

/// Take a form from the base into a new file, to enter records there.
pub fn take_form(asking: Asking, taken: &Taken, destination: &Path) -> Result<Project, DataError> {
	let folder = destination.parent().unwrap_or(Path::new("."));
	let new = tempfile::NamedTempFile::new_in(folder).map_err(DataError::Io)?;
	let copy = fetch(asking, taken.form, new.path())?;
	copy.name_copy(taken.place)?;
	copy.set_offline_line(taken.line)?;
	drop(copy);
	// never over a file that is there
	new.persist_noclobber(destination).map_err(|e| DataError::Io(e.error))?;
	Project::open(destination)
}

/// The base's side.
impl Project {
	/// Answer a question of another computer, and say what it changed here.
	pub fn answer(&self, question: &[u8]) -> (Vec<u8>, Option<Arrived>) {
		let answer = serde_json::from_slice(question)
			.map_err(|_| unclear())
			.and_then(|question| self.answer_to(question))
			.and_then(|(answer, arrived)| Ok((pack(&answer)?, arrived)));
		answer.unwrap_or_else(|why| (refusal(&why.to_string()), None))
	}

	fn answer_to(&self, question: Question) -> Result<(Answer, Option<Arrived>), DataError> {
		if self.offline_source()?.is_some() {
			return Err(DataError::Format(
				"The project open at the base is itself a copy.".into(),
			));
		}
		match question {
			Question::Forms => Ok((Answer::Forms(self.form_names()?), None)),
			Question::Take { form } => {
				let file = Answer::File(self.form_file(&form)?);
				Ok((file, Some(Arrived::FormTaken(form))))
			}
			Question::Look { source, pending } => {
				Ok((self.look(&source, pending)?, None))
			}
			Question::Send(delivery) => self.take_in(&delivery),
		}
	}

	/// The form without records, and no word about the base in it.
	fn form_file(&self, form: &str) -> Result<String, DataError> {
		let folder = tempfile::tempdir().map_err(DataError::Io)?;
		let path = folder.path().join("form.db");
		let details =
			CopyDetails { name: "", address: String::new(), password: "", line: None };
		drop(self.copy_to(form, &path, LocalCopy::FormOnly, &details)?);
		let bytes = std::fs::read(&path).map_err(DataError::Io)?;
		Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
	}

	fn look(
		&self,
		source: &OfflineSource,
		pending: Vec<log::Pending>,
	) -> Result<Answer, DataError> {
		let _snapshot = self.db.begin_reading()?;
		let Some(forms) = matching_forms(self, source)? else {
			return Ok(Answer::FormChanged);
		};
		Ok(Answer::Beside {
			rows: beside_server(&self.db, &forms, source, pending, false)?,
			hours: sending_hours(&self.db)?,
		})
	}

	/// All of it or nothing, and only when the base is still as it was in the
	/// preview.
	fn take_in(&self, sent: &Delivery) -> Result<(Answer, Option<Arrived>), DataError> {
		if sent.rows.len() != sent.attempted.len() {
			return Err(unclear());
		}
		let tx = self.db.begin_writing()?;
		let Some(forms) = matching_forms(self, &sent.source)? else {
			return Ok((Answer::FormChanged, None));
		};
		let pending = sent.rows.iter().map(|row| row.pending.clone()).collect();
		if beside_server(&self.db, &forms, &sent.source, pending, true)? != sent.rows {
			return Ok((Answer::PreviewChanged, None));
		}
		let rows =
			Sent { source: &sent.source, rows: &sent.rows, attempted: &sent.attempted };
		if !write_rows(self, &forms, &rows, &sent.time).map_err(used_already)? {
			return Ok((Answer::PreviewChanged, None));
		}
		// a file made before this has nothing to add
		self.note_sender(&sent.source.copy_id, None, &sent.time)?;
		tx.commit()?;
		let counts = SendPreview::count(&sent.rows);
		let from = sent.source.copy_name.clone();
		Ok((Answer::Written, Some(Arrived::Records { from, counts })))
	}
}

/// An ID that may be used once is used by another record of the base.
pub(super) fn used_already(error: DataError) -> DataError {
	let DataError::Sql(text) = &error else { return error };
	let Some((_, at)) = text.split_once("UNIQUE constraint failed: ") else { return error };
	let field = at.rsplit('.').next().unwrap_or(at).trim();
	DataError::Format(format!("Nothing was sent: a value of {field} is already used by another record at the base. Change it here, then send again."))
}

/// The other computer's side: as [`Project::preview_send`] and the others, but
/// by asking.
impl Project {
	/// Change how this copy finds the base, when the base has a new key.
	pub fn set_offline_line(&self, line: &str) -> Result<(), DataError> {
		self.require_offline_source()?;
		let tx = self.db.begin()?;
		if !self.db.has_table("SiebenOfflineLine")? {
			self.db.batch(LINE)?;
		}
		self.db.exec("DELETE FROM SiebenOfflineLine", &[])?;
		self.db.exec("INSERT INTO SiebenOfflineLine VALUES (?1)", &vals![line])?;
		tx.commit()
	}

	pub fn preview_by_asking(
		&self,
		asking: Asking,
	) -> Result<SendOutcome<SendPreview>, DataError> {
		server_outcome(self.look_by_asking(asking))
	}

	fn look_by_asking(&self, asking: Asking) -> Result<SendOutcome<SendPreview>, DataError> {
		let source = self.require_offline_source()?;
		let Some(forms) = matching_forms(self, &source)? else {
			return Ok(SendOutcome::LocalFormChanged);
		};
		let pending = log::pending(&self.db, &forms)?;
		for record in &pending {
			encode_record(&record.id, &record.local)?;
		}
		let copy_id = source.copy_id.clone();
		match ask(asking, &Question::Look { source, pending })? {
			Answer::Beside { rows, hours } => {
				self.cache_hours(&hours)?;
				Ok(SendOutcome::Ready(SendPreview { rows, copy_id }))
			}
			Answer::FormChanged => Ok(SendOutcome::FormChanged),
			_ => Err(unclear()),
		}
	}

	pub fn send_by_asking(
		&self,
		preview: &SendPreview,
		asking: Asking,
		backup: &Path,
	) -> Result<SendOutcome<SendCounts>, DataError> {
		server_outcome(self.deliver_by_asking(preview, asking, backup))
	}

	/// What will be written is recorded here first: when the answer is lost,
	/// the next preview finds the records at the base and knows them.
	fn deliver_by_asking(
		&self,
		preview: &SendPreview,
		asking: Asking,
		backup: &Path,
	) -> Result<SendOutcome<SendCounts>, DataError> {
		let source = self.require_offline_source()?;
		if source.copy_id != preview.copy_id {
			return Ok(SendOutcome::PreviewChanged);
		}
		if preview.rows.is_empty() {
			return Ok(SendOutcome::Ready(preview.counts()));
		}
		self.backup_to(backup)?;
		let tx = self.db.begin()?;
		let Some(forms) = matching_forms(self, &source)? else {
			return Ok(SendOutcome::LocalFormChanged);
		};
		if !log::pending(&self.db, &forms)?
			.iter()
			.eq(preview.rows.iter().map(|r| &r.pending))
		{
			return Ok(SendOutcome::PreviewChanged);
		}
		let (batch, time) = (new_guid(), now_text());
		let attempted = prepare(&self.db, &preview.rows, &batch, &time)?;
		tx.commit()?;
		let rows = preview.rows.clone();
		let delivery = Delivery { source, rows, attempted: attempted.clone(), time };
		match ask(asking, &Question::Send(delivery))? {
			Answer::Written => {
				confirm(self, &forms, &preview.rows, &attempted, &batch)?;
				Ok(SendOutcome::Ready(preview.counts()))
			}
			Answer::FormChanged => Ok(SendOutcome::FormChanged),
			Answer::PreviewChanged => Ok(SendOutcome::PreviewChanged),
			_ => Err(unclear()),
		}
	}

	pub fn update_by_asking(
		&self,
		asking: Asking,
		backup: &Path,
	) -> Result<SendOutcome<bool>, DataError> {
		server_outcome(self.update_from_file(asking, backup))
	}

	fn update_from_file(
		&self,
		asking: Asking,
		backup: &Path,
	) -> Result<SendOutcome<bool>, DataError> {
		let source = self.require_offline_source()?;
		let folder = tempfile::tempdir().map_err(DataError::Io)?;
		let base = fetch(asking, &source.form, &folder.path().join("form.db"))?;
		if let Some(lock) = base.base_lock()? {
			self.set_file_lock(&lock)?;
		}
		let outcome = self.update_form_from(&source, &base, backup)?;
		// the file knows the hours as copies do, not as a base does
		self.cache_hours(&base.require_offline_source()?.sending_hours)?;
		Ok(outcome)
	}
}

const PASS: &str = "LinePass";

/// The word others must know to be answered. It is kept in the project: a
/// project moved to another folder still knows its people.
impl Project {
	pub fn line_pass(&self) -> Result<Option<String>, DataError> {
		if !self.db.has_table("SiebenSettings")? {
			return Ok(None);
		}
		let sql = "SELECT Value FROM SiebenSettings WHERE Name = ?1";
		Ok(self.db.value(sql, &vals![PASS])?.text())
	}

	/// With a new word, those who have the old one are not answered any more.
	pub fn set_line_pass(&self, pass: &str) -> Result<(), DataError> {
		self.db.batch(SETTINGS)?;
		self.db.exec(
			"INSERT INTO SiebenSettings (Name, Value) VALUES (?1, ?2)
			ON CONFLICT (Name) DO UPDATE SET Value = excluded.Value",
			&vals![PASS, pass],
		)?;
		Ok(())
	}
}
