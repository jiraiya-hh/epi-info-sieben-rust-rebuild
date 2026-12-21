use std::path::{Path, PathBuf};

use eframe::egui;
use epi_ui::{files::FileWindow, lang::tr};

pub const LABEL: &str = "Combine files";
const FILTER: (&str, &[&str]) = ("CSV and Excel files", &["csv", "xls", "xlsx"]);

#[derive(Debug, Clone, Default)]
pub struct StackDialog {
	files: Vec<PathBuf>,
	selected: Option<usize>,
	note: Option<String>,
}

impl StackDialog {
	pub fn accept(&mut self, tag: &str, mut chosen: Vec<PathBuf>) {
		if tag == "stack-folder" {
			match chosen.first().map(std::fs::read_dir) {
				Some(Ok(entries)) => {
					chosen = entries
						.filter_map(Result::ok)
						.map(|e| e.path())
						.collect();
					chosen.sort();
				}
				Some(Err(error)) => {
					self.note = Some(error.to_string());
					return;
				}
				None => return,
			}
		}
		if !chosen
			.iter()
			.any(|path| path.is_file() && epi_data::stack_input::supported(path))
		{
			self.note = Some(tr("No CSV or Excel files found").into());
			return;
		}
		for path in chosen {
			if path.is_file()
				&& epi_data::stack_input::supported(&path)
				&& !self.files.contains(&path)
			{
				self.files.push(path);
			}
		}
		self.note = None;
	}

	pub fn command(&self) -> Result<String, String> {
		if self.files.is_empty() {
			return Err(tr("Add at least one file").into());
		}
		let mut command = "READ".to_owned();
		for path in &self.files {
			let path = path.to_string_lossy();
			if path.contains(['{', '}', '\n', '\r', '*', '?']) {
				return Err(tr(
					"A file name contains a character that READ uses as syntax",
				)
				.into());
			}
			command += &format!(" {{{path}}}");
		}
		command += " PROBLEMS=OUT";
		Ok(command)
	}

	fn list(&mut self, ui: &mut egui::Ui) {
		egui::ScrollArea::vertical().max_height(125.0).id_salt("combine-list").show(
			ui,
			|ui| {
				for (i, path) in self.files.iter().enumerate() {
					let name = path
						.file_name()
						.unwrap_or(path.as_os_str())
						.to_string_lossy();
					if ui.selectable_label(self.selected == Some(i), name)
						.on_hover_text(path.display().to_string())
						.clicked()
					{
						self.selected = Some(i);
					}
				}
			},
		);
		ui.horizontal(|ui| {
			let index = self.selected;
			let remove = ui
				.add_enabled(index.is_some(), egui::Button::new(tr("Remove")))
				.clicked();
			let up = index.and_then(|i| i.checked_sub(1));
			let down = index.filter(|i| i + 1 < self.files.len()).map(|i| i + 1);
			let up_clicked = ui
				.add_enabled(up.is_some(), egui::Button::new(tr("Move up")))
				.clicked();
			let down_clicked = ui
				.add_enabled(down.is_some(), egui::Button::new(tr("Move down")))
				.clicked();
			if let Some(i) = index.filter(|_| remove) {
				self.files.remove(i);
				self.selected = (!self.files.is_empty())
					.then(|| i.min(self.files.len() - 1));
				self.note = None;
			}
			let target = up.filter(|_| up_clicked).or(down.filter(|_| down_clicked));
			if let (Some(i), Some(target)) = (index, target) {
				self.files.swap(i, target);
				self.selected = Some(target);
				self.note = None;
			}
		});
	}

	pub fn ui(&mut self, ui: &mut egui::Ui, chooser: &mut FileWindow, base: &Path) {
		ui.horizontal(|ui| {
			let enabled = !chooser.is_open();
			if ui.add_enabled(enabled, egui::Button::new(tr("Add files…"))).clicked()
			{
				chooser.pick_files(
					ui.ctx(),
					"stack-files",
					tr("Add files…"),
					base.to_owned(),
					FILTER,
				);
			}
			if ui.add_enabled(enabled, egui::Button::new(tr("Add a folder…"))).clicked()
			{
				chooser.pick_folder(
					ui.ctx(),
					"stack-folder",
					tr("Add a folder…"),
					base.to_owned(),
				);
			}
		});
		self.list(ui);
		if let Some(note) = &self.note {
			ui.label(note);
		}
	}
}
