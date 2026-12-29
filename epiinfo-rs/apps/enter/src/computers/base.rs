//! Share → Collect with other computers, at the base: over the same Wi-Fi, or
//! with files when they are far away. The receiving over the Wi-Fi is done
//! by the Receive window (receive.rs); Enter asks it to receive for the
//! project that is open, and shows records that came into its file.

use super::desk::{same_file, Only};
use super::receive;
use crate::computers::settings::Settings;
use crate::offline::For;
use crate::{base_setup, tr, App};
use eframe::egui;
use epi_ui::icons::{self, Icon};
use std::path::Path;
use std::time::{Duration, Instant};

/// How often Enter looks at the project file and the Receive window.
const LOOK: Duration = Duration::from_secs(2);

/// What Enter keeps about collecting with other computers.
#[derive(Default)]
pub struct Computers {
	window: bool,
	error: Option<String>,
	pub joining: Option<super::join::Join>,
	looked: Option<Looked>,
}

/// What Enter saw when it looked last.
struct Looked {
	at: Instant,
	project: String,
	/// The Receive window should receive for this project.
	receives: bool,
	/// And it is open.
	open: bool,
	/// Changes when another program has written into the file.
	version: i64,
}

enum Press {
	Nothing,
	Start,
	FormFile,
	Password,
	Received,
	Close,
	Server,
}

impl App {
	/// In the Share menu of a project file.
	pub(crate) fn computers_item(&mut self, ui: &mut egui::Ui) {
		let own = self.entry.is_some() && self.offline.source.is_none();
		if ui.add_enabled(own, egui::Button::new(tr("Collect with other computers…")))
			.on_hover_text(tr(
				"Others enter records on their own computers and send them here",
			))
			.clicked()
		{
			ui.close();
			if self.save_current() {
				self.computers.window = true;
			}
		}
	}

	/// Under the record bar when others send to this project, or when
	/// something waits for a decision.
	pub(crate) fn computers_bar(&mut self, ui: &mut egui::Ui) {
		self.look_for_records();
		let Some(looked) = self.computers.looked.as_ref().filter(|l| l.receives) else {
			return self.conflict_button(ui);
		};
		ui.ctx().request_repaint_after(LOOK);
		let (text, button) = if looked.open {
			(
				tr("Other computers on this Wi-Fi send to this project through the Receive window."),
				tr("Show the Receive window"),
			)
		} else {
			(tr("The Receive window is closed: other computers cannot send now."), tr("Open the Receive window"))
		};
		ui.horizontal_wrapped(|ui| {
			ui.label(text);
			if ui.small_button(button).clicked() {
				self.show_receive();
			}
			self.conflict_button(ui);
		});
	}

	/// Now and then: does this project receive, and did records come?
	fn look_for_records(&mut self) {
		let last = self.computers.looked.take().filter(|l| l.project == self.path);
		if last.as_ref().is_some_and(|l| l.at.elapsed() < LOOK) {
			self.computers.looked = last;
			return;
		}
		let Some(entry) = &self.entry else { return };
		let version = match entry.project.file_version() {
			Ok(version) => version,
			Err(why) => return self.status = why.to_string(),
		};
		let place = self.resolved().display().to_string();
		let settings = Settings::file();
		let saved = settings.as_ref().ok().and_then(|file| Settings::load(file).ok());
		let receives =
			saved.is_some_and(|s| s.projects.iter().any(|p| same_file(p, &place)));
		let open = settings.is_ok_and(|file| Only::is_held(&file));
		if last.is_none_or(|l| l.version != version) {
			self.show_sent_records();
		}
		self.computers.looked = Some(Looked {
			at: Instant::now(),
			project: self.path.clone(),
			receives,
			open,
			version,
		});
	}

	/// As after two seconds.
	#[cfg(test)]
	pub(super) fn look_now(&mut self) {
		self.computers.looked = None;
		self.look_for_records();
	}

	pub(crate) fn show_sent_records(&mut self) {
		let Some(entry) = &mut self.entry else { return };
		let before = entry.records.len();
		match entry.refresh_records() {
			Ok(()) if entry.records.len() > before => {
				self.status = tr("Records came in from another computer").into();
			}
			Ok(()) => {}
			Err(why) => self.status = why.to_string(),
		}
		self.count_conflicts();
	}

	/// Bring the Receive window to the front, or start it.
	fn show_receive(&mut self) {
		let shown = Settings::file().and_then(|settings| {
			if Only::is_held(&settings) {
				return receive::call(&settings);
			}
			let args = ["--receiver".to_string()];
			epi_ui::launch::launch("epi-enter", &args)
		});
		if let Err(why) = shown {
			self.status = why;
		}
	}

	/// Remember that this project receives; the Receive window reads it.
	fn remember_receiving(&self) -> Result<(), String> {
		let place = self.resolved().display().to_string();
		Settings::change(&Settings::file()?, |settings| {
			// it may be listed by another way to the same file
			settings.projects.retain(|p| !same_file(p, &place));
			settings.stopped.retain(|p| !same_file(p, &place));
			settings.remember(&place, true);
		})
		.map(|_| ())
	}

	fn start_receive(&mut self) {
		match self.remember_receiving() {
			Ok(()) => {
				self.computers = Computers::default();
				self.show_receive();
			}
			Err(why) => self.computers.error = Some(tr(&why).to_string()),
		}
	}

	pub(crate) fn computers_window(&mut self, ctx: &egui::Context) {
		if !self.computers.window || self.entry.is_none() {
			return;
		}
		// a file that cannot be read says so when the form file is saved
		let has_password = self.entry.as_ref().is_some_and(|entry| {
			matches!(entry.project.base_password_made(), Ok(Some(_)))
		});
		let mut press = Press::Nothing;
		egui::Window::new(tr("Collect with other computers"))
			.collapsible(false)
			.resizable(false)
			.default_pos([220.0, 110.0])
			.show(ctx, |ui| {
				ui.set_width(560.0);
				press = ready_ui(ui, has_password);
				if let Some(why) = &self.computers.error {
					ui.add_space(8.0);
					ui.colored_label(ui.visuals().error_fg_color, why);
				}
			});
		match press {
			Press::Nothing => {}
			Press::Start => self.start_receive(),
			Press::FormFile => self.ask_form_file_for(ctx, For::Computers),
			Press::Password => self.choose_words(For::Computers, true),
			Press::Received => {
				self.computers.window = false;
				self.ask_received(ctx);
			}
			Press::Close => self.computers.window = false,
			Press::Server => {
				self.computers.window = false;
				let name = Path::new(&self.path).file_stem().unwrap_or_default();
				self.base_setup = Some(base_setup::SetupDialog::for_project(
					&name.to_string_lossy(),
				));
			}
		}
	}
}

/// The two ways, each with what goes from where to where.
fn ready_ui(ui: &mut egui::Ui, has_password: bool) -> Press {
	let mut press = Press::Nothing;
	ui.label(tr("This computer is the base: it collects the records of the others."));
	ui.add_space(12.0);
	epi_ui::section(ui, tr("On the same Wi-Fi"));
	way(ui, Icon::Wifi, tr("Other computers → this computer"));
	ui.label(tr("Give the others a key. They use it to get the form and to send their records. No internet is needed."));
	ui.add_space(4.0);
	if ui.button(tr("Start receiving")).clicked() {
		press = Press::Start;
	}
	ui.add_space(20.0);
	epi_ui::section(ui, tr("Far away: with files"));
	ui.label(tr("Send the files by email, messenger or USB stick."));
	ui.add_space(8.0);
	way(ui, Icon::Forms, tr("1. This computer → others"));
	ui.label(tr("Send them the form file, once."));
	ui.horizontal(|ui| {
		if ui.button(tr("Save the form file…")).clicked() {
			press = Press::FormFile;
		}
		let new = egui::Button::new(tr("New password…")).frame(false);
		if has_password
			&& ui.add(new)
				.on_hover_text(tr("When the paper is lost: choose another password for the spare of this base, and send everyone the new form file."))
				.clicked()
		{
			press = Press::Password;
		}
	});
	ui.add_space(8.0);
	way(ui, Icon::FileLock, tr("2. Others → this computer"));
	ui.label(tr("They send a locked file with their records. Only this project can open it."));
	if ui.button(tr("Open a received file…")).clicked() {
		press = Press::Received;
	}
	ui.add_space(8.0);
	way(ui, Icon::FileCheck, tr("3. This computer → others"));
	ui.label(tr("Send them the receipt that Enter makes, so that they know what arrived."));
	ui.add_space(16.0);
	if ui.button(tr("Close")).clicked() {
		press = Press::Close;
	}
	ui.add_space(12.0);
	egui::CollapsingHeader::new(tr("Many people at the same time, all day?")).show(ui, |ui| {
		ui.label(tr("Then a PostgreSQL server at the base is better. Someone who knows servers should set it up."));
		if ui.button(tr("Use a PostgreSQL server…")).clicked() {
			press = Press::Server;
		}
	});
	press
}

/// From what to what, and what travels.
fn way(ui: &mut egui::Ui, between: Icon, text: &str) {
	ui.horizontal(|ui| {
		icons::way(ui, &[Icon::Laptop, between, Icon::Laptop]);
		ui.add_space(4.0);
		ui.strong(text);
	});
}
