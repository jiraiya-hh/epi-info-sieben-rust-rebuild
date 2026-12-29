//! What the Epi Info Sieben windows share: fonts, the file window, portable
//! mode, the recent-projects list, launching, settings and crash logs.

pub mod crash;
mod dialog;
pub use dialog::dialog;
pub mod files;
pub mod fonts;
pub mod form_fonts;
pub mod heading;
pub mod icons;
pub mod lang;
pub mod launch;
pub mod lifecycle;
pub mod map;
pub mod options;
pub mod picture;
pub mod portable;
pub mod postgres;
pub mod recent;
pub mod report;
pub mod settings;
pub mod shot;

/// A Sieben window: the little egret as its icon, and one id for all five
/// programs, the same as the menu entry (epi-info.desktop), so the desktop
/// shows every window under that icon.
pub fn viewport() -> eframe::egui::ViewportBuilder {
	let png = include_bytes!("../assets/app-icon/epi-info-sieben-256.png");
	let icon = eframe::icon_data::from_png_bytes(png).unwrap_or_default();
	eframe::egui::ViewportBuilder::default()
		.with_icon(std::sync::Arc::new(icon))
		.with_app_id("epi-info")
}

/// The windows that have a picture of their own in the Dock.
#[derive(Clone, Copy, Debug)]
pub enum Tool {
	Forms,
	Enter,
	Receive,
	Classic,
	Dashboard,
	Maps,
	StatCalc,
}

impl Tool {
	fn png(self) -> &'static [u8] {
		macro_rules! png {
			($name:literal) => {
				include_bytes!(concat!("../assets/dock-icons/", $name, ".png"))
			};
		}
		match self {
			Self::Forms => png!("forms"),
			Self::Enter => png!("enter"),
			Self::Receive => png!("receive"),
			Self::Classic => png!("classic"),
			Self::Dashboard => png!("dashboard"),
			Self::Maps => png!("maps"),
			Self::StatCalc => png!("statcalc"),
		}
	}
}

/// A tool's window. Each is a program of its own, and the Mac gives each a
/// place in the Dock and in Cmd-Tab: there it shows its symbol from the start
/// window instead of the egret, so they can be told apart. Elsewhere the
/// desktop keeps them together under the egret.
pub fn tool_viewport(tool: Tool) -> eframe::egui::ViewportBuilder {
	let window = viewport();
	if !cfg!(target_os = "macos") {
		return window;
	}
	match eframe::icon_data::from_png_bytes(tool.png()) {
		Ok(icon) => window.with_icon(std::sync::Arc::new(icon)),
		Err(_) => window,
	}
}

/// The one-line egret that writes "epi" (drawn by the owner with Gemini),
/// `height` points tall, in the theme's title colour. The picture is a white
/// mask; the tint gives it its colour, so it reads in light and dark themes
/// alike.
pub fn line_logo(ui: &mut eframe::egui::Ui, height: f32) -> eframe::egui::Response {
	use eframe::egui;
	let id = egui::Id::unique("epi-line-logo");
	let texture = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id));
	let texture = texture.unwrap_or_else(|| {
		let png = include_bytes!("../assets/app-icon/epi-line-logo.png");
		let icon = eframe::icon_data::from_png_bytes(png).unwrap_or_default();
		let size = [icon.width as usize, icon.height as usize];
		let image = egui::ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
		let t = ui.ctx().load_texture("epi-line-logo", image, egui::TextureOptions::LINEAR);
		ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
		t
	});
	let size = texture.size_vec2() * (height / texture.size_vec2().y);
	ui.add(egui::Image::new((texture.id(), size)).tint(ui.visuals().hyperlink_color))
}

pub fn text_box<'a>(
	ui: &eframe::egui::Ui,
	text: &'a mut dyn eframe::egui::TextBuffer,
) -> eframe::egui::TextEdit<'a> {
	use eframe::egui;
	let palette = fonts::palette(ui.visuals());
	egui::TextEdit::singleline(text).frame(egui::Frame::group(ui.style())
		.fill(palette.field)
		.stroke(egui::Stroke::new(1.0, palette.control_border))
		.corner_radius(fonts::RADIUS))
}

pub fn radio_value<Value: PartialEq>(
	ui: &mut eframe::egui::Ui,
	current: &mut Value,
	alternative: Value,
	text: impl Into<eframe::egui::WidgetText>,
) -> eframe::egui::Response {
	use eframe::egui;
	let selected = *current == alternative;
	let response = ui.radio_value(current, alternative, text);
	if selected {
		let icon = egui::Rect::from_min_size(
			response.rect.min,
			egui::vec2(ui.spacing().icon_width, response.rect.height()),
		);
		let (small, _) = ui.spacing().icon_rectangles(icon);
		ui.painter().circle_filled(
			small.center(),
			small.width() / 3.0,
			fonts::palette(ui.visuals()).primary,
		);
	}
	response
}

pub fn app_bar(
	ui: &mut eframe::egui::Ui,
	name: impl Into<eframe::egui::RichText>,
	left: impl FnOnce(&mut eframe::egui::Ui),
) {
	app_bar_with_tools(ui, name, left, |_| {});
}

/// The top bar of a program: its name, what it puts on the `left`, and the
/// shared menus on the right. When they do not fit, the menus go on a row of
/// their own.
pub fn app_bar_with_tools(
	ui: &mut eframe::egui::Ui,
	name: impl Into<eframe::egui::RichText>,
	left: impl FnOnce(&mut eframe::egui::Ui),
	tools: impl FnOnce(&mut eframe::egui::Ui),
) {
	use eframe::egui;
	let right = ui.max_rect().right();
	let menus = |ui: &mut egui::Ui| {
		ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
			fonts::display_menu(ui);
			options::menus_with_tools(ui, tools);
			let wide = ui.max_rect().right() - ui.cursor().right();
			let before = ui.data_mut(|m| {
				let before = m.get_temp::<f32>(menus_id());
				m.insert_temp(menus_id(), wide);
				before
			});
			if before.is_none_or(|w| (w - wide).abs() > 0.5) {
				ui.ctx().request_repaint();
			}
		});
	};
	let own_row = ui.horizontal(|ui| {
		let heading_size = egui::TextStyle::Heading.resolve(ui.style()).size;
		line_logo(ui, heading_size).on_hover_text(env!("CARGO_PKG_VERSION"));
		ui.label(egui::RichText::new("Epi Info Sieben ·").weak().small());
		ui.heading(name);
		ui.add_space(fonts::SPACE_L);
		left(ui);
		// with larger text or a small window they may not fit in this row
		let wide = ui.data(|m| m.get_temp::<f32>(menus_id())).unwrap_or(0.0);
		if ui.cursor().left() + wide > right {
			return Some(menus);
		}
		menus(ui);
		None
	});
	if let Some(menus) = own_row.inner {
		ui.horizontal(menus);
	}
}

fn menus_id() -> eframe::egui::Id {
	eframe::egui::Id::unique("app-bar-menus")
}

/// How wide a box in the app bar can be, up to `full`, so that the `rest` of
/// the bar's left side still fits before the menus on the right.
pub fn app_bar_box(ui: &eframe::egui::Ui, full: f32, rest: f32) -> f32 {
	let menus = ui.data(|m| m.get_temp::<f32>(menus_id())).unwrap_or(0.0);
	let room = ui.max_rect().right() - ui.cursor().left() - menus - rest;
	room.clamp(full.min(90.0), full)
}

/// Choices shown as one segmented control: each part framed, the chosen
/// one filled (e.g. Enter data | Design form). True when it changed.
pub fn segmented<T: PartialEq + Copy>(
	ui: &mut eframe::egui::Ui,
	current: &mut T,
	options: &[(T, &str)],
) -> bool {
	let before = *current;
	ui.scope(|ui| {
		ui.spacing_mut().item_spacing.x = 2.0;
		for (value, label) in options {
			let chosen = *current == *value;
			if ui.add(eframe::egui::Button::new(*label).selected(chosen)).clicked() {
				*current = *value;
			}
		}
	});
	*current != before
}

pub fn section(
	ui: &mut eframe::egui::Ui,
	text: impl Into<eframe::egui::RichText>,
) -> eframe::egui::Response {
	ui.label(text.into().heading().size(fonts::SECTION))
}

pub fn primary_button(
	ui: &mut eframe::egui::Ui,
	text: impl Into<eframe::egui::RichText>,
) -> eframe::egui::Response {
	use eframe::egui;
	let palette = fonts::palette(ui.visuals());
	ui.add(egui::Button::new(text.into().color(palette.primary_text))
		.fill(palette.primary)
		.corner_radius(fonts::RADIUS))
}

/// Show a result table with numeric columns aligned and copyable text on right-click.
pub fn report(
	ui: &mut eframe::egui::Ui,
	rows: &[Vec<String>],
	missing: u64,
	plain: &str,
	header_rows: &[usize],
	tail: &str,
	statistic: &str,
) {
	use eframe::egui;
	let font = egui::TextStyle::Monospace.resolve(ui.style());
	let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
	let widths: Vec<f32> = (0..columns)
		.map(|c| {
			rows.iter()
				.filter_map(|row| row.get(c))
				.map(|cell| {
					ui.painter().fonts_mut(|f| {
						f.layout_no_wrap(
							cell.clone(),
							font.clone(),
							ui.visuals().text_color(),
						)
						.size()
						.x
					})
				})
				.fold(0.0, f32::max) + 12.0
		})
		.collect();
	// header rows get a band across the whole table, painted under the text
	let bands: Vec<_> =
		header_rows.iter().map(|_| ui.painter().add(egui::Shape::Noop)).collect();
	let mut band_rows = vec![egui::Rect::NOTHING; header_rows.len()];
	let table = egui::Grid::new(ui.next_auto_id()).spacing([20.0, 4.0]).show(ui, |ui| {
		for (r, row) in rows.iter().enumerate() {
			let band = header_rows.iter().position(|&h| h == r);
			for (c, cell) in row.iter().enumerate() {
				let header = band.is_some();
				let mut text = egui::RichText::new(cell).monospace();
				if header {
					text = text.strong();
				}
				let layout = if c == 0 {
					egui::Layout::left_to_right(egui::Align::Center)
				} else {
					egui::Layout::right_to_left(egui::Align::Center)
				};
				let cell = ui.allocate_ui_with_layout(
					egui::vec2(widths[c], ui.spacing().interact_size.y),
					layout,
					|ui| {
						ui.add(egui::Label::new(text).truncate());
					},
				);
				if let Some(b) = band {
					band_rows[b] = band_rows[b].union(cell.response.rect);
				}
			}
			ui.end_row();
		}
	});
	let (left, right) = (table.response.rect.left(), table.response.rect.right());
	for (idx, rect) in bands.into_iter().zip(band_rows) {
		if rect.is_positive() {
			let rect = egui::Rect::from_x_y_ranges(left..=right, rect.y_range())
				.expand2(egui::vec2(0.0, 2.0));
			ui.painter().set(
				idx,
				egui::Shape::rect_filled(rect, 0.0, ui.visuals().faint_bg_color),
			);
		}
	}
	table.response.context_menu(|ui| {
		if ui.button("Copy as text").clicked() {
			ui.ctx().copy_text(plain.trim().to_owned());
			ui.close();
		}
	});
	if !statistic.is_empty() {
		egui::Grid::new(ui.next_auto_id()).striped(true).show(ui, |ui| {
			ui.monospace(statistic);
			ui.end_row();
		});
	}
	if missing > 0 {
		ui.label(format!("{missing} missing, excluded"));
	}
	if !tail.is_empty() {
		ui.monospace(tail.trim());
	}
}

#[cfg(test)]
mod tests {
	use super::Tool;

	#[test]
	fn every_tool_has_a_dock_picture() {
		use Tool::{Classic, Dashboard, Enter, Forms, Maps, Receive, StatCalc};
		for tool in [Forms, Enter, Receive, Classic, Dashboard, Maps, StatCalc] {
			let icon = eframe::icon_data::from_png_bytes(tool.png()).unwrap();
			assert_eq!((icon.width, icon.height), (256, 256), "{tool:?}");
		}
	}
}
