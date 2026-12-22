use super::{record_import, tr, App};
use eframe::egui;
use epi_data::project::base::{is_local_host, BaseAddress, BaseSetup};

pub(super) struct SetupDialog {
	admin: String,
	admin_password: String,
	clinic: String,
	clinic_password: String,
	result: Option<BaseAddress>,
	message: String,
}

impl App {
	pub(super) fn base_setup_button(&mut self, ui: &mut egui::Ui, ready: bool) {
		if !is_local_host(&self.server.host) {
			return;
		}
		if ui.add_enabled(ready, egui::Button::new(tr("Set up this computer as the base")))
			.clicked()
		{
			self.base_setup = Some(SetupDialog {
				admin: "postgres".into(),
				admin_password: String::new(),
				clinic: String::new(),
				clinic_password: String::new(),
				result: None,
				message: String::new(),
			});
		}
	}

	pub(super) fn base_setup_window(&mut self, ctx: &egui::Context) {
		let Some(mut setup) = self.base_setup.take() else { return };
		let modal = egui::Modal::new(egui::Id::unique("setup-base"))
			.show(ctx, |ui| setup.show(ui));
		if modal.should_close() || matches!(modal.inner, record_import::Action::Cancel) {
			return;
		}
		if matches!(modal.inner, record_import::Action::Apply) {
			let admin_password = std::mem::take(&mut setup.admin_password);
			match (BaseSetup {
				host: &self.server.host,
				port: &self.server.port,
				database: self.server.database.trim(),
				form: self.first_form.trim(),
				admin: setup.admin.trim(),
				admin_password: &admin_password,
				clinic: setup.clinic.trim(),
				clinic_password: &setup.clinic_password,
			})
			.run()
			{
				Ok(result) => {
					setup.result = Some(result);
					setup.clinic_password = String::new();
				}
				Err(error) => setup.message = tr(&error.to_string()).to_owned(),
			}
		}
		self.base_setup = Some(setup);
	}
}

impl SetupDialog {
	fn show(&mut self, ui: &mut egui::Ui) -> record_import::Action {
		ui.set_width(480.0);
		ui.heading(tr("Set up this computer as the base"));
		if let Some(result) = &self.result {
			return show_address(ui, result);
		}
		egui::Grid::new("base-logins").num_columns(2).show(ui, |ui| {
			credential(ui, "PostgreSQL administrator", &mut self.admin, false);
			credential(ui, "Administrator password", &mut self.admin_password, true);
			credential(ui, "Clinic login", &mut self.clinic, false);
			credential(ui, "Clinic password", &mut self.clinic_password, true);
		});
		if !self.message.is_empty() {
			ui.colored_label(ui.visuals().error_fg_color, &self.message);
		}
		let ready = !self.admin.trim().is_empty()
			&& !self.clinic.trim().is_empty()
			&& !self.clinic_password.is_empty();
		ui.horizontal(|ui| record_import::apply_buttons(ui, ready, tr("Set up base"))).inner
	}
}

fn credential(ui: &mut egui::Ui, title: &str, text: &mut String, password: bool) {
	ui.label(tr(title));
	let mut field = egui::TextEdit::singleline(text).password(password).show(ui);
	if password {
		field.state.clear_undoer();
		field.state.store(ui.ctx(), field.response.id);
	}
	ui.end_row();
}

fn show_address(ui: &mut egui::Ui, result: &BaseAddress) -> record_import::Action {
	ui.label(tr(if result.already_set_up {
		"This base is already set up."
	} else {
		"The base project was created."
	}));
	ui.label(tr("Address to give clinics"));
	ui.horizontal_wrapped(|ui| {
		ui.monospace(&result.address);
		if ui.button(tr("Copy")).clicked() {
			ui.ctx().copy_text(result.address.clone());
		}
	});
	if !result.has_network_address {
		ui.label(tr("Connect this computer to the clinics’ network and run setup again to get its address."));
	}
	if result.loopback_only {
		ui.label(tr("In postgresql.conf, add the base’s network address to listen_addresses and restart PostgreSQL so clinics can connect."));
		ui.label(tr("In pg_hba.conf, allow the clinic login and database from the clinics’ network with scram-sha-256, then reload PostgreSQL so clinics can sign in."));
	}
	if result.needs_tls {
		ui.label(tr("For a LAN address, enable SSL in PostgreSQL or use Tailscale."));
	}
	if ui.button(tr("Close")).clicked() {
		record_import::Action::Cancel
	} else {
		record_import::Action::KeepOpen
	}
}
