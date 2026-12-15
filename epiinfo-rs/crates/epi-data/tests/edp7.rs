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
