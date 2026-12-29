//! Many files from the others at once: one list before anything is added,
//! one button to add them all, and the receipts together in one folder.

use super::files::{file_name, read, Press, Step};
use super::{offline_error, with_count};
use crate::phone::file as phone;
use crate::{tr, App};
use eframe::egui;
use epi_data::project::offline::{save_whole, Opened};
use epi_data::project::Project;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Many {
	rows: Vec<Row>,
	added: bool,
}

/// One file. Its records are read again when they are added, so that many
/// files with pictures do not fill the memory.
#[derive(Default)]
struct Row {
	file: PathBuf,
	from: String,
	/// When it was made; a file from a phone does not say.
	made: String,
	new: usize,
	changed: usize,
	conflicts: usize,
	again: usize,
	/// What to know before it is added, or what to look at afterwards.
	notes: Vec<String>,
	/// It cannot be opened, or was not added.
	wrong: bool,
	receipt: Option<Vec<u8>>,
}

fn open(project: &Project, file: &Path) -> Result<Opened, String> {
	let bytes = read(file).map_err(|e| offline_error(&e))?;
	let bytes = bytes.ok_or_else(|| tr("This is not a file with records.").to_string())?;
	project.open_locked_file(&bytes).map_err(|e| offline_error(&e))
}

fn look(project: &Project, file: &Path) -> Result<Row, String> {
	let mut row = Row { file: file.into(), ..Row::default() };
	match open(project, file)? {
		Opened::Records(records) => {
			let seen = project
				.preview_records_file(&records)
				.map_err(|e| offline_error(&e))?;
			row.made = records.made().into();
			row.new = seen.counts.new;
			row.changed = seen.counts.changed;
			row.conflicts = seen.counts.conflicts;
			row.again = seen.counts.already_received;
			row.from = seen.from;
			if seen.first {
				row.notes.push(tr("First file from there").into());
			}
			if seen.older_form {
				row.notes.push(tr("Older form").into());
			}
		}
		Opened::Phone(sent) => {
			let seen = phone::look(project, &sent)?;
			(row.new, row.again) = (seen.new, seen.again);
			row.from = sent.name.clone();
			if seen.first {
				row.notes.push(tr("First file from there").into());
			}
		}
	}
	Ok(row)
}

/// Adds the records of one file. Gives the receipt, and what to look at.
fn take(
	project: &Project,
	path: &Path,
	file: &Path,
) -> Result<(Option<Vec<u8>>, Vec<String>), String> {
	match open(project, file)? {
		Opened::Records(records) => {
			// the files before this one may have changed what it does
			let seen = project
				.preview_records_file(&records)
				.map_err(|e| offline_error(&e))?;
			let receipt = project
				.take_records_file(&records, &seen)
				.map_err(|e| offline_error(&e))?;
			let changed = "The records here changed meanwhile. Please look again.";
			let receipt = receipt.ok_or_else(|| tr(changed).to_string())?;
			Ok((Some(receipt), Vec::new()))
		}
		Opened::Phone(sent) => {
			let taken = phone::take(path, &sent)?;
			Ok((taken.receipt, taken.notes))
		}
	}
}

impl App {
	pub(crate) fn open_received_files(&mut self, files: &[PathBuf]) {
		let base = self.entry.is_some() && self.offline.source.is_none();
		if files.len() < 2 || !base {
			// receipts at a copy: one after the other, until one needs a word
			for file in files {
				self.open_received(file);
				if self.notice.is_some() {
					break;
				}
			}
			return;
		}
		if !self.save_current() {
			return;
		}
		let Some(entry) = &self.entry else { return };
		let read = |file: &PathBuf| {
			look(&entry.project, file).unwrap_or_else(|why| Row {
				file: file.clone(),
				from: file.file_name().unwrap_or_default().to_string_lossy().into(),
				notes: vec![why],
				wrong: true,
				..Row::default()
			})
		};
		let mut rows: Vec<Row> = files.iter().map(read).collect();
		// the oldest first: a later file of the same place has the last word
		rows.sort_by(|a, b| (&a.made, &a.file).cmp(&(&b.made, &b.file)));
		self.offline.file = Some(Step::Many(Many { rows, added: false }));
	}

	pub(super) fn add_many(&mut self, mut many: Many) {
		let path = self.resolved();
		let Some(entry) = &self.entry else { return };
		for row in many.rows.iter_mut().filter(|row| !row.wrong) {
			match take(&entry.project, &path, &row.file) {
				Ok((receipt, notes)) => {
					row.receipt = receipt;
					row.notes.retain(|n| n == tr("Older form"));
					row.notes.extend(notes);
				}
				Err(why) => (row.wrong, row.notes) = (true, vec![why]),
			}
		}
		many.added = true;
		self.offline.file = Some(Step::Many(many));
		self.show_sent_records();
	}

	pub(super) fn ask_receipts_folder(&mut self, ctx: &egui::Context) {
		self.files.pick_folder(
			ctx,
			"receipts",
			tr("Choose a folder for the receipts"),
			epi_ui::files::start_dir(""),
		);
	}

	pub(crate) fn save_receipts(&mut self, folder: &Path) {
		let Some(Step::Many(many)) = &self.offline.file else { return };
		let mut count = 0;
		for row in &many.rows {
			let Some(receipt) = &row.receipt else { continue };
			let to = free_name(folder, &file_name("receipt", &row.from));
			if let Err(why) = save_whole(&to, receipt) {
				self.notice = Some(offline_error(&why));
				return;
			}
			count += 1;
		}
		self.offline.file = None;
		let text = "Receipts saved: {count}. The name of each file says where to send it.";
		self.notice = Some(with_count(text, count));
	}
}

/// Two files of one place give two receipts: "receipt-North_…_2.sieben".
fn free_name(folder: &Path, name: &str) -> PathBuf {
	let mut to = folder.join(name);
	let mut number = 1;
	while to.exists() {
		number += 1;
		let name = name.trim_end_matches(".sieben");
		to = folder.join(format!("{name}_{number}.sieben"));
	}
	to
}

pub(super) fn many_ui(ui: &mut egui::Ui, many: &Many) -> Press {
	let title =
		if many.added { "The records are in this project" } else { "Files with records" };
	ui.heading(tr(title));
	ui.add_space(8.0);
	egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| table(ui, many));
	ui.add_space(8.0);
	if many.added {
		ui.label(tr("Last step: save the receipts, and send each one back to its place."));
	}
	ui.add_space(8.0);
	let mut press = Press::Nothing;
	ui.horizontal(|ui| {
		let (go, stop, some) = if many.added {
			let some = many.rows.iter().any(|row| row.receipt.is_some());
			("Save all receipts…", "Without receipts", some)
		} else {
			("Add all to this project", "Cancel", many.rows.iter().any(|r| !r.wrong))
		};
		if ui.add_enabled(some, egui::Button::new(tr(go))).clicked() {
			press = if many.added { Press::SaveAll } else { Press::Add };
		}
		if ui.button(tr(stop)).clicked() {
			press = Press::Close;
		}
	});
	press
}

fn table(ui: &mut egui::Ui, many: &Many) {
	egui::Grid::new("files-with-records")
		.num_columns(6)
		.striped(true)
		.spacing([16.0, 8.0])
		.show(ui, |ui| {
			for title in
				["From", "New", "Changed", "You decide", "Here already", "Note"]
			{
				ui.strong(tr(title));
			}
			ui.end_row();
			for row in &many.rows {
				ui.label(&row.from);
				for count in [row.new, row.changed, row.conflicts, row.again] {
					let text = if row.wrong {
						"–".into()
					} else {
						count.to_string()
					};
					ui.label(text);
				}
				let notes = egui::RichText::new(row.notes.join("\n"));
				let color = ui.visuals().error_fg_color;
				ui.label(if row.wrong { notes.color(color) } else { notes });
				ui.end_row();
			}
		});
}

#[cfg(test)]
mod tests {
	use super::*;
	use epi_data::project::{FieldDef, FieldType};

	/// Three places send at once, one of them twice, and one file is bad.
	#[test]
	fn many_files_are_added_together() {
		let dir = tempfile::tempdir().unwrap();
		let at = |name: &str| dir.path().join(name);
		let mut project = Project::create(&at("base.db"), "Base").unwrap();
		let page = project.add_form("Cases").unwrap().pages[0].page_id;
		let age = FieldDef::new("Age", "Age", FieldType::Text);
		project.add_field("Cases", page, &age).unwrap();
		drop(project);
		let mut base = App::new(Some(at("base.db").display().to_string()), None, None);
		let mut files = vec![at("bad.sieben")];
		std::fs::write(&files[0], "nonsense").unwrap();
		for place in ["North", "South"] {
			let copy = at(&format!("{place}.db"));
			base.save_form_file(&copy);
			let mut other = App::new(None, None, None);
			other.open_received(&copy);
			other.name_clinic(place.into());
			for (n, age) in ["41", "42"].into_iter().enumerate() {
				let entry = other.entry.as_mut().unwrap();
				entry.buf[0] = age.into();
				entry.save().unwrap();
				let file = at(&format!("{place}{n}.sieben"));
				entry.project.make_records_file(&file).unwrap().unwrap();
				files.push(file);
			}
		}
		base.notice = None;
		assert!(!base.has_places(), "no Map button for a form without places");
		base.open_received_files(&files);
		let Some(Step::Many(many)) = base.offline.file.take() else { panic!() };
		assert_eq!(many.rows.iter().filter(|r| r.wrong).count(), 1);
		base.add_many(many);
		let entry = base.entry.as_ref().unwrap();
		assert_eq!(entry.records.len(), 2, "{:?}", base.notice);
		// an older file that comes late is refused: the newer one holds it all
		let late = look(&entry.project, &at("North0.sieben"));
		assert!(late.is_err_and(|why| why.contains("older file")));

		std::fs::create_dir(at("out")).unwrap();
		base.save_receipts(&at("out"));
		assert!(base.offline.file.is_none());
		assert_eq!(std::fs::read_dir(at("out")).unwrap().count(), 4);
	}
}
