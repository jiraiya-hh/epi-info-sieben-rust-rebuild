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

/// Show a result table with numeric columns aligned and copyable text on right-click.
pub fn report(
	ui: &mut eframe::egui::Ui,
	rows: &[Vec<String>],
	missing: u64,
	plain: &str,
	header_rows: &[usize],
	tail: &str,
) {
	use eframe::egui;
	let table = egui::Grid::new(ui.next_auto_id()).striped(true).show(ui, |ui| {
		for (r, row) in rows.iter().enumerate() {
			for (c, cell) in row.iter().enumerate() {
				if header_rows.contains(&r) {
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
	table.response.context_menu(|ui| {
		if ui.button("Copy as text").clicked() {
			ui.ctx().copy_text(plain.trim().to_owned());
			ui.close();
		}
	});
	if missing > 0 {
		ui.label(format!("{missing} missing, excluded"));
	}
	if !tail.is_empty() {
		ui.monospace(tail.trim());
	}
}
