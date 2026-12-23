//! If a program stops on a bug, write what happened to a log in the
//! settings folder (`logs/<program>.log`), so it can be found and fixed.
//! Epi Info 7 keeps "Epi Info Logs" for the same reason. Nothing is sent
//! anywhere. What was being typed is kept separately (Enter's recovery
//! file), so no work is lost.

use std::io::Write;

thread_local! {
	static COMMAND: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
}

pub fn replace_command(name: &'static str) -> &'static str {
	COMMAND.replace(name)
}

/// Call first thing in main.
pub fn install(program: &'static str) {
	let before = std::panic::take_hook();
	std::panic::set_hook(Box::new(move |info| {
		let location = info.location().map(|loc| loc.to_string()).unwrap_or_default();
		epi_data::files::report("write the crash log", write(program, &location));
		before(info);
	}));
}

/// Where a program's log is.
pub fn log_file(program: &str) -> Option<std::path::PathBuf> {
	crate::settings::dir().map(|d| d.join("logs").join(format!("{program}.log")))
}

fn write(program: &str, what: &str) -> std::io::Result<()> {
	match log_file(program) {
		Some(path) => write_to(&path, program, what),
		None => Ok(()),
	}
}

fn write_to(path: &std::path::Path, program: &str, what: &str) -> std::io::Result<()> {
	if let Some(d) = path.parent() {
		std::fs::create_dir_all(d)?;
	}
	let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
	let trace = std::backtrace::Backtrace::force_capture();
	let entry = format!(
		"{} {} {}: {what}\nOS: {} {}\nCommand: {}\nBacktrace:\n{trace}\n",
		now_utc(),
		program,
		env!("CARGO_PKG_VERSION"),
		std::env::consts::OS,
		std::env::consts::ARCH,
		COMMAND.get()
	);
	f.write_all(entry.as_bytes())?;
	Ok(())
}

/// "2026-12-01 07:58:31 UTC", without a date library.
fn now_utc() -> String {
	let secs = std::time::SystemTime::now()
		.duration_since(std::time::UNIX_EPOCH)
		.map(|d| d.as_secs() as i64)
		.unwrap_or(0);
	let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
	// civil from days (Howard Hinnant's algorithm)
	let z = days + 719_468;
	let era = z.div_euclid(146_097);
	let doe = z - era * 146_097;
	let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
	let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
	let mp = (5 * doy + 2) / 153;
	let d = doy - (153 * mp + 2) / 5 + 1;
	let m = if mp < 10 { mp + 3 } else { mp - 9 };
	let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
	format!(
		"{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC",
		rest / 3600,
		rest % 3600 / 60,
		rest % 60
	)
}

#[cfg(test)]
mod tests {
	#[test]
	fn log_lines_are_added() {
		let dir = std::env::temp_dir().join(format!("epi-crash-{}", std::process::id()));
		let _ = std::fs::remove_dir_all(&dir);
		let f = dir.join("logs/enter.log");
		super::write_to(&f, "enter", "panicked at src/main.rs:1:1: boom").unwrap();
		super::write_to(&f, "enter", "second").unwrap();
		let text = std::fs::read_to_string(&f).unwrap();
		assert_eq!(text.matches("Backtrace:\n").count(), 2);
		assert!(text.contains(env!("CARGO_PKG_VERSION")));
		assert!(text.contains(&format!(
			"OS: {} {}",
			std::env::consts::OS,
			std::env::consts::ARCH
		)));
		assert!(text.contains(" enter ") && text.contains("boom"), "{text}");
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn date_is_plausible() {
		let t = super::now_utc();
		assert!(t.starts_with("20") && t.ends_with(" UTC") && t.len() == 23, "{t}");
	}
}
