//! Connect to a base, at the other computer: paste the key, choose the form,
//! name the place, and enter records in a file of this computer.

use super::key::Invitation;
use super::line::Line;
use crate::phone::far::Reach;
use crate::{offline_text, record_import, tr, App};
use eframe::egui;
use epi_data::project::offline::{ask_forms, take_form, Taken};
use epi_data::DataError;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

/// The window, from the key to the form.
#[derive(Default)]
pub struct Join {
	key: String,
	place: String,
	form: String,
	forms: Vec<String>,
	line: Option<Arc<Line>>,
	working: Option<Receiver<Result<Step, DataError>>>,
	message: String,
	/// Only another key for the copy that is open.
	renewing: bool,
}

/// What the base gave.
enum Step {
	Forms(Line, Vec<String>),
	Taken(PathBuf),
}

impl App {
	pub(crate) fn join_item(&mut self, ui: &mut egui::Ui) {
		if ui.button(tr("Get a form over this Wi-Fi…"))
			.on_hover_text(tr("From a base on the same Wi-Fi, with the key it gave you. You send your records back the same way."))
			.clicked()
		{
			ui.close();
			self.computers.joining = Some(Join::default());
		}
	}

	/// For a copy whose key the base does not take any more.
	pub(crate) fn new_key_button(&mut self, ui: &mut egui::Ui) {
		if ui.small_button(tr("Paste a new key…")).clicked() {
			self.computers.joining = Some(Join { renewing: true, ..Join::default() });
		}
	}

	/// The key as the copy keeps it, for the next send.
	fn renew_key(&mut self, join: &mut Join) -> bool {
		let Some(key) = join.whole_key() else { return false };
		let Some(entry) = &self.entry else { return true };
		if let Err(why) = entry.project.set_offline_line(&key.text()) {
			join.message = offline_text(&why);
			return false;
		}
		self.offline.forget_way();
		self.refresh_offline();
		true
	}

	pub(crate) fn join_window(&mut self, ctx: &egui::Context) {
		let Some(mut join) = self.computers.joining.take() else { return };
		if let Some(file) = join.check(ctx) {
			self.open_taken(&file);
			return;
		}
		let modal =
			egui::Modal::new(egui::Id::unique("connect-to-a-base")).show(ctx, |ui| {
				egui::Frame::new()
					.inner_margin(16)
					.show(ui, |ui| join.show(ui))
					.inner
			});
		match modal.inner {
			record_import::Action::Cancel => return,
			record_import::Action::KeepOpen if modal.should_close() => return,
			record_import::Action::KeepOpen => {}
			record_import::Action::Apply if join.renewing => {
				if self.renew_key(&mut join) {
					return;
				}
			}
			record_import::Action::Apply if join.line.is_none() => {
				join.connect(Reach::Near)
			}
			record_import::Action::Apply => join.take(),
		}
		self.computers.joining = Some(join);
	}

	fn open_taken(&mut self, file: &std::path::Path) {
		if !self.save_current() {
			return;
		}
		self.path = file.display().to_string();
		self.open_project(None);
		if self.entry.is_some() {
			self.notice = Some(tr("Your file for this base is {file}. Open it every day to enter records, and click Send on this Wi-Fi when you are back.")
				.replace("{file}", &file.display().to_string()));
		}
	}
}

impl Join {
	/// What came back from the base since the last frame. The file, when the
	/// form has been taken.
	fn check(&mut self, ctx: &egui::Context) -> Option<PathBuf> {
		let told = match self.working.as_ref()?.try_recv() {
			Err(TryRecvError::Empty) => {
				ctx.request_repaint_after(Duration::from_millis(200));
				return None;
			}
			Err(_) => Err(DataError::ServerNotReachable),
			Ok(told) => told,
		};
		self.working = None;
		match told {
			Ok(Step::Taken(file)) => return Some(file),
			Ok(Step::Forms(line, forms)) => {
				self.form = forms.first().cloned().unwrap_or_default();
				self.forms = forms;
				self.line = Some(Arc::new(line));
			}
			Err(why) => {
				self.message = offline_text(&why);
				// a line that broke is opened again
				self.line = None;
			}
		}
		None
	}

	fn whole_key(&mut self) -> Option<Invitation> {
		let key = Invitation::read(&self.key);
		if key.is_none() {
			self.message = tr(
				"This is not a whole key. Copy it again, from sieben- to the end.",
			)
			.into();
		}
		key
	}

	fn connect(&mut self, reach: Reach) {
		let Some(to) = self.whole_key() else { return };
		self.work(move || {
			let line = Line::open(&to, reach)?;
			let forms = ask_forms(&|question| line.ask(question))?;
			Ok(Step::Forms(line, forms))
		});
	}

	fn take(&mut self) {
		let Some(line) = self.line.clone() else { return };
		let (form, place) = (self.form.clone(), self.place.trim().to_string());
		let key: String = self.key.split_whitespace().collect();
		let folder = epi_data::resolve(&PathBuf::new(), "~/Documents/EpiInfo");
		self.work(move || {
			std::fs::create_dir_all(&folder).map_err(DataError::Io)?;
			let name = file_name(&form, &place);
			let file = record_import::backup_path(&folder, &name);
			let taken = Taken { form: &form, place: &place, line: &key };
			take_form(&|question| line.ask(question), &taken, &file)?;
			Ok(Step::Taken(file))
		});
	}

	fn work(&mut self, work: impl FnOnce() -> Result<Step, DataError> + Send + 'static) {
		self.message.clear();
		let (tell, told) = channel();
		std::thread::spawn(move || {
			// nobody listens when the window was closed meanwhile
			tell.send(work()).unwrap_or_default();
		});
		self.working = Some(told);
	}

	fn show(&mut self, ui: &mut egui::Ui) -> record_import::Action {
		ui.set_width(440.0);
		ui.heading(tr("Get a form over this Wi-Fi"));
		ui.add_space(8.0);
		let connected = self.line.is_some();
		if connected {
			self.form_ui(ui);
		} else {
			ui.label(if self.renewing {
				tr("Paste the new key the base gave you. Your records stay as they are.")
			} else {
				tr("Paste the key the base gave you. Both computers must be on the same Wi-Fi, and the Receive window must be open there.")
			});
			ui.add_space(8.0);
			let field = ui.add_enabled(
				self.working.is_none(),
				egui::TextEdit::multiline(&mut self.key)
					.desired_rows(2)
					.desired_width(f32::INFINITY)
					.font(egui::TextStyle::Monospace),
			);
			focus_first(ui, &field);
		}
		if !self.message.is_empty() {
			ui.add_space(8.0);
			ui.colored_label(ui.visuals().error_fg_color, &self.message);
		}
		ui.add_space(16.0);
		if self.working.is_some() {
			ui.horizontal(|ui| {
				ui.spinner();
				ui.label(tr("Looking for the base…"));
			});
		}
		let (ready, words) = if connected {
			let named = !self.place.trim().is_empty() && !self.form.is_empty();
			(named, tr("Take the form and open it"))
		} else {
			let words = if self.renewing { tr("Save") } else { tr("Connect") };
			(!self.key.trim().is_empty(), words)
		};
		let ready = ready && self.working.is_none();
		ui.horizontal(|ui| record_import::apply_buttons(ui, ready, words)).inner
	}

	fn form_ui(&mut self, ui: &mut egui::Ui) {
		if self.forms.is_empty() {
			ui.label(tr("The project at the base has no forms yet."));
			return;
		}
		ui.label(tr("Form"));
		egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
			for form in &self.forms {
				ui.radio_value(&mut self.form, form.clone(), form);
			}
		});
		ui.add_space(12.0);
		ui.label(tr("What is the name of this place?"));
		let field = ui.add(egui::TextEdit::singleline(&mut self.place)
			.hint_text(tr("North village, Team 2…")));
		focus_first(ui, &field);
		ui.weak(tr("The base sees this name on the records you send. You type it once."));
	}
}

/// The only field of the window is ready to type in, without a click.
fn focus_first(ui: &egui::Ui, field: &egui::Response) {
	if field.enabled() && ui.memory(|m| m.focused().is_none()) {
		field.request_focus();
	}
}

/// "Cases-North village.db", without what a file name cannot hold.
fn file_name(form: &str, place: &str) -> String {
	let name: String = format!("{form}-{place}")
		.chars()
		.map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { '-' } else { c })
		.take(60)
		.collect();
	format!("{}.db", name.trim_end_matches([' ', '.']))
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::computers::desk::{Desk, State};
	use crate::phone::far::Key;
	use epi_data::project::{FieldDef, FieldType, FieldValue, Project};
	use std::sync::Arc;

	#[test]
	fn a_file_name_fits_every_system() {
		assert_eq!(file_name("Cases", "North/2: \"A\""), "Cases-North-2- -A-.db");
		assert_eq!(file_name("Cases", "မြောက်"), "Cases-မြောက်.db");
		assert_eq!(file_name("Cases", "Dr."), "Cases-Dr.db");
	}

	/// The whole way over a real line on this computer: the key, the form,
	/// a record sent and seen at the base, and a new key that shuts out.
	#[test]
	fn a_record_goes_from_one_enter_to_the_other() {
		let dir = tempfile::tempdir().unwrap();
		let own = dir.path().join("own.db");
		let mut project = Project::create(&own, "Own").unwrap();
		let page = project.add_form("Cases").unwrap().pages[0].page_id;
		project.add_field("Cases", page, &FieldDef::new("Age", "Age", FieldType::Text))
			.unwrap();
		drop(project);
		let mut base = App::new(Some(own.display().to_string()), None, None);
		let mut desk =
			Desk::new(dir.path().join("clinics.json"), Reach::Here, Arc::new(|| {}));
		desk.start(&own.display().to_string());
		let State::On(key) = &desk.rows[0].state else { panic!("it does not receive") };
		let to = Invitation::read(key).unwrap();
		// here and not at the addresses of a network that may be absent
		let port = to.at.first().map_or_else(|| Key::new().port(), |at| at.port());
		let to = Invitation {
			at: vec![std::net::SocketAddrV4::new([127, 0, 0, 1].into(), port)],
			..to
		};

		let line = Line::open(&to, Reach::Here).unwrap();
		let asking = |question: &[u8]| line.ask(question);
		assert_eq!(ask_forms(&asking).unwrap(), ["Cases"]);
		let words = to.text();
		let taken = Taken { form: "Cases", place: "North", line: &words };
		let mut copy = take_form(&asking, &taken, &dir.path().join("n.db")).unwrap();
		let form = copy.form("Cases").unwrap();
		let age = [("Age".to_string(), FieldValue::Text("7".into()))];
		copy.save(&form, None, &age).unwrap();
		drop(copy);

		let mut north =
			App::new(Some(dir.path().join("n.db").display().to_string()), None, None);
		north.send_by_key_for_test(Reach::Here);
		desk.update();
		assert!(desk.news[0].text.contains("North: 1 new"), "{}", desk.news[0].text);
		assert_eq!(desk.rows[0].records, 1);
		base.look_now();
		assert_eq!(base.entry.as_ref().unwrap().records.len(), 1);

		let stranger = Invitation { pass: [0; 16], ..to };
		let line = Line::open(&stranger, Reach::Here).unwrap();
		let why = ask_forms(&|question| line.ask(question)).unwrap_err().to_string();
		assert_eq!(why, super::super::line::OLD_KEY);
	}

	/// The router gave the base another address than the key says.
	#[test]
	#[ignore = "needs a network that lets computers look for each other"]
	fn the_base_is_found_by_its_key_alone() {
		let dir = tempfile::tempdir().unwrap();
		let own = dir.path().join("own.db");
		Project::create(&own, "Own").unwrap().add_form("Cases").unwrap();
		let settings = dir.path().join("clinics.json");
		let mut desk = Desk::new(settings, Reach::Near, Arc::new(|| {}));
		desk.start(&own.display().to_string());
		let State::On(key) = &desk.rows[0].state else { panic!("it does not receive") };
		let to = Invitation { at: Vec::new(), ..Invitation::read(key).unwrap() };
		let line = Line::open(&to, Reach::Near).unwrap();
		assert_eq!(ask_forms(&|question| line.ask(question)).unwrap(), ["Cases"]);
	}

	/// Each key leads to its own project, and to nothing once it is stopped.
	#[test]
	fn a_key_leads_to_its_own_project_only() {
		let dir = tempfile::tempdir().unwrap();
		let mut desk =
			Desk::new(dir.path().join("clinics.json"), Reach::Here, Arc::new(|| {}));
		for name in ["malaria", "tb"] {
			let path = dir.path().join(format!("{name}.db"));
			Project::create(&path, name).unwrap().add_form(name).unwrap();
			desk.start(&path.display().to_string());
		}
		let lines: Vec<Line> = desk
			.rows
			.iter()
			.map(|row| {
				let State::On(key) = &row.state else {
					panic!("it does not receive")
				};
				let mut to = Invitation::read(key).unwrap();
				let port = to.at.first().unwrap().port();
				to.at = vec![std::net::SocketAddrV4::new(
					[127, 0, 0, 1].into(),
					port,
				)];
				Line::open(&to, Reach::Here).unwrap()
			})
			.collect();
		let forms = |line: &Line| ask_forms(&|question| line.ask(question));
		assert_eq!(forms(&lines[0]).unwrap(), ["malaria"]);
		assert_eq!(forms(&lines[1]).unwrap(), ["tb"]);

		let first = desk.rows[0].path.clone();
		desk.stop(&first);
		// also for those who are connected already
		assert_eq!(forms(&lines[0]).unwrap_err().to_string(), super::super::line::OLD_KEY);
		assert_eq!(forms(&lines[1]).unwrap(), ["tb"]);
	}
}
