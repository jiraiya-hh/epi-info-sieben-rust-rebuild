//! The little of HTTP that ODK Collect uses: one request per connection,
//! read whole, with limits on size and time.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// The largest post taken; phones split larger ones when told this.
pub const LIMIT: usize = 50 * 1024 * 1024;
const HEAD_LIMIT: usize = 16 * 1024;
/// How long a phone may be silent, and how long one request may take.
const SILENCE: Duration = Duration::from_secs(30);
const LONGEST: Duration = Duration::from_secs(300);
/// Phones on other networks come through the line, sometimes at less than
/// 50 KB a second: they get longer, and are asked to split sooner.
const LONGEST_FAR: Duration = Duration::from_secs(1200);
const LIMIT_FAR: usize = 5 * 1024 * 1024;

pub struct Request {
	pub method: String,
	/// As sent, with anything after `?`.
	pub target: String,
	headers: Vec<(String, String)>,
	/// Read already, with the head.
	started: Vec<u8>,
}

impl Request {
	pub fn header(&self, name: &str) -> &str {
		self.headers
			.iter()
			.find(|(n, _)| n.eq_ignore_ascii_case(name))
			.map_or("", |(_, v)| v)
	}

	pub fn path(&self) -> &str {
		self.target.split('?').next().unwrap_or_default()
	}
}

/// Why a request was not read: the status and words to answer with.
pub type Bad = (u16, &'static str);

pub struct Connection {
	stream: TcpStream,
	until: Instant,
	/// From this device itself: through the line of the phone app.
	far: bool,
}

impl Connection {
	pub fn new(stream: TcpStream) -> std::io::Result<Connection> {
		stream.set_nonblocking(false)?;
		stream.set_read_timeout(Some(SILENCE))?;
		stream.set_write_timeout(Some(SILENCE))?;
		let far = stream.peer_addr()?.ip().is_loopback();
		let longest = if far { LONGEST_FAR } else { LONGEST };
		Ok(Connection { stream, until: Instant::now() + longest, far })
	}

	fn more(&mut self, into: &mut Vec<u8>) -> Result<usize, Bad> {
		if Instant::now() > self.until {
			return Err((408, "Too slow"));
		}
		let mut piece = [0u8; 16 * 1024];
		let n = self.stream.read(&mut piece).map_err(|_| (408, "Cut short"))?;
		into.extend_from_slice(&piece[..n]);
		Ok(n)
	}

	/// The request without its body. `None`: nothing was asked.
	pub fn head(&mut self) -> Result<Option<Request>, Bad> {
		let mut read = Vec::new();
		loop {
			if let Some(request) = parse_head(&read)? {
				return Ok(Some(request));
			}
			if read.len() > HEAD_LIMIT {
				return Err((431, "Too long"));
			}
			if self.more(&mut read)? == 0 {
				return if read.is_empty() {
					Ok(None)
				} else {
					Err((400, "Cut short"))
				};
			}
		}
	}

	/// The body. With `keep` false it is read and dropped: a phone listens
	/// for the answer only after all is sent.
	pub fn body(&mut self, request: &mut Request, keep: bool) -> Result<Vec<u8>, Bad> {
		if request.header("Expect").eq_ignore_ascii_case("100-continue") {
			self.write(b"HTTP/1.1 100 Continue\r\n\r\n");
		}
		let started = std::mem::take(&mut request.started);
		if request.header("Transfer-Encoding").to_ascii_lowercase().contains("chunked") {
			return self.chunks(started, keep);
		}
		let size: usize = match request.header("Content-Length") {
			"" => 0,
			text => text.parse().map_err(|_| (400, "Bad length"))?,
		};
		if size > LIMIT {
			return Err((413, "Too large"));
		}
		let mut body = started;
		let mut read = body.len();
		while read < size {
			let n = self.more(&mut body)?;
			if n == 0 {
				return Err((400, "Cut short"));
			}
			read += n;
			if !keep {
				body.clear();
			}
		}
		body.truncate(size);
		Ok(body)
	}

	/// A body sent in pieces, each with its size before it.
	fn chunks(&mut self, mut waiting: Vec<u8>, keep: bool) -> Result<Vec<u8>, Bad> {
		let (mut body, mut total) = (Vec::new(), 0);
		loop {
			let size = self.piece_size(&mut waiting)?;
			total += size.min(LIMIT + 1);
			if total > LIMIT {
				return Err((413, "Too large"));
			}
			// the piece and the line end after it
			while waiting.len() < size + 2 {
				if self.more(&mut waiting)? == 0 {
					return Err((400, "Cut short"));
				}
			}
			if keep {
				body.extend_from_slice(&waiting[..size]);
			}
			waiting.drain(..size + 2);
			if size == 0 {
				return Ok(body);
			}
		}
	}

	/// The size line before a piece, taken off `waiting`.
	fn piece_size(&mut self, waiting: &mut Vec<u8>) -> Result<usize, Bad> {
		loop {
			match httparse::parse_chunk_size(waiting) {
				Ok(httparse::Status::Complete((used, size))) => {
					waiting.drain(..used);
					return usize::try_from(size)
						.map_err(|_| (413, "Too large"));
				}
				Ok(httparse::Status::Partial) if waiting.len() < HEAD_LIMIT => {}
				_ => return Err((400, "Bad pieces")),
			}
			if self.more(waiting)? == 0 {
				return Err((400, "Cut short"));
			}
		}
	}

	/// Answer, and end the connection. The words go in the first line too:
	/// that is what Collect shows when it is an error.
	pub fn answer(
		&mut self,
		request: Option<&Request>,
		status: u16,
		words: &str,
		more: &str,
		body: &str,
	) {
		let words: String = words
			.chars()
			.map(|c| if c.is_ascii() && !c.is_control() { c } else { ' ' })
			.take(200)
			.collect();
		let length =
			if status == 204 {
				String::new()
			} else {
				format!("Content-Type: text/xml; charset=utf-8\r\nContent-Length: {}\r\n", body.len())
			};
		let split = if self.far { LIMIT_FAR } else { LIMIT };
		let mut out = format!(
			"HTTP/1.1 {status} {words}\r\nX-OpenRosa-Version: 1.0\r\nX-OpenRosa-Accept-Content-Length: {split}\r\n{length}{more}Connection: close\r\n\r\n"
		);
		if request.is_none_or(|r| r.method != "HEAD") {
			out.push_str(body);
		}
		self.write(out.as_bytes());
	}

	/// Answer a browser: a page or a part of one. It is made anew each
	/// time, may load nothing from elsewhere, and does not tell its address.
	pub fn page(&mut self, request: &Request, status: u16, kind: &str, body: &str) {
		let words = if status < 300 { "OK" } else { "Refused" };
		let mut out = format!(
			"HTTP/1.1 {status} {words}\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src blob:; base-uri 'self'; form-action 'none'; frame-ancestors 'none'\r\nConnection: close\r\n\r\n",
			body.len()
		);
		if request.method != "HEAD" {
			out.push_str(body);
		}
		self.write(out.as_bytes());
	}

	/// A phone that has gone cannot be told anything; it will send again.
	fn write(&mut self, bytes: &[u8]) {
		if let Err(e) = self.stream.write_all(bytes) {
			eprintln!("Could not answer a phone: {e}");
		}
	}
}

fn parse_head(read: &[u8]) -> Result<Option<Request>, Bad> {
	let mut headers = [httparse::EMPTY_HEADER; 64];
	let mut parsed = httparse::Request::new(&mut headers);
	let used = match parsed.parse(read) {
		Ok(httparse::Status::Complete(used)) => used,
		Ok(httparse::Status::Partial) => return Ok(None),
		Err(_) => return Err((400, "Not understood")),
	};
	Ok(Some(Request {
		method: parsed.method.unwrap_or_default().to_string(),
		target: parsed.path.unwrap_or_default().to_string(),
		headers: parsed
			.headers
			.iter()
			.map(|h| (h.name.to_string(), String::from_utf8_lossy(h.value).to_string()))
			.collect(),
		started: read[used..].to_vec(),
	}))
}

/// Words for the person, as Collect reads them.
pub fn message(words: &str) -> String {
	format!(
		"<OpenRosaResponse xmlns=\"http://openrosa.org/http/response\"><message>{}</message></OpenRosaResponse>",
		escaped(words)
	)
}

/// `text` inside XML: as text or in a quoted attribute.
pub fn escaped(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	for c in text.chars() {
		match c {
			'&' => out.push_str("&amp;"),
			'<' => out.push_str("&lt;"),
			'>' => out.push_str("&gt;"),
			'"' => out.push_str("&quot;"),
			// characters XML does not allow
			c if c.is_control() && !matches!(c, '\n' | '\t' | '\r') => {}
			c => out.push(c),
		}
	}
	out
}

/// The ID Collect gives itself when it is installed and sends with each
/// record: `/submission?deviceID=collect%3AaB3…`. Not the phone's own number.
pub fn phone_id(target: &str) -> String {
	let query = target.split_once('?').map_or("", |(_, query)| query);
	let sent = query.split('&').find_map(|part| part.strip_prefix("deviceID="));
	let id = sent.unwrap_or_default().replace("%3A", ":");
	let id = id.strip_prefix("collect:").unwrap_or(&id);
	id.chars().filter(char::is_ascii_alphanumeric).take(40).collect()
}

/// One part of a multipart post.
#[derive(Debug, PartialEq)]
pub struct Part<'a> {
	pub name: String,
	pub file: String,
	pub data: &'a [u8],
}

fn find(bytes: &[u8], what: &[u8]) -> Option<usize> {
	bytes.windows(what.len()).position(|w| w == what)
}

/// `key="value"` in a header, or `key=value`.
fn parameter(header: &str, key: &str) -> Option<String> {
	header.split(';').find_map(|piece| {
		let (k, v) = piece.split_once('=')?;
		k.trim().eq_ignore_ascii_case(key).then(|| v.trim().trim_matches('"').to_string())
	})
}

/// The parts of a multipart body; an error when it is cut short.
pub fn parts<'a>(body: &'a [u8], content_type: &str) -> Result<Vec<Part<'a>>, String> {
	let boundary = parameter(content_type, "boundary")
		.filter(|b| !b.is_empty())
		.ok_or("The post has no parts")?;
	let (first, next) = (format!("--{boundary}"), format!("\r\n--{boundary}"));
	let start = find(body, first.as_bytes()).ok_or("The post has no parts")?;
	let mut rest = &body[start + first.len()..];
	let mut out = Vec::new();
	loop {
		if rest.starts_with(b"--") {
			return Ok(out);
		}
		let end = find(rest, next.as_bytes()).ok_or("The post is cut short")?;
		let part = &rest[..end];
		let gap = find(part, b"\r\n\r\n").ok_or("A part has no heading")?;
		let head = String::from_utf8_lossy(&part[..gap]);
		let line = head
			.lines()
			.find(|l| l.to_ascii_lowercase().starts_with("content-disposition"))
			.unwrap_or_default();
		out.push(Part {
			name: parameter(line, "name").unwrap_or_default(),
			file: parameter(line, "filename").unwrap_or_default(),
			data: &part[gap + 4..],
		});
		rest = &rest[end + next.len()..];
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_phone_is_known_by_the_id_collect_sends() {
		let id = |target: &str| phone_id(target);
		assert_eq!(id("/submission?deviceID=collect%3AaB3dE6"), "aB3dE6");
		assert_eq!(id("/submission?x=1&deviceID=collect:aB3"), "aB3");
		assert_eq!(id("/submission?deviceID=%27%3B--%20"), "273B20");
		assert_eq!(id("/submission?deviceID="), "");
		assert_eq!(id("/submission"), "");
	}
}
