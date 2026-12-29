//! A base for a big office: copy the project to the PostgreSQL server on this
//! computer, which then is the base.

use super::*;
use epi_data::project::base::{BaseAddress, BaseSetup};

pub(super) struct SetupDialog {
	database: String,
	port: String,
	admin: String,
	admin_password: String,
	clinic: String,
	clinic_password: String,
	result: Option<BaseAddress>,
	message: String,
}

enum Press {
	Nothing,
	Close,
	SetUp,
	ClinicFile,
}

impl App {
	/// The More menu's item, for the base's own project file.
	pub(super) fn base_setup_window(&mut self, ctx: &egui::Context) {
		let Some(mut setup) = self.base_setup.take() else { return };
		let modal = egui::Modal::new(egui::Id::unique("setup-base")).show(ctx, |ui| {
			egui::Frame::new().inner_margin(16).show(ui, |ui| setup.show(ui)).inner
		});
		if modal.should_close() {
			return;
		}
		match modal.inner {
			Press::Close => return,
			Press::Nothing => {}
			Press::SetUp => self.set_up_base(&mut setup),
			Press::ClinicFile => {
				self.ask_clinic_file(setup.clinic_password);
				return;
			}
		}
		self.base_setup = Some(setup);
	}

	/// Copy the open project to the server, then open it there.
	fn set_up_base(&mut self, setup: &mut SetupDialog) {
		let Some(entry) = &self.entry else { return };
		let form = entry.form.name.clone();
		let admin_password = std::mem::take(&mut setup.admin_password);
		let result = BaseSetup {
			host: "localhost",
			port: &setup.port,
			database: setup.database.trim(),
			project: &entry.project,
			admin: setup.admin.trim(),
			admin_password: &admin_password,
			clinic: setup.clinic.trim(),
			clinic_password: &setup.clinic_password,
		}
		.run();
		match result {
			Ok(address) => setup.result = Some(address),
			Err(error) => {
				setup.message = match error {
					epi_data::DataError::BaseWouldLeaveOut(items) => {
						tr(epi_data::DataError::BASE_WOULD_LEAVE_OUT)
							.replace("{items}", &items)
					}
					_ => tr(&error.to_string()).to_owned(),
				};
				return;
			}
		}
		self.server = Server {
			host: "localhost".into(),
			port: setup.port.clone(),
			database: setup.database.trim().into(),
			user: setup.admin.trim().into(),
			..Server::default()
		};
		self.path = self.server.url();
		self.secret = Some(admin_password);
		self.open_project(Some(&form));
	}
}

impl SetupDialog {
	pub fn for_project(name: &str) -> Self {
		// 63 letters is the most PostgreSQL keeps of a name
		let database: String = database_name(name).chars().take(58).collect();
		let clinic = format!("{database}_team");
		SetupDialog { clinic, ..Self::new(&database) }
	}

	fn new(database: &str) -> Self {
		SetupDialog {
			database: database.into(),
			port: "5432".into(),
			admin: "postgres".into(),
			admin_password: String::new(),
			clinic: "team".into(),
			clinic_password: String::new(),
			result: None,
			message: String::new(),
		}
	}

	fn show(&mut self, ui: &mut egui::Ui) -> Press {
		ui.set_width(480.0);
		ui.heading(tr("Use a PostgreSQL server"));
		ui.add_space(8.0);
		if let Some(result) = &self.result {
			return show_result(ui, result);
		}
		ui.label(tr("This copies the project to the PostgreSQL server on this computer. Others then send their records here."));
		ui.add_space(16.0);
		egui::Grid::new("base-logins").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
			field(ui, tr("PostgreSQL administrator"), &mut self.admin, false);
			field(ui, tr("Administrator password"), &mut self.admin_password, true);
			field(ui, tr("Port"), &mut self.port, false);
			field(ui, tr("New database"), &mut self.database, false);
			field(ui, tr("Login for others"), &mut self.clinic, false);
			field(ui, tr("Password for others"), &mut self.clinic_password, true);
		});
		ui.label(egui::RichText::new(tr("The administrator was named when PostgreSQL was installed. You choose the login and password for others now.")).small().weak());
		if !self.message.is_empty() {
			ui.add_space(8.0);
			ui.colored_label(ui.visuals().error_fg_color, &self.message);
		}
		ui.add_space(16.0);
		let ready = !self.admin.trim().is_empty()
			&& !self.database.trim().is_empty()
			&& !self.clinic.trim().is_empty()
			&& !self.clinic_password.is_empty();
		match ui.horizontal(|ui| record_import::apply_buttons(ui, ready, tr("Set up base")))
			.inner
		{
			record_import::Action::Apply => Press::SetUp,
			record_import::Action::Cancel => Press::Close,
			record_import::Action::KeepOpen => Press::Nothing,
		}
	}
}

/// A database name from the project's file name: small letters, digits, "_".
fn database_name(file: &str) -> String {
	file.to_lowercase()
		.chars()
		.map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
		.collect()
}

fn field(ui: &mut egui::Ui, title: &str, text: &mut String, password: bool) {
	ui.label(title);
	let mut field = egui::TextEdit::singleline(text).password(password).show(ui);
	if password {
		field.state.clear_undoer();
		field.state.store(ui.ctx(), field.response.id);
	}
	ui.end_row();
}

fn show_result(ui: &mut egui::Ui, result: &BaseAddress) -> Press {
	ui.label(if result.already_set_up {
		tr("This base was set up before. Nothing was copied to it now.")
	} else {
		tr("Done. The shared project is open. From now on work in it, not in the old file, which stays as it was.")
	});
	ui.add_space(16.0);
	ui.horizontal(|ui| {
		if ui.button(tr("Save a file for others…")).clicked() {
			Press::ClinicFile
		} else if ui.button(tr("Close")).clicked() {
			Press::Close
		} else {
			Press::Nothing
		}
	})
	.inner
}

/// The address others use, and what still keeps them from reaching it.
pub(super) fn show_address(ui: &mut egui::Ui, base: &mut BaseAddress) {
	if base.ways.len() > 1 {
		ui.label(tr("Where are the others?"));
		let mut chosen = base.chosen;
		for (i, way) in base.ways.iter().enumerate() {
			let place = match way.tailscale {
				true => tr("Anywhere, with Tailscale on their computer"),
				false => tr("On the same Wi-Fi or network as this computer"),
			};
			ui.radio_value(&mut chosen, i, place);
		}
		base.choose(chosen);
		ui.add_space(8.0);
	}
	let Some(way) = base.way() else {
		ui.label(tr("Connect this computer to the others’ network and open this window again to get its address."));
		return;
	};
	ui.label(tr("Address to give to others"));
	copied(ui, &base.address);
	ui.add_space(8.0);
	egui::CollapsingHeader::new(tr("Once: let the others in"))
		.default_open(base.loopback_only || way.needs_tls)
		.show(ui, |ui| {
			ui.label(tr("Someone who knows this server adds these lines, then restarts PostgreSQL."));
			ui.label(tr("In postgresql.conf:"));
			copied(ui, "listen_addresses = '*'");
			if way.needs_tls {
				copied(ui, "ssl = on");
			}
			ui.label(tr("At the end of pg_hba.conf:"));
			copied(ui, &way.access);
		});
}

fn copied(ui: &mut egui::Ui, text: &str) {
	ui.horizontal_wrapped(|ui| {
		ui.monospace(text);
		if ui.button(tr("Copy")).clicked() {
			ui.ctx().copy_text(text.to_owned());
		}
	});
}

#[cfg(test)]
mod tests {
	use super::*;
	use epi_data::db::Db;
	use epi_data::project::offline::WayToBase;
	use epi_data::project::{FieldDef, FieldType};

	#[test]
	fn database_names_are_plain() {
		assert_eq!(database_name("Cholera survey-2026"), "cholera_survey_2026");
		// a login of its own for each project: the server refuses a second "team"
		let setup = SetupDialog::for_project(&"Cholera survey ".repeat(9));
		assert!(setup.clinic.starts_with("cholera_survey_")
			&& setup.clinic.ends_with("_team"));
		assert_eq!(setup.clinic.len(), 63);
	}

	/// The whole way in the window: share a project, save the clinic file,
	/// open it, name the clinic, enter a record and send it. Needs a server
	/// on this computer that EPI_PG names with its host and port; EPI_PG_NET
	/// says that it also lets others in over the network.
	#[test]
	fn a_shared_project_reaches_a_clinic_and_its_record_comes_back() {
		let Ok(endpoint) = std::env::var("EPI_PG") else { return };
		let Some((user, port)) = endpoint
			.trim_start_matches("postgresql://")
			.trim_end_matches('/')
			.split_once("@127.0.0.1:")
		else {
			return;
		};
		let id = std::process::id();
		let (database, role) =
			(format!("epitest_share_{id}"), format!("epitest_role_{id}"));
		let dir = std::env::temp_dir().join(&database);
		std::fs::create_dir_all(&dir).unwrap();
		let mut project = Project::create(&dir.join("own.db"), "Own").unwrap();
		let form = project.add_form("Cases").unwrap();
		let age = FieldDef::new("Age", "Age", FieldType::Text);
		project.add_field("Cases", form.pages[0].page_id, &age).unwrap();
		drop(project);

		let own = dir.join("own.db").display().to_string();
		let mut app = App::new(Some(own), None, None);
		let mut setup = SetupDialog::new(&database);
		setup.port = port.into();
		setup.admin = user.into();
		setup.clinic.clone_from(&role);
		setup.clinic_password = "secret".into();
		app.set_up_base(&mut setup);
		assert_eq!(setup.message, "");
		let entry = app.entry.as_ref().unwrap();
		assert!(entry.project.is_shared(), "{}", app.status);

		// the address in the window, by every way this computer has
		let base = entry.project.clinic_address().unwrap().unwrap();
		let mut sent = 5;
		for way in base.ways.iter().filter(|_| std::env::var("EPI_PG_NET").is_ok()) {
			two_people_enter_at_once(&way.address);
			sent += 4;
		}
		let address = format!("postgresql://{role}@127.0.0.1:{port}/{database}");
		two_people_enter_at_once(&address);

		let file = dir.join("clinic.db");
		let way = WayToBase { address: &address, password: "secret" };
		entry.project.save_clinic_file("Cases", &file, &way).unwrap();
		let mut clinic = App::new(Some(file.display().to_string()), None, None);
		assert!(clinic.offline.dialog_open(), "the clinic is asked for its name");
		clinic.entry.as_ref().unwrap().project.name_copy("North").unwrap();
		clinic.refresh_offline();
		assert!(!clinic.ask_clinic_name());
		let entry = clinic.entry.as_mut().unwrap();
		entry.buf[0] = "41".into();
		entry.save().unwrap();
		clinic.send_for_test();
		drop(clinic);

		app.open_project(None);
		let entry = app.entry.as_mut().unwrap();
		assert_eq!(entry.records.len(), sent);
		entry.go(Position::Record(sent - 1)).unwrap();
		app.recent.clear();
		let ctx = egui::Context::default();
		let mut out = ctx.run_ui(Default::default(), |ui| app.record_bar(ui));
		out.textures_delta.clear();
		let (_, who) = app.sender.clone().unwrap();
		assert!(who.starts_with("North: "), "{who}");

		drop(app);
		let admin = Db::postgres(&format!("{endpoint}postgres")).unwrap();
		admin.batch(&format!("DROP DATABASE {database} WITH (FORCE)")).unwrap();
		admin.batch(&format!("DROP ROLE {role}")).unwrap();
		std::fs::remove_dir_all(&dir).unwrap();
	}

	/// With the login for others, straight into the base's project.
	fn two_people_enter_at_once(address: &str) {
		let open = || {
			let mut app = App::new(None, None, None);
			app.path = address.into();
			app.secret = Some("secret".into());
			app.open_project(None);
			assert!(app.entry.is_some(), "{}", app.status);
			app
		};
		let mut people = [open(), open()];
		for age in ["30", "31"] {
			for person in &mut people {
				let entry = person.entry.as_mut().unwrap();
				entry.go(Position::New).unwrap();
				entry.buf[0] = age.into();
				entry.save().unwrap();
			}
		}
	}
}
