//! SUMMARIZE, MERGE and RELATE in programs, on small files checked by hand.

use std::path::PathBuf;

fn run(src: &str) -> Result<(String, epi_data::Dataset), String> {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let mut s = epi_analysis::program::Session::new(dir);
	let p = epi_analysis::program::parse(src).map_err(|e| e.to_string())?;
	s.run(&p).map_err(|e| e.to_string())?;
	Ok((s.output, s.data.unwrap_or_default()))
}

fn num(d: &epi_data::Dataset, col: &str) -> Vec<Option<f64>> {
	match &d.column(col).unwrap().data {
		epi_data::ColumnData::Number(v) => v.clone(),
		other => panic!("{col} is {other:?}"),
	}
}

#[test]
fn summarize_by_village() {
	let (out, d) = run("READ {cases.csv}\nSUMMARIZE Cases::COUNT(), Ill::SUM(ILL), MeanAge::AVG(AGE), Oldest::MAX(AGE), SD::STDEV(AGE), First::MIN(ONSET) TO ByVillage STRATAVAR=VILLAGE\nREAD ByVillage\n").unwrap();
	assert!(out.contains("2 row(s) to ByVillage"), "{out}");
	assert_eq!(d.column("VILLAGE").unwrap().data.display(0).as_deref(), Some("Demoso"));
	assert_eq!(num(&d, "Cases"), [Some(1.0), Some(3.0)]);
	assert_eq!(num(&d, "Ill"), [Some(0.0), Some(2.0)]);
	assert_eq!(num(&d, "MeanAge"), [Some(8.0), Some((34.0 + 61.0 + 19.0) / 3.0)]);
	assert_eq!(num(&d, "Oldest"), [Some(8.0), Some(61.0)]);
	let m = (34.0 + 61.0 + 19.0) / 3.0;
	let sd =
		(((34.0 - m) * (34.0_f64 - m) + (61.0 - m) * (61.0 - m) + (19.0 - m) * (19.0 - m))
			/ 2.0)
		.sqrt();
	assert!((num(&d, "SD")[1].unwrap() - sd).abs() < 1e-12);
	assert_eq!(num(&d, "SD")[0], None); // one record: no SD
				     // MIN of a date stays a date; Demoso has no onset
	assert_eq!(d.column("First").unwrap().data.display(1).as_deref(), Some("2026-11-20"));
	assert!(d.column("First").unwrap().data.is_missing(0));
	// no strata: one row; an unknown function is explained
	let (_, d) = run("READ {cases.csv}\nSUMMARIZE N::COUNT() TO All\nREAD All\n").unwrap();
	assert_eq!(num(&d, "N"), [Some(4.0)]);
	assert!(run("READ {cases.csv}\nSUMMARIZE X::MEDIAN(AGE) TO T\n")
		.unwrap_err()
		.contains("not a SUMMARIZE function"));
	assert!(run("READ Nowhere\n").unwrap_err().contains("no table called"));
}

#[test]
fn merge_update_append_both() {
	// both (default): case 2's age updated, PHONE added, case 5 added
	let (out, d) = run("READ {cases.csv}\nMERGE {update.csv} ID::ID\n").unwrap();
	assert!(out.contains("1 record(s) updated, 1 added; now 5 records"), "{out}");
	assert!(
		out.lines().any(|line| line.trim()
			== "The file itself is not changed; use WRITE to keep the result."),
		"{out}"
	);
	assert_eq!(num(&d, "AGE"), [Some(34.0), Some(9.0), Some(61.0), Some(19.0), Some(27.0)]);
	assert_eq!(d.column("PHONE").unwrap().data.display(1).as_deref(), Some("0911")); // leading zero kept
	assert_eq!(d.column("ID").unwrap().data.display(4).as_deref(), Some("5"));
	assert!(d.column("NAME").unwrap().data.is_missing(4));
	// UPDATE only, APPEND only
	let (_, d) = run("READ {cases.csv}\nMERGE {update.csv} ID::ID UPDATE\n").unwrap();
	assert_eq!(d.rows(), 4);
	assert_eq!(num(&d, "AGE")[1], Some(9.0));
	let (_, d) = run("READ {cases.csv}\nMERGE {update.csv} ID::ID APPEND\n").unwrap();
	assert_eq!(d.rows(), 5);
	assert_eq!(num(&d, "AGE")[1], Some(8.0));
}

#[test]
fn relate_all_and_matching() {
	// case 1 has two results (repeats), 3 one, 2 and 4 none (kept with ALL)
	let (out, d) = run("READ {cases.csv}\nRELATE {lab.csv} ID::CASEID\n").unwrap();
	assert!(
		out.contains("2 record(s) matched, 2 without a match (kept); now 5 records"),
		"{out}"
	);
	let res: Vec<Option<String>> =
		(0..d.rows()).map(|i| d.column("RESULT").unwrap().data.display(i)).collect();
	assert_eq!(
		res,
		[
			Some("Positive".into()),
			Some("Negative".into()),
			None,
			Some("Positive".into()),
			None
		]
	);
	// AGE is in both: the lab's becomes lab.AGE
	assert!(d.column("lab.AGE").is_some() && d.column("AGE").is_some());
	let (_, d) = run("READ {cases.csv}\nRELATE {lab.csv} ID::CASEID MATCHING\nFREQ RESULT\n")
		.unwrap();
	assert_eq!(d.rows(), 3);
	assert!(run("READ {cases.csv}\nRELATE {lab.csv} ID\n")
		.unwrap_err()
		.contains("expected ':'"));
}

/// A household survey made in Enter: Members is a related form of
/// Household, so `RELATE Members` needs no keys.
#[test]
fn relate_a_related_form() {
	use epi_data::project::{FieldDef, FieldType, FieldValue, Project};
	let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("relate-forms");
	std::fs::create_dir_all(&dir).unwrap();
	let path = dir.join("household.db");
	let _ = std::fs::remove_file(&path);
	let mut p = Project::create(&path, "Survey").unwrap();
	let h = p.add_form("Household").unwrap();
	let m = p.add_form("Members").unwrap();
	p.add_field(
		"Household",
		h.pages[0].page_id,
		&FieldDef::new("Village", "Village", FieldType::Text),
	)
	.unwrap();
	p.add_field("Members", m.pages[0].page_id, &FieldDef::new("Age", "Age", FieldType::Number))
		.unwrap();
	let mut b = FieldDef::new("People", "Members", FieldType::Related);
	b.related = Some("Members".into());
	p.add_field("Household", h.pages[0].page_id, &b).unwrap();
	let (h, m) = (p.form("Household").unwrap(), p.form("Members").unwrap());
	let a = p.save(&h, None, &[("Village".into(), FieldValue::Text("Loikaw".into()))]).unwrap();
	let c = p.save(&h, None, &[("Village".into(), FieldValue::Text("Demoso".into()))]).unwrap();
	for (age, parent) in [(30.0, &a), (4.0, &a), (61.0, &c)] {
		let id = p.save(&m, None, &[("Age".into(), FieldValue::Number(age))]).unwrap();
		p.set_parent(&m, &id, parent).unwrap();
	}
	drop(p);
	let (out, d) =
		run(&format!("READ {{{}}}:Household\nRELATE Members\n", path.display())).unwrap();
	assert!(out.contains("2 record(s) matched") && out.contains("now 3 records"), "{out}");
	assert_eq!(d.rows(), 3);
	let village: Vec<_> =
		(0..3).map(|i| d.column("Village").unwrap().data.display(i).unwrap()).collect();
	assert_eq!(village.iter().filter(|v| *v == "Loikaw").count(), 2);
}

#[test]
fn reshape_round_trip_keeps_missing_values() {
	use epi_data::{Column, ColumnData, Dataset};
	let original = Dataset {
		columns: vec![
			Column::new("PatientID", ColumnData::Number(vec![Some(1.0), Some(2.0)])),
			Column::new("Temp_D0", ColumnData::Number(vec![Some(37.0), None])),
			Column::new("Temp_D3", ColumnData::Number(vec![Some(38.0), Some(39.0)])),
		],
	};
	let mut s = epi_analysis::program::Session::new(std::env::temp_dir());
	s.data = Some(original.clone());
	let long = "RESHAPE LONG Temp_D0 Temp_D3 TO Day Temp ID=PatientID";
	s.run(&epi_analysis::program::parse(long).unwrap()).unwrap();
	let data = s.data.as_ref().unwrap();
	assert_eq!(data.names(), ["PatientID", "Day", "Temp"]);
	assert_eq!(data.column("Day").unwrap().data.display(2).as_deref(), Some("Temp_D0"));
	assert_eq!(num(data, "Temp"), [Some(37.0), Some(38.0), None, Some(39.0)]);

	let wide = "RESHAPE WIDE Temp BY Day ID=PatientID";
	s.run(&epi_analysis::program::parse(wide).unwrap()).unwrap();
	let data = s.data.as_ref().unwrap();
	assert_eq!(data.names(), original.names());
	for name in original.names() {
		assert_eq!(num(data, name), num(&original, name));
	}
}

#[test]
fn reshape_wide_names_columns_and_reports_dropped_variables() {
	let (out, d) = run("READ {cases.csv}\nRESHAPE WIDE Age BY Village ID=ID").unwrap();
	assert!(out.contains("Dropped variables: "));
	assert!(d.column("Age_Demoso").is_some());
	assert!(d.column("NAME").is_none());
	assert_eq!(d.rows(), 4);
	assert_eq!(num(&d, "Age_Loikaw").iter().flatten().count(), 3);
}

#[test]
fn reshape_reports_type_conflict_and_first_duplicate() {
	let mixed = run("READ {cases.csv}\nRESHAPE LONG Age Name TO Day Temp ID=ID").unwrap_err();
	assert!(mixed.contains("mixed types"), "{mixed}");
	let duplicate = run("READ {cases.csv}\nRESHAPE WIDE Age BY ILL ID=Village").unwrap_err();
	assert!(duplicate.contains("duplicate VILLAGE=Loikaw, ILL="), "{duplicate}");
}

#[test]
fn reshape_rejects_bad_syntax() {
	for src in [
		"RESHAPE",
		"RESHAPE LONG TO Day Temp ID=ID",
		"RESHAPE LONG Temp_D0 TO Day Temp",
		"RESHAPE WIDE Temp Day ID=ID",
		"RESHAPE WIDE Temp BY Day ID=ID extra",
	] {
		assert!(epi_analysis::program::parse(src).is_err(), "{src}");
	}
}

/// Records left out by DELETE or SELECT stay out after RELATE and MERGE.
#[test]
fn deleted_and_unselected_records_stay_out() {
	let dir = tempfile::tempdir().unwrap();
	let put = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
	put("p.csv", "ID,Village,Age\n1,A,10\n2,B,20\n3,A,30\nTotal,3,\n");
	put("v.csv", "Name,Zone\nA,North\nA,South\nB,North\n");
	put("new.csv", "ID,Village,Age\n1,A,11\n5,B,50\n6,A,5\n");
	let run = |commands: &str| {
		let mut s = epi_analysis::program::Session::new(dir.path());
		let text = format!("READ {{p.csv}}\n{commands}");
		s.run(&epi_analysis::program::parse(&text).unwrap()).unwrap();
		let ids = s.data.as_ref().unwrap().column("ID").unwrap().data.clone();
		let used: Vec<String> = s
			.selection()
			.iter()
			.enumerate()
			.filter(|(_, now)| **now)
			.map(|(i, _)| ids.display(i).unwrap())
			.collect();
		(used.join(" "), s.output.clone())
	};
	let (ids, out) = run("DELETE ID = \"Total\"\nRELATE {v.csv} Village::Name ONCE");
	assert_eq!(ids, "1 2 3");
	assert!(
		out.contains("3 record(s) matched, 0 without a match (kept); now 3 records"),
		"{out}"
	);
	assert_eq!(run("DELETE ID = \"Total\"\nRELATE {v.csv} Village::Name").0, "1 1 2 3 3");
	assert_eq!(run("SELECT Age > 15\nRELATE {v.csv} Village::Name ONCE").0, "2 3");
	// all can come back
	let back = "SELECT Age > 15\nRELATE {v.csv} Village::Name ONCE\nSELECT";
	assert_eq!(run(back).0, "1 2 3 Total");
	let (ids, out) = run("DELETE ID = \"Total\"\nMERGE {new.csv} ID::ID");
	assert_eq!(ids, "1 2 3 5 6");
	assert!(out.contains("now 5 records"), "{out}");
	// an added record must meet the condition too
	assert_eq!(run("SELECT Age > 15\nMERGE {new.csv} ID::ID").0, "2 3 5");
}

#[test]
fn sort_stays_after_relate() {
	let dir = tempfile::tempdir().unwrap();
	std::fs::write(dir.path().join("p.csv"), "ID,Village\n1,A\n2,B\n3,A\n").unwrap();
	std::fs::write(dir.path().join("v.csv"), "Name,Zone\nA,North\nB,South\n").unwrap();
	let mut s = epi_analysis::program::Session::new(dir.path());
	let text = "READ {p.csv}\nSORT ID DESCENDING\nRELATE {v.csv} Village::Name\nLIST ID Zone";
	s.run(&epi_analysis::program::parse(text).unwrap()).unwrap();
	let lines: Vec<_> = s.output.lines().filter(|l| !l.trim().is_empty()).collect();
	let ids: Vec<_> =
		lines[lines.len() - 3..].iter().map(|l| l.split_whitespace().next()).collect();
	assert_eq!(ids, [Some("3"), Some("2"), Some("1")], "{}", s.output);
}
