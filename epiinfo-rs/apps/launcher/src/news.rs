//! Tells the person when a new version is out. It asks first, looks at most
//! once a day and says nothing when there is no internet. "Check for updates"
//! looks at once and always answers. A new version is put in place only when
//! the person clicks Update now.

use crate::renew;
use eframe::egui;
use epi_ui::lang::tr;
use epi_ui::settings::{self, Defaults};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const RELEASES: &str =
	"https://api.github.com/repos/jiraiya-hh/epi-info-sieben-rust-rebuild/releases/";
const DOWNLOAD: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");
const THIS: &str = env!("CARGO_PKG_VERSION");
const DAY: u64 = 24 * 60 * 60;

pub type Version = [u32; 3];

/// The line above the footer of the start window.
#[derive(Default)]
pub enum News {
	#[default]
	Nothing,
	/// May it look for new versions?
	Ask,
	/// The look of the day; no answer is no news.
	Looking(Receiver<Found>),
	/// The person clicked and waits for an answer.
	Checking(Receiver<Found>),
	Newest,
	NoAnswer,
	Out(Version),
	Renewing(Version, Arc<AtomicU64>, Receiver<Result<(), String>>),
	Renewed(Version),
	NotRenewed(String),
}

type Found = Result<Version, String>;

/// What the last look found, so that one a day is enough.
#[derive(Debug, PartialEq)]
struct Seen {
	at: u64,
	latest: Version,
}

impl Seen {
	fn read(file: &Path) -> Option<Seen> {
		let text = std::fs::read_to_string(file).ok()?;
		let (at, latest) = text.trim().split_once(' ')?;
		Some(Seen { at: at.parse().ok()?, latest: version(latest)? })
	}

	fn keep(&self, file: &Path) {
		let text = format!("{} {}", self.at, shown(self.latest));
		let kept = epi_data::files::write_file(file, text);
		epi_data::files::report("remember the last look for a new version", kept);
	}

	/// A look from the future comes from a clock that was wrong.
	fn is_fresh(&self, now: u64) -> bool {
		now.checked_sub(self.at).is_some_and(|age| age < DAY)
	}
}

/// `v0.6.1` or `0.6.1`; anything else, such as a test version, is not offered.
fn version(text: &str) -> Option<Version> {
	let parts = text.strip_prefix('v').unwrap_or(text).split('.');
	let numbers: Vec<u32> = parts.map(|p| p.parse().ok()).collect::<Option<_>>()?;
	numbers.try_into().ok()
}

pub fn shown([a, b, c]: Version) -> String {
	format!("{a}.{b}.{c}")
}

fn newer(latest: Version) -> Option<Version> {
	version(THIS).filter(|this| latest > *this).map(|_| latest)
}

fn look() -> Found {
	latest_in(&answer_of("latest")?)
}

/// What GitHub says about a release. It is told the program's name, nothing
/// about the person, the computer or the data.
pub fn answer_of(release: &str) -> Result<String, String> {
	let answer = ureq::get(&format!("{RELEASES}{release}"))
		.set("User-Agent", "EpiInfoSieben")
		.timeout(Duration::from_secs(15))
		.call()
		.map_err(|e| e.to_string())?;
	let mut text = String::new();
	std::io::Read::read_to_string(
		&mut std::io::Read::take(answer.into_reader(), 2_000_000),
		&mut text,
	)
	.map_err(|e| e.to_string())?;
	Ok(text)
}

fn latest_in(answer: &str) -> Result<Version, String> {
	let release: serde_json::Value = serde_json::from_str(answer).map_err(|e| e.to_string())?;
	release["tag_name"].as_str().and_then(version).ok_or_else(|| "no version in it".into())
}

fn seen_file() -> Option<PathBuf> {
	settings::dir().map(|dir| dir.join("latest-version.txt"))
}

fn now() -> u64 {
	SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

/// As high as a button, so the words are level with the buttons.
fn row_height(ui: &egui::Ui) -> f32 {
	ui.text_style_height(&egui::TextStyle::Button) + 2.0 * ui.spacing().button_padding.y
}

impl News {
	/// At the start: ask, look, or stay quiet, as the person chose.
	pub fn start(ctx: &egui::Context) -> News {
		match (Defaults::load().tell_new_version, seen_file()) {
			(None, Some(_)) => News::Ask,
			(Some(true), Some(file)) => News::find(ctx, file),
			_ => News::Nothing,
		}
	}

	fn find(ctx: &egui::Context, file: PathBuf) -> News {
		let now = now();
		if let Some(seen) = Seen::read(&file).filter(|seen| seen.is_fresh(now)) {
			return newer(seen.latest).map_or(News::Nothing, News::Out);
		}
		News::Looking(News::ask(ctx, Some(file), now))
	}

	/// The person clicked "Check for updates".
	pub fn check(ctx: &egui::Context) -> News {
		ctx.request_repaint();
		News::Checking(News::ask(ctx, seen_file(), now()))
	}

	fn ask(ctx: &egui::Context, file: Option<PathBuf>, now: u64) -> Receiver<Found> {
		let (tx, rx) = channel();
		let ctx = ctx.clone();
		std::thread::spawn(move || {
			let found = look();
			if let (Ok(latest), Some(file)) = (&found, file) {
				Seen { at: now, latest: *latest }.keep(&file);
			}
			// fails only when the window was closed meanwhile
			tx.send(found).ok();
			ctx.request_repaint();
		});
		rx
	}

	fn renew(ctx: &egui::Context, version: Version) -> News {
		let (tx, rx) = channel();
		let percent = Arc::new(AtomicU64::new(0));
		let (again, ctx, told) = (ctx, ctx.clone(), percent.clone());
		std::thread::spawn(move || {
			tx.send(renew::renew(version, &told)).ok();
			ctx.request_repaint();
		});
		again.request_repaint(); // the line was drawn before the click counted
		News::Renewing(version, percent, rx)
	}

	/// Take in the answer when it has come.
	fn update(&mut self) {
		*self = match self {
			News::Looking(rx) => match rx.try_recv() {
				Err(TryRecvError::Empty) => return,
				Ok(Ok(latest)) => newer(latest).map_or(News::Nothing, News::Out),
				Ok(Err(_)) | Err(TryRecvError::Disconnected) => News::Nothing,
			},
			News::Checking(rx) => match rx.try_recv() {
				Err(TryRecvError::Empty) => return,
				Ok(Ok(latest)) => newer(latest).map_or(News::Newest, News::Out),
				Ok(Err(_)) | Err(TryRecvError::Disconnected) => News::NoAnswer,
			},
			News::Renewing(version, _, rx) => match rx.try_recv() {
				Err(TryRecvError::Empty) => return,
				Ok(Ok(())) => News::Renewed(*version),
				Ok(Err(why)) => News::NotRenewed(why),
				Err(TryRecvError::Disconnected) => {
					News::NotRenewed("it stopped".into())
				}
			},
			_ => return,
		};
	}

	/// In About and Options: the button, or what came of the click.
	pub fn check_ui(&mut self, ui: &mut egui::Ui) {
		self.update();
		ui.horizontal_wrapped(|ui| {
			if !matches!(self, News::Nothing | News::Looking(_) | News::Ask | News::Newest) {
				self.line(ui);
				return;
			}
			if ui.button(tr("Check for updates"))
				.on_hover_text(tr("Asks GitHub, where Sieben is published. Nothing is installed before you say so."))
				.clicked()
			{
				*self = News::check(ui.ctx());
			} else if matches!(self, News::Newest) {
				let text = tr("You have the newest version, {this}.");
				ui.label(text.replace("{this}", THIS));
			}
		});
	}

	pub fn is_shown(&self) -> bool {
		!matches!(self, News::Nothing | News::Looking(_))
	}

	/// The line, when there is something to say and About or Options does not
	/// say it already. Returns what went wrong.
	pub fn bar(&mut self, ui: &mut egui::Ui, frame: egui::Frame) -> Option<String> {
		self.update();
		if !self.is_shown() || epi_ui::options::windows_open(ui.ctx()) {
			return None;
		}
		egui::Panel::bottom("news")
			.frame(frame)
			.show_separator_line(false)
			.show(ui, |ui| {
				ui.spacing_mut().interact_size.y = row_height(ui);
				ui.horizontal_wrapped(|ui| self.line(ui)).inner
			})
			.inner
	}

	fn line(&mut self, ui: &mut egui::Ui) -> Option<String> {
		match self {
			News::Nothing | News::Looking(_) => {}
			News::Ask => return self.ask_line(ui),
			News::Checking(_) => {
				ui.spinner();
				ui.label(tr("Looking for a new version…"));
			}
			News::Newest => {
				let text = tr("You have the newest version, {this}.");
				self.closing_line(ui, &text.replace("{this}", THIS));
			}
			News::NoAnswer => {
				let text = tr("No answer. Does this computer have internet?");
				self.closing_line(ui, text);
			}
			News::Out(latest) => {
				let latest = *latest;
				self.out_line(ui, latest);
			}
			News::Renewing(version, percent, _) => {
				let done = percent.load(Ordering::Relaxed).to_string();
				let text = tr(
					"Loading version {new}: {done} %. You can go on working.",
				);
				ui.spinner();
				ui.label(text
					.replace("{new}", &shown(*version))
					.replace("{done}", &done));
			}
			News::Renewed(version) => {
				let text = tr("Version {new} is installed. Close all windows of Epi Info Sieben and open it again.");
				ui.label(text.replace("{new}", &shown(*version)));
			}
			News::NotRenewed(why) => {
				let text = tr(
					"The update did not work: {why}. You can load it by hand.",
				);
				ui.label(text.replace("{why}", why));
				if page_button(ui) || ui.button(tr("Close")).clicked() {
					*self = News::Nothing;
				}
			}
		}
		None
	}

	fn closing_line(&mut self, ui: &mut egui::Ui, text: &str) {
		ui.label(text);
		if ui.button(tr("OK")).clicked() {
			*self = News::Nothing;
		}
	}

	fn out_line(&mut self, ui: &mut egui::Ui, latest: Version) {
		let text = tr("Version {new} is out. You have {this}.");
		ui.label(text.replace("{new}", &shown(latest)).replace("{this}", THIS));
		if renew::possible() && ui.button(tr("Update now")).clicked() {
			*self = News::renew(ui.ctx(), latest);
		}
		page_button(ui);
		if ui.button(tr("Later")).clicked() {
			*self = News::Nothing;
		}
	}

	/// May it look once a day?
	fn ask_line(&mut self, ui: &mut egui::Ui) -> Option<String> {
		ui.label(tr("Tell you when a new version is out?")).on_hover_text(tr("It asks GitHub once a day, where Sieben is published. Like any website, GitHub sees your internet address. You can change this in Options."));
		let yes = ui.button(tr("Yes")).clicked();
		let no = ui.button(tr("No")).clicked();
		ui.label(egui::RichText::new(tr("Sends nothing about you or your data.")).weak());
		if !yes && !no {
			return None;
		}
		*self = News::Nothing;
		let choice = Defaults { tell_new_version: Some(yes), ..Defaults::load() };
		if let Err(err) = choice.save() {
			return Some(format!("Could not save your choice: {err}"));
		}
		if let Some(file) = seen_file().filter(|_| yes) {
			*self = News::find(ui.ctx(), file);
		}
		None
	}
}

/// The page of the new version, with what is new and the files to download.
fn page_button(ui: &mut egui::Ui) -> bool {
	let clicked = ui.button(tr("See what is new")).on_hover_text(DOWNLOAD).clicked();
	if clicked {
		ui.ctx().open_url(egui::OpenUrl::new_tab(DOWNLOAD));
	}
	clicked
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_a_plain_version_is_taken_from_the_answer() {
		assert_eq!(latest_in(r#"{"tag_name":"v0.10.2","body":"x"}"#), Ok([0, 10, 2]));
		for answer in [
			r#"{"tag_name":"v0.7.0-test"}"#,
			r#"{"tag_name":"0.7"}"#,
			r#"{"message":"rate limit"}"#,
			"<html>log in to this network</html>",
			"",
		] {
			assert!(latest_in(answer).is_err(), "{answer}");
		}
	}

	#[test]
	fn only_a_later_version_is_news() {
		let this = version(THIS).unwrap();
		let [a, b, c] = this;
		assert_eq!(newer(this), None);
		assert_eq!(newer([a, b, c + 1]), Some([a, b, c + 1]));
		assert_eq!(newer([0, 0, 99]), None);
		assert!(version("0.10.0") > version("0.9.9"));
	}

	#[test]
	fn one_look_a_day_and_a_wrong_clock_does_not_stop_it() {
		let dir = tempfile::tempdir().unwrap();
		let file = dir.path().join("latest-version.txt");
		assert_eq!(Seen::read(&file), None);
		let seen = Seen { at: 1_000_000, latest: [0, 6, 1] };
		seen.keep(&file);
		assert_eq!(Seen::read(&file).as_ref(), Some(&seen));
		assert!(seen.is_fresh(1_000_000 + DAY - 1));
		assert!(!seen.is_fresh(1_000_000 + DAY));
		assert!(!seen.is_fresh(5), "the clock was ahead at the last look");
		std::fs::write(&file, "torn").unwrap();
		assert_eq!(Seen::read(&file), None);
	}

	#[test]
	fn no_answer_is_no_news() {
		let (tx, rx) = channel();
		let mut news = News::Looking(rx);
		news.update();
		assert!(matches!(news, News::Looking(_)));
		tx.send(Err("no internet".into())).unwrap();
		news.update();
		assert!(matches!(news, News::Nothing));
	}

	#[test]
	fn a_click_always_gets_an_answer() {
		let answer = |found: Found| {
			let (tx, rx) = channel();
			tx.send(found).unwrap();
			let mut news = News::Checking(rx);
			news.update();
			news
		};
		assert!(matches!(answer(Err("no internet".into())), News::NoAnswer));
		assert!(matches!(answer(Ok(version(THIS).unwrap())), News::Newest));
		assert!(matches!(answer(Ok([99, 0, 0])), News::Out([99, 0, 0])));
	}
}
