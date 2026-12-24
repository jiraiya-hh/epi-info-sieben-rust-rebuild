//! Where pages for the browser go (print, view, help).
//!
//! Ubuntu's own Firefox and Chromium are snaps: they cannot read the
//! temporary folder or the hidden settings folder, and would show "File not
//! found". They can read their own folder, ~/snap/firefox/common.

use std::path::{Path, PathBuf};
use std::time::Duration;

/// How the names of our pages start.
const OURS: [&str; 3] = ["sieben-", "statcalc-", "epiinfo-"];

/// A page a crash left behind is taken away after this time.
const OLD: Duration = Duration::from_secs(24 * 60 * 60);

/// The folder of the browser that opens web pages, when it is a snap.
pub fn snap_folder() -> Option<PathBuf> {
	if !cfg!(target_os = "linux") {
		return None;
	}
	let asked = std::process::Command::new("xdg-mime")
		.args(["query", "default", "text/html"])
		.stderr(std::process::Stdio::null())
		.output();
	let desktop = String::from_utf8(asked.ok()?.stdout).ok()?;
	folder_of(desktop.trim(), &crate::home()?)
}

/// `firefox_firefox.desktop` is the snap firefox; `firefox.desktop` is not a
/// snap. The folder is there once the browser has been opened.
fn folder_of(desktop: &str, home: &Path) -> Option<PathBuf> {
	let (snap, _) = desktop.split_once('_')?;
	let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
	if snap.is_empty() || !snap.chars().all(plain) {
		return None;
	}
	let folder = home.join("snap").join(snap).join("common");
	folder.is_dir().then_some(folder)
}

/// Where a page for the browser goes: the temporary folder, or the browser's
/// own when it cannot read that one.
pub fn folder() -> PathBuf {
	match snap_folder() {
		Some(folder) => {
			remove_old(&folder, OLD);
			folder
		}
		None => crate::temp_dir(),
	}
}

/// The temporary folder is emptied by the system, the browser's is not.
fn remove_old(folder: &Path, age: Duration) {
	let Ok(files) = std::fs::read_dir(folder) else { return };
	for file in files.flatten() {
		let name = file.file_name().to_string_lossy().into_owned();
		let ours =
			name.ends_with(".html") && OURS.iter().any(|start| name.starts_with(start));
		let old = file
			.metadata()
			.and_then(|m| m.modified())
			.is_ok_and(|at| at.elapsed().is_ok_and(|past| past >= age));
		if ours && old {
			// one that cannot be removed now is tried again next time
			let _ = std::fs::remove_file(file.path());
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_a_snap_browser_gets_its_own_folder() {
		let home = tempfile::tempdir().unwrap();
		let firefox = home.path().join("snap/firefox/common");
		std::fs::create_dir_all(&firefox).unwrap();
		let folder = |desktop| folder_of(desktop, home.path());
		assert_eq!(folder("firefox_firefox.desktop"), Some(firefox));
		assert_eq!(folder("chromium_chromium.desktop"), None, "never opened");
		for other in
			["librewolf.desktop", "", "org.mozilla.firefox.desktop", "../x_y.desktop"]
		{
			assert_eq!(folder(other), None, "{other}");
		}
	}

	#[test]
	fn only_our_old_pages_are_taken_away() {
		let dir = tempfile::tempdir().unwrap();
		let names = [
			"sieben-view-1.html",
			"statcalc-print-1.html",
			"sieben-notes.txt",
			"mine.html",
		];
		for name in names {
			std::fs::write(dir.path().join(name), "x").unwrap();
		}
		let left = || names.iter().filter(|n| dir.path().join(n).exists()).count();
		remove_old(dir.path(), OLD);
		assert_eq!(left(), 4, "a new page may still be open");
		remove_old(dir.path(), Duration::ZERO);
		assert_eq!(left(), 2);
		assert!(dir.path().join("mine.html").exists());
	}
}
