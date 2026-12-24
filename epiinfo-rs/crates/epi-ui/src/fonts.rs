//! Shared type and display settings for all tools.

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontId, TextStyle};
use std::sync::Arc;

/// Family for headings.
pub const HEADING: &str = "heading";
/// Bold body text.
pub const BOLD: &str = "bold";
/// Type sizes follow a minor-third modular scale (each step x 1.2 from 13).
pub const TITLE: f32 = 22.5;
pub const SECTION: f32 = 18.7;
pub const BODY: f32 = 15.6;
pub const SMALL: f32 = 13.0;
/// Spacing sits on the 4/8-point grid.
pub const SPACE_S: f32 = 4.0;
pub const SPACE: f32 = 8.0;
pub const SPACE_L: f32 = 16.0;
pub const SPACE_XL: f32 = 24.0;
pub const RADIUS: u8 = 6;

/// Use the Myanmar face's own line height when stacked marks need it.
pub fn entry_font(ui: &egui::Ui, text: &str) -> FontId {
	let mut font = TextStyle::Body.resolve(ui.style());
	if text.chars()
		.any(|c| matches!(c as u32, 0x1000..=0x109f | 0xa9e0..=0xa9ff | 0xaa60..=0xaa7f))
	{
		font.family = FontFamily::Name("Myanmar".into());
	}
	font
}

pub fn install(ctx: &egui::Context) {
	install_with(ctx, false);
}

/// As `install`, plus the fonts Epi Info 7 forms were designed in (see
/// `form_fonts`), for the window that draws forms.
pub fn install_for_forms(ctx: &egui::Context) {
	install_with(ctx, true);
}

/// Noto Sans, for text and graphs in most scripts, Burmese among them.
pub static NOTO: [(&str, &[u8]); 4] = [
	("NotoSans-Regular", include_bytes!("../assets/fonts/NotoSans-Regular.ttf")),
	("NotoSans-Bold", include_bytes!("../assets/fonts/NotoSans-Bold.ttf")),
	("NotoSansMyanmar-Regular", include_bytes!("../assets/fonts/NotoSansMyanmar-Regular.ttf")),
	("NotoSansMyanmar-Bold", include_bytes!("../assets/fonts/NotoSansMyanmar-Bold.ttf")),
];

/// Set up what every program shares: fonts (Burmese too), text sizes, spacing,
/// and the person's saved contrast and text size. `forms` adds the fonts a
/// form's page can use.
fn install_with(ctx: &egui::Context, forms: bool) {
	let mut defs = FontDefinitions::default();
	for (name, bytes) in NOTO.into_iter().chain([
		("Selawik-Regular", crate::form_fonts::SELAWIK),
		("Selawik-Bold", crate::form_fonts::SELAWIK_BOLD),
	]) {
		defs.font_data.insert(name.into(), Arc::new(FontData::from_static(bytes)));
	}
	// Keep egui's symbols after the text fonts.
	let rest = defs.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
	let with = |first: &[&str]| -> Vec<String> {
		first.iter().map(|s| s.to_string()).chain(rest.iter().cloned()).collect()
	};
	// The app's text: Selawik (Segoe UI's look, as Epi Info 7 has), then
	// Noto Sans for signs Selawik lacks and Noto Sans Myanmar for Burmese.
	defs.families.insert(
		FontFamily::Proportional,
		with(&["Selawik-Regular", "NotoSans-Regular", "NotoSansMyanmar-Regular"]),
	);
	defs.families.insert(
		FontFamily::Name(HEADING.into()),
		with(&["Selawik-Bold", "NotoSans-Bold", "NotoSansMyanmar-Bold"]),
	);
	defs.families.insert(
		FontFamily::Name(BOLD.into()),
		with(&["Selawik-Bold", "NotoSans-Bold", "NotoSansMyanmar-Bold"]),
	);
	defs.families.insert(
		FontFamily::Name("Myanmar".into()),
		with(&["NotoSansMyanmar-Regular", "NotoSans-Regular"]),
	);
	if forms {
		let regular = with(&["NotoSans-Regular", "NotoSansMyanmar-Regular"]);
		let bold = with(&["NotoSans-Bold", "NotoSansMyanmar-Bold"]);
		crate::form_fonts::add(&mut defs, &regular, &bold);
	}
	ctx.set_fonts(defs);

	// Generous sizes for reading results on screen.
	ctx.all_styles_mut(|style| {
		let heading = FontFamily::Name(HEADING.into());
		style.text_styles = [
			(TextStyle::Heading, FontId::new(TITLE, heading)),
			(TextStyle::Body, FontId::new(BODY, FontFamily::Proportional)),
			(TextStyle::Button, FontId::new(15.0, FontFamily::Proportional)),
			(TextStyle::Small, FontId::new(SMALL, FontFamily::Proportional)),
			(TextStyle::Monospace, FontId::new(14.0, FontFamily::Monospace)),
		]
		.into();
		style.spacing.item_spacing = egui::Vec2::splat(SPACE);
		style.spacing.scroll = scroll_style();
		// room round a button's words (egui's 4 × 1 crowds them), on the 4-pt grid
		style.spacing.button_padding = egui::vec2(10.0, 4.0);
	});
	let high = crate::settings::dir().is_some_and(|d| d.join("high-contrast").exists());
	apply_contrast(ctx, high);
	let saved = crate::settings::dir()
		.and_then(|dir| std::fs::read_to_string(dir.join("text-size")).ok());
	if let Some((_, scale)) = SIZES.iter().find(|(name, _)| Some(*name) == saved.as_deref()) {
		ctx.set_zoom_factor(*scale);
	}
	// files opened before any date box is shown
	date_order(ctx);
}

/// Scroll bars: egui paints the handle in the text colour (near black in
/// the light theme) at full strength under the mouse, which read as a
/// black bar. A thin, soft grey handle instead, shown near the mouse.
pub fn scroll_style() -> egui::style::ScrollStyle {
	egui::style::ScrollStyle {
		bar_width: 8.0,
		dormant_background_opacity: 0.0,
		active_background_opacity: 0.0,
		interact_background_opacity: 0.0,
		dormant_handle_opacity: 0.0,
		active_handle_opacity: 0.25,
		interact_handle_opacity: 0.45,
		..egui::style::ScrollStyle::floating()
	}
}

/// Set the colours of the light and dark themes, plain or in high contrast.
fn apply_contrast(ctx: &egui::Context, high: bool) {
	ctx.data_mut(|d| d.insert_temp(egui::Id::unique("high-contrast"), high));
	ctx.all_styles_mut(|style| {
		let defaults = if style.visuals.dark_mode {
			egui::Visuals::dark()
		} else {
			egui::Visuals::light()
		};
		style.visuals.panel_fill = defaults.panel_fill;
		style.visuals.window_fill = defaults.window_fill;
		let v = &mut style.visuals;
		let ink = egui::Color32::from_gray(if high {
			if v.dark_mode {
				255
			} else {
				0
			}
		} else if v.dark_mode {
			244
		} else {
			24
		});
		v.override_text_color = Some(ink);
		v.weak_text_color =
			Some(egui::Color32::from_gray(if v.dark_mode { 218 } else { 55 }));
		if high {
			let paper = if v.dark_mode {
				egui::Color32::BLACK
			} else {
				egui::Color32::WHITE
			};
			v.panel_fill = paper;
			v.window_fill = paper;
			v.weak_text_color = Some(ink);
		}
		v.hyperlink_color = if v.dark_mode {
			egui::Color32::from_rgb(168, 214, 255)
		} else {
			egui::Color32::from_rgb(0, 58, 116)
		};
		if !high {
			apply_palette(v);
		}
		v.disabled_alpha = 0.82;
		v.widgets.active.bg_stroke = egui::Stroke::new(2.0, ink);
		v.selection.stroke = egui::Stroke::new(2.0, ink);
		v.warn_fg_color = if v.dark_mode {
			COOL.warn
		} else if high {
			egui::Color32::from_rgb(92, 51, 0)
		} else {
			WARM.warn
		};
		v.error_fg_color = if v.dark_mode {
			egui::Color32::LIGHT_RED
		} else {
			egui::Color32::from_rgb(125, 0, 0)
		};
	});
}

/// The app's own light or dark look, for a patch of screen whose
/// background is fixed (an Epi Info 7 group box keeps its designed colour,
/// so a light box in the dark theme is drawn as light).
pub fn visuals_on(light: bool) -> egui::Visuals {
	let mut v = if light { egui::Visuals::light() } else { egui::Visuals::dark() };
	let ink = egui::Color32::from_gray(if light { 24 } else { 244 });
	v.override_text_color = Some(ink);
	v.weak_text_color = Some(egui::Color32::from_gray(if light { 55 } else { 218 }));
	v.widgets.active.bg_stroke = egui::Stroke::new(2.0, ink);
	v.selection.stroke = egui::Stroke::new(2.0, ink);
	apply_palette(&mut v);
	v
}

/// The light theme's colours: a calm blue-grey from ggthemes' Tableau
/// "Blue Light" sequential palette (#E5E5E5 to #C4D8F3), near-white text
/// boxes, a deep blue for links and focus and a dark orange for warnings;
/// text on each passes WCAG AA.
pub struct Palette {
	/// Window background (panels).
	pub paper: egui::Color32,
	/// Dialogs and menus.
	pub window: egui::Color32,
	/// Text boxes, the form page, output.
	pub field: egui::Color32,
	/// Alternate table rows.
	pub stripe: egui::Color32,
	/// Lines and borders.
	pub line: egui::Color32,
	/// Buttons: resting, under the pointer, pressed.
	pub button: egui::Color32,
	pub button_hover: egui::Color32,
	pub button_down: egui::Color32,
	/// Selected items (Blue Light's blue end).
	pub selected: egui::Color32,
	/// Links and the focus ring (from #0054FF).
	pub blue: egui::Color32,
	/// Warnings (from #FF5500).
	pub warn: egui::Color32,
	pub primary: egui::Color32,
	pub primary_text: egui::Color32,
	pub control_border: egui::Color32,
}

pub const WARM: Palette = Palette {
	// white and a slight neutral grey, as Epi Info 7's start window
	paper: egui::Color32::WHITE,
	window: egui::Color32::WHITE,
	field: egui::Color32::WHITE,
	stripe: egui::Color32::from_rgb(0xF2, 0xF2, 0xF3),
	line: egui::Color32::from_rgb(0xD6, 0xD7, 0xD9),
	button: egui::Color32::from_rgb(0xED, 0xEE, 0xEF),
	button_hover: egui::Color32::from_rgb(0xDC, 0xE6, 0xF2),
	button_down: egui::Color32::from_rgb(0xCC, 0xDD, 0xF4),
	selected: egui::Color32::from_rgb(0xD0, 0xE0, 0xF6),
	blue: WARM_BLUE,
	warn: egui::Color32::from_rgb(0xA8, 0x43, 0x00),
	primary: WARM_BLUE,
	primary_text: egui::Color32::WHITE,
	control_border: egui::Color32::from_rgb(0x68, 0x78, 0x8B),
};

const WARM_BLUE: egui::Color32 = egui::Color32::from_rgb(0x1F, 0x4F, 0x9A);

pub const COOL: Palette = Palette {
	paper: egui::Color32::from_gray(27),
	window: egui::Color32::from_gray(27),
	field: egui::Color32::from_gray(10),
	stripe: egui::Color32::from_gray(35),
	line: egui::Color32::from_gray(60),
	button: egui::Color32::from_gray(45),
	button_hover: egui::Color32::from_gray(60),
	button_down: egui::Color32::from_gray(66),
	selected: egui::Color32::from_rgb(0x20, 0x42, 0x64),
	blue: egui::Color32::from_rgb(168, 214, 255),
	warn: egui::Color32::LIGHT_YELLOW,
	primary: egui::Color32::from_rgb(0x2D, 0x6C, 0xC0),
	primary_text: egui::Color32::WHITE,
	control_border: egui::Color32::from_gray(150),
};

pub fn palette(visuals: &egui::Visuals) -> &'static Palette {
	if visuals.dark_mode {
		&COOL
	} else {
		&WARM
	}
}

fn apply_palette(v: &mut egui::Visuals) {
	let w = palette(v);
	v.panel_fill = w.paper;
	v.window_fill = w.window;
	v.extreme_bg_color = w.field;
	v.text_edit_bg_color = Some(w.field);
	v.faint_bg_color = w.stripe;
	v.code_bg_color = w.stripe;
	v.window_stroke.color = w.line;
	v.selection.bg_fill = w.selected;
	v.hyperlink_color = w.blue;
	let widgets = &mut v.widgets;
	widgets.noninteractive.bg_fill = w.paper;
	widgets.noninteractive.weak_bg_fill = w.paper;
	widgets.noninteractive.bg_stroke.color = w.line;
	for (state, fill) in [
		(&mut widgets.inactive, w.button),
		(&mut widgets.hovered, w.button_hover),
		(&mut widgets.active, w.button_down),
		(&mut widgets.open, w.button_hover),
	] {
		state.bg_fill = fill;
		state.weak_bg_fill = fill;
	}
	// buttons keep the soft line; text boxes that need a 3:1 edge use control_border
	widgets.inactive.bg_stroke = egui::Stroke::new(1.0, w.line);
	widgets.hovered.bg_stroke.color = w.blue;
	for state in [
		&mut widgets.inactive,
		&mut widgets.hovered,
		&mut widgets.active,
		&mut widgets.open,
	] {
		state.corner_radius = egui::CornerRadius::same(RADIUS);
	}
}

/// Contrast of two colours (WCAG relative luminance).
pub fn contrast(a: egui::Color32, b: egui::Color32) -> f32 {
	let lum = |c: egui::Color32| {
		let ch = |x: u8| {
			let x = f32::from(x) / 255.0;
			if x <= 0.039_28 {
				x / 12.92
			} else {
				((x + 0.055) / 1.055).powf(2.4)
			}
		};
		0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
	};
	let (x, y) = (lum(a), lum(b));
	(x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[cfg(test)]
mod warm_tests {
	use super::*;

	#[test]
	fn warm_theme_text_passes_wcag_aa() {
		let ink = egui::Color32::from_gray(24);
		for (name, bg) in [
			("paper", WARM.paper),
			("field", WARM.field),
			("stripe", WARM.stripe),
			("button", WARM.button),
			("selected", WARM.selected),
		] {
			assert!(contrast(ink, bg) >= 7.0, "{name}");
		}
		for (name, fg) in [("blue", WARM.blue), ("warn", WARM.warn)] {
			assert!(
				contrast(fg, WARM.paper) >= 4.5,
				"{name}: {}",
				contrast(fg, WARM.paper)
			);
		}
	}
}

const SIZES: [(&str, f32); 3] = [("Normal", 1.0), ("Large", 1.2), ("Larger", 1.4)];

const THEMES: [(&str, egui::ThemePreference); 3] = [
	("light", egui::ThemePreference::Light),
	("dark", egui::ThemePreference::Dark),
	("auto", egui::ThemePreference::System),
];

/// The value of a program's `--theme` option: light or dark; anything else
/// leaves the person's own choice.
pub fn theme_option(value: Option<&str>) -> Option<egui::ThemePreference> {
	match value {
		Some("light") => Some(egui::ThemePreference::Light),
		Some("dark") => Some(egui::ThemePreference::Dark),
		_ => None,
	}
}

/// Apply the shared Display choice unless this launch specifies a theme.
pub fn load_theme(ctx: &egui::Context, override_theme: Option<egui::ThemePreference>) {
	let theme = override_theme.or_else(|| {
		let saved = std::fs::read_to_string(crate::settings::dir()?.join("theme")).ok()?;
		THEMES.iter().find(|(key, _)| *key == saved.trim()).map(|(_, theme)| *theme)
	});
	if let Some(theme) = theme {
		ctx.set_theme(theme);
	}
}

pub fn display_menu(ui: &mut egui::Ui) {
	ui.menu_button(crate::lang::tr("Display"), display_controls);
}

/// The Display menu's choices: theme, high contrast and text size. Each is
/// remembered for all the programs.
pub(crate) fn display_controls(ui: &mut egui::Ui) {
	use crate::lang::tr;
	ui.label(tr("Theme"));
	for ((key, theme), name) in THEMES.into_iter().zip([tr("Light"), tr("Dark"), tr("Auto")]) {
		if ui.selectable_label(ui.ctx().options(|o| o.theme_preference == theme), name)
			.clicked()
		{
			ui.ctx().set_theme(theme);
			crate::settings::remember("theme", key);
		}
	}
	let mut high =
		ui.ctx().data(|d| d.get_temp(egui::Id::unique("high-contrast")).unwrap_or(false));
	if ui.checkbox(&mut high, tr("High contrast")).changed() {
		apply_contrast(ui.ctx(), high);
		if high {
			crate::settings::remember("high-contrast", "");
		} else if let Some(dir) = crate::settings::dir() {
			let gone = epi_data::files::remove_if_there(&dir.join("high-contrast"));
			epi_data::files::report("remember this choice", gone);
		}
	}
	ui.separator();
	ui.label(tr("Typing dates"));
	let now = date_order(ui.ctx());
	for o in epi_data::DateOrder::ALL {
		if ui.selectable_label(now == o, o.label()).clicked() {
			set_date_order(ui.ctx(), o);
		}
	}
	ui.separator();
	ui.label(tr("Text size"));
	for (name, scale) in SIZES {
		if ui.selectable_label((ui.ctx().zoom_factor() - scale).abs() < 0.01, tr(name))
			.clicked()
		{
			ui.ctx().set_zoom_factor(scale);
			remember_text_size(name);
		}
	}
}

/// How typed dates are read (Display → Typing dates), saved in
/// settings/date-order; DD/MM/YYYY until chosen. Files read on this thread
/// follow it too.
pub fn date_order(ctx: &egui::Context) -> epi_data::DateOrder {
	let id = egui::Id::unique("date-order");
	if let Some(o) = ctx.data(|d| d.get_temp::<epi_data::DateOrder>(id)) {
		epi_data::date::set_typing(o);
		return o;
	}
	let o = crate::settings::dir()
		.and_then(|dir| std::fs::read_to_string(dir.join("date-order")).ok())
		.and_then(|s| epi_data::DateOrder::from_name(&s))
		.unwrap_or_default();
	ctx.data_mut(|d| d.insert_temp(id, o));
	epi_data::date::set_typing(o);
	o
}

fn set_date_order(ctx: &egui::Context, o: epi_data::DateOrder) {
	ctx.data_mut(|d| d.insert_temp(egui::Id::unique("date-order"), o));
	epi_data::date::set_typing(o);
	crate::settings::remember("date-order", o.name());
}

/// Keep the chosen text size for next time (settings/text-size).
fn remember_text_size(name: &str) {
	crate::settings::remember("text-size", name);
}

/// `--font-sample`: titles, body text in several scripts, and a column of
/// numbers to check that digits line up.
pub fn sample(ui: &mut egui::Ui) {
	ui.heading("Malaria surveillance, Tak province");
	ui.label("Crude and adjusted odds ratios, 95% confidence intervals.");
	ui.add_space(8.0);
	for (lang, text) in [
		("Burmese", "ငှက်ဖျားရောဂါ စောင့်ကြည့်ခြင်း — ကွင်းဆင်းစစ်တမ်း ၂၀၂၆"),
		("Thai", "การเฝ้าระวังโรคมาลาเรีย จังหวัดตาก"),
		("Vietnamese", "Giám sát bệnh sốt rét ở tỉnh Gia Lai"),
		("French", "Surveillance épidémiologique, déclaration obligatoire"),
	] {
		ui.horizontal(|ui| {
			ui.add_sized(
				[110.0, 20.0],
				egui::Label::new(egui::RichText::new(lang).weak()),
			);
			ui.label(text);
		});
	}
	ui.add_space(12.0);
	ui.label(egui::RichText::new("Digits (right-aligned; should line up)").strong());
	egui::Grid::new("digits").striped(true).show(ui, |ui| {
		for v in ["1.4585", "11.1111", "6.5005", "0.0024", "38.3270", "147.0000"] {
			ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
				ui.label(v);
			});
			ui.end_row();
		}
	});
}

#[cfg(test)]
mod tests {
	use super::*;

	fn luminance(c: egui::Color32) -> f64 {
		let linear = |byte: u8| {
			let v = f64::from(byte) / 255.0;
			if v <= 0.04045 {
				v / 12.92
			} else {
				((v + 0.055) / 1.055).powf(2.4)
			}
		};
		0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b())
	}

	/// Every text colour on every background reaches WCAG AA (4.5:1).
	fn assert_contrast(theme: egui::Theme, v: &egui::Visuals) {
		let inks = [
			v.text_color(),
			v.weak_text_color(),
			v.hyperlink_color,
			v.error_fg_color,
			v.warn_fg_color,
		];
		for ink in inks {
			for bg in [v.panel_fill, v.window_fill, v.extreme_bg_color] {
				let (a, b) = (luminance(ink), luminance(bg));
				assert!(
					(a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5,
					"{theme:?} {ink:?} on {bg:?}"
				);
			}
		}
	}

	fn assert_control_contrast(v: &egui::Visuals) {
		let p = palette(v);
		assert!(contrast(p.primary_text, p.primary) >= 4.5);
		for bg in [p.paper, p.window, p.field] {
			assert!(contrast(p.primary, bg) >= 3.0);
			assert!(contrast(p.control_border, bg) >= 3.0);
		}
		for bg in [p.button, p.button_hover, p.button_down, p.selected, p.stripe] {
			for ink in [v.text_color(), v.weak_text_color()] {
				assert!(contrast(ink, bg) >= 4.5);
			}
		}
	}

	#[test]
	fn text_meets_aa_on_both_themes() {
		let ctx = egui::Context::default();
		for high in [false, true] {
			apply_contrast(&ctx, high);
			for theme in [egui::Theme::Light, egui::Theme::Dark] {
				let style = ctx.style_of(theme);
				let v = &style.visuals;
				assert_contrast(theme, v);
				if !high {
					assert_control_contrast(v);
				}
			}
		}
	}
}
