//! Receive runs in its own process so it can keep taking in records while
//! people work in Enter. It lists the projects others on the same Wi-Fi
//! can send to, each with its key, and what came in.

use super::desk::{call_file, Desk, Only, Row, State};
use super::firewall;
use crate::computers::settings::Settings;
use crate::phone::far::Reach;
use crate::tr;
use eframe::egui;
use epi_ui::fonts::{SPACE, SPACE_L};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

struct Receive {
	desk: Desk,
	files: epi_ui::files::FileWindow,
	/// The project that shall get a new key, when it is asked once more.
	renewing: Option<String>,
	/// Asked whether to close although others may send.
	closing: bool,
	/// What went wrong with a button.
	problem: Option<String>,
	shot: Option<epi_ui::shot::Shot>,
	_only: Only,
}

/// A button of one project.
enum Press {
	Start(String),
	Stop(String),
	Remove(String),
	Renew(String),
	Enter(String),
}

/// Open the window, or bring the one that is open to the front.
pub fn run(
	theme: Option<egui::ThemePreference>,
	shot: Option<std::path::PathBuf>,
) -> eframe::Result {
	let failed = |why: String| eframe::Error::AppCreation(why.into());
	let settings = Settings::file().map_err(failed)?;
	let Some(only) = Only::take(&settings).map_err(failed)? else {
		return call(&settings).map_err(failed);
	};
	let portable = epi_ui::portable::setup();
	let options = eframe::NativeOptions {
		viewport: epi_ui::dock::viewport(epi_ui::dock::Tool::Receive)
			.with_title("Receive — Epi Info Sieben")
			.with_inner_size([760.0, 620.0])
			.with_min_inner_size([560.0, 400.0]),
		persist_window: shot.is_none(),
		persistence_path: epi_ui::portable::settings(&portable, "receive"),
		..epi_ui::lifecycle::native_options()
	};
	eframe::run_native(
		"EpiInfoReceive",
		options,
		Box::new(move |cc| {
			let ctx = &cc.egui_ctx;
			epi_ui::fonts::install_for_forms(ctx);
			epi_ui::lifecycle::started(ctx);
			epi_ui::lifecycle::keep_on_screen(ctx);
			epi_ui::fonts::load_theme(ctx, theme);
			come_when_called(ctx, &settings);
			let wake = ctx.clone();
			let wake = Arc::new(move || wake.request_repaint());
			Ok(Box::new(Receive {
				desk: Desk::new(settings, Reach::Near, wake),
				files: Default::default(),
				renewing: None,
				closing: false,
				problem: None,
				shot: shot.map(epi_ui::shot::Shot::new),
				_only: only,
			}))
		}),
	)
}

/// Ask an open Receive window to come to the front.
pub fn call(settings: &Path) -> Result<(), String> {
	let now = epi_data::DateTime::local_now().to_string();
	std::fs::write(call_file(settings), now).map_err(|e| e.to_string())
}

/// A minimised window draws nothing, so a thread of its own looks for calls.
fn come_when_called(ctx: &egui::Context, settings: &Path) {
	let (ctx, file) = (ctx.clone(), call_file(settings));
	std::thread::spawn(move || {
		let called = || std::fs::metadata(&file).and_then(|m| m.modified()).ok();
		let mut last = called();
		loop {
			std::thread::sleep(Duration::from_millis(700));
			let now = called();
			if now != last {
				last = now;
				epi_ui::lifecycle::to_front(&ctx);
			}
		}
	});
}

impl eframe::App for Receive {
	/// Also called while the window is minimised.
	fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
		#[cfg(target_os = "macos")]
		epi_ui::lifecycle::close_shortcuts(ctx);
		self.desk.update();
		if std::mem::take(&mut self.desk.alarm) {
			let call = egui::UserAttentionType::Critical;
			ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(call));
		}
		// the files are looked at now and then
		ctx.request_repaint_after(Duration::from_secs(2));
	}

	fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
		let ctx = ui.ctx().clone();
		epi_ui::options::windows(&ctx, false);
		epi_ui::report::bar(ui, "enter");
		if let Some(shot) = &mut self.shot {
			shot.step(&ctx, 5, true);
		}
		self.files.set_parent(frame);
		if let Some((_, file)) = self.files.take() {
			self.desk.start(&file.display().to_string());
		}
		egui::Panel::top("app-bar").show(ui, |ui| {
			ui.add_space(SPACE);
			epi_ui::app_bar(ui, tr("Receive"), |_| {});
			ui.add_space(SPACE);
		});
		egui::CentralPanel::default().show(ui, |ui| {
			egui::ScrollArea::vertical().show(ui, |ui| self.page(ui));
		});
		self.clash_window(&ctx);
		self.renew_window(&ctx);
		self.close_window(&ctx);
	}
}

impl Receive {
	fn page(&mut self, ui: &mut egui::Ui) {
		ui.add_space(SPACE);
		self.state_ui(ui);
		for why in [&self.desk.error, &self.problem].into_iter().flatten() {
			ui.colored_label(ui.visuals().error_fg_color, why);
		}
		ui.add_space(SPACE_L);
		let mut press = None;
		for row in &self.desk.rows {
			press = row_ui(ui, row).or(press);
			ui.add_space(SPACE);
		}
		if ui.button(tr("Add a project…")).clicked() {
			const TYPES: (&str, &[&str]) = ("Epi Info project (.db)", &["db"]);
			let start = epi_ui::files::start_dir("");
			self.files.show(ui.ctx(), "add", "Add a project", start, TYPES, None);
		}
		if let Some(press) = press {
			self.press(press);
		}
		ui.add_space(SPACE_L);
		egui::CollapsingHeader::new(tr("How others connect"))
			.default_open(self.desk.rows.is_empty())
			.show(ui, how_ui);
		if let Some(port) = self.desk.port() {
			ui.collapsing(tr("If others cannot connect"), |ui| {
				ui.label(tr("Are both computers on the same Wi-Fi? Some guest networks keep them apart: use this computer's hotspot."));
				ui.add_space(4.0);
				firewall::help_ui(ui, port);
			});
		}
		self.news_ui(ui);
	}

	fn state_ui(&self, ui: &mut egui::Ui) {
		ui.strong(tr("Other computers on this Wi-Fi → this computer"));
		ui.label(if self.desk.is_on() {
			tr("Ready. They can send now.")
		} else {
			tr("Nothing is received now.")
		});
		ui.weak(tr("Keep this window open and the computer awake. You can minimise the window and work in Enter."));
		firewall::before_windows_asks(ui);
	}

	fn news_ui(&self, ui: &mut egui::Ui) {
		if self.desk.news.is_empty() {
			return;
		}
		ui.add_space(SPACE_L);
		epi_ui::section(ui, tr("What came in"));
		egui::Grid::new("news").num_columns(3).spacing([16.0, 4.0]).show(ui, |ui| {
			for line in &self.desk.news {
				ui.weak(&line.time);
				ui.label(&line.project);
				ui.label(&line.text);
				ui.end_row();
			}
		});
	}

	fn press(&mut self, press: Press) {
		self.problem = None;
		match press {
			Press::Start(path) => self.desk.start(&path),
			Press::Stop(path) => self.desk.stop(&path),
			Press::Remove(path) => self.desk.remove(&path),
			Press::Renew(path) => self.renewing = Some(path),
			Press::Enter(path) => {
				let started = epi_ui::launch::launch("epi-enter", &[path]);
				self.problem = started.err();
			}
		}
	}

	/// A copy was chosen: only the user knows which of the two is which.
	fn clash_window(&mut self, ctx: &egui::Context) {
		let Some(clash) = self.desk.clash.take() else { return };
		let name = Path::new(&clash.path).file_stem().unwrap_or_default().to_string_lossy();
		let named = |text: &str| {
			text.replace("{project}", &name).replace("{other}", &clash.other)
		};
		let mut answer = None;
		egui::Modal::new(egui::Id::unique("same-key")).show(ctx, |ui| {
			ui.set_width(440.0);
			ui.heading(named(tr("{project} has the same key as {other}")));
			ui.add_space(SPACE);
			ui.label(named(tr("One is a copy of the other, so records could go to the wrong one. {project} was not added.")));
			ui.add_space(SPACE);
			ui.label(named(tr("If {project} is a project of its own, give it a new key. If it should take the place of {other}, remove {other} from this list and add {project} again.")));
			ui.add_space(SPACE_L);
			ui.horizontal(|ui| {
				if ui.button(tr("Give it a new key")).clicked() {
					answer = Some(true);
				}
				if ui.button(tr("Do not add it")).clicked() {
					answer = Some(false);
				}
			});
		});
		match answer {
			Some(true) => self.desk.renew(&clash.path),
			Some(false) => {}
			None => self.desk.clash = Some(clash),
		}
	}

	/// One click must not shut out everyone who has the key.
	fn renew_window(&mut self, ctx: &egui::Context) {
		let Some(path) = self.renewing.take() else { return };
		let name = Path::new(&path).file_stem().unwrap_or_default().to_string_lossy();
		let mut done = false;
		egui::Modal::new(egui::Id::unique("new-key")).show(ctx, |ui| {
			ui.set_width(420.0);
			ui.heading(tr("A new key for {project}?").replace("{project}", &name));
			ui.add_space(SPACE);
			ui.label(tr("The old key stops working. Send the new one to everyone: in Enter they choose Paste a new key…, and their records stay."));
			ui.add_space(SPACE_L);
			ui.horizontal(|ui| {
				if ui.button(tr("Make a new key")).clicked() {
					self.desk.renew(&path);
					done = true;
				}
				done |= ui.button(tr("Cancel")).clicked();
			});
		});
		if !done {
			self.renewing = Some(path);
		}
	}

	/// Closing out of habit would leave everyone outside: ask.
	fn close_window(&mut self, ctx: &egui::Context) {
		let asked = ctx.input(|i| i.viewport().close_requested());
		if asked && !self.closing && self.shot.is_none() && self.desk.is_on() {
			ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
			self.closing = true;
		}
		if !self.closing {
			return;
		}
		egui::Modal::new(egui::Id::unique("close-receive")).show(ctx, |ui| {
			ui.set_width(420.0);
			ui.heading(tr("Stop receiving?"));
			ui.add_space(SPACE);
			ui.label(tr("While this window is closed, others cannot send. Their records wait on their computers. Receiving starts again when you open the window."));
			ui.add_space(SPACE_L);
			ui.horizontal(|ui| {
				if ui.button(tr("Minimise instead")).clicked() {
					self.closing = false;
					ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
				}
				if ui.button(tr("Close")).clicked() {
					ctx.send_viewport_cmd(egui::ViewportCommand::Close);
				}
				if ui.button(tr("Cancel")).clicked() {
					self.closing = false;
				}
			});
		});
	}
}

/// One project: its name, whether it receives, and what can be done.
fn row_ui(ui: &mut egui::Ui, row: &Row) -> Option<Press> {
	let mut press = None;
	egui::Frame::group(ui.style()).inner_margin(12.0).show(ui, |ui| {
		ui.set_width(ui.available_width());
		ui.horizontal_wrapped(|ui| {
			ui.label(egui::RichText::new(row.name())
				.strong()
				.size(epi_ui::fonts::SECTION))
				.on_hover_text(&row.path);
			ui.weak(match row.state {
				State::On(_) => tr(
					"Receiving. Records since this window was opened: {count}",
				)
				.replace("{count}", &row.records.to_string()),
				State::Stopped => tr("Stopped").into(),
				State::Failed(_) => tr("Not receiving").into(),
			});
		});
		let folder = Path::new(&row.path).parent().unwrap_or(Path::new(""));
		ui.weak(folder.display().to_string());
		if let State::Failed(why) = &row.state {
			ui.colored_label(ui.visuals().error_fg_color, why);
		}
		if row.check > 0 {
			ui.label(tr(
				"Records to check: {count}. Open the project in Enter to decide.",
			)
			.replace("{count}", &row.check.to_string()));
		}
		ui.add_space(4.0);
		ui.horizontal_wrapped(|ui| press = row_buttons(ui, row));
	});
	press
}

fn row_buttons(ui: &mut egui::Ui, row: &Row) -> Option<Press> {
	let path = || row.path.clone();
	let mut press = None;
	if let State::On(key) = &row.state {
		let copy = ui.button(tr("Copy the key"));
		if copy.clicked() {
			ui.ctx().copy_text(key.clone());
		}
		copy.on_hover_text(tr(
			"Send it privately. Whoever has it can take the forms and send records.",
		));
	} else if ui.button(tr("Start receiving")).clicked() {
		press = Some(Press::Start(path()));
	}
	if row.check > 0 && ui.button(tr("Open in Enter")).clicked() {
		press = Some(Press::Enter(path()));
	}
	if matches!(row.state, State::On(_)) && ui.button(tr("Stop")).clicked() {
		press = Some(Press::Stop(path()));
	}
	// seldom needed, and not to be hit by mistake
	ui.menu_button(tr("More"), |ui| {
		if row.check == 0 && ui.button(tr("Open in Enter")).clicked() {
			press = Some(Press::Enter(path()));
			ui.close();
		}
		if !matches!(row.state, State::Stopped) && ui.button(tr("New key…")).clicked() {
			press = Some(Press::Renew(path()));
			ui.close();
		}
		if ui.button(tr("Remove from this list"))
			.on_hover_text(tr("The project and its records stay as they are."))
			.clicked()
		{
			press = Some(Press::Remove(path()));
			ui.close();
		}
	});
	press
}

fn how_ui(ui: &mut egui::Ui) {
	for step in [
		tr("1. Add a project, copy its key and give it to the others privately. Each project has its own key."),
		tr("2. On their computer, on the same Wi-Fi, they open Enter and choose Get a form over this Wi-Fi…, paste the key and take the form."),
		tr("3. They enter records anywhere. Back on this Wi-Fi they click Send on this Wi-Fi. This window must be open then."),
	] {
		ui.label(step);
		ui.add_space(4.0);
	}
	ui.label(tr("Are they far away? Then they send files, and this window is not needed: in Enter, choose Share, then Collect with other computers…"));
	ui.weak(tr("The records are encrypted on the way and do not leave your network."));
}
