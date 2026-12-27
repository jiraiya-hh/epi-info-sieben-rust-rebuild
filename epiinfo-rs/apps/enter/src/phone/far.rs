//! Phones on other networks: the helper app EpiInfoSieben Link on the phone opens
//! an encrypted line to this computer (iroh), known by its key and not by
//! an address. Each connection ODK Collect makes on the phone comes out here
//! and goes to the same server as over the Wi-Fi. The other end:
//! phone-helper/. Other computers on the same Wi-Fi use such a line too
//! (computers/line.rs), without the relays.

use super::server::Done;
use crate::computers::line::{self, Doors};
use iroh::endpoint::{presets, Connection, RecvStream, SendStream};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, SecretKey, Watcher};
use iroh_mdns_address_lookup::MdnsAddressLookup;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::copy;
use tokio::net::TcpStream;

/// What both ends must speak.
pub const LINE: &[u8] = b"sieben/phones/1";
/// Phones or computers connected at one time.
const GUESTS: usize = 64;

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

/// How far others may be.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reach {
	/// Anywhere: iroh's public relays help to find the way.
	Internet,
	/// On this network, with nothing outside.
	Near,
	/// Without any server outside: for the tests.
	#[cfg(test)]
	Here,
}

impl Reach {
	pub fn builder(self) -> iroh::endpoint::Builder {
		match self {
			Reach::Internet => Endpoint::builder(presets::N0),
			_ => Endpoint::builder(presets::Minimal)
				.relay_mode(iroh::RelayMode::Disabled),
		}
	}

	/// Let computers on this network find each other by their keys, also
	/// when the router gave out new addresses. Without this only the
	/// addresses in the key lead there.
	pub fn look_around(self, endpoint: &Endpoint, answer: bool) {
		if self != Reach::Near {
			return;
		}
		let looking = MdnsAddressLookup::builder().advertise(answer).build(endpoint.id());
		match (looking, endpoint.address_lookup()) {
			(Ok(looking), Ok(ways)) => ways.add(looking),
			(Err(e), _) => eprintln!("This network cannot be searched: {e}"),
			(_, Err(e)) => eprintln!("This network cannot be searched: {e}"),
		}
	}
}

/// Who may come in, and where they are led.
#[derive(Debug, Clone)]
pub enum Leads {
	/// To the server ODK Collect talks to.
	Phones(SocketAddr),
	/// To the project their key belongs to.
	Computers(Doors),
}

/// The open line; dropping it closes it.
pub struct Far {
	runtime: tokio::runtime::Runtime,
	router: Router,
	guests: Arc<AtomicUsize>,
}

impl Far {
	/// Lead those who know this key.
	pub fn start(key: &Key, leads: Leads, reach: Reach) -> Result<Far, String> {
		let runtime = tokio::runtime::Builder::new_multi_thread()
			.worker_threads(2)
			.enable_all()
			.build()
			.map_err(|e| e.to_string())?;
		let guests = Arc::new(AtomicUsize::new(0));
		let protocol = match leads {
			Leads::Phones(_) => LINE,
			Leads::Computers(_) => line::LINE,
		};
		let lead = Lead { leads, guests: guests.clone() };
		let router = runtime.block_on(async {
			let endpoint = reach
				.builder()
				.secret_key(key.0.clone())
				.bind_addr((Ipv4Addr::UNSPECIFIED, key.port()))
				.map_err(|e| e.to_string())?
				.bind()
				.await
				.map_err(|e| {
					format!("Nobody can come in from other networks: {e}")
				})?;
			reach.look_around(&endpoint, true);
			Ok::<Router, String>(
				Router::builder(endpoint).accept(protocol, lead).spawn(),
			)
		})?;
		Ok(Far { runtime, router, guests })
	}

	/// Whether others on other networks can find this computer now.
	pub fn online(&self) -> bool {
		let mut status = self.router.endpoint().home_relay_status();
		status.get().iter().any(|relay| relay.is_connected())
	}

	/// Phones or computers connected now.
	pub fn guests(&self) -> usize {
		self.guests.load(Ordering::Relaxed)
	}
}

impl Drop for Far {
	fn drop(&mut self) {
		let closing = self.router.shutdown();
		let closed = self.runtime.block_on(async {
			tokio::time::timeout(Duration::from_secs(1), closing).await
		});
		if let Ok(Err(e)) = closed {
			eprintln!("The line to others closed with an error: {e}");
		}
	}
}

/// Leads each stream of a guest to its server.
#[derive(Debug)]
struct Lead {
	leads: Leads,
	guests: Arc<AtomicUsize>,
}

impl ProtocolHandler for Lead {
	async fn accept(&self, guest: Connection) -> Result<(), AcceptError> {
		let before = self.guests.fetch_add(1, Ordering::Relaxed);
		let _done = Done(&self.guests);
		if before >= GUESTS {
			eprintln!("A guest was sent away: {GUESTS} are connected already");
			guest.close(1u32.into(), b"busy");
			return Ok(());
		}
		// ends when the guest has gone
		while let Ok((send, recv)) = guest.accept_bi().await {
			match &self.leads {
				Leads::Phones(server) => tokio::spawn(lead(*server, send, recv)),
				Leads::Computers(doors) => {
					tokio::spawn(doors.clone().admit(send, recv))
				}
			};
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

	/// Two programs with one key would take guests from each other.
	#[test]
	fn a_key_receives_in_one_place_only() {
		let key = Key::new();
		let server = Leads::Phones(([127, 0, 0, 1], 9).into());
		let first = Far::start(&key, server.clone(), Reach::Here);
		assert!(first.is_ok());
		assert!(Far::start(&key, server, Reach::Here).is_err());
	}

	#[test]
	fn receiving_can_stop_and_start_again_at_once() {
		let key = Key::new();
		let server = Leads::Phones(([127, 0, 0, 1], 9).into());
		for _ in 0..5 {
			let far = Far::start(&key, server.clone(), Reach::Here);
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
		let far = Far::start(&key, Leads::Phones(address), Reach::Here).unwrap();
		let question = vec![7u8; 300_000];
		// the phone stays on the line until the guests are counted
		let (answer, _phone, _line) = far.runtime.block_on(async {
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
			let answer = recv.read_to_end(1_000_000).await.unwrap();
			(answer, phone, line)
		});
		assert_eq!(answer, question);
		assert_eq!(far.guests(), 1);
		answering.join().unwrap();
	}
}
