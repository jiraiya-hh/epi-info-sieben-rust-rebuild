//! Epi Info 7 encrypted data packages (.edp7), read without plaintext files.

use crate::DataError;
use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, KeyIvInit};
use roxmltree::{Document, Node};
use sha1::{Digest, Sha1};
use std::io::Read;
use std::path::Path;

pub const PASSWORD_ERROR: &str = "The password does not match this package.";
const DEFAULT_SALT: &str = "JrudNkxXEzUj3Ij9KhHfzlZyonwVW45b";
const DEFAULT_IV: &str = ":!0wn4f#;FHy>Yi;";

/// Password-derived encryption settings; `None` selects Epi Info's defaults.
#[derive(Debug, Clone, Copy)]
pub struct CryptoOptions<'a> {
	pub salt: Option<&'a str>,
	pub init_vector: Option<&'a str>,
	pub iterations: u32,
}

impl Default for CryptoOptions<'_> {
	fn default() -> Self {
		Self { salt: None, init_vector: None, iterations: 4 }
	}
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DataPackage {
	pub name: String,
	pub version: String,
	pub created: String,
	pub id: String,
	pub forms: Vec<PackageForm>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PackageForm {
	pub name: String,
	pub fields: Vec<PackageFieldInfo>,
	pub records: Vec<PackageRecord>,
	pub grids: Vec<PackageGrid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PackageFieldInfo {
	pub name: String,
	pub field_type: String,
	pub page: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PackageRecord {
	pub id: String,
	pub fkey: Option<String>,
	pub rec_status: i64,
	pub first_save_user: Option<String>,
	pub first_save_time: Option<String>,
	pub last_save_user: Option<String>,
	pub last_save_time: Option<String>,
	pub values: Vec<PackageValue>,
}

impl PackageRecord {
	pub fn value(&self, name: &str) -> Option<&str> {
		value(&self.values, name)
	}
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PackageValue {
	pub name: String,
	pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PackageGrid {
	pub name: String,
	pub columns: Vec<PackageFieldInfo>,
	pub records: Vec<PackageGridRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PackageGridRecord {
	pub id: String,
	pub unique_row_id: String,
	pub fkey: String,
	pub values: Vec<PackageValue>,
}

impl PackageGridRecord {
	pub fn value(&self, name: &str) -> Option<&str> {
		value(&self.values, name)
	}
}

fn value<'a>(values: &'a [PackageValue], name: &str) -> Option<&'a str> {
	values.iter().find(|v| v.name == name).map(|v| v.text.as_str())
}

/// Read and parse a package. Decryption and decompression happen in memory.
pub fn read(
	path: &Path,
	password: &str,
	options: CryptoOptions<'_>,
) -> Result<DataPackage, DataError> {
	let encrypted = std::fs::read(path)?;
	let compressed = decrypt(&encrypted, password, options)?;
	let plain = gunzip(&compressed).map_err(|_| password_error())?;
	let xml = String::from_utf8(plain)
		.map_err(|_| DataError::Format("The package XML is not valid UTF-8.".into()))?;
	parse(&xml)
}

/// Parse the XML inside a package (also used by compatibility tests).
pub fn parse(xml: &str) -> Result<DataPackage, DataError> {
	let doc = Document::parse(xml)
		.map_err(|e| DataError::Format(format!("The package XML is not valid: {e}")))?;
	let root = doc.root_element();
	if root.tag_name().name() != "DataPackage" {
		return Err(DataError::Format("This is not an Epi Info 7 data package.".into()));
	}
	let forms = root.children().filter(|n| n.has_tag_name("Form")).map(parse_form);
	Ok(DataPackage {
		name: required(root, "Name")?,
		version: root.attribute("Version").unwrap_or_default().into(),
		created: root.attribute("Created").unwrap_or_default().into(),
		id: root.attribute("Id").unwrap_or_default().into(),
		forms: forms.collect::<Result<_, _>>()?,
	})
}

fn parse_form(node: Node<'_, '_>) -> Result<PackageForm, DataError> {
	let metadata = child(node, "FieldMetadata")?;
	let data = child(node, "Data")?;
	let fields = metadata.children().filter(|n| n.has_tag_name("FieldInfo"));
	let mut form = PackageForm {
		name: required(node, "Name")?,
		fields: fields.map(parse_field_info).collect::<Result<_, _>>()?,
		..PackageForm::default()
	};
	for child in data.children().filter(|n| n.is_element()) {
		match child.tag_name().name() {
			"Record" => form.records.push(parse_record(child)?),
			"Grid" => form.grids.push(parse_grid(child)?),
			_ => {}
		}
	}
	Ok(form)
}

fn parse_field_info(node: Node<'_, '_>) -> Result<PackageFieldInfo, DataError> {
	Ok(PackageFieldInfo {
		name: required(node, "Name")?,
		field_type: required(node, "FieldType")?,
		page: node.attribute("Page").and_then(|p| p.parse().ok()),
	})
}

fn parse_record(node: Node<'_, '_>) -> Result<PackageRecord, DataError> {
	Ok(PackageRecord {
		id: required(node, "Id")?,
		fkey: node.attribute("Fkey").map(str::to_string),
		rec_status: node.attribute("RecStatus").and_then(|s| s.parse().ok()).unwrap_or(1),
		first_save_user: node.attribute("FirstSaveUserId").map(str::to_string),
		first_save_time: node.attribute("FirstSaveTime").map(str::to_string),
		last_save_user: node.attribute("LastSaveUserId").map(str::to_string),
		last_save_time: node.attribute("LastSaveTime").map(str::to_string),
		values: parse_values(node, "Field")?,
	})
}

fn parse_grid(node: Node<'_, '_>) -> Result<PackageGrid, DataError> {
	let metadata = child(node, "GridMetadata")?;
	let data = child(node, "GridData")?;
	let columns = metadata.children().filter(|n| n.has_tag_name("GridFieldInfo"));
	let records = data.children().filter(|n| n.has_tag_name("Record"));
	Ok(PackageGrid {
		name: required(node, "Name")?,
		columns: columns.map(parse_field_info).collect::<Result<_, _>>()?,
		records: records.map(parse_grid_record).collect::<Result<_, _>>()?,
	})
}

fn parse_grid_record(node: Node<'_, '_>) -> Result<PackageGridRecord, DataError> {
	Ok(PackageGridRecord {
		id: required(node, "Id")?,
		unique_row_id: required(node, "UniqueRowId")?,
		fkey: required(node, "FKEY")?,
		values: parse_values(node, "GridColumn")?,
	})
}

fn parse_values(node: Node<'_, '_>, tag: &str) -> Result<Vec<PackageValue>, DataError> {
	node.children()
		.filter(|n| n.has_tag_name(tag))
		.map(|n| {
			Ok(PackageValue {
				name: required(n, "Name")?,
				text: n.text().unwrap_or("").into(),
			})
		})
		.collect()
}

fn child<'a, 'input>(node: Node<'a, 'input>, tag: &str) -> Result<Node<'a, 'input>, DataError> {
	node.children()
		.find(|n| n.has_tag_name(tag))
		.ok_or_else(|| DataError::Format(format!("The package has no {tag} element.")))
}

fn required(node: Node<'_, '_>, name: &str) -> Result<String, DataError> {
	node.attribute(name)
		.map(str::to_string)
		.ok_or_else(|| DataError::Format(format!("The package has no {name} attribute.")))
}

fn password_error() -> DataError {
	DataError::Format(PASSWORD_ERROR.into())
}

fn decrypt(
	encrypted: &[u8],
	password: &str,
	options: CryptoOptions<'_>,
) -> Result<Vec<u8>, DataError> {
	let (salt, iv, iterations) = parameters(options)?;
	let mut key = [0u8; 32];
	pbkdf2_sha1(password.as_bytes(), &salt, iterations, &mut key);
	let plain = cbc::Decryptor::<aes::Aes256>::new_from_slices(&key, &iv)
		.map_err(|_| password_error())?
		.decrypt_padded_vec_mut::<Pkcs7>(encrypted)
		.map_err(|_| password_error());
	key.fill(0);
	plain.map_err(|_| password_error())
}

fn parameters(options: CryptoOptions<'_>) -> Result<(Vec<u8>, [u8; 16], u32), DataError> {
	if !(1..=100).contains(&options.iterations) {
		return Err(DataError::Format("Iterations must be between 1 and 100.".into()));
	}
	// a custom value of the wrong length is the user's typing, not a bad
	// password: say so, as Epi Info 7's dialog does
	let salt = options.salt.unwrap_or(DEFAULT_SALT);
	if salt.len() != 32 || !salt.is_ascii() {
		return Err(DataError::Format("The salt must be 32 plain characters.".into()));
	}
	let iv = options.init_vector.unwrap_or(DEFAULT_IV);
	let iv: [u8; 16] =
		iv.as_bytes().try_into().ok().filter(|_| iv.is_ascii()).ok_or_else(|| {
			DataError::Format("The init vector must be 16 plain characters.".into())
		})?;
	Ok((salt.as_bytes().to_vec(), iv, options.iterations))
}

fn gunzip(compressed: &[u8]) -> std::io::Result<Vec<u8>> {
	let (plain, first) = gunzip_with_size_byte(compressed, 0);
	if first.is_ok() {
		return Ok(plain);
	}
	// CDC omits the high byte of gzip's ISIZE. It is derivable from the
	// decompressed length modulo 2^32, so large packages need a second pass.
	let high = ((plain.len() as u64 >> 24) & 0xff) as u8;
	if high == 0 {
		return Err(first.unwrap_err());
	}
	let (plain, second) = gunzip_with_size_byte(compressed, high);
	second.map(|()| plain)
}

fn gunzip_with_size_byte(compressed: &[u8], high: u8) -> (Vec<u8>, std::io::Result<()>) {
	let mut complete = Vec::with_capacity(compressed.len() + 1);
	complete.extend_from_slice(compressed);
	complete.push(high);
	let mut plain = Vec::new();
	let result = flate2::read::GzDecoder::new(complete.as_slice()).read_to_end(&mut plain);
	(plain, result.map(|_| ()))
}

fn hmac_sha1(key: &[u8], parts: &[&[u8]]) -> [u8; 20] {
	let mut key_block = [0u8; 64];
	if key.len() > 64 {
		key_block[..20].copy_from_slice(&Sha1::digest(key));
	} else {
		key_block[..key.len()].copy_from_slice(key);
	}
	let mut inner = [0x36u8; 64];
	let mut outer = [0x5cu8; 64];
	for i in 0..64 {
		inner[i] ^= key_block[i];
		outer[i] ^= key_block[i];
	}
	let mut hash = Sha1::new();
	hash.update(inner);
	for part in parts {
		hash.update(part);
	}
	let inner_hash = hash.finalize();
	let mut hash = Sha1::new();
	hash.update(outer);
	hash.update(inner_hash);
	hash.finalize().into()
}

fn pbkdf2_sha1(password: &[u8], salt: &[u8], iterations: u32, out: &mut [u8]) {
	for (index, block) in out.chunks_mut(20).enumerate() {
		let counter = ((index + 1) as u32).to_be_bytes();
		let mut u = hmac_sha1(password, &[salt, &counter]);
		let mut combined = u;
		for _ in 1..iterations {
			u = hmac_sha1(password, &[&u]);
			for (t, b) in combined.iter_mut().zip(u) {
				*t ^= b;
			}
		}
		block.copy_from_slice(&combined[..block.len()]);
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::io::Write;

	fn hex(bytes: &[u8]) -> String {
		bytes.iter().map(|b| format!("{b:02x}")).collect()
	}

	#[test]
	fn pbkdf2_matches_rfc_6070() {
		let cases = [
			(1, "0c60c80f961f0e71f3a9b524af6012062fe037a6"),
			(2, "ea6c014dc72d6f8ccd1ed92ace1d41f0d8de8957"),
			(4096, "4b007901b765489abead49d926f721d065a429c1"),
		];
		for (iterations, expected) in cases {
			let mut out = [0u8; 20];
			pbkdf2_sha1(b"password", b"salt", iterations, &mut out);
			assert_eq!(hex(&out), expected);
		}
	}

	#[test]
	fn pbkdf2_hashes_a_long_password_first() {
		let mut out = [0u8; 25];
		pbkdf2_sha1(
			b"passwordPASSWORDpassword",
			b"saltSALTsaltSALTsaltSALTsaltSALTsalt",
			4096,
			&mut out,
		);
		assert_eq!(hex(&out), "3d2eec4fe41c849b80c8d83662c0e44a8b291a964cf2f07038");
	}

	#[test]
	fn restores_the_gzip_size_byte_cdc_drops() {
		let data = vec![0u8; 16 * 1024 * 1024];
		let mut encoder =
			flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
		encoder.write_all(&data).unwrap();
		let mut compressed = encoder.finish().unwrap();
		compressed.pop();
		assert_eq!(gunzip(&compressed).unwrap(), data);
	}
}
