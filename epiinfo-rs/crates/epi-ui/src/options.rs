//! Shared Tools → Options and Help → About windows.

use crate::{fonts, settings};
use eframe::egui;

fn options_id() -> egui::Id {
	egui::Id::unique("sieben-options")
}
fn about_id() -> egui::Id {
	egui::Id::unique("sieben-about")
}

pub fn open_options(ctx: &egui::Context) {
	ctx.data_mut(|d| d.insert_temp(options_id(), (settings::Defaults::load(), String::new())));
}

pub fn open_about(ctx: &egui::Context) {
	ctx.data_mut(|d| d.insert_temp(about_id(), true));
}

pub fn about_item(ui: &mut egui::Ui) {
	if ui.button("About").clicked() {
		open_about(ui.ctx());
		ui.close();
	}
}

pub fn menus(ui: &mut egui::Ui) {
	tools_menu(ui);
	ui.menu_button("Help", about_item);
}

pub fn tools_menu(ui: &mut egui::Ui) {
	ui.menu_button("Tools", options_item);
}

/// The Options… item, for a window that builds its own Tools menu.
pub fn options_item(ui: &mut egui::Ui) {
	if ui.button("Options…").clicked() {
		open_options(ui.ctx());
		ui.close();
	}
}

/// About and Options. `analysis`: this program reads data, so Options also
/// shows the Classic Analysis defaults (Enter and StatCalc do not).
pub fn windows(ctx: &egui::Context, analysis: bool) {
	let mut about = ctx.data(|d| d.get_temp::<bool>(about_id())).unwrap_or(false);
	if about {
		egui::Window::new("About Epi Info Sieben")
			.open(&mut about)
			.collapsible(false)
			.resizable(false)
			.show(ctx, |ui| {
				ui.label(concat!("Version ", env!("CARGO_PKG_VERSION")));
				ui.label(concat!("Licence  ", env!("CARGO_PKG_LICENSE")));
				ui.label("An independent rebuild. CDC does not make or support Sieben.");
				ui.hyperlink_to(
					"Credits",
					concat!(
						env!("CARGO_PKG_REPOSITORY"),
						"/blob/rust-rebuild/docs/who-made-it.md"
					),
				);
			});
		ctx.data_mut(|d| d.insert_temp(about_id(), about));
	}
	let Some((mut defaults, mut error)) =
		ctx.data(|d| d.get_temp::<(settings::Defaults, String)>(options_id()))
	else {
		return;
	};
	let mut open = true;
	let mut done = false;
	egui::Window::new("Options")
		.open(&mut open)
		.collapsible(false)
		.default_width(430.0)
		.default_height(660.0)
		.show(ctx, |ui| {
			egui::ScrollArea::vertical().show(ui, |ui| {
				ui.heading("Display");
				ui.label("Display changes apply as you choose them.");
				fonts::display_controls(ui);
				ui.separator();
				ui.heading("Working folder");
				ui.text_edit_singleline(&mut defaults.folder);
				ui.label("Starting folder for file pickers and new projects, and for analysis output.");
				ui.separator();
				if analysis {
					analysis_defaults(ui, &mut defaults);
				}
				if !error.is_empty() {
					ui.label(&error);
				}
				if ui.button("Save defaults").clicked() {
					match defaults.save() {
						Ok(()) => done = true,
						Err(err) => {
							error = format!(
								"Could not save defaults: {err}"
							)
						}
					}
				}
			});
		});
	ctx.data_mut(|d| {
		if open && !done {
			d.insert_temp(options_id(), (defaults, error));
		} else {
			d.remove::<(settings::Defaults, String)>(options_id());
		}
	});
}

fn analysis_defaults(ui: &mut egui::Ui, defaults: &mut settings::Defaults) {
	ui.heading("Classic Analysis defaults");
	ui.label("Used when starting a new session.");
	egui::Grid::new("analysis-defaults").show(ui, |ui| {
		for (label, value) in [
			("Yes label", &mut defaults.yes),
			("No label", &mut defaults.no),
			("Missing label", &mut defaults.missing),
		] {
			ui.label(label);
			ui.text_edit_singleline(value);
			ui.end_row();
		}
	});
	for (label, value, choices) in [
		(
			"Statistics",
			&mut defaults.statistics,
			&["None", "Minimal", "Intermediate", "Complete"][..],
		),
		(
			"Project records to read",
			&mut defaults.records,
			&["Undeleted", "Deleted", "All"][..],
		),
	] {
		ui.label(label);
		egui::ComboBox::from_id_salt(label).selected_text(&*value).show_ui(ui, |ui| {
			for &choice in choices {
				ui.selectable_value(value, choice.into(), choice);
			}
		});
	}
	ui.checkbox(&mut defaults.percents, "Show row and column percentages in tables");
	ui.checkbox(&mut defaults.include_missing, "Include missing values in frequencies");
}
