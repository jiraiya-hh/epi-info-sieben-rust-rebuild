//! What to do when a firewall keeps others out. Each system has its own, and
//! none tells the program that it is shut out: so the window says where to
//! look. Enter does not open a firewall itself. That needs an administrator,
//! and it is the user's decision.

use crate::tr;
use eframe::egui;

/// The system this computer runs.
#[derive(Clone, Copy)]
enum System {
	Windows,
	Mac,
	Linux,
}

const HERE: System = if cfg!(windows) {
	System::Windows
} else if cfg!(target_os = "macos") {
	System::Mac
} else {
	System::Linux
};

/// Windows asks at the first start of receiving, and only then.
pub fn before_windows_asks(ui: &mut egui::Ui) {
	if let System::Windows = HERE {
		ui.label(tr(
			"Windows asks once if Enter may use the network: allow private networks.",
		));
	}
}

/// Below what is said about the Wi-Fi: where the firewall of this computer,
/// the base, is opened. `port` is where the other computers knock.
pub fn help_ui(ui: &mut egui::Ui, port: u16) {
	for step in steps(HERE) {
		ui.label(step.replace("{port}", &port.to_string()));
		ui.add_space(4.0);
	}
}

/// The same beside the code for phones. They knock at more than one place, so
/// no port is named.
pub fn help_for_phones(ui: &mut egui::Ui) {
	for step in steps(HERE).into_iter().filter(|step| !step.contains("{port}")) {
		ui.label(step);
	}
}

/// `system` is not read here, so that the tests can look at each of them.
fn steps(system: System) -> Vec<&'static str> {
	match system {
		System::Windows => vec![
			tr("Windows may be keeping them out. Open Windows Security, then Firewall & network protection, then Allow an app through firewall. Tick Epi Info Sieben, and Private beside it."),
			tr("In the Windows settings of this Wi-Fi, the network must be Private, not Public."),
			tr("Both need an administrator. Nobody there? Let the others send files instead: that needs no permission."),
		],
		System::Mac => vec![
			tr("Is the firewall of this Mac on? Open System Settings, then Network, then Firewall, then Options, and allow Epi Info Sieben."),
			tr("In System Settings, open Privacy & Security, then Local Network. Epi Info Sieben must be switched on. If it is on already, switch it off and on again."),
		],
		System::Linux => vec![tr("Is a firewall on? It must let in UDP port {port}.")],
	}
}

/// Added when the base was not found: what the Wi-Fi alone does not explain.
/// macOS can hold the program back although the permission shows as on
/// (packaging/macos/MAC-WORK.md).
pub fn not_found_hint() -> String {
	let base = tr("If both are right, a firewall at the base may block it. The Receive window there says what to do.");
	match HERE {
		System::Mac => format!("{base} {}", tr("On this Mac, open System Settings, then Privacy & Security, then Local Network. Epi Info Sieben must be switched on. If it is on already, switch it off and on again.")),
		_ => base.to_string(),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// People without an administrator still get a way that works.
	#[test]
	fn windows_help_ends_with_a_way_for_everybody() {
		let steps = steps(System::Windows);
		assert!(steps.last().unwrap().contains("send files"), "{steps:?}");
	}
}
