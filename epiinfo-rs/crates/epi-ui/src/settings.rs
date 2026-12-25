//! The folder the programs share for their small files: the recent list,
//! Enter's recovery file and the logs. In the portable app it is the Data
//! folder's `settings`; otherwise the system's settings folder.

use std::path::PathBuf;

pub use epi_data::files::settings_dir as dir;

/// Keep a small choice (theme, text size…) for next time.
pub(crate) fn remember(file: &str, text: &str) {
	if let Some(dir) = dir() {
		let kept = epi_data::files::write_file(&dir.join(file), text);
		epi_data::files::report("remember this choice", kept);
	}
}

#[derive(Clone, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct Defaults {
	pub folder: String,
	pub yes: String,
	pub no: String,
	pub missing: String,
	pub percents: bool,
	pub include_missing: bool,
	pub timing: bool,
	pub statistics: String,
	pub records: String,
	/// "" (English), a built-in language ("es", "fr", "pt"), or the path
	/// of a language table (CSV).
	pub language: String,
	/// Enter form scale. Unset means 100% (the designed size).
	pub enter_zoom: Option<f32>,
	/// Who signed the last report saved from Analysis.
	pub author: String,
	/// The start window tells when a new version is out. None: not asked yet.
	pub tell_new_version: Option<bool>,
}

impl Default for Defaults {
	fn default() -> Self {
		Self {
			folder: "~/Documents/EpiInfo".into(),
			yes: "Yes".into(),
			no: "No".into(),
			missing: "(.)".into(),
			percents: true,
			include_missing: false,
			timing: false,
			statistics: "Complete".into(),
			records: "Undeleted".into(),
			language: String::new(),
			enter_zoom: None,
			author: String::new(),
			tell_new_version: None,
		}
	}
}

impl Defaults {
	pub fn load() -> Self {
		dir().and_then(|dir| std::fs::read(dir.join("options.json")).ok())
			.and_then(|bytes| serde_json::from_slice(&bytes).ok())
			.unwrap_or_default()
	}

	pub fn working_folder(&self) -> PathBuf {
		let here = std::env::current_dir().unwrap_or_default();
		let folder = self.folder.trim();
		epi_data::resolve(
			&here,
			if folder.is_empty() { "~/Documents/EpiInfo" } else { folder },
		)
	}

	pub fn save(&self) -> std::io::Result<()> {
		let dir =
			dir().ok_or_else(|| std::io::Error::other("settings folder unavailable"))?;
		std::fs::create_dir_all(&dir)?;
		std::fs::write(dir.join("options.json"), serde_json::to_vec_pretty(self)?)
	}
}

#[cfg(test)]
mod tests {
	use super::Defaults;

	#[test]
	fn older_options_keep_defaults_for_new_fields() {
		let options: Defaults =
			serde_json::from_str(r#"{"yes":"Present","percents":false}"#).unwrap();
		assert_eq!(options.yes, "Present");
		assert!(!options.percents);
		assert!(!options.timing);
		assert_eq!(options.no, "No");
		assert_eq!(options.folder, "~/Documents/EpiInfo");
		let saved = serde_json::to_vec(&options).unwrap();
		assert_eq!(serde_json::from_slice::<Defaults>(&saved).unwrap().yes, "Present");
	}
}
