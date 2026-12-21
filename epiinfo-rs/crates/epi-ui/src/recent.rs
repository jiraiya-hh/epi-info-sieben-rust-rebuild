//! Recent projects, shared by all the programs: Enter, Analysis and the
//! Dashboard add to it; the start window lists it. One path per line in
//! `recent.txt`, newest first. Server addresses are kept without passwords.

use std::path::{Path, PathBuf};

/// How many are kept.
pub const MAX: usize = 10;

/// Where the list lives: the programs' settings folder.
pub fn file() -> Option<PathBuf> {
	crate::settings::dir().map(|d| d.join("recent.txt"))
}

/// The recent files that still exist, newest first.
pub fn list() -> Vec<PathBuf> {
	file().map(|f| list_in(&f)).unwrap_or_default()
}

/// Put a file at the top of the list. Errors are ignored: the list is a
/// convenience, never a reason to fail.
pub fn add(path: &Path) {
	if let Some(f) = file() {
		add_in(&f, path);
	}
}

pub fn list_in(file: &Path) -> Vec<PathBuf> {
	std::fs::read_to_string(file)
		.unwrap_or_default()
		.lines()
		.filter_map(|line| {
			let line = line.trim();
			if epi_data::db::is_url(line) {
				Some(epi_data::postgres_security::stored_address(line).into())
			} else {
				let path = PathBuf::from(line);
				path.is_file().then_some(path)
			}
		})
		.take(MAX)
		.collect()
}

pub fn add_in(file: &Path, path: &Path) {
	let written = path.to_string_lossy();
	let path = if epi_data::db::is_url(&written) {
		if written.contains(['\n', '\r']) {
			return;
		}
		epi_data::postgres_security::stored_address(&written).into()
	} else {
		if !path.is_file() {
			return;
		}
		let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
		// Hide the extended Windows path prefix.
		PathBuf::from(path.display().to_string().trim_start_matches(r"\\?\"))
	};
	let mut all = vec![path.clone()];
	all.extend(list_in(file).into_iter().filter(|p| p != &path));
	all.truncate(MAX);
	if let Some(d) = file.parent() {
		let _ = std::fs::create_dir_all(d);
	}
	let text: String = all.iter().map(|p| format!("{}\n", p.display())).collect();
	let _ = std::fs::write(file, text);
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn newest_first_no_repeats_only_existing() {
		let dir = std::env::temp_dir().join(format!("epi-recent-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&dir);
		std::fs::create_dir_all(&dir).unwrap();
		let list = dir.join("settings/recent.txt");
		let (a, b) = (dir.join("a.db"), dir.join("b.db"));
		std::fs::write(&a, "").unwrap();
		std::fs::write(&b, "").unwrap();
		add_in(&list, &a);
		add_in(&list, &b);
		add_in(&list, &a);
		add_in(&list, &dir.join("missing.db"));
		let got = list_in(&list);
		assert_eq!(got.len(), 2);
		assert!(got[0].ends_with("a.db") && got[1].ends_with("b.db"));
		std::fs::remove_file(&b).unwrap();
		assert_eq!(list_in(&list).len(), 1);
		for i in 0..15 {
			let p = dir.join(format!("p{i}.db"));
			std::fs::write(&p, "").unwrap();
			add_in(&list, &p);
		}
		assert_eq!(list_in(&list).len(), MAX);
		add_in(&list, Path::new("postgresql://staff:secret@clinic.example/cases?sslmode=verify-full&password=other"));
		let written = std::fs::read_to_string(&list).unwrap();
		assert!(!written.contains("secret") && !written.contains("password"));
		assert_eq!(
			list_in(&list)[0],
			Path::new("postgresql://staff@clinic.example/cases?sslmode=verify-full")
		);

		let _ = std::fs::remove_dir_all(&dir);
	}
}
