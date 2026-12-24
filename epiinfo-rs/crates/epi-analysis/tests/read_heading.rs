//! READ {file} HEADER=row, and what READ says when it is needed.

use epi_analysis::program::{parse, Session};

const REPORT: &str = "Clinic A,,\n1=yes 2=no,,\nIll,Type,Type\n1,7,34\n2,8,40\n1,9,50\n";

fn session(text: &str) -> (tempfile::TempDir, Session) {
	let dir = tempfile::tempdir().unwrap();
	std::fs::write(dir.path().join("r.csv"), text).unwrap();
	let session = Session::new(dir.path().to_path_buf());
	(dir, session)
}

#[test]
fn header_starts_the_table_at_that_row() {
	let (_dir, mut s) = session(REPORT);
	s.run(&parse("READ {r.csv} HEADER=3\nMEANS Type_2").unwrap()).unwrap();
	assert_eq!(s.data.as_ref().unwrap().names(), ["Ill", "Type", "Type_2"]);
	assert!(s.output.contains("3 records, 3 variables"), "{}", s.output);
	assert!(s.output.contains("Headings from row 3; the rows above it are left out."));
	assert!(s.output.contains("The heading Type is used 2 times; after the first: Type_2."));
	assert!(s.output.contains("41.3333"), "{}", s.output);
}

/// READ alone leaves nothing out: it only says what it noticed.
#[test]
fn plain_read_suggests_the_row_and_keeps_every_row() {
	let (_dir, mut s) = session(REPORT);
	s.run(&parse("READ {r.csv}").unwrap()).unwrap();
	assert_eq!(s.data.as_ref().unwrap().rows(), 5);
	assert!(s.output.contains("Row 3 looks like the headings (Ill, Type, Type). To start there, add HEADER=3 to the READ line."), "{}", s.output);

	let (_dir, mut s) = session("Clinic A\nIll,Age\n1,34\n");
	let e = s.run(&parse("READ {r.csv}").unwrap()).unwrap_err();
	assert!(e.message.contains("add HEADER=2"), "{}", e.message);

	let (_dir, mut s) = session("Ill,Age\n1,34\n");
	s.run(&parse("READ {r.csv}").unwrap()).unwrap();
	assert!(!s.output.contains("HEADER"), "{}", s.output);
}

/// SET PROCESS reads the file again, from the same row.
#[test]
fn reading_again_keeps_the_heading_row() {
	let (_dir, mut s) = session(REPORT);
	s.run(&parse("READ {r.csv} HEADER=3\nSET PROCESS=BOTH").unwrap()).unwrap();
	assert!(s.output.contains("READ again"), "{}", s.output);
	assert_eq!(s.data.as_ref().unwrap().names(), ["Ill", "Type", "Type_2"]);
}

#[test]
fn a_wrong_header_is_refused() {
	for bad in [
		"READ {r.csv} HEADER",
		"READ {r.csv} HEADER=0",
		"READ {r.csv} HEADER=2.5",
		"READ {r.csv} HEADER=x",
		"READ {r.csv} HEADER=3 FILL",
		"READ {a.csv} {b.csv} HEADER=3",
		"READ {clinic_*.csv} HEADER=3",
	] {
		assert!(parse(bad).is_err(), "{bad}");
	}
}

/// A total is pointed out, and stays: the person decides.
#[test]
fn plain_read_warns_of_a_total() {
	for (text, warning) in [
		(
			"ID,Village,Cases\n1,V1,2\n2,V2,3\n,Total,5\n",
			"Record 3 looks like a total (Total | 5).",
		),
		(
			"Village,Cases\nV1,2\nTotal:,2\nV2,3\n",
			"Record 2 looks like a total (Total: | 2).",
		),
		("ID,Village,Cases\n1,V1,2\n2,V2,3\n,,5\n", "Record 3 looks like a total (5)."),
	] {
		let (_dir, mut s) = session(text);
		s.run(&parse("READ {r.csv}").unwrap()).unwrap();
		assert!(s.output.contains(warning), "{}", s.output);
		assert_eq!(s.data.as_ref().unwrap().rows(), 3);
	}
	for text in [
		"ID,Village,Cases\n1,Total,2\n2,V2,3\n",   // a village
		"ID,Village,Cases\n1,V1,2\n2,V2,3\n,,4\n", // not the sum
		"ID,Village,Cases\n1,V1,2\n2,V2,3\n,V3,5\n",
		"ID,Village,Cases\n",
	] {
		let (_dir, mut s) = session(text);
		s.run(&parse("READ {r.csv}").unwrap()).unwrap();
		assert!(!s.output.contains("total"), "{}", s.output);
	}
	let many = format!("Village,Cases\nV1,2\n{}", "Total,2\n".repeat(5));
	let (_dir, mut s) = session(&many);
	s.run(&parse("READ {r.csv}").unwrap()).unwrap();
	assert_eq!(s.output.matches("looks like a total").count(), 3);
	assert!(s.output.contains("2 more records look like totals."), "{}", s.output);
}

const VILLAGES: &str = "Village list,\nCode,Covered\nA,Yes\nB,No\n";

fn with_villages(command: &str) -> Result<Session, String> {
	let (dir, mut s) = session("ID,Village\n1,A\n2,B\n3,A\n");
	std::fs::write(dir.path().join("v.csv"), VILLAGES).unwrap();
	s.run(&parse(&format!("READ {{r.csv}}\n{command}")).map_err(|e| e.message)?)
		.map_err(|e| e.message)?;
	Ok(s)
}

#[test]
fn relate_and_merge_take_the_heading_row() {
	for command in [
		"RELATE {v.csv} HEADER=2 Village::Code",
		"RELATE {v.csv} Village::Code ONCE HEADER=2",
	] {
		let s = with_villages(command).unwrap();
		assert!(s.output.contains("RELATE: 3 record(s) matched"), "{}", s.output);
		assert!(s.output.contains("Headings from row 2"), "{}", s.output);
		assert_eq!(s.data.as_ref().unwrap().names().last().unwrap(), &"Covered");
	}
	let s = with_villages("MERGE {v.csv} HEADER=2 Village::Code UPDATE").unwrap();
	assert!(s.output.contains("Headings from row 2"), "{}", s.output);
}

#[test]
fn relate_without_it_names_the_likely_row() {
	let error = with_villages("RELATE {v.csv} Village::Code").err().unwrap();
	assert!(error.contains("add HEADER=2 to the RELATE line"), "{error}");
	let error = with_villages("RELATE Villages HEADER=2 Village::Code").err().unwrap();
	assert!(error.contains("file in braces"), "{error}");
	// a key called Header is still a key
	assert!(parse("RELATE {v.csv} Header::Header").is_ok());
}
