//! Effect-size command output on complete and incomplete paired records.

use epi_analysis::program::{parse, Session};

fn run(name: &str, csv: &str, commands: &str) -> Session {
	let dir = std::env::temp_dir().join(format!("epi-effects-{}-{name}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(dir.join("data.csv"), csv).unwrap();
	let mut session = Session::new(dir);
	session.run(&parse(&format!("READ {{data.csv}}\n{commands}")).unwrap()).unwrap();
	session
}

#[test]
fn paired_ttest_reports_r_values() {
	let csv = "Pre,Post\n8,7\n10,11\n12,10\n9,10\n11,9\n14,13";
	let session = run("paired", csv, "TTEST Pre Post\n");
	for want in ["Paired T-test: Pre minus Post", "Complete pairs: 6", "Cohen's dz = 0.4880"] {
		assert!(session.output.contains(want), "missing {want:?} in\n{}", session.output);
	}
	let row = session
		.output
		.lines()
		.find(|line| line.trim_start().starts_with("0.6667"))
		.unwrap();
	assert!(row.contains("-0.7671") && row.contains("2.1005") && row.contains("1.1952"));
}

#[test]
fn means_and_tables_report_association_sizes() {
	let csv = "Value,Group,Exposure,Outcome\n1,A,Yes,Yes\n2,A,Yes,No\n4,A,No,Yes\n3,B,No,No\n5,B,Yes,Yes\n4,B,Yes,No\n6,B,No,No";
	let session = run("associations", csv, "MEANS Value Group\nTABLES Exposure Outcome\n");
	assert!(session.output.contains("Eta-squared (η²) ="), "{}", session.output);
	assert!(session.output.contains("Cramér's V ="), "{}", session.output);
}

#[test]
fn paired_ttest_leaves_out_incomplete_records() {
	let csv = "Pre,Post\n8,7\n10,11\n12,\n9,10\n11,9\n14,13";
	let session = run("missing", csv, "TTEST Pre Post\n");
	assert!(session.output.contains("Complete pairs: 5"), "{}", session.output);
	assert!(session.output.contains("(1 records with a missing value left out)"));
}
