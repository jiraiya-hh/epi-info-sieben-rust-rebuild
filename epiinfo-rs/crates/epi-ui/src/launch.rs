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

/// Launch a tool for a shared project. Supply the current password through
/// the child's environment so the address can stay free of credentials.
pub fn launch_postgres(
	exe: &str,
	mac_app: &str,
	args: &[String],
	password: Option<&str>,
) -> Result<(), String> {
	launch_with_password(exe, mac_app, args, password).map(|_| ())
}

/// As [`launch`], keeping the started process when there is one (not when
/// macOS `open` starts it), so the caller can tell whether it still runs.
pub fn launch_child(
	exe: &str,
	mac_app: &str,
	args: &[String],
) -> Result<Option<std::process::Child>, String> {
	launch_with_password(exe, mac_app, args, None)
}

/// Set for a child whose standard input is the line [`to_front`] writes on.
pub(crate) const FRONT: &str = "EPI_INFO_FRONT";

/// Ask a tool started by [`launch_child`] to bring its window forward.
pub fn to_front(child: &mut std::process::Child) -> bool {
	use std::io::Write as _;
	child.stdin.as_mut().is_some_and(|pipe| pipe.write_all(b"front\n").is_ok())
}

/// Start another of our programs: the one beside this program, on a Mac also
/// the app beside this app, or else one on the PATH. The password goes through
/// a pipe, never on the command line where others could see it.
fn launch_with_password(
	exe: &str,
	mac_app: &str,
	args: &[String],
	password: Option<&str>,
) -> Result<Option<std::process::Child>, String> {
	let me = std::env::current_exe().map_err(|e| e.to_string())?;
	let here = me.parent().map(Path::to_path_buf).unwrap_or_default();
	let beside = here.join(format!("{exe}{}", std::env::consts::EXE_SUFFIX));
	if beside.is_file() {
		return spawn(
			std::process::Command::new(&beside).args(args),
			&beside.display().to_string(),
			password,
		);
	}
	if cfg!(target_os = "macos") {
		// Some.app/Contents/MacOS/exe → the folder holding the .apps
		if let Some(folder) = here.ancestors().nth(3) {
			let app = folder.join(format!("{mac_app}.app"));
			if app.is_dir() {
				if password.is_some() {
					let binary = app.join("Contents/MacOS").join(exe);
					return spawn(
						std::process::Command::new(binary).args(args),
						mac_app,
						password,
					);
				}
				return spawn(
					std::process::Command::new("open")
						.arg("-n")
						.arg("-a")
						.arg(&app)
						.arg("--args")
						.args(args),
					mac_app,
					None,
				);
			}
		}
	}
	spawn(std::process::Command::new(exe).args(args), exe, password)
}

fn spawn(
	cmd: &mut std::process::Command,
	name: &str,
	password: Option<&str>,
) -> Result<Option<std::process::Child>, String> {
	if let Some(password) = password {
		cmd.env("PGPASSWORD", password);
	}
	cmd.env(FRONT, "1").stdin(std::process::Stdio::piped());
	cmd.spawn().map(Some).map_err(|e| {
		format!("Could not start {name}: {e}. Is it in the same folder as this program?")
	})
}
