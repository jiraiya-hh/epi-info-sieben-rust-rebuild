//! The key the base gives to others: which computer it is, the word that
//! lets them in, and where it was, so that a computer on the same network
//! finds it also without the internet.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use iroh::{EndpointAddr, PublicKey};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4};

const START: &str = "sieben-";
/// So that a later program can tell an older key.
const VERSION: u8 = 1;
pub const PASS: usize = 16;
/// Network addresses in a key: more only make it longer.
const PLACES: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub struct Invitation {
	pub base: PublicKey,
	pub pass: [u8; PASS],
	pub at: Vec<SocketAddrV4>,
}

impl Invitation {
	/// `public` is the base's key as text, `pass` hex digits.
	pub fn new(public: &str, pass: &str, addresses: &[IpAddr], port: u16) -> Option<Self> {
		let place = |ip: &IpAddr| match ip {
			IpAddr::V4(ip) => Some(SocketAddrV4::new(*ip, port)),
			IpAddr::V6(_) => None,
		};
		Some(Invitation {
			base: public.parse().ok()?,
			pass: read_pass(pass)?,
			at: addresses.iter().filter_map(place).take(PLACES).collect(),
		})
	}

	pub fn text(&self) -> String {
		let mut bytes = vec![VERSION];
		bytes.extend(self.base.as_bytes());
		bytes.extend(self.pass);
		for place in &self.at {
			bytes.extend(place.ip().octets());
			bytes.extend(place.port().to_be_bytes());
		}
		format!("{START}{}", URL_SAFE_NO_PAD.encode(bytes))
	}

	/// Read a key as it comes out of a message, also when it was broken into
	/// lines. None when a piece is missing.
	pub fn read(text: &str) -> Option<Invitation> {
		let text: String = text.split_whitespace().collect();
		let bytes = URL_SAFE_NO_PAD.decode(text.strip_prefix(START)?).ok()?;
		let (version, rest) = bytes.split_first()?;
		let (base, rest) = rest.split_first_chunk::<32>()?;
		let (pass, places) = rest.split_first_chunk::<PASS>()?;
		if *version != VERSION || places.len() % 6 != 0 {
			return None;
		}
		let place = |b: &[u8]| {
			let ip = Ipv4Addr::new(b[0], b[1], b[2], b[3]);
			SocketAddrV4::new(ip, u16::from_be_bytes([b[4], b[5]]))
		};
		Some(Invitation {
			base: PublicKey::from_bytes(base).ok()?,
			pass: *pass,
			at: places.chunks_exact(6).take(PLACES).map(place).collect(),
		})
	}

	pub fn place(&self) -> EndpointAddr {
		let base = EndpointAddr::new(self.base);
		self.at.iter().fold(base, |base, at| base.with_ip_addr(SocketAddr::V4(*at)))
	}
}

/// The word as the project keeps it, in hex digits.
pub fn read_pass(hex: &str) -> Option<[u8; PASS]> {
	let mut pass = [0; PASS];
	if hex.len() != 2 * PASS || !hex.is_ascii() {
		return None;
	}
	for (i, byte) in pass.iter_mut().enumerate() {
		*byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
	}
	Some(pass)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::phone::far::Key;

	#[test]
	fn a_key_survives_a_message_and_a_broken_one_is_refused() {
		let pass = "00112233445566778899aabbccddeeff";
		let here = ["192.168.1.5".parse().unwrap(), "::1".parse().unwrap()];
		let key = Invitation::new(&Key::new().public(), pass, &here, 23456).unwrap();
		let text = key.text();
		assert_eq!(key.at.len(), 1);
		assert!(text.len() < 100, "short enough for a message: {}", text.len());
		assert_eq!(Invitation::read(&text), Some(key.clone()));
		let broken = format!("  {}\n {}\n", &text[..40], &text[40..]);
		assert_eq!(Invitation::read(&broken), Some(key));
		for wrong in ["", "hello", &text[7..], &text[..text.len() - 3], &text[..30]] {
			assert_eq!(Invitation::read(wrong), None, "{wrong}");
		}
		assert!(Invitation::new(&Key::new().public(), "0011", &here, 1).is_none());
	}
}
