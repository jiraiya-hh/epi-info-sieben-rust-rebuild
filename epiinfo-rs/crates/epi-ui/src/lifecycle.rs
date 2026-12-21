//! Shared native window close behavior.

pub fn native_options() -> eframe::NativeOptions {
	eframe::NativeOptions {
		// The default macOS Quit item terminates without a window close request.
		#[cfg(target_os = "macos")]
		event_loop_builder: Some(Box::new(|builder| {
			use winit::platform::macos::EventLoopBuilderExtMacOS as _;
			builder.with_default_menu(false);
		})),
		..Default::default()
	}
}

/// Handle the shortcuts before widgets can consume their key events.
#[cfg(target_os = "macos")]
pub fn close_shortcuts(ctx: &eframe::egui::Context) {
	use eframe::egui::{Event, Key, ViewportCommand};

	if ctx.input(|i| {
		i.events.iter().any(|event| {
			matches!(event, Event::Key {
				key: Key::W | Key::Q,
				pressed: true,
				repeat: false,
				modifiers,
				..
			} if modifiers.mac_cmd && !modifiers.alt && !modifiers.ctrl && !modifiers.shift)
		})
	}) {
		ctx.send_viewport_cmd(ViewportCommand::Close);
	}
}
