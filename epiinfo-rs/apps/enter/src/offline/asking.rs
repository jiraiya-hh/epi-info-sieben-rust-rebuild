//! Sending with a key: the base's Enter is asked, beside the thread that
//! draws. A window in front keeps the records as they are meanwhile.

use super::{Next, Offline};
use crate::computers::key::Invitation;
use crate::computers::line::Line;
use crate::phone::far::Reach;
use crate::{record_import, tr, App};
use eframe::egui;
use epi_data::project::offline::{SendCounts, SendOutcome, SendPreview};
use epi_data::project::Project;
use epi_data::DataError;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;

/// What the base said to each question.
pub(super) enum Told {
	Preview(Result<SendOutcome<SendPreview>, DataError>),
	Sent(Result<SendOutcome<SendCounts>, DataError>),
	Updated(Result<SendOutcome<bool>, DataError>),
}

/// One question on its way, and the backup made before it.
pub(super) struct Asked {
	told: Receiver<Told>,
	backup: PathBuf,
}

enum Ask {
	Preview,
	Send(SendPreview),
	Update,
}

impl Offline {
	/// The key, when this copy came from a base by one.
	pub(super) fn key(&self) -> Option<Invitation> {
		self.line_words.as_deref().and_then(Invitation::read)
	}
}

impl App {
	pub(super) fn ask_base(&mut self, next: Next) {
		match next {
			Next::Preview => self.start_asking(Ask::Preview, Reach::Internet),
			Next::Update => self.start_asking(Ask::Update, Reach::Internet),
		}
	}

	pub(super) fn send_by_key(&mut self, preview: SendPreview) {
		self.start_asking(Ask::Send(preview), Reach::Internet);
	}

	fn start_asking(&mut self, ask: Ask, reach: Reach) {
		let Some(key) = self.offline.key() else { return };
		let name = match ask {
			Ask::Update => "before-form-update",
			_ => "before-send",
		};
		let backup = record_import::backup_path(&self.backup_dir(), &self.dated_name(name));
		let (file, to) = (self.resolved(), backup.clone());
		let (tell, told) = channel();
		std::thread::spawn(move || {
			// nobody listens when the program was closed meanwhile
			tell.send(work(ask, &file, &key, reach, &to)).unwrap_or_default();
		});
		self.offline.unreachable = false;
		self.offline.message.clear();
		self.offline.asked = Some(Asked { told, backup });
	}

	/// Shown while the base is asked; then what it said.
	pub(super) fn asking_window(&mut self, ctx: &egui::Context) {
		let Some(asked) = &self.offline.asked else { return };
		let told = match asked.told.try_recv() {
			Ok(told) => told,
			Err(TryRecvError::Empty) => {
				ctx.request_repaint_after(Duration::from_millis(200));
				egui::Modal::new(egui::Id::unique("asking-the-base")).show(
					ctx,
					|ui| {
						ui.horizontal(|ui| {
							ui.spinner();
							ui.label(tr("Working with the base…"));
						});
					},
				);
				return;
			}
			Err(TryRecvError::Disconnected) => {
				Told::Preview(Err(DataError::ServerNotReachable))
			}
		};
		self.base_told(told);
	}

	fn base_told(&mut self, told: Told) {
		let Some(asked) = self.offline.asked.take() else { return };
		if asked.backup.is_file() {
			self.backup_age = Some(Some(0));
		}
		match told {
			Told::Preview(result) => self.show_preview(result),
			Told::Sent(result) => {
				let result = self.after_sending(result);
				self.show_sent(result);
			}
			Told::Updated(result) => {
				let result = self.after_update(result);
				self.show_updated(result);
			}
		}
	}

	/// The two clicks, preview and send, waiting for each answer.
	#[cfg(test)]
	pub(crate) fn send_by_key_for_test(&mut self, reach: Reach) {
		self.start_asking(Ask::Preview, reach);
		self.wait_for_test();
		let Some(super::Dialog::Preview(preview)) = self.offline.dialog.take() else {
			panic!("no preview: {}", self.offline.message)
		};
		self.start_asking(Ask::Send(preview), reach);
		self.wait_for_test();
		assert_eq!(self.offline.counts.pending, 0, "{}", self.offline.message);
	}

	#[cfg(test)]
	fn wait_for_test(&mut self) {
		let told = self.offline.asked.as_ref().unwrap().told.recv().unwrap();
		self.base_told(told);
	}
}

/// Find the base and ask it, with a connection to the file of its own.
fn work(ask: Ask, file: &Path, key: &Invitation, reach: Reach, backup: &Path) -> Told {
	let ready = Project::open(file).and_then(|copy| Ok((copy, Line::open(key, reach)?)));
	let (copy, line) = match ready {
		Ok(ready) => ready,
		Err(why) => return failed(&ask, why),
	};
	let asking = |question: &[u8]| line.ask(question);
	match ask {
		Ask::Preview => Told::Preview(copy.preview_by_asking(&asking)),
		Ask::Send(preview) => Told::Sent(copy.send_by_asking(&preview, &asking, backup)),
		Ask::Update => Told::Updated(copy.update_by_asking(&asking, backup)),
	}
}

fn failed(ask: &Ask, why: DataError) -> Told {
	fn as_outcome<T>(why: DataError) -> Result<SendOutcome<T>, DataError> {
		match why {
			DataError::ServerNotReachable => Ok(SendOutcome::NotReachable),
			why => Err(why),
		}
	}
	match ask {
		Ask::Preview => Told::Preview(as_outcome(why)),
		Ask::Send(_) => Told::Sent(as_outcome(why)),
		Ask::Update => Told::Updated(as_outcome(why)),
	}
}
