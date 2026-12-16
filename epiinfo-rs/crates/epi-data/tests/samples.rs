//! Checks against Epi Info's own sample projects. They are not in the repo;
//! set EPI_SAMPLES to the folder holding them (e.g. the "Projects" folder of
//! an Epi Info 7 install) to run these, otherwise they are skipped.

use epi_data::sqlite::{list_forms, read_form};
use std::path::PathBuf;

fn samples() -> Option<PathBuf> {
	std::env::var_os("EPI_SAMPLES").map(PathBuf::from)
}

#[test]
fn beef_prevention_form_schema() {
	let Some(dir) = samples() else { return };
	let db = dir.join("BeefPrevention/BeefPrevention.db");
	assert_eq!(list_forms(&db).unwrap(), ["Investigation"]);
	let d = read_form(&db, "Investigation").unwrap();
	assert_eq!(d.rows(), 0); // the sample ships the questionnaire, no records
	let names = d.names();
	println!("BeefPrevention: {} columns, first {:?}", names.len(), &names[..6]);
	assert_eq!(names[0], "UniqueKey");
	assert!(names.contains(&"PulseNetID") && names.contains(&"InterviewDate"));
	assert!(names.len() > 200);
}

/// Every sample Access project converts, and each form reads with records.
#[test]
fn all_sample_mdb_projects() {
	use epi_data::mdb::{mdbtools_available, MdbProject};
	let Some(dir) = samples() else { return };
	if !mdbtools_available() {
		return;
	}
	let mut mdbs: Vec<PathBuf> = std::fs::read_dir(&dir)
		.unwrap()
		.flatten()
		.flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten())
		.map(|e| e.path())
		.filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mdb")))
		.collect();
	mdbs.sort();
	let mut forms_read = 0;
	for path in &mdbs {
		let p = MdbProject::open(path)
			.unwrap_or_else(|e| panic!("{}: {e}", path.display()));
		let forms = p.forms().unwrap();
		for form in &forms {
			let d = p
				.read_form(form)
				.unwrap_or_else(|e| panic!("{} / {form}: {e}", path.display()));
			println!(
				"{:<55} {:<28} {:>6} rows {:>4} cols",
				path.strip_prefix(&dir).unwrap().display(),
				form,
				d.rows(),
				d.columns.len()
			);
			forms_read += 1;
		}
		if forms.is_empty() {
			println!(
				"{:<55} (no Epi Info forms; {} tables)",
				path.strip_prefix(&dir).unwrap().display(),
				p.tables().unwrap().len()
			);
		}
	}
	assert!(forms_read >= 10, "only {forms_read} forms");
}

/// CDC's Oswego church-supper outbreak: 75 people, 46 ill and 29 not.
#[test]
fn oswego_matches_the_case_study() {
	use epi_data::mdb::{mdbtools_available, MdbProject};
	use epi_data::ColumnData;
	let Some(dir) = samples() else { return };
	if !mdbtools_available() {
		return;
	}
	let p = MdbProject::open(&dir.join("Sample/Sample.mdb")).unwrap();
	let d = p.read_form("Oswego").unwrap();
	println!("Oswego columns: {:?}", d.names());
	assert_eq!(d.rows(), 75);
	let ill = &d.column("ILL").unwrap().data;
	let ColumnData::YesNo(v) = ill else { panic!("ILL is {:?}", ill.kind()) };
	let yes = v.iter().filter(|x| **x == Some(true)).count();
	let no = v.iter().filter(|x| **x == Some(false)).count();
	assert_eq!((yes, no), (46, 29));
}

/// Every sample workbook reads, and the .xls and .xlsx copies of the
/// case-control example give the same dataset.
#[test]
fn sample_workbooks() {
	use epi_data::excel::{read_sheet, sheet_names};
	let Some(dir) = samples() else { return };
	let mut books: Vec<PathBuf> = std::fs::read_dir(&dir)
		.unwrap()
		.flatten()
		.flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten())
		.map(|e| e.path())
		.filter(|p| {
			p.extension().is_some_and(|x| {
				x.eq_ignore_ascii_case("xls") || x.eq_ignore_ascii_case("xlsx")
			})
		})
		.collect();
	books.sort();
	for b in &books {
		let sheets = sheet_names(b).unwrap_or_else(|e| panic!("{}: {e}", b.display()));
		let d = read_sheet(b, None).unwrap_or_else(|e| panic!("{}: {e}", b.display()));
		let kinds: Vec<String> = d
			.columns
			.iter()
			.take(5)
			.map(|c| format!("{}:{:?}", c.name, c.data.kind()))
			.collect();
		println!(
			"{:<52} {} sheet(s) {:>5} rows {:>3} cols  {}",
			b.strip_prefix(&dir).unwrap().display(),
			sheets.len(),
			d.rows(),
			d.columns.len(),
			kinds.join(" ")
		);
	}
	let a = read_sheet(&dir.join("Sample/Case Control DatabaseExample.xls"), None).unwrap();
	let b = read_sheet(&dir.join("Sample/Case Control DatabaseExample.xlsx"), None).unwrap();
	assert_eq!(a, b);
	assert!(a.rows() > 0);
}

/// Import CDC's Sample.mdb for entry: Oswego's 75 records, edit one, add
/// one, and Analysis reads 76 with the change.
#[test]
fn import_mdb_project_for_entry() {
	let Some(dir) = std::env::var_os("EPI_SAMPLES").map(std::path::PathBuf::from) else {
		return;
	};
	if !epi_data::mdb::mdbtools_available() {
		return;
	}
	use epi_data::project::{FieldValue, Project};
	let dest = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("imported-sample.db");
	let _ = std::fs::remove_file(&dest);
	let mut p = Project::import_mdb(&dir.join("Sample/Sample.mdb"), &dest).unwrap();
	assert!(p.form_names().unwrap().iter().any(|f| f == "Oswego"));
	let f = p.form("Oswego").unwrap();
	let recs = p.records(&f).unwrap();
	assert_eq!(recs.iter().filter(|r| !r.deleted).count(), 75);
	// the first record's values load (dates stored with a time included)
	let first = p.load(&f, &recs[0].global_id).unwrap();
	assert!(first.iter().any(|(n, v)| n == "AGE" && matches!(v, FieldValue::Number(_))));
	// edit and add
	p.save(&f, Some(&recs[0].global_id), &[("AGE".into(), FieldValue::Number(99.0))]).unwrap();
	p.save(
		&f,
		None,
		&[("AGE".into(), FieldValue::Number(5.0)), ("ILL".into(), FieldValue::Bool(true))],
	)
	.unwrap();
	let d = epi_data::open(&dest, Some("Oswego")).unwrap();
	assert_eq!(d.rows(), 76);
	assert!(
		matches!(&d.column("AGE").unwrap().data, epi_data::ColumnData::Number(v) if v.contains(&Some(99.0)) && v.contains(&Some(5.0)))
	);
	// importing over an existing file is refused
	assert!(Project::import_mdb(&dir.join("Sample/Sample.mdb"), &dest).is_err());
}

/// Epi Info's Codes fields (H1N1 short form): choosing a state fills its
/// ANSI code; choosing a county fills the county's.
#[test]
fn codes_fields_from_epi_info() {
	let Some(dir) = std::env::var_os("EPI_SAMPLES").map(std::path::PathBuf::from) else {
		return;
	};
	let out = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("h1n1-codes.db");
	let _ = std::fs::remove_file(&out);
	let p = epi_data::project::Project::import_mdb(
		&dir.join("H1N1ShortForm/H1N1ShortForm.mdb"),
		&out,
	)
	.unwrap();
	let form_name = p
		.form_names()
		.unwrap()
		.into_iter()
		.find(|f| {
			p.form(f).map(|x| x.field("StateReportingPII").is_some()).unwrap_or(false)
		})
		.unwrap();
	let f = p.form(&form_name).unwrap();
	let st = &f.field("StateReportingPII").unwrap().def;
	assert_eq!(st.kind, epi_data::project::FieldType::Codes);
	let head = &st.code_table[0];
	assert_eq!(head.len(), 3, "{head:?}");
	// the columns fill real fields of the form, by name
	for h in &head[1..] {
		assert!(f.field(h).is_some(), "{h} is not a field: {head:?}");
	}
	assert!(st.code_table.len() > 50, "{} rows", st.code_table.len());
}

/// Epi Info's Mirror fields (Community Health Assessment): StudentID shown
/// again on later pages.
#[test]
fn mirror_fields_from_epi_info() {
	let Some(dir) = std::env::var_os("EPI_SAMPLES").map(std::path::PathBuf::from) else {
		return;
	};
	let out = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cha-mirror.db");
	let _ = std::fs::remove_file(&out);
	let p = epi_data::project::Project::import_mdb(
		&dir.join("CommunityHealthAssessment/CommunityHealthAssessment.mdb"),
		&out,
	)
	.unwrap();
	let mut found = 0;
	for name in p.form_names().unwrap() {
		let f = p.form(&name).unwrap();
		for m in
			f.fields.iter()
				.filter(|x| x.def.kind == epi_data::project::FieldType::Mirror)
		{
			assert_eq!(m.def.mirror_of.as_deref(), Some("StudentID"), "{}", m.def.name);
			found += 1;
		}
	}
	assert!(found >= 2);
}

/// Epi Info's Grid fields (Hansen's disease case form): their columns read
/// with headings and types.
#[test]
fn grid_fields_from_epi_info() {
	let Some(dir) = std::env::var_os("EPI_SAMPLES").map(std::path::PathBuf::from) else {
		return;
	};
	let out = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hd-grids.db");
	let _ = std::fs::remove_file(&out);
	let p = epi_data::project::Project::import_mdb(
		&dir.join("HansensDisease/HansensDisease.mdb"),
		&out,
	)
	.unwrap();
	let mut grids = Vec::new();
	for name in p.form_names().unwrap() {
		for f in p
			.form(&name)
			.unwrap()
			.fields
			.iter()
			.filter(|x| x.def.kind == epi_data::project::FieldType::Grid)
		{
			grids.push((f.def.name.clone(), f.def.grid.clone()));
		}
	}
	assert!(grids.len() >= 6, "{}", grids.len());
	let (_, med) = grids.iter().find(|(n, _)| n == "Medication_Grid").expect("medication grid");
	let names: Vec<&str> = med.iter().map(|c| c.name.as_str()).collect();
	assert!(
		names.contains(&"Medication_Grid_Medication")
			&& names.contains(&"Medication_Grid_DateStarted"),
		"{names:?}"
	);
	assert!(med.iter().any(|c| c.kind == epi_data::project::FieldType::Date), "{med:?}");
}

/// Every .mdb one folder down in `dir` (CDC's sample projects).
fn sample_mdb_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
	std::fs::read_dir(dir)
		.unwrap()
		.filter_map(|e| e.ok())
		.flat_map(|e| {
			std::fs::read_dir(e.path())
				.into_iter()
				.flatten()
				.filter_map(|x| x.ok().map(|x| x.path()))
		})
		.filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("mdb")))
		.collect()
}

/// A difference between mdbtools (`p`) and jetdb (`q`) that is a known
/// mdbtools limit, not a jetdb error.
fn mdbtools_gap(p: &Option<String>, q: &Option<String>) -> bool {
	// mdbtools leaves GUID columns empty; jetdb reads them
	if p.as_deref() == Some("")
		&& q.as_deref().is_some_and(|g| g.starts_with('{') && g.ends_with('}'))
	{
		return true;
	}
	// mdbtools prints numbers with fewer digits than are stored
	let (a, b) = (
		p.as_deref().and_then(|x| x.parse::<f64>().ok()),
		q.as_deref().and_then(|x| x.parse::<f64>().ok()),
	);
	if matches!((a, b), (Some(a), Some(b)) if (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0))
	{
		return true;
	}
	// mdbtools cuts long text at 199,999 characters
	if p.as_ref().is_some_and(|a| {
		a.chars().count() >= 199_999
			&& q.as_ref().is_some_and(|b| b.starts_with(a.as_str()))
	}) {
		return true;
	}
	// mdbtools cannot write dates before 1900 ("1900-01-00")
	p.as_deref().is_some_and(|a| a.starts_with("1900-01-00"))
}

/// One Access cell as text for comparing (None for binary data).
fn cell(v: &rusqlite::types::Value) -> Option<String> {
	use rusqlite::types::Value as V;
	match v {
		V::Null => Some(String::new()),
		V::Integer(i) => Some(i.to_string()),
		V::Real(x) => Some(format!("{x}")),
		V::Text(t) => Some(t.trim_end().to_string()),
		V::Blob(_) => None,
	}
}

/// The pure-Rust Access reader (jetdb, used on every system) gives the same
/// tables, rows and values as mdbtools on all of CDC's sample projects.
#[test]
fn jetdb_matches_mdbtools_on_every_sample() {
	use rusqlite::types::Value as V;
	let Some(dir) = std::env::var_os("EPI_SAMPLES").map(std::path::PathBuf::from) else {
		return;
	};
	if !epi_data::mdb::mdbtools_available() {
		return;
	}
	let mut files = sample_mdb_files(&dir);
	files.sort();
	assert!(files.len() >= 19, "{}", files.len());
	let (mut tables, mut rows_checked, mut problems) = (0, 0, Vec::new());
	for f in &files {
		let a = epi_data::mdb::MdbProject::open_with(f, true).unwrap();
		let b = epi_data::mdb::MdbProject::open_with(f, false)
			.unwrap_or_else(|e| panic!("{}: {e}", f.display()));
		let (ca, cb) = (
			rusqlite::Connection::open(a.sqlite_file()).unwrap(),
			rusqlite::Connection::open(b.sqlite_file()).unwrap(),
		);
		let list = |c: &rusqlite::Connection| -> Vec<String> {
			let mut st = c
				.prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
				.unwrap();
			st.query_map([], |r| r.get(0)).unwrap().map(Result::unwrap).collect()
		};
		let (ta, tb) = (list(&ca), list(&cb));
		if ta != tb {
			problems.push(format!(
				"{}: tables differ: mdbtools {ta:?} jetdb {tb:?}",
				f.display()
			));
			continue;
		}
		for t in &ta {
			tables += 1;
			let rows = |c: &rusqlite::Connection| -> Vec<Vec<Option<String>>> {
				let mut st = c.prepare(&format!("SELECT * FROM \"{t}\"")).unwrap();
				let n = st.column_count();
				let mut v: Vec<Vec<Option<String>>> = st
					.query_map([], |r| {
						Ok((0..n)
							.map(|i| cell(&r.get::<_, V>(i).unwrap()))
							.collect())
					})
					.unwrap()
					.map(Result::unwrap)
					.collect();
				v.sort();
				v
			};
			let (ra, rb) = (rows(&ca), rows(&cb));
			if ra.len() != rb.len() {
				problems.push(format!(
					"{} {t}: {} rows by mdbtools, {} by jetdb",
					f.display(),
					ra.len(),
					rb.len()
				));
				continue;
			}
			for (x, y) in ra.iter().zip(&rb) {
				rows_checked += 1;
				let diffs: Vec<String> = x
					.iter()
					.zip(y)
					.enumerate()
					.filter(|(_, (p, q))| p.is_some() && q.is_some() && p != q)
					.filter(|(_, (p, q))| !mdbtools_gap(p, q))
					.map(|(k, (p, q))| format!("col {k}: {p:?} vs {q:?}"))
					.collect();
				if !diffs.is_empty() {
					problems.push(format!(
						"{} {t}: {}",
						f.display()
							.to_string()
							.rsplit('/')
							.next()
							.unwrap_or(""),
						diffs.join("; ")
					));
					break;
				}
			}
		}
	}
	eprintln!("compared {} files, {tables} tables, {rows_checked} rows", files.len());
	assert!(
		problems.is_empty(),
		"{} problem(s):\n{}",
		problems.len(),
		problems.iter().take(15).cloned().collect::<Vec<_>>().join("\n")
	);
}

/// A field straight from Epi Info 7 (no Sieben placement mark) keeps its
/// place: the Designer draws it and Enter lays it out where EI7 put it.
#[test]
fn ei7_fields_without_a_placement_mark_keep_their_place() {
	let mdb = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
		.join("../../../cdc-epi-info-7/Epi.Core/Projects/EColi/EColi.mdb");
	if !mdb.is_file() {
		return;
	}
	use epi_data::project::Project;
	let dest = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("ecoli-unmarked.db");
	let _ = std::fs::remove_file(&dest);
	drop(Project::import_mdb(&mdb, &dest).unwrap());
	let conn = rusqlite::Connection::open(&dest).unwrap();
	// Access date-times in Date fields keep only the day
	let tables: Vec<String> = conn
		.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name LIKE 'FoodHistory%'")
		.unwrap()
		.query_map([], |r| r.get(0))
		.unwrap()
		.map(Result::unwrap)
		.collect();
	let mut checked = 0;
	for t in tables {
		if let Ok(n) = conn.query_row(
			&format!("SELECT COUNT(DOB), SUM(DOB LIKE '% 00:00:00') FROM \"{t}\""),
			[],
			|r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<i64>>(1)?)),
		) {
			checked += n.0;
			assert_eq!(n.1.unwrap_or(0), 0, "{t}: DOB still has a time");
		}
	}
	assert!(checked > 0, "some DOB values were checked");
	conn.execute("UPDATE metaFields SET ManualPlacement = NULL", []).unwrap();
	drop(conn);
	let p = Project::open(&dest).unwrap();
	let f = p.form("FoodHistory").unwrap();
	let first = f.field("FirstName").unwrap();
	assert!(first.def.prompt_position.is_some(), "FirstName is placed");
}
