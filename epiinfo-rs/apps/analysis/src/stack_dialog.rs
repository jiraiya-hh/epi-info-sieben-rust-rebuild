use std::path::{Path, PathBuf};

use eframe::egui;
use epi_analysis::stack::{self, Problems, StackSpec};
use epi_ui::{files::FileWindow, lang::tr};

pub const LABEL: &str = "Combine files";
const FILTER: (&str, &[&str]) = ("CSV and Excel files", &["csv", "xls", "xlsx"]);

#[derive(Debug, Clone)]
pub struct StackDialog {
	files: Vec<PathBuf>,
	selected: Option<usize>,
	sheets: Vec<String>,
	sheet: Option<String>,
	add_source: bool,
	source: String,
	fill: bool,
	problems: Problems,
	check: Option<Result<Vec<stack::FileCheck>, String>>,
}

impl Default for StackDialog {
	fn default() -> Self {
		Self {
			files: Vec::new(),
			selected: None,
			sheets: Vec::new(),
			sheet: None,
			add_source: false,
			source: "Source".into(),
			fill: false,
			problems: Problems::Out,
			check: None,
		}
	}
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
					self.check = Some(Err(error.to_string()));
					return;
				}
				None => return,
			}
		}
		if !chosen
			.iter()
			.any(|path| path.is_file() && epi_data::stack_input::supported(path))
		{
			self.check = Some(Err(tr("No CSV or Excel files found").into()));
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
		self.refresh();
	}

	fn refresh(&mut self) {
		self.check = None;
		self.sheets = self
			.files
			.iter()
			.find(|p| excel_file(p))
			.and_then(|p| epi_data::excel::sheet_names(p).ok())
			.unwrap_or_default();
		if self.sheet.as_ref().is_some_and(|s| !self.sheets.contains(s)) {
			self.sheet = None;
		}
	}

	fn spec(&self) -> Result<StackSpec, String> {
		if self.files.is_empty() {
			return Err(tr("Add at least one file").into());
		}
		let source = self.source.trim();
		if self.add_source && (source.is_empty() || source.contains([']', '\n', '\r'])) {
			return Err(tr("Enter a column name").into());
		}
		let files = self
			.files
			.iter()
			.map(|p| {
				(
					p.display().to_string(),
					self.sheet
						.as_ref()
						.or_else(|| self.sheets.first())
						.filter(|_| excel_file(p))
						.cloned(),
				)
			})
			.collect();
		Ok(StackSpec {
			files,
			source: self.add_source.then(|| source.to_owned()),
			fill: self.fill,
			problems: self.problems,
		})
	}

	pub fn command(&self) -> Result<String, String> {
		let spec = self.spec()?;
		let mut command = "READ".to_owned();
		for (path, sheet) in spec.files {
			if path.contains(['{', '}', '\n', '\r', '*', '?']) {
				return Err(tr(
					"A file name contains a character that READ uses as syntax",
				)
				.into());
			}
			command += &format!(" {{{path}}}");
			if let Some(sheet) = sheet {
				command += &format!(":{}", super::dialogs::q(&sheet));
			}
		}
		if let Some(source) = spec.source {
			command += &format!(" SOURCE={}", super::dialogs::q(&source));
		}
		if spec.fill {
			command += " FILL";
		}
		command += match spec.problems {
			Problems::Out => " PROBLEMS=OUT",
			Problems::In => " PROBLEMS=IN",
			Problems::Stop => " PROBLEMS=STOP",
		};
		Ok(command)
	}

	/// The files to combine, in order, with buttons to remove one or move it up or
	/// down.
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
				self.refresh();
			}
			let target = up.filter(|_| up_clicked).or(down.filter(|_| down_clicked));
			if let (Some(i), Some(target)) = (index, target) {
				self.files.swap(i, target);
				self.selected = Some(target);
				self.refresh();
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
		self.options(ui);
		if ui.add_enabled(!self.files.is_empty(), egui::Button::new(tr("Check"))).clicked()
		{
			self.check = Some(self
				.spec()
				.and_then(|spec| stack::read(&spec, base))
				.map(|result| result.files));
		}
		self.show_check(ui);
	}

	fn sheet_picker(&mut self, ui: &mut egui::Ui) {
		if self.sheets.is_empty() {
			return;
		}
		let prior = self.sheet.clone();
		ui.horizontal(|ui| {
			ui.label(tr("Sheet"));
			egui::ComboBox::from_id_salt("combine-sheet")
				.selected_text(self.sheet.as_deref().unwrap_or(tr("First sheet")))
				.show_ui(ui, |ui| {
					ui.selectable_value(
						&mut self.sheet,
						None,
						tr("First sheet"),
					);
					for name in &self.sheets {
						ui.selectable_value(
							&mut self.sheet,
							Some(name.clone()),
							name,
						);
					}
				});
		});
		if prior != self.sheet {
			self.check = None;
		}
	}

	fn options(&mut self, ui: &mut egui::Ui) {
		self.sheet_picker(ui);
		ui.horizontal(|ui| {
			if ui.checkbox(&mut self.add_source, tr("Add a column with the file name"))
				.changed() | ui
				.add_enabled(
					self.add_source,
					egui::TextEdit::singleline(&mut self.source)
						.desired_width(115.0),
				)
				.changed()
			{
				self.check = None;
			}
		});
		if ui.checkbox(&mut self.fill, tr("Fill missing columns")).changed() {
			self.check = None;
		}
		ui.label(tr("Problem rows"));
		for (mode, label) in [
			(Problems::Out, "Leave them out"),
			(Problems::In, "Bring them in as they are"),
			(Problems::Stop, "Stop"),
		] {
			if ui.radio_value(&mut self.problems, mode, tr(label)).changed() {
				self.check = None;
			}
		}
	}

	fn show_check(&self, ui: &mut egui::Ui) {
		match &self.check {
			None => {}
			Some(Err(error)) => {
				ui.label(error);
			}
			Some(Ok(files)) => check_table(ui, files),
		}
	}
}

fn check_table(ui: &mut egui::Ui, files: &[stack::FileCheck]) {
	egui::ScrollArea::vertical().max_height(150.0).id_salt("combine-check").show(ui, |ui| {
		egui::Grid::new("combine-table").striped(true).show(ui, |ui| {
			ui.strong(tr("File"));
			ui.strong(tr("Records"));
			ui.strong(tr("Columns and rows"));
			ui.end_row();
			for file in files {
				check_row(ui, file);
			}
		});
	});
}

fn check_row(ui: &mut egui::Ui, file: &stack::FileCheck) {
	ui.label(&file.file);
	ui.label(file.records.to_string());
	ui.vertical(|ui| {
		if file.differences.is_empty() {
			ui.label(tr("Columns OK"));
		}
		for note in file.differences.iter().chain(&file.notes) {
			ui.label(note);
		}
		for (column, note) in &file.dates {
			ui.label(note.text(column));
		}
	});
	ui.end_row();
}

fn excel_file(path: &Path) -> bool {
	path.extension().and_then(|s| s.to_str()).is_some_and(|ext| {
		ext.eq_ignore_ascii_case("xls") || ext.eq_ignore_ascii_case("xlsx")
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn command_preserves_file_order_and_options() {
		let d = StackDialog {
			files: vec!["clinic B.xlsx".into(), "clinic A.csv".into()],
			sheets: vec!["Case list".into()],
			add_source: true,
			source: "Clinic".into(),
			fill: true,
			problems: Problems::In,
			..Default::default()
		};
		let command = d.command().unwrap();
		assert_eq!(command, "READ {clinic B.xlsx}:[Case list] {clinic A.csv} SOURCE=Clinic FILL PROBLEMS=IN");
		assert!(matches!(
			epi_analysis::program::parse(&command).unwrap()[0].stmt,
			epi_analysis::program::Stmt::ReadStack(_)
		));
	}
}
