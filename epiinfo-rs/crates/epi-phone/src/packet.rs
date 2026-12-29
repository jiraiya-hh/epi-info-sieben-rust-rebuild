//! The three files between a base and a phone that is far away: the form
//! goes out, records come back locked, and a receipt says what arrived.

use crate::locked::{self, Refused};
use serde::{Deserialize, Serialize};

/// So that a later program can tell an older file. Files of older programs
/// must always open.
pub const VERSION: u32 = 1;

/// A form for phones. It holds no records, and is not locked: whoever has it
/// can send records to the base, and read none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FormFile {
	/// Says what this file is; `VERSION` when it was made.
	pub sieben_phone_form: u32,
	/// As ODK Collect knows the form.
	pub id: String,
	pub title: String,
	pub version: String,
	pub xml: String,
	/// The base's lock, for the records.
	pub lock: String,
	/// The base's spare: the phone only carries it.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub spare: Option<String>,
}

/// What a phone locks for its base.
#[derive(Serialize, Deserialize)]
enum FromPhone {
	Phone(Box<PhoneFile>),
}

/// Records on their way from a phone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhoneFile {
	pub version: u32,
	/// The form's ID in ODK Collect.
	pub form: String,
	/// A word only this phone and its base know. The base tells phones apart
	/// by it.
	pub sender: String,
	/// The person or place, as they call themselves.
	pub name: String,
	/// The lock for the receipt.
	pub reply_to: String,
	pub records: Vec<PhoneRecord>,
}

/// One record exactly as ODK Collect gave it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhoneRecord {
	pub id: String,
	pub xml: String,
	pub files: Vec<PhonePicture>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhonePicture {
	pub name: String,
	#[serde(with = "as_base64")]
	pub bytes: Vec<u8>,
}

/// All records the base has from this phone, not only those of one file: the
/// newest receipt makes the older ones unnecessary.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhoneReceipt {
	pub version: u32,
	pub form: String,
	pub sender: String,
	pub ids: Vec<String>,
}

mod as_base64 {
	use base64::{engine::general_purpose::STANDARD, Engine};
	use serde::{Deserialize, Deserializer, Serializer};

	pub fn serialize<S: Serializer>(bytes: &[u8], to: S) -> Result<S::Ok, S::Error> {
		to.serialize_str(&STANDARD.encode(bytes))
	}

	pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Vec<u8>, D::Error> {
		let text = String::deserialize(from)?;
		STANDARD.decode(text).map_err(serde::de::Error::custom)
	}
}

impl FormFile {
	/// None: these bytes are something else.
	pub fn read(bytes: &[u8]) -> Option<Result<FormFile, Refused>> {
		let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
		let version = value.get("sieben_phone_form")?.as_u64()?;
		if version > VERSION.into() {
			return Some(Err(Refused::OtherVersion));
		}
		Some(serde_json::from_value(value).map_err(|_| Refused::Wrong))
	}

	pub fn write(&self) -> Result<Vec<u8>, String> {
		serde_json::to_vec(self).map_err(|e| e.to_string())
	}
}

impl PhoneFile {
	pub fn lock(self, base: &str) -> Result<Vec<u8>, String> {
		locked::lock(&FromPhone::Phone(Box::new(self)), base)
	}
}

/// The ID of a form and of a record in what ODK Collect sends. The record's
/// becomes a name in the project and on the phone: only plain characters.
pub fn ids(xml: &str) -> Result<(String, String), String> {
	let document = roxmltree::Document::parse(xml)
		.map_err(|e| format!("The record cannot be read: {e}"))?;
	let root = document.root_element();
	let plain = |id: &str| id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
	let id = root
		.descendants()
		.find(|n| n.tag_name().name() == "instanceID")
		.and_then(|n| n.text())
		.map(|t| t.trim().trim_start_matches("uuid:").to_string())
		.filter(|t| (8..=80).contains(&t.len()) && plain(t))
		.ok_or("The record has no ID")?;
	Ok((root.attribute("id").unwrap_or_default().to_string(), id))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn file() -> PhoneFile {
		PhoneFile {
			version: VERSION,
			form: "sieben_a_1".into(),
			sender: "word".into(),
			name: "North".into(),
			reply_to: locked::public(&locked::new_key()).unwrap(),
			records: vec![PhoneRecord {
				id: "12345678".into(),
				xml: "<data>\u{1019}</data>".into(),
				files: vec![PhonePicture {
					name: "a.jpg".into(),
					bytes: vec![0, 255, 7],
				}],
			}],
		}
	}

	#[test]
	fn only_the_base_opens_a_phones_file() {
		let base = locked::new_key();
		let sent = file().lock(&locked::public(&base).unwrap()).unwrap();
		assert!(locked::is_locked_file(&sent));
		let FromPhone::Phone(got) = locked::unlock(&sent, &base).unwrap();
		assert_eq!(*got, file_like(&got));
		let other = locked::unlock::<FromPhone>(&sent, &locked::new_key());
		assert_eq!(other.err(), Some(Refused::Wrong));
		let half = locked::unlock::<FromPhone>(&sent[..sent.len() / 2], &base);
		assert_eq!(half.err(), Some(Refused::Wrong));
	}

	/// The same file with this one's lock for the receipt, which is new each time.
	fn file_like(got: &PhoneFile) -> PhoneFile {
		PhoneFile { reply_to: got.reply_to.clone(), ..file() }
	}

	#[test]
	fn a_form_file_says_what_it_is() {
		let form = FormFile {
			sieben_phone_form: VERSION,
			id: "sieben_a_1".into(),
			title: "Cases".into(),
			version: "1".into(),
			xml: "<x/>".into(),
			lock: "age1".into(),
			spare: Some("spare".into()),
		};
		assert_eq!(FormFile::read(&form.write().unwrap()), Some(Ok(form)));
		assert_eq!(FormFile::read(b"SQLite format 3"), None);
		assert_eq!(FormFile::read(b"{\"other\": 1}"), None);
		let newer = FormFile::read(b"{\"sieben_phone_form\": 9, \"new\": 1}");
		assert_eq!(newer, Some(Err(Refused::OtherVersion)));
	}

	#[test]
	fn a_record_without_a_plain_id_is_refused() {
		let xml = |id: &str| {
			format!("<data id=\"f\"><meta><instanceID>{id}</instanceID></meta></data>")
		};
		assert_eq!(ids(&xml("uuid:1234-5678")), Ok(("f".into(), "1234-5678".into())));
		assert!(ids(&xml("uuid:../../etc/x")).is_err());
		assert!(ids(&xml("")).is_err() && ids("<data").is_err());
	}
}
