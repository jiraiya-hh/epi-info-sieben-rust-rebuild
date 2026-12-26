//! Share → Collect with other computers, at the base: start and stop
//! receiving, the key to give, and what has come. The records go into the
//! project that is open. No server is needed.

use super::key::{read_pass, Invitation};
use super::line::Door;
use crate::clinics::Settings;
use crate::phone::far::{Far, Leads, Reach};
use crate::phone::server::random_hex;
use crate::{base_setup, tr, App};
use eframe::egui;
use epi_data::project::base::local_addresses;
use epi_data::project::offline::Arrived;
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

/// News listed in the window; older ones are only counted.
const LISTED: usize = 100;

/// What Enter keeps about collecting with other computers.
#[derive(Default)]
pub struct Computers {
	base: Option<Base>,
	window: bool,
	/// The project that was asked whether it receives.
	asked: Option<String>,
	error: Option<String>,
	pub joining: Option<super::join::Join>,
}

/// The base while it receives.
struct Base {
	far: Far,
	project: String,
	key: String,
	came: Receiver<Arrived>,
	/// The newest first.
	news: Vec<String>,
	records: usize,
}

enum Press {
	Nothing,
	Start,
	Stop,
	Close,
	NewKey,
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

	/// Under the record bar while this computer receives, or when something
	/// waits for a decision. What came since the last frame is taken in here.
	pub(crate) fn computers_bar(&mut self, ui: &mut egui::Ui) {
		self.receive_again(ui.ctx());
		self.take_news();
		let Some(base) = &self.computers.base else {
			return self.conflict_button(ui);
		};
		// nothing else wakes the window when the internet comes and goes
		ui.ctx().request_repaint_after(Duration::from_secs(2));
		let text = tr("Receiving from other computers. Records so far: {n}")
			.replace("{n}", &base.records.to_string());
		ui.horizontal_wrapped(|ui| {
			if ui.small_button(text).clicked() {
				self.computers.window = true;
			}
			self.conflict_button(ui);
		});
	}

	/// A project that received before does so again when it is opened; with
	/// another project open, the old one stops.
	fn receive_again(&mut self, ctx: &egui::Context) {
		if self.computers.asked.as_ref() == Some(&self.path) {
			return;
		}
		self.computers.asked = Some(self.path.clone());
		if self.computers.base.as_ref().is_some_and(|b| b.project != self.path) {
			self.computers.base = None;
		}
		self.count_conflicts();
		let saved = Settings::file().and_then(|file| Settings::load(&file));
		if saved.is_ok_and(|s| s.projects.contains(&self.path)) {
			self.start_base(ctx, false);
		}
	}

	fn take_news(&mut self) {
		let Some(base) = &mut self.computers.base else { return };
		let news: Vec<Arrived> = base.came.try_iter().collect();
		let mut came = false;
		for arrived in news {
			came |= base.note(arrived);
		}
		if !came {
			return;
		}
		if let Some(entry) = &mut self.entry {
			self.status = match entry.refresh_records() {
				Ok(()) => tr("Records came in from another computer").into(),
				Err(e) => e.to_string(),
			};
		}
		self.count_conflicts();
	}

	/// Start; what went wrong is shown in the window. `new_key` shuts out
	/// those who have the old one.
	fn start_base(&mut self, ctx: &egui::Context, new_key: bool) {
		self.computers.base = None;
		self.computers.error = None;
		match self.open_base(ctx, new_key, Reach::Internet) {
			Ok(base) => self.computers.base = Some(base),
			Err(why) => {
				self.computers.error = Some(tr(&why).to_string());
				self.computers.window = true;
			}
		}
	}

	fn open_base(
		&self,
		ctx: &egui::Context,
		new_key: bool,
		reach: Reach,
	) -> Result<Base, String> {
		let entry = self.entry.as_ref().ok_or("No project is open")?;
		let known = entry.project.line_pass().map_err(|e| e.to_string())?;
		let pass = match known.filter(|pass| !new_key && read_pass(pass).is_some()) {
			Some(pass) => pass,
			None => {
				let pass = random_hex(super::key::PASS)?;
				entry.project.set_line_pass(&pass).map_err(|e| e.to_string())?;
				pass
			}
		};
		let file = Settings::file()?;
		let mut settings = Settings::load(&file)?;
		settings.remember(&self.path, true);
		// others know the base by its key: it must last before anyone uses it
		settings.save(&file)?;
		let (tell, came) = channel();
		let wake = ctx.clone();
		let public = settings.key.public();
		let port = settings.key.port();
		let key = Invitation::new(&public, &pass, &local_addresses(), port)
			.ok_or("The key could not be made")?;
		let door = Door {
			project: self.resolved(),
			pass: key.pass,
			tell,
			wake: Arc::new(move || wake.request_repaint()),
		};
		let far = Far::start(&settings.key, Leads::Computers(door), reach)?;
		Ok(Base {
			far,
			project: self.path.clone(),
			key: key.text(),
			came,
			news: Vec::new(),
			records: 0,
		})
	}

	fn stop_base(&mut self) {
		self.computers.base = None;
		let forget = || {
			let file = Settings::file()?;
			let mut settings = Settings::load(&file)?;
			settings.remember(&self.path, false);
			settings.save(&file)
		};
		self.computers.error = forget().err().map(|why| tr(&why).to_string());
	}

	pub(crate) fn computers_window(&mut self, ctx: &egui::Context) {
		if !self.computers.window || self.entry.is_none() {
			return;
		}
		let mut press = Press::Nothing;
		egui::Window::new(tr("Collect with other computers"))
			.collapsible(false)
			.resizable(false)
			.default_pos([220.0, 110.0])
			.show(ctx, |ui| {
				ui.set_width(560.0);
				press = match &self.computers.base {
					Some(base) => base.show(ui),
					None => ready_ui(ui),
				};
				if let Some(why) = &self.computers.error {
					ui.add_space(8.0);
					ui.colored_label(ui.visuals().error_fg_color, why);
				}
			});
		match press {
			Press::Nothing => {}
			Press::Start => self.start_base(ctx, false),
			Press::NewKey => self.start_base(ctx, true),
			Press::Stop => self.stop_base(),
			Press::Close => self.computers.window = false,
			Press::Server => {
				self.computers.window = false;
				self.stop_base();
				let name = Path::new(&self.path).file_stem().unwrap_or_default();
				self.base_setup = Some(base_setup::SetupDialog::for_project(
					&name.to_string_lossy(),
				));
			}
		}
	}

	/// The key, as others would get it, with a base that needs no internet.
	#[cfg(test)]
	pub(crate) fn base_for_test(&mut self) -> String {
		let base = self.open_base(&egui::Context::default(), false, Reach::Here).unwrap();
		let key = base.key.clone();
		self.computers.asked = Some(self.path.clone());
		self.computers.base = Some(base);
		key
	}

	#[cfg(test)]
	pub(crate) fn news_for_test(&mut self) -> Vec<String> {
		self.take_news();
		self.computers.base.as_ref().unwrap().news.clone()
	}
}

/// Before receiving: what this does.
fn ready_ui(ui: &mut egui::Ui) -> Press {
	ui.label(tr("Others enter records on their own computers, also without internet, and send them to this project when they can. You give them a key."));
	ui.add_space(12.0);
	let mut press = Press::Nothing;
	ui.horizontal(|ui| {
		if ui.button(tr("Start receiving")).clicked() {
			press = Press::Start;
		}
		if ui.button(tr("Cancel")).clicked() {
			press = Press::Close;
		}
	});
	ui.add_space(12.0);
	egui::CollapsingHeader::new(tr("Many people at the same time, all day?")).show(ui, |ui| {
		ui.label(tr("Then a PostgreSQL server at the base is better. Someone who knows servers should set it up."));
		if ui.button(tr("Use a PostgreSQL server…")).clicked() {
			press = Press::Server;
		}
	});
	press
}

impl Base {
	/// Take in one piece of news. True when records came or wait.
	fn note(&mut self, arrived: Arrived) -> bool {
		let (text, came) = match arrived {
			Arrived::FormTaken(form) => (
				tr("{form} was taken by another computer").replace("{form}", &form),
				false,
			),
			Arrived::Records { from, counts } => {
				self.records += counts.new + counts.changed;
				let text = tr(
					"{place}: {new} new, {changed} changed, {check} to check",
				)
				.replace("{place}", &from)
				.replace("{new}", &counts.new.to_string())
				.replace("{changed}", &counts.changed.to_string())
				.replace("{check}", &counts.conflicts.to_string());
				(text, true)
			}
		};
		let now = epi_data::DateTime::local_now().time();
		self.news.insert(0, format!("{:02}:{:02}  {text}", now.0, now.1));
		self.news.truncate(LISTED);
		came
	}

	fn show(&self, ui: &mut egui::Ui) -> Press {
		let mut press = Press::Nothing;
		ui.label(tr("1. Copy this key and send it privately to the others. Whoever has it can take the forms and send records here."));
		ui.add_space(4.0);
		ui.horizontal(|ui| {
			let mut key = self.key.as_str();
			let field = egui::TextEdit::singleline(&mut key).desired_width(330.0);
			ui.add(field.font(egui::TextStyle::Monospace));
			if ui.button(tr("Copy the key")).clicked() {
				ui.ctx().copy_text(self.key.clone());
			}
			if ui.button(tr("New key"))
				.on_hover_text(tr("The old key stops working. Everyone needs the new one before they can send again."))
				.clicked()
			{
				press = Press::NewKey;
			}
		});
		ui.add_space(8.0);
		ui.label(tr("2. In Enter on their computer, they choose Connect to a base…, paste the key and take the form."));
		ui.add_space(8.0);
		ui.label(tr("3. They enter records, and click Send to the base when they have internet. This project must be open here then."));
		ui.add_space(12.0);
		ui.label(egui::RichText::new(if self.far.online() {
			tr("Ready for computers on any network.")
		} else {
			tr("Looking for the internet… Computers on this network can send already.")
		})
		.strong());
		ui.weak(tr("The records are encrypted on the way. If there is no direct way, they pass, still encrypted, through a public relay of the iroh project."));
		self.news_ui(ui);
		ui.add_space(12.0);
		ui.horizontal(|ui| {
			if ui.button(tr("Close this window")).clicked() {
				press = Press::Close;
			}
			if ui.button(tr("Stop receiving")).clicked() {
				press = Press::Stop;
			}
		});
		press
	}

	fn news_ui(&self, ui: &mut egui::Ui) {
		if self.news.is_empty() {
			return;
		}
		ui.add_space(8.0);
		egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
			for line in &self.news {
				ui.label(line);
			}
		});
	}
}
