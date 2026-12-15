//! REGRESS exposes the seeded Spearman bootstrap settings and interval.

use epi_analysis::program::{parse, Session};

#[test]
fn regress_reports_seeded_spearman_percentile_interval() {
	let dir = std::env::temp_dir().join(format!("epi-bootstrap-{}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(dir.join("data.csv"), "Y,X\n2,1\n1,2\n4,2\n3,4\n7,5\n6,8\n9,8\n8,10")
		.unwrap();
	let mut session = Session::new(dir);
	session.run(&parse("READ {data.csv}\nREGRESS Y = X\n").unwrap()).unwrap();
	for want in [
		"Spearman (ranks)",
		"Spearman bootstrap 95% percentile CI:",
		"2000 resamples, seed 20261215",
	] {
		assert!(session.output.contains(want), "missing {want:?} in\n{}", session.output);
	}
}
