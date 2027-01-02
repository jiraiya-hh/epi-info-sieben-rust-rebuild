// a window program on Windows: no console window beside it
#![cfg_attr(windows, windows_subsystem = "windows")]
//! The start window: one place to open every tool, as in Epi Info 7.
//!
//! Replaces `Epi.Windows.Menu` (the `EpiInfo.exe` main window). Each button
//! starts a separate process, so a tool that fails never takes the
//! others with it, and each can still be opened on its own.

mod news;
mod renew;

use eframe::egui;
use epi_ui::icons::{self, Icon, Size};
use epi_ui::lang::tr;
use std::path::{Path, PathBuf};

/// A tool on the start window.
struct Tool {
	title: &'static str,
	what: &'static str,
	command: &'static str,
	args: &'static [&'static str],
}

/// In the order of Epi Info 7's main menu: Create Forms, Enter Data,
/// Analyze Data (Classic, Visual Dashboard), Create Maps; then StatCalc,
/// which Epi Info 7 keeps in its menus.
const TOOLS: [Tool; 6] = [
	Tool {
		title: "Create Forms",
		what: "Design questions, pages and checks for a form.",
		command: "epi-enter",
		args: &["--design"],
	},
	Tool {
		title: "Enter Data",
		what: "Type records, browse them and search the data.",
		command: "epi-enter",
		args: &[],
	},
	Tool {
		title: "Classic Analysis",
		what: "Run READ, FREQ, TABLES, MEANS and more.",
		command: "epi-analysis",
		args: &[],
	},
	Tool {
		title: "Visual Dashboard",
		what: "Tables and charts as cards on one page.",
		command: "epi-dashboard",
		args: &[],
	},
	Tool {
		title: "Create Maps",
		what: "Map data by area shading or by points.",
		command: "epi-dashboard",
		args: &["--map"],
	},
	Tool {
		title: "StatCalc",
		what: "Sample size, summary tables and child growth.",
		command: "epi-statcalc",
		args: &[],
	},
];

/// What the Credits window says (NOTICE has the full terms).
const CREDITS: &[(&str, &str)] = &[
	(
		"Epi Info 7, by CDC",
		"Sieben is an independent rebuild of Epi Info 7 Community Edition by the U.S. Centers for Disease Control and Prevention (Apache License 2.0). Its behaviour and sample projects come from CDC's source. CDC did not make, endorse or support Sieben. Epi Info™ is a CDC trademark; its logo and artwork are not used.",
	),
	(
		"The egrets",
		"The egret icon and the one-line egret that writes \"epi\" were drawn by Sieben's owner with Gemini, Google's AI.",
	),
	(
		"Icons",
		"The icons on this page are from Lucide (lucide.dev), ISC License; the code icon from Feather, MIT License.",
	),
	(
		"Fonts",
		"Selawik, by Microsoft, and Noto Sans and Noto Sans Myanmar, by Google: all under the SIL Open Font License 1.1.",
	),
	(
		"Growth references",
		"WHO Child Growth Standards and the CDC 2000 growth charts, each under its own terms (WHO-NOTICE.txt, CDC-2000-NOTICE.txt).",
	),
	(
		"Checked against",
		"R and its packages, and CDC's own Epi Info 7 code, for every statistic.",
	),
];

/// The short guide, built into the program so it works offline.
struct App {
	status: String,
	/// When `status` said a tool was started (cleared a few seconds later).
	started_at: Option<std::time::Instant>,
	/// The tools this window started while they run.
	children: Vec<(&'static str, std::process::Child)>,
	shot: Option<epi_ui::shot::Shot>,
	/// The Credits window is open.
	credits: bool,
	news: news::News,
	/// The window has been given room for the news line.
	room_for_news: bool,
	/// The text size (zoom) the window was last given room for.
	sized: Option<f32>,
	/// The text size of the last frame: the window's size is only known in
	/// the new points one frame after a change.
	seen: Option<f32>,
}

/// Full start-page cards (1 : φ², two golden rectangles) and the gap between.
const TILE_W: f32 = 272.0;
/// Fit the wanted client height and window frame above the Windows taskbar.
#[cfg(any(target_os = "windows", test))]
fn start_position(
	outer: Option<egui::Rect>,
	inner: Option<egui::Rect>,
	monitor_height: f32,
	wanted_height: f32,
) -> Option<egui::Pos2> {
	let outer = outer?;
	if !(0.0..monitor_height).contains(&outer.min.y) {
		return None;
	}
	let frame_height = inner.map_or(32.0, |inner| (outer.height() - inner.height()).max(0.0));
	let top = (monitor_height - 56.0 - wanted_height - frame_height).max(0.0);
	(outer.min.y > top).then(|| egui::pos2(outer.min.x, top))
}

/// The start window: two tile rows and the Analyze Data band. Recent files
/// are in each tool, as in Epi Info 7 (READ, Dashboard's Recent, Enter).
const START_SIZE: egui::Vec2 = egui::vec2(720.0, 590.0);
/// What the news line adds, so that the tiles keep their size.
const NEWS_H: f32 = 36.0;
const TILE_H: f32 = 96.0;
const TILE_GAP: f32 = 16.0;
/// Widest the title column grows: the card grid, so the title and the
/// cards share one left edge.
const HOME_MAX: f32 = 2.0 * TILE_W + TILE_GAP;
/// A slim tile in a shorter window: still the title and its description.
const SLIM_H: f32 = 72.0;
const SLIM_GAP: f32 = 8.0;

/// How the start window shows its tools, by the room it has.
#[derive(Clone, Copy, PartialEq)]
enum Look {
	Tiles,
	Slim,
	Buttons,
}

impl App {
	fn new(shot: Option<PathBuf>) -> App {
		App {
			status: String::new(),
			started_at: None,
			children: Vec::new(),
			shot: shot.map(epi_ui::shot::Shot::new),
			credits: false,
			news: Default::default(),
			room_for_news: false,
			sized: None,
			seen: None,
		}
	}

	fn start(&mut self, t: &Tool) {
		let args: Vec<String> = t.args.iter().map(|a| a.to_string()).collect();
		// a tool already open: don't start a second copy that hides behind
		// the first
		// Maps and Dashboard use the same command but need separate windows.
		let key = t.title;
		self.children.retain_mut(|(_, c)| matches!(c.try_wait(), Ok(None)));
		let open = self.children.iter_mut().find(|(running, _)| *running == key);
		if let Some((_, child)) = open {
			epi_ui::launch::to_front(child);
			self.status = format!(
				"{} is already open; its window comes to the front.",
				t.title
			);
			self.started_at = Some(std::time::Instant::now());
			return;
		}
		self.status = match epi_ui::launch::launch_child(t.command, &args) {
			Ok(child) => {
				self.children.push((key, child));
				format!("Started {}. Its window opens in a moment.", t.title)
			}
			Err(e) => e,
		};
		self.started_at = Some(std::time::Instant::now());
	}

	fn screenshot_step(&mut self, ctx: &egui::Context) {
		if let Some(shot) = &mut self.shot {
			shot.step(ctx, 12, true);
		}
	}

	fn help_menu(&mut self, ui: &mut egui::Ui) {
		ui.menu_button(tr("Help"), |ui| {
			epi_ui::options::about_item(ui);
			if ui.button(tr("Credits")).clicked() {
				self.credits = true;
				ui.close();
			}
			if let Some(said) = epi_ui::options::guide_items(ui) {
				self.status = said;
			}
			if ui.button(tr("Report a problem")).clicked() {
				epi_ui::report::problem(ui.ctx());
				ui.close();
			}
		});
	}

	/// The bottom bar: keep long status text whole by giving it its own line.
	/// It is as small as the words on the tiles, because the tiles come first.
	fn status_bar(&mut self, ui: &mut egui::Ui) {
		let small = egui::TextStyle::Small.resolve(ui.style());
		let styles = &mut ui.style_mut().text_styles;
		styles.insert(egui::TextStyle::Body, small.clone());
		styles.insert(egui::TextStyle::Button, small);
		// one line: the buttons on the right, the note shortened (…) to fit;
		// only a very narrow window stacks them
		if ui.available_width() < 480.0 {
			ui.horizontal_wrapped(|ui| self.status_tools(ui));
			self.status_label(ui);
			return;
		}
		ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
			self.status_tools(ui);
			self.status_label(ui);
		});
	}

	fn status_text(&self) -> &str {
		if self.status.is_empty() {
			tr("Independent rebuild — not made or supported by CDC.")
		} else {
			&self.status
		}
	}

	fn status_tools(&mut self, ui: &mut egui::Ui) {
		epi_ui::fonts::display_menu(ui);
		ui.separator();
		self.help_menu(ui);
		if ui.button(tr("Options")).clicked() {
			epi_ui::options::open_options(ui.ctx());
		}
	}

	fn status_label(&self, ui: &mut egui::Ui) {
		let status = self.status_text();
		ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
			ui.add(egui::Label::new(egui::RichText::new(status).weak()).truncate())
				.on_hover_text(status);
		});
	}

	/// Who made what Sieben is built on: CDC's Epi Info 7, the fonts.
	fn credits_window(&mut self, ctx: &egui::Context) {
		let mut open = self.credits;
		// the start window is small: scroll what Larger text pushes out
		let room = ctx.content_rect().height() - 48.0;
		egui::Window::new("Credits")
			.open(&mut open)
			.collapsible(false)
			.resizable(false)
			.default_width(660.0)
			.default_height(room)
			.max_height(room)
			.vscroll(true)
			.show(ctx, |ui| {
				for (head, body) in CREDITS {
					ui.label(egui::RichText::new(*head).strong());
					ui.label(*body);
					ui.add_space(6.0);
				}
			});
		self.credits = open;
	}

	/// Open as compact as Epi Info 7's start window: just room for the tiles,
	/// at the start and again when Display changes the text size (Larger scales
	/// every point, so the same window would lose the descriptions).
	fn room_for_tiles(&mut self, ctx: &egui::Context) {
		if self.news.is_shown() && !self.room_for_news {
			self.room_for_news = true;
			self.sized = None;
		}
		let zoom = ctx.zoom_factor();
		let changed = self.seen.replace(zoom) != Some(zoom);
		if self.sized == Some(zoom) && !changed {
			return;
		}
		if changed {
			// size it anew even when it had this text size before
			self.sized = None;
			ctx.request_repaint();
			return;
		}
		let (inner, monitor, maximized, full) = ctx.input(|i| {
			let v = i.viewport();
			let full = v.fullscreen == Some(true);
			(v.inner_rect, v.monitor_size, v.maximized == Some(true), full)
		});
		// a full screen has room already, and shrinking it leaves black around
		if full {
			return;
		}
		let Some(monitor) = monitor else { return };
		// Wayland opens the window maximised and does not report its size:
		// un-maximise first, then size it on a later frame
		if maximized {
			ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
			return;
		}
		self.sized = Some(zoom);
		let news = if self.room_for_news { NEWS_H } else { 0.0 };
		let want = (START_SIZE + egui::vec2(0.0, news)).min(monitor * 0.95);
		if inner.is_none_or(|r| (r.size() - want).length() > 1.0) {
			ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(want));
		}
		#[cfg(target_os = "windows")]
		if let Some(pos) = start_position(
			ctx.input(|i| i.viewport().outer_rect),
			inner,
			monitor.y,
			want.y,
		) {
			ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
		}
	}

	/// The start page: the title and the tools. It is only for picking a tool;
	/// what is done with a project belongs inside the tool.
	fn home(&mut self, ui: &mut egui::Ui) {
		// one centred column: the band's label, then two tiles
		let col = ui.available_width().min(HOME_MAX);
		let margin = (ui.available_width() - col) / 2.0;
		ui.horizontal_top(|ui| {
			ui.add_space(margin);
			ui.vertical(|ui| {
				ui.set_width(col);
				self.home_column(ui);
			});
		});
	}

	/// The start page inside its column.
	fn home_column(&mut self, ui: &mut egui::Ui) {
		let short = ui.available_height() < 440.0;
		ui.add_space(if short { 4.0 } else { 12.0 });
		// the egret and the name at the top left, where Epi Info 7 has its logo
		ui.horizontal(|ui| {
			epi_ui::line_logo(ui, if short { 36.0 } else { 48.0 });
			ui.vertical(|ui| {
				ui.label(egui::RichText::new("Epi Info Sieben")
					.heading()
					.color(accent(ui)));
				ui.label(egui::RichText::new(format!(
					"{} · {}",
					tr("Epi Info 7, rebuilt in Rust"),
					env!("CARGO_PKG_VERSION")
				))
				.size(epi_ui::fonts::SMALL)
				.weak());
			});
		});
		ui.add_space(if short { 8.0 } else { epi_ui::fonts::SPACE_XL });

		self.tool_tiles(ui);
	}

	/// The tools as Epi Info 7 lays them out: two columns (Create Forms,
	/// Enter Data; Create Maps, StatCalc), then a grey
	/// "ANALYZE DATA" band with Classic and Visual Dashboard.
	fn tool_tiles(&mut self, ui: &mut egui::Ui) {
		let room = ui.available_height();
		let available_width =
			ui.available_width().min(ui.clip_rect().right() - ui.cursor().left());
		let columns = if available_width < 2.0 * TILE_W + TILE_GAP { 1 } else { 2 };
		// full cards: two rows, the Analyze Data band (label + one row) and
		let rows = if columns == 2 { 3.0 } else { 6.0 };
		// + the band: its padding above and below, its label and the gap
		// under the label (fonts::SPACE_XL / SPACE_L)
		let full_room = rows * (TILE_H + TILE_GAP) + 96.0;
		let look = if room >= full_room {
			Look::Tiles
		} else if room >= rows * (SLIM_H + SLIM_GAP) + 72.0 {
			Look::Slim
		} else {
			Look::Buttons
		};
		// small buttons always fit two across, even in a narrow window
		let (columns, width, gap) = match look {
			Look::Buttons => (2, ((available_width - 4.0) / 2.0).max(80.0), 4.0),
			_ if columns == 2 => (2, TILE_W, TILE_GAP),
			_ => (1, available_width.min(TILE_W), TILE_GAP),
		};
		let grid_width = columns as f32 * width + (columns - 1) as f32 * gap;
		let margin = ((available_width - grid_width) / 2.0).max(0.0);
		ui.horizontal_top(|ui| {
			ui.add_space(margin);
			ui.vertical(|ui| {
				ui.set_width(grid_width);
				self.tool_grid(ui, width, columns, look);
			});
		});
	}

	/// The programs' tiles in `columns` columns, with the Analyze Data ones on a
	/// coloured band. Starts the one clicked.
	fn tool_grid(&mut self, ui: &mut egui::Ui, width: f32, columns: usize, look: Look) {
		let gap = match look {
			Look::Tiles => TILE_GAP,
			Look::Slim => SLIM_GAP,
			Look::Buttons => 4.0,
		};
		let tall = match look {
			Look::Tiles => TILE_H,
			Look::Slim => SLIM_H,
			Look::Buttons => 28.0,
		};
		let compact = look == Look::Buttons;
		let mut picked = None;
		for group in [&[0, 1][..], &[4, 5][..]] {
			for row in group.chunks(columns) {
				picked = Self::tile_row(ui, row, width, tall, look).or(picked);
				ui.add_space(gap);
			}
		}
		// the band's own padding spaces it from the cards above
		ui.add_space(-gap / 2.0);
		// the Analyze Data band
		let label = egui::RichText::new(tr("Analyze Data"))
			.heading()
			.size(if compact { epi_ui::fonts::SMALL } else { epi_ui::fonts::SECTION })
			.color(accent(ui));
		let band = band_fill(ui.visuals());
		// the band runs across the whole window (no ends showing), with
		// room above the label and below the tiles so the cards breathe
		let pad = match look {
			Look::Tiles => epi_ui::fonts::SPACE_XL,
			Look::Slim => 12.0,
			Look::Buttons => 6.0,
		};
		let behind = ui.painter().add(egui::Shape::Noop);
		let top = ui.cursor().top();
		ui.add_space(pad);
		ui.vertical_centered(|ui| {
			ui.label(label);
		});
		ui.add_space(if look == Look::Tiles { epi_ui::fonts::SPACE_L } else { 4.0 });
		for (n, row) in [2, 3].chunks(columns).enumerate() {
			if n > 0 {
				ui.add_space(gap);
			}
			picked = Self::tile_row(ui, row, width, tall, look).or(picked);
		}
		ui.add_space(pad);
		let across = ui.ctx().content_rect().x_range();
		// the band ends under its tiles; a tall window shows white below it
		let rect = egui::Rect::from_x_y_ranges(across, top..=ui.cursor().top());
		ui.painter().set(behind, egui::Shape::rect_filled(rect, 0.0, band));
		if let Some(t) = picked {
			self.start(t);
		}
	}

	/// One row of two tiles (places in TOOLS); returns the tool clicked.
	fn tile_row(
		ui: &mut egui::Ui,
		row: &[usize],
		width: f32,
		height: f32,
		look: Look,
	) -> Option<&'static Tool> {
		ui.horizontal(|ui| {
			let gap = match look {
				Look::Tiles => TILE_GAP,
				Look::Slim => SLIM_GAP,
				Look::Buttons => 4.0,
			};
			ui.spacing_mut().item_spacing.x = gap;
			// a lone tile sits on the centre line, not under the left column
			let n = row.len() as f32;
			let row_width = n * width + (n - 1.0) * gap;
			let pad = (ui.available_width() - row_width) / 2.0;
			if pad > 1.0 {
				ui.add_space(pad);
			}
			let mut picked = None;
			for &i in row {
				let t = &TOOLS[i];
				let size = egui::vec2(width, height);
				let clicked = match look {
					Look::Buttons => ui
						.add_sized(
							size,
							egui::Button::new(tr(t.title)).wrap(),
						)
						.on_hover_text(tr(t.what))
						.clicked(),
					Look::Slim => Self::slim_tile(ui, t, i, size),
					Look::Tiles => Self::tile(ui, t, i, size),
				};
				if clicked {
					picked = Some(t);
				}
			}
			picked
		})
		.inner
	}

	/// A tile as on Epi Info 7's start page: a round coloured icon, the
	/// title beside it in Title Case, and a sentence below in at most two lines.
	fn tile(ui: &mut egui::Ui, t: &Tool, i: usize, size: egui::Vec2) -> bool {
		let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
		if i == 0 {
			ui.data_mut(|d| d.insert_temp(first_tile(), resp.id));
		}
		let resp = resp
			.on_hover_cursor(egui::CursorIcon::PointingHand)
			.on_hover_text(tr(t.what));
		let v = ui.visuals();
		let fill = if resp.hovered() {
			v.widgets.hovered.weak_bg_fill
		} else {
			v.extreme_bg_color
		};
		// hover or keyboard focus: the link-coloured edge (the tile keeps a
		// border in both themes); Tab reaches each tile, Enter opens it
		let stroke = if resp.has_focus() {
			egui::Stroke::new(2.0, v.hyperlink_color)
		} else if resp.hovered() {
			egui::Stroke::new(1.0, v.hyperlink_color)
		} else {
			v.widgets.noninteractive.bg_stroke
		};
		ui.painter().rect(rect, 6.0, fill, stroke, egui::StrokeKind::Inside);
		let centre = egui::pos2(rect.left() + 26.0, rect.top() + 26.0);
		tool_icon(ui, i, centre, 18.0);
		// the title in its icon's colour (deep tones: light theme only)
		let colour = if v.dark_mode { accent(ui) } else { ICONS[i].1 };
		// the title's middle level with the icon's middle; a two-line title
		// grows from there, never above the tile
		let font = egui::FontId::new(
			epi_ui::fonts::SECTION,
			egui::FontFamily::Name(epi_ui::fonts::BOLD.into()),
		);
		let wrap = rect.right() - 8.0 - (rect.left() + 52.0);
		let title = ui.painter().layout(tr(t.title).to_string(), font, colour, wrap);
		let top = (centre.y - title.size().y / 2.0).max(rect.top() + 6.0);
		let bottom = top + title.size().y;
		ui.painter().galley(egui::pos2(rect.left() + 52.0, top), title, colour);
		let weak = v.weak_text_color();
		let what = egui::RichText::new(tr(t.what)).size(epi_ui::fonts::SMALL).color(weak);
		// a two-line title pushes the description down
		let below = (bottom + 6.0).max(rect.top() + 50.0);
		// one left edge: the description under the title, not under the icon
		let text = egui::Rect::from_min_max(
			egui::pos2(rect.left() + 52.0, below),
			rect.max - egui::vec2(12.0, 8.0),
		);
		let mut child = ui.new_child(
			egui::UiBuilder::new()
				.max_rect(text)
				.layout(egui::Layout::top_down(egui::Align::LEFT)),
		);
		child.add(egui::Label::new(what).selectable(false).wrap());
		resp.clicked()
	}

	/// A low tile for a shorter window (or larger text): a smaller icon and
	/// title, with the description below as on the full tile.
	fn slim_tile(ui: &mut egui::Ui, t: &Tool, i: usize, size: egui::Vec2) -> bool {
		let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
		if i == 0 {
			ui.data_mut(|d| d.insert_temp(first_tile(), resp.id));
		}
		let resp = resp
			.on_hover_cursor(egui::CursorIcon::PointingHand)
			.on_hover_text(tr(t.what));
		let v = ui.visuals();
		let fill =
			if resp.hovered() { v.widgets.hovered.bg_fill } else { v.extreme_bg_color };
		ui.painter().rect(
			rect,
			6.0,
			fill,
			if resp.has_focus() {
				egui::Stroke::new(2.0, v.hyperlink_color)
			} else {
				v.widgets.noninteractive.bg_stroke
			},
			egui::StrokeKind::Inside,
		);
		let centre = egui::pos2(rect.left() + 24.0, rect.top() + 20.0);
		tool_icon(ui, i, centre, 14.0);
		let font =
			egui::FontId::new(15.0, egui::FontFamily::Name(epi_ui::fonts::BOLD.into()));
		ui.painter().text(
			centre + egui::vec2(24.0, 0.0),
			egui::Align2::LEFT_CENTER,
			tr(t.title),
			font,
			accent(ui),
		);
		let what = egui::RichText::new(tr(t.what))
			.size(epi_ui::fonts::SMALL)
			.color(ui.visuals().weak_text_color());
		let text = egui::Rect::from_min_max(
			egui::pos2(rect.left() + 48.0, rect.top() + 34.0),
			rect.max - egui::vec2(8.0, 2.0),
		);
		let mut child = ui.new_child(
			egui::UiBuilder::new()
				.max_rect(text)
				.layout(egui::Layout::top_down(egui::Align::LEFT)),
		);
		child.add(egui::Label::new(what).selectable(false).wrap());
		resp.clicked()
	}
}

/// The titles' colour: the theme's deep blue (light), a light blue (dark).
fn accent(ui: &egui::Ui) -> egui::Color32 {
	ui.visuals().hyperlink_color
}

/// Each tool's icon: a Lucide symbol (ISC licence, see
/// the shared icon notices) drawn on a coloured circle, in TOOLS order.
const ICONS: [(Icon, egui::Color32); 6] = [
	(Icon::Forms, egui::Color32::from_rgb(0x1F, 0x4F, 0x9A)),
	(Icon::Enter, egui::Color32::from_rgb(0xD0, 0x5A, 0x22)),
	(Icon::Classic, egui::Color32::from_rgb(0x1F, 0x4F, 0x9A)),
	(Icon::Dashboard, egui::Color32::from_rgb(0x1F, 0x4F, 0x9A)),
	(Icon::Maps, egui::Color32::from_rgb(0x1E, 0x7F, 0x8C)),
	(Icon::StatCalc, egui::Color32::from_rgb(0x3E, 0x8E, 0x41)),
];

/// A tool's round icon centred at `centre`.
fn tool_icon(ui: &egui::Ui, i: usize, centre: egui::Pos2, radius: f32) {
	let (icon, color) = ICONS[i];
	// white symbol on the tool's coloured circle, as before
	ui.painter().circle_filled(centre, radius, color);
	let size = if radius >= 18.0 { Size::Large } else { Size::Medium };
	let rect = egui::Rect::from_center_size(centre, egui::Vec2::splat(size.points()));
	icons::tinted(ui, icon, size, egui::Color32::WHITE).paint_at(ui, rect);
}

impl eframe::App for App {
	fn persist_egui_memory(&self) -> bool {
		self.shot.is_none()
	}

	#[cfg(target_os = "macos")]
	fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
		epi_ui::lifecycle::close_shortcuts(ctx);
	}

	fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
		epi_ui::options::windows_with(ui.ctx(), true, |ui| self.news.check_ui(ui));
		epi_ui::report::bar(ui, "launcher");
		let ctx = ui.ctx().clone();
		// the first Tab goes to the first tile, not to the footer's buttons
		let first_tab = ctx.memory(|m| m.focused().is_none())
			&& ctx.input(|i| i.key_pressed(egui::Key::Tab) && !i.modifiers.shift);
		self.room_for_tiles(&ctx);
		self.screenshot_step(&ctx);
		// "Started …" is news for a few seconds, then the line clears
		if let Some(at) = self.started_at {
			let left = std::time::Duration::from_secs(6).saturating_sub(at.elapsed());
			if left.is_zero() {
				self.status.clear();
				self.started_at = None;
			} else {
				ctx.request_repaint_after(left);
			}
		}

		egui::Panel::bottom("status")
			.frame(footer_frame(&ctx))
			.show_separator_line(false)
			.show(ui, |ui| self.status_bar(ui));
		if let Some(problem) = self.news.bar(ui, footer_frame(&ctx)) {
			self.status = problem;
		}
		self.credits_window(&ctx);

		egui::CentralPanel::default().show(ui, |ui| self.home(ui));
		let first = ctx.data(|d| d.get_temp::<egui::Id>(first_tile()));
		if let Some(tile) = first.filter(|_| first_tab) {
			ctx.memory_mut(|m| m.request_focus(tile));
		}
	}
}

/// Where the first tile's id is kept for the first Tab.
fn first_tile() -> egui::Id {
	egui::Id::unique("first-tile")
}

/// Epi Info 7's band grey (#E6E7E8) in light mode: the Analyze Data band,
/// Recent projects and the footer.
fn band_fill(v: &egui::Visuals) -> egui::Color32 {
	if v.dark_mode {
		// a step lighter than the page (27) so the zone still reads
		egui::Color32::from_gray(40)
	} else {
		egui::Color32::from_rgb(0xE6, 0xE7, 0xE8)
	}
}

fn footer_frame(ctx: &egui::Context) -> egui::Frame {
	egui::Frame::side_top_panel(&ctx.global_style())
		.fill(band_fill(&ctx.global_style().visuals))
}

/// What this program opens as: it holds the start window and the tools.
#[derive(Debug, PartialEq)]
enum Window {
	Start,
	Enter,
	Analysis,
	Dashboard,
	StatCalc,
}

fn tool(name: &str) -> Option<Window> {
	match name {
		"epi-enter" => Some(Window::Enter),
		"epi-analysis" => Some(Window::Analysis),
		"epi-dashboard" => Some(Window::Dashboard),
		"epi-statcalc" => Some(Window::StatCalc),
		_ => None,
	}
}

/// Which window to open, and the arguments left for it. The name of a link
/// (epi-enter) selects the tool, else the first argument does. After a link,
/// even a file called epi-enter is a file.
fn dispatch(mut args: impl Iterator<Item = String>) -> (Window, impl Iterator<Item = String>) {
	let program = args.next().unwrap_or_default();
	let name = Path::new(&program).file_name().and_then(|s| s.to_str()).unwrap_or("");
	let mut args = args.peekable();
	if let Some(window) = tool(name.strip_suffix(".exe").unwrap_or(name)) {
		return (window, args);
	}
	if let Some(window) = args.peek().and_then(|s| tool(s)) {
		args.next();
		return (window, args);
	}
	(Window::Start, args)
}

fn main() -> eframe::Result {
	let (window, args) = dispatch(std::env::args());
	match window {
		Window::Enter => enter::run(args),
		Window::Analysis => analysis::run(args),
		Window::Dashboard => dashboard::run(args),
		Window::StatCalc => statcalc::run(args),
		Window::Start => start(args),
	}
}

fn start(mut args: impl Iterator<Item = String>) -> eframe::Result {
	let portable = epi_ui::portable::setup();
	epi_ui::crash::install("launcher");
	let (mut shot, mut theme, mut credits) = (None, None, false);
	let (mut about, mut prefs) = (false, false);
	while let Some(a) = args.next() {
		match a.as_str() {
			"--screenshot" => shot = args.next().map(PathBuf::from),
			// --credits: the Credits window open (for screenshots)
			"--credits" => credits = true,
			"--about" => about = true,
			"--options" => prefs = true,
			"--theme" => theme = epi_ui::fonts::theme_option(args.next().as_deref()),
			_ => {}
		}
	}
	let options = eframe::NativeOptions {
		viewport: epi_ui::viewport()
			.with_title("Epi Info Sieben")
			// a compact start window, as Epi Info 7's: no maximise, so the
			// desktop does not stretch it to fill the screen
			.with_inner_size(START_SIZE)
			.with_min_inner_size([420.0, 420.0])
			// On a Mac the green button also leaves full screen.
			.with_maximize_button(cfg!(target_os = "macos")),
		persist_window: false,
		persistence_path: epi_ui::portable::settings(&portable, "launcher"),
		..epi_ui::lifecycle::native_options()
	};
	eframe::run_native(
		"EpiInfo",
		options,
		Box::new(move |cc| {
			epi_ui::fonts::install(&cc.egui_ctx);
			epi_ui::lifecycle::started(&cc.egui_ctx);
			icons::install(&cc.egui_ctx);
			if let Some(t) = theme {
				cc.egui_ctx.set_theme(t);
			}
			let mut app = App::new(shot);
			app.credits = credits;
			if app.shot.is_none() {
				app.news = news::News::start(&cc.egui_ctx);
			}
			if about {
				epi_ui::options::open_about(&cc.egui_ctx);
			}
			if prefs {
				epi_ui::options::open_options(&cc.egui_ctx);
			}
			Ok(Box::new(app))
		}),
	)?;
	epi_ui::report::clean_exit("launcher");
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn link_takes_precedence_over_the_first_argument() {
		for name in ["bin/epi-enter", "epi-enter.exe"] {
			let args = [name, "epi-analysis", "--design"].map(String::from);
			let (window, rest) = dispatch(args.into_iter());
			assert_eq!(window, Window::Enter);
			assert!(rest.eq(["epi-analysis", "--design"]));
		}
	}

	#[test]
	fn tool_name_leaves_the_file_and_options() {
		for (name, expected) in [
			("epi-enter", Window::Enter),
			("epi-analysis", Window::Analysis),
			("epi-dashboard", Window::Dashboard),
			("epi-statcalc", Window::StatCalc),
		] {
			let args = ["EpiInfoSieben.exe", name, "my file", "--theme", "dark"];
			let (window, rest) = dispatch(args.map(String::from).into_iter());
			assert_eq!(window, expected);
			assert!(rest.eq(["my file", "--theme", "dark"]));
		}
	}

	#[test]
	fn start_keeps_every_argument_unless_the_first_is_a_tool() {
		for first in ["--options", "epi-enter.exe", "./epi-enter", "epi-enter.bak"] {
			let args = ["epi-info", first, "epi-enter"].map(String::from);
			let (window, rest) = dispatch(args.into_iter());
			assert_eq!(window, Window::Start);
			assert!(rest.eq([first, "epi-enter"]));
		}
		let (window, rest) = dispatch(["epi-info".to_string()].into_iter());
		assert_eq!(window, Window::Start);
		assert_eq!(rest.count(), 0);
	}

	/// A click on Help in the start window offers the same pages as the tools.
	#[test]
	fn help_offers_the_manual() {
		let ctx = egui::Context::default();
		epi_ui::fonts::install_for_forms(&ctx);
		let mut app = App::new(None);
		let mut frame = |events: Vec<egui::Event>| {
			let screen = egui::Rect::from_min_size(
				egui::Pos2::ZERO,
				egui::vec2(800.0, 600.0),
			);
			let input = egui::RawInput {
				screen_rect: Some(screen),
				events,
				..Default::default()
			};
			let mut out = ctx.run_ui(input, |ui| app.help_menu(ui));
			out.textures_delta.clear();
			let texts = out.shapes.iter().filter_map(|s| match &s.shape {
				egui::Shape::Text(t) => {
					Some((t.galley.text().to_owned(), t.visual_bounding_rect()))
				}
				_ => None,
			});
			texts.collect::<std::collections::HashMap<_, _>>()
		};
		frame(vec![]);
		let pos = frame(vec![])[tr("Help")].center();
		let button = |pressed| egui::Event::PointerButton {
			pos,
			button: egui::PointerButton::Primary,
			pressed,
			modifiers: egui::Modifiers::NONE,
		};
		frame(vec![egui::Event::PointerMoved(pos)]);
		frame(vec![button(true)]);
		frame(vec![button(false)]);
		frame(vec![]);
		let menu = frame(vec![]);
		for item in ["User manual", "User guide", "Command reference", "Report a problem"] {
			assert!(menu.contains_key(tr(item)), "{item}: {:?}", menu.keys());
		}
	}

	#[test]
	fn start_window_moves_up_to_fit_the_wanted_size() {
		let rect = |y, height| {
			egui::Rect::from_min_size(egui::pos2(100.0, y), egui::vec2(720.0, height))
		};
		let outer = rect(280.0, 430.0);
		let inner = rect(310.0, 400.0);
		assert_eq!(start_position(Some(outer), Some(inner), 864.0, 400.0), None);
		assert_eq!(
			start_position(Some(outer), Some(inner), 864.0, 590.0),
			Some(egui::pos2(100.0, 188.0))
		);
		let zoom = 1.2;
		let scaled = |r: egui::Rect| egui::Rect::from_min_max(r.min / zoom, r.max / zoom);
		let pos = start_position(Some(scaled(outer)), Some(scaled(inner)), 720.0, 590.0)
			.unwrap();
		assert!((pos - egui::pos2(100.0 / zoom, 49.0)).length() < 0.01);
		assert_eq!(
			start_position(Some(outer), None, 600.0, 590.0),
			Some(egui::pos2(100.0, 0.0))
		);
		for outer in [None, Some(rect(-50.0, 430.0)), Some(rect(864.0, 430.0))] {
			assert_eq!(start_position(outer, Some(inner), 864.0, 590.0), None);
		}
	}

	/// Larger text: the window's size is only known in the new points one frame
	/// later, and it is that size which decides. Full screen is left alone.
	#[test]
	fn a_larger_text_size_makes_room_and_full_screen_stays() {
		let ctx = egui::Context::default();
		let mut app = App::new(None);
		let mut frame = |size: egui::Vec2, full: bool| {
			let mut input = egui::RawInput::default();
			let info = input.viewports.entry(egui::ViewportId::ROOT).or_default();
			info.inner_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size));
			info.monitor_size = Some(egui::vec2(1440.0, 900.0));
			info.fullscreen = Some(full);
			let mut out = ctx.run_ui(input, |ui| app.room_for_tiles(ui.ctx()));
			out.textures_delta.clear();
			out.viewport_output[&egui::ViewportId::ROOT].commands.iter().any(
				|c| matches!(c, egui::ViewportCommand::InnerSize(want) if *want == START_SIZE),
			)
		};
		let asked = [frame(START_SIZE, false), frame(START_SIZE, false)];
		assert_eq!(asked, [false, false], "already the right size");
		ctx.set_zoom_factor(1.2);
		// the first frame may still have the old size; the next has the new
		let asked: Vec<bool> = [START_SIZE, START_SIZE / 1.2, START_SIZE / 1.2]
			.map(|size| frame(size, false))
			.to_vec();
		assert!(asked.contains(&true), "{asked:?}");
		ctx.set_zoom_factor(1.0);
		for _ in 0..3 {
			assert!(
				!frame(egui::vec2(1440.0, 900.0), true),
				"full screen is not shrunk"
			);
		}
		for _ in 0..3 {
			frame(START_SIZE, false); // a normal window at Normal
		}
		// Larger and Normal again in full screen, then out of it and Larger
		for zoom in [1.2, 1.0] {
			ctx.set_zoom_factor(zoom);
			for _ in 0..3 {
				assert!(!frame(egui::vec2(1440.0, 900.0), true));
			}
		}
		for _ in 0..3 {
			assert!(!frame(START_SIZE, false), "back at the right size");
		}
		ctx.set_zoom_factor(1.2);
		let asked: Vec<bool> = [START_SIZE, START_SIZE / 1.2, START_SIZE / 1.2]
			.map(|size| frame(size, false))
			.to_vec();
		assert!(asked.contains(&true), "{asked:?}");
	}

	#[test]
	fn default_launcher_shows_footer_and_cards() {
		let ctx = egui::Context::default();
		epi_ui::fonts::install(&ctx);
		let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, START_SIZE);
		let mut app = App::new(None);
		ctx.set_zoom_factor(1.0);
		ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
		// two frames, as on screen: the first sizes the panels from a guess
		let mut frame = || {
			ctx.run_ui(
				egui::RawInput { screen_rect: Some(screen), ..Default::default() },
				|ui| {
					egui::Panel::bottom("status")
						.show(ui, |ui| app.status_bar(ui));
					egui::CentralPanel::default().show(ui, |ui| app.home(ui));
				},
			)
		};
		frame().textures_delta.clear();
		let mut output = frame();
		output.textures_delta.clear();
		let mut seen = 0;
		for shape in &output.shapes {
			let egui::Shape::Text(text) = &shape.shape else { continue };
			let label = text.galley.text();
			let required = [
				"Create Forms",
				"Enter Data",
				"Create Maps",
				"StatCalc",
				"Classic Analysis",
				"Visual Dashboard",
				"Independent rebuild — not made or supported by CDC.",
			];
			if !required.contains(&label) {
				continue;
			}
			seen += 1;
			let rect = text.visual_bounding_rect();
			assert!(
				shape.clip_rect.contains_rect(rect) && screen.contains_rect(rect),
				"{label}: {rect:?} outside {:?}",
				shape.clip_rect
			);
		}
		assert_eq!(seen, 7, "every tool and the note in view");
	}

	/// Larger text on a small laptop (1366 x 768) leaves about 720 x 520
	/// points: every tile still says what it is for.
	#[test]
	fn descriptions_stay_when_the_window_is_shorter() {
		for size in [START_SIZE, egui::vec2(720.0, 520.0)] {
			let ctx = egui::Context::default();
			epi_ui::fonts::install(&ctx);
			let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
			let mut app = App::new(None);
			ctx.set_zoom_factor(1.0);
			ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
			let mut frame = || {
				ctx.run_ui(
					egui::RawInput {
						screen_rect: Some(screen),
						..Default::default()
					},
					|ui| {
						egui::Panel::bottom("status")
							.show(ui, |ui| app.status_bar(ui));
						egui::CentralPanel::default()
							.show(ui, |ui| app.home(ui));
					},
				)
			};
			frame().textures_delta.clear();
			let mut output = frame();
			output.textures_delta.clear();
			for tool in &TOOLS {
				let shown = output.shapes.iter().any(|s| match &s.shape {
					egui::Shape::Text(t) if t.galley.text() == tool.what => {
						let rect = t.visual_bounding_rect();
						s.clip_rect.contains_rect(rect)
							&& screen.contains_rect(rect)
					}
					_ => false,
				});
				assert!(shown, "{} at {size:?}", tool.what);
			}
		}
	}

	#[test]
	fn compact_launcher_keeps_tool_titles_in_view() {
		let ctx = egui::Context::default();
		epi_ui::fonts::install(&ctx);
		let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(420.0, 420.0));
		let mut app = App::new(None);
		ctx.set_zoom_factor(1.0);
		ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
		// two frames, as on screen: the first sizes the panels from a guess
		let mut frame = || {
			ctx.run_ui(
				egui::RawInput { screen_rect: Some(screen), ..Default::default() },
				|ui| {
					egui::Panel::bottom("status")
						.show(ui, |ui| app.status_bar(ui));
					egui::CentralPanel::default().show(ui, |ui| app.home(ui));
				},
			)
		};
		frame().textures_delta.clear();
		let mut output = frame();
		output.textures_delta.clear();
		for label in ["StatCalc", "Visual Dashboard"] {
			let (rect, clip) = output
				.shapes
				.iter()
				.find_map(|s| match &s.shape {
					egui::Shape::Text(t)
						if t.galley.text().eq_ignore_ascii_case(label) =>
					{
						Some((t.visual_bounding_rect(), s.clip_rect))
					}
					_ => None,
				})
				.unwrap_or_else(|| panic!("{label} missing"));
			assert!(
				clip.contains_rect(rect) && screen.contains_rect(rect),
				"{label}: {rect:?} outside {clip:?}"
			);
		}
	}
}
