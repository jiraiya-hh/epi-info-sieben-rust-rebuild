//! What the one code to scan leads to, for every device on the same Wi-Fi.
//!
//! Scanned with EpiInfoSieben Collect: the app takes the form as a file, and
//! later sends its records in locked files, as it does from far away; the
//! answer is the receipt. Scanned with a camera: a page (page/), which leads
//! an Android phone to the app, and lets others fill in the form in the
//! browser. The page reads the same form as ODK Collect and sends the same
//! kind of record, so what arrives is checked and saved the same way.
//!
//! The address has a secret word in it, in the place of a password.

use super::file::PhoneTaken;
use super::receive::Arrival;
use super::server::Login;
use super::xform::md5_hex;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use epi_ui::lang::tr;
use serde_json::json;

const PAGE: &str = include_str!("page/page.html");
const LOOK: &str = include_str!("page/page.css");
const RULES: &str = include_str!("page/rules.js");
const FORM: &str = include_str!("page/form.js");
const SENDING: &str = include_str!("page/page.js");

/// What every address of a page starts with.
const START: &str = "/f/";

/// What a browser asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Asked<'a> {
	/// A part of the page.
	Part(&'a str),
	/// A page, but the secret word is wrong or from an older code.
	Unknown,
}

/// Where the page is. The word comes from the password, so it stays the same
/// as long as that does; it does not give the password away.
pub fn place(login: &Login) -> String {
	let word = md5_hex(format!("page:{}:{}", login.user, login.password).as_bytes());
	format!("{START}{}/", &word[..12])
}

/// `None`: this is no address of a page.
pub fn asked<'a>(path: &'a str, place: &str) -> Option<Asked<'a>> {
	if path == place.trim_end_matches('/') {
		return Some(Asked::Part(""));
	}
	match path.strip_prefix(place) {
		Some(part) => Some(Asked::Part(part)),
		None => path.starts_with(START).then_some(Asked::Unknown),
	}
}

/// A part of the page that is the same for every form: its kind and text.
pub fn part(name: &str, place: &str) -> Option<(&'static str, String)> {
	const SCRIPT: &str = "text/javascript";
	Some(match name {
		"" => ("text/html", PAGE.replace("{at}", place)),
		"page.css" => ("text/css", LOOK.into()),
		"rules.js" => (SCRIPT, RULES.into()),
		"form.js" => (SCRIPT, FORM.into()),
		"page.js" => (SCRIPT, SENDING.into()),
		"words.json" => ("application/json", words()),
		_ => return None,
	})
}

/// Why something was refused, as the page reads it.
pub fn refusal(why: &str) -> String {
	json!({ "error": why }).to_string()
}

pub fn out_of_date() -> &'static str {
	tr("This code is out of date. Scan the new one on the base computer.")
}

/// What the page says when the record is saved.
pub fn receipt(arrival: &Arrival) -> String {
	json!({ "new": arrival.new, "problems": arrival.problems }).to_string()
}

/// What the app gets back for a file of records: the receipt, and what the
/// person should know of.
pub fn app_receipt(taken: &PhoneTaken) -> String {
	json!({
		"receipt": taken.receipt.as_ref().map(|bytes| STANDARD.encode(bytes)),
		"notes": taken.notes,
	})
	.to_string()
}

/// The page's texts, in the language of Enter.
fn words() -> String {
	json!({
		"about": tr("Stay on this Wi-Fi and press Send before you close this page. This device keeps no copy."),
		"open_app": tr("Open in EpiInfoSieben Collect"),
		"why_app": tr("The app keeps your records on this phone, also without a network."),
		"get_app": tr("Get the app (needs internet)"),
		"in_browser": tr("Fill in here, without the app"),
		"required": tr("needed"),
		"clear": tr("Clear"),
		"search": tr("Search"),
		"more": tr("There are more. Type a few letters to find yours."),
		"first": tr("First answer “{question}”."),
		"latitude": tr("Latitude"),
		"longitude": tr("Longitude"),
		"no_gps": tr("This page cannot read the GPS. Type the two numbers, such as 19.675 and 97.209."),
		"needed": tr("This needs an answer."),
		"unfinished": tr("This is not a whole answer yet."),
		"geopoint": tr("Type both numbers: latitude from -90 to 90, longitude from -180 to 180."),
		"binary": tr("This picture could not be read. Choose another one."),
		"photo_again": tr("The page was loaded again. Your answers are here, but choose the photo again."),
		"faults": tr("Not sent yet. Answers to look at: {n}"),
		"send": tr("Send"),
		"sending": tr("Sending…"),
		"no_answer": tr("The base did not answer. Your answers are still here. Check the Wi-Fi, ask that the base is receiving, and press Send again. The record will not be there twice."),
		"refused": tr("The base did not take the record: {why}. Your answers are still here."),
		"has_it": tr("The base has it."),
		"first_kept": tr("Your first try had arrived already. What you changed after it is not at the base: tell them."),
		"another": tr("New record"),
		"count": tr("Records sent from this page: {n}"),
		"unreadable": tr("The form could not be read."),
	})
	.to_string()
}
