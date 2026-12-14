//! What the Epi Info Sieben windows share: fonts, the file window, portable
//! mode, the recent-projects list, launching, settings and crash logs.

pub mod crash;
pub mod files;
pub mod fonts;
pub mod form_fonts;
pub mod icons;
pub mod launch;
pub mod options;
pub mod portable;
pub mod recent;
pub mod report;
pub mod settings;

pub fn app_bar(
	ui: &mut eframe::egui::Ui,
	name: impl Into<eframe::egui::RichText>,
	left: impl FnOnce(&mut eframe::egui::Ui),
) {
	use eframe::egui;
	ui.horizontal(|ui| {
		ui.heading(name);
		ui.add_space(fonts::SPACE_L);
		left(ui);
		ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
			fonts::display_menu(ui);
			options::menus(ui);
		});
	});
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

/// Show a result table with numeric columns aligned and its copyable text below.
pub fn report(ui: &mut eframe::egui::Ui, rows: &[Vec<String>], missing: u64, plain: &str) {
	use eframe::egui;
	egui::Grid::new(ui.next_auto_id()).striped(true).show(ui, |ui| {
		for (r, row) in rows.iter().enumerate() {
			for (c, cell) in row.iter().enumerate() {
				if r == 0 {
					ui.strong(cell);
				} else if c == 0 {
					ui.label(cell);
				} else {
					ui.with_layout(
						egui::Layout::right_to_left(egui::Align::Center),
						|ui| ui.monospace(cell),
					);
				}
			}
			ui.end_row();
		}
	});
	if missing > 0 {
		ui.label(format!("{missing} missing, excluded"));
	}
	ui.collapsing("Plain text", |ui| ui.monospace(plain.trim()));
}
