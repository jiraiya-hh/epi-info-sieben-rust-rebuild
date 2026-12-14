// a window program on Windows: no console window beside it
#![cfg_attr(windows, windows_subsystem = "windows")]
//! The start window: one place to open every tool, as in Epi Info 7.
//!
//! Replaces `Epi.Windows.Menu` (the `EpiInfo.exe` main window). Each button
//! starts the program beside this one, so a tool that fails never takes the
//! others with it, and each can still be opened on its own.

use eframe::egui;
use epi_ui::icons::{self, Icon, Size};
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
		what: "Form Designer: questions, pages, check code",
		exe: "epi-enter",
		mac_app: "Epi Info Enter",
		args: &["--design"],
	},
	Tool {
		title: "Enter Data",
		what: "Type records into a form",
		exe: "epi-enter",
		mac_app: "Epi Info Enter",
		args: &[],
	},
	Tool {
		title: "Classic Analysis",
		what: "READ, FREQ, TABLES, MEANS, GRAPH…",
		exe: "epi-analysis",
		mac_app: "Epi Info Analysis",
		args: &[],
	},
	Tool {
		title: "Visual Dashboard",
		what: "Cards for tables, charts and line lists, kept live",
		exe: "epi-dashboard",
		mac_app: "Epi Info Dashboard",
		args: &[],
	},
	Tool {
		title: "Create Maps",
		what: "Shaded areas or points on a street map",
		exe: "epi-dashboard",
		mac_app: "Epi Info Dashboard",
		args: &["--map"],
	},
	Tool {
		title: "StatCalc",
		what: "Sample sizes and summary-data calculators",
		exe: "epi-statcalc",
		mac_app: "Epi Info StatCalc",
		args: &[],
	},
	Tool {
		title: "Nutritional anthropometry",
		what: "Child growth scores for one visit",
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

/// Widest a start-page tile grows, and the space between tiles.
const TILE_MAX: f32 = 380.0;
/// Room at the left for the "ANALYZE DATA" label, as Epi Info 7 has it.
const BAND_LABEL: f32 = 96.0;
const TILE_H: f32 = 122.0;
/// A slim tile in a shorter window: icon, title and line in one row.
const SLIM_H: f32 = 48.0;

/// How the start window shows its tools, by the room it has.
#[derive(Clone, Copy, PartialEq)]
enum Look {
	Tiles,
	Slim,
	Buttons,
}
const TILE_GAP: f32 = 12.0;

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
		if shot.frames >= 5 && !shot.requested {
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
		ui.menu_button("Help", |ui| {
			epi_ui::options::about_item(ui);
			if ui.button("User guide").clicked() {
				self.status = open_guide();
				ui.close();
			}
			if ui.button("Report a problem").clicked() {
				epi_ui::report::problem(ui.ctx());
				ui.close();
			}
		});
	}

	/// The bottom bar: the status line, then Display and Help on the right.
	fn status_bar(&mut self, ui: &mut egui::Ui) {
		ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
			epi_ui::fonts::display_menu(ui);
			ui.separator();
			self.help_menu(ui);
			epi_ui::options::tools_menu(ui);
			if ui.button("Credits").clicked() {
				self.credits = !self.credits;
			}
			let status = if self.status.is_empty() {
				"Independent rebuild — not made or supported by CDC."
			} else {
				&self.status
			};
			ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
				ui.add(egui::Label::new(egui::RichText::new(status).weak())
					.truncate())
					.on_hover_text(status);
			});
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

	/// Open tall enough for the full tiles, as Epi Info 7's start window
	/// shows them: once per start, only growing a window that is too short,
	/// never past the screen. The size someone chooses later is kept.
	fn room_for_tiles(&mut self, ctx: &egui::Context) {
		if self.sized || self.shot.is_some() {
			return;
		}
		let (inner, monitor) =
			ctx.input(|i| (i.viewport().inner_rect, i.viewport().monitor_size));
		let (Some(inner), Some(monitor)) = (inner, monitor) else { return };
		self.sized = true;
		let want = egui::vec2(inner.width().max(960.0), 860.0).min(monitor * 0.92);
		if inner.height() + 1.0 < want.y || inner.width() + 1.0 < want.x {
			ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(want));
		}
	}

	/// The start page: the tools, then the recent projects.
	fn home(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
		// one centred column: the band's label, then two tiles
		let col = ui.available_width().min(BAND_LABEL + 2.0 * TILE_MAX + TILE_GAP);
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
		ui.add_space(if short { 4.0 } else { 20.0 });
		// the name at the top left, where Epi Info 7 has its logo
		ui.horizontal(|ui| {
			ui.label(egui::RichText::new("Epi Info Sieben")
				.heading()
				.color(accent(ui)));
			ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
				ui.label(egui::RichText::new(format!(
					"Epi Info 7, rebuilt in Rust · Windows, Mac and Linux · {}",
					env!("CARGO_PKG_VERSION")
				))
				.weak());
			});
		});
		ui.add_space(if short { 4.0 } else { 18.0 });

		self.tool_tiles(ui);

		ui.add_space(14.0);
		ui.horizontal(|ui| {
			epi_ui::section(ui, "Recent projects");
			if ui.button("Open a project…").on_hover_text("Choose a project (.db) or an old Epi Info project (.mdb, .accdb, .prj) to enter data").clicked() {
				self.files.show(ctx, "open", "Open a project", epi_ui::files::start_dir(""), ("Epi Info project (.db, .mdb, .accdb, .prj)", &["db", "mdb", "accdb", "prj"]), None);
			}
		});
		ui.separator();
		if self.recent.is_empty() {
			ui.label(egui::RichText::new("None yet. Projects you open in Enter, Analysis or the Dashboard appear here.").weak());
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
	/// Enter Data; Create Maps, StatCalc), nutrition below, then a shaded
	/// "ANALYZE DATA" band with Classic and Visual Dashboard.
	fn tool_tiles(&mut self, ui: &mut egui::Ui) {
		let gap = TILE_GAP;
		// a shorter window: slim tiles (icon beside the title); only a tiny
		// one gets plain buttons
		let room = ui.available_height();
		let available_width =
			ui.available_width().min(ui.clip_rect().right() - ui.cursor().left());
		let look = if available_width < 560.0 {
			Look::Buttons
		} else if room >= 3.0 * (TILE_H + gap) + 64.0 + 150.0 {
			Look::Tiles
		} else if room >= 3.0 * (SLIM_H + 8.0) + 48.0 + 110.0 {
			Look::Slim
		} else {
			Look::Buttons
		};
		let compact = look == Look::Buttons;
		let label_width = if compact { 72.0 } else { BAND_LABEL };
		let width = ((available_width - label_width - gap - ui.spacing().item_spacing.x)
			/ 2.0)
		.clamp(1.0, TILE_MAX);
		let tall = match look {
			Look::Tiles => TILE_H,
			Look::Slim => SLIM_H,
			Look::Buttons => 28.0,
		};
		let row_gap = if look == Look::Tiles { gap } else { 6.0 };
		let mut picked = None;
		for row in [[0, 1], [4, 5]] {
			ui.horizontal(|ui| {
				ui.add_space(label_width);
				picked = Self::tile_row(ui, &row, width, tall, look).or(picked);
			});
			ui.add_space(row_gap);
		}
		ui.horizontal(|ui| {
			ui.add_space(label_width);
			let size =
				egui::vec2(2.0 * width + gap, if compact { 28.0 } else { SLIM_H });
			let nutrition = &TOOLS[6];
			let clicked = if compact {
				ui.add_sized(size, egui::Button::new(nutrition.title))
					.on_hover_text(nutrition.what)
					.clicked()
			} else {
				Self::slim_tile(ui, nutrition, 6, size)
			};
			if clicked {
				picked = Some(&TOOLS[6]);
			}
		});
		ui.add_space(row_gap + 4.0);
		// the Analyze Data band
		let band_h = tall + 2.0 * row_gap;
		let (band, _) = ui.allocate_exact_size(
			egui::vec2(available_width, band_h),
			egui::Sense::hover(),
		);
		ui.painter().rect_filled(
			band.expand2(egui::vec2(0.0, 2.0)),
			0.0,
			ui.visuals().faint_bg_color,
		);
		let label = egui::RichText::new("ANALYZE\nDATA")
			.heading()
			.size(if compact { epi_ui::fonts::SMALL } else { epi_ui::fonts::SECTION })
			.color(accent(ui));
		ui.put(
			egui::Rect::from_min_size(band.min, egui::vec2(label_width, band_h)),
			egui::Label::new(label),
		);
		let mut inner =
			ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(
				band.min + egui::vec2(label_width, row_gap),
				band.max,
			)));
		picked = Self::tile_row(&mut inner, &[2, 3], width, tall, look).or(picked);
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
			ui.spacing_mut().item_spacing.x = TILE_GAP;
			let mut picked = None;
			for &i in row {
				let t = &TOOLS[i];
				let size = egui::vec2(width, height);
				let clicked = match look {
					Look::Buttons => ui
						.add_sized(size, egui::Button::new(t.title).wrap())
						.on_hover_text(t.what)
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

	/// One recent project: Enter, Analysis and Dashboard buttons, then its
	/// name and folder. Returns the tool clicked (its place in TOOLS).
	fn recent_row(ui: &mut egui::Ui, p: &Path) -> Option<usize> {
		ui.horizontal(|ui| {
			let name = p
				.file_name()
				.map(|n| n.to_string_lossy().to_string())
				.unwrap_or_default();
			let folder =
				p.parent().map(|d| d.display().to_string()).unwrap_or_default();
			let mut go = None;
			if ui.button("Enter")
				.on_hover_text("Enter data or design the forms")
				.clicked()
			{
				go = Some(1);
			}
			if ui.button("Analysis").clicked() {
				go = Some(2);
			}
			if ui.button("Dashboard").clicked() {
				go = Some(3);
			}
			ui.label(egui::RichText::new(name).strong());
			ui.label(egui::RichText::new(folder).weak().small());
			go
		})
		.inner
	}

	/// A tile as on Epi Info 7's start page: a round coloured icon, the
	/// title in capitals, one line saying what it is for.
	fn tile(ui: &mut egui::Ui, t: &Tool, i: usize, size: egui::Vec2) -> bool {
		let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
		let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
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
		let centre = egui::pos2(rect.center().x, rect.top() + 30.0);
		tool_icon(ui, i, centre, 18.0);
		let title = egui::RichText::new(t.title.to_uppercase())
			.family(egui::FontFamily::Name(epi_ui::fonts::BOLD.into()))
			.size(epi_ui::fonts::SECTION)
			.color(accent(ui));
		let what = egui::RichText::new(t.what)
			.size(epi_ui::fonts::SMALL)
			.color(v.weak_text_color());
		let text = egui::Rect::from_min_max(
			egui::pos2(rect.left() + 12.0, centre.y + 24.0),
			rect.max - egui::vec2(12.0, 6.0),
		);
		let mut child = ui.new_child(
			egui::UiBuilder::new()
				.max_rect(text)
				.layout(egui::Layout::top_down(egui::Align::Center)),
		);
		child.spacing_mut().item_spacing.y = 2.0;
		child.add(egui::Label::new(title).selectable(false).sense(egui::Sense::hover()));
		child.add(egui::Label::new(what).selectable(false).wrap());
		resp.clicked()
	}

	/// A low, wide tile: icon, title and line side by side.
	fn slim_tile(ui: &mut egui::Ui, t: &Tool, i: usize, size: egui::Vec2) -> bool {
		let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
		let resp =
			resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(t.what);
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
		let centre = egui::pos2(rect.left() + 32.0, rect.center().y);
		tool_icon(ui, i, centre, 15.0);
		let font =
			egui::FontId::new(16.0, egui::FontFamily::Name(epi_ui::fonts::BOLD.into()));
		let r = ui.painter().text(
			centre + egui::vec2(28.0, 0.0),
			egui::Align2::LEFT_CENTER,
			t.title.to_uppercase(),
			font,
			accent(ui),
		);
		// the line only when it fits beside the title whole (the hover has it)
		let line = ui.painter().layout_no_wrap(
			t.what.to_string(),
			egui::FontId::proportional(13.0),
			v.weak_text_color(),
		);
		let at = egui::pos2(r.right() + 14.0, centre.y - line.size().y / 2.0);
		if at.x + line.size().x <= rect.right() - 8.0 {
			ui.painter().galley(at, line, v.weak_text_color());
		}
		resp.clicked()
	}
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
		epi_ui::options::windows(ui.ctx());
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

		egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
		self.credits_window(&ctx);

		egui::CentralPanel::default().show(ui, |ui| self.home(ui, &ctx));
	}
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
		viewport: egui::ViewportBuilder::default()
			.with_title("Epi Info Sieben")
			.with_inner_size([960.0, 860.0])
			.with_min_inner_size([420.0, 420.0]),
		persist_window: shot.is_none(),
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
	fn compact_launcher_keeps_project_button_and_nutrition_title_in_view() {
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
		for label in ["Open a project…", "Nutritional anthropometry", "Visual Dashboard", "None yet. Projects you open in Enter, Analysis or the Dashboard appear here."]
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
