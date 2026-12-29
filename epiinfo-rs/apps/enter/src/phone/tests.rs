//! The phone's form and the records it sends. The rules themselves are
//! compared with ODK's own form engine by oracle/phone (EPI_PHONE_OUT).

use super::receive::Target;
use super::xform::{phone_form, PhoneForm};
use crate::model::{record_dataset, to_text, val_text};
use epi_analysis::program::{eval, parse_expr};
use epi_data::project::{FieldDef, FieldType::*, FieldValue, Form, Project, RuleKind};
use std::path::{Path, PathBuf};

/// A place for a test's project, gone afterwards: a folder, or with EPI_PG
/// (postgresql:///) a database on that server.
struct Place {
	dir: tempfile::TempDir,
	server: std::option::Option<(String, String)>,
}

impl Place {
	fn new() -> Place {
		let server = std::env::var("EPI_PG").ok().map(|server| {
			let id = epi_data::project::new_guid().replace('-', "");
			(server, format!("epitest_phone_{id}"))
		});
		Place { dir: tempfile::tempdir().unwrap(), server }
	}

	fn on_server(&self, what: &str) {
		let Some((server, name)) = &self.server else { return };
		let admin = epi_data::db::Db::postgres(&format!("{server}postgres")).unwrap();
		admin.batch(&what.replace("NAME", name)).unwrap();
	}
}

impl Drop for Place {
	fn drop(&mut self) {
		self.on_server("DROP DATABASE IF EXISTS NAME WITH (FORCE)");
	}
}

fn project(place: &Place) -> (Project, PathBuf) {
	place.on_server("CREATE DATABASE NAME");
	let path = match &place.server {
		Some((server, name)) => PathBuf::from(format!("{server}{name}")),
		None => place.dir.path().join("p.db"),
	};
	(Project::create(&path, "P").unwrap(), path)
}

fn field(p: &mut Project, name: &str, kind: epi_data::project::FieldType) {
	add(p, name, kind, |_| {});
}

fn add(
	p: &mut Project,
	name: &str,
	kind: epi_data::project::FieldType,
	set: impl Fn(&mut FieldDef),
) {
	let page = p.form("Visit").unwrap().pages.last().unwrap().page_id;
	let mut def = FieldDef::new(name, &format!("{name}?"), kind);
	set(&mut def);
	p.add_field("Visit", page, &def).unwrap();
}

fn rule(p: &mut Project, name: &str, kind: RuleKind, expression: &str) {
	let form = p.form("Visit").unwrap();
	p.set_rule(&form, name, kind, Some((expression, "not right"))).unwrap();
}

/// One question of each kind, for the rules to use.
fn questions(p: &mut Project) {
	p.add_form("Visit").unwrap();
	for name in ["A", "B"] {
		field(p, name, Number);
	}
	for name in ["D", "E"] {
		field(p, name, Date);
	}
	field(p, "When", DateTime);
	field(p, "T", Text);
	field(p, "Y", YesNo);
	field(p, "C", Checkbox);
	add(p, "O", Option, |d| d.choices = vec!["Low".into(), "Mid one".into(), "High".into()]);
	add(p, "L", CommentLegal, |d| d.choices = vec!["1- Male".into(), "2- Female".into()]);
}

/// Conditions and values, each worked out by Sieben and by the phone.
const CONDITIONS: &[&str] = &[
	"A > 5",
	"A >= B",
	"A = B",
	"A <> B",
	"A <> 3",
	"A = (.)",
	"NOT A = (.)",
	"NOT (A > 5)",
	"Y = (+)",
	"Y = (-)",
	"Y <> (+)",
	"NOT Y",
	"Y",
	"C",
	"NOT C",
	"C = (-)",
	"Y = C",
	"Y = 1",
	"Y = (.)",
	"C = (.)",
	"T = \"loikaw\"",
	"T <> \"Loikaw\"",
	"T = \"O'Brien\"",
	"T = \"ÉCOLE\"",
	"T = (.)",
	"O = 1",
	"O > 0",
	"O = (.)",
	"L = \"2\"",
	"L <> \"2\"",
	"D < E",
	"D <= E",
	"D = E",
	"D <> E",
	"D > \"01/31/2026\"",
	"D = \"2026-02-28\"",
	"When > D",
	"When = E",
	"A > 1 AND B > 1",
	"A > 1 OR Y = (+)",
	"(A > 1) XOR (B > 1)",
	"A",
	"A - B",
	"A > 1 AND (T = \"x\" OR Y = (+))",
	"YEARS(D, E) >= 1",
	"D < SYSTEMDATE",
	"IIF(Y = (+), A, B) > 2",
	"IIF(Y = (+), A, (.)) = (.)",
];

const NUMBERS: &[&str] = &[
	"A + B",
	"A - B",
	"A * B",
	"A / B",
	"A MOD B",
	"-A",
	"(A + 1) / 3",
	"ABS(A)",
	"ROUND(A)",
	"ROUND(A / 2)",
	"TRUNC(A / 3)",
	"TRUNC(A)",
	"YEARS(D, E)",
	"MONTHS(D, E)",
	"DAYS(D, E)",
	"DAYS(E, D)",
	"E - D",
	"YEAR(D)",
	"MONTH(D)",
	"DAY(D)",
	"IIF(A = (.), B, A)",
	"IIF(Y = (+), 1, 0)",
	"IIF(A > 5, IIF(B > 5, 2, 1), (.))",
	"O",
	"O + 1",
	"YEARS(\"02/29/2000\", D)",
	"A / 1000000",
	"DAYS(D, When)",
	"When - E",
];

const DATES: &[&str] = &["D", "D + 10", "D - A", "IIF(D = (.), E, D)", "E + 0.5"];

/// Answers to try: A, B, D, E, When, T, Y, C, O, L.
const ANSWERS: &[&str] = &[
	"|||||||||",
	"3|3|2026-01-31|2026-02-28|2026-02-28 00:00:00|Loikaw|Yes|Yes|0|1",
	"10|2.5|2024-02-29|2025-02-28|2024-02-29 08:30:00|LOIKAW|No|No|1|2",
	"-7|0|2025-12-31|2026-01-01|2026-01-01 23:59:59|O'Brien|Yes||2|2",
	"2.5||2026-03-29||2026-03-29 12:00:00|école||Yes||",
	"|6||2026-03-29||x|No||1|",
	"-2.5|-2.5|2000-02-29|2026-02-28|1999-12-31 01:02:03|other|||0|1",
	"0|0|1965-06-15|1965-06-15|1965-06-15 00:00:00|Demoso|No|Yes|2|1",
	"12345.891|3|1931-10-05|2027-10-04||É||No||2",
	"6|6|2026-10-25|2026-10-26|2026-10-25 02:30:00|loikaw |Yes|No|1|1",
];

fn rules_form(p: &mut Project) -> Vec<(String, epi_data::project::FieldType, &'static str)> {
	questions(p);
	let mut worked = Vec::new();
	for (k, e) in CONDITIONS.iter().enumerate() {
		worked.push((format!("Cond{k}"), YesNo, *e));
	}
	worked.extend(NUMBERS.iter().enumerate().map(|(k, e)| (format!("Num{k}"), Number, *e)));
	worked.extend(DATES.iter().enumerate().map(|(k, e)| (format!("Day{k}"), Date, *e)));
	for (name, kind, _) in &worked {
		field(p, name, *kind);
	}
	for (name, kind, e) in &worked {
		// a condition as an answer: Yes when it holds
		let e = if *kind == YesNo { format!("IIF({e}, (+), (-))") } else { e.to_string() };
		rule(p, name, RuleKind::Calculate, &e);
	}
	worked
}

fn as_phone(p: &Project) -> (Form, PhoneForm) {
	let form = p.form("Visit").unwrap();
	let rules = p.rules(&form).unwrap();
	let phone = phone_form("test", &form, &rules, false);
	(form, phone)
}

/// Every rule above can be said on the phone. With EPI_PHONE_OUT, the form
/// and what Sieben works out for each set of answers are written there, for
/// ODK's engine to be compared with.
#[test]
fn every_common_rule_goes_to_the_phone() {
	let dir = Place::new();
	let (mut p, _) = project(&dir);
	let worked = rules_form(&mut p);
	let (form, phone) = as_phone(&p);
	assert_eq!(phone.left_out, Vec::<String>::new());
	roxmltree::Document::parse(&phone.xml).unwrap();
	let Ok(out) = std::env::var("EPI_PHONE_OUT") else { return };
	let mut cases = String::new();
	for answers in ANSWERS {
		let mut buf = crate::model::blank(&form);
		for (i, a) in answers.split('|').enumerate() {
			buf[i] = a.to_string();
		}
		for (name, kind, e) in &worked {
			let i = form.fields.iter().position(|f| f.def.name == *name).unwrap();
			let e = if *kind == YesNo {
				format!("IIF({e}, (+), (-))")
			} else {
				e.to_string()
			};
			let v = eval(&parse_expr(&e).unwrap(), &record_dataset(&form, &buf), 0);
			buf[i] = val_text(*kind, &v.unwrap());
		}
		cases.push_str(&buf.join("|"));
		cases.push('\n');
	}
	std::fs::write(Path::new(&out).join("rules.xml"), &phone.xml).unwrap();
	std::fs::write(Path::new(&out).join("rules.txt"), cases).unwrap();
	std::fs::write(
		Path::new(&out).join("rules-said.txt"),
		worked.iter().map(|(n, _, e)| format!("{n}|{e}\n")).collect::<String>(),
	)
	.unwrap();
}

/// A small survey as people make them.
fn survey(p: &mut Project) {
	p.add_form("Visit").unwrap();
	add(p, "CaseID", Uppercase, |d| {
		d.required = true;
		d.unique = true;
		d.max_length = Some(6);
	});
	add(p, "Age", Number, |d| (d.lower, d.upper) = (Some("0".into()), Some("120".into())));
	add(p, "Sex", CommentLegal, |d| d.choices = vec!["1- Male".into(), "2- Female".into()]);
	field(p, "Ill", YesNo);
	add(p, "Fever", Option, |d| d.choices = vec!["None".into(), "A little".into()]);
	field(p, "Onset", DateTime);
	field(p, "At", Time);
	field(p, "Pregnant", YesNo);
	field(p, "Child", YesNo);
	field(p, "HomeLat", Number);
	field(p, "HomeLong", Number);
	field(p, "Photo", Image);
	field(p, "Key", AutoId);
	field(p, "VillageID", Text);
	add(p, "Village", Codes, |d| {
		d.code_table = [["Village", "VillageID"], ["Pine", "V001"], ["River", "V002"]]
			.map(|r| r.map(String::from).to_vec())
			.to_vec();
	});
	rule(p, "Pregnant", RuleKind::ShowIf, "Sex = \"2\"");
	rule(p, "Child", RuleKind::Calculate, "IIF(Age < 15, (+), (-))");
}

fn sent(p: &Project, id: &str, answers: &str) -> String {
	let (_, form) = as_phone(p);
	let view = form.id.rsplit('_').next().unwrap().to_string();
	let own = super::receive::plain(&p.identity().unwrap().0);
	format!(
		"<data id=\"sieben_{own}_{view}\" version=\"1\" xmlns:orx=\"http://openrosa.org/xforms\">{answers}<orx:meta><orx:instanceID>uuid:{id}</orx:instanceID></orx:meta></data>"
	)
}

/// A field's value as Enter shows it.
fn shown(p: &Project, id: &str, name: &str) -> String {
	let form = p.form("Visit").unwrap();
	let values = p.load(&form, id).unwrap();
	let value = &values.iter().find(|(n, _)| n == name).unwrap().1;
	to_text(&form.field(name).unwrap().def, value)
}

const FIRST: &str = "11111111-aaaa-4aaa-8aaa-111111111111";
const SECOND: &str = "22222222-aaaa-4aaa-8aaa-222222222222";
const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 0x10, b'J', b'F', b'I', b'F', 0, 1];

const ANSWERED: &str = "<CaseID>a1</CaseID><Age>7.0</Age><Sex>2</Sex><Ill>Yes</Ill><Fever>A little</Fever><Onset>2026-12-24T08:30:00.000+06:30</Onset><At>14:05:00.000+06:30</At><Pregnant/><Child>No</Child><HomeLat_place>16.8 97.6 0.0 4.9</HomeLat_place><Photo>1.jpg</Photo><Village>River</Village>";

#[test]
fn every_answer_goes_to_its_field() {
	let dir = Place::new();
	let (mut p, path) = project(&dir);
	survey(&mut p);
	let target = Target { project: path, form: "Visit".into() };
	let photo = [("1.jpg".to_string(), JPEG.to_vec())];
	let got = target.receive(&sent(&p, FIRST, ANSWERED), &photo, false, "aB3").unwrap();
	assert_eq!(got.phone, "aB3");
	assert!(got.new && got.problems.is_empty(), "{got:?}");
	assert_eq!(got.title, "A1");
	for (name, value) in [
		("CaseID", "A1"),
		("Age", "7"),
		("Sex", "2- Female"),
		("Ill", "Yes"),
		("Fever", "1"),
		("Onset", "2026-12-24 08:30"),
		("At", "14:05"),
		("Pregnant", ""),
		// worked out here, whatever the phone said
		("Child", "Yes"),
		("HomeLat", "16.8"),
		("HomeLong", "97.6"),
		("VillageID", "V002"),
		("Village", "River"),
	] {
		assert_eq!(shown(&p, FIRST, name), value, "{name}");
	}
	assert!(!shown(&p, FIRST, "Key").is_empty());
	let form = p.form("Visit").unwrap();
	let values = p.load(&form, FIRST).unwrap();
	assert!(values.contains(&("Photo".into(), FieldValue::Image(JPEG.to_vec()))));
	// the phone sends again: still one record
	assert!(!target.receive(&sent(&p, FIRST, ANSWERED), &photo, false, "").unwrap().new);
	assert_eq!(p.records(&form).unwrap().len(), 1);
}

#[test]
fn wrong_answers_are_kept_and_named() {
	let dir = Place::new();
	let (mut p, path) = project(&dir);
	survey(&mut p);
	let target = Target { project: path, form: "Visit".into() };
	let send = |id: &str, answers: &str, incomplete| {
		target.receive(&sent(&p, id, answers), &[], incomplete, "")
	};
	send(FIRST, "<CaseID>A1</CaseID>", false).unwrap();
	let got = send(SECOND, "<CaseID>A1</CaseID><Age>150</Age><Sex>1</Sex><Pregnant>Yes</Pregnant><Photo>x.jpg</Photo>", false).unwrap();
	let said = got.problems.join("\n");
	for part in [
		"saved as \"A1-2\"",
		"between 0 and 120",
		"hides this question",
		"photo did not arrive",
	] {
		assert!(said.contains(part), "{part} in {said}");
	}
	assert_eq!(shown(&p, SECOND, "Age"), "150");
	assert_eq!(shown(&p, SECOND, "Pregnant"), "Yes");
	// a photo in a later piece of the same record is no problem
	let third = "33333333-aaaa-4aaa-8aaa-333333333333";
	let answers = "<CaseID>A3</CaseID><Photo>x.jpg</Photo>";
	assert_eq!(send(third, answers, true).unwrap().problems, Vec::<String>::new());
	let photo = [("x.jpg".to_string(), JPEG.to_vec())];
	let last = target.receive(&sent(&p, third, answers), &photo, false, "").unwrap();
	assert_eq!((last.new, last.problems.len()), (false, 0));
	assert!(shown(&p, third, "Photo").contains("photo"));
}

#[test]
fn what_the_form_cannot_hold_stays_on_the_phone() {
	let dir = Place::new();
	let (mut p, path) = project(&dir);
	survey(&mut p);
	let target = Target { project: path, form: "Visit".into() };
	for (answers, why) in [
		("<Gone>x</Gone>", "no longer in the form"),
		("<Fever>High</Fever>", "no longer one of its options"),
		("<Age>seven</Age>", "not a number"),
	] {
		let refused =
			target.receive(&sent(&p, FIRST, answers), &[], false, "").unwrap_err();
		assert!(refused.contains(why), "{refused}");
	}
	let other = sent(&p, FIRST, "").replace("sieben_", "other_");
	assert!(target.receive(&other, &[], false, "").unwrap_err().contains("another form"));
	assert!(target.receive("<data", &[], false, "").is_err());
	assert_eq!(p.records(&p.form("Visit").unwrap()).unwrap().len(), 0);
}

#[test]
fn rules_that_go_in_a_circle_are_refused_not_sent() {
	let dir = Place::new();
	let (mut p, _) = project(&dir);
	p.add_form("Visit").unwrap();
	for name in ["A", "B", "Up", "Good"] {
		field(&mut p, name, Number);
	}
	rule(&mut p, "A", RuleKind::Calculate, "B + 1");
	rule(&mut p, "B", RuleKind::Calculate, "A + 1");
	rule(&mut p, "Up", RuleKind::Calculate, "Up + 1");
	rule(&mut p, "Good", RuleKind::Calculate, "2 * 3");
	let (_, phone) = as_phone(&p);
	assert!(phone.xml.contains("/data/Good"));
	for name in ["/data/A", "/data/B", "/data/Up"] {
		assert!(!phone.xml.contains(name), "{name}");
	}
	assert!(phone.left_out.iter().any(|l| l.contains("depends on itself")), "{phone:?}");
}

/// The survey, and a second page with every other kind of field.
fn everything(p: &mut Project) {
	survey(p);
	p.add_page("Visit", "Page <2> & \"more\"").unwrap();
	field(p, "Head", Label);
	add(p, "Again", Mirror, |d| d.mirror_of = Some("CaseID".into()));
	add(p, "Team", LegalValues, |d| {
		d.repeat_last = true;
		d.choices = (1..=30).map(|k| format!("Team {k}")).collect();
	});
	field(p, "Phone", Phone);
	field(p, "Notes", Multiline);
	field(p, "ရွာ", Text);
	field(p, "Seen", Date);
	rule(p, "Seen", RuleKind::Default, "SYSTEMDATE");
	rule(p, "Seen", RuleKind::Check, "Seen <= SYSTEMDATE AND Seen >= Onset");
	add(p, "Medicines", Grid, |d| {
		d.grid = vec![epi_data::project::GridColumn {
			name: "Drug".into(),
			text: "Drug".into(),
			kind: Text,
			choices: vec![],
		}];
	});
}

/// EPI_PHONE_OUT: a form with every kind of field, for ODK Validate.
#[test]
fn a_form_with_everything_is_whole() {
	let dir = Place::new();
	let (mut p, _) = project(&dir);
	everything(&mut p);
	let (_, phone) = as_phone(&p);
	roxmltree::Document::parse(&phone.xml).unwrap();
	let said = phone.left_out.join("\n");
	assert!(said.contains("Medicines") && said.contains("CaseID") && said.contains("HomeLat"));
	assert!(!phone.xml.contains("VillageID") && !phone.xml.contains("Medicines"));
	if let Ok(out) = std::env::var("EPI_PHONE_OUT") {
		std::fs::write(Path::new(&out).join("everything.xml"), &phone.xml).unwrap();
	}
}

/// A server on this computer only, for a project with the survey in it.
fn serve(path: PathBuf) -> super::server::Server {
	let target = Target { project: path, form: "Visit".into() };
	let login = super::server::Login { user: "field".into(), password: "pw".into() };
	let here = std::net::IpAddr::from([127, 0, 0, 1]);
	super::server::Server::start(target, login, here, 0, Box::new(|| {})).unwrap()
}

/// Send bytes as they are; the whole answer.
fn raw(url: &str, bytes: &[u8]) -> String {
	use std::io::{Read, Write};
	let mut s = std::net::TcpStream::connect(url.trim_start_matches("http://")).unwrap();
	s.write_all(bytes).unwrap();
	let mut out = String::new();
	s.read_to_string(&mut out).unwrap();
	out
}

/// The sign-in line for a request, from the server's own question.
fn sign(url: &str, method: &str, at: &str, password: &str) -> String {
	use super::xform::md5_hex;
	let ask = raw(url, format!("GET {at} HTTP/1.1\r\n\r\n").as_bytes());
	assert!(ask.starts_with("HTTP/1.1 401"), "{ask}");
	let nonce = ask.split("nonce=\"").nth(1).unwrap().split('"').next().unwrap();
	let secret = md5_hex(format!("field:Epi Info Sieben:{password}").as_bytes());
	let what = md5_hex(format!("{method}:{at}").as_bytes());
	let response = md5_hex(format!("{secret}:{nonce}:00000001:abc:auth:{what}").as_bytes());
	format!("Authorization: Digest username=\"field\", realm=\"Epi Info Sieben\", nonce=\"{nonce}\", uri=\"{at}\", qop=auth, nc=00000001, cnonce=\"abc\", response=\"{response}\"\r\n")
}

#[test]
fn a_phone_signs_in_takes_the_form_and_sends() {
	use super::server::Event;
	let dir = Place::new();
	let (mut p, path) = project(&dir);
	survey(&mut p);
	let server = serve(path.clone());
	let url = server.url();
	let get = |at: &str, password: &str| {
		let sign = sign(&url, "GET", at, password);
		raw(&url, format!("GET {at} HTTP/1.1\r\n{sign}\r\n").as_bytes())
	};
	assert!(get("/formList", "wrong").starts_with("HTTP/1.1 401"));
	assert_eq!(server.events(), [Event::WrongPassword]);
	let list = get("/formList", "pw");
	assert!(list.contains("<name>Visit</name>") && list.contains("/form.xml"), "{list}");
	assert!(get("/form.xml", "pw").contains("<h:title>Visit</h:title>"));
	assert_eq!(server.events(), [Event::FormTaken]);

	let xml = sent(&p, FIRST, ANSWERED);
	let mut body = format!("--b\r\nContent-Disposition: form-data; name=\"xml_submission_file\"; filename=\"a.xml\"\r\nContent-Type: text/xml\r\n\r\n{xml}\r\n--b\r\nContent-Disposition: form-data; name=\"1.jpg\"; filename=\"1.jpg\"\r\n\r\n").into_bytes();
	body.extend_from_slice(JPEG);
	body.extend_from_slice(b"\r\n--b--\r\n");
	let post = |extra: &str, body: &[u8]| {
		let to = "/submission?deviceID=collect%3AaB3dE6";
		let sign = sign(&url, "POST", to, "pw");
		let mut all = format!("POST {to} HTTP/1.1\r\nContent-Type: multipart/form-data; boundary=b\r\n{sign}{extra}\r\n").into_bytes();
		all.extend_from_slice(body);
		raw(&url, &all)
	};
	// cut short: refused, nothing saved
	let length = format!("Content-Length: {}\r\n", body.len() - 9);
	assert!(post(&length, &body[..body.len() - 9]).starts_with("HTTP/1.1 400"));
	assert!(matches!(server.events()[..], [Event::Refused(_)]));
	assert!(!p.has_records(&p.form("Visit").unwrap()).unwrap());
	// in pieces, as Collect sends it
	let mut pieces = Vec::new();
	for piece in body.chunks(100) {
		pieces.extend_from_slice(format!("{:x}\r\n", piece.len()).as_bytes());
		pieces.extend_from_slice(piece);
		pieces.extend_from_slice(b"\r\n");
	}
	pieces.extend_from_slice(b"0\r\n\r\n");
	let answer = post("Transfer-Encoding: chunked\r\n", &pieces);
	assert!(answer.starts_with("HTTP/1.1 201"), "{answer}");
	assert!(
		matches!(&server.events()[..], [Event::Arrived(a)] if a.new && a.phone == "aB3dE6")
	);
	let kept = epi_data::db::Db::open(&path.to_string_lossy()).unwrap();
	let who = kept.value("SELECT FirstSaveLogonName FROM \"Visit\"", &[]).unwrap();
	assert_eq!(who.text().as_deref(), Some("phone aB3dE6"));
	assert!(shown(&p, FIRST, "Photo").contains("photo"));
	let large = post("Content-Length: 99999999999\r\n", b"");
	assert!(large.starts_with("HTTP/1.1 413"), "{large}");
	drop(server);
	assert!(std::net::TcpStream::connect(url.trim_start_matches("http://")).is_err());
}

/// A device without the app: the address with the secret word is enough, and
/// nothing is given or taken without it.
#[test]
fn a_browser_gets_the_page_and_sends() {
	use super::server::Event;
	let dir = Place::new();
	let (mut p, path) = project(&dir);
	survey(&mut p);
	let server = serve(path);
	let (url, page) = (server.url(), server.page());
	let at = page.strip_prefix(&url).unwrap().to_string();
	let get = |at: &str| raw(&url, format!("GET {at} HTTP/1.1\r\n\r\n").as_bytes());
	for whole in [at.as_str(), at.trim_end_matches('/')] {
		let html = get(whole);
		assert!(html.starts_with("HTTP/1.1 200") && html.contains(&at), "{html}");
	}
	for part in ["page.css", "rules.js", "form.js", "page.js", "words.json"] {
		assert!(get(&format!("{at}{part}")).starts_with("HTTP/1.1 200"), "{part}");
	}
	assert!(get(&format!("{at}form.xml")).contains("<h:title>Visit</h:title>"));
	assert_eq!(server.events(), [Event::FormTaken]);

	let post = |at: &str, answers: &str| {
		let xml = sent(&p, FIRST, answers);
		let body = format!("--b\r\nContent-Disposition: form-data; name=\"xml_submission_file\"; filename=\"record.xml\"\r\n\r\n{xml}\r\n--b--\r\n");
		let head = format!("POST {at}submission?deviceID=ab12 HTTP/1.1\r\nContent-Type: multipart/form-data; boundary=b\r\nContent-Length: {}\r\n\r\n", body.len());
		raw(&url, (head + &body).as_bytes())
	};
	let old = post("/f/000000000000/", "<Age>7</Age>");
	assert!(old.starts_with("HTTP/1.1 404") && old.contains("out of date"), "{old}");
	assert!(get("/f/").starts_with("HTTP/1.1 404"));
	assert!(server.events().is_empty());
	let refused = post(&at, "<Gone>1</Gone>");
	assert!(refused.starts_with("HTTP/1.1 400") && refused.contains("no longer"), "{refused}");
	assert!(!p.has_records(&p.form("Visit").unwrap()).unwrap());
	// the time as a browser writes it, without seconds
	let onset = "<CaseID>A1</CaseID><Onset>2026-12-24T08:30</Onset><At>14:05</At>";
	let saved = post(&at, onset);
	assert!(saved.starts_with("HTTP/1.1 201") && saved.contains("\"new\":true"), "{saved}");
	assert_eq!(shown(&p, FIRST, "Onset"), "2026-12-24 08:30");
	assert_eq!(shown(&p, FIRST, "At"), "14:05");
	assert!(post(&at, onset).contains("\"new\":false"));
	assert_eq!(p.records(&p.form("Visit").unwrap()).unwrap().len(), 1);
}

/// EpiInfoSieben Collect on the same Wi-Fi: the one code gives it the form as
/// a file, its records go back locked, and the answer is the receipt.
#[test]
fn the_app_sends_locked_files_over_the_wifi() {
	use super::server::Event;
	use base64::Engine;
	use epi_phone::locked;
	use epi_phone::packet::{FormFile, PhoneFile, PhoneReceipt, PhoneRecord};
	let dir = Place::new();
	let (mut p, path) = project(&dir);
	survey(&mut p);
	let server = serve(path);
	let (url, page) = (server.url(), server.page());
	let at = page.strip_prefix(&url).unwrap();
	let got = raw(&url, format!("GET {at}form.sieben HTTP/1.1\r\n\r\n").as_bytes());
	let form = got.split_once("\r\n\r\n").unwrap().1;
	let form = FormFile::read(form.as_bytes()).unwrap().unwrap();
	assert_eq!(server.events(), [Event::FormTaken]);

	let key = locked::new_key();
	let record = |id: &str, xml: &str| PhoneRecord {
		id: id.into(),
		xml: sent(&p, id, xml),
		files: vec![],
	};
	let file = PhoneFile {
		version: 1,
		form: form.id.clone(),
		sender: "word".into(),
		name: "Nurse North".into(),
		reply_to: locked::public(&key).unwrap(),
		records: vec![record(FIRST, "<Age>7</Age>"), record(SECOND, "<Gone>1</Gone>")],
	};
	let body = file.lock(&form.lock).unwrap();
	let post = |body: &[u8]| {
		let head = format!(
			"POST {at}records.sieben HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
			body.len()
		);
		raw(&url, &[head.as_bytes(), body].concat())
	};
	let answer = post(&body);
	assert!(answer.starts_with("HTTP/1.1 201"), "{answer}");
	let answer: serde_json::Value =
		serde_json::from_str(answer.split_once("\r\n\r\n").unwrap().1).unwrap();
	let receipt = answer["receipt"].as_str().unwrap();
	let receipt = base64::engine::general_purpose::STANDARD.decode(receipt).unwrap();
	let receipt: PhoneReceipt = locked::unlock(&receipt, &key).unwrap();
	// the refused one is not in it, so it stays on the phone
	assert_eq!(receipt.ids, [FIRST]);
	assert!(answer["notes"].to_string().contains("Gone"), "{answer}");
	assert!(matches!(&server.events()[..],
		[Event::Arrived(a), Event::Refused(_)] if a.new && a.phone == "Nurse North"));

	let damaged = post(&body[..body.len() / 2]);
	assert!(damaged.starts_with("HTTP/1.1 400"), "{damaged}");
	assert!(matches!(server.events()[..], [Event::Refused(_)]));
	assert_eq!(p.records(&p.form("Visit").unwrap()).unwrap().len(), 1);
}

/// A base for a browser tried by hand, with oracle/phone/try-page.js: the
/// page's address is written into the folder that SIEBEN_PAGE names, and the
/// base receives until the file "stop" is there.
#[test]
#[ignore = "needs a browser"]
fn the_base_for_a_browser_by_hand() {
	use super::server::Event;
	let dir = PathBuf::from(std::env::var("SIEBEN_PAGE").unwrap());
	let path = dir.join("base.db");
	// the base from before, when it is there: phones know it
	let p = if path.exists() {
		Project::open(&path).unwrap()
	} else {
		let mut p = Project::create(&path, "By hand").unwrap();
		everything(&mut p);
		p
	};
	let server = serve(path);
	std::fs::write(dir.join("address"), server.page()).unwrap();
	while !dir.join("stop").exists() {
		for event in server.events() {
			let Event::Arrived(a) = event else {
				println!("{event:?}");
				continue;
			};
			let form = p.form("Visit").unwrap();
			for f in form.fields.iter().filter(|f| f.def.kind.has_data()) {
				println!("{}={}", f.def.name, shown(&p, &a.id, &f.def.name));
			}
			println!("saved {} new={} {:?}", a.id, a.new, a.problems);
		}
		std::thread::sleep(std::time::Duration::from_millis(50));
	}
}

/// The clinic register: lists that narrow each other, ages worked out.
#[test]
fn the_clinic_register_goes_to_the_phone() {
	let dir = Place::new();
	let (mut p, _) = project(&dir);
	crate::clinic::install(&mut p).unwrap();
	let form = p.form("Patients").unwrap();
	let phone = phone_form("test", &form, &p.rules(&form).unwrap(), false);
	for part in [
		"instance('list_SubVillage')/root/item[of = /data/HeadVillage]",
		"instance('list_Village')/root/item[of = /data/SubVillage]",
		"calculate=\"if(",
	] {
		assert!(phone.xml.contains(part), "{part}");
	}
	assert!(!phone.xml.contains("<VillageID/>"), "a choice fills it when it arrives");
	if let Ok(out) = std::env::var("EPI_PHONE_OUT") {
		std::fs::write(Path::new(&out).join("clinic.xml"), &phone.xml).unwrap();
	}
}

/// Records come in while someone types: their typing stays.
#[test]
fn typing_goes_on_while_records_come_in() {
	use crate::model::{Entry, Position};
	let dir = Place::new();
	let (mut p, path) = project(&dir);
	survey(&mut p);
	let target = Target { project: path.clone(), form: "Visit".into() };
	let mut entry = Entry::open(Project::open(&path).unwrap(), "Visit").unwrap();
	entry.buf[0] = "HALF".into();
	target.receive(&sent(&p, FIRST, "<CaseID>A1</CaseID>"), &[], false, "").unwrap();
	entry.refresh_records().unwrap();
	assert_eq!((entry.at, entry.records.len()), (Position::New, 1));
	assert!(entry.save().unwrap());
	target.receive(&sent(&p, SECOND, "<CaseID>A2</CaseID>"), &[], false, "").unwrap();
	entry.buf[0] = "HALFWAY".into();
	entry.refresh_records().unwrap();
	assert_eq!((entry.at, entry.records.len()), (Position::Record(1), 3));
	// six letters at most: the typing is still there to be put right
	assert!(!entry.save().unwrap());
	assert_eq!(entry.buf[0], "HALFWAY");
}

/// A phone that is far away: the form goes out in a file, the records come
/// back in one, and the receipt names those that have a place here.
#[test]
fn records_of_a_far_phone_come_in_a_file() {
	use super::file::{look, take};
	use epi_data::project::offline::Opened;
	use epi_phone::locked;
	use epi_phone::packet::{FormFile, PhoneFile, PhonePicture, PhoneReceipt, PhoneRecord};
	let dir = Place::new();
	let (mut p, path) = project(&dir);
	survey(&mut p);
	let target = Target { project: path.clone(), form: "Visit".into() };
	let form = FormFile::read(&target.form_file().unwrap()).unwrap().unwrap();
	assert_eq!(form.title, "Visit");
	assert!(form.version.ends_with("-file"));
	assert!(form.xml.contains(&format!(" version=\"{}\"", form.version)));
	let record = |id: &str, answers: &str| PhoneRecord {
		id: id.into(),
		xml: sent(&p, id, answers),
		files: vec![PhonePicture { name: "1.jpg".into(), bytes: JPEG.to_vec() }],
	};
	let key = locked::new_key();
	let file = PhoneFile {
		version: 1,
		form: form.id.clone(),
		sender: "word".into(),
		name: "North".into(),
		reply_to: locked::public(&key).unwrap(),
		records: vec![record(FIRST, ANSWERED), record(SECOND, "<Gone>1</Gone>")],
	};
	let sent = file.lock(&form.lock).unwrap();
	let Opened::Phone(file) = p.open_locked_file(&sent).unwrap() else { panic!() };
	let before = look(&p, &file).unwrap();
	assert_eq!((before.form.as_str(), before.new, before.again), ("Visit", 2, 0));
	assert!(before.first);
	let taken = take(&path, &file).unwrap();
	assert_eq!(taken.new, 1);
	assert!(taken.notes.len() == 1 && taken.notes[0].contains("Gone"), "{:?}", taken.notes);
	assert_eq!(shown(&p, FIRST, "Photo"), crate::model::stored_photo(JPEG.len()));
	let receipt: PhoneReceipt = locked::unlock(&taken.receipt.unwrap(), &key).unwrap();
	assert_eq!(receipt.ids, [FIRST]);
	// opened twice: nothing new, and the receipt is the same
	assert_eq!(look(&p, &file).unwrap().again, 1);
	assert_eq!(take(&path, &file).unwrap().new, 0);
	let other = PhoneFile { form: "sieben_other_1".into(), ..*file };
	assert!(look(&p, &other).is_err() && take(&path, &other).is_err());
}

/// The base is lost. Its form file for phones and the password make another
/// one, and that one opens what a phone locked for the first.
#[test]
fn a_new_base_opens_the_records_of_the_phones() {
	use super::file::take;
	use epi_data::project::offline::{new_base, Opened};
	use epi_phone::locked;
	use epi_phone::packet::{FormFile, PhoneFile, PhoneRecord};
	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("base.db");
	let mut p = Project::create(&path, "P").unwrap();
	survey(&mut p);
	p.set_base_password("anchor basil clover").unwrap();
	let target = Target { project: path.clone(), form: "Visit".into() };
	let form = FormFile::read(&target.form_file().unwrap()).unwrap().unwrap();
	let xml = sent(&p, FIRST, ANSWERED);
	let file = PhoneFile {
		version: 1,
		form: form.id.clone(),
		sender: "word".into(),
		name: "North".into(),
		reply_to: locked::public(&locked::new_key()).unwrap(),
		records: vec![PhoneRecord { id: FIRST.into(), xml, files: Vec::new() }],
	};
	let locked_file = file.lock(&form.lock).unwrap();
	drop(p);
	std::fs::remove_file(&path).unwrap();

	let path = dir.path().join("new.db");
	let base = new_base(&form.spare.unwrap(), "anchor basil clover", &path).unwrap();
	let Opened::Phone(file) = base.open_locked_file(&locked_file).unwrap() else { panic!() };
	assert_eq!(take(&path, &file).unwrap().new, 1);
	// phones that take the form anew see the same form
	let target = Target { project: path, form: "Visit".into() };
	let again = FormFile::read(&target.form_file().unwrap()).unwrap().unwrap();
	assert_eq!((again.id, again.lock), (form.id, form.lock));
}

/// The base's part when a phone is tried by hand, in the folder that
/// SIEBEN_BY_HAND names: first it makes the project and the form for phones;
/// from then on it takes records*.sieben and answers with a receipt.
#[test]
#[ignore = "needs a phone"]
fn the_base_for_a_phone_by_hand() {
	use super::file::take;
	use epi_data::project::offline::Opened;
	let dir = std::path::PathBuf::from(std::env::var("SIEBEN_BY_HAND").unwrap());
	let path = dir.join("base.db");
	let target = Target { project: path.clone(), form: "Visit".into() };
	if !path.exists() {
		let mut p = Project::create(&path, "By hand").unwrap();
		survey(&mut p);
		std::fs::write(dir.join("Visit-for-phones.sieben"), target.form_file().unwrap())
			.unwrap();
		return;
	}
	let p = Project::open(&path).unwrap();
	for entry in std::fs::read_dir(&dir).unwrap() {
		let entry = entry.unwrap();
		if !entry.file_name().to_string_lossy().starts_with("records") {
			continue;
		}
		let bytes = std::fs::read(entry.path()).unwrap();
		let Opened::Phone(file) = p.open_locked_file(&bytes).unwrap() else { panic!() };
		let taken = take(&path, &file).unwrap();
		println!(
			"{} from {}: {} new, {:?}",
			file.records.len(),
			file.name,
			taken.new,
			taken.notes
		);
		std::fs::write(dir.join("receipt.sieben"), taken.receipt.unwrap()).unwrap();
	}
}
