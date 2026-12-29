//! What ODK Collect sees of this app: a server inside the phone that has one
//! form and takes its records. Its address holds a secret word, so other
//! apps on the phone cannot use it.

use crate::forms::{Forms, Kept};
use epi_phone::http::{escaped, message, parts, Connection, Request};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

/// Always the same: it is written in the forms that ODK Collect keeps.
/// EpiInfoSieben Collect has this part inside, and an address of its own: both
/// apps may be on one phone.
pub const PORT: u16 = if cfg!(feature = "inside-collect") { 28675 } else { 28674 };

/// Shown by ODK Collect, which calls a record "sent" from now on.
const HERE: &str = "Now in EpiInfoSieben Link, not yet at the base. Open EpiInfoSieben Link and tap Send records to the base.";

/// The server while it runs; dropping it stops it.
pub struct Server {
	stopped: Arc<AtomicBool>,
	accepting: Option<std::thread::JoinHandle<()>>,
	pub port: u16,
}

type Answer = (u16, &'static str, String);

impl Server {
	pub fn start(forms: Arc<Forms>, port: u16) -> Result<Server, String> {
		let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
			.map_err(|e| format!("ODK Collect cannot hand over records now: {e}"))?;
		listener.set_nonblocking(true).map_err(|e| e.to_string())?;
		let port = listener.local_addr().map_err(|e| e.to_string())?.port();
		let stopped = Arc::new(AtomicBool::new(false));
		let stop = stopped.clone();
		let accepting = std::thread::spawn(move || {
			while !stop.load(Ordering::Relaxed) {
				// Collect makes one connection after the other
				match listener.accept() {
					Ok((stream, _)) => serve(&forms, port, stream),
					Err(_) => std::thread::sleep(Duration::from_millis(50)),
				}
			}
		});
		Ok(Server { stopped, accepting: Some(accepting), port })
	}
}

impl Drop for Server {
	fn drop(&mut self) {
		self.stopped.store(true, Ordering::Relaxed);
		if let Some(thread) = self.accepting.take() {
			if thread.join().is_err() {
				eprintln!("The server for ODK Collect had stopped with an error");
			}
		}
	}
}

fn serve(forms: &Forms, port: u16, stream: TcpStream) {
	let mut connection = match Connection::new(stream) {
		Ok(connection) => connection,
		Err(e) => return eprintln!("ODK Collect was cut off: {e}"),
	};
	let mut request = match connection.head() {
		Ok(Some(request)) => request,
		Ok(None) => return,
		Err((status, words)) => return connection.answer(None, status, words, "", ""),
	};
	let (kept, page) = wanted(forms, request.path());
	let body = match connection.body(&mut request, kept.is_some()) {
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
	let (status, words, text) = match kept {
		Some(kept) => answer(forms, &kept, port, &page, &request, &body),
		None => (404, "Nothing here", message("Open the form in EpiInfoSieben Link again")),
	};
	connection.answer(Some(&request), status, words, "", &text);
}

/// `/secret/page`: the form that has this secret, and the page.
fn wanted(forms: &Forms, path: &str) -> (Option<Kept>, String) {
	let mut pieces = path.trim_start_matches('/').splitn(2, '/');
	let secret = pieces.next().unwrap_or_default();
	let page = pieces.next().unwrap_or_default().to_string();
	let all = forms.all().unwrap_or_else(|e| {
		eprintln!("{e}");
		Vec::new()
	});
	(all.into_iter().find(|kept| kept.path == secret), page)
}

fn answer(
	forms: &Forms,
	kept: &Kept,
	port: u16,
	page: &str,
	request: &Request,
	body: &[u8],
) -> Answer {
	match (request.method.as_str(), page) {
		("GET" | "HEAD", "formList") => (200, "OK", list(kept, port)),
		("GET" | "HEAD", "form.xml") => (200, "OK", kept.xml(port)),
		("GET" | "HEAD", "submission") => (204, "OK", String::new()),
		("POST", "submission") => match take(forms, kept, request, body) {
			Ok(()) => (201, "Created", message(HERE)),
			Err(why) => (400, "Not kept", message(&why)),
		},
		_ => (404, "Nothing here", message("Nothing here")),
	}
}

fn list(kept: &Kept, port: u16) -> String {
	format!(
		"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xforms xmlns=\"http://openrosa.org/xforms/xformsList\"><xform><formID>{}</formID><name>{}</name><version>{}</version><hash>md5:{}</hash><downloadUrl>{}/form.xml</downloadUrl></xform></xforms>",
		escaped(&kept.form.id),
		escaped(&kept.form.title),
		escaped(&kept.form.version),
		kept.hash(port),
		kept.url(port)
	)
}

/// 201 is answered only when the record is on this phone's disk: on anything
/// else ODK Collect keeps it as not sent.
fn take(forms: &Forms, kept: &Kept, request: &Request, body: &[u8]) -> Result<(), String> {
	const RECORD: &str = "xml_submission_file";
	let parts = parts(body, request.header("Content-Type"))?;
	let xml = parts.iter().find(|p| p.name == RECORD).ok_or("The post has no record")?;
	let xml = std::str::from_utf8(xml.data).map_err(|_| "The record cannot be read")?;
	let more = parts
		.iter()
		.any(|p| p.name == "*isIncomplete*" && p.data.eq_ignore_ascii_case(b"yes"));
	let files: Vec<(String, &[u8])> = parts
		.iter()
		.filter(|p| p.name != RECORD && !p.file.is_empty())
		.map(|p| (p.file.clone(), p.data))
		.collect();
	forms.receive(&kept.form.id, xml, &files, more)
}

#[cfg(test)]
mod tests {
	use super::*;
	use epi_phone::locked;
	use epi_phone::packet::FormFile;
	use std::io::{Read, Write};

	fn ask(port: u16, text: &str) -> String {
		let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
		stream.write_all(text.as_bytes()).unwrap();
		let mut answer = String::new();
		stream.read_to_string(&mut answer).unwrap();
		answer
	}

	#[test]
	fn collect_takes_the_form_and_hands_over_a_record() {
		let dir = tempfile::tempdir().unwrap();
		let forms = Arc::new(Forms::open(dir.path()).unwrap());
		let form = FormFile {
			sieben_phone_form: 1,
			id: "f".into(),
			title: "A & B".into(),
			version: "1".into(),
			xml: "<model></model>".into(),
			lock: locked::public(&locked::new_key()).unwrap(),
			spare: None,
		};
		forms.open_file(&form.write().unwrap()).unwrap();
		let server = Server::start(forms.clone(), 0).unwrap();
		let secret = forms.all().unwrap()[0].path.clone();
		let get = |path: &str| ask(server.port, &format!("GET {path} HTTP/1.1\r\n\r\n"));
		assert!(get("/formList").starts_with("HTTP/1.1 404"));
		assert!(get("/wrong/formList").starts_with("HTTP/1.1 404"));
		assert!(get(&format!("/{secret}/formList?deviceID=x")).contains("A &amp; B"));
		let xml = get(&format!("/{secret}/form.xml"));
		assert!(xml.contains(&format!("{}/{secret}/submission", server.port)), "{xml}");

		let post = |record: &str| {
			let body = format!("--b\r\nContent-Disposition: form-data; name=\"xml_submission_file\"; filename=\"a.xml\"\r\n\r\n{record}\r\n--b--\r\n");
			ask(server.port, &format!("POST /{secret}/submission HTTP/1.1\r\nContent-Type: multipart/form-data; boundary=b\r\nContent-Length: {}\r\n\r\n{body}", body.len()))
		};
		let good = "<data id=\"f\"><instanceID>uuid:12345678</instanceID></data>";
		let answer = post(good);
		assert!(answer.starts_with("HTTP/1.1 201")
			&& answer.contains("not yet at the base"));
		assert!(post("<data id=\"other\"><instanceID>12345678</instanceID></data>")
			.starts_with("HTTP/1.1 400"));
		assert_eq!(forms.state(1).unwrap()[0]["waiting"], 1);
	}
}
