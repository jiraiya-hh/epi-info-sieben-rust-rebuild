//! Save report: the output with a title and an author, as a Word document, a
//! web page or Markdown, to be finished and shared.

mod docx;
mod picture;

use super::*;
use epi_analysis::report::FrequencyOutput;

/// What kind of file the report is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(super) enum Format {
	#[default]
	Word,
	WebPage,
	Markdown,
}

impl Format {
	const ALL: [(Format, &'static str, &'static str); 3] = [
		(Format::Word, "Word (.docx)", "docx"),
		(Format::WebPage, "Web page (.html)", "html"),
		(Format::Markdown, "Markdown (.md)", "md"),
	];

	fn ending(self) -> &'static str {
		Self::ALL.iter().find(|(f, ..)| *f == self).map_or("docx", |f| f.2)
	}

	fn of(path: &std::path::Path) -> Option<Format> {
		let ending = path.extension()?.to_str()?.to_ascii_lowercase();
		let ending = if ending == "htm" { "html" } else { &ending };
		Self::ALL.iter().find(|(.., e)| *e == ending).map(|f| f.0)
	}
}

/// The lines at the top of a report. An empty one is left out.
#[derive(Clone, Debug, Default)]
pub(super) struct Front {
	pub title: String,
	pub subtitle: String,
	pub author: String,
	pub date: String,
}

impl Front {
	/// Author and date on one line, as far as they are given.
	pub(super) fn byline(&self) -> String {
		[self.author.trim(), self.date.trim()]
			.into_iter()
			.filter(|t| !t.is_empty())
			.collect::<Vec<_>>()
			.join(" · ")
	}
}

/// The "Save report" window.
#[derive(Clone, Default)]
pub(super) struct SaveReport {
	pub format: Format,
	pub path: String,
	pub front: Front,
	/// Choose… was pressed: the window shows the system's save window.
	pub browse: bool,
}

impl SaveReport {
	/// A name typed or chosen as "week 3.docx" is a Word document.
	fn follow_ending(&mut self) {
		if let Some(format) = Format::of(std::path::Path::new(self.path.trim())) {
			self.format = format;
		}
	}

	/// The file's ending follows the kind chosen.
	fn set_format(&mut self, format: Format) {
		self.format = format;
		let path = PathBuf::from(self.path.trim());
		if Format::of(&path).is_some() {
			self.path = path.with_extension(format.ending()).display().to_string();
		}
	}

	/// The file this writes: ~ expanded, relative to `base`, with the ending of
	/// its kind added when the name has none.
	pub(super) fn file(&self, base: &std::path::Path) -> PathBuf {
		let path = epi_data::resolve(base, self.path.trim());
		if Format::of(&path) == Some(self.format) {
			path
		} else {
			PathBuf::from(format!("{}.{}", path.display(), self.format.ending()))
		}
	}

	/// The rows of the window.
	fn rows(&mut self, ui: &mut egui::Ui) {
		ui.label(tr("Save as"));
		ui.horizontal(|ui| {
			for (format, label, _) in Format::ALL {
				if ui.radio(self.format == format, tr(label)).clicked() {
					self.set_format(format);
				}
			}
		});
		ui.end_row();
		ui.label(tr("File"));
		ui.horizontal(|ui| {
			self.browse |= ui
				.button(tr("Choose…"))
				.on_hover_text(tr("Pick where to write"))
				.clicked();
			let path = egui::TextEdit::singleline(&mut self.path);
			if ui.add(path.desired_width(380.0)).changed() {
				self.follow_ending();
			}
		});
		ui.end_row();
		for (label, text) in [
			("Title", &mut self.front.title),
			("Subtitle", &mut self.front.subtitle),
			("Author", &mut self.front.author),
			("Date", &mut self.front.date),
		] {
			ui.label(tr(label));
			ui.add(egui::TextEdit::singleline(text).desired_width(460.0));
			ui.end_row();
		}
	}
}

/// One piece of a report, whatever kind of file it goes to.
enum Part<'a> {
	/// A HEADER and its level.
	Heading(u32, String),
	Paragraph(String),
	Table(&'a FrequencyOutput),
	/// A result lined up with spaces: it needs letters of equal width.
	Lined(String),
	Graph(&'a epi_graph::Chart),
}

/// The output as pieces of a report. What only helps while working is left out:
/// successful command lines, the times and "Ran lines 3–4".
fn parts<'a>(blocks: &'a [Block], graphs: &'a [epi_graph::Chart], title: &str) -> Vec<Part<'a>> {
	let mut parts = Vec::new();
	let mut command = "";
	let mut titled = false;
	for (index, block) in blocks.iter().enumerate() {
		match block {
			Block::Heading(line) => command = line,
			Block::Note(_) | Block::Timing(_) => {}
			Block::Text(text) => match heading(command, text) {
				// the report's own title stands at the top already
				Some((_, t)) if t == title.trim() && !titled => titled = true,
				Some((level, t)) => parts.push(Part::Heading(level, t)),
				None => parts.push(Part::Lined(trimmed(text))),
			},
			Block::Typeout { plain, .. } => {
				parts.push(Part::Paragraph(plain.trim().to_string()))
			}
			Block::Frequency(table, _) if table.web_table => {
				parts.push(Part::Table(table))
			}
			Block::Frequency(_, plain) => parts.push(Part::Lined(trimmed(plain))),
			Block::Error(e) => {
				if let Some(Block::Heading(text)) = blocks[..index].last() {
					parts.push(Part::Lined(text.clone()));
				}
				parts.push(Part::Paragraph(format!("Error: {e}")));
			}
			Block::Graph(n) => parts.extend(graphs.get(*n).map(Part::Graph)),
		}
	}
	parts
}

/// The level and text of a HEADER, when `text` is what one printed: the words
/// with a line of = or - under them.
fn heading(command: &str, text: &str) -> Option<(u32, String)> {
	let mut words = command.split_whitespace();
	if !words.next()?.eq_ignore_ascii_case("HEADER") {
		return None;
	}
	let level = words.next()?.parse::<u32>().ok()?.clamp(1, 3);
	let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
	let (title, rule) = (lines.next()?, lines.next()?);
	let ruled = rule.chars().all(|c| matches!(c, '=' | '-'));
	(ruled && lines.next().is_none()).then(|| (level, title.to_string()))
}

/// A result without the empty lines round it and the margin before it.
fn trimmed(text: &str) -> String {
	let lines: Vec<&str> = text.trim_end().lines().map(str::trim_end).collect();
	let first = lines.iter().position(|l| !l.is_empty()).unwrap_or(0);
	let lines = &lines[first..];
	let margin = lines
		.iter()
		.filter(|l| !l.is_empty())
		.map(|l| l.len() - l.trim_start_matches(' ').len())
		.min()
		.unwrap_or(0);
	lines.iter().map(|l| l.get(margin..).unwrap_or("")).collect::<Vec<_>>().join("\n")
}

/// The lines under a table: how many were left out, and its footnote.
fn table_notes(table: &FrequencyOutput) -> Vec<String> {
	let missing = (table.missing > 0).then(|| format!("{} missing, excluded", table.missing));
	let tail = Some(table.tail.trim().to_string()).filter(|t| !t.is_empty());
	missing.into_iter().chain(tail).collect()
}

/// The report as Markdown. `pictures` are the names of the graphs' files.
fn markdown(front: &Front, parts: &[Part], pictures: &[String]) -> String {
	let mut out = format!("# {}\n\n", plain_md(front.title.trim()));
	for line in [front.subtitle.trim(), &front.byline()] {
		if !line.is_empty() {
			out += &format!("{}\n\n", plain_md(line));
		}
	}
	let mut pictures = pictures.iter();
	for part in parts {
		match part {
			Part::Heading(level, t) => {
				let marks = "#".repeat(*level as usize + 1);
				out += &format!("{marks} {}\n\n", plain_md(t));
			}
			Part::Paragraph(t) => out += &format!("{}\n\n", plain_md(t)),
			Part::Lined(t) => out += &format!("```\n{t}\n```\n\n"),
			Part::Table(table) => {
				out += &markdown_table(table);
				for note in table_notes(table) {
					out += &format!("\n{}\n", plain_md(&note));
				}
				out.push('\n');
			}
			Part::Graph(chart) => {
				let file = pictures.next().map_or("", String::as_str);
				out += &format!("![{}](<{file}>)\n\n", plain_md(&chart.title));
			}
		}
	}
	out
}

fn markdown_table(table: &FrequencyOutput) -> String {
	let mut out = String::new();
	for (i, row) in table.rows.iter().enumerate() {
		let cells: Vec<String> = row.iter().map(|c| plain_md(c)).collect();
		out += &format!("| {} |\n", cells.join(" | "));
		if i == 0 {
			out += &format!("|---|{}\n", "---:|".repeat(row.len().saturating_sub(1)));
		}
	}
	out
}

/// Text in which no letter is taken for Markdown.
fn plain_md(text: &str) -> String {
	let mut out = String::new();
	for c in text.chars() {
		if matches!(c, '\\' | '`' | '*' | '_' | '<' | '[' | ']' | '|' | '#' | '~') {
			out.push('\\');
		}
		out.push(c);
	}
	out
}

impl App {
	/// The Save report window as it opens: the program's first title, the author
	/// of the last report and today's date.
	pub(super) fn new_report(&self) -> SaveReport {
		let title = self.viewed_output().0.windows(2).find_map(|pair| match pair {
			[Block::Heading(command), Block::Text(text)] => {
				heading(command, text).map(|h| h.1)
			}
			_ => None,
		});
		SaveReport {
			format: Format::Word,
			path: PathBuf::from(self.suggested_output_path())
				.with_file_name(epi_ui::files::dated(
					&format!("{}-report", self.program_name()),
					"docx",
				))
				.display()
				.to_string(),
			front: Front {
				title: title.unwrap_or_else(|| self.program_name()),
				subtitle: String::new(),
				author: epi_ui::settings::Defaults::load().author,
				date: epi_data::DateTime::local_now().date().to_string(),
			},
			browse: false,
		}
	}

	/// The "Save report" window.
	pub(super) fn report_window(&mut self, ctx: &egui::Context) {
		let Some(mut report) = self.save_as.take() else { return };
		let (mut keep, mut save) = (true, false);
		epi_ui::dialog(ctx, tr("Save report"), |ui| {
			egui::Grid::new("report-grid")
				.num_columns(2)
				.spacing([12.0, 8.0])
				.show(ui, |ui| report.rows(ui));
			ui.weak(tr("Your own text: use Output > Note in the program, or add it in Word."));
			if report.file(&self.base_dir()).exists() {
				ui.colored_label(
					ui.visuals().warn_fg_color,
					tr("A file with this name exists and will be replaced."),
				);
			}
			ui.add_space(6.0);
			ui.horizontal(|ui| {
				let named = !report.path.trim().is_empty();
				let button = egui::Button::new(tr("Save"));
				save = ui.add_enabled(named, button).clicked();
				let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
				keep = !(ui.button(tr("Cancel")).clicked() || escape);
			});
		});
		if std::mem::take(&mut report.browse) {
			let (_, label, ending) = Format::ALL[Format::ALL
				.iter()
				.position(|f| f.0 == report.format)
				.unwrap_or(0)];
			let file = report.file(&self.base_dir()).display().to_string();
			self.files.show(
				ctx,
				"report",
				tr("Save report"),
				epi_ui::files::start_dir(&file),
				(tr(label), &[ending]),
				Some(&epi_ui::files::file_name(&file, "report.docx")),
			);
		}
		if save {
			keep = !self.save_report(&report); // stay open if it failed
		}
		if keep {
			self.save_as = Some(report);
		}
	}

	/// The file chosen in the system's save window.
	pub(super) fn report_file_chosen(&mut self, path: String) {
		if let Some(report) = &mut self.save_as {
			report.path = path;
			report.follow_ending();
		}
	}

	/// Write the report. False when it could not be written; the status says why.
	pub(super) fn save_report(&mut self, report: &SaveReport) -> bool {
		if self.viewed_output().0.is_empty() {
			self.status = "Nothing to save yet: run something first.".into();
			return false;
		}
		let file = report.file(&self.base_dir());
		match self.write_report(report, &file) {
			Ok(()) => {
				self.status = format!("Report saved to {}", file.display());
				self.last_saved = Some(file);
				self.remember_author(&report.front.author);
				true
			}
			Err(e) => {
				self.status = format!("Could not save {}: {e}", file.display());
				false
			}
		}
	}

	fn write_report(&self, report: &SaveReport, file: &std::path::Path) -> Result<(), String> {
		let (blocks, graphs, run) = self.viewed_output();
		let front = &report.front;
		let bytes = match report.format {
			Format::WebPage => output_page(
				front,
				blocks,
				graphs,
				run.map_or("", |run| &run.source),
			)
			.into_bytes(),
			Format::Word => {
				let parts = parts(blocks, graphs, &front.title);
				docx::document(front, &parts, &pictures(&parts)?)?
			}
			Format::Markdown => {
				let parts = parts(blocks, graphs, &front.title);
				let names = write_pictures(file, &pictures(&parts)?)?;
				markdown(front, &parts, &names).into_bytes()
			}
		};
		epi_data::files::write_file(file, bytes).map_err(|e| e.to_string())
	}

	/// Next time the window opens with the same author.
	fn remember_author(&mut self, author: &str) {
		let mut defaults = epi_ui::settings::Defaults::load();
		if cfg!(test) || defaults.author == author {
			return;
		}
		defaults.author = author.to_string();
		epi_data::files::report("remember the author", defaults.save());
	}
}

/// The graphs as PNG pictures, in the order of the report.
fn pictures(parts: &[Part]) -> Result<Vec<Vec<u8>>, String> {
	let charts: Vec<_> = parts
		.iter()
		.filter_map(|p| if let Part::Graph(c) = p { Some(*c) } else { None })
		.collect();
	picture::png(&charts)
}

/// Markdown keeps pictures in files of their own: put them in a folder beside
/// the report. Returns their names as the report writes them.
fn write_pictures(file: &std::path::Path, pictures: &[Vec<u8>]) -> Result<Vec<String>, String> {
	let stem = file.file_stem().unwrap_or_default().to_string_lossy();
	let folder = format!("{stem}-graphs");
	let mut names = Vec::new();
	for (i, png) in pictures.iter().enumerate() {
		let name = format!("{folder}/graph{}.png", i + 1);
		let path = file.with_file_name(&folder).join(format!("graph{}.png", i + 1));
		epi_data::files::write_file(&path, png)
			.map_err(|e| format!("{}: {e}", path.display()))?;
		names.push(name);
	}
	Ok(names)
}

#[cfg(test)]
mod tests;
