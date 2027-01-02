//! Desktop actions shared by Enter and Analysis.
use std::io;
use std::process::Command;

/// Play the desktop alert. The user controls volume and mute.
pub fn beep() -> io::Result<()> {
	#[cfg(target_os = "windows")]
	{
		#[link(name = "user32")]
		// SAFETY: the signature is user32.dll's.
		unsafe extern "system" {
			fn MessageBeep(kind: u32) -> i32;
		}
		// SAFETY: MessageBeep takes a plain number and keeps nothing.
		return if unsafe { MessageBeep(0) } != 0 {
			Ok(())
		} else {
			Err(io::Error::last_os_error())
		};
	}
	#[cfg(not(target_os = "windows"))]
	{
		#[cfg(target_os = "macos")]
		let status = Command::new("afplay").arg("/System/Library/Sounds/Ping.aiff").status()?;
		#[cfg(not(target_os = "macos"))]
		let status =
			Command::new("canberra-gtk-play").args(["-i", "bell"]).status().or_else(
				|_| {
					Command::new("paplay").arg("/usr/share/sounds/freedesktop/stereo/bell.oga").status()
				},
			)?;
		if status.success() {
			Ok(())
		} else {
			Err(io::Error::other("Desktop alert sound unavailable"))
		}
	}
}

/// Open the current output (as a web page) or a named report in the default
/// browser. The user prints with the browser's Print (Ctrl+P); Epi Info 7
/// prints directly on Windows, while here every system uses the browser.
pub fn print_report(file: Option<&std::path::Path>, text: &str) -> io::Result<()> {
	let windows = cfg!(target_os = "windows");
	let path = match file {
		Some(path) => {
			if !path.is_file() {
				return Err(io::Error::new(
					io::ErrorKind::NotFound,
					path.display().to_string(),
				));
			}
			path.to_path_buf()
		}
		None => {
			let dir = epi_data::pages::folder();
			std::fs::create_dir_all(&dir)?;
			let page = dir.join("epiinfo-output.html");
			std::fs::write(&page, output_page(text))?;
			page
		}
	};
	Command::new(opener(windows))
		.arg(desktop_path(&path, windows)?)
		.spawn()
		.map(|_| ())
		.map_err(|err| {
			io::Error::new(
				err.kind(),
				format!("Could not open {} in your browser: {err}", path.display()),
			)
		})
}

/// The current output wrapped as a standalone page, like the Analysis window's
/// web page report.
fn output_page(text: &str) -> String {
	let esc = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
	format!(
		"<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Analysis output</title>\n<style>\nbody {{ background:#fcfcfb; color:#0b0b0b; font-family: 'Noto Sans', sans-serif; max-width: 980px; margin: 24px auto; padding: 0 16px; }}\nh1 {{ font-family: 'Noto Sans', sans-serif; font-weight:600; font-size: 22px; }}\npre {{ font-size: 13px; line-height: 1.35; overflow-x: auto; }}\n</style></head><body>\n<h1>Analysis output</h1>\n<pre>{esc}</pre>\n</body></html>\n"
	)
}

/// What kind of thing EXECUTE should open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
	/// A web or mail address: the platform opener shows it.
	Url,
	/// A file shown by the platform opener.
	Document,
	/// A program run directly (or through `cmd /C` on Windows for .bat/.cmd).
	Program,
}

/// Decide what kind of EXECUTE target `word` is.
///
/// `is_file` reports whether the resolved name exists as a file, and
/// `executable` whether this platform marks it runnable (the executable bit
/// on Unix). On Windows, `.exe`, `.bat` and `.cmd` names are programs even
/// though `.bat` and `.cmd` are scripts, matching CDC's Enter rule.
pub fn target_kind(word: &str, is_file: bool, executable: bool, windows: bool) -> TargetKind {
	let lower = word.trim().trim_matches(|c| c == '"' || c == '\'').to_ascii_lowercase();
	if lower.starts_with("http://")
		|| lower.starts_with("https://")
		|| lower.starts_with("mailto:")
	{
		return TargetKind::Url;
	}
	if !is_file {
		return TargetKind::Program;
	}
	if windows {
		let ext = std::path::Path::new(&lower).extension().and_then(|s| s.to_str());
		return if matches!(ext, Some(e) if e.eq_ignore_ascii_case("exe") || e.eq_ignore_ascii_case("bat") || e.eq_ignore_ascii_case("cmd"))
		{
			TargetKind::Program
		} else {
			TargetKind::Document
		};
	}
	if executable {
		TargetKind::Program
	} else {
		TargetKind::Document
	}
}

/// Whether the resolved file is runnable on this platform. Windows is handled
/// by `target_kind`; here only the Unix executable bit needs checking.
fn is_executable_file(file: &std::path::Path) -> io::Result<bool> {
	if !file.is_file() {
		return Ok(false);
	}
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		Ok(file.metadata()?.permissions().mode() & 0o111 != 0)
	}
	#[cfg(not(unix))]
	{
		Ok(false)
	}
}

fn opener(windows: bool) -> &'static str {
	if cfg!(target_os = "macos") {
		"open"
	} else if windows {
		"explorer"
	} else {
		"xdg-open"
	}
}

/// Windows programs want `\` in a path; some refuse `/`.
fn windows_slashes(path: &str) -> String {
	path.replace('/', "\\")
}

/// The full path to hand to another program, which may not start in our
/// folder. `windows` is passed in so that every system can test both.
fn desktop_path(path: &std::path::Path, windows: bool) -> io::Result<std::path::PathBuf> {
	if !windows {
		return Ok(path.to_path_buf());
	}
	let absolute = std::path::absolute(path)?;
	// Preserve Windows paths containing non-Unicode names.
	Ok(match absolute.to_str() {
		Some(path) if path.contains('/') => windows_slashes(path).into(),
		_ => absolute,
	})
}

fn is_batch(word: &str) -> bool {
	std::path::Path::new(word).extension().and_then(|s| s.to_str()).is_some_and(|ext| {
		ext.eq_ignore_ascii_case("bat") || ext.eq_ignore_ascii_case("cmd")
	})
}

#[derive(Clone, Debug, PartialEq)]
pub struct Launch {
	pub targets: Vec<Vec<String>>,
	pub wait: bool,
}

/// A word in quotes, with its odd signs made visible. A Windows path keeps its
/// single backslashes.
fn shown(word: &String) -> String {
	format!("{word:?}").replace("\\\\", "\\")
}

impl Launch {
	pub fn description(&self) -> String {
		self.targets
			.iter()
			.map(|words| words.iter().map(shown).collect::<Vec<_>>().join(" "))
			.collect::<Vec<_>>()
			.join(" or ")
	}

	/// Start the first target that is found: a web or mail address and a document
	/// open in the computer's own program for them, a program runs with its
	/// arguments. The next target is tried only when one does not exist.
	pub fn spawn(&self, base: &std::path::Path) -> io::Result<std::process::Child> {
		let mut missing = None;
		for words in &self.targets {
			let (first, args) = words.split_first().ok_or_else(|| {
				io::Error::other("EXECUTE needs a file or program")
			})?;
			let windows = cfg!(target_os = "windows");
			let file = epi_data::resolve(base, first);
			let kind = target_kind(
				first,
				file.is_file(),
				is_executable_file(&file)?,
				windows,
			);
			let kind = if kind == TargetKind::Program && file.is_dir() {
				TargetKind::Document
			} else {
				kind
			};
			let mut command =
				match kind {
					TargetKind::Url => {
						if !args.is_empty() {
							return Err(io::Error::other(
							"A web or mail address takes no program arguments",
						));
						}
						let mut c = Command::new(opener(windows));
						c.arg(first);
						c
					}
					TargetKind::Document => {
						if !args.is_empty() {
							return Err(io::Error::other("A document takes no program arguments"));
						}
						let mut c = Command::new(opener(windows));
						c.arg(if windows {
							desktop_path(&file, windows)?
						} else {
							file.canonicalize()?
						});
						c
					}
					TargetKind::Program => {
						if file.is_file() && windows && is_batch(first) {
							let mut c = Command::new("cmd");
							c.arg("/C").arg(file.canonicalize()?);
							c
						} else if file.is_file() {
							Command::new(file.canonicalize()?)
						} else {
							Command::new(first)
						}
					}
				};
			match command.args(args).current_dir(base).spawn() {
				Ok(child) => return Ok(child),
				Err(err) if err.kind() == io::ErrorKind::NotFound => {
					missing = Some(err)
				}
				Err(err) => return Err(err),
			}
		}
		Err(missing.unwrap_or_else(|| io::Error::other("No program found")))
	}

	pub fn run(&self, base: &std::path::Path) -> io::Result<()> {
		let mut child = self.spawn(base)?;
		if self.wait {
			let status = child.wait()?;
			if !status.success() {
				return Err(io::Error::other(format!(
					"Program exited with {status}"
				)));
			}
		} else {
			std::thread::spawn(move || {
				epi_data::files::report("wait for the program", child.wait());
			});
		}
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::{desktop_path, target_kind, windows_slashes, TargetKind};

	#[test]
	fn windows_local_paths_use_backslashes() {
		assert_eq!(
			windows_slashes("C:/Test folder/report.html"),
			r"C:\Test folder\report.html"
		);
		assert_eq!(windows_slashes("//server/share/folder"), r"\\server\share\folder");
		let path = std::path::Path::new("reports/latest.html");
		assert_eq!(desktop_path(path, false).unwrap(), path);
	}

	#[test]
	fn classify_urls() {
		for url in [
			"https://example.com",
			"http://example.com/report.pdf",
			"mailto:name@example.com",
			"HTTP://EXAMPLE.COM",
		] {
			assert_eq!(target_kind(url, false, false, false), TargetKind::Url, "{url}");
			assert_eq!(target_kind(url, false, false, true), TargetKind::Url, "{url}");
		}
	}

	#[test]
	fn classify_documents_and_programs() {
		assert_eq!(target_kind("report.pdf", true, false, false), TargetKind::Document);
		assert_eq!(target_kind("report.pdf", true, false, true), TargetKind::Document);
		// Windows rules: .exe, .bat and .cmd are programs, even as scripts.
		assert_eq!(target_kind("tool.exe", true, false, true), TargetKind::Program);
		assert_eq!(target_kind("run.bat", true, false, true), TargetKind::Program);
		assert_eq!(target_kind("run.cmd", true, false, true), TargetKind::Program);
		// Away from Windows a .bat is just a document unless the executable bit is set.
		assert_eq!(target_kind("run.bat", true, false, false), TargetKind::Document);
		assert_eq!(target_kind("run.bat", true, true, false), TargetKind::Program);
		// An executable file runs directly; a name with no file is found on PATH.
		assert_eq!(target_kind("tool", true, true, false), TargetKind::Program);
		assert_eq!(target_kind("notepad", false, false, false), TargetKind::Program);
	}
}
