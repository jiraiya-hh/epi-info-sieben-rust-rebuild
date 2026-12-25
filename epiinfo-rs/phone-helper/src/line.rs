//! The lines from this phone to the computers it knows.

use crate::code::Base;
use iroh::endpoint::{presets, Connection, QuicTransportConfig, RecvStream, SendStream};
use iroh::{Endpoint, RelayMode};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::io::{copy, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::task::JoinHandle;
use tokio::time::timeout;

/// The same word as in Enter (apps/enter/src/phone/far.rs).
const LINE: &[u8] = b"sieben/phones/1";
/// Collect itself gives up after 30 seconds: answer well before.
const PATIENCE: Duration = Duration::from_secs(15);
/// Bytes taken from Collect before they are passed on. Collect waits at most
/// 60 seconds for an answer after its last byte, and a relay may carry less
/// than 50 KB a second: what waits here must be gone long before that.
const WAITING: u32 = 256 * 1024;

/// Whether servers outside may help to find a computer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reach {
	Internet,
	/// Only the addresses in the code: the same network.
	Here,
	/// Never directly, to try how a phone behind a closed network fares.
	Relay,
}

/// One computer and the line to it.
struct Open {
	base: Base,
	line: tokio::sync::Mutex<Option<Connection>>,
	/// How the last connection went, to show.
	state: Mutex<State>,
}

#[derive(Debug, Clone)]
enum State {
	Unknown,
	Connecting,
	Connected(Connection),
	Failed(String),
}

/// All lines while the app runs; dropping it closes them.
pub struct Link {
	runtime: tokio::runtime::Runtime,
	endpoint: Endpoint,
	open: Mutex<Vec<(Arc<Open>, JoinHandle<()>)>>,
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
	m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Link {
	pub fn start(reach: Reach) -> Result<Link, String> {
		let runtime = tokio::runtime::Builder::new_multi_thread()
			.worker_threads(2)
			.enable_all()
			.build()
			.map_err(|e| e.to_string())?;
		let builder = match reach {
			Reach::Internet => Endpoint::builder(presets::N0),
			Reach::Relay => Endpoint::builder(presets::N0).clear_ip_transports(),
			Reach::Here => {
				Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled)
			}
		};
		let slowly = QuicTransportConfig::builder().send_window(WAITING.into()).build();
		let builder = builder.transport_config(slowly);
		let endpoint = runtime.block_on(builder.bind()).map_err(|e| e.to_string())?;
		Ok(Link { runtime, endpoint, open: Mutex::default() })
	}

	/// Be ready for Collect to send to this computer. A newer code for a
	/// known one takes its place.
	pub fn add(&self, base: Base) -> Result<(), String> {
		self.remove(&base.key.to_string());
		let place = (Ipv4Addr::LOCALHOST, base.port);
		let listener = self.runtime.block_on(async { listener(place.into()) });
		let listener = listener.map_err(|e| {
			format!("Another app uses the place for {}: {e}", base.name)
		})?;
		let open = Arc::new(Open {
			base,
			line: tokio::sync::Mutex::default(),
			state: Mutex::new(State::Unknown),
		});
		let task =
			self.runtime.spawn(listen(listener, self.endpoint.clone(), open.clone()));
		held(&self.open).push((open, task));
		Ok(())
	}

	pub fn remove(&self, key: &str) {
		let mut open = held(&self.open);
		let Some(at) = open.iter().position(|(o, _)| o.base.key.to_string() == key) else {
			return;
		};
		let (_, task) = open.remove(at);
		task.abort();
		// its port is free when the task has ended, here always by the abort
		let ended = self.runtime.block_on(task);
		debug_assert!(ended.is_err());
	}

	/// The codes known, to keep them for the next time.
	pub fn codes(&self) -> Vec<String> {
		held(&self.open).iter().map(|(o, _)| o.base.text.clone()).collect()
	}

	/// Try every line now, so that the screen can say who is receiving.
	pub fn try_all(&self) {
		for (open, _) in held(&self.open).iter() {
			let (endpoint, open) = (self.endpoint.clone(), open.clone());
			self.runtime.spawn(async move { open.connect(&endpoint).await.is_ok() });
		}
	}

	/// The phone changed networks (Android tells only the app).
	pub fn network_changed(&self) {
		let endpoint = self.endpoint.clone();
		self.runtime.spawn(async move { endpoint.network_change().await });
	}

	/// Each computer: key, name, "connected"/"trying"/"no"/"", and details.
	pub fn state(&self) -> serde_json::Value {
		held(&self.open).iter().map(|(open, _)| open.shown()).collect()
	}
}

impl Drop for Link {
	fn drop(&mut self) {
		let closing = self.endpoint.close();
		self.runtime.block_on(async {
			// a computer that does not answer finds out by itself
			timeout(Duration::from_secs(1), closing).await.unwrap_or_default();
		});
	}
}

impl Open {
	fn shown(&self) -> serde_json::Value {
		let (state, detail) = match &*held(&self.state) {
			State::Unknown => ("", String::new()),
			State::Connecting => ("trying", String::new()),
			State::Connected(line) if line.close_reason().is_none() => {
				let direct =
					line.paths().iter().any(|p| p.is_selected() && p.is_ip());
				("connected", if direct { "direct" } else { "relay" }.into())
			}
			State::Connected(_) => ("no", "the line closed".into()),
			State::Failed(why) => ("no", why.clone()),
		};
		serde_json::json!({
			"key": self.base.key.to_string(),
			"name": self.base.name,
			"port": self.base.port,
			"state": state,
			"detail": detail,
		})
	}

	/// The line, opened again when it has closed.
	async fn connect(&self, endpoint: &Endpoint) -> Result<Connection, String> {
		let mut line = self.line.lock().await;
		if let Some(open) = line.as_ref().filter(|l| l.close_reason().is_none()) {
			return Ok(open.clone());
		}
		*held(&self.state) = State::Connecting;
		let connecting = endpoint.connect(self.base.address(), LINE);
		let got = match timeout(PATIENCE, connecting).await {
			Ok(Ok(open)) => Ok(open),
			Ok(Err(e)) => Err(e.to_string()),
			Err(_) => Err("no answer".to_string()),
		};
		*held(&self.state) = match &got {
			Ok(open) => State::Connected(open.clone()),
			Err(why) => State::Failed(why.clone()),
		};
		*line = got.as_ref().ok().cloned();
		got
	}
}

fn listener(place: SocketAddr) -> std::io::Result<TcpListener> {
	let socket = TcpSocket::new_v4()?;
	#[cfg(unix)]
	{
		socket.set_reuseaddr(true)?;
		// Inside one device packets are 64 KB, and Android then lets Collect
		// leave megabytes waiting. With packets as on a network it does not.
		socket2::SockRef::from(&socket).set_tcp_mss(1400)?;
	}
	socket.set_recv_buffer_size(WAITING / 4)?;
	socket.bind(place)?;
	socket.listen(64)
}

async fn listen(listener: TcpListener, endpoint: Endpoint, open: Arc<Open>) {
	loop {
		match listener.accept().await {
			Ok((collect, _)) => {
				tokio::spawn(lead(collect, endpoint.clone(), open.clone()));
			}
			// too many files open, or alike: wait, do not spin
			Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
		}
	}
}

/// One connection of Collect: the request goes out, the answer comes back.
async fn lead(mut collect: TcpStream, endpoint: Endpoint, open: Arc<Open>) {
	let streams = match open.connect(&endpoint).await {
		Ok(line) => line.open_bi().await.map_err(|e| e.to_string()),
		Err(why) => Err(why),
	};
	let answered = match streams {
		Ok((send, recv)) => pass(&mut collect, send, recv).await,
		Err(_) => false,
	};
	if !answered {
		refuse(&mut collect).await;
	}
}

/// Pass both ways until the answer has ended; false when none came.
async fn pass(collect: &mut TcpStream, mut send: SendStream, mut recv: RecvStream) -> bool {
	let (mut request, mut answer) = collect.split();
	let asking = async {
		// cut short: the computer sees it too, and saves nothing
		if copy(&mut request, &mut send).await.is_ok() && send.finish().is_ok() {
			std::future::pending::<()>().await;
		}
	};
	let mut start = [0u8; 4096];
	let answering = async {
		let Ok(Some(n)) = recv.read(&mut start).await else { return false };
		let passed = match answer.write_all(&start[..n]).await {
			Ok(()) => copy(&mut recv, &mut answer).await.is_ok(),
			Err(_) => false,
		};
		// Collect shows a cut answer as an error, and keeps the record
		let _closed = passed && answer.shutdown().await.is_ok();
		true
	};
	tokio::select! {
		() = asking => true,
		answered = answering => answered,
	}
}

/// Tell Collect why nothing was sent, in the line it shows to the person.
async fn refuse(collect: &mut TcpStream) {
	const ANSWER: &[u8] = b"HTTP/1.1 503 The computer is not receiving now. The record stays on this phone\r\nX-OpenRosa-Version: 1.0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
	if collect.write_all(ANSWER).await.is_err() || collect.shutdown().await.is_err() {
		return; // Collect has gone already
	}
	// it reads the answer only after it has sent all
	let mut rest = [0u8; 4096];
	let drained = async { while matches!(collect.read(&mut rest).await, Ok(n) if n > 0) {} };
	timeout(Duration::from_secs(10), drained).await.unwrap_or_default();
}
