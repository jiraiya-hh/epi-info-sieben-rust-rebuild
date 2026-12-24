//! "Headings are in row", for the dialogs of Analysis and the Dashboard bar:
//! finds the likely row in the background, shows its names, and lets the
//! person change it.

use crate::lang::tr;
use eframe::egui;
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
	/// The row is being dragged to another number (Dashboard).
	dragging: bool,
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

	pub fn set(&mut self, top: Option<Top>) {
		self.coming = None;
		self.row = top.as_ref().map_or(0, |t| t.likely);
		self.top = top;
	}

	/// The row to say in READ, unless READ looks there anyway.
	pub fn chosen(&self) -> Option<usize> {
		self.top.as_ref().filter(|t| t.first != self.row).map(|_| self.row)
	}

	/// ` HEADER=13`, or nothing when the headings are where READ looks anyway.
	pub fn option(&self) -> Result<String, String> {
		if self.coming.is_some() {
			return Err(tr("wait, looking for the headings").into());
		}
		Ok(self.chosen().map_or_else(String::new, |row| format!(" HEADER={row}")))
	}

	pub fn rows(&mut self, ui: &mut egui::Ui, path: &str, part: &str) {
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
		let shown = names_in(top, self.row);
		ui.label("");
		ui.add(egui::Label::new(egui::RichText::new(shown).weak()).truncate());
		ui.end_row();
	}
	/// The row on one line of a bar, for data that are already open:
	/// `heading` is the row in use. Shown only when there is something to
	/// decide, and nothing changes until the person does. True when `heading`
	/// changed.
	pub fn bar(
		&mut self,
		ui: &mut egui::Ui,
		(path, part): (&str, &str),
		heading: &mut Option<usize>,
	) -> bool {
		self.look(ui.ctx(), path, part);
		self.take_answer();
		let Some(top) = &self.top else { return false };
		if heading.is_none() && top.likely == top.first && !self.dragging {
			return false;
		}
		if !self.dragging {
			self.row = heading.unwrap_or(top.first);
		}
		ui.label(tr("Headings are in row"));
		let response = ui
			.add(egui::DragValue::new(&mut self.row)
				.range(top.first..=9_999)
				.clamp_existing_to_range(false)
				.update_while_editing(false))
			.on_hover_text(names_in(top, self.row));
		self.dragging = response.dragged();
		// the data are read again once, when the number is settled
		let mut chosen = response.drag_stopped() || (response.changed() && !self.dragging);
		if heading.is_none() && !self.dragging && !chosen {
			let offer = tr("Use row {n}").replace("{n}", &top.likely.to_string());
			if ui.button(offer).on_hover_text(names_in(top, top.likely)).clicked() {
				self.row = top.likely;
				chosen = true;
			}
		}
		let before = *heading;
		if chosen {
			*heading = self.chosen();
		}
		*heading != before
	}
}

/// The names in a row, for the person to check.
fn names_in(top: &Top, row: usize) -> String {
	let names = top.names(row);
	if names.is_empty() {
		return tr("This row is empty.").to_string();
	}
	names.iter().take(8).cloned().collect::<Vec<_>>().join(", ")
		+ if names.len() > 8 { ", …" } else { "" }
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Opening data never changes the row; the box is there only when the
	/// headings seem to be lower down, or a row was chosen.
	#[test]
	fn the_bar_offers_and_does_not_decide() {
		for (likely, saved, shown) in
			[(1, None, false), (5, None, true), (1, Some(3), true), (5, Some(3), true)]
		{
			let ctx = egui::Context::default();
			let mut row = HeadingRow {
				asked: ("a.csv".into(), String::new()),
				..Default::default()
			};
			row.set(Some(Top { rows: Vec::new(), first: 1, likely }));
			let (mut heading, mut drawn) = (saved, false);
			let mut out = ctx.run_ui(Default::default(), |ui| {
				let start = ui.next_widget_position();
				assert!(!row.bar(ui, ("a.csv", ""), &mut heading));
				drawn = ui.next_widget_position() != start;
			});
			out.textures_delta.clear();
			assert_eq!((heading, drawn), (saved, shown), "likely {likely}");
		}
	}
}
