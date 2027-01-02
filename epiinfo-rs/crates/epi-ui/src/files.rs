//! The system's Open / Save file window (Windows, macOS, Linux), shown on
//! its own thread so the app keeps drawing; the choice arrives later.

use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};

/// Data files Analysis and the Dashboard read.
pub const DATA: (&str, &[&str]) = (
	"Data (CSV, Excel, Epi Info project)",
	&[
		"csv", "txt", "xlsx", "xls", "xlsb", "xlsm", "ods", "db", "sqlite", "sqlite3",
		"mdb", "accdb", "prj",
	],
);
/// Epi Info projects made here (SQLite).
pub const PROJECT: (&str, &[&str]) = ("Epi Info project (.db)", &["db"]);
/// Old Epi Info 7 projects (Access) and their project files.
pub const MDB: (&str, &[&str]) =
	("Epi Info 7 project (.mdb, .accdb, .prj)", &["mdb", "accdb", "prj"]);
/// Analysis programs and dashboards.
pub const PACKAGE: (&str, &[&str]) = ("Epi Info data package (.edp7)", &["edp7"]);

/// Locked records and receipts, and the form file of a base.
pub const RECEIVED: (&str, &[&str]) =
	("File from another computer (.sieben, .db)", &["sieben", "db"]);
pub const LOCKED: (&str, &[&str]) = ("Locked file (.sieben)", &["sieben"]);

pub const PICTURE: (&str, &[&str]) = ("Picture (.png)", &["png"]);

pub const PROGRAM: (&str, &[&str]) = ("Analysis program (.pgm)", &["pgm"]);
/// Boundary files for maps.
pub const MAPS: (&str, &[&str]) =
	("Map (KML, GeoJSON, shapefile)", &["kml", "geojson", "json", "shp"]);
/// What WRITE makes.
pub const OUTPUT: (&str, &[&str]) =
	("CSV, Excel or project (.csv, .xlsx, .db)", &["csv", "xlsx", "db"]);

/// One file window at a time; `tag` says what it was for.
#[derive(Default)]
pub struct FileWindow {
	rx: Option<Receiver<(String, Vec<PathBuf>)>>,
	parent: Option<Parent>,
}

/// The app's window, so the file window opens in front of it (without a
/// parent, GNOME on Wayland may open it behind the app, out of sight).
#[derive(Clone, Copy)]
struct Parent {
	window: raw_window_handle::RawWindowHandle,
	display: raw_window_handle::RawDisplayHandle,
}

impl raw_window_handle::HasWindowHandle for Parent {
	fn window_handle(
		&self,
	) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
		// SAFETY: taken from the app's live window each frame; the window
		// outlives the file window it parents.
		Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(self.window) })
	}
}

impl raw_window_handle::HasDisplayHandle for Parent {
	fn display_handle(
		&self,
	) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
		// SAFETY: as above.
		Ok(unsafe { raw_window_handle::DisplayHandle::borrow_raw(self.display) })
	}
}

impl FileWindow {
	/// Remember the app's window (call each frame with eframe's `Frame`).
	pub fn set_parent(
		&mut self,
		w: &(impl raw_window_handle::HasWindowHandle + raw_window_handle::HasDisplayHandle),
	) {
		if let (Ok(a), Ok(b)) = (w.window_handle(), w.display_handle()) {
			self.parent = Some(Parent { window: a.as_raw(), display: b.as_raw() });
		}
	}

	/// Show the window. `save_as`: a save window with this file name;
	/// None: an open window. `start`: the folder it opens in.
	pub fn show(
		&mut self,
		ctx: &egui::Context,
		tag: &str,
		title: &str,
		start: PathBuf,
		filter: (&str, &[&str]),
		save_as: Option<&str>,
	) {
		let (fname, exts): (String, Vec<String>) =
			(filter.0.to_string(), filter.1.iter().map(|e| e.to_string()).collect());
		let save_as = save_as.map(str::to_string);
		self.choose(ctx, tag, title, start, move |d| {
			let d = d.add_filter(&fname, &exts);
			let path = match save_as {
				Some(name) => d.set_file_name(&name).save_file(),
				None => d
					.add_filter(crate::lang::tr("All files"), &["*"])
					.pick_file(),
			};
			path.map(|path| vec![path])
		});
	}

	pub fn pick_folder(&mut self, ctx: &egui::Context, tag: &str, title: &str, start: PathBuf) {
		self.choose(ctx, tag, title, start, |dialog| {
			dialog.pick_folder().map(|path| vec![path])
		});
	}

	pub fn pick_files(
		&mut self,
		ctx: &egui::Context,
		tag: &str,
		title: &str,
		start: PathBuf,
		filter: (&'static str, &'static [&'static str]),
	) {
		self.choose(ctx, tag, title, start, move |dialog| {
			dialog.add_filter(crate::lang::tr(filter.0), filter.1).pick_files()
		});
	}

	fn choose(
		&mut self,
		ctx: &egui::Context,
		tag: &str,
		title: &str,
		start: PathBuf,
		pick: impl FnOnce(rfd::FileDialog) -> Option<Vec<PathBuf>> + Send + 'static,
	) {
		let (tx, rx) = channel();
		self.rx = Some(rx);
		let (tag, title, ctx) = (tag.to_string(), title.to_string(), ctx.clone());
		let mut d = rfd::FileDialog::new();
		if let Some(p) = &self.parent {
			d = d.set_parent(p);
		}
		std::thread::spawn(move || {
			let got = pick(d.set_title(&title).set_directory(start));
			if let Some(p) = got {
				if tx.send((tag, p)).is_err() {
					return; // that window has closed: nobody is waiting
				}
			}
			ctx.request_repaint();
		});
	}

	/// The file chosen, once (tag, path).
	pub fn take(&mut self) -> Option<(String, PathBuf)> {
		let (tag, paths) = self.take_paths()?;
		Some((tag, paths.into_iter().next()?))
	}

	pub fn take_paths(&mut self) -> Option<(String, Vec<PathBuf>)> {
		match self.rx.as_ref()?.try_recv() {
			Ok(got) => {
				self.rx = None;
				Some(got)
			}
			// cancelled: the window closed without a file
			Err(std::sync::mpsc::TryRecvError::Disconnected) => {
				self.rx = None;
				None
			}
			Err(std::sync::mpsc::TryRecvError::Empty) => None,
		}
	}

	/// A file window is open (not yet chosen or cancelled).
	pub fn is_open(&self) -> bool {
		self.rx.is_some()
	}
}

/// The folder a file window starts in: the file's own (as typed: ~ and
/// relative paths allowed), else ~/Documents/EpiInfo, else home.
pub fn start_dir(file: &str) -> PathBuf {
	let here = std::env::current_dir().unwrap_or_default();
	let file = file.trim().trim_start_matches('{').trim_end_matches('}');
	let p = resolve(&here, file);
	if let Some(d) = p.parent().filter(|d| !file.is_empty() && d.is_dir()) {
		return d.to_path_buf();
	}
	let docs = crate::settings::Defaults::load().working_folder();
	if docs.is_dir() {
		docs
	} else {
		resolve(&here, "~")
	}
}

/// Keep the full path in the edit buffer. At rest, paint just the file name.
pub fn project_path(ui: &mut egui::Ui, path: &mut String, width: f32) -> egui::Response {
	let id = ui.make_persistent_id("project-path");
	let compact = !path.is_empty() && !ui.memory(|m| m.has_focus(id));
	let edit = egui::TextEdit::singleline(path)
		.id(id)
		.desired_width(width)
		.hint_text(crate::lang::tr("or type a path and press Enter"));
	let edit = if compact { edit.text_color(egui::Color32::TRANSPARENT) } else { edit };
	let output = edit.show(ui);
	if compact {
		let name = file_name(path, path);
		ui.painter().with_clip_rect(output.text_clip_rect).text(
			output.text_clip_rect.left_center(),
			egui::Align2::LEFT_CENTER,
			name,
			egui::TextStyle::Body.resolve(ui.style()),
			ui.visuals().text_color(),
		);
	}
	output.response.response.on_hover_text(epi_data::postgres_security::saved_address(path))
}

/// A name for an export that says when it was made, to the minute:
/// "Cases_20261226_1433.xlsx". Names sort by time.
pub fn dated(name: &str, ending: &str) -> String {
	dated_at(name, ending, epi_data::DateTime::local_now())
}

fn dated_at(name: &str, ending: &str, now: epi_data::DateTime) -> String {
	let (hour, minute, _) = now.time();
	let day = now.date().to_string().replace('-', "");
	format!("{name}_{day}_{hour:02}{minute:02}.{ending}")
}

/// The file name part of what is typed (for a save window).
pub fn file_name(file: &str, default: &str) -> String {
	let address;
	let file = if epi_data::db::is_url(file) {
		address = epi_data::postgres_security::saved_address(file);
		address.split_once('?').map_or(address.as_str(), |(base, _)| base)
	} else {
		file
	};
	Path::new(file.trim())
		.file_name()
		.map(|n| n.to_string_lossy().to_string())
		.filter(|n| !n.is_empty())
		.unwrap_or_else(|| default.to_string())
}

fn resolve(base: &Path, p: &str) -> PathBuf {
	// the portable app keeps Epi Info's folder beside itself
	if let Some(docs) = std::env::var_os("EPIINFO_DOCS") {
		if let Some(rest) = p
			.strip_prefix("~/Documents/EpiInfo")
			.filter(|r| r.is_empty() || r.starts_with(['/', '\\']))
		{
			return PathBuf::from(docs).join(rest.trim_start_matches(['/', '\\']));
		}
	}
	if let Some(rest) = p.strip_prefix('~') {
		if let Some(home) = ["EPIINFO_HOME", "HOME", "USERPROFILE"]
			.iter()
			.find_map(|v| std::env::var_os(v).filter(|x| !x.is_empty()))
		{
			return PathBuf::from(home).join(rest.trim_start_matches(['/', '\\']));
		}
	}
	base.join(p)
}

/// Open a file with the computer's own program for it (a web page in the
/// browser, a folder in the file manager).
pub fn open_with_desktop(path: &Path) -> String {
	let program = if cfg!(target_os = "macos") {
		"open"
	} else if cfg!(target_os = "windows") {
		"explorer"
	} else {
		"xdg-open"
	};
	let absolute;
	let path = if cfg!(target_os = "windows") {
		absolute = match std::path::absolute(path) {
			Ok(path) => path,
			Err(e) => {
				return format!("Could not make {} absolute: {e}", path.display())
			}
		};
		absolute.as_path()
	} else {
		path
	};
	match std::process::Command::new(program)
		.arg(path)
		.stdin(std::process::Stdio::null())
		.stdout(std::process::Stdio::null())
		.stderr(std::process::Stdio::null())
		.spawn()
	{
		Ok(_) => format!("Opened {}", path.display()),
		Err(e) => format!("Could not open {} ({program}: {e})", path.display()),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn an_export_says_when_it_was_made() {
		let now = epi_data::DateTime::parse("2026-02-03 04:05:59").unwrap();
		assert_eq!(dated_at("Cases", "xlsx", now), "Cases_20260203_0405.xlsx");
	}

	#[test]
	fn start_folders() {
		let tmp = std::env::temp_dir();
		let f = tmp.join("x.csv");
		assert_eq!(start_dir(&f.display().to_string()), tmp);
		assert_eq!(start_dir(&format!("{{{}}}", f.display())), tmp);
		let home = PathBuf::from(std::env::var_os("HOME").unwrap());
		let s = start_dir("");
		assert!(s == home.join("Documents/EpiInfo") || s == home);
		assert_eq!(file_name("~/a/b/report.pgm", "x.pgm"), "report.pgm");
		assert_eq!(file_name("", "x.pgm"), "x.pgm");
	}
}
