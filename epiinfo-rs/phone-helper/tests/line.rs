//! Collect on the phone, the helper, and a computer on the other end.

use iroh::endpoint::{presets, Connection};
use iroh::protocol::{AcceptError, ProtocolHandler, Router};
use iroh::{Endpoint, RelayMode, SecretKey};
use sieben_link::{code::Base, Link, Reach};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpStream};

/// Answers each stream with its name and the number of bytes that came.
#[derive(Debug, Clone)]
struct Computer(&'static str, usize);

impl ProtocolHandler for Computer {
	async fn accept(&self, phone: Connection) -> Result<(), AcceptError> {
		while let Ok((mut send, mut recv)) = phone.accept_bi().await {
			let mut all = vec![0; self.1];
			// a phone that goes away early ends only its own request
			if recv.read_exact(&mut all).await.is_err() {
				continue;
			}
			let answer = format!("{} {}", self.0, all.len());
			send.write_all(answer.as_bytes()).await.unwrap();
			send.finish().unwrap();
		}
		Ok(())
	}
}

fn base(key: u8, port: u16) -> Base {
	let key = SecretKey::from_bytes(&[key; 32]).public();
	let at = vec![(Ipv4Addr::LOCALHOST, port).into()];
	Base { name: "Survey".into(), key, at, port, text: format!("code {port}") }
}

async fn computer(key: u8, port: u16, name: &'static str, size: usize) -> Router {
	let endpoint = Endpoint::builder(presets::Minimal)
		.relay_mode(RelayMode::Disabled)
		.secret_key(SecretKey::from_bytes(&[key; 32]))
		.bind_addr((Ipv4Addr::LOCALHOST, port))
		.unwrap()
		.bind()
		.await
		.unwrap();
	Router::builder(endpoint).accept(b"sieben/phones/1", Computer(name, size)).spawn()
}

fn send(port: u16, bytes: &[u8]) -> String {
	let mut collect = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
	collect.write_all(bytes).unwrap();
	let mut answer = String::new();
	collect.read_to_string(&mut answer).unwrap();
	answer
}

/// A phone that knows two computers sends each record to its own; when one
/// stops, only that one says so, and it works again after a restart.
#[test]
fn each_port_leads_to_its_own_computer() {
	const PHOTO: usize = 3_000_000;
	let runtime = tokio::runtime::Runtime::new().unwrap();
	let own = tokio::runtime::Runtime::new().unwrap();
	let first = own.block_on(computer(1, 30101, "first", PHOTO));
	let _second = runtime.block_on(computer(2, 30102, "second", 10));
	let link = Link::start(Reach::Here).unwrap();
	link.add(base(1, 30101)).unwrap();
	link.add(base(2, 30102)).unwrap();
	assert_eq!(send(30101, &vec![1; PHOTO]), format!("first {PHOTO}"));
	assert_eq!(send(30102, &[1; 10]), "second 10");
	assert_eq!(send(30101, &vec![1; PHOTO]), format!("first {PHOTO}"));
	assert_eq!(link.state()[0]["state"], "connected");

	own.block_on(first.shutdown()).unwrap();
	drop((first, own));
	let refused = send(30101, b"HEAD /submission");
	assert!(refused.starts_with("HTTP/1.1 503 The computer is not receiving"), "{refused}");
	assert_eq!(send(30102, &[1; 10]), "second 10");
	assert_eq!(link.state()[0]["state"], "no");

	let _first = runtime.block_on(computer(1, 30101, "again", 10));
	assert_eq!(send(30101, &[1; 10]), "again 10");
}

/// Its place is taken now, but the code must not be lost for tomorrow.
#[test]
fn a_code_is_kept_when_another_app_has_its_port() {
	let _other = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 30104)).unwrap();
	let link = Link::start(Reach::Here).unwrap();
	assert!(link.add(base(4, 30104)).unwrap_err().contains("Another app"));
	assert_eq!(link.codes(), ["code 30104"]);
	link.try_all();
	assert_eq!(link.state()[0]["state"], "no");
}

#[test]
fn a_newer_code_takes_the_place_of_the_old_one() {
	let link = Link::start(Reach::Here).unwrap();
	link.add(base(3, 30103)).unwrap();
	link.add(Base { text: "newer".into(), ..base(3, 30103) }).unwrap();
	assert_eq!(link.codes(), ["newer"]);
	link.remove(&base(3, 30103).key.to_string());
	assert!(link.codes().is_empty());
	assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, 30103)).is_err());
}
