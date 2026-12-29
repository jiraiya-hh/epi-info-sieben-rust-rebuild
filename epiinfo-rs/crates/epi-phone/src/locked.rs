//! A locked file: JSON, compressed, in an age file (age-encryption.org).
//! Anyone with the public lock can close one; only the owner of the key can
//! open it.

use age::secrecy::ExposeSecret;
use age::x25519::{Identity, Recipient};
use flate2::{read::DeflateDecoder, write::DeflateEncoder, Compression};
use serde::{de::DeserializeOwned, Serialize};
use std::io::Read;

/// The largest file, unpacked.
const LIMIT: u64 = 500 * 1024 * 1024;

/// Why a file was not opened.
#[derive(Debug, PartialEq)]
pub enum Refused {
	/// Locked for someone else, or damaged.
	Wrong,
	/// It opened, so it is ours, but it says what this program does not know.
	OtherVersion,
}

pub fn new_key() -> String {
	Identity::generate().to_string().expose_secret().to_string()
}

/// The lock that belongs to this key.
pub fn public(key: &str) -> Result<String, String> {
	Ok(key.parse::<Identity>()?.to_public().to_string())
}

/// How much work one try of a password is: 2 to this power. About half a
/// second and 128 MB, so that guessing takes long.
const WORK: u8 = 17;

/// A key, closed with a password.
pub fn close_key(key: &str, password: &str) -> Result<Vec<u8>, String> {
	let mut to = age::scrypt::Recipient::new(password.to_owned().into());
	to.set_work_factor(WORK);
	age::encrypt(&to, key.as_bytes()).map_err(|e| e.to_string())
}

/// The key again; None when the password is another one.
pub fn open_key(closed: &[u8], password: &str) -> Option<String> {
	let mut own = age::scrypt::Identity::new(password.to_owned().into());
	// a slow computer must still open what a fast one closed, but no file
	// may keep it busy for hours
	own.set_max_work_factor(WORK + 3);
	String::from_utf8(age::decrypt(&own, closed).ok()?).ok()
}

/// Whether these bytes begin like a locked file.
pub fn is_locked_file(file: &[u8]) -> bool {
	file.starts_with(b"age-encryption.org/")
}

/// JSON, compressed.
pub fn pack<T: Serialize>(content: &T) -> Result<Vec<u8>, String> {
	let mut packed = DeflateEncoder::new(Vec::new(), Compression::default());
	serde_json::to_writer(&mut packed, content).map_err(|e| e.to_string())?;
	packed.finish().map_err(|e| e.to_string())
}

pub fn unpack<T: DeserializeOwned>(packed: &[u8]) -> Result<T, Refused> {
	let mut text = Vec::new();
	DeflateDecoder::new(packed)
		.take(LIMIT)
		.read_to_end(&mut text)
		.map_err(|_| Refused::Wrong)?;
	serde_json::from_slice(&text).map_err(|_| Refused::OtherVersion)
}

pub fn lock<T: Serialize>(content: &T, to: &str) -> Result<Vec<u8>, String> {
	let to: Recipient = to.parse()?;
	age::encrypt(&to, &pack(content)?).map_err(|e| e.to_string())
}

pub fn unlock<T: DeserializeOwned>(file: &[u8], key: &str) -> Result<T, Refused> {
	let key: Identity = key.parse().map_err(|_| Refused::Wrong)?;
	unpack(&age::decrypt(&key, file).map_err(|_| Refused::Wrong)?)
}
