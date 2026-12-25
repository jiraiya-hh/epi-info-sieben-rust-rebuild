//! The panel for a project on a shared server.

use super::*;

impl App {
	pub(super) fn project_action(&mut self, ui: &mut egui::Ui, action: Action) {
		match action {
			Action::NewProject(path, form) => self.create_project(&path, &form),
			Action::Open(path) => {
				self.path = path;
				self.open_project(None);
			}
			Action::ChooseFolder => self.files.pick_folder(
				ui.ctx(),
				"new",
				"Choose a project folder",
				self.designer.new_project.clone(),
			),
			Action::None => {}
		}
	}

	/// Open a shared project in Enter, or make one from the Form Designer.
	pub(super) fn server_panel(&mut self, ui: &mut egui::Ui, allow_create: bool) {
		let what = if allow_create {
			"Make a project that several people can enter into at once."
		} else {
			"Open an existing project that several people can enter into at once."
		};
		ui.label(egui::RichText::new(what).small().weak());
		if !allow_create {
			ui.add_space(8.0);
			ui.label(tr(
				"1. Paste the address and type the password the base gave you.",
			));
			ui.label(tr("2. Click Open project and choose your form."));
			ui.label(tr("3. No steady internet? Click Take a local copy. The form is then on this computer."));
			ui.add_space(8.0);
		}
		let address = self.server_address_fields(ui, allow_create);
		let ready = if address {
			epi_data::db::is_url(self.server.project_address.trim())
		} else {
			!self.server.database.trim().is_empty()
		};
		let (mut open, mut make) = (false, false);
		ui.horizontal(|ui| {
			open = ui
				.add_enabled(ready, egui::Button::new(tr("Open project")))
				.clicked();
			if allow_create {
				make = ui
					.add_enabled(
						ready,
						egui::Button::new(tr("Make a new project there")),
					)
					.on_hover_text(format!("first form: {}", self.first_form))
					.clicked();
			}
		});
		if allow_create {
			self.base_setup_button(
				ui,
				ready && epi_data::project::check_name(self.first_form.trim())
					.is_ok(),
			);
		}
		if let Some(e) = &self.server.error {
			ui.label(egui::RichText::new(e).color(ui.visuals().error_fg_color));
		}
		if !open && !make {
			return;
		}
		self.path = if address {
			let input = self.server.project_address.trim().to_string();
			self.server.project_address =
				epi_data::postgres_security::stored_address(&input);
			input
		} else {
			self.server.url()
		};
		self.secret =
			(!self.server.password.is_empty()).then(|| self.server.password.clone());
		self.server.error = None;
		if make {
			let form = self.first_form.clone();
			let full = self.resolved().display().to_string();
			self.create_project(&full, &form);
			if let Some(e) = self.designer.create_error.take() {
				self.server.error = Some(e);
			}
		} else {
			self.open_project(None);
			if self.entry.is_none() && self.pending.is_none() {
				self.server.error = Some(self.status.clone());
			}
		}
	}

	/// Enter asks for the address the base gave; its parts can be typed instead.
	/// Create Forms asks for the parts. True when the address is used.
	pub(super) fn server_address_fields(
		&mut self,
		ui: &mut egui::Ui,
		allow_create: bool,
	) -> bool {
		if allow_create {
			self.server_parts(ui);
			return false;
		}
		egui::Grid::new("address").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
			ui.label(tr("Project address"));
			ui.add(egui::TextEdit::singleline(&mut self.server.project_address)
				.desired_width(260.0));
			ui.end_row();
			password_row(ui, &mut self.server.password);
		});
		if !self.server.project_address.trim().is_empty() {
			epi_ui::postgres::edit(ui, &mut self.server.project_address);
			return true;
		}
		egui::CollapsingHeader::new(tr("No address? Type the server yourself"))
			.default_open(false)
			.show(ui, |ui| self.server_parts(ui));
		false
	}

	/// The server, database and user as separate fields, and how the
	/// connection is protected.
	fn server_parts(&mut self, ui: &mut egui::Ui) {
		Self::server_fields(ui, &mut self.server);
		let Some(updated) = epi_ui::postgres::controls(ui, &self.server.url()) else {
			return;
		};
		match epi_data::postgres_security::security(&updated) {
			Ok(options) => {
				self.server.security = Some(options.mode);
				self.server.certificate = options.certificate;
			}
			Err(err) => self.status = format!("Security not changed: {err}"),
		}
	}

	pub(super) fn server_fields(ui: &mut egui::Ui, sv: &mut Server) {
		egui::Grid::new("server").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
			ui.label(tr("Server"));
			ui.horizontal(|ui| {
				ui.add(egui::TextEdit::singleline(&mut sv.host)
					.hint_text("localhost or 10.0.0.5")
					.desired_width(200.0));
				ui.label(tr("port"));
				ui.add(egui::TextEdit::singleline(&mut sv.port)
					.desired_width(60.0));
			});
			ui.end_row();
			ui.label(tr("Database"));
			ui.add(egui::TextEdit::singleline(&mut sv.database)
				.hint_text("e.g. survey")
				.desired_width(200.0));
			ui.end_row();
			ui.label(tr("User"));
			ui.add(egui::TextEdit::singleline(&mut sv.user)
				.hint_text("your server user name")
				.desired_width(200.0));
			ui.end_row();
			password_row(ui, &mut sv.password);
		});
	}
}

/// The password's row in a grid of two columns.
fn password_row(ui: &mut egui::Ui, password: &mut String) {
	ui.label(tr("Password"));
	ui.add(egui::TextEdit::singleline(password)
		.password(true)
		.hint_text("if the server asks for one")
		.desired_width(200.0));
	ui.end_row();
}
