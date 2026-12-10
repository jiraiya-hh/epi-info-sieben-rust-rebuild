//! Start another of the programs, beside this one: the start window's
//! buttons, and Enter's links to the Dashboard and maps (as Epi Info 7's
//! Enter toolbar opens them).

use std::path::Path;

/// Start a tool with these arguments. Looks beside this program first (the
/// Windows folder, ~/.local/bin, a .app's own folder), then beside this
/// .app on macOS (`mac_app`, e.g. "Epi Info Dashboard"), then the PATH.
pub fn launch(exe: &str, mac_app: &str, args: &[String]) -> Result<(), String> {
	launch_child(exe, mac_app, args).map(|_| ())
}

/// As [`launch`], keeping the started process when there is one (not when
/// macOS `open` starts it), so the caller can tell whether it still runs.
pub fn launch_child(
	exe: &str,
	mac_app: &str,
	args: &[String],
) -> Result<Option<std::process::Child>, String> {
	let me = std::env::current_exe().map_err(|e| e.to_string())?;
	let here = me.parent().map(Path::to_path_buf).unwrap_or_default();
	let beside = here.join(format!("{exe}{}", std::env::consts::EXE_SUFFIX));
	if beside.is_file() {
		return spawn(
			std::process::Command::new(&beside).args(args),
			&beside.display().to_string(),
		);
	}
	if cfg!(target_os = "macos") {
		// Some.app/Contents/MacOS/exe → the folder holding the .apps
		if let Some(folder) = here.ancestors().nth(3) {
			let app = folder.join(format!("{mac_app}.app"));
			if app.is_dir() {
				return spawn(
					std::process::Command::new("open")
						.arg("-n")
						.arg("-a")
						.arg(&app)
						.arg("--args")
						.args(args),
					mac_app,
				);
			}
		}
	}
	spawn(std::process::Command::new(exe).args(args), exe)
}

fn spawn(
	cmd: &mut std::process::Command,
	name: &str,
) -> Result<Option<std::process::Child>, String> {
	cmd.spawn().map(Some).map_err(|e| {
		format!("Could not start {name}: {e}. Is it in the same folder as this program?")
	})
}
