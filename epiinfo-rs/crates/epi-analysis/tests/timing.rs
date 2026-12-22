use epi_analysis::program::{parse, Asker, Progress, Session};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

#[test]
fn timing_follows_set_and_defaults_to_off() {
	let mut session = Session::default();
	let program = parse(
		"TYPEOUT \"before\"\nSET TIMING = ON\nTYPEOUT \"timed\"\nSET TIMING = OFF\nTYPEOUT \"after\"",
	)
	.unwrap();
	session.run(&program).unwrap();
	let lines: Vec<_> = session.output.lines().collect();
	let timed = lines
		.iter()
		.filter(|line| {
			line.strip_prefix("  (")
				.and_then(|line| line.strip_suffix(" s)"))
				.and_then(|time| time.split_once('.'))
				.is_some_and(|(seconds, fraction)| {
					!seconds.is_empty()
						&& seconds.bytes().all(|b| b.is_ascii_digit())
						&& matches!(fraction.len(), 1 | 2) && fraction
						.bytes()
						.all(|b| b.is_ascii_digit())
				})
		})
		.count();
	assert_eq!(timed, 2, "{}", session.output);
	assert!(parse("SET TIMING = MAYBE").is_err());
}

#[test]
fn stop_before_the_first_command() {
	let progress = Arc::new(Progress::default());
	progress.stop.store(true, Relaxed);
	let mut session = Session::default();
	session.set_progress(progress.clone());
	let program = parse("TYPEOUT \"skipped\"").unwrap();
	assert!(session.run(&program).unwrap_err().is_stopped());
	assert!(session.output.is_empty());
	assert_eq!(progress.completed.load(Relaxed), 0);
	assert_eq!(progress.total.load(Relaxed), 1);
}

#[test]
fn stop_after_the_current_command() {
	let progress = Arc::new(Progress::default());
	let mut session = Session::default();
	session.set_progress(progress.clone());
	let worker = progress.clone();
	session.asker = Some(Asker(Box::new(move |_| {
		assert_eq!(worker.current(), Some(("DIALOG", 1, 1)));
		worker.stop.store(true, Relaxed);
		Some("answer".into())
	})));
	let program = parse("DIALOG \"Question\" ANSWER TEXTINPUT\nTYPEOUT \"skipped\"").unwrap();
	assert!(session.run(&program).unwrap_err().is_stopped());
	assert_eq!(progress.completed.load(Relaxed), 1);
	assert_eq!(progress.total.load(Relaxed), 2);
	assert!(!session.output.contains("skipped"));
}

/// REGRESS with one numeric predictor on many records: Stop interrupts it.
#[test]
fn stop_interrupts_a_one_predictor_regress() {
	let dir = std::env::temp_dir().join(format!("epi-stop-regress-{}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	let rows: String = (1..=20_000_u64).map(|i| format!("{i},{}\n", i * 7_919 % 91)).collect();
	std::fs::write(dir.join("d.csv"), format!("ID,Age\n{rows}")).unwrap();
	let progress = Arc::new(Progress::default());
	let mut session = Session::new(dir);
	session.set_progress(progress.clone());
	let watcher = progress.clone();
	let stopper = std::thread::spawn(move || {
		while watcher.current().is_none_or(|(name, ..)| name != "REGRESS") {
			std::thread::sleep(std::time::Duration::from_millis(5));
		}
		std::thread::sleep(std::time::Duration::from_millis(500));
		watcher.stop.store(true, Relaxed);
		std::time::Instant::now()
	});
	let result = session.run(&parse("READ {d.csv}\nREGRESS Age = ID").unwrap());
	let ended = std::time::Instant::now();
	let waited = ended.saturating_duration_since(stopper.join().unwrap());
	assert!(result.unwrap_err().is_stopped());
	assert!(waited.as_secs_f64() < 2.0, "stopped only after {waited:?}");
}
