//! Clinics on other networks: an encrypted line (iroh) from a clinic's Enter
//! to the base's Enter, and from there to the PostgreSQL on that computer.
//! The base's PostgreSQL need not be open to any network. The line knows the
//! base by its key, not by an address; the key travels in the clinic file.

use crate::phone::far::{Key, Reach};
use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::{Endpoint, EndpointAddr, PublicKey};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;
use tokio::io::{copy, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;

/// What both ends must speak.
pub const LINE: &[u8] = b"sieben/clinics/1";
/// How long a clinic looks for the base.
const PATIENCE: Duration = Duration::from_secs(20);
/// PostgreSQL's protocol 3.0, as in a client's first message.
const PROTOCOL: u32 = 3 << 16;

/// Lets in the clinics' sign-in to the one database, and nothing else. The
/// password is PostgreSQL's own business.
#[derive(Debug, Clone)]
pub struct Gate {
	pub server: SocketAddr,
	pub user: String,
	pub database: String,
}

impl Gate {
	/// One connection of a clinic, until either side ends it.
	pub async fn admit(self, mut send: SendStream, mut recv: RecvStream) {
		let Some(first) = first_message(&mut recv).await else { return };
		if !self.allows(&first) {
			return refuse(send, "the base has another project open").await;
		}
		let Ok(mut server) = TcpStream::connect(self.server).await else {
			return refuse(send, "PostgreSQL is not running at the base").await;
		};
		if server.write_all(&first).await.is_ok() {
			pass(&mut server, &mut send, &mut recv).await;
		}
	}

	fn allows(&self, first: &[u8]) -> bool {
		let word = |at: usize| {
			first.get(at..at + 4)
				.and_then(|b| b.try_into().ok())
				.map(u32::from_be_bytes)
		};
		if word(4) != Some(PROTOCOL) {
			return false;
		}
		// name, value, name, value, each ended by a zero
		let words: Vec<&[u8]> = first[8..].split(|b| *b == 0).collect();
		let value = |name: &str| {
			let mut of_name = words.chunks(2).filter(|pair| pair[0] == name.as_bytes());
			let first = of_name.next().and_then(|pair| pair.get(1)).copied();
			// said twice, PostgreSQL would take the last one
			first.filter(|_| of_name.next().is_none())
		};
		value("user") == Some(self.user.as_bytes())
			&& value("database") == Some(self.database.as_bytes())
	}
}

/// The message a PostgreSQL client opens with, its length first.
async fn first_message(recv: &mut RecvStream) -> Option<Vec<u8>> {
	let reading = async {
		let mut message = vec![0u8; 4];
		recv.read_exact(&mut message).await.ok()?;
		let length = u32::from_be_bytes(message[..4].try_into().ok()?) as usize;
		if !(8..=10_000).contains(&length) {
			return None;
		}
		message.resize(length, 0);
		recv.read_exact(&mut message[4..]).await.ok()?;
		Some(message)
	};
	timeout(PATIENCE, reading).await.ok().flatten()
}

/// An error as PostgreSQL writes it: cannot connect now.
async fn refuse(mut send: SendStream, why: &str) {
	let fields = format!("SFATAL\0C57P03\0M{why}\0\0");
	let mut answer = vec![b'E'];
	answer.extend((fields.len() as u32 + 4).to_be_bytes());
	answer.extend(fields.as_bytes());
	if send.write_all(&answer).await.is_err() || send.finish().is_err() {
		eprintln!("A clinic left before it heard: {why}");
	}
}

/// Pass both ways until one side ends.
async fn pass(near: &mut TcpStream, send: &mut SendStream, recv: &mut RecvStream) {
	let (mut from_near, mut to_near) = near.split();
	// an error means that one side has gone; the other learns it below, and
	// PostgreSQL undoes what was not finished
	tokio::select! {
		_ = copy(recv, &mut to_near) => {}
		_ = copy(&mut from_near, send) => {}
	}
	if send.finish().is_err() || to_near.shutdown().await.is_err() {
		eprintln!("A line between a clinic and the base ended early");
	}
}

/// What a clinic file says about the line: the base's key, and where the base
/// was, so that a clinic on the same network needs no internet.
pub fn words(key: &Key, addresses: &[IpAddr]) -> String {
	let port = key.port();
	let at: Vec<String> = addresses.iter().map(|ip| format!("{ip}:{port}")).collect();
	serde_json::json!({"key": key.public(), "at": at}).to_string()
}

fn base(words: &str) -> Option<EndpointAddr> {
	let line: serde_json::Value = serde_json::from_str(words).ok()?;
	let key: PublicKey = line["key"].as_str()?.parse().ok()?;
	let at = line["at"].as_array()?.iter().filter_map(|a| a.as_str()?.parse().ok());
	Some(at.fold(EndpointAddr::new(key), |base, place| base.with_ip_addr(place)))
}

/// A clinic's end of the line; dropping it closes it.
pub struct ClinicLine {
	runtime: tokio::runtime::Runtime,
	endpoint: Endpoint,
	line: Connection,
	port: u16,
}

impl ClinicLine {
	/// Find the base and open the line. It takes up to 20 seconds: not for
	/// the thread that draws.
	pub fn open(words: &str, reach: Reach) -> Result<ClinicLine, String> {
		let base = base(words).ok_or("the file from the base is damaged")?;
		let runtime = tokio::runtime::Builder::new_multi_thread()
			.worker_threads(1)
			.enable_all()
			.build()
			.map_err(|e| e.to_string())?;
		let (endpoint, line, listener) = runtime.block_on(async {
			let endpoint = reach.builder().bind().await.map_err(|e| e.to_string())?;
			let line = timeout(PATIENCE, endpoint.connect(base, LINE))
				.await
				.map_err(|_| "no answer".to_string())?
				.map_err(|e| e.to_string())?;
			let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await;
			Ok::<_, String>((endpoint, line, listener.map_err(|e| e.to_string())?))
		})?;
		let port = listener.local_addr().map_err(|e| e.to_string())?.port();
		runtime.spawn(listen(listener, line.clone()));
		Ok(ClinicLine { runtime, endpoint, line, port })
	}

	/// Where the base's PostgreSQL is found on this computer.
	pub fn port(&self) -> u16 {
		self.port
	}

	pub fn is_open(&self) -> bool {
		self.line.close_reason().is_none()
	}
}

impl Drop for ClinicLine {
	fn drop(&mut self) {
		let closing = self.endpoint.close();
		self.runtime.block_on(async {
			// a base that does not answer finds out by itself
			timeout(Duration::from_secs(1), closing).await.unwrap_or_default();
		});
	}
}

/// Lead every connection made to this port to the base.
async fn listen(listener: TcpListener, line: Connection) {
	while let Ok((mut near, _)) = listener.accept().await {
		let line = line.clone();
		tokio::spawn(async move {
			// without the line, the sender sees its connection close
			if let Ok((mut send, mut recv)) = line.open_bi().await {
				pass(&mut near, &mut send, &mut recv).await;
			}
		});
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::phone::far::{Far, Leads};
	use std::io::{Read, Write};

	fn hello(pairs: &[&str]) -> Vec<u8> {
		let mut body = PROTOCOL.to_be_bytes().to_vec();
		for word in pairs {
			body.extend(word.as_bytes());
			body.push(0);
		}
		body.push(0);
		let mut message = (body.len() as u32 + 4).to_be_bytes().to_vec();
		message.extend(body);
		message
	}

	fn gate(server: SocketAddr) -> Gate {
		Gate { server, user: "clinic".into(), database: "survey".into() }
	}

	#[test]
	fn only_the_clinics_sign_in_to_the_shared_database_is_let_in() {
		let gate = gate(([127, 0, 0, 1], 9).into());
		assert!(gate.allows(&hello(&["user", "clinic", "database", "survey"])));
		for pairs in [
			&["user", "postgres", "database", "survey"][..],
			&["user", "clinic", "database", "other"],
			&["user", "clinic"],
			&["user", "clinic", "database", "survey", "user", "postgres"],
			&["options", "user", "clinic", "database", "survey"],
			&[],
		] {
			assert!(!gate.allows(&hello(pairs)), "{pairs:?}");
		}
		// a request to cancel, or for another protocol
		assert!(!gate.allows(&[0, 0, 0, 8, 4, 210, 22, 47]));
		assert!(!gate.allows(&[0, 0, 0, 8]));
	}

	#[test]
	fn a_clinic_reaches_the_base_and_a_stranger_does_not() {
		let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
		let place = server.local_addr().unwrap();
		let answering = std::thread::spawn(move || {
			let (mut stream, _) = server.accept().unwrap();
			let mut asked = hello(&["user", "clinic", "database", "survey"]);
			let expected = asked.clone();
			stream.read_exact(&mut asked).unwrap();
			assert_eq!(asked, expected);
			stream.write_all(&[7; 200_000]).unwrap();
		});
		let key = Key::new();
		let far = Far::start(&key, Leads::Clinics(gate(place)), Reach::Here).unwrap();
		let words = words(&key, &[Ipv4Addr::LOCALHOST.into()]);
		let clinic = ClinicLine::open(&words, Reach::Here).unwrap();
		let ask = |first: &[u8]| {
			let mut near = std::net::TcpStream::connect(("127.0.0.1", clinic.port()));
			let near = near.as_mut().unwrap();
			near.write_all(first).unwrap();
			let mut answer = Vec::new();
			near.read_to_end(&mut answer).unwrap();
			answer
		};
		let refused = ask(&hello(&["user", "postgres", "database", "survey"]));
		assert!(String::from_utf8_lossy(&refused).contains("57P03"));
		let answer = ask(&hello(&["user", "clinic", "database", "survey"]));
		assert_eq!(answer, vec![7; 200_000]);
		answering.join().unwrap();
		assert!(clinic.is_open());
		assert_eq!(far.guests(), 1);
	}

	/// By the key alone, as from another town. Run by hand:
	/// `cargo test -p enter over_the_internet -- --ignored`
	#[test]
	#[ignore = "needs the internet"]
	fn over_the_internet() {
		let key = Key::new();
		let nobody = ([127, 0, 0, 1], 9).into();
		let far = Far::start(&key, Leads::Clinics(gate(nobody)), Reach::Internet).unwrap();
		while !far.online() {
			std::thread::sleep(Duration::from_millis(100));
		}
		let started = std::time::Instant::now();
		let clinic = ClinicLine::open(&words(&key, &[]), Reach::Internet).unwrap();
		eprintln!("found after {:?}", started.elapsed());
		let mut near = std::net::TcpStream::connect(("127.0.0.1", clinic.port())).unwrap();
		near.write_all(&hello(&["user", "clinic", "database", "survey"])).unwrap();
		let mut answer = Vec::new();
		near.read_to_end(&mut answer).unwrap();
		assert!(String::from_utf8_lossy(&answer).contains("not running"));
	}

	#[test]
	fn a_damaged_file_is_said_at_once() {
		assert!(ClinicLine::open("{}", Reach::Here).is_err());
	}
}
