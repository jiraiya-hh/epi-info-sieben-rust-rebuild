use std::path::Path;
use std::process::Command;

#[test]
fn tables_and_a_program_with_text_answers_agree() {
	let run = |args: &[&str]| {
		let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../../crates/epi-analysis/tests/fixtures");
		let out = Command::new(env!("CARGO_BIN_EXE_epi"))
			.current_dir(fixtures)
			.args(args)
			.output()
			.unwrap();
		assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
		String::from_utf8(out.stdout).unwrap()
	};
	let table = run(&["tables", "yes_no.csv", "Ate", "Ill"]);
	let program = run(&["run", "yes_no.pgm"]);
	assert!(program.contains(table.trim()), "{program}");
}
