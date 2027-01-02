//! A picture of its own for each tool in the Mac's Dock. Each tool is a program
//! of its own, and the Mac gives each a place in the Dock and in Cmd-Tab: with
//! the egret on all of them nobody could tell them apart. Windows and Linux
//! keep them together under the egret.

use eframe::egui::ViewportBuilder;
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub enum Tool {
	Forms,
	Enter,
	Receive,
	Classic,
	Dashboard,
	Maps,
	StatCalc,
}

impl Tool {
	/// The tool's name, as its window shows it.
	pub fn title(self) -> &'static str {
		match self {
			Self::Forms => "Create Forms — Epi Info Sieben",
			Self::Enter => "Enter — Epi Info Sieben",
			Self::Receive => "Receive — Epi Info Sieben",
			Self::Classic => "Analysis — Epi Info Sieben",
			Self::Dashboard => "Dashboard — Epi Info Sieben",
			Self::Maps => "Create Maps — Epi Info Sieben",
			Self::StatCalc => "StatCalc — Epi Info Sieben",
		}
	}

	/// The symbol and colour the tool has on the start page.
	fn png(self) -> &'static [u8] {
		match self {
			Self::Forms => include_bytes!("../assets/dock-icons/forms.png"),
			Self::Enter => include_bytes!("../assets/dock-icons/enter.png"),
			Self::Receive => include_bytes!("../assets/dock-icons/receive.png"),
			Self::Classic => include_bytes!("../assets/dock-icons/classic.png"),
			Self::Dashboard => include_bytes!("../assets/dock-icons/dashboard.png"),
			Self::Maps => include_bytes!("../assets/dock-icons/maps.png"),
			Self::StatCalc => include_bytes!("../assets/dock-icons/statcalc.png"),
		}
	}
}

/// The window of a tool, before its title and size.
pub fn viewport(tool: Tool) -> ViewportBuilder {
	let window = crate::viewport();
	if !cfg!(target_os = "macos") {
		return window;
	}
	let icon = eframe::icon_data::from_png_bytes(tool.png()).expect("a picture built in");
	window.with_icon(Arc::new(icon))
}

#[cfg(test)]
mod tests {
	use super::Tool;

	#[test]
	fn creation_tools_have_distinct_titles() {
		assert_eq!(Tool::Forms.title(), "Create Forms — Epi Info Sieben");
		assert_eq!(Tool::Maps.title(), "Create Maps — Epi Info Sieben");
		assert_ne!(Tool::Forms.title(), Tool::Enter.title());
		assert_ne!(Tool::Maps.title(), Tool::Dashboard.title());
	}

	#[test]
	fn every_tool_has_a_dock_picture() {
		use Tool::{Classic, Dashboard, Enter, Forms, Maps, Receive, StatCalc};
		for tool in [Forms, Enter, Receive, Classic, Dashboard, Maps, StatCalc] {
			let icon = eframe::icon_data::from_png_bytes(tool.png()).unwrap();
			assert_eq!((icon.width, icon.height), (256, 256), "{tool:?}");
		}
	}
}
