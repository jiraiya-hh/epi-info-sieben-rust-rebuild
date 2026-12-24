//! "Standard list": a CSV or Excel file with the right names, such as the
//! villages of a district. It only helps the person to correct: the program
//! holds the corrections, so it runs without the list.

use super::{combo, egui, tr};
use epi_analysis::program::tidy::NameList;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default)]
pub struct Standard {
	/// Choose… was pressed: the window shows the system's file window.
	pub browse: bool,
	path: PathBuf,
	parts: Vec<String>,
	part: String,
	heading: epi_ui::heading::HeadingRow,
	/// The heading row `columns` were read with.
	read_from: Option<usize>,
	columns: Vec<(String, Vec<Option<String>>)>,
	column: String,
	/// The column `names` is from.
	asked: String,
	names: Option<NameList>,
	note: String,
}

impl Standard {
	/// `found`: how many words of the text are in a list. The column with the
	/// most is chosen; the person sees it and can choose another.
	pub fn open(&mut self, path: &Path, found: &dyn Fn(&NameList) -> usize) {
		*self = Self { path: path.into(), ..Self::default() };
		match epi_data::parts(path) {
			Ok(parts) => {
				self.part = parts.first().cloned().unwrap_or_default();
				self.parts = parts;
				self.read(found);
			}
			Err(error) => self.note = error.to_string(),
		}
	}

	fn read(&mut self, found: &dyn Fn(&NameList) -> usize) {
		let part = (!self.part.is_empty()).then_some(self.part.as_str());
		self.read_from = self.heading.chosen();
		let data = match self.read_from {
			Some(row) => epi_data::heading::open_from(&self.path, part, row),
			None => epi_data::open(&self.path, part),
		};
		(self.columns, self.note) = match data {
			Ok(data) => {
				let values = |c: &epi_data::Column| {
					(0..c.data.len()).map(|i| c.data.display(i)).collect()
				};
				let columns =
					data.columns.iter().map(|c| (c.name.clone(), values(c)));
				(columns.collect(), String::new())
			}
			Err(error) => (Vec::new(), error.to_string()),
		};
		self.column.clear();
		let mut best = usize::from(self.columns.len() > 1);
		for (name, values) in &self.columns {
			let n = found(&NameList::new(values));
			if n >= best && (n > best || self.column.is_empty()) {
				(best, self.column) = (n, name.clone());
			}
		}
		self.take_names();
	}

	fn take_names(&mut self) {
		self.asked.clone_from(&self.column);
		self.names = self
			.columns
			.iter()
			.find(|(name, _)| *name == self.column)
			.map(|(_, values)| NameList::new(values));
	}

	pub fn names(&self) -> Option<&NameList> {
		self.names.as_ref()
	}

	/// The rows of the window. True when the names are others than before.
	pub fn rows(&mut self, ui: &mut egui::Ui, found: &dyn Fn(&NameList) -> usize) -> bool {
		ui.label(tr("Standard list"));
		let mut changed = false;
		ui.horizontal(|ui| {
			self.browse |= ui.button(tr("Choose…")).clicked();
			let Some(name) = self.path.file_name() else { return };
			ui.label(name.to_string_lossy());
			if ui.button(tr("Remove")).clicked() {
				*self = Self::default();
				changed = true;
			}
		});
		ui.end_row();
		if self.path.as_os_str().is_empty() {
			super::super::variables::hint(
				ui,
				"Optional. A CSV or Excel file with the right names, such as all villages. Names that are not in it come first.",
			);
			return changed;
		}
		if self.parts.len() > 1 {
			let old = self.part.clone();
			ui.label(tr("Form, table or sheet"));
			combo(ui, "standard-part", &mut self.part, &self.parts, false);
			ui.end_row();
			if old != self.part {
				self.read(found);
				changed = true;
			}
		}
		self.heading.rows(ui, &self.path.display().to_string(), &self.part);
		// read again once the row is settled, not at each step of a drag
		let settled = !ui.input(|i| i.pointer.any_down());
		if settled && self.heading.chosen() != self.read_from {
			self.read(found);
			changed = true;
		}
		if !self.note.is_empty() {
			super::super::variables::hint(ui, &self.note);
			return changed;
		}
		ui.label(tr("Column with the names"));
		let names: Vec<String> =
			self.columns.iter().map(|(name, _)| name.clone()).collect();
		combo(ui, "standard-column", &mut self.column, &names, false);
		ui.end_row();
		if self.asked != self.column {
			self.take_names();
			changed = true;
		}
		changed
	}
}
