//! Starts a tool (Enter, Analysis, ...) from the start window or from another
//! tool. Each runs in its own process, so closing one leaves the others alone.

use std::path::Path;
use std::process::{Child, Command, Stdio};

/// Open a tool when the caller has no need to bring it forward later.
pub fn launch(tool: &str, args: &[String]) -> Result<(), String> {
	launch_child(tool, args).map(|_| ())
}

/// Supply the current password through the child's environment so the
/// address can stay free of credentials.
pub fn launch_postgres(tool: &str, args: &[String], password: Option<&str>) -> Result<(), String> {
	launch_with_password(tool, args, password).map(|_| ())
}

/// Keep the child so the start window can tell whether it still runs.
pub fn launch_child(tool: &str, args: &[String]) -> Result<Child, String> {
	launch_with_password(tool, args, None)
}

/// Set for a child whose standard input is the line [`to_front`] writes on.
pub(crate) const FRONT: &str = "EPI_INFO_FRONT";

/// Ask a tool started by [`launch_child`] to bring its window forward.
pub fn to_front(child: &mut Child) -> bool {
	use std::io::Write as _;
	child.stdin.as_mut().is_some_and(|pipe| pipe.write_all(b"front\n").is_ok())
}

/// Always run this program. A Windows folder may still have old tool executables.
fn launch_with_password(
	tool: &str,
	args: &[String],
	password: Option<&str>,
) -> Result<Child, String> {
	let me = std::env::current_exe().map_err(|e| e.to_string())?;
	// A bundle link in argv[0] would select the parent tool again.
	#[cfg(target_os = "macos")]
	let me = me.canonicalize().map_err(|e| e.to_string())?;
	command(&me, tool, args, password)
		.spawn()
		.map_err(|e| format!("Could not start {tool}: {e}"))
}

fn command(me: &Path, tool: &str, args: &[String], password: Option<&str>) -> Command {
	#[cfg(target_os = "linux")]
	let me = installed_path(me);
	let mut cmd = Command::new(me);
	cmd.arg(tool).args(args).env(FRONT, "1").stdin(Stdio::piped());
	if let Some(password) = password {
		cmd.env("PGPASSWORD", password);
	}
	cmd
}

/// After Update now, Linux marks the running copy as deleted. Start the
/// replacement at the original path, even if the folder is not UTF-8.
#[cfg(target_os = "linux")]
fn installed_path(path: &Path) -> &Path {
	use std::ffi::OsStr;
	use std::os::unix::ffi::OsStrExt;

	match path.as_os_str().as_bytes().strip_suffix(b" (deleted)") {
		Some(name) => Path::new(OsStr::from_bytes(name)),
		None => path,
	}
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn update_replaces_the_running_program() {
	let program = Path::new("/home/me (deleted)/bin/epi-info");
	assert_eq!(installed_path(program), program);
	assert_eq!(installed_path(Path::new("/home/me (deleted)/bin/epi-info (deleted)")), program);
}

#[test]
fn child_gets_the_tool_and_file_but_no_password_on_the_command_line() {
	use std::ffi::OsStr;

	let me = Path::new("EpiInfoSieben.exe");
	let args = ["--map".to_string(), "my project".to_string()];
	let cmd = command(me, "epi-dashboard", &args, Some("secret"));
	assert_eq!(cmd.get_program(), me);
	assert!(cmd.get_args().eq(["epi-dashboard", "--map", "my project"]));
	for (name, value) in [(FRONT, "1"), ("PGPASSWORD", "secret")] {
		assert!(cmd.get_envs().any(|(k, v)| k == name && v == Some(OsStr::new(value))));
	}
}
