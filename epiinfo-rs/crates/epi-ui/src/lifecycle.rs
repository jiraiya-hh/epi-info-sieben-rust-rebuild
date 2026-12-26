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

/// Called once a tool's window exists: the Mac menu bar, and coming to the
/// front when the start window asks ([`crate::launch::to_front`]).
pub fn started(ctx: &eframe::egui::Context) {
	#[cfg(target_os = "macos")]
	mac_menu();
	if std::env::var_os(crate::launch::FRONT).is_none() {
		return;
	}
	let ctx = ctx.clone();
	std::thread::spawn(move || {
		// ends when the start window closes its end
		for line in std::io::stdin().lines() {
			if line.is_err() {
				break;
			}
			to_front(&ctx);
		}
	});
}

/// Bring this program's window forward.
pub fn to_front(ctx: &eframe::egui::Context) {
	use eframe::egui::{UserAttentionType, ViewportCommand as V, ViewportId};
	for command in [
		V::Minimized(false),
		V::Focus,
		// desktops that let no program take the focus: flash instead
		V::RequestUserAttention(UserAttentionType::Informational),
	] {
		ctx.send_viewport_cmd_to(ViewportId::ROOT, command);
	}
	ctx.request_repaint();
}

/// The Mac menu bar: the app menu, File and Window. Quit and Close ask the
/// window to close, so unsaved work is asked about; winit's own Quit ends
/// the program at once. Copy and paste need no Edit menu here.
#[cfg(target_os = "macos")]
fn mac_menu() {
	use objc2::sel;
	use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};
	use objc2_foundation::{MainThreadMarker, NSString};

	let Some(mtm) = MainThreadMarker::new() else { return };
	let app = NSApplication::sharedApplication(mtm);
	let name = "Epi Info Sieben";
	let menu = |title: &str| unsafe {
		NSMenu::initWithTitle(mtm.alloc(), &NSString::from_str(title))
	};
	let item = |title: &str, action, key: &str| unsafe {
		NSMenuItem::initWithTitle_action_keyEquivalent(
			mtm.alloc(),
			&NSString::from_str(title),
			Some(action),
			&NSString::from_str(key),
		)
	};
	let bar = NSMenu::new(mtm);
	let add = |title: &str, menu: &NSMenu| {
		let holder = NSMenuItem::new(mtm);
		unsafe { holder.setTitle(&NSString::from_str(title)) };
		holder.setSubmenu(Some(menu));
		bar.addItem(&holder);
	};

	let own = menu("");
	own.addItem(&item(&format!("About {name}"), sel!(orderFrontStandardAboutPanel:), ""));
	own.addItem(&NSMenuItem::separatorItem(mtm));
	own.addItem(&item(&format!("Hide {name}"), sel!(hide:), "h"));
	own.addItem(&item("Show All", sel!(unhideAllApplications:), ""));
	own.addItem(&NSMenuItem::separatorItem(mtm));
	own.addItem(&item(&format!("Quit {name}"), sel!(performClose:), "q"));
	add("", &own);

	let file = menu("File");
	file.addItem(&item("Close Window", sel!(performClose:), "w"));
	add("File", &file);

	let window = menu("Window");
	window.addItem(&item("Minimize", sel!(performMiniaturize:), "m"));
	window.addItem(&item("Zoom", sel!(performZoom:), ""));
	window.addItem(&NSMenuItem::separatorItem(mtm));
	window.addItem(&item("Bring All to Front", sel!(arrangeInFront:), ""));
	add("Window", &window);

	app.setMainMenu(Some(&bar));
	unsafe { app.setWindowsMenu(Some(&window)) };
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
