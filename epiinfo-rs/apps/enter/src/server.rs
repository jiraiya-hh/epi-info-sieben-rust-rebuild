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

	/// Open a shared project: with the base's address, or its parts.
	pub(super) fn server_panel(&mut self, ui: &mut egui::Ui) {
		ui.label(tr("With steady internet, enter records straight into the base's project. Paste the address and type the password the base gave you."));
		ui.add_space(20.0);
		egui::Grid::new("address").num_columns(2).spacing([16.0, 12.0]).show(ui, |ui| {
			ui.label(tr("Project address"));
			ui.add(egui::TextEdit::singleline(&mut self.server.project_address)
				.desired_width(260.0));
			ui.end_row();
			password_row(ui, &mut self.server.password);
		});
		ui.add_space(12.0);
		let address = !self.server.project_address.trim().is_empty();
		if address {
			epi_ui::postgres::edit(ui, &mut self.server.project_address);
		} else {
			egui::CollapsingHeader::new(tr("No address? Type the server yourself"))
				.default_open(false)
				.show(ui, |ui| self.server_parts(ui));
		}
		let ready = if address {
			epi_data::db::is_url(self.server.project_address.trim())
		} else {
			!self.server.database.trim().is_empty()
		};
		ui.add_space(12.0);
		// said first, and tried in the next frame: an answer can take a while
		let connecting = self.server.connecting.take();
		if ui.add_enabled(ready, egui::Button::new(tr("Open project"))).clicked() {
			self.server.connecting = Some(address);
			self.server.error = None;
			ui.ctx().request_repaint();
		}
		if address && !ready {
			ui.label(tr("The address starts with postgres:// - copy all of it from the base."));
		}
		if self.server.connecting.is_some() {
			ui.label(tr("Connecting…"));
		}
		if let Some(e) = &self.server.error {
			ui.label(egui::RichText::new(e).color(ui.visuals().error_fg_color));
		}
		ui.add_space(28.0);
		ui.label(egui::RichText::new(tr("No steady internet?")).strong());
		ui.add_space(4.0);
		ui.label(tr("Ask the base for its file for others. Open it with Open… above, like any project, and send your records later."));
		if let Some(address) = connecting {
			self.open_shared(address);
		}
	}

	fn open_shared(&mut self, address: bool) {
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
		self.open_project(None);
		if self.entry.is_none() && self.pending.is_none() {
			self.server.error = Some(self.status.clone());
			// nothing is open, so nothing of it stays in the top bar
			self.path.clear();
			self.forms.clear();
		}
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
