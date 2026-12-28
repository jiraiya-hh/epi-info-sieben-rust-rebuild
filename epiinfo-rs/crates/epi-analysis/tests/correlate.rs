//! Values from R 4.5.2 cor.test on the complete rows of each pair.

use epi_analysis::program::{parse, Session};

fn run(name: &str, csv: &str, commands: &str) -> Session {
	let dir = std::env::temp_dir().join(format!("epi-correlate-{}-{name}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(dir.join("data.csv"), csv).unwrap();
	let mut s = Session::new(dir);
	s.run(&parse(&format!("READ {{data.csv}}\n{commands}\n")).unwrap()).unwrap();
	s
}

#[test]
fn selected_pair_and_plot() {
	let s = run("two", "A,B\n1,3\n2,1\n3,4\n4,2\n5,5\n6,0", "SELECT A < 6\nCORRELATE A B");
	let text = s.output.split_whitespace().collect::<Vec<_>>().join(" ");
	assert!(text.contains("A / B 5 0.5000 -0.6840 0.9592 0.3910 0.5000 0.4500"), "{text}");
	assert_eq!(s.graphs.len(), 1);
	assert_eq!(s.graphs[0].x_title, "A");
}

#[test]
fn missing_and_ties() {
	let s = run("three", "A,B,C\n1,3,3\n2,1,\n3,4,1\n4,2,\n5,2,2", "CORRELATE A B C");
	let text = s.output.split_whitespace().collect::<Vec<_>>().join(" ");
	assert!(text.contains("A / B 5 -0.1387 -0.9096 0.8473 0.8240 -0.1539 0.8048"), "{text}");
	assert!(text.contains("A / C 3 -0.5000 0.6667 -0.5000 1.000"));
	assert!(text.contains("B / C 3"));
	assert!(text.contains("3 pairs:"));
	assert!(text.contains("Each pair uses"));
	assert!(s.graphs.is_empty());
}

#[test]
fn unavailable_pairs_do_not_stop_the_table() {
	let s = run("constant", "A,B,C,D\n4,1,3,1\n4,2,2,\n4,3,1,", "CORRELATE A B C D");
	assert!(s.output.contains("does not vary"));
	assert!(s.output.contains("Fewer than 3 records"));
	assert!(s.output.contains("-1.0000"));
}

#[test]
fn rejects_options_duplicates_and_non_numbers() {
	for cmd in ["CORRELATE A", "CORRELATE A a", "CORRELATE A B WEIGHT=W"] {
		assert!(parse(cmd).is_err());
	}
	let mut s = run("types", "NumberA,Flag,Word\n1,Yes,blue\n2,No,green\n3,No,blue", "");
	for name in ["Flag", "Word"] {
		let cmd = parse(&format!("CORRELATE NumberA {name}\n")).unwrap();
		let e = s.run(&cmd).unwrap_err().to_string();
		assert!(e.contains(name) && e.contains("MEANS") && e.contains("TABLES"), "{e}");
	}
}
