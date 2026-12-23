//! The fonts Epi Info 7 forms were designed in, for drawing those forms as
//! designed: the computer's own copy when it has one (every Windows PC has
//! Segoe UI and Microsoft Sans Serif), else Selawik for Segoe UI (Microsoft's
//! open-source font with Segoe UI's letter widths, bundled). Other families
//! not on the computer are drawn with Noto Sans by the caller.
//!
//! Only these fonts are looked for, by their usual file names, in the usual
//! font folders; nothing else on the computer is read.

use eframe::egui::{FontData, FontDefinitions, FontFamily};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

/// Families a form can ask for: (name as stored, regular files, bold files).
const FAMILIES: &[(&str, &[&str], &[&str])] = &[
	("segoe ui", &["segoeui.ttf"], &["segoeuib.ttf"]),
	("microsoft sans serif", &["micross.ttf", "microsoft sans serif.ttf"], &[]),
	("tahoma", &["tahoma.ttf"], &["tahomabd.ttf", "tahoma bold.ttf"]),
	("arial", &["arial.ttf"], &["arialbd.ttf", "arial bold.ttf"]),
	(
		"times new roman",
		&["times.ttf", "times new roman.ttf"],
		&["timesbd.ttf", "times new roman bold.ttf"],
	),
	("courier new", &["cour.ttf", "courier new.ttf"], &["courbd.ttf", "courier new bold.ttf"]),
	("verdana", &["verdana.ttf"], &["verdanab.ttf", "verdana bold.ttf"]),
];

/// The families registered, as "name" and "name:bold".
static REGISTERED: OnceLock<HashSet<String>> = OnceLock::new();

fn family_name(family: &str, bold: bool) -> String {
	let f = family.trim().to_ascii_lowercase();
	if bold {
		format!("form:{f}:bold")
	} else {
		format!("form:{f}")
	}
}

/// The egui family that draws `family` as designed, if this computer (or
/// Sieben, for Segoe UI) has it.
pub fn family(family: &str, bold: bool) -> Option<FontFamily> {
	// Segoe UI's other weights ("Segoe UI Semibold") draw with its bold face
	let lower = family.trim().to_ascii_lowercase();
	let (family, bold) = match lower.strip_prefix("segoe ui") {
		Some(weight) if !weight.is_empty() => ("segoe ui", bold || weight.contains("bold")),
		_ => (lower.as_str(), bold),
	};
	let name = family_name(family, bold);
	let set = REGISTERED.get()?;
	if set.contains(&name) {
		return Some(FontFamily::Name(name.into()));
	}
	// no bold face (Microsoft Sans Serif has none): the regular one
	let regular = family_name(family, false);
	set.contains(&regular).then(|| FontFamily::Name(regular.into()))
}

/// Folders where these fonts usually are.
fn font_dirs() -> Vec<PathBuf> {
	let mut dirs = Vec::new();
	if cfg!(windows) {
		let win = std::env::var_os("WINDIR")
			.map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
		dirs.push(win.join("Fonts"));
		if let Some(local) = std::env::var_os("LOCALAPPDATA") {
			dirs.push(PathBuf::from(local).join(r"Microsoft\Windows\Fonts"));
		}
	} else if cfg!(target_os = "macos") {
		dirs.push("/System/Library/Fonts/Supplemental".into());
		dirs.push("/Library/Fonts".into());
	} else {
		dirs.push("/usr/share/fonts/truetype/msttcorefonts".into());
		dirs.push("/usr/share/fonts/TTF".into());
		dirs.push("/usr/share/fonts/truetype".into());
	}
	if let Some(home) = std::env::var_os("HOME") {
		let home = PathBuf::from(home);
		dirs.push(home.join("Library/Fonts"));
		dirs.push(home.join(".local/share/fonts"));
		dirs.push(home.join(".fonts"));
	}
	dirs
}

/// The first of `names` found in `dirs` (file names compared without case).
fn find(dirs: &[PathBuf], names: &[&str]) -> Option<Vec<u8>> {
	for dir in dirs {
		let Ok(entries) = std::fs::read_dir(dir) else { continue };
		for entry in entries.flatten() {
			let file = entry.file_name().to_string_lossy().to_ascii_lowercase();
			if names.contains(&file.as_str()) {
				match std::fs::read(entry.path()) {
					Ok(bytes) => return Some(bytes),
					Err(err) => eprintln!("Could not read font {file}: {err}"),
				}
			}
		}
	}
	None
}

/// Add the form fonts to `defs`, each followed by `fallback` (Noto Sans,
/// Noto Sans Myanmar, egui's symbols) for letters it does not have.
pub(crate) fn add(defs: &mut FontDefinitions, fallback: &[String], fallback_bold: &[String]) {
	let dirs = font_dirs();
	let mut set = HashSet::new();
	let mut register = |name: String, bytes: Vec<u8>, bold: bool| {
		defs.font_data.insert(name.clone(), Arc::new(FontData::from_owned(bytes)));
		let rest = if bold { fallback_bold } else { fallback };
		let chain = std::iter::once(name.clone()).chain(rest.iter().cloned()).collect();
		defs.families.insert(FontFamily::Name(name.clone().into()), chain);
		name
	};
	for &(family, regular, bold) in FAMILIES {
		if let Some(bytes) = find(&dirs, regular) {
			set.insert(register(family_name(family, false), bytes, false));
		}
		if let Some(bytes) = (!bold.is_empty()).then(|| find(&dirs, bold)).flatten() {
			set.insert(register(family_name(family, true), bytes, true));
		}
	}
	// Segoe UI not on this computer: Selawik, with the same letter widths
	if !set.contains(&family_name("segoe ui", false)) {
		set.insert(register(family_name("segoe ui", false), SELAWIK.to_vec(), false));
		set.insert(register(family_name("segoe ui", true), SELAWIK_BOLD.to_vec(), true));
	}
	// the same fonts for every window: the first set stays
	REGISTERED.get_or_init(|| set);
}

/// Selawik Regular and Bold (SIL OFL 1.1, see assets/fonts/OFL-Selawik.txt).
pub const SELAWIK: &[u8] = include_bytes!("../assets/fonts/Selawik-Regular.ttf");
pub const SELAWIK_BOLD: &[u8] = include_bytes!("../assets/fonts/Selawik-Bold.ttf");

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn segoe_ui_is_always_drawable_and_names_ignore_case() {
		let mut defs = FontDefinitions::default();
		add(&mut defs, &["NotoSans-Regular".into()], &["NotoSans-Bold".into()]);
		assert!(family("Segoe UI", false).is_some());
		assert!(family("SEGOE UI", true).is_some());
		assert!(family("No Such Font", false).is_none());
		assert_eq!(family("Segoe UI Semibold", false), family("Segoe UI", true));
		let name = family_name("Segoe UI", false);
		let chain = &defs.families[&FontFamily::Name(name.into())];
		assert_eq!(chain.last().map(String::as_str), Some("NotoSans-Regular"));
	}
}
