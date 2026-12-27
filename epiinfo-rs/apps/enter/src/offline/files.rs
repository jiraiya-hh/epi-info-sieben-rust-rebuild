//! Far away: the records travel in files, by any way people have. The base
//! gives a form file, the others send locked files with their records, and
//! the base answers with a receipt.

use super::{offline_error, with_count};
use crate::phone::file::{self as phone, PhoneLook};
use crate::{record_import, tr, App};
use eframe::egui;
use epi_data::project::offline::{save_whole, FilePreview, Opened, RecordsFile};
use epi_data::DataError;
use epi_phone::locked::is_locked_file;
use epi_phone::packet::{FormFile, PhoneFile};
use std::path::{Path, PathBuf};

/// The largest file that is read.
const LIMIT: u64 = 200 * 1024 * 1024;

/// Where the window about a file is.
pub(super) enum Step {
	/// The other computer has made its file.
	Made { file: PathBuf, count: usize },
	/// The base looks at a file before it takes it in.
	Look { records: Box<RecordsFile>, preview: FilePreview, again: bool },
	/// The same for a file from a phone.
	Phone { file: Box<PhoneFile>, look: PhoneLook },
	/// It has the records, and the sender does not know it yet.
	Receipt(Receipt),
}

pub(super) struct Receipt {
	from: String,
	older_form: bool,
	bytes: Vec<u8>,
	/// Records to look at, and those that could not be taken.
	notes: Vec<String>,
}

enum Press {
	Nothing,
	Close,
	Add,
	Save,
	Folder(PathBuf),
}

impl App {
	/// One item for all that comes from another computer: the file itself
	/// says what it is.
	pub(crate) fn received_item(&mut self, ui: &mut egui::Ui) {
		if ui.button(tr("Open a received file…"))
			.on_hover_text(tr("A form file, a file with records, or a receipt from another computer"))
			.clicked()
		{
			ui.close();
			self.ask_received(ui.ctx());
		}
	}

	pub(crate) fn ask_received(&mut self, ctx: &egui::Context) {
		self.files.show(
			ctx,
			"received",
			tr("Open a received file"),
			epi_ui::files::start_dir(""),
			epi_ui::files::RECEIVED,
			None,
		);
	}

	/// At the other computer, beside the count of records.
	pub(super) fn file_items(&mut self, ui: &mut egui::Ui, some: bool) {
		if ui.add_enabled(some, egui::Button::new(tr("Make a file for the base…")))
			.on_hover_text(tr("For a base that is far away: you send the file by email, messenger or USB stick"))
			.clicked()
		{
			self.ask_records_file(ui.ctx());
		}
		self.received_item(ui);
	}

	fn ask_records_file(&mut self, ctx: &egui::Context) {
		if self.ask_clinic_name() || !self.save_current() {
			return;
		}
		let place = self.offline.source.as_ref().map_or("", |s| s.copy_name.as_str());
		let name = file_name("records", place);
		self.ask_locked(ctx, "records-file", tr("Make a file for the base"), &name);
	}

	fn ask_locked(&mut self, ctx: &egui::Context, tag: &'static str, title: &str, name: &str) {
		let start = epi_ui::files::start_dir("");
		self.files.show(ctx, tag, title, start, epi_ui::files::LOCKED, Some(name));
	}

	pub(crate) fn make_records_file(&mut self, to: &Path) {
		let Some(entry) = &self.entry else { return };
		self.offline.message.clear();
		self.offline.unreachable = false;
		match entry.project.make_records_file(to) {
			Ok(Some(count)) => {
				self.offline.file = Some(Step::Made { file: to.into(), count })
			}
			Ok(None) => {
				self.offline.message =
					tr("The base has confirmed all records.").into()
			}
			Err(why) => self.notice = Some(offline_error(&why)),
		}
		self.refresh_offline();
	}

	/// At the base: the file the others start from.
	pub(crate) fn ask_form_file(&mut self, ctx: &egui::Context) {
		let Some(entry) = &self.entry else { return };
		let name = format!("{}-for-others.db", entry.form.name);
		let start = epi_ui::files::start_dir("");
		let title = tr("Save the form file");
		self.files.show(
			ctx,
			"form-file",
			title,
			start,
			epi_ui::files::PROJECT,
			Some(&name),
		);
	}

	pub(crate) fn save_form_file(&mut self, to: &Path) {
		let Some(entry) = &self.entry else { return };
		let saved = entry.project.save_form_file(&entry.form.name, to);
		self.notice = Some(match saved {
			Ok(()) => tr("Saved: {file}. Send it to everyone who enters records far away. They open it in Enter. It holds the form, and no records.")
				.replace("{file}", &to.display().to_string()),
			Err(why) => offline_error(&why),
		});
	}

	/// The file says what it is: records for this base, its receipt for this
	/// copy, or a form file.
	pub(crate) fn open_received(&mut self, file: &Path) {
		if !self.save_current() {
			return;
		}
		if for_phones(file) {
			self.notice = Some(tr("This is a form for phones. Send it to a phone, and open it there with the app EpiInfoSieben Collect.").into());
			return;
		}
		let bytes = match read(file) {
			Ok(Some(bytes)) => bytes,
			Ok(None) if self.offline.source.is_some() => {
				return self.take_new_form(file)
			}
			Ok(None) => {
				self.path = file.display().to_string();
				return self.open_project(None);
			}
			Err(why) => return self.notice = Some(offline_error(&why)),
		};
		if self.entry.is_none() {
			self.notice = Some(tr("Open your project first. Then open this file again: it is locked for one project.").into());
		} else if self.offline.source.is_some() {
			self.take_receipt(&bytes);
		} else {
			self.look_at_records(&bytes);
		}
	}

	fn take_receipt(&mut self, receipt: &[u8]) {
		let Some(entry) = &mut self.entry else { return };
		let taken = entry.project.take_receipt(receipt);
		// the base may have decided about a record that is shown
		let taken = taken.and_then(|count| entry.reload().map(|()| count));
		self.refresh_offline();
		match taken {
			Ok(count) => {
				self.offline.unreachable = false;
				self.offline.message = with_count(
					"The base has received your records: {count}",
					count,
				);
			}
			Err(why) => self.notice = Some(offline_error(&why)),
		}
	}

	fn take_new_form(&mut self, file: &Path) {
		let backup = record_import::backup_path(
			&self.backup_dir(),
			&self.dated_name("before-form-update"),
		);
		let Some(entry) = &self.entry else { return };
		let result = entry.project.update_from_form_file(file, &backup);
		if backup.is_file() {
			self.backup_age = Some(Some(0));
		}
		let result = self.after_update(result);
		self.show_updated(result);
	}

	fn look_at_records(&mut self, bytes: &[u8]) {
		let Some(entry) = &self.entry else { return };
		match entry.project.open_locked_file(bytes) {
			Ok(Opened::Records(records)) => self.preview_records(records, false),
			Ok(Opened::Phone(file)) => match phone::look(&entry.project, &file) {
				Ok(look) => self.offline.file = Some(Step::Phone { file, look }),
				Err(why) => self.notice = Some(why),
			},
			Err(why) => self.notice = Some(offline_error(&why)),
		}
	}

	fn add_phone_records(&mut self, file: &PhoneFile) {
		let taken = phone::take(&self.resolved(), file);
		self.show_sent_records();
		if taken.as_ref().is_ok_and(|taken| taken.new > 0) {
			self.status = tr("Records came in from a phone").into();
		}
		match taken {
			Ok(taken) => match taken.receipt {
				Some(bytes) => {
					let (from, notes) = (file.name.clone(), taken.notes);
					let receipt =
						Receipt { from, older_form: false, bytes, notes };
					self.offline.file = Some(Step::Receipt(receipt));
				}
				None => self.notice = Some(taken.notes.join("\n")),
			},
			Err(why) => self.notice = Some(why),
		}
	}

	fn preview_records(&mut self, records: Box<RecordsFile>, again: bool) {
		let Some(entry) = &self.entry else { return };
		match entry.project.preview_records_file(&records) {
			Ok(preview) => {
				self.offline.file = Some(Step::Look { records, preview, again })
			}
			Err(why) => self.notice = Some(offline_error(&why)),
		}
	}

	fn add_records(&mut self, records: Box<RecordsFile>, preview: FilePreview) {
		let Some(entry) = &self.entry else { return };
		match entry.project.take_records_file(&records, &preview) {
			Ok(Some(bytes)) => {
				let (from, older_form) = (preview.from, preview.older_form);
				let receipt =
					Receipt { from, older_form, bytes, notes: Vec::new() };
				self.offline.file = Some(Step::Receipt(receipt));
				self.show_sent_records();
			}
			// someone changed a record here meanwhile
			Ok(None) => self.preview_records(records, true),
			Err(why) => self.notice = Some(offline_error(&why)),
		}
	}

	pub(crate) fn save_receipt(&mut self, to: &Path) {
		let Some(Step::Receipt(receipt)) = &self.offline.file else { return };
		let text = tr("Saved: {file}. Send it to {place}.")
			.replace("{file}", &to.display().to_string())
			.replace("{place}", &receipt.from);
		match save_whole(to, &receipt.bytes) {
			Ok(()) => {
				self.offline.file = None;
				self.notice = Some(text);
			}
			Err(why) => self.notice = Some(offline_error(&why)),
		}
	}

	pub(super) fn file_window(&mut self, ctx: &egui::Context) {
		let Some(step) = &self.offline.file else { return };
		// a file window in front has its own answer to give
		if self.notice.is_some() {
			return;
		}
		let modal = egui::Modal::new(egui::Id::unique("file-between-computers")).show(
			ctx,
			|ui| {
				egui::Frame::new()
					.inner_margin(16)
					.show(ui, |ui| {
						ui.set_width(440.0);
						match step {
							Step::Made { file, count } => {
								made_ui(ui, file, *count)
							}
							Step::Look { preview, again, .. } => {
								look_ui(ui, preview, *again)
							}
							Step::Phone { file, look } => {
								phone_ui(ui, &file.name, look)
							}
							Step::Receipt(receipt) => {
								receipt_ui(ui, receipt)
							}
						}
					})
					.inner
			},
		);
		match modal.inner {
			Press::Nothing => {}
			Press::Close => self.offline.file = None,
			Press::Folder(folder) => {
				self.status = epi_ui::files::open_with_desktop(&folder);
			}
			Press::Save => {
				if let Step::Receipt(receipt) = step {
					let name = file_name("receipt", &receipt.from);
					self.ask_locked(
						ctx,
						"receipt",
						tr("Save the receipt"),
						&name,
					);
				}
			}
			Press::Add => match self.offline.file.take() {
				Some(Step::Look { records, preview, .. }) => {
					self.add_records(records, preview);
				}
				Some(Step::Phone { file, .. }) => self.add_phone_records(&file),
				_ => {}
			},
		}
	}
}

fn made_ui(ui: &mut egui::Ui, file: &Path, count: usize) -> Press {
	ui.heading(tr("Not sent yet"));
	ui.add_space(8.0);
	ui.label(with_count("Records in the file: {count}", count));
	ui.strong(file.file_name().unwrap_or_default().to_string_lossy());
	ui.add_space(8.0);
	ui.label(tr("1. Send this file to the base by email, messenger or USB stick. Only the base can open it."));
	ui.label(tr("2. The base sends you a receipt. Open it here with Open a received file…"));
	ui.add_space(8.0);
	ui.weak(tr("Until then your records count as not confirmed, and the next file holds them again. That does no harm."));
	ui.add_space(16.0);
	let mut press = Press::Nothing;
	ui.horizontal(|ui| {
		if ui.button(tr("Show the folder")).clicked() {
			press = Press::Folder(file.parent().unwrap_or(Path::new("")).into());
		}
		if ui.button(tr("Close")).clicked() {
			press = Press::Close;
		}
	});
	press
}

fn look_ui(ui: &mut egui::Ui, preview: &FilePreview, again: bool) -> Press {
	ui.heading(tr("Records from {place}").replace("{place}", &preview.from));
	ui.add_space(8.0);
	if again {
		ui.label(tr("The records here changed meanwhile. Please look again."));
	}
	if preview.first {
		ui.label(tr("This is the first file from this computer. Do you know the place?"));
	}
	let counts = &preview.counts;
	for (label, count) in [
		("New: {count}", counts.new),
		("Changed: {count}", counts.changed),
		("Changed in both places, you decide later: {count}", counts.conflicts),
		("Here already: {count}", counts.already_received),
	] {
		if count > 0 {
			ui.strong(with_count(label, count));
		}
	}
	if preview.older_form {
		ui.add_space(8.0);
		ui.label(tr("They have an older form. The records fit into the form here; the new questions stay empty."));
	}
	add_buttons(ui)
}

/// A phone's file: records are only added, never changed.
fn phone_ui(ui: &mut egui::Ui, name: &str, look: &PhoneLook) -> Press {
	ui.heading(tr("Records from the phone of {place}").replace("{place}", name));
	ui.add_space(8.0);
	if look.first {
		ui.label(tr("This is the first file from this phone. Do you know the person?"));
	}
	ui.label(tr("Form: {form}").replace("{form}", &look.form));
	for (label, count) in [("New: {count}", look.new), ("Here already: {count}", look.again)] {
		if count > 0 {
			ui.strong(with_count(label, count));
		}
	}
	add_buttons(ui)
}

fn add_buttons(ui: &mut egui::Ui) -> Press {
	ui.add_space(16.0);
	let mut press = Press::Nothing;
	ui.horizontal(|ui| {
		if ui.button(tr("Add to this project")).clicked() {
			press = Press::Add;
		}
		if ui.button(tr("Cancel")).clicked() {
			press = Press::Close;
		}
	});
	press
}

fn receipt_ui(ui: &mut egui::Ui, receipt: &Receipt) -> Press {
	ui.heading(tr("The records are in this project"));
	ui.add_space(8.0);
	ui.label(tr("Last step: save the receipt and send it back to {place}, so that they know what arrived.")
		.replace("{place}", &receipt.from));
	if !receipt.notes.is_empty() {
		ui.add_space(8.0);
		ui.strong(tr("Please look at these:"));
		egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
			for note in &receipt.notes {
				ui.label(egui::RichText::new(note)
					.color(ui.visuals().error_fg_color));
			}
		});
	}
	if receipt.older_form {
		ui.add_space(8.0);
		ui.label(tr("Send them the form file again too: they have an older form."));
	}
	ui.add_space(16.0);
	let mut press = Press::Nothing;
	ui.horizontal(|ui| {
		if ui.button(tr("Save the receipt…")).clicked() {
			press = Press::Save;
		}
		if ui.button(tr("Without a receipt"))
			.on_hover_text(tr(
				"They will send the same records again. That does no harm.",
			))
			.clicked()
		{
			press = Press::Close;
		}
	});
	press
}

/// Our own form file for phones, opened on a computer by mistake.
fn for_phones(file: &Path) -> bool {
	let small = std::fs::metadata(file).is_ok_and(|m| m.len() < 20 * 1024 * 1024);
	small && std::fs::read(file).is_ok_and(|bytes| FormFile::read(&bytes).is_some())
}

/// The bytes of a locked file; None when it is something else.
fn read(file: &Path) -> Result<Option<Vec<u8>>, DataError> {
	use std::io::Read;
	let mut reader = std::fs::File::open(file).map_err(DataError::Io)?.take(LIMIT);
	let mut bytes = vec![0; 32];
	let start = reader.read(&mut bytes).map_err(DataError::Io)?;
	bytes.truncate(start);
	if !is_locked_file(&bytes) {
		let locked = file.extension().is_some_and(|e| e.eq_ignore_ascii_case("sieben"));
		return if locked {
			Err(DataError::Format("This file is damaged. Ask for it again.".into()))
		} else {
			Ok(None)
		};
	}
	reader.read_to_end(&mut bytes).map_err(DataError::Io)?;
	Ok(Some(bytes))
}

/// "records-North_20261226_1530.sieben", without what a file name cannot hold.
fn file_name(what: &str, place: &str) -> String {
	let plain = |c: char| if c.is_control() || "/\\:*?\"<>|".contains(c) { '-' } else { c };
	let place: String = place.chars().map(plain).take(40).collect();
	epi_ui::files::dated(&format!("{what}-{}", place.trim()), "sieben")
}

#[cfg(test)]
mod tests {
	use super::*;
	use epi_data::project::{FieldDef, FieldType, Project};

	fn open(file: &Path) -> App {
		App::new(Some(file.display().to_string()), None, None)
	}

	fn enter(app: &mut App, text: &str) {
		let entry = app.entry.as_mut().unwrap();
		entry.buf[0] = text.into();
		entry.save().unwrap();
		app.refresh_offline();
	}

	/// All the clicks, from the base's form file to the receipt.
	#[test]
	fn records_travel_in_files_and_the_receipt_comes_back() {
		let dir = tempfile::tempdir().unwrap();
		let at = |name: &str| dir.path().join(name);
		let mut project = Project::create(&at("base.db"), "Base").unwrap();
		let page = project.add_form("Cases").unwrap().pages[0].page_id;
		let age = FieldDef::new("Age", "Age", FieldType::Text);
		project.add_field("Cases", page, &age).unwrap();
		drop(project);
		let mut base = open(&at("base.db"));
		base.save_form_file(&at("north.db"));
		assert!(at("north.db").is_file(), "{:?}", base.notice);

		let mut north = App::new(None, None, None);
		north.open_received(&at("north.db"));
		assert!(north.offline.dialog_open(), "it asks for the name of the place");
		north.name_clinic("North".into());
		north.offline.dialog = None;
		enter(&mut north, "41");
		assert_eq!(north.offline.counts.pending, 1);
		north.make_records_file(&at("r.sieben"));
		assert!(matches!(north.offline.file, Some(Step::Made { count: 1, .. })));

		base.notice = None;
		base.open_received(&at("r.sieben"));
		let Some(Step::Look { records, preview, .. }) = base.offline.file.take() else {
			panic!("{:?}", base.notice)
		};
		assert!(preview.first && preview.from == "North" && preview.counts.new == 1);
		base.add_records(records, preview);
		assert_eq!(base.entry.as_ref().unwrap().records.len(), 1);
		base.save_receipt(&at("receipt.sieben"));
		assert!(base.offline.file.is_none());

		north.offline.file = None;
		north.open_received(&at("receipt.sieben"));
		assert_eq!(north.offline.counts.pending, 0, "{:?}", north.notice);
		// the wrong way round it is only refused
		north.open_received(&at("r.sieben"));
		assert!(north.notice.take().is_some());
		std::fs::write(at("bad.sieben"), "nonsense").unwrap();
		base.notice = None;
		base.open_received(&at("bad.sieben"));
		assert!(base.notice.is_some());
	}

	#[test]
	fn a_place_becomes_part_of_a_file_name() {
		assert!(file_name("records", "North/2").starts_with("records-North-2_20"));
	}
}
