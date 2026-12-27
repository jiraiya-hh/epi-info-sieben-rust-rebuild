//! The server ODK Collect talks to: it lists the form, gives it, and takes
//! the records. Phones sign in with a password (digest: the password itself
//! is never sent). Browsers get the form as a page (web.rs). The records are
//! not encrypted on the way.

use super::file::{self, PhoneTaken};
use super::receive::{Arrival, Attachment, Target};
use super::web::{self, Asked};
use super::xform::md5_hex;
use epi_data::project::offline::Opened;
use epi_data::project::Project;
use epi_phone::http::{escaped, message, parts, phone_id, Connection, Request};
use std::net::{IpAddr, SocketAddr, TcpListener};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

const REALM: &str = "Epi Info Sieben";
/// Phones served at one time; others are asked to wait by not answering.
const AT_ONCE: usize = 32;
/// Sign-in numbers remembered.
const NONCES: usize = 1000;

/// What phones sign in with.
#[derive(Debug, Clone, PartialEq)]
pub struct Login {
	pub user: String,
	pub password: String,
}

/// Something a phone did, for the window to show.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
	FormTaken,
	Arrived(Arrival),
	Refused(String),
	WrongPassword,
}

struct Shared {
	target: Target,
	login: Login,
	/// Where the page for browsers is.
	page: String,
	address: SocketAddr,
	nonces: Mutex<Vec<String>>,
	events: Mutex<Vec<Event>>,
	/// Records are saved one at a time.
	saving: Mutex<()>,
	busy: AtomicUsize,
	stopped: AtomicBool,
	/// Called after each event (wakes the window).
	wake: Box<dyn Fn() + Send + Sync>,
}

/// The server while it runs; dropping it stops it.
pub struct Server {
	shared: Arc<Shared>,
	accepting: Option<std::thread::JoinHandle<()>>,
}

/// A lock still works after another thread failed while holding it.
fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
	m.lock().unwrap_or_else(|e| e.into_inner())
}

/// `n` random bytes as hex.
pub fn random_hex(n: usize) -> Result<String, String> {
	let mut bytes = vec![0u8; n];
	getrandom::fill(&mut bytes).map_err(|e| format!("No random numbers: {e}"))?;
	Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

impl Server {
	/// Start at this address. The form is made once first, so a form that
	/// cannot be sent is known before any phone asks.
	pub fn start(
		target: Target,
		login: Login,
		ip: IpAddr,
		port: u16,
		wake: Box<dyn Fn() + Send + Sync>,
	) -> Result<Server, String> {
		target.phone_form()?;
		let listener = TcpListener::bind((ip, port)).map_err(|e| {
			if e.kind() == std::io::ErrorKind::AddrInUse {
				format!("Port {port} is in use: this computer is probably collecting already, in another window")
			} else {
				format!("Phones cannot be received at {ip}: {e}")
			}
		})?;
		let address = listener.local_addr().map_err(|e| e.to_string())?;
		listener.set_nonblocking(true).map_err(|e| e.to_string())?;
		let shared = Arc::new(Shared {
			target,
			page: web::place(&login),
			login,
			address,
			nonces: Mutex::default(),
			events: Mutex::default(),
			saving: Mutex::default(),
			busy: AtomicUsize::new(0),
			stopped: AtomicBool::new(false),
			wake,
		});
		let own = shared.clone();
		let accepting = std::thread::spawn(move || accept(&listener, &own));
		Ok(Server { shared, accepting: Some(accepting) })
	}

	pub fn url(&self) -> String {
		format!("http://{}", self.shared.address)
	}

	/// The address of the form as a page, with its secret word.
	pub fn page(&self) -> String {
		self.url() + &self.shared.page
	}

	/// What happened since the last call.
	pub fn events(&self) -> Vec<Event> {
		std::mem::take(&mut held(&self.shared.events))
	}
}

impl Drop for Server {
	fn drop(&mut self) {
		self.shared.stopped.store(true, Ordering::Relaxed);
		if let Some(thread) = self.accepting.take() {
			if thread.join().is_err() {
				eprintln!("The phone server had stopped with an error");
			}
		}
	}
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>) {
	while !shared.stopped.load(Ordering::Relaxed) {
		let waiting = shared.busy.load(Ordering::Relaxed) < AT_ONCE;
		let Some((stream, _)) = waiting.then(|| listener.accept().ok()).flatten() else {
			std::thread::sleep(Duration::from_millis(50));
			continue;
		};
		let own = shared.clone();
		own.busy.fetch_add(1, Ordering::Relaxed);
		std::thread::spawn(move || {
			let _done = Done(&own.busy);
			match Connection::new(stream) {
				Ok(connection) => own.serve(connection),
				Err(e) => eprintln!("A phone could not connect: {e}"),
			}
		});
	}
}

/// Counts a connection out, however it ends.
pub(super) struct Done<'a>(pub(super) &'a AtomicUsize);

impl Drop for Done<'_> {
	fn drop(&mut self) {
		self.0.fetch_sub(1, Ordering::Relaxed);
	}
}

impl Shared {
	fn tell(&self, event: Event) {
		held(&self.events).push(event);
		(self.wake)();
	}

	fn serve(&self, mut connection: Connection) {
		let mut request = match connection.head() {
			Ok(Some(request)) => request,
			Ok(None) => return,
			Err((status, words)) => {
				return connection.answer(None, status, words, "", "")
			}
		};
		let at = request.path().to_string();
		if let Some(asked) = web::asked(&at, &self.page) {
			return self.serve_page(connection, request, asked);
		}
		let signed_in = self.signed_in(&request);
		let body = match connection.body(&mut request, signed_in) {
			Ok(body) => body,
			Err((status, words)) => {
				return connection.answer(
					Some(&request),
					status,
					words,
					"",
					&message(words),
				)
			}
		};
		if !signed_in {
			return self.ask_password(&mut connection, &request);
		}
		let (status, words, body) = match (request.method.as_str(), request.path()) {
			("GET" | "HEAD", "/formList") => self.form_list(),
			("GET" | "HEAD", "/form.xml") => self.form(request.method == "GET"),
			("GET" | "HEAD", "/submission") => (204, "OK".into(), String::new()),
			("POST", "/submission") => self.submission(&request, &body),
			_ => (404, "Nothing here".into(), message("Nothing here")),
		};
		connection.answer(Some(&request), status, &words, "", &body);
	}

	/// What the code leads to: the page for browsers, the form as a file for
	/// the app, and the records of both.
	fn serve_page(&self, mut connection: Connection, mut request: Request, asked: Asked) {
		const JSON: &str = "application/json";
		let known = asked != Asked::Unknown;
		let body = match connection.body(&mut request, known) {
			Ok(body) => body,
			Err((status, why)) => {
				let said = web::refusal(why);
				return connection.page(&request, status, JSON, said.as_bytes());
			}
		};
		let Asked::Part(part) = asked else {
			// a person reads the first, an open page the second
			let (kind, said) = match request.method.as_str() {
				"GET" => ("text/plain", web::out_of_date().to_string()),
				_ => (JSON, web::refusal(web::out_of_date())),
			};
			return connection.page(&request, 404, kind, said.as_bytes());
		};
		let (status, kind, text) = match (request.method.as_str(), part) {
			("POST", "submission") => match self.take(&request, &body) {
				Ok(arrival) => (201, JSON, web::receipt(&arrival)),
				Err(e) => (400, JSON, web::refusal(&e)),
			},
			("POST", "records.sieben") => match self.take_file(&body) {
				Ok(taken) => (201, JSON, web::app_receipt(&taken)),
				Err(e) => (400, JSON, web::refusal(&e)),
			},
			("GET", "form.sieben") => return self.form_file(&mut connection, &request),
			("GET", "form.xml") => match self.form(true) {
				(200, _, xml) => (200, "text/xml", xml),
				(status, why, _) => (status, JSON, web::refusal(&why)),
			},
			("GET" | "HEAD", part) => match web::part(part, &self.page) {
				Some((kind, text)) => (200, kind, text),
				None => (404, JSON, web::refusal("Nothing here")),
			},
			_ => (405, JSON, web::refusal("Nothing here")),
		};
		connection.page(&request, status, kind, text.as_bytes());
	}

	/// The form for the app, the same file as for phones far away.
	fn form_file(&self, connection: &mut Connection, request: &Request) {
		match self.target.form_file() {
			Ok(form) => {
				self.tell(Event::FormTaken);
				connection.page(request, 200, "application/json", &form);
			}
			Err(e) => {
				let said = web::refusal(&e);
				connection.page(request, 500, "application/json", said.as_bytes());
			}
		}
	}

	fn save_file(&self, body: &[u8]) -> Result<PhoneTaken, String> {
		let path = &self.target.project;
		let project = Project::open(path).map_err(|e| e.to_string())?;
		match project.open_locked_file(body).map_err(|e| e.to_string())? {
			Opened::Phone(sent) => file::take(path, &sent),
			_ => Err("This file is not from a phone".into()),
		}
	}

	/// Take a locked file from the app, and tell the window of each record.
	fn take_file(&self, body: &[u8]) -> Result<PhoneTaken, String> {
		let taken = {
			let _one = held(&self.saving);
			self.save_file(body)
		};
		match &taken {
			Ok(taken) => {
				let refused = taken.refused.iter().cloned().map(Event::Refused);
				let arrived = taken.arrivals.iter().cloned().map(Event::Arrived);
				arrived.chain(refused).for_each(|event| self.tell(event));
			}
			Err(e) => self.tell(Event::Refused(e.clone())),
		}
		taken
	}

	fn form_list(&self) -> (u16, String, String) {
		let form = match self.target.phone_form() {
			Ok(form) => form,
			Err(e) => return (500, e.clone(), message(&e)),
		};
		let list = format!(
			"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xforms xmlns=\"http://openrosa.org/xforms/xformsList\"><xform><formID>{}</formID><name>{}</name><version>{}</version><hash>md5:{}</hash><downloadUrl>http://{}/form.xml</downloadUrl></xform></xforms>",
			form.id,
			escaped(&form.title),
			form.version,
			md5_hex(form.xml.as_bytes()),
			self.address
		);
		(200, "OK".into(), list)
	}

	fn form(&self, taken: bool) -> (u16, String, String) {
		match self.target.phone_form() {
			Ok(form) => {
				if taken {
					self.tell(Event::FormTaken);
				}
				(200, "OK".into(), form.xml)
			}
			Err(e) => (500, e.clone(), message(&e)),
		}
	}

	/// 201 is answered only when the record is saved: on anything else the
	/// phone keeps it and can send it again.
	fn submission(&self, request: &Request, body: &[u8]) -> (u16, String, String) {
		match self.take(request, body) {
			Ok(_) => (201, "Created".into(), message("Saved in Epi Info Sieben")),
			Err(e) => (400, e.clone(), message(&e)),
		}
	}

	/// Take a record, and tell the window.
	fn take(&self, request: &Request, body: &[u8]) -> Result<Arrival, String> {
		let saved = {
			let _one = held(&self.saving);
			self.save(request, body)
		};
		self.tell(match &saved {
			// the start of its ID is enough to tell one phone from another
			Ok(arrival) => Event::Arrived(Arrival {
				phone: arrival.phone.chars().take(6).collect(),
				..arrival.clone()
			}),
			Err(e) => Event::Refused(e.clone()),
		});
		saved
	}

	fn save(&self, request: &Request, body: &[u8]) -> Result<Arrival, String> {
		let parts = parts(body, request.header("Content-Type"))?;
		let xml = parts
			.iter()
			.find(|p| p.name == "xml_submission_file")
			.ok_or("The post has no record")?;
		let xml = std::str::from_utf8(xml.data).map_err(|_| "The record cannot be read")?;
		let incomplete = parts
			.iter()
			.any(|p| p.name == "*isIncomplete*" && p.data.eq_ignore_ascii_case(b"yes"));
		let files: Vec<Attachment> = parts
			.iter()
			.filter(|p| p.name != "xml_submission_file" && !p.file.is_empty())
			.map(|p| (p.file.clone(), p.data.to_vec()))
			.collect();
		self.target.receive(xml, &files, incomplete, &phone_id(&request.target))
	}

	fn ask_password(&self, connection: &mut Connection, request: &Request) {
		let nonce = match random_hex(16) {
			Ok(nonce) => nonce,
			Err(e) => {
				return connection.answer(Some(request), 500, &e, "", &message(&e))
			}
		};
		{
			let mut nonces = held(&self.nonces);
			if nonces.len() >= NONCES {
				nonces.remove(0);
			}
			nonces.push(nonce.clone());
		}
		let how = format!(
			"WWW-Authenticate: Digest realm=\"{REALM}\", qop=\"auth\", nonce=\"{nonce}\", algorithm=MD5\r\n"
		);
		connection.answer(Some(request), 401, "Unauthorized", &how, &message("Sign in"));
	}

	/// Digest sign-in (RFC 7616 with MD5, the one Collect uses over http).
	fn signed_in(&self, request: &Request) -> bool {
		let Some(given) = request.header("Authorization").strip_prefix("Digest ") else {
			return false;
		};
		let given = digest_fields(given);
		let get = |key: &str| {
			given.iter().find(|(k, _)| k == key).map_or("", |(_, v)| v.as_str())
		};
		let hash = |pieces: &[&str]| md5_hex(pieces.join(":").as_bytes());
		let secret = hash(&[&self.login.user, REALM, &self.login.password]);
		let what = hash(&[&request.method, get("uri")]);
		let want = hash(&[&secret, get("nonce"), get("nc"), get("cnonce"), "auth", &what]);
		if !held(&self.nonces).iter().any(|n| n == get("nonce")) {
			// from before a restart: asked again, not a wrong password
			return false;
		}
		let right = get("username") == self.login.user
			&& get("uri") == request.target
			&& same(want.as_bytes(), get("response").as_bytes());
		if !right {
			self.tell(Event::WrongPassword);
		}
		right
	}
}

/// Equal, in a time that does not tell how much of it was right.
fn same(a: &[u8], b: &[u8]) -> bool {
	a.len() == b.len() && a.iter().zip(b).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

/// `a="x, y", b=z` as pairs.
fn digest_fields(text: &str) -> Vec<(String, String)> {
	let (mut out, mut key, mut value) = (Vec::new(), String::new(), String::new());
	let (mut in_value, mut quoted) = (false, false);
	for c in text.chars().chain([',']) {
		match c {
			'"' => quoted = !quoted,
			',' if !quoted => {
				out.push((
					key.trim().to_string(),
					std::mem::take(&mut value).trim().to_string(),
				));
				key.clear();
				in_value = false;
			}
			'=' if !in_value => in_value = true,
			c if in_value => value.push(c),
			c => key.push(c),
		}
	}
	out
}
