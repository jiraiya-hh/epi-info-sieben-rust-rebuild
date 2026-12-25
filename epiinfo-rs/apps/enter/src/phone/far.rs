//! Phones on other networks: the helper app Sieben Link on the phone opens
//! an encrypted line to this computer (iroh), known by its key and not by
//! an address. Each connection ODK Collect makes on the phone comes out here
//! and goes to the same server as over the Wi-Fi. The other end:
//! phone-helper/.

use iroh::endpoint::{presets, Connection, RecvStream, SendStream};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, SecretKey, Watcher};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::copy;
use tokio::net::TcpStream;

/// What both ends must speak.
pub const LINE: &[u8] = b"sieben/phones/1";
/// Phones connected at one time.
const PHONES: usize = 64;

/// This computer's key: phones that scanned its code reach no other.
#[derive(Clone)]
pub struct Key(SecretKey);

impl PartialEq for Key {
	fn eq(&self, other: &Key) -> bool {
		self.0.public() == other.0.public()
	}
}

impl std::fmt::Debug for Key {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "Key({})", self.public())
	}
}

impl Key {
	/// The key written as 64 hex digits.
	pub fn read(hex: &str) -> Option<Key> {
		let mut bytes = [0u8; 32];
		if hex.len() != 64 || !hex.is_ascii() {
			return None;
		}
		for (i, byte) in bytes.iter_mut().enumerate() {
			*byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
		}
		Some(Key(SecretKey::from_bytes(&bytes)))
	}

	pub fn new() -> Key {
		Key(SecretKey::generate())
	}

	/// The secret as hex, only for the settings file.
	pub fn secret(&self) -> String {
		self.0.to_bytes().iter().map(|b| format!("{b:02x}")).collect()
	}

	pub fn public(&self) -> String {
		self.0.public().to_string()
	}

	/// The port phones use for this computer inside themselves. It comes from
	/// the key, so that one phone can keep the codes of several computers.
	pub fn port(&self) -> u16 {
		let bytes = *self.0.public().as_bytes();
		20000 + u16::from_le_bytes([bytes[0], bytes[1]]) % 10000
	}
}

/// How far phones may be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reach {
	Internet,
	/// Without any server outside: for the tests.
	#[cfg(test)]
	Here,
}

/// The open line; dropping it closes it.
pub struct Far {
	runtime: tokio::runtime::Runtime,
	router: Router,
	phones: Arc<AtomicUsize>,
}

impl Far {
	/// Lead phones that know this key to `server`.
	pub fn start(key: &Key, server: SocketAddr, reach: Reach) -> Result<Far, String> {
		let runtime = tokio::runtime::Builder::new_multi_thread()
			.worker_threads(2)
			.enable_all()
			.build()
			.map_err(|e| e.to_string())?;
		let builder = match reach {
			Reach::Internet => Endpoint::builder(presets::N0),
			#[cfg(test)]
			Reach::Here => Endpoint::builder(presets::Minimal),
		};
		let builder = match reach {
			Reach::Internet => builder,
			#[cfg(test)]
			Reach::Here => builder.relay_mode(iroh::RelayMode::Disabled),
		};
		let phones = Arc::new(AtomicUsize::new(0));
		let lead = Lead { server, phones: phones.clone() };
		let router = runtime.block_on(async {
			let endpoint = builder
				.secret_key(key.0.clone())
				.bind_addr((Ipv4Addr::UNSPECIFIED, key.port()))
				.map_err(|e| e.to_string())?
				.bind()
				.await
				.map_err(|e| format!("Phones far away cannot be received: {e}"))?;
			Ok::<Router, String>(Router::builder(endpoint).accept(LINE, lead).spawn())
		})?;
		Ok(Far { runtime, router, phones })
	}

	/// Whether phones on other networks can find this computer now.
	pub fn online(&self) -> bool {
		let mut status = self.router.endpoint().home_relay_status();
		status.get().iter().any(|relay| relay.is_connected())
	}

	/// Phones connected now.
	pub fn phones(&self) -> usize {
		self.phones.load(Ordering::Relaxed)
	}
}

impl Drop for Far {
	fn drop(&mut self) {
		let closing = self.router.shutdown();
		let closed = self.runtime.block_on(async {
			tokio::time::timeout(Duration::from_secs(1), closing).await
		});
		if let Ok(Err(e)) = closed {
			eprintln!("The line to phones closed with an error: {e}");
		}
	}
}

/// Leads each stream of a phone to the server.
#[derive(Debug)]
struct Lead {
	server: SocketAddr,
	phones: Arc<AtomicUsize>,
}

/// Counts a phone out, however it leaves.
struct Here<'a>(&'a AtomicUsize);

impl Drop for Here<'_> {
	fn drop(&mut self) {
		self.0.fetch_sub(1, Ordering::Relaxed);
	}
}

impl ProtocolHandler for Lead {
	async fn accept(&self, phone: Connection) -> Result<(), AcceptError> {
		let before = self.phones.fetch_add(1, Ordering::Relaxed);
		let _here = Here(&self.phones);
		if before >= PHONES {
			phone.close(1u32.into(), b"busy");
			return Ok(());
		}
		// ends when the phone has gone
		while let Ok((send, recv)) = phone.accept_bi().await {
			tokio::spawn(lead(self.server, send, recv));
		}
		Ok(())
	}
}

/// One request and its answer. The server closes after the answer; whatever
/// the phone was still sending then has no reader.
async fn lead(server: SocketAddr, mut send: SendStream, mut recv: RecvStream) {
	let mut stream = match TcpStream::connect(server).await {
		Ok(stream) => stream,
		Err(e) => return eprintln!("A phone could not be led to the server: {e}"),
	};
	let (mut answer, mut request) = stream.split();
	let asking = async {
		let sent = copy(&mut recv, &mut request).await;
		epi_data::files::report("pass on a phone's request", sent.map(|_| ()));
		std::future::pending::<()>().await
	};
	let answering = async {
		let sent = copy(&mut answer, &mut send).await;
		epi_data::files::report("answer a phone", sent.map(|_| ()));
	};
	tokio::select! {
		() = asking => {}
		() = answering => {}
	}
	// an error here means the phone has gone: it will send again
	if send.finish().is_err() {
		eprintln!("A phone left before its answer");
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use iroh::{EndpointAddr, RelayMode};
	use std::io::{Read, Write};

	const KEY: &str = "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20";

	#[test]
	fn a_key_is_read_only_when_whole() {
		assert_eq!(Key::read(KEY).unwrap().secret(), KEY);
		assert!(Key::read(&KEY[2..]).is_none());
		assert!(Key::read(&KEY.replace('a', "x")).is_none());
		let port = Key::read(KEY).unwrap().port();
		assert!((20000..30000).contains(&port));
		// the secret is never printed
		assert!(!format!("{:?}", Key::read(KEY).unwrap()).contains(KEY));
	}

	#[test]
	fn receiving_can_stop_and_start_again_at_once() {
		let key = Key::new();
		let server = ([127, 0, 0, 1], 9).into();
		for _ in 0..5 {
			let far = Far::start(&key, server, Reach::Here);
			assert!(far.is_ok(), "{:?}", far.err());
		}
	}

	/// A phone on another network asks, and gets the server's whole answer.
	#[test]
	fn a_request_goes_through_and_the_answer_comes_back() {
		let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
		let address = server.local_addr().unwrap();
		let answering = std::thread::spawn(move || {
			let (mut stream, _) = server.accept().unwrap();
			let mut asked = vec![0; 300_000];
			stream.read_exact(&mut asked).unwrap();
			stream.write_all(&asked).unwrap();
		});
		let key = Key::read(KEY).unwrap();
		let far = Far::start(&key, address, Reach::Here).unwrap();
		let question = vec![7u8; 300_000];
		let answer = far.runtime.block_on(async {
			let phone = Endpoint::builder(presets::Minimal)
				.relay_mode(RelayMode::Disabled)
				.bind()
				.await
				.unwrap();
			let base = EndpointAddr::new(key.0.public())
				.with_ip_addr(([127, 0, 0, 1], key.port()).into());
			let line = phone.connect(base, LINE).await.unwrap();
			let (mut send, mut recv) = line.open_bi().await.unwrap();
			send.write_all(&question).await.unwrap();
			recv.read_to_end(1_000_000).await.unwrap()
		});
		assert_eq!(answer, question);
		assert_eq!(far.phones(), 1);
		answering.join().unwrap();
	}
}
