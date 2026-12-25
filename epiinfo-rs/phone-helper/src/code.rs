//! The code Enter shows: ODK Collect's settings, with the line to one
//! computer added. Collect passes over that part; this is what reads it.

use base64::Engine;
use iroh::{EndpointAddr, EndpointId};
use std::io::Read;
use std::net::SocketAddr;

/// No honest code is larger when opened.
const LARGEST: u64 = 64 * 1024;

/// One computer that receives records.
#[derive(Debug, Clone, PartialEq)]
pub struct Base {
	pub name: String,
	pub key: EndpointId,
	/// Where it was when the code was made.
	pub at: Vec<SocketAddr>,
	/// Where Collect finds it inside this phone.
	pub port: u16,
	/// The code itself, kept to open it again.
	pub text: String,
}

impl Base {
	/// Read the text of a code; an error says what is wrong with it.
	pub fn read(text: &str) -> Result<Base, String> {
		let text = text.trim();
		let not_ours = "This is not a code from Epi Info Sieben";
		let packed = base64::engine::general_purpose::STANDARD
			.decode(text)
			.map_err(|_| not_ours)?;
		let mut open = String::new();
		flate2::read::ZlibDecoder::new(&packed[..])
			.take(LARGEST)
			.read_to_string(&mut open)
			.map_err(|_| not_ours)?;
		let code: serde_json::Value = serde_json::from_str(&open).map_err(|_| not_ours)?;
		let line = code
			.get("sieben")
			.ok_or("This code is for phones on the same Wi-Fi. In Enter, choose \
			 that phones send from anywhere, and use the new code")?;
		let key = line["key"].as_str().and_then(|k| k.parse().ok()).ok_or(not_ours)?;
		let url = code["general"]["server_url"].as_str().unwrap_or_default();
		let port = url
			.strip_prefix("http://127.0.0.1:")
			.and_then(|p| p.parse().ok())
			.filter(|p| *p >= 1024)
			.ok_or(not_ours)?;
		// only a help: without any address it is still found by its key
		let at = line["at"].as_array().into_iter().flatten();
		Ok(Base {
			name: code["project"]["name"].as_str().unwrap_or("Epi Info Sieben").into(),
			key,
			at: at.filter_map(|a| a.as_str()?.parse().ok()).collect(),
			port,
			text: text.into(),
		})
	}

	pub fn address(&self) -> EndpointAddr {
		self.at.iter().fold(EndpointAddr::new(self.key), |a, ip| a.with_ip_addr(*ip))
	}
}

/// The text of a QR code in a grey picture.
pub fn read_picture(grey: &[u8], width: usize) -> Option<String> {
	if width == 0 || grey.len() < width {
		return None; // no picture at all
	}
	let height = grey.len() / width;
	let mut picture = rqrr::PreparedImage::prepare_from_greyscale(width, height, |x, y| {
		grey[y * width + x]
	});
	picture.detect_grids().iter().find_map(|grid| Some(grid.decode().ok()?.1))
}

#[cfg(test)]
pub mod tests {
	use super::*;
	use std::io::Write;

	pub fn code(key: &str, port: u16, at: &str) -> String {
		packed(&serde_json::json!({
			"general": {"server_url": format!("http://127.0.0.1:{port}")},
			"admin": {},
			"project": {"name": "Survey"},
			"sieben": {"key": key, "at": [at]},
		}))
	}

	fn packed(settings: &serde_json::Value) -> String {
		let mut zip =
			flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
		zip.write_all(settings.to_string().as_bytes()).unwrap();
		base64::engine::general_purpose::STANDARD.encode(zip.finish().unwrap())
	}

	#[test]
	fn a_code_says_which_computer() {
		let key = iroh::SecretKey::from_bytes(&[7; 32]).public().to_string();
		let base = Base::read(&code(&key, 20123, "192.168.1.5:20123")).unwrap();
		assert_eq!((base.name.as_str(), base.port), ("Survey", 20123));
		assert_eq!(base.key.to_string(), key);
		assert_eq!(base.address().ip_addrs().count(), 1);
	}

	#[test]
	fn other_codes_are_refused_with_the_reason() {
		assert!(Base::read("https://example.org").unwrap_err().contains("not a code"));
		let wifi = serde_json::json!({"general": {"server_url": "http://10.0.0.2:8085"}});
		assert!(Base::read(&packed(&wifi)).unwrap_err().contains("same Wi-Fi"));
		assert!(read_picture(&[255; 100], 10).is_none());
		assert!(read_picture(&[], 0).is_none());
	}
}
