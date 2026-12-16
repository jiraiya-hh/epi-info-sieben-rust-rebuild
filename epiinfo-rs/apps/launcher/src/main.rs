// a window program on Windows: no console window beside it
#![cfg_attr(windows, windows_subsystem = "windows")]
//! The start window: one place to open every tool, as in Epi Info 7.
//!
//! Replaces `Epi.Windows.Menu` (the `EpiInfo.exe` main window). Each button
//! starts the program beside this one, so a tool that fails never takes the
//! others with it, and each can still be opened on its own.

use eframe::egui;
use epi_ui::icons::{self, Icon, Size};
use epi_ui::lang::tr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// A tool on the start window.
struct Tool {
	title: &'static str,
	what: &'static str,
	exe: &'static str,
	/// The macOS .app it lives in, beside this one.
	mac_app: &'static str,
	args: &'static [&'static str],
}

/// In the order of Epi Info 7's main menu: Create Forms, Enter Data,
/// Analyze Data (Classic, Visual Dashboard), Create Maps; then StatCalc and
/// nutrition, which Epi Info 7 keeps in its menus.
const TOOLS: [Tool; 7] = [
	Tool {
		title: "Create Forms",
		what: "Design questions, pages and checks for a form.",
		exe: "epi-enter",
		mac_app: "Epi Info Enter",
		args: &["--design"],
	},
	Tool {
		title: "Enter Data",
		what: "Type records, browse them and search the data.",
		exe: "epi-enter",
		mac_app: "Epi Info Enter",
		args: &[],
	},
	Tool {
		title: "Classic Analysis",
		what: "Run READ, FREQ, TABLES, MEANS and more.",
		exe: "epi-analysis",
		mac_app: "Epi Info Analysis",
		args: &[],
	},
	Tool {
		title: "Visual Dashboard",
		what: "Tables and charts as cards on one page.",
		exe: "epi-dashboard",
		mac_app: "Epi Info Dashboard",
		args: &[],
	},
	Tool {
		title: "Create Maps",
		what: "Map data by area shading or by points.",
		exe: "epi-dashboard",
		mac_app: "Epi Info Dashboard",
		args: &["--map"],
	},
	Tool {
		title: "StatCalc",
		what: "Sample size, power and summary-data calculators.",
		exe: "epi-statcalc",
		mac_app: "Epi Info StatCalc",
		args: &[],
	},
	Tool {
		title: "Nutritional Anthropometry",
		what: "Child growth scores for one visit.",
		exe: "epi-statcalc",
		mac_app: "Epi Info StatCalc",
		args: &["--anthstat"],
	},
];

/// What the Credits window says (NOTICE has the full terms).
const CREDITS: &[(&str, &str)] = &[
	(
		"Epi Info 7, by CDC",
		"Sieben is an independent rebuild of Epi Info 7 Community Edition by the U.S. Centers for Disease Control and Prevention (Apache License 2.0). Its behaviour and sample projects come from CDC's source. CDC did not make, endorse or support Sieben. Epi Info™ is a CDC trademark; its logo and artwork are not used.",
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
const GUIDE: &str = include_str!("guide.html");

/// Write the guide to the settings folder and open it in the browser.
fn open_guide() -> String {
	let dir = epi_ui::settings::dir().unwrap_or_else(std::env::temp_dir);
	let path = dir.join("guide.html");
	let _ = std::fs::create_dir_all(&dir);
	let reference = include_str!("../../../docs/commands.html");
	let guide = GUIDE.replace("../../../docs/commands.html", "commands.html");
	match std::fs::write(dir.join("commands.html"), reference)
		.and_then(|()| std::fs::write(&path, guide))
	{
		Ok(()) => epi_ui::files::open_with_desktop(&path),
		Err(e) => format!("Could not write the guide: {e}"),
	}
}

struct App {
	recent: Vec<PathBuf>,
	status: String,
	/// When `status` said a tool was started (cleared a few seconds later).
	started_at: Option<std::time::Instant>,
	/// The tools this window started while they run.
	children: Vec<(&'static str, std::process::Child)>,
	files: epi_ui::files::FileWindow,
	shot: Option<Shot>,
	/// The Credits window is open.
	credits: bool,
	/// The window was checked once for room for the full tiles.
	sized: bool,
}

/// `--screenshot out.png`: save the window as PNG, quit.
struct Shot {
	path: PathBuf,
	frames: u32,
	requested: bool,
	done: Arc<AtomicBool>,
}

/// Full start-page cards (1 : φ², two golden rectangles) and the gap between.
const TILE_W: f32 = 251.0;
/// The start window: two tile rows, the analysis row and two recent projects.
const START_SIZE: egui::Vec2 = egui::vec2(720.0, 740.0);
const TILE_H: f32 = 96.0;
const TILE_GAP: f32 = 13.0;
/// Widest the title and Recent projects column grows: the card grid, so the
/// title, the cards and Recent projects share one left edge.
const HOME_MAX: f32 = 2.0 * TILE_W + TILE_GAP;
/// A slim tile in a shorter window: icon, title and line in one row.
const SLIM_H: f32 = 48.0;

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
			recent: epi_ui::recent::list(),
			status: String::new(),
			started_at: None,
			children: Vec::new(),
			files: Default::default(),
			shot: shot.map(|path| Shot {
				path,
				frames: 0,
				requested: false,
				done: Arc::new(AtomicBool::new(false)),
			}),
			credits: false,
			sized: false,
		}
	}

	fn start(&mut self, t: &Tool, file: Option<&Path>) {
		let mut args: Vec<String> = t.args.iter().map(|a| a.to_string()).collect();
		if let Some(f) = file {
			args.push(f.display().to_string());
		}
		// a tool already open (and no project to give it): don't start a
		// second copy that hides behind the first
		// Nutrition has its own window but shares the StatCalc executable.
		let key = if t.args == ["--anthstat"] { "anthstat" } else { t.exe };
		self.children.retain_mut(|(_, c)| matches!(c.try_wait(), Ok(None)));
		if file.is_none() && self.children.iter().any(|(running, _)| *running == key) {
			self.status = format!("{} is already open: look for its window.", t.title);
			self.started_at = Some(std::time::Instant::now());
			return;
		}
		self.status = match epi_ui::launch::launch_child(t.exe, t.mac_app, &args) {
			Ok(child) => {
				if let Some(c) = child {
					self.children.push((key, c));
				}
				format!("Started {}. Its window opens in a moment.", t.title)
			}
			Err(e) => e,
		};
		self.started_at = Some(std::time::Instant::now());
	}

	fn screenshot_step(&mut self, ctx: &egui::Context) {
		let Some(shot) = &mut self.shot else { return };
		if shot.done.load(Ordering::SeqCst) {
			ctx.send_viewport_cmd(egui::ViewportCommand::Close);
			return;
		}
		shot.frames += 1;
		if shot.frames >= 12 && !shot.requested {
			shot.requested = true;
			let (path, done, ctx2) =
				(shot.path.clone(), shot.done.clone(), ctx.clone());
			ctx.request_screenshot(move |img| {
				let [w, h] = img.size;
				let bytes: Vec<u8> =
					img.pixels.iter().flat_map(|c| c.to_array()).collect();
				match image::save_buffer(
					&path,
					&bytes,
					w as u32,
					h as u32,
					image::ColorType::Rgba8,
				) {
					Ok(()) => eprintln!("saved {}", path.display()),
					Err(e) => {
						eprintln!("could not save {}: {e}", path.display())
					}
				}
				done.store(true, Ordering::SeqCst);
				ctx2.request_repaint();
			});
		}
		ctx.request_repaint();
	}

	fn help_menu(&mut self, ui: &mut egui::Ui) {
		ui.menu_button(tr("Help"), |ui| {
			epi_ui::options::about_item(ui);
			if ui.button(tr("User guide")).clicked() {
				self.status = open_guide();
				ui.close();
			}
			if ui.button(tr("Report a problem")).clicked() {
				epi_ui::report::problem(ui.ctx());
				ui.close();
			}
		});
	}

	/// Tools: the one-visit nutrition calculator (Epi Info 7 has no start
	/// button for it; its nutrition lives in Enter, Analysis and the
	/// Dashboard), then Options.
	fn tools_menu(&mut self, ui: &mut egui::Ui) {
		let nutrition = &TOOLS[6];
		let mut go = false;
		ui.menu_button(tr("Tools"), |ui| {
			go = ui.button(tr("Nutritional Anthropometry…"))
				.on_hover_text(tr(nutrition.what))
				.clicked();
			if go {
				ui.close();
			}
			epi_ui::options::options_item(ui);
		});
		if go {
			self.start(nutrition, None);
		}
	}

	/// The bottom bar: keep long status text whole by giving it its own line.
	fn status_bar(&mut self, ui: &mut egui::Ui) {
		// one line: the buttons on the right, the note shortened (…) to fit;
		// only a very narrow window stacks them
		if ui.available_width() < 480.0 {
			ui.horizontal(|ui| self.status_tools(ui));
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
		self.tools_menu(ui);
		if ui.button(tr("Credits")).clicked() {
			self.credits = !self.credits;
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
		egui::Window::new("Credits")
			.open(&mut open)
			.collapsible(false)
			.resizable(false)
			.default_width(460.0)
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
	/// once per start, with a desktop margin (text size Larger scales every point).
	fn room_for_tiles(&mut self, ctx: &egui::Context) {
		if self.sized {
			return;
		}
		let (inner, monitor, maximized) = ctx.input(|i| {
			let v = i.viewport();
			(v.inner_rect, v.monitor_size, v.maximized == Some(true))
		});
		let Some(monitor) = monitor else { return };
		// Wayland opens the window maximised and does not report its size:
		// un-maximise first, then size it on a later frame
		if maximized {
			ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
			return;
		}
		self.sized = true;
		let want = START_SIZE.min(monitor * 0.95);
		if inner.is_none_or(|r| (r.size() - want).length() > 1.0) {
			ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(want));
		}
	}

	/// The start page: the tools, then the recent projects.
	fn home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
		// one centred column: the band's label, then two tiles
		let col = ui.available_width().min(HOME_MAX);
		let margin = (ui.available_width() - col) / 2.0;
		ui.horizontal_top(|ui| {
			ui.add_space(margin);
			ui.vertical(|ui| {
				ui.set_width(col);
				self.home_column(ui, ctx);
			});
		});
	}

	/// The start page inside its column.
	fn home_column(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
		let short = ui.available_height() < 500.0;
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
					tr("Epi Info 7, rebuilt in Rust · Windows, Mac and Linux"),
					env!("CARGO_PKG_VERSION")
				))
				.size(epi_ui::fonts::SMALL)
				.weak());
			});
		});
		ui.add_space(if short { 4.0 } else { 8.0 });

		self.tool_tiles(ui);

		// the Analyze Data band's padding already spaces Recent projects
		ui.add_space(2.0);
		ui.horizontal(|ui| {
			epi_ui::section(ui, tr("Recent projects"));
			ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
			if ui.button(tr("Open a project…")).on_hover_text(tr("Choose a project (.db) or an old Epi Info project (.mdb, .accdb, .prj) to enter data")).clicked() {
				self.files.show(ctx, "open", "Open a project", epi_ui::files::start_dir(""), ("Epi Info project (.db, .mdb, .accdb, .prj)", &["db", "mdb", "accdb", "prj"]), None);
			}
			});
		});
		ui.separator();
		if self.recent.is_empty() {
			ui.label(egui::RichText::new(tr("None yet. Projects you open in Enter, Analysis or the Dashboard appear here.")).weak());
			if ui.link(tr("Try the sample project"))
				.on_hover_text(tr("Opens a small demo project in Enter Data"))
				.clicked()
			{
				let sample = Tool { args: &["--demo"], ..TOOLS[1] };
				self.start(&sample, None);
			}
		}
		egui::ScrollArea::vertical().show(ui, |ui| self.recent_projects(ui));
	}

	fn recent_projects(&mut self, ui: &mut egui::Ui) {
		let mut go: Option<(usize, PathBuf)> = None;
		for p in &self.recent {
			if let Some(i) = Self::recent_row(ui, p) {
				go = Some((i, p.clone()));
			}
		}
		if let Some((i, p)) = go {
			self.start(&TOOLS[i], Some(&p));
		}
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
		// about 80 px left for Recent projects
		let rows = if columns == 2 { 3.0 } else { 6.0 };
		let full_room = rows * (TILE_H + TILE_GAP) + 40.0 + 80.0;
		let look = if room >= full_room {
			Look::Tiles
		} else if room >= 330.0 && (columns == 2 || room >= 420.0) {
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

	fn tool_grid(&mut self, ui: &mut egui::Ui, width: f32, columns: usize, look: Look) {
		let gap = match look {
			Look::Tiles => TILE_GAP,
			Look::Slim => 12.0,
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
		let pad = if compact { 6.0 } else { 12.0 };
		let behind = ui.painter().add(egui::Shape::Noop);
		let top = ui.cursor().top();
		ui.add_space(pad);
		ui.vertical_centered(|ui| {
			ui.label(label);
		});
		ui.add_space(if compact { 4.0 } else { 6.0 });
		for (n, row) in [2, 3].chunks(columns).enumerate() {
			if n > 0 {
				ui.add_space(gap);
			}
			picked = Self::tile_row(ui, row, width, tall, look).or(picked);
		}
		ui.add_space(pad);
		let across = ui.ctx().content_rect().x_range();
		// on down to the footer, which has the same grey: two parts, not three
		let rect = egui::Rect::from_x_y_ranges(across, top..=ui.clip_rect().bottom());
		ui.painter().set(behind, egui::Shape::rect_filled(rect, 0.0, band));
		if let Some(t) = picked {
			self.start(t, None);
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
				Look::Slim => 12.0,
				Look::Buttons => 4.0,
			};
			ui.spacing_mut().item_spacing.x = gap;
			// a lone tile (Nutrition) sits on the centre line, not under the left column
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

	/// One recent project: fixed buttons, then the path shortened in the middle.
	fn recent_row(ui: &mut egui::Ui, p: &Path) -> Option<usize> {
		ui.horizontal(|ui| {
			let mut go = None;
			if ui.button(tr("Enter"))
				.on_hover_text(tr("Enter data or design the forms"))
				.clicked()
			{
				go = Some(1);
			}
			if ui.button(tr("Analysis")).clicked() {
				go = Some(2);
			}
			if ui.button(tr("Dashboard")).clicked() {
				go = Some(3);
			}
			let path = p.display().to_string();
			let font = egui::TextStyle::Body.resolve(ui.style());
			let text = ellipsize_middle(ui, &path, ui.available_width(), font);
			ui.add(egui::Label::new(text).truncate()).on_hover_text(&path);
			go
		})
		.inner
	}

	/// A tile as on Epi Info 7's start page: a round coloured icon, the
	/// title beside it in Title Case, and a sentence below in at most two lines.
	fn tile(ui: &mut egui::Ui, t: &Tool, i: usize, size: egui::Vec2) -> bool {
		let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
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
			v.widgets.noninteractive.bg_stroke,
			egui::StrokeKind::Inside,
		);
		let centre = egui::pos2(rect.left() + 26.0, rect.top() + 26.0);
		tool_icon(ui, i, centre, 18.0);
		// the title in its icon's colour (deep tones: light theme only)
		let colour = if v.dark_mode { accent(ui) } else { ICONS[i].1 };
		// the title's middle level with the icon's middle; a two-line title
		// (Nutritional Anthropometry) grows from there, never above the tile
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
		let text = egui::Rect::from_min_max(
			egui::pos2(rect.left() + 12.0, below),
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

	/// A low tile for a shorter window: icon and title; the description is
	/// the hover text.
	fn slim_tile(ui: &mut egui::Ui, t: &Tool, i: usize, size: egui::Vec2) -> bool {
		let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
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
			v.widgets.noninteractive.bg_stroke,
			egui::StrokeKind::Inside,
		);
		let centre = egui::pos2(rect.left() + 24.0, rect.center().y);
		tool_icon(ui, i, centre, 14.0);
		let font =
			egui::FontId::new(15.0, egui::FontFamily::Name(epi_ui::fonts::BOLD.into()));
		ui.painter().text(
			centre + egui::vec2(24.0, 0.0),
			egui::Align2::LEFT_CENTER,
			t.title,
			font,
			accent(ui),
		);
		resp.clicked()
	}
}

/// Keep both ends of a path: the folders at the start and the file name at the end.
fn ellipsize_middle(ui: &egui::Ui, text: &str, max_width: f32, font: egui::FontId) -> String {
	let fits = |s: &str| {
		ui.fonts_mut(|f| {
			f.layout_no_wrap(s.into(), font.clone(), egui::Color32::WHITE).size().x
		}) <= max_width
	};
	if fits(text) {
		return text.into();
	}
	let chars: Vec<char> = text.chars().collect();
	let candidate = |keep: usize| {
		let head = keep.div_ceil(2);
		let tail = keep / 2;
		let mut s: String = chars[..head].iter().collect();
		s.push('…');
		s.extend(chars[chars.len() - tail..].iter().copied());
		s
	};
	let (mut low, mut high) = (0, chars.len().saturating_sub(1));
	while low < high {
		let keep = (low + high).div_ceil(2);
		if fits(&candidate(keep)) {
			low = keep;
		} else {
			high = keep - 1;
		}
	}
	candidate(low)
}

/// The titles' colour: the theme's deep blue (light), a light blue (dark).
fn accent(ui: &egui::Ui) -> egui::Color32 {
	ui.visuals().hyperlink_color
}

/// Each tool's icon: a Lucide symbol (ISC licence, see
/// the shared icon notices) drawn on a coloured circle, in TOOLS order.
const ICONS: [(Icon, egui::Color32); 7] = [
	(Icon::Forms, egui::Color32::from_rgb(0x1F, 0x4F, 0x9A)),
	(Icon::Enter, egui::Color32::from_rgb(0xD0, 0x5A, 0x22)),
	(Icon::Classic, egui::Color32::from_rgb(0x1F, 0x4F, 0x9A)),
	(Icon::Dashboard, egui::Color32::from_rgb(0x1F, 0x4F, 0x9A)),
	(Icon::Maps, egui::Color32::from_rgb(0x1E, 0x7F, 0x8C)),
	(Icon::StatCalc, egui::Color32::from_rgb(0x3E, 0x8E, 0x41)),
	(Icon::Nutrition, egui::Color32::from_rgb(0x74, 0x80, 0x1C)),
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

	fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
		epi_ui::options::windows(ui.ctx(), true);
		epi_ui::report::bar(ui, "launcher");
		let ctx = ui.ctx().clone();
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
		self.files.set_parent(frame);
		if let Some((_, f)) = self.files.take() {
			self.start(&TOOLS[1], Some(&f));
		}
		// the list changes as the other programs open projects: read it
		// again whenever this window comes back to the front
		if ctx.input(|i| {
			i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(true)))
		}) {
			self.recent = epi_ui::recent::list();
		}

		egui::Panel::bottom("status")
			.frame(footer_frame(&ctx))
			.show_separator_line(false)
			.show(ui, |ui| self.status_bar(ui));
		self.credits_window(&ctx);

		egui::CentralPanel::default().show(ui, |ui| self.home(ui, &ctx));
	}
}

/// Epi Info 7's band grey (#E6E7E8) in light mode: the Analyze Data band,
/// Recent projects and the footer.
fn band_fill(v: &egui::Visuals) -> egui::Color32 {
	if v.dark_mode {
		v.faint_bg_color
	} else {
		egui::Color32::from_rgb(0xE6, 0xE7, 0xE8)
	}
}

fn footer_frame(ctx: &egui::Context) -> egui::Frame {
	egui::Frame::side_top_panel(&ctx.global_style())
		.fill(band_fill(&ctx.global_style().visuals))
}

fn main() -> eframe::Result {
	// portable (portable.txt beside the program): everything in Data/
	let portable = epi_ui::portable::setup();
	// a stop on a bug is written to logs/launcher.log in the settings folder
	epi_ui::crash::install("launcher");
	let mut args = std::env::args().skip(1);
	let (mut shot, mut theme, mut credits) = (None, None, false);
	let (mut about, mut prefs) = (false, false);
	while let Some(a) = args.next() {
		match a.as_str() {
			"--screenshot" => shot = args.next().map(PathBuf::from),
			// --credits: the Credits window open (for screenshots)
			"--credits" => credits = true,
			"--about" => about = true,
			"--options" => prefs = true,
			"--theme" => {
				theme = match args.next().as_deref() {
					Some("light") => Some(egui::ThemePreference::Light),
					Some("dark") => Some(egui::ThemePreference::Dark),
					_ => None,
				}
			}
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
			.with_maximize_button(false),
		persist_window: false,
		persistence_path: epi_ui::portable::settings(&portable, "launcher"),
		..Default::default()
	};
	eframe::run_native(
		"EpiInfo",
		options,
		Box::new(move |cc| {
			epi_ui::fonts::install(&cc.egui_ctx);
			icons::install(&cc.egui_ctx);
			if let Some(t) = theme {
				cc.egui_ctx.set_theme(t);
			}
			let mut app = App::new(shot);
			app.credits = credits;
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
	fn recent_paths_keep_their_ends() {
		const PATH: &str = "/tmp/ui-look-projects/community-health-survey/longitudinal-follow-up/community-health-survey-2026.db";
		let ctx = egui::Context::default();
		epi_ui::fonts::install(&ctx);
		ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
		let mut output = ctx.run_ui(Default::default(), |ui| {
			let font = egui::TextStyle::Body.resolve(ui.style());
			let text = ellipsize_middle(ui, PATH, 180.0, font.clone());
			assert!(text.starts_with("/tmp/"));
			assert!(text.ends_with(".db"), "{text}");
			assert!(text.contains('…') && text.len() < PATH.len());
			let width = ui.fonts_mut(|f| {
				f.layout_no_wrap(text, font, egui::Color32::WHITE).size().x
			});
			assert!(width <= 180.0);
		});
		output.textures_delta.clear();
	}

	#[test]
	fn default_launcher_shows_footer_cards_and_two_recent_rows() {
		let ctx = egui::Context::default();
		epi_ui::fonts::install(&ctx);
		let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, START_SIZE);
		let mut app = App::new(None);
		app.recent = vec![
			PathBuf::from("/tmp/community-health-survey/longitudinal-follow-up/community-health-survey-2026.db"),
			PathBuf::from("/tmp/clinic/clinic.db"),
		];
		ctx.set_zoom_factor(1.0);
		ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
		// two frames, as on screen: the first sizes the panels from a guess
		let mut frame = || {
			ctx.run_ui(
				egui::RawInput { screen_rect: Some(screen), ..Default::default() },
				|ui| {
					egui::Panel::bottom("status")
						.show(ui, |ui| app.status_bar(ui));
					egui::CentralPanel::default()
						.show(ui, |ui| app.home(ui, &ctx));
				},
			)
		};
		frame().textures_delta.clear();
		let mut output = frame();
		output.textures_delta.clear();
		let mut recent_rows = 0;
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
			if label.ends_with(".db") {
				recent_rows += 1;
			} else if !required.contains(&label) {
				continue;
			}
			let rect = text.visual_bounding_rect();
			assert!(
				shape.clip_rect.contains_rect(rect) && screen.contains_rect(rect),
				"{label}: {rect:?} outside {:?}",
				shape.clip_rect
			);
		}
		assert_eq!(recent_rows, 2);
	}

	#[test]
	fn compact_launcher_keeps_project_button_and_tool_titles_in_view() {
		let ctx = egui::Context::default();
		epi_ui::fonts::install(&ctx);
		let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(420.0, 420.0));
		let mut app = App::new(None);
		app.recent.clear();
		ctx.set_zoom_factor(1.0);
		ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
		let mut output = ctx.run_ui(
			egui::RawInput { screen_rect: Some(screen), ..Default::default() },
			|ui| {
				egui::Panel::bottom("status").show(ui, |ui| app.status_bar(ui));
				egui::CentralPanel::default().show(ui, |ui| app.home(ui, &ctx));
			},
		);
		output.textures_delta.clear();
		for label in ["Open a project…", "StatCalc", "Visual Dashboard", "None yet. Projects you open in Enter, Analysis or the Dashboard appear here."]
		{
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
