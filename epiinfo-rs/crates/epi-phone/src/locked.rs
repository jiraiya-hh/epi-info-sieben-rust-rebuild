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

/// Whether these bytes begin like a locked file.
pub fn is_locked_file(file: &[u8]) -> bool {
	file.starts_with(b"age-encryption.org/")
}

pub fn lock<T: Serialize>(content: &T, to: &str) -> Result<Vec<u8>, String> {
	let to: Recipient = to.parse()?;
	let mut packed = DeflateEncoder::new(Vec::new(), Compression::default());
	serde_json::to_writer(&mut packed, content).map_err(|e| e.to_string())?;
	let packed = packed.finish().map_err(|e| e.to_string())?;
	age::encrypt(&to, &packed).map_err(|e| e.to_string())
}

pub fn unlock<T: DeserializeOwned>(file: &[u8], key: &str) -> Result<T, Refused> {
	let key: Identity = key.parse().map_err(|_| Refused::Wrong)?;
	let packed = age::decrypt(&key, file).map_err(|_| Refused::Wrong)?;
	let mut text = Vec::new();
	DeflateDecoder::new(packed.as_slice())
		.take(LIMIT)
		.read_to_end(&mut text)
		.map_err(|_| Refused::Wrong)?;
	serde_json::from_slice(&text).map_err(|_| Refused::OtherVersion)
}
