//! Tells the person when a new version is out. It asks first, looks at most
//! once a day, says nothing when there is no internet, and changes nothing:
//! downloading and installing stay with the person.

use eframe::egui;
use epi_ui::lang::tr;
use epi_ui::settings::{self, Defaults};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LATEST: &str =
	"https://api.github.com/repos/jiraiya-hh/epi-info-sieben-rust-rebuild/releases/latest";
const DOWNLOAD: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/latest");
const THIS: &str = env!("CARGO_PKG_VERSION");
const DAY: u64 = 24 * 60 * 60;

type Version = [u32; 3];

/// The line above the footer of the start window.
#[derive(Default)]
pub enum News {
	#[default]
	Nothing,
	/// May it look for new versions?
	Ask,
	Looking(Receiver<Option<Version>>),
	Out(Version),
}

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

fn shown([a, b, c]: Version) -> String {
	format!("{a}.{b}.{c}")
}

fn newer(latest: Version) -> Option<Version> {
	version(THIS).filter(|this| latest > *this).map(|_| latest)
}

/// The latest published version. GitHub is told the program's name, nothing
/// about the person, the computer or the data.
fn look() -> Result<Version, String> {
	let answer = ureq::get(LATEST)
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
	latest_in(&text)
}

fn latest_in(answer: &str) -> Result<Version, String> {
	let release: serde_json::Value = serde_json::from_str(answer).map_err(|e| e.to_string())?;
	release["tag_name"].as_str().and_then(version).ok_or_else(|| "no version in it".into())
}

fn seen_file() -> Option<PathBuf> {
	settings::dir().map(|dir| dir.join("latest-version.txt"))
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
		let now = SystemTime::now()
			.duration_since(UNIX_EPOCH)
			.map_or(0, |time| time.as_secs());
		if let Some(seen) = Seen::read(&file).filter(|seen| seen.is_fresh(now)) {
			return newer(seen.latest).map_or(News::Nothing, News::Out);
		}
		let (tx, rx) = channel();
		let ctx = ctx.clone();
		std::thread::spawn(move || {
			let found = look();
			if let Ok(latest) = found {
				Seen { at: now, latest }.keep(&file);
			}
			// fails only when the window was closed meanwhile
			tx.send(found.ok().and_then(newer)).ok();
			ctx.request_repaint();
		});
		News::Looking(rx)
	}

	/// Take in the answer when it has come.
	fn update(&mut self) {
		let News::Looking(rx) = self else { return };
		*self = match rx.try_recv() {
			Err(TryRecvError::Empty) => return,
			Ok(Some(latest)) => News::Out(latest),
			Ok(None) | Err(TryRecvError::Disconnected) => News::Nothing,
		};
	}

	pub fn is_shown(&self) -> bool {
		matches!(self, News::Ask | News::Out(_))
	}

	/// The line, when there is something to say. Returns what went wrong.
	pub fn bar(&mut self, ui: &mut egui::Ui, frame: egui::Frame) -> Option<String> {
		self.update();
		if !self.is_shown() {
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
		if let News::Out(latest) = *self {
			let text = tr("Version {new} is out. You have {this}.");
			ui.label(text.replace("{new}", &shown(latest)).replace("{this}", THIS));
			if ui.button(tr("See what is new")).on_hover_text(DOWNLOAD).clicked() {
				ui.ctx().open_url(egui::OpenUrl::new_tab(DOWNLOAD));
			}
			if ui.button(tr("Later")).clicked() {
				*self = News::Nothing;
			}
			return None;
		}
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
		tx.send(None).unwrap();
		news.update();
		assert!(matches!(news, News::Nothing));
	}
}
