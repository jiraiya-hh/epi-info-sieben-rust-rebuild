//! Shared Tools → Options and Help → About windows.

use crate::lang::tr;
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
	if ui.button(tr("About")).clicked() {
		open_about(ui.ctx());
		ui.close();
	}
}

pub fn menus(ui: &mut egui::Ui) {
	menus_with_tools(ui, |_| {});
}

pub(crate) fn menus_with_tools(ui: &mut egui::Ui, tools: impl FnOnce(&mut egui::Ui)) {
	ui.menu_button(tr("Tools"), |ui| {
		options_item(ui);
		tools(ui);
	});
	ui.menu_button(tr("Help"), |ui| {
		about_item(ui);
		guide_items(ui);
	});
}

/// The manual, the user guide and the command reference: written to the settings
/// folder and opened in the browser, from every program's Help. Returns what
/// to tell the user when one was chosen.
pub fn guide_items(ui: &mut egui::Ui) -> Option<String> {
	let mut said = None;
	for (label, page) in [
		("User manual", "manual.html"),
		("User guide", "guide.html"),
		("Command reference", "commands.html"),
	] {
		if ui.button(tr(label)).clicked() {
			said = Some(open_guide(page));
			ui.close();
		}
	}
	said
}

const GUIDE: &str = include_str!("../../../apps/launcher/src/guide.html");
const COMMANDS: &str = include_str!("../../../docs/commands.html");
/// Made from docs/manual.md by docs/build-pages.sh.
const MANUAL: &str = include_str!("../../../docs/manual.html");
/// The Epi Info language: the manual links to it.
const LANGUAGE: &str = include_str!("../../../docs/language.html");
/// The practice files of the manual and of the language page.
const PRACTICE: [(&str, &str); 6] = [
	("oswego.csv", include_str!("../../../docs/manual/oswego.csv")),
	("linelist.csv", include_str!("../../../docs/manual/linelist.csv")),
	("villages.csv", include_str!("../../../docs/manual/villages.csv")),
	("stock.csv", include_str!("../../../docs/manual/stock.csv")),
	("people.csv", include_str!("../../../docs/manual/people.csv")),
	("water.csv", include_str!("../../../docs/manual/water.csv")),
];

/// The guide's pictures; the manual carries its own. Drawn by make.py there.
const PICTURES: [(&str, &str); 4] = [
	("work.svg", include_str!("../../../docs/pictures/work.svg")),
	("files.svg", include_str!("../../../docs/pictures/files.svg")),
	("day.svg", include_str!("../../../docs/pictures/day.svg")),
	("key.svg", include_str!("../../../docs/pictures/key.svg")),
];

/// Write the manual with its practice files, the language page, the guide and
/// the command reference beside each other, so the links between them work offline.
fn write_guides(dir: &std::path::Path) -> std::io::Result<()> {
	std::fs::create_dir_all(dir)?;
	let guide = GUIDE.replace("../../../docs/", "");
	std::fs::write(dir.join("commands.html"), COMMANDS)?;
	std::fs::write(dir.join("guide.html"), guide)?;
	std::fs::write(dir.join("manual.html"), MANUAL)?;
	std::fs::write(dir.join("language.html"), LANGUAGE)?;
	let pictures = dir.join("pictures");
	std::fs::create_dir_all(&pictures)?;
	PICTURES.iter().try_for_each(|(name, text)| std::fs::write(pictures.join(name), text))?;
	PRACTICE.iter().try_for_each(|(name, text)| std::fs::write(dir.join(name), text))
}

/// Write the help pages in the settings folder (or where a snap browser can
/// read them), then open `page` in the
/// browser.
pub fn open_guide(page: &str) -> String {
	let dir = epi_data::pages::snap_folder()
		.map(|folder| folder.join("sieben-help"))
		.or_else(settings::dir)
		.unwrap_or_else(std::env::temp_dir);
	match write_guides(&dir) {
		Ok(()) => crate::files::open_with_desktop(&dir.join(page)),
		Err(e) => format!("Could not write the guide: {e}"),
	}
}

pub fn tools_menu(ui: &mut egui::Ui) {
	ui.menu_button(tr("Tools"), options_item);
}

/// The Options… item, for a window that builds its own Tools menu.
pub fn options_item(ui: &mut egui::Ui) {
	if ui.button(tr("Options…")).clicked() {
		open_options(ui.ctx());
		ui.close();
	}
}

pub fn windows_open(ctx: &egui::Context) -> bool {
	ctx.data(|d| {
		d.get_temp::<bool>(about_id()).unwrap_or(false)
			|| d.get_temp::<(settings::Defaults, String)>(options_id()).is_some()
	})
}

/// About and Options. `analysis`: this program reads data, so Options also
/// shows the Classic Analysis defaults (Enter and StatCalc do not).
pub fn windows(ctx: &egui::Context, analysis: bool) {
	windows_with(ctx, analysis, |_| {});
}

/// The same, with `updates` under the version and beside the choice to be told
/// of new versions: the start window looks for them there.
pub fn windows_with(ctx: &egui::Context, analysis: bool, mut updates: impl FnMut(&mut egui::Ui)) {
	let mut about = ctx.data(|d| d.get_temp::<bool>(about_id())).unwrap_or(false);
	if about && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
		ctx.data_mut(|d| d.insert_temp(about_id(), false));
	} else if about {
		egui::Window::new(tr("About Epi Info Sieben"))
			.open(&mut about)
			.collapsible(false)
			.resizable(false)
			.show(ctx, |ui| {
				crate::line_logo(ui, 72.0);
				ui.label(concat!("Version ", env!("CARGO_PKG_VERSION")));
				updates(ui);
				ui.label(concat!("Licence  ", env!("CARGO_PKG_LICENSE")));
				ui.label(tr("An independent rebuild. CDC does not make or support Sieben."));
				ui.hyperlink_to(
					tr("Credits"),
					concat!(
						env!("CARGO_PKG_REPOSITORY"),
						"/blob/rust-rebuild/epiinfo-rs/docs/who-made-it.md"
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
	egui::Window::new(tr("Options"))
		.open(&mut open)
		.collapsible(false)
		.default_width(430.0)
		.default_height(660.0)
		.show(ctx, |ui| {
			egui::ScrollArea::vertical().show(ui, |ui| {
				ui.heading(tr("Updates"));
				let mut tell = defaults.tell_new_version == Some(true);
				if ui.checkbox(&mut tell, tr("Tell me when a new version is out"))
					.changed()
				{
					defaults.tell_new_version = Some(tell);
				}
				updates(ui);
				ui.separator();
				ui.heading(tr("Display"));
				ui.label(tr("Display changes apply as you choose them."));
				fonts::display_controls(ui);
				ui.separator();
				language_controls(ui, &mut defaults, &mut error);
				ui.separator();
				ui.heading(tr("Working folder"));
				ui.text_edit_singleline(&mut defaults.folder);
				ui.label(tr("Starting folder for file pickers and new projects, and for analysis output."));
				ui.separator();
				if analysis {
					analysis_defaults(ui, &mut defaults);
				}
				if !error.is_empty() {
					ui.label(&error);
				}
				if ui.button(tr("Save defaults")).clicked() {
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

/// Language: English, a built-in one, or a coordinator's table; Export
/// writes every text with its translation, to fill in.
fn language_controls(ui: &mut egui::Ui, defaults: &mut settings::Defaults, note: &mut String) {
	ui.heading(tr("Language"));
	let current = crate::lang::BUILT_IN
		.iter()
		.find(|(code, _, _)| *code == defaults.language)
		.map_or(
			if defaults.language.is_empty() { "English" } else { tr("Language table") },
			|(_, name, _)| name,
		);
	egui::ComboBox::from_id_salt("language").selected_text(current).show_ui(ui, |ui| {
		ui.selectable_value(&mut defaults.language, String::new(), "English");
		for (code, name, _) in crate::lang::BUILT_IN {
			ui.selectable_value(&mut defaults.language, code.to_string(), name);
		}
	});
	ui.horizontal(|ui| {
		ui.label(tr("Or a language table (CSV):"));
		let mut path =
			if crate::lang::BUILT_IN.iter().any(|(c, _, _)| *c == defaults.language) {
				String::new()
			} else {
				defaults.language.clone()
			};
		if ui.text_edit_singleline(&mut path).changed() {
			defaults.language = path;
		}
	});
	ui.label(tr("Save defaults, then open a window again to see it."));
	if ui.button(tr("Export language table")).clicked() {
		let file = defaults.working_folder().join("language-table.csv");
		*note = match std::fs::create_dir_all(defaults.working_folder()).and_then(|()| {
			std::fs::write(&file, crate::lang::export(&defaults.language))
		}) {
			Ok(()) => format!("{} {}", tr("Saved"), file.display()),
			Err(err) => format!("{err}"),
		};
	}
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

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn escape_closes_about_and_keeps_options() {
		let ctx = egui::Context::default();
		ctx.data_mut(|d| {
			d.insert_temp(about_id(), true);
			d.insert_temp(options_id(), (settings::Defaults::default(), String::new()));
		});
		let input = egui::RawInput {
			events: vec![egui::Event::Key {
				key: egui::Key::Escape,
				physical_key: None,
				pressed: true,
				repeat: false,
				modifiers: egui::Modifiers::NONE,
			}],
			..Default::default()
		};
		ctx.run_ui(input, |ui| windows(ui.ctx(), false)).textures_delta.clear();
		assert_eq!(ctx.data(|d| d.get_temp::<bool>(about_id())), Some(false));
		assert!(ctx
			.data(|d| d.get_temp::<(settings::Defaults, String)>(options_id()))
			.is_some());
	}

	/// Every page or picture a help page names is written beside it.
	#[test]
	fn help_pages_link_to_each_other_offline() {
		let dir = std::env::temp_dir().join(format!("sieben-help-{}", std::process::id()));
		super::write_guides(&dir).unwrap();
		for page in ["manual.html", "language.html", "guide.html", "commands.html"] {
			let text = std::fs::read_to_string(dir.join(page)).unwrap();
			let named = ["href=\"", "src=\""].map(|mark| text.split(mark).skip(1));
			for link in named.into_iter().flatten().filter_map(|t| t.split('"').next())
			{
				let file = link.split('#').next().unwrap();
				if !file.is_empty() && !file.contains(':') {
					assert!(dir.join(file).is_file(), "{page} links to {link}");
				}
			}
		}
		std::fs::remove_dir_all(&dir).unwrap();
	}
}
