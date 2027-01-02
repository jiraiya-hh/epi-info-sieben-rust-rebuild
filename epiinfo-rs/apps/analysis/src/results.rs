//! The results: history, graphs, tables and saving them.

use super::report::{Format, Front, SaveReport};
use super::*;

impl App {
	/// Keep the displayed results before a new run or Clear changes them.
	pub(super) fn archive_output(&mut self, append: bool) {
		let blocks =
			if append { self.output.clone() } else { std::mem::take(&mut self.output) };
		let graphs =
			if append { self.graphs.clone() } else { std::mem::take(&mut self.graphs) };
		if let Some(run) = self.latest_run.take() {
			self.history.push(PastOutput { run, blocks, graphs });
		}
		self.viewed_run = self.history.len();
	}

	pub(super) fn viewed_output(&self) -> (&[Block], &[epi_graph::Chart], Option<&RunInfo>) {
		self.history
			.get(self.viewed_run)
			.map_or((&self.output, &self.graphs, self.latest_run.as_ref()), |page| {
				(&page.blocks, &page.graphs, Some(&page.run))
			})
	}

	/// The program's file name without its ending, or "analysis" when it has none.
	pub(super) fn program_name(&self) -> String {
		PathBuf::from(self.path.trim())
			.file_stem()
			.map(|s| s.to_string_lossy().to_string())
			.filter(|s| !s.is_empty())
			.unwrap_or_else(|| "analysis".into())
	}

	/// Where saved output goes by default, always the same folder so it is
	/// easy to find: ~/Documents/EpiInfo/<program>-output.html.
	pub(super) fn suggested_output_path(&self) -> String {
		epi_ui::settings::Defaults::load()
			.working_folder()
			.join(format!("{}-output.html", self.program_name()))
			.to_string_lossy()
			.into_owned()
	}

	/// Print the output shown: its web page, opened to print in the browser.
	pub(super) fn print_output(&mut self) {
		use std::io::Write;
		let (blocks, graphs, run) = self.viewed_output();
		let html = output_html(
			"Analysis output",
			blocks,
			graphs,
			run.map_or("", |run| &run.source),
		)
		.replacen("<body>", "<body onload=\"window.print()\">", 1);
		let page = tempfile::Builder::new()
			.prefix("sieben-output-")
			.suffix(".html")
			.tempfile_in(epi_data::pages::folder())
			.and_then(|mut f| {
				f.write_all(html.as_bytes()).map(|()| f.into_temp_path())
			});
		match page {
			Ok(page) => {
				self.status = open_with_desktop(&page);
				self.print_pages.push(page);
			}
			Err(e) => {
				self.status =
					format!("Could not prepare the output for printing: {e}")
			}
		}
	}

	/// Save the output as a web page at `written`, titled by its file name
	/// (`--save-output`).
	pub(super) fn save_output_to(&mut self, written: &str) -> bool {
		let mut report = SaveReport {
			format: Format::WebPage,
			path: written.to_string(),
			..Default::default()
		};
		report.front.title = self.program_name();
		self.save_report(&report)
	}

	pub(super) fn graph_image(
		ui: &egui::Ui,
		n: usize,
		chart: &epi_graph::Chart,
		run_id: u64,
	) -> egui::Image<'static> {
		let dark = ui.visuals().dark_mode;
		let theme = if dark { epi_graph::Theme::Dark } else { epi_graph::Theme::Light };
		let uri = format!(
			"bytes://graph-{}-{n}-{}.svg",
			run_id,
			if dark { "dark" } else { "light" }
		);
		// built once: a map with its street tiles is large
		if ui.ctx().try_load_bytes(&uri).is_ok() {
			return egui::Image::new(uri);
		}
		let svg = epi_graph::svg(chart, theme, 900.0, 480.0);
		egui::Image::from_bytes(uri, svg.into_bytes())
	}
}

/// The chosen size (an index into GRAPH_SIZES), remembered between runs.
pub(super) fn graph_size(ctx: &egui::Context) -> usize {
	ctx.data_mut(|d| *d.get_persisted_mut_or::<usize>(graph_size_id(), 1))
		.min(GRAPH_SIZES.len() - 1)
}

/// A graph's width in an Output pane this wide, at a size of GRAPH_SIZES.
pub(super) fn graph_width(pane: f32, size: usize) -> f32 {
	(pane - 24.0).min(GRAPH_SIZES[size].1).max(240.0)
}

/// The Output bar's Graph size menu: one button, so the bar stays short.
pub(super) fn graph_size_menu(ui: &mut egui::Ui) {
	let now = graph_size(ui.ctx());
	ui.menu_button(tr("Graph size"), |ui| {
		for (i, (label, _)) in GRAPH_SIZES.iter().enumerate() {
			if ui.selectable_label(i == now, tr(label)).clicked() {
				ui.ctx().data_mut(|d| d.insert_persisted(graph_size_id(), i));
				ui.close();
			}
		}
	})
	.response
	.on_hover_text(tr("How wide graphs and maps are drawn in Output"));
}

pub(super) fn esc(t: &str) -> String {
	t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub(super) fn program_print_page(program: &str, path: &str) -> std::io::Result<tempfile::TempPath> {
	use std::io::Write;
	let name = epi_ui::files::file_name(path, "Analysis program");
	let mut page = tempfile::Builder::new()
		.prefix("sieben-program-")
		.suffix(".html")
		.tempfile_in(epi_data::pages::folder())?;
	write!(
		page,
		r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>{0}</title>
<style>body {{ font: 11pt sans-serif }} h1 {{ font-size: 14pt }}
pre {{ white-space: pre-wrap; overflow-wrap: anywhere; tab-size: 4 }}</style>
</head><body onload="window.print()"><h1>{0}</h1><pre><code>{1}</code></pre></body></html>"#,
		esc(&name),
		esc(program)
	)?;
	Ok(page.into_temp_path())
}

/// On paper: a table, a listing or a graph is kept whole on one page when it
/// fits; a heading or a "Ran lines" note stays with what follows it; the
/// hidden plain-text copies and the program are left off.
pub(super) const PRINT_CSS: &str = "@media print {\n  body { background:#fff; max-width:none; margin:0; padding:0; }\n  pre { overflow:visible; white-space:pre-wrap; }\n  pre, table, figure, .out, tr { break-inside:avoid; page-break-inside:avoid; }\n  h1, h2, h3, h4, .note { break-after:avoid; page-break-after:avoid; }\n  figure svg { max-height:23cm; }\n  details { display:none; }\n}\n";

/// The output as a web page with only a title.
pub(super) fn output_html(
	title: &str,
	blocks: &[Block],
	graphs: &[epi_graph::Chart],
	program: &str,
) -> String {
	let front = Front { title: title.into(), ..Default::default() };
	output_page(&front, blocks, graphs, program)
}

/// The output as a standalone web page: results, graphs (light theme) and
/// the program at the end.
pub(super) fn output_page(
	front: &Front,
	blocks: &[Block],
	graphs: &[epi_graph::Chart],
	program: &str,
) -> String {
	let mut body = String::new();
	for b in blocks {
		match b {
			Block::Frequency(t, plain) => {
				if !t.web_table {
					body.push_str(&format!(
						"<pre>{}</pre>\n",
						esc(plain.trim_end())
					));
					continue;
				}
				body.push_str("<div class=\"out\">");
				body.push_str(&t.html_table());
				body.push_str(&format!(
					"</div><details><summary>Plain text</summary><pre>{}</pre></details>",
					esc(plain)
				));
			}
			Block::Text(t) => {
				body.push_str(&format!("<pre>{}</pre>\n", esc(t.trim_end())))
			}
			Block::Timing(t) => body.push_str(&format!(
				"<pre class=\"timing\">{}</pre>\n",
				esc(t.trim_end())
			)),
			Block::Typeout { html, .. } => body.push_str(&format!("{html}\n")),
			Block::Note(t) => {
				body.push_str(&format!("<p class=\"note\">{}</p>\n", esc(t)))
			}
			Block::Heading(t) => body.push_str(&format!("<h3>{}</h3>\n", esc(t))),
			Block::Error(e) => body
				.push_str(&format!("<p class=\"error\">Error: {}</p>\n", esc(e))),
			Block::Graph(n) => {
				if let Some(c) = graphs.get(*n) {
					body.push_str(&format!(
						"<figure>{}</figure>\n",
						epi_graph::svg(
							c,
							epi_graph::Theme::Light,
							900.0,
							480.0
						)
					));
				}
			}
		}
	}
	let (title, program) = (esc(front.title.trim()), esc(program.trim_end()));
	let mut top = String::new();
	for (class, line) in [("subtitle", front.subtitle.trim()), ("byline", &front.byline())] {
		if !line.is_empty() {
			top += &format!("<p class=\"{class}\">{}</p>\n", esc(line));
		}
	}
	format!(
		"<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title}</title>\n<style>\nbody {{ background:#fcfcfb; color:#0b0b0b; font-family: 'Noto Sans', sans-serif; max-width: 980px; margin: 24px auto; padding: 0 16px; }}\nh1 {{ font-family: 'Noto Sans', sans-serif; font-weight:600; font-size: 22px; }}\npre {{ font-size: 13px; line-height: 1.35; overflow-x: auto; }}\nfigure {{ margin: 12px 0; }} figure svg {{ max-width: 100%; height: auto; }}\nh3 {{ white-space: pre-wrap; overflow-wrap: anywhere; }}\n.subtitle {{ font-size: 17px; }} .byline {{ color:#66645e; }}\n.note {{ color:#66645e; font-size: 12px; border-top: 1px solid #e1e0d9; padding-top: 6px; }}\n.timing {{ color:#66645e; }}\n.error {{ color:#c0392b; }}\ndetails {{ color:#52514e; margin-top: 24px; }}\n{PRINT_CSS}</style></head><body>\n<h1>{title}</h1>\n{top}{body}<details><summary>Program</summary><pre>{program}</pre></details>\n</body></html>\n"
	)
}

impl App {
	/// One block of output: text, a table, a note, an error or a graph.
	pub(super) fn show_block(
		ui: &mut egui::Ui,
		b: &Block,
		graphs: &[epi_graph::Chart],
		run_id: u64,
	) {
		match b {
			Block::Text(t) => wide_or_plain_text(ui, t),
			// drawn by the Output panel, which can scroll to it
			Block::Heading(t) => {
				ui.label(egui::RichText::new(t).monospace().strong());
			}
			Block::Timing(t) => {
				ui.label(egui::RichText::new(t.trim_end()).monospace().weak());
			}
			Block::Typeout { html: _, plain } => {
				// a paragraph of a report is longer than the pane is wide
				let width = ui.clip_rect().width() - 24.0;
				ui.scope(|ui| {
					ui.set_max_width(width.max(240.0));
					let text =
						egui::RichText::new(plain.trim_end()).monospace();
					ui.add(egui::Label::new(text).wrap());
				});
			}
			Block::Frequency(t, plain) => {
				ui.push_id(t.range.start, |ui| {
					epi_ui::report(
						ui,
						&t.rows,
						t.missing,
						plain,
						&t.header_rows,
						tr(&t.tail),
						&t.statistic,
					)
				});
			}
			Block::Error(e) => {
				ui.colored_label(
					ui.visuals().error_fg_color,
					format!("Error: {e}"),
				);
			}
			Block::Note(t) => {
				ui.add_space(4.0);
				ui.separator();
				ui.label(egui::RichText::new(t).small().weak());
			}
			Block::Graph(n) => {
				if let Some(chart) = graphs.get(*n) {
					let img = Self::graph_image(ui, *n, chart, run_id);
					// the visible pane, not the scrollable width, up to the
					// size chosen in the Output bar
					let w = graph_width(
						ui.clip_rect().width(),
						graph_size(ui.ctx()),
					);
					let response = ui.add(img.fit_to_exact_size(egui::vec2(
						w,
						w * 480.0 / 900.0,
					)));
					epi_ui::map::chart_hover(response, chart);
				}
			}
		}
	}

	/// "Output", then Save report and Clear, then links to the last saved
	/// report and its folder.
	pub(super) fn output_header(&mut self, ui: &mut egui::Ui) {
		epi_ui::section(ui, tr("Output"));
		let latest = self.history.len();
		if ui.add_enabled(self.viewed_run > 0, egui::Button::new(tr("Back"))).clicked() {
			self.viewed_run -= 1;
		}
		if ui.add_enabled(self.viewed_run < latest, egui::Button::new(tr("Next"))).clicked()
		{
			self.viewed_run += 1;
		}
		let history_button = ui.button(tr("History"));
		let mut popup = egui::Popup::menu(&history_button);
		if self.history_example {
			popup = popup.open(true);
		}
		popup.show(|ui| {
			egui::ScrollArea::vertical()
				.max_height(320.0)
				.show(ui, |ui| self.history_items(ui));
		});
		self.bookmark_button(ui);
		self.jump_menu(ui);
		if self.viewed_output().0.iter().any(|b| matches!(b, Block::Graph(_))) {
			graph_size_menu(ui);
		}
		if !self.viewed_output().0.is_empty() {
			self.output_actions(ui);
		}
		self.saved_page(ui);
	}

	/// Bookmark marks the result shown and asks what to call it; History then
	/// lists it first, under that name (Epi Info 7's Bookmark).
	fn bookmark_button(&mut self, ui: &mut egui::Ui) {
		let Some((id, did)) = self.viewed_output().2.map(|run| (run.id, run.did.clone()))
		else {
			return;
		};
		let marked = self.bookmarks.get(&id);
		let hint = match marked {
			Some(name) => tr("Bookmarked as {name}").replace("{name}", name),
			None => {
				tr("Give this result a name, to find it again under History").into()
			}
		};
		let button = egui::Button::new(tr("Bookmark")).selected(marked.is_some());
		let button = ui.add(button).on_hover_text(hint);
		if button.clicked() {
			self.bookmarks.entry(id).or_insert_with(|| did.clone());
		}
		egui::Popup::from_toggle_button_response(&button)
			.close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
			.show(|ui| self.bookmark_name(ui, id, &did, button.clicked()));
	}

	/// The box for a bookmark's name. `opened`: it has just been opened.
	fn bookmark_name(&mut self, ui: &mut egui::Ui, id: u64, did: &str, opened: bool) {
		let Some(name) = self.bookmarks.get_mut(&id) else { return };
		ui.label(tr("Name of this result"));
		let mut text = egui::TextEdit::singleline(name).desired_width(280.0).show(ui);
		if opened {
			// the whole name is chosen, so typing replaces it
			use egui::text::{CCursor, CCursorRange};
			let end = CCursor::new(name.chars().count());
			text.state
				.cursor
				.set_char_range(Some(CCursorRange::two(CCursor::default(), end)));
			text.state.store(ui.ctx(), text.response.id);
			text.response.request_focus();
		}
		let left = text.response.lost_focus();
		if left && name.trim().is_empty() {
			*name = did.into();
		}
		let note = tr("It stands first under History until you close Analysis.");
		ui.label(egui::RichText::new(note).small().weak());
		ui.horizontal(|ui| {
			let enter = left && ui.input(|i| i.key_pressed(egui::Key::Enter));
			if ui.button(tr("Done")).clicked() || enter {
				ui.close();
			}
			if ui.button(tr("Remove")).clicked() {
				self.bookmarks.remove(&id);
				ui.close();
			}
		});
	}

	/// "Jump to" one command's result, when there are several.
	pub(super) fn jump_menu(&mut self, ui: &mut egui::Ui) {
		let headings: Vec<(usize, String)> = self
			.viewed_output()
			.0
			.iter()
			.enumerate()
			.filter_map(|(k, b)| match b {
				Block::Heading(t) => Some((k, t.clone())),
				_ => None,
			})
			.collect();
		if headings.len() < 2 {
			return;
		}
		ui.menu_button(tr("Jump to"), |ui| {
			for (k, h) in &headings {
				if ui.button(egui::RichText::new(h).monospace()).clicked() {
					self.jump_to = Some(*k);
					ui.close();
				}
			}
		})
		.response
		.on_hover_text(tr("Go to one command's result in this run"));
	}

	/// Print, save or clear the results shown.
	pub(super) fn output_actions(&mut self, ui: &mut egui::Ui) {
		if ui.button(tr("Print"))
			.on_hover_text(tr("Results and graphs, printed from your browser"))
			.clicked()
		{
			self.print_output();
		}
		if ui.button(tr("Save report…"))
			.on_hover_text(tr(
				"Results and graphs with a title and author: Word, web page or Markdown",
			))
			.clicked()
		{
			self.save_as = Some(self.new_report());
		}
		if ui.add_enabled(self.running.is_none(), egui::Button::new(tr("Clear"))).clicked()
		{
			self.archive_output(false);
		}
	}

	/// The report saved last, with ways to open it.
	pub(super) fn saved_page(&mut self, ui: &mut egui::Ui) {
		if let Some(f) = self.last_saved.clone() {
			ui.separator();
			let name = f
				.file_name()
				.map(|n| n.to_string_lossy().to_string())
				.unwrap_or_default();
			ui.label(egui::RichText::new(format!("Saved: {name}")).small().weak())
				.on_hover_text(f.display().to_string());
			if ui.small_button(tr("Open"))
				.on_hover_text(tr("Open it in Word, the browser or an editor"))
				.clicked()
			{
				self.status = open_with_desktop(&f);
			}
			if ui.small_button(tr("Open folder"))
				.on_hover_text(
					f.parent()
						.map(|p| p.display().to_string())
						.unwrap_or_default(),
				)
				.clicked()
			{
				self.status = open_with_desktop(f.parent().unwrap_or(&f));
			}
		}
	}

	pub(super) fn history_items(&mut self, ui: &mut egui::Ui) {
		let runs = self
			.history
			.iter()
			.map(|page| &page.run)
			.enumerate()
			.chain(self.latest_run.iter().map(|run| (self.history.len(), run)));
		if self.history.is_empty() && self.latest_run.is_none() {
			ui.label(tr("No runs yet."));
		}
		// bookmarked first, then newest first
		let mut runs: Vec<_> = runs.rev().collect();
		runs.sort_by_key(|(_, run)| !self.bookmarks.contains_key(&run.id));
		let marked = self.bookmarks.len();
		let mut chosen = None;
		for (n, (index, run)) in runs.into_iter().enumerate() {
			let name =
				self.bookmarks.get(&run.id).filter(|name| !name.trim().is_empty());
			if n == marked && n > 0 {
				ui.separator();
			}
			let text = match name {
				Some(name) => egui::RichText::new(name).strong(),
				None => run.title().into(),
			};
			if ui.selectable_label(index == self.viewed_run, text)
				.on_hover_text(run.title())
				.clicked()
			{
				chosen = Some(index);
			}
		}
		if let Some(index) = chosen {
			self.viewed_run = index;
			ui.close();
		}
	}

	/// The results; `jump`: scroll to that block.
	pub(super) fn show_blocks(
		ui: &mut egui::Ui,
		blocks: &[Block],
		graphs: &[epi_graph::Chart],
		run_id: u64,
		jump: Option<usize>,
	) {
		for (k, b) in blocks.iter().enumerate() {
			if matches!(b, Block::Heading(_)) {
				ui.add_space(epi_ui::fonts::SPACE_L);
			}
			let top = ui.cursor().min;
			Self::show_block(ui, b, graphs, run_id);
			if jump == Some(k) {
				// the top of the block, at the left edge
				let at = egui::Rect::from_min_size(top, egui::vec2(1.0, 1.0));
				ui.scroll_to_rect(at, Some(egui::Align::Min));
			}
		}
	}

	/// Centre: the output.
	pub(super) fn output_panel(&mut self, ui: &mut egui::Ui) {
		egui::CentralPanel::default().show(ui, |ui| {
			ui.horizontal_wrapped(|ui| self.output_header(ui));
			ui.separator();
			ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
			let jump = self.jump_to.take();
			let (blocks, graphs, run) = self.viewed_output();
			let run_id = run.map_or(0, |run| run.id);
			// each run opens at its first result (not scrolled past it)
			egui::ScrollArea::both().id_salt(run_id).auto_shrink(false).show(
				ui,
				|ui| {
					if blocks.is_empty() {
						ui.label(
						egui::RichText::new(tr("Results appear here when the program runs.")).weak(),
					);
					}
					Self::show_blocks(ui, blocks, graphs, run_id, jump);
				},
			);
		});
	}
}

pub(super) fn timing_option(ui: &mut egui::Ui, status: &mut String) {
	let mut defaults = epi_ui::settings::Defaults::load();
	if !ui.checkbox(&mut defaults.timing, tr("Show time per command")).changed() {
		return;
	}
	if let Err(error) = defaults.save() {
		*status = tr("Could not save defaults: {error}")
			.replace("{error}", &error.to_string());
	}
}

/// A result wider than the window (LIST of many columns) gets a box of its
/// own with its scroll bars right under it: drag the rows or use
/// Shift+wheel to move sideways, instead of hunting for the bar under
/// thousands of rows. Narrow results stay as plain text.
pub(super) fn wide_or_plain_text(ui: &mut egui::Ui, t: &str) {
	if text_width(ui, t) <= ui.available_width() {
		mono_text(ui, t);
		return;
	}
	ui.label(egui::RichText::new(tr(
		"Wide result: drag it, or use Shift+wheel, to see the columns on the right.",
	))
	.small()
	.weak());
	// as high as the output pane, less the command and the hint above the box
	let height = (ui.clip_rect().height() - 110.0).max(200.0);
	egui::Frame::group(ui.style()).show(ui, |ui| {
		egui::ScrollArea::both()
			.id_salt(("wide-result", t.as_ptr() as usize))
			.max_height(height)
			// not only what is left of the pane under the earlier results
			.min_scrolled_height(height)
			.auto_shrink([false, true])
			// by default only a touch screen drags the contents
			.scroll_source(egui::containers::scroll_area::ScrollSource::ALL)
			.show(ui, |ui| {
				// plain text here, so a drag moves the result instead of selecting
				ui.style_mut().interaction.selectable_labels = false;
				mono_text(ui, t);
			});
	});
}

/// How wide the longest line of monospace text is.
fn text_width(ui: &egui::Ui, t: &str) -> f32 {
	let char_w = ui
		.fonts_mut(|f| f.glyph_width(&egui::TextStyle::Monospace.resolve(ui.style()), '0'));
	t.lines().map(|l| l.chars().count()).max().unwrap_or(0) as f32 * char_w
}

/// Monospace output. A long result (a LIST of every record) is drawn
/// 200 lines at a time, and only the parts on screen: the rest just keep
/// their place, so the window stays quick to scroll.
pub(super) fn mono_text(ui: &mut egui::Ui, t: &str) {
	const CHUNK: usize = 200;
	let t = t.trim_end();
	let label = |ui: &mut egui::Ui, s: &str| {
		ui.add(egui::Label::new(egui::RichText::new(s).monospace()).extend());
	};
	if t.len() < 20_000 {
		label(ui, t);
		return;
	}
	let row = ui.text_style_height(&egui::TextStyle::Monospace);
	ui.vertical(|ui| {
		ui.spacing_mut().item_spacing.y = 0.0;
		let mut rest = t;
		while !rest.is_empty() {
			let end = rest
				.match_indices('\n')
				.nth(CHUNK - 1)
				.map_or(rest.len(), |(i, _)| i);
			let (chunk, tail) = rest.split_at(end);
			rest = tail.strip_prefix('\n').unwrap_or(tail);
			let h = chunk.split('\n').count() as f32 * row;
			// Up and down only: moved to the right, a part is still on screen
			// though its left edge is not. A part not drawn keeps its width
			// too, or the result would jump back to the left.
			let top = ui.cursor().min.y;
			if ui.clip_rect().y_range().intersects(egui::Rangef::new(top, top + h)) {
				label(ui, chunk);
			} else {
				ui.allocate_space(egui::vec2(text_width(ui, chunk), h));
			}
		}
	});
}

/// Where each command's output starts, its line and its heading (the command's first
/// line, as written): only commands that printed something, so DEFINE or
/// ASSIGN add no empty headings. Offsets before `from` (earlier runs) are
/// skipped.
pub(super) fn command_headings(
	output: &str,
	from: usize,
	starts: &[(usize, usize)],
	source: &str,
) -> Vec<(usize, usize, String)> {
	let mut out = Vec::new();
	for (k, &(at, line)) in starts.iter().enumerate() {
		let end = starts.get(k + 1).map_or(output.len(), |n| n.0);
		if at < from || output.get(at..end).is_none_or(|t| t.trim().is_empty()) {
			continue;
		}
		let text: String = source
			.lines()
			.nth(line.saturating_sub(1))
			.unwrap_or_default()
			.trim()
			.chars()
			.take(80)
			.collect();
		if !text.is_empty() {
			out.push((at, line, text));
		}
	}
	out
}

pub(super) fn append_output(blocks: &mut Vec<Block>, output: &str) {
	let mut text = String::new();
	for line in output.lines() {
		let n = line
			.trim()
			.strip_prefix("[graph ")
			.and_then(|r| r.split(':').next())
			.and_then(|n| n.parse::<usize>().ok());
		match n {
			Some(n) if n > 0 => {
				if !text.trim().is_empty() {
					blocks.push(Block::Text(std::mem::take(&mut text)));
				}
				text.clear();
				blocks.push(Block::Graph(n - 1));
			}
			_ => {
				text.push_str(line);
				text.push('\n');
			}
		}
	}
	if !text.trim().is_empty() {
		blocks.push(Block::Text(text));
	}
}
