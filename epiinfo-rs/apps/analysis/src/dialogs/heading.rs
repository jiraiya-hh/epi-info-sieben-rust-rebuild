//! "Headings are in row" of the Read dialog: finds the likely row in the
//! background, shows its names, and lets the person change it.

use super::{egui, tr};
use epi_data::heading::{self, Top};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Default)]
pub struct HeadingRow {
	/// The file and sheet looked at.
	asked: (String, String),
	/// The answer on its way, while the file is being looked at.
	coming: Option<Arc<Mutex<Receiver<Option<Top>>>>>,
	top: Option<Top>,
	/// The row chosen, as the spreadsheet numbers it.
	row: usize,
}

impl HeadingRow {
	/// Look at the file if it is another one than before.
	fn look(&mut self, ctx: &egui::Context, path: &str, part: &str) {
		if (self.asked.0.as_str(), self.asked.1.as_str()) == (path, part) {
			return;
		}
		*self = Self { asked: (path.into(), part.into()), ..Self::default() };
		let here = std::env::current_dir().unwrap_or_default();
		let file = epi_data::resolve(&here, path);
		if !heading::has_rows(&file) || !file.is_file() {
			return;
		}
		let (tx, rx) = channel();
		let (part, wake) = (part.to_owned(), ctx.clone());
		std::thread::spawn(move || {
			// a file that cannot be read says why when READ runs
			let sheet = (!part.is_empty()).then_some(part.as_str());
			let _ = tx.send(heading::top(&file, sheet).ok().flatten());
			wake.request_repaint();
		});
		self.coming = Some(Arc::new(Mutex::new(rx)));
	}

	fn take_answer(&mut self) {
		let Some(coming) = &self.coming else { return };
		let answer = match coming.lock() {
			Ok(rx) => rx.try_recv(),
			Err(_) => return,
		};
		match answer {
			Ok(top) => self.set(top),
			Err(std::sync::mpsc::TryRecvError::Empty) => {}
			Err(std::sync::mpsc::TryRecvError::Disconnected) => self.set(None),
		}
	}

	pub(super) fn set(&mut self, top: Option<Top>) {
		self.coming = None;
		self.row = top.as_ref().map_or(0, |t| t.likely);
		self.top = top;
	}

	/// The row to say in READ, unless READ looks there anyway.
	pub fn chosen(&self) -> Option<usize> {
		self.top.as_ref().filter(|t| t.first != self.row).map(|_| self.row)
	}

	/// ` HEADER=13`, or nothing when the headings are where READ looks anyway.
	pub(super) fn option(&self) -> Result<String, String> {
		if self.coming.is_some() {
			return Err(tr("wait, looking for the headings").into());
		}
		Ok(self.chosen().map_or_else(String::new, |row| format!(" HEADER={row}")))
	}

	pub(super) fn rows(&mut self, ui: &mut egui::Ui, path: &str, part: &str) {
		self.look(ui.ctx(), path, part);
		self.take_answer();
		let Some(top) = &self.top else { return };
		ui.label(tr("Headings are in row"));
		ui.horizontal(|ui| {
			ui.add(egui::DragValue::new(&mut self.row).range(top.first..=9_999));
			if self.row != top.first {
				ui.weak(tr("The rows above it are left out."));
			}
		});
		ui.end_row();
		let names = top.names(self.row);
		let shown = if names.is_empty() {
			tr("This row is empty.").to_string()
		} else {
			names.iter().take(8).cloned().collect::<Vec<_>>().join(", ")
				+ if names.len() > 8 { ", …" } else { "" }
		};
		ui.label("");
		ui.add(egui::Label::new(egui::RichText::new(shown).weak()).truncate());
		ui.end_row();
	}
}
