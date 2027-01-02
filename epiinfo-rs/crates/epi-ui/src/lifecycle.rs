//! What the tools' windows share: how they start, stay on the screen, come to
//! the front and close.

use eframe::egui::{vec2, Context, Rect, Ui, Vec2, ViewportCommand, ViewportId};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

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
pub fn started(ctx: &Context) {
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

/// Keep a tool's first window on the screen. Windows puts each new window a
/// little lower, and on a small laptop its lower edge would be behind the
/// taskbar. Linux and the Mac place windows themselves.
pub fn keep_on_screen(ctx: &Context) {
	if !cfg!(target_os = "windows") {
		return;
	}
	let done = AtomicBool::new(false);
	let look = move |ui: &mut Ui| {
		if done.load(Ordering::Relaxed) || ui.ctx().viewport_id() != ViewportId::ROOT {
			return;
		}
		// the sizes may be unknown in the first frames
		let (outer, monitor, maximized) = ui.input(|i| {
			let window = i.viewport();
			(window.outer_rect, window.monitor_size, window.maximized)
		});
		let (Some(outer), Some(monitor)) = (outer, monitor) else { return };
		done.store(true, Ordering::Relaxed);
		if maximized != Some(true) {
			if let Some(command) = placing(outer, monitor) {
				ui.ctx().send_viewport_cmd(command);
			}
		}
	};
	ctx.on_end_pass("keep on screen", Arc::new(look));
}

/// What brings a window back on its screen: a move if there is room for it,
/// else the whole screen. None if it is there already, or on a second screen.
fn placing(outer: Rect, monitor: Vec2) -> Option<ViewportCommand> {
	/// The Windows taskbar.
	const TASKBAR: f32 = 48.0;
	/// Windows counts some pixels of shadow to the window.
	const SHADOW: f32 = 10.0;
	let on_this_screen = (-SHADOW..monitor.x).contains(&outer.left())
		&& (-SHADOW..monitor.y).contains(&outer.top());
	let room = monitor - vec2(0.0, TASKBAR);
	let fits = |end: Vec2| end.x <= room.x + SHADOW && end.y <= room.y + SHADOW;
	if !on_this_screen || fits(outer.max.to_vec2()) {
		return None;
	}
	if !fits(outer.size()) {
		return Some(ViewportCommand::Maximized(true));
	}
	let last = (room - outer.size()).max(Vec2::ZERO);
	Some(ViewportCommand::OuterPosition(outer.min.min(last.to_pos2())))
}

/// Bring this program's window forward.
pub fn to_front(ctx: &Context) {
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
pub fn close_shortcuts(ctx: &Context) {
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

#[cfg(test)]
mod tests {
	use super::*;
	use eframe::egui::pos2;

	#[test]
	fn a_window_stays_on_its_screen() {
		let at = |x, y, w, h| Rect::from_min_size(pos2(x, y), vec2(w, h));
		let laptop = vec2(1366.0, 768.0);
		let whole = Some(ViewportCommand::Maximized(true));
		assert_eq!(placing(at(52.0, 52.0, 1296.0, 839.0), laptop), whole);
		assert_eq!(placing(at(182.0, 182.0, 1296.0, 839.0), vec2(1024.0, 768.0)), whole);
		// Receive is small: it only moves up
		let up = Some(ViewportCommand::OuterPosition(pos2(208.0, 61.0)));
		assert_eq!(placing(at(208.0, 208.0, 776.0, 659.0), laptop), up);
		// it fits; it fills the screen; it is on a second screen
		assert_eq!(placing(at(208.0, 104.0, 1296.0, 839.0), vec2(1920.0, 1080.0)), None);
		assert_eq!(placing(at(-7.0, -7.0, 1380.0, 734.0), laptop), None);
		assert_eq!(placing(at(1500.0, 300.0, 1296.0, 839.0), laptop), None);
	}
}
