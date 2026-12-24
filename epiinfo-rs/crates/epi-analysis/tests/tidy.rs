//! CLEANDATE, CLEANTEXT and RELATE ... ONCE FOUND= on a made-up line list.

use epi_analysis::program::{parse, Session};

const PATIENTS: &str = "ID,Village,Sex,Onset,Seen\n\
	1,North Hill,F,45545,2024-09-10\n\
	2, north  hill ,FEM,12/09/2024,2024-09-12\n\
	3,East,M,0,2024-09-12\n\
	4,Eest,f,Not known,2024-09-12\n\
	5,East,Male,25/08/2024,2024-09-12\n\
	6,East,F,09/12/2024,2024-09-14\n\
	7,West,,2024-09-15,2024-09-14\n\
	8,East,M,,2024-09-14\n";

/// One row per hamlet: a village is there more than once.
const VILLAGES: &str = "Name,District,Hamlet\n\
	NORTH HILL,A,One\nNORTH HILL,A,Two\nEast,B,Three\nSouth,B,Four\n";

fn run(commands: &str) -> Result<(Session, tempfile::TempDir), String> {
	let dir = tempfile::tempdir().unwrap();
	std::fs::write(dir.path().join("p.csv"), PATIENTS).unwrap();
	std::fs::write(dir.path().join("v.csv"), VILLAGES).unwrap();
	let mut s = Session::new(dir.path());
	let program = parse(&format!("READ {{p.csv}}\n{commands}")).map_err(|e| e.to_string())?;
	s.run(&program).map_err(|e| e.message)?;
	Ok((s, dir))
}

fn ok(commands: &str) -> Session {
	run(commands).unwrap().0
}

fn column(s: &Session, name: &str) -> Vec<String> {
	let c = s.data.as_ref().unwrap().column(name).unwrap_or_else(|| panic!("no {name}"));
	(0..c.data.len()).map(|i| c.data.display(i).unwrap_or_else(|| "-".into())).collect()
}

#[test]
fn cleandate_reads_excel_numbers_and_typed_dates() {
	let s = ok("CLEANDATE Onset TO OnsetDate");
	assert_eq!(
		column(&s, "OnsetDate"),
		[
			"2024-09-10",
			"2024-09-12",
			"-",
			"-",
			"2024-08-25",
			"2024-12-09",
			"2024-09-15",
			"-"
		]
	);
	assert_eq!(column(&s, "Onset")[0], "45545", "the old column stays");
	assert!(s.output.contains("Not read: Not known"), "{}", s.output);
	assert!(s.output.contains("read day first"), "{}", s.output);
	assert!(s.data.unwrap().column("OnsetDateCheck").is_none());
}

#[test]
fn cleandate_checks_against_a_later_date_and_swaps_only_when_asked() {
	let s = ok("CLEANDATE Onset TO OnsetDate BEFORE=Seen DAYS=14");
	assert_eq!(
		column(&s, "OnsetDateCheck"),
		[
			"OK",
			"OK",
			"No date",
			"No date",
			"Over 14 days before",
			"Day and month swapped?",
			"After Seen",
			"No date"
		]
	);
	assert_eq!(column(&s, "OnsetDate")[5], "2024-12-09", "asked about, not changed");
	let s = ok("CLEANDATE Onset TO OnsetDate BEFORE=Seen DAYS=14 SWAP");
	assert_eq!(column(&s, "OnsetDate")[5], "2024-09-12");
	assert_eq!(column(&s, "OnsetDateCheck")[5], "Day and month swapped");
	assert_eq!(column(&s, "OnsetDate")[6], "2024-09-15", "swapping would not help");
}

#[test]
fn cleandate_says_what_is_wrong() {
	for (command, said) in [
		("CLEANDATE Onset TO Seen", "already exists"),
		("CLEANDATE Onst TO D", "no variable called \"Onst\""),
		("CLEANDATE Onset TO D BEFORE=Village", "not a date yet"),
		("CLEANDATE Onset TO D DAYS=3", "need BEFORE="),
		("CLEANDATE Onset D", "needs TO"),
	] {
		let error = run(command).err().unwrap_or_else(|| panic!("{command} ran"));
		assert!(error.contains(said), "{command}: {error}");
	}
}

#[test]
fn cleantext_unites_spellings_and_only_suggests_look_alikes() {
	let s = ok("CLEANTEXT Village TO VillageClean");
	assert_eq!(column(&s, "VillageClean")[..4], ["North Hill", "North Hill", "East", "Eest"]);
	assert!(s.output.contains("not changed: Eest (1) / East"), "{}", s.output);
	let s = ok("CLEANTEXT Sex TO SexClean\n  \"Fem\" = \"F\"\n  \"male\" = \"M\"\n  \"X\" = (.)\nEND\nFREQ SexClean");
	assert_eq!(column(&s, "SexClean"), ["F", "F", "M", "F", "M", "F", "-", "M"]);
	assert!(s.output.contains("Not found in Sex: X"), "{}", s.output);
	assert!(run("CLEANTEXT ID TO X").err().unwrap().contains("is not text"));
	assert!(run("CLEANTEXT Sex TO X\n\"Fem\" = \"F\"\nFREQ Sex").is_err(), "END is missing");
}

#[test]
fn relate_once_keeps_one_record_for_each_patient() {
	let s = ok("RELATE {v.csv} Village::Name ONCE FOUND=Covered");
	assert_eq!(column(&s, "ID").len(), 8);
	assert_eq!(column(&s, "Covered"), ["Yes", "No", "Yes", "No", "Yes", "Yes", "No", "Yes"]);
	assert_eq!(column(&s, "District")[..3], ["A", "-", "B"]);
	assert!(s.output.contains("Left out, because they differ between those rows: Hamlet"));
	assert!(s.data.as_ref().unwrap().column("Hamlet").is_none(), "no hamlet is right");
	// after CLEANTEXT the second spelling matches too, and MATCHING keeps only these
	let s = ok("CLEANTEXT Village TO V\nRELATE {v.csv} V::Name ONCE MATCHING");
	assert_eq!(column(&s, "ID"), ["1", "2", "3", "5", "6", "8"]);
	// without ONCE the record repeats, as in Epi Info 7
	assert_eq!(column(&ok("RELATE {v.csv} Village::Name"), "ID").len(), 9);
	assert!(run("RELATE {v.csv} Village::Name FOUND=Sex").is_err());
}

#[test]
fn commands_in_small_letters_do_the_same() {
	let s = ok("keep ID Sex\ncleantext Sex to SexClean");
	assert_eq!(s.data.unwrap().names(), ["ID", "Sex", "SexClean"]);
}

/// Deleted and unselected records get their clean value, but no count.
#[test]
fn reports_count_only_the_records_in_use() {
	let rest = "CLEANDATE Onset TO D BEFORE=Seen DAYS=14\nCLEANTEXT Village TO V";
	let line = |s: &Session, label: &str| {
		let found = s.output.lines().find(|l| l.trim_start().starts_with(label));
		found.map(|l| l.split_whitespace().last().unwrap().to_string())
	};
	let all = ok(rest);
	assert_eq!(line(&all, "No date").as_deref(), Some("3"));
	assert_eq!(line(&all, "\"Eest\""), None);
	for leave_out in ["DELETE ID = 4 OR ID = 2", "SELECT ID <> 4 AND ID <> 2"] {
		let s = ok(&format!("{leave_out}\n{rest}"));
		assert_eq!(line(&s, "No date").as_deref(), Some("2"), "{}", s.output);
		assert_eq!(line(&s, "Typed date").as_deref(), Some("3"), "{}", s.output);
		assert_eq!(line(&s, "Could not read").as_deref(), Some("0"), "{}", s.output);
		assert!(s.output.contains("0 record(s) changed; 3 different"), "{}", s.output);
		assert_eq!(column(&s, "D")[1], "2024-09-12", "cleaned all the same");
		assert_eq!(column(&s, "V")[1], "North Hill");
	}
}

#[test]
fn cleandate_lists_the_records_to_check() {
	let s = ok("SORT ID DESCENDING\nCLEANDATE Onset TO D BEFORE=Seen DAYS=14");
	let list = s.output.split_once("Records to check").unwrap().1;
	let ids: Vec<_> = list.lines().filter_map(|l| l.split_whitespace().next()).collect();
	assert_eq!(ids[0], "ID", "{list}");
	assert_eq!(ids[ids.len() - 6..], ["7", "6", "5", "8", "4", "3"], "{list}");
	assert!(list.contains("09/12/2024"), "as written: {list}");
	let fine = ok("SELECT ID = 1\nCLEANDATE Onset TO D BEFORE=Seen DAYS=14");
	assert!(!fine.output.contains("Records to check"), "{}", fine.output);
}

#[test]
fn cleandate_reads_two_digit_years_only_when_told_the_first_year() {
	let read = |options: &str| {
		let dir = tempfile::tempdir().unwrap();
		let rows = "ID,Born\n1,09-28-93\n2,\"October 06, 1989\"\n3,07/16/1926\n4,03-05-26\n5,\n";
		std::fs::write(dir.path().join("b.csv"), rows).unwrap();
		let mut s = Session::new(dir.path());
		let program = format!("READ {{b.csv}}\nCLEANDATE Born TO DOB {options}");
		s.run(&parse(&program).unwrap()).unwrap();
		s
	};
	let s = read("");
	assert_eq!(column(&s, "DOB"), ["-", "1989-10-06", "1926-07-16", "-", "-"]);
	assert!(s.output.contains("2 of these have a two-digit year"), "{}", s.output);
	let s = read("FIRSTYEAR=1927");
	assert_eq!(
		column(&s, "DOB"),
		["1993-09-28", "1989-10-06", "1926-07-16", "2026-03-05", "-"]
	);
	assert!(s.output.contains("read as 1927 to 2026"), "{}", s.output);
	assert!(!s.output.contains("of these have"), "{}", s.output);
	assert!(parse("CLEANDATE Born TO DOB FIRSTYEAR=27").is_err());
}
