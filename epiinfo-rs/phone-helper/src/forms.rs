//! Forms whose records travel in files. ODK Collect hands its finished
//! records over to this app (serve.rs); they are kept here, one folder each,
//! until a receipt says that the base has them.

use epi_phone::locked::{self, is_locked_file, Refused};
use epi_phone::packet::{self, FormFile, PhoneFile, PhonePicture, PhoneReceipt, PhoneRecord};
use md5::Digest;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// Messengers and mail take files of this size; more records go in a second.
const ONE_FILE: u64 = 15 * 1024 * 1024;

/// A form and what belongs to this phone alone.
#[derive(Clone, Serialize, Deserialize)]
pub struct Kept {
	pub form: FormFile,
	/// Opens the receipts.
	key: String,
	/// The word the base knows this phone by.
	sender: String,
	/// Part of the address ODK Collect uses: no other app can guess it.
	pub path: String,
	/// How the person calls themselves, or their place.
	#[serde(default)]
	name: String,
	/// When the last file was made; empty when none was.
	#[serde(default)]
	last: String,
}

/// A file that was opened, and what it did.
#[derive(Debug, PartialEq)]
pub enum Opened {
	Form { id: String, title: String },
	Receipt { title: String, arrived: usize },
}

/// The files made to send, and how many records are in them.
#[derive(Debug, PartialEq)]
pub struct Made {
	pub files: Vec<PathBuf>,
	pub records: usize,
}

pub struct Forms {
	dir: PathBuf,
	/// One at a time changes what is in the folders.
	busy: Mutex<()>,
}

fn said(what: &str) -> impl Fn(std::io::Error) -> String + '_ {
	move |e| format!("{what}: {e}")
}

/// Whole or not at all, also when the phone goes off in between.
fn write(to: &Path, bytes: &[u8]) -> Result<(), String> {
	use std::io::Write;
	let new = to.with_file_name(".new");
	let written = std::fs::File::create(&new).and_then(|mut f| {
		f.write_all(bytes)?;
		f.sync_all()
	});
	written.and_then(|()| std::fs::rename(&new, to)).map_err(said("It could not be kept"))
}

/// The names in a folder; none when there is no such folder.
fn names(dir: &Path) -> Result<Vec<String>, String> {
	let entries = match std::fs::read_dir(dir) {
		Ok(entries) => entries,
		Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
		Err(e) => return Err(said("The records cannot be read")(e)),
	};
	let mut names = Vec::new();
	for entry in entries {
		let entry = entry.map_err(said("The records cannot be read"))?;
		names.push(entry.file_name().to_string_lossy().to_string());
	}
	names.retain(|name| !name.starts_with('.'));
	names.sort();
	Ok(names)
}

/// Only what is safe as the name of a file or folder.
fn safe(name: &str) -> bool {
	!name.is_empty()
		&& name.len() <= 200
		&& !name.starts_with('.')
		&& !name.contains(['/', '\0'])
}

/// A messenger may send a file hours later, so only old ones are removed.
fn clear_old(dir: &Path) -> Result<(), String> {
	const THREE_DAYS: Duration = Duration::from_secs(3 * 24 * 3600);
	for name in names(dir)? {
		let file = dir.join(name);
		let made = std::fs::metadata(&file)
			.and_then(|about| about.modified())
			.map_err(said("An old file cannot be read"))?;
		// a clock that was set back gives no age: such a file stays
		if made.elapsed().is_ok_and(|age| age > THREE_DAYS) {
			std::fs::remove_file(&file).map_err(said("An old file is in the way"))?;
		}
	}
	Ok(())
}

fn random_word() -> Result<String, String> {
	let mut bytes = [0u8; 16];
	getrandom::fill(&mut bytes).map_err(|e| format!("No random numbers: {e}"))?;
	Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

impl Forms {
	pub fn open(dir: &Path) -> Result<Forms, String> {
		std::fs::create_dir_all(dir).map_err(said("The records cannot be kept"))?;
		Ok(Forms { dir: dir.into(), busy: Mutex::default() })
	}

	fn alone(&self) -> MutexGuard<'_, ()> {
		self.busy.lock().unwrap_or_else(|e| e.into_inner())
	}

	fn kept(&self, id: &str) -> Result<Kept, String> {
		let text = std::fs::read(self.dir.join(id).join("form.json"))
			.map_err(said("The form cannot be read"))?;
		serde_json::from_slice(&text).map_err(|e| format!("The form is damaged: {e}"))
	}

	fn keep(&self, kept: &Kept) -> Result<(), String> {
		let text = serde_json::to_vec(kept).map_err(|e| e.to_string())?;
		write(&self.dir.join(&kept.form.id).join("form.json"), &text)
	}

	/// All forms that can be read, in the order of their titles. One that is
	/// damaged does not keep the others from their work: `state` names it.
	pub fn all(&self) -> Result<Vec<Kept>, String> {
		let ids = names(&self.dir)?;
		let mut all: Vec<Kept> = ids.iter().filter_map(|id| self.kept(id).ok()).collect();
		all.sort_by(|a, b| a.form.title.cmp(&b.form.title));
		Ok(all)
	}

	/// The file says what it is: a form, or the base's receipt.
	pub fn open_file(&self, bytes: &[u8]) -> Result<Opened, String> {
		const NEWER: &str = "This file was made with a newer Epi Info Sieben. Install the newest EpiInfoSieben Link, then open it again.";
		let _alone = self.alone();
		match FormFile::read(bytes) {
			Some(Ok(form)) => self.add(form),
			Some(Err(Refused::OtherVersion)) => Err(NEWER.into()),
			Some(Err(Refused::Wrong)) => {
				Err("This form is damaged. Ask for it again.".into())
			}
			None if is_locked_file(bytes) => self.receipt(bytes),
			None => Err("This is not a form for phones, and not a receipt.".into()),
		}
	}

	/// A new form, or a newer one in the place of the old. The records stay.
	fn add(&self, form: FormFile) -> Result<Opened, String> {
		if !safe(&form.id) || form.lock.is_empty() {
			return Err("This form is damaged. Ask for it again.".into());
		}
		// `Kept::xml` names this app as the place to send to
		let elsewhere =
			form.xml.contains("<submission") || form.xml.contains(":submission");
		if elsewhere || !form.xml.contains("</model>") {
			return Err("This form would send its records somewhere else. Ask your base for a new one.".into());
		}
		let opened = Opened::Form { id: form.id.clone(), title: form.title.clone() };
		let dir = self.dir.join(&form.id);
		if dir.join("form.json").exists() {
			let old = self.kept(&form.id)?;
			if old.form.lock != form.lock {
				return Err("This form names another base than before. Ask your base. If it is right, remove the form here first, then open this file again.".into());
			}
			self.keep(&Kept { form, ..old })?;
			return Ok(opened);
		}
		std::fs::create_dir_all(&dir).map_err(said("The form could not be kept"))?;
		let (key, sender, path) = (locked::new_key(), random_word()?, random_word()?);
		// who has given a name for one form is not asked again
		let name = self.all()?.pop().map(|other| other.name).unwrap_or_default();
		let last = String::new();
		self.keep(&Kept { form, key, sender, path, name, last })?;
		Ok(opened)
	}

	/// How the base will see this phone, for every form here.
	pub fn call(&self, name: &str) -> Result<(), String> {
		let _alone = self.alone();
		for kept in self.all()? {
			self.keep(&Kept { name: name.trim().into(), ..kept })?;
		}
		Ok(())
	}

	/// Forget a form, with the records the base may not have.
	pub fn remove(&self, id: &str) -> Result<(), String> {
		let _alone = self.alone();
		if !safe(id) {
			return Err("There is no such form".into());
		}
		std::fs::remove_dir_all(self.dir.join(id)).map_err(said("It could not be removed"))
	}

	fn records(&self, id: &str) -> PathBuf {
		self.dir.join(id).join("records")
	}

	/// The records that are here whole, all of their pictures came, and that
	/// the base has not confirmed. One on the list of receipts may still lie
	/// here, when the phone went off before it was put away.
	fn waiting(&self, form: &str) -> Result<Vec<String>, String> {
		let dir = self.records(form);
		let arrived = self.arrived(form)?;
		let mut ids = names(&dir)?;
		ids.retain(|id| !arrived.contains(id) && dir.join(id).join("whole").exists());
		Ok(ids)
	}

	fn arrived(&self, form: &str) -> Result<BTreeSet<String>, String> {
		match std::fs::read_to_string(self.dir.join(form).join("arrived")) {
			Ok(text) => Ok(text.lines().map(str::to_string).collect()),
			Err(e) if e.kind() == ErrorKind::NotFound => Ok(BTreeSet::new()),
			Err(e) => Err(said("The list of receipts cannot be read")(e)),
		}
	}

	/// The base lost its records. Its receipts no longer count, so that the
	/// records can be handed over and sent once more.
	pub fn again(&self, form: &str) -> Result<(), String> {
		let _alone = self.alone();
		self.kept(form)?;
		write(&self.dir.join(form).join("arrived"), b"")
	}

	/// Keep what ODK Collect hands over. `more`: other pictures of the same
	/// record follow. When this returns well, the record is on the disk.
	pub fn receive(
		&self,
		form: &str,
		xml: &str,
		files: &[(String, &[u8])],
		more: bool,
	) -> Result<(), String> {
		let (of, id) = packet::ids(xml)?;
		if of != form {
			return Err("This record belongs to another form".into());
		}
		if let Some((name, _)) = files.iter().find(|(name, _)| !safe(name)) {
			return Err(format!("The name of a picture cannot be used: {name}"));
		}
		let _alone = self.alone();
		if self.arrived(form)?.contains(&id) {
			return Ok(());
		}
		let dir = self.records(form).join(&id);
		std::fs::create_dir_all(dir.join("files")).map_err(said("It could not be kept"))?;
		for (name, bytes) in files {
			write(&dir.join("files").join(name), bytes)?;
		}
		write(&dir.join("record.xml"), xml.as_bytes())?;
		if more {
			return Ok(());
		}
		write(&dir.join("whole"), b"")
	}

	/// How many of the waiting records were never put in a file to send.
	fn fresh(&self, form: &str) -> Result<usize, String> {
		let dir = self.records(form);
		let ids = self.waiting(form)?;
		Ok(ids.iter().filter(|id| !dir.join(id).join("in-file").exists()).count())
	}

	/// Lock every record the base has not confirmed into files to send.
	/// `stamp`: the time, as part of the file's name.
	pub fn make_files(&self, id: &str, to: &Path, stamp: &str) -> Result<Made, String> {
		let _alone = self.alone();
		let mut kept = self.kept(id)?;
		std::fs::create_dir_all(to).map_err(said("The file could not be made"))?;
		clear_old(to)?;
		let ids = self.waiting(id)?;
		let (mut files, mut records, mut size) = (Vec::new(), Vec::new(), 0);
		for one in &ids {
			let (record, bytes) = self.record(id, one)?;
			if size + bytes > ONE_FILE && !records.is_empty() {
				let full = std::mem::take(&mut records);
				files.push(self.lock(&kept, full, to, stamp)?);
				size = 0;
			}
			records.push(record);
			size += bytes;
		}
		if !records.is_empty() {
			files.push(self.lock(&kept, records, to, stamp)?);
			kept.last = stamp.into();
		}
		for one in &ids {
			write(&self.records(id).join(one).join("in-file"), b"")?;
		}
		self.keep(&kept)?;
		Ok(Made { files, records: ids.len() })
	}

	/// One record, and about how much room it takes.
	fn record(&self, form: &str, id: &str) -> Result<(PhoneRecord, u64), String> {
		let dir = self.records(form).join(id);
		let xml = std::fs::read_to_string(dir.join("record.xml"))
			.map_err(said("A record cannot be read"))?;
		let mut size = xml.len() as u64;
		let mut files = Vec::new();
		for name in names(&dir.join("files"))? {
			let bytes = std::fs::read(dir.join("files").join(&name))
				.map_err(said("A picture cannot be read"))?;
			size += bytes.len() as u64;
			files.push(PhonePicture { name, bytes });
		}
		Ok((PhoneRecord { id: id.into(), xml, files }, size))
	}

	fn lock(
		&self,
		kept: &Kept,
		records: Vec<PhoneRecord>,
		to: &Path,
		stamp: &str,
	) -> Result<PathBuf, String> {
		let file = PhoneFile {
			version: packet::VERSION,
			form: kept.form.id.clone(),
			sender: kept.sender.clone(),
			name: kept.name.clone(),
			reply_to: locked::public(&kept.key)?,
			records,
		};
		let plain =
			|c: char| if c.is_control() || "/\\:*?\"<>|".contains(c) { '-' } else { c };
		let name: String = kept.name.chars().map(plain).take(40).collect();
		let start = format!("records-{}_{stamp}", name.trim());
		let mut path = to.join(format!("{start}.sieben"));
		let mut number = 1;
		// an earlier file of this minute may still be on its way
		while path.exists() {
			number += 1;
			path = to.join(format!("{start}_{number}.sieben"));
		}
		std::fs::write(&path, file.lock(&kept.form.lock)?)
			.map_err(said("The file could not be made"))?;
		Ok(path)
	}

	/// The base has these records: they are not sent again.
	fn receipt(&self, bytes: &[u8]) -> Result<Opened, String> {
		for kept in self.all()? {
			let receipt: PhoneReceipt = match locked::unlock(bytes, &kept.key) {
				Ok(receipt) => receipt,
				Err(Refused::Wrong) => continue,
				Err(Refused::OtherVersion) => {
					return Err("This receipt is from a newer Epi Info Sieben. Install the newest EpiInfoSieben Link.".into())
				}
			};
			if receipt.sender != kept.sender {
				continue;
			}
			let title = kept.form.title.clone();
			let arrived = self.settle(&kept.form.id, receipt.ids)?;
			if self.waiting(&kept.form.id)?.is_empty() {
				// the last file is done with
				self.keep(&Kept { last: String::new(), ..kept })?;
			}
			return Ok(Opened::Receipt { title, arrived });
		}
		Err("This is not a receipt for this phone. A file with records is opened at the base.".into())
	}

	/// First the list, then the records: cut short, nothing is lost. Gives how
	/// many records the receipt names, the same when it is opened again.
	fn settle(&self, form: &str, ids: Vec<String>) -> Result<usize, String> {
		let mut arrived = self.arrived(form)?;
		let named: BTreeSet<String> = ids.into_iter().filter(|id| safe(id)).collect();
		let count = named.len();
		arrived.extend(named);
		let list: Vec<&str> = arrived.iter().map(String::as_str).collect();
		write(&self.dir.join(form).join("arrived"), list.join("\n").as_bytes())?;
		for id in names(&self.records(form))?.iter().filter(|id| arrived.contains(*id)) {
			std::fs::remove_dir_all(self.records(form).join(id))
				.map_err(said("A record that arrived could not be put away"))?;
		}
		Ok(count)
	}

	/// For the screen.
	pub fn state(&self, port: u16) -> Result<serde_json::Value, String> {
		let mut out = Vec::new();
		for kept in self.all()? {
			out.push(serde_json::json!({
				"id": kept.form.id,
				"title": kept.form.title,
				"name": kept.name,
				"last": kept.last,
				"waiting": self.waiting(&kept.form.id)?.len(),
				"fresh": self.fresh(&kept.form.id)?,
				"arrived": self.arrived(&kept.form.id)?.len(),
				"url": kept.url(port),
				"hash": kept.hash(port),
			}));
		}
		for id in names(&self.dir)? {
			if let Err(wrong) = self.kept(&id) {
				out.push(serde_json::json!({ "id": id, "wrong": wrong }));
			}
		}
		Ok(out.into())
	}
}

impl Kept {
	pub fn url(&self, port: u16) -> String {
		format!("http://127.0.0.1:{port}/{}", self.path)
	}

	/// The form as ODK Collect gets it. It names this app as the place to
	/// send to: without that, "Send" in a project made for another server
	/// would give the records to that server.
	pub fn xml(&self, port: u16) -> String {
		let here = format!(
			"<submission action=\"{}/submission\" method=\"post\"/></model>",
			self.url(port)
		);
		self.form.xml.replacen("</model>", &here, 1)
	}

	/// What ODK Collect tells versions of a form apart by.
	pub fn hash(&self, port: u16) -> String {
		let digest = md5::Md5::digest(self.xml(port).as_bytes());
		digest.iter().map(|b| format!("{b:02x}")).collect()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn form(lock: &str) -> FormFile {
		FormFile {
			sieben_phone_form: 1,
			id: "sieben_a_1".into(),
			title: "Cases".into(),
			version: "1".into(),
			xml: "<model></model>".into(),
			lock: lock.into(),
			spare: None,
		}
	}

	fn xml(id: &str) -> String {
		format!("<data id=\"sieben_a_1\"><meta><instanceID>uuid:{id}</instanceID></meta></data>")
	}

	#[derive(Deserialize)]
	enum FromPhone {
		Phone(PhoneFile),
	}

	#[test]
	fn records_wait_until_the_receipt() {
		let dir = tempfile::tempdir().unwrap();
		let forms = Forms::open(&dir.path().join("forms")).unwrap();
		let out = dir.path().join("out");
		let base = locked::new_key();
		let file = form(&locked::public(&base).unwrap()).write().unwrap();
		assert!(matches!(forms.open_file(&file).unwrap(), Opened::Form { .. }));
		let id = "sieben_a_1";
		assert_eq!(forms.make_files(id, &out, "t").unwrap().records, 0);
		forms.call(" North/2 ").unwrap();

		forms.receive(id, &xml("11111111"), &[("1.jpg".into(), b"one")], true).unwrap();
		assert_eq!(forms.waiting(id).unwrap().len(), 0, "a picture is still to come");
		forms.receive(id, &xml("11111111"), &[("2.jpg".into(), b"two")], false).unwrap();
		forms.receive(id, &xml("22222222"), &[], false).unwrap();
		assert_eq!(forms.fresh(id).unwrap(), 2);
		let made = forms.make_files(id, &out, "t").unwrap();
		assert_eq!((made.files.len(), made.records), (1, 2));
		assert_eq!((forms.fresh(id).unwrap(), forms.waiting(id).unwrap().len()), (0, 2));
		assert!(made.files[0].ends_with("records-North-2_t.sieben"));

		let again = forms.make_files(id, &out, "t").unwrap();
		assert!(again.files[0].ends_with("records-North-2_t_2.sieben"));
		assert!(made.files[0].exists(), "it may still be on its way");

		let sent = std::fs::read(&made.files[0]).unwrap();
		let FromPhone::Phone(got) = locked::unlock(&sent, &base).unwrap();
		assert_eq!((got.records.len(), got.records[0].files.len()), (2, 2));
		assert!(forms.open_file(&sent).is_err(), "its own file is no receipt");
		let receipt = PhoneReceipt {
			version: 1,
			form: id.into(),
			sender: got.sender,
			ids: vec!["11111111".into()],
		};
		let receipt = locked::lock(&receipt, &got.reply_to).unwrap();
		let opened = forms.open_file(&receipt).unwrap();
		assert_eq!(opened, Opened::Receipt { title: "Cases".into(), arrived: 1 });
		assert_eq!(forms.waiting(id).unwrap(), ["22222222"]);
		assert_eq!(
			forms.open_file(&receipt).unwrap(),
			opened,
			"opened again: the same words"
		);
		// the phone went off before the record was put away
		let left = forms.records(id).join("11111111");
		std::fs::create_dir_all(&left).unwrap();
		std::fs::write(left.join("whole"), b"").unwrap();
		assert_eq!(forms.waiting(id).unwrap(), ["22222222"]);
		// sent by ODK Collect once more: known, and not sent again
		forms.receive(id, &xml("11111111"), &[], false).unwrap();
		assert_eq!(forms.waiting(id).unwrap(), ["22222222"]);
		// the base lost its records and asks for all of them
		forms.again(id).unwrap();
		forms.receive(id, &xml("11111111"), &[], false).unwrap();
		assert_eq!(forms.waiting(id).unwrap(), ["11111111", "22222222"]);
		forms.open_file(&receipt).unwrap();
		assert_eq!(forms.waiting(id).unwrap(), ["22222222"]);
		assert!(forms.again("sieben_b_1").is_err());
		// the newer form keeps the records and the key
		forms.open_file(&file).unwrap();
		assert_eq!(forms.waiting(id).unwrap(), ["22222222"]);
		let other = form(&locked::public(&locked::new_key()).unwrap()).write().unwrap();
		assert!(forms.open_file(&other).unwrap_err().contains("another base"));
	}

	#[test]
	fn many_pictures_go_in_several_files() {
		let dir = tempfile::tempdir().unwrap();
		let forms = Forms::open(&dir.path().join("forms")).unwrap();
		let lock = locked::public(&locked::new_key()).unwrap();
		forms.open_file(&form(&lock).write().unwrap()).unwrap();
		let big = vec![7u8; 6 * 1024 * 1024];
		for id in ["11111111", "22222222", "33333333"] {
			let files = [("1.jpg".to_string(), big.as_slice())];
			forms.receive("sieben_a_1", &xml(id), &files, false).unwrap();
		}
		let made = forms.make_files("sieben_a_1", &dir.path().join("out"), "t").unwrap();
		assert_eq!((made.files.len(), made.records), (2, 3));
	}

	#[test]
	fn bad_names_and_other_forms_are_refused() {
		let dir = tempfile::tempdir().unwrap();
		let forms = Forms::open(dir.path()).unwrap();
		let lock = locked::public(&locked::new_key()).unwrap();
		let bad = FormFile { id: "../x".into(), ..form(&lock) };
		assert!(forms.open_file(&bad.write().unwrap()).is_err());
		assert!(forms.open_file(b"a photo").is_err());
		for xml in ["<model><submission action=\"http://x\"/></model>", "<data/>"] {
			let away = FormFile { xml: xml.into(), ..form(&lock) };
			let refused = forms.open_file(&away.write().unwrap()).unwrap_err();
			assert!(refused.contains("somewhere else"));
		}
		forms.open_file(&form(&lock).write().unwrap()).unwrap();
		let slip = [("../../x".to_string(), b"x".as_slice())];
		assert!(forms.receive("sieben_a_1", &xml("11111111"), &slip, false).is_err());
		let other = xml("11111111").replace("sieben_a_1", "sieben_b_1");
		assert!(forms.receive("sieben_a_1", &other, &[], false).is_err());
	}
}
