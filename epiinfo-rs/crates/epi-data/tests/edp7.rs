use epi_data::edp7::{read, CryptoOptions, DataPackage, PASSWORD_ERROR};
use std::path::PathBuf;

fn fixture(name: &str) -> PathBuf {
	Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/edp7").join(name)
}

use std::path::Path;

fn check_package(package: &DataPackage) {
	assert_eq!(package.name, "Synthetic");
	assert_eq!(package.forms.len(), 1);
	let form = &package.forms[0];
	assert_eq!(form.name, "Cases");
	assert_eq!(form.fields.len(), 4);
	assert_eq!(form.fields[2].field_type, "Date");
	assert_eq!(form.records.len(), 3);
	let expected = [
		(
			"11111111-1111-1111-1111-111111111111",
			"Alpha",
			"12.5",
			"639029088000000000",
			"1",
		),
		("22222222-2222-2222-2222-222222222222", "Beta", "0", "639056736000000000", "0"),
		(
			"33333333-3333-3333-3333-333333333333",
			"Gamma",
			"-7.25",
			"639081792000000000",
			"1",
		),
	];
	for (record, expected) in form.records.iter().zip(expected) {
		assert_eq!(record.id, expected.0);
		assert_eq!(record.value("CaseText"), Some(expected.1));
		assert_eq!(record.value("CaseNumber"), Some(expected.2));
		assert_eq!(record.value("CaseDate"), Some(expected.3));
		assert_eq!(record.value("CaseYesNo"), Some(expected.4));
	}
	assert_eq!(form.grids.len(), 1);
	let grid = &form.grids[0];
	assert_eq!(grid.name, "Items");
	assert_eq!(
		grid.columns.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
		["Dose", "Note"]
	);
	assert_eq!(grid.records.len(), 2);
	assert_eq!(grid.records[0].fkey, expected[0].0);
	assert_eq!(grid.records[0].value("Dose"), Some("2.5"));
	assert_eq!(grid.records[0].value("Note"), Some("Grid A"));
	assert_eq!(grid.records[1].fkey, expected[1].0);
	assert_eq!(grid.records[1].value("Dose"), Some("4"));
}

#[test]
fn reads_every_oracle_fixture() {
	let custom = CryptoOptions {
		salt: Some("0123456789abcdef0123456789abcdef"),
		init_vector: Some("abcdef0123456789"),
		iterations: 7,
	};
	for (name, password, options) in [
		("default.edp7", "synthetic-password", CryptoOptions::default()),
		("custom.edp7", "custom-password", custom),
	] {
		let package = read(&fixture(name), password, options).unwrap();
		check_package(&package);
	}
}

#[test]
fn wrong_password_is_a_plain_error() {
	let error = read(&fixture("default.edp7"), "wrong", CryptoOptions::default()).unwrap_err();
	assert_eq!(error.to_string(), PASSWORD_ERROR);
}

#[test]
fn a_mistyped_salt_or_init_vector_is_named_not_a_password_error() {
	let short = CryptoOptions { salt: Some("too-short"), ..CryptoOptions::default() };
	let error = read(&fixture("default.edp7"), "synthetic-password", short).unwrap_err();
	assert!(error.to_string().contains("salt"), "{error}");
	let iv = CryptoOptions { init_vector: Some("short"), ..CryptoOptions::default() };
	let error = read(&fixture("default.edp7"), "synthetic-password", iv).unwrap_err();
	assert!(error.to_string().contains("init vector"), "{error}");
}

/// A form like the fixtures' "Cases", plus a field only this project has.
fn cases_project(dir: &Path) -> epi_data::project::Project {
	use epi_data::project::{FieldDef, FieldType, GridColumn, Project};
	let _ = std::fs::remove_dir_all(dir);
	std::fs::create_dir_all(dir).unwrap();
	let mut p = Project::create(&dir.join("cases.db"), "Cases").unwrap();
	let page = p.add_form("Cases").unwrap().pages[0].page_id;
	for (name, kind) in [
		("CaseText", FieldType::Text),
		("CaseNumber", FieldType::Number),
		("CaseDate", FieldType::Date),
		("CaseYesNo", FieldType::YesNo),
		("LocalNote", FieldType::Text),
	] {
		p.add_field("Cases", page, &FieldDef::new(name, name, kind)).unwrap();
	}
	let mut grid = FieldDef::new("Items", "Items", FieldType::Grid);
	for (name, kind) in [("Dose", FieldType::Number), ("Note", FieldType::Text)] {
		grid.grid.push(GridColumn {
			name: name.into(),
			text: name.into(),
			kind,
			choices: Vec::new(),
		});
	}
	p.add_field("Cases", page, &grid).unwrap();
	p
}

#[test]
fn receiving_adds_then_updates_without_blanking_what_the_package_leaves_out() {
	use epi_data::project::{FieldValue, ImportRules};
	let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("edp7-receive");
	let mut p = cases_project(&dir);
	let package =
		read(&fixture("default.edp7"), "synthetic-password", CryptoOptions::default())
			.unwrap();
	let pkg = &package.forms[0];
	let rules = ImportRules { update_matches: true, append_new: true };
	let preview = p.preview_package("Cases", pkg, rules).unwrap();
	assert_eq!((preview.added, preview.updated), (3, 0));
	p.apply_package(pkg, rules, &preview, &dir.join("backup-1.db")).unwrap();
	let form = p.form("Cases").unwrap();
	let first = "11111111-1111-1111-1111-111111111111";
	let values = p.load(&form, first).unwrap();
	let get = |vals: &[(String, FieldValue)], n: &str| {
		vals.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone()).unwrap()
	};
	assert_eq!(get(&values, "CaseText"), FieldValue::Text("Alpha".into()));
	assert_eq!(get(&values, "CaseNumber"), FieldValue::Number(12.5));
	assert_eq!(get(&values, "CaseYesNo"), FieldValue::Bool(true));
	let FieldValue::Date(d) = get(&values, "CaseDate") else { panic!("not a date") };
	assert_eq!(d.to_string(), "2026-01-02");
	assert_eq!(p.grid_rows(&form, "Items", first).unwrap(), [["2.5", "Grid A"]]);
	// a value only this project keeps survives receiving the package again
	p.save(&form, Some(first), &[("LocalNote".into(), FieldValue::Text("kept".into()))])
		.unwrap();
	let again = p.preview_package("Cases", pkg, rules).unwrap();
	assert_eq!((again.added, again.updated), (0, 3));
	p.apply_package(pkg, rules, &again, &dir.join("backup-2.db")).unwrap();
	let values = p.load(&form, first).unwrap();
	assert_eq!(get(&values, "LocalNote"), FieldValue::Text("kept".into()));
	assert_eq!(p.grid_rows(&form, "Items", first).unwrap().len(), 1, "no duplicate rows");
}

/// For the CDC check: `EDP7_OUT=/tmp/x.edp7 cargo test -- --ignored`, then
/// `dotnet oracle/Edp7Oracle/bin/Debug/net10.0/Edp7Oracle.dll dump /tmp/x.edp7
/// sieben-password` must print the same XML (see oracle/README).
#[test]
#[ignore]
fn write_a_package_for_the_cdc_oracle() {
	let out = std::env::var("EDP7_OUT").expect("EDP7_OUT");
	let xml = std::fs::read_to_string(fixture("synthetic.xml")).unwrap();
	let package = epi_data::edp7::parse(&xml).unwrap();
	epi_data::edp7::write(
		Path::new(&out),
		&package,
		"sieben-password",
		CryptoOptions::default(),
	)
	.unwrap();
	std::fs::write(format!("{out}.xml"), epi_data::edp7::to_xml(&package)).unwrap();
}

#[test]
fn a_package_made_here_carries_only_the_chosen_records_and_fields() {
	use epi_data::project::{FieldValue, ImportRules, PackageChoice};
	let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("edp7-make");
	let p = cases_project(&dir.join("a"));
	let package =
		read(&fixture("default.edp7"), "synthetic-password", CryptoOptions::default())
			.unwrap();
	let rules = ImportRules { update_matches: true, append_new: true };
	let pre = p.preview_package("Cases", &package.forms[0], rules).unwrap();
	p.apply_package(&package.forms[0], rules, &pre, &dir.join("a").join("backup.db")).unwrap();
	let first = "11111111-1111-1111-1111-111111111111".to_string();
	let only = [first.clone()];
	let leave_out = ["CaseNumber".to_string(), "Items.Note".to_string()];
	let choice = PackageChoice { name: "Out", records: Some(&only), leave_out: &leave_out };
	let made = p.package_form(&p.form("Cases").unwrap(), &choice).unwrap();
	let file = dir.join("a").join("out.edp7");
	epi_data::edp7::write(&file, &made, "pw", CryptoOptions::default()).unwrap();
	let back = read(&file, "pw", CryptoOptions::default()).unwrap();
	assert_eq!(back, made);
	let form = &back.forms[0];
	assert_eq!(form.records.len(), 1);
	assert!(form.fields.iter().all(|f| f.name != "CaseNumber"));
	assert_eq!(form.grids[0].columns.len(), 1);
	let b = cases_project(&dir.join("b"));
	let pre = b.preview_package("Cases", form, rules).unwrap();
	b.apply_package(form, rules, &pre, &dir.join("b").join("backup.db")).unwrap();
	let bf = b.form("Cases").unwrap();
	let vals = b.load(&bf, &first).unwrap();
	let get = |n: &str| vals.iter().find(|(k, _)| k == n).map(|(_, v)| v.clone()).unwrap();
	assert_eq!(get("CaseText"), FieldValue::Text("Alpha".into()));
	assert_eq!(get("CaseNumber"), FieldValue::Missing);
	assert_eq!(get("CaseYesNo"), FieldValue::Bool(true));
	assert_eq!(b.grid_rows(&bf, "Items", &first).unwrap(), [["2.5", ""]]);
}
