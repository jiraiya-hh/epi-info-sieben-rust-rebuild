//! Shared controls for PostgreSQL address fields.

use crate::lang::tr;
use eframe::egui;
use epi_data::postgres_security::{address_with_security, security, Mode};

/// Show the address's choices and update its options only after a change.
pub fn edit(ui: &mut egui::Ui, address: &mut String) {
	if let Some(updated) = controls(ui, address) {
		*address = updated;
	}
}

/// How the connection to a server is protected, with a warning when it is not.
/// Returns the new address after a change; nothing for an address that is not a
/// server's.
pub fn controls(ui: &mut egui::Ui, address: &str) -> Option<String> {
	let mut options = security(address).ok()?;
	let previous = (options.mode, options.certificate.clone());
	let title = tr("Security");
	ui.horizontal_wrapped(|ui| {
		ui.label(title);
		let selected = if options.local {
			tr("Not needed on this computer")
		} else {
			label(options.mode)
		};
		ui.add_enabled_ui(!options.local, |ui| {
			egui::ComboBox::from_id_salt("postgres-security")
				.selected_text(selected)
				.show_ui(ui, |ui| choices(ui, &mut options));
		});
	});
	if options.mode == Mode::Tailscale {
		ui.label(tr("Tailscale encrypts the connection between these computers."));
	}
	if !options.local && options.mode == Mode::Disable {
		ui.colored_label(
			ui.visuals().warn_fg_color,
			tr("Anyone on the network could read data sent without encryption."),
		);
	}
	if options.mode == Mode::VerifyFull {
		ui.horizontal_wrapped(|ui| {
			let pick = tr("Certificate file…");
			if ui.button(pick).clicked() {
				if let Some(path) =
					rfd::FileDialog::new().set_title(pick).pick_file()
				{
					options.certificate =
						Some(path.to_string_lossy().into_owned());
				}
			}
			if let Some(path) = &options.certificate {
				ui.label(path);
				if ui.button(tr("Use trusted roots")).clicked() {
					options.certificate = None;
				}
			} else {
				ui.label(tr("Using trusted roots"));
			}
		});
	}
	if previous == (options.mode, options.certificate.clone()) {
		return None;
	}
	let certificate =
		options.certificate.as_deref().filter(|_| options.mode == Mode::VerifyFull);
	Some(address_with_security(address, options.mode, certificate))
}

fn choices(ui: &mut egui::Ui, options: &mut epi_data::postgres_security::Security) {
	if options.tailscale {
		ui.selectable_value(&mut options.mode, Mode::Tailscale, label(Mode::Tailscale));
	}
	for mode in [Mode::Require, Mode::VerifyFull, Mode::Disable] {
		ui.selectable_value(&mut options.mode, mode, label(mode));
	}
}

fn label(mode: Mode) -> &'static str {
	match mode {
		Mode::Tailscale => tr("✓ Encrypted by Tailscale"),
		Mode::Require => tr("Encrypted (recommended)"),
		Mode::VerifyFull => tr("Encrypted, check the server's certificate"),
		Mode::Disable => tr("Not encrypted (only on a trusted local network)"),
	}
}
