use super::*;
use crate::project::{
	new_guid, offline::LocalCopy, offline::SendOutcome, offline::WayToBase, FieldDef,
	FieldType, FieldValue,
};

struct Fixture {
	admin: Db,
	database: String,
	role: String,
}

impl Drop for Fixture {
	fn drop(&mut self) {
		let _ = self.admin.pg_batch(&format!(
			"DROP DATABASE IF EXISTS {} WITH (FORCE)",
			q(&self.database)
		));
		let _ = self.admin.pg_batch(&format!("DROP ROLE IF EXISTS {}", q(&self.role)));
	}
}

#[test]
fn provisions_a_private_project_once_with_clinic_record_grants() {
	let Ok(endpoint) = std::env::var("EPI_PG") else { return };
	let admin_url = format!("{endpoint}postgres");
	let config: postgres::Config = admin_url.parse().unwrap();
	let port = config.get_ports().first().copied().unwrap_or(5432).to_string();
	let id = new_guid().replace('-', "");
	let test = Fixture {
		admin: Db::postgres(&admin_url).unwrap(),
		database: format!("epitest_base_{id}"),
		role: format!("epitest_clinic_{id}"),
	};
	let dir = std::env::temp_dir().join(format!("epi-base-{id}"));
	std::fs::create_dir(&dir).unwrap();
	let mut mine = own_project(&dir.join("own.db"));
	let table = grid_with_old_answers(&mut mine);
	let mut setup = BaseSetup {
		host: "127.0.0.1",
		port: &port,
		database: &test.database,
		project: &mine,
		admin: config.get_user().unwrap_or("postgres"),
		admin_password: "",
		clinic: &test.role,
		clinic_password: "Clinic ' password with \\ and INTEGER",
	};
	assert!(setup.run().err().unwrap().to_string().contains("Cases.Visits.OldDose"));
	assert!(test
		.admin
		.row("SELECT 1 FROM pg_database WHERE datname = ?1", &vals![&test.database])
		.unwrap()
		.is_none());
	mine.db.batch(&format!("ALTER TABLE {table} DROP COLUMN OldDose")).unwrap();
	let first = setup.run().unwrap();
	assert!(!first.already_set_up);
	let address: postgres::Config = first.address.split('?').next().unwrap().parse().unwrap();
	assert_eq!(address.get_user(), Some(test.role.as_str()));
	assert_eq!(address.get_dbname(), Some(test.database.as_str()));
	assert!(address.get_password().is_none());
	let password_hash = || {
		test.admin
			.value(
				"SELECT rolpassword FROM pg_authid WHERE rolname = ?1",
				&vals![&test.role],
			)
			.unwrap()
	};
	let initial_hash = password_hash();
	setup.clinic_password = "A different password";
	let again = setup.run().unwrap();
	assert!(again.already_set_up);
	assert_eq!(again.address, first.address);
	assert!(password_hash() == initial_hash);

	let mut server = Project::open(Path::new(&setup.admin_address(
		"127.0.0.1",
		port.parse().unwrap(),
		&test.database,
	)))
	.unwrap();
	let page = server.add_page("Cases", "Details").unwrap();
	server.add_field(
		"Cases",
		page.page_id,
		&FieldDef::new("Answer", "Answer", FieldType::Text),
	)
	.unwrap();
	assert_eq!(server.form_names().unwrap(), ["Villages", "Cases"]);
	assert_eq!(server.records(&server.form("Cases").unwrap()).unwrap().len(), 1);
	assert_eq!(server.clinic_address().unwrap().unwrap().address, first.address);
	server.set_sending_hours("Weekdays").unwrap();
	let clinic_url =
		super::address("127.0.0.1", port.parse().unwrap(), &test.role, &test.database);
	let clinic = Project::open(Path::new(&clinic_url)).unwrap();
	a_clinic_may_not_run_the_base(&clinic);

	let mut local = clinic
		.take_local_copy("Cases", &dir.join("local.db"), LocalCopy::FormOnly)
		.unwrap();
	let values = [("Answer".into(), FieldValue::Text("Pending".into()))];
	let form = local.form("Cases").unwrap();
	let gid = local.save(&form, None, &values).unwrap();
	local.save_grid(&form, "Visits", &gid, &[vec!["Clinic".into()]]).unwrap();
	let table = q(&crate::project::grid_table(&form, form.pages[0].page_id, "Visits"));
	assert!(clinic.db.batch(&format!("UPDATE {table} SET RECSTATUS = 0")).is_err());
	assert_eq!(clinic.db.value("SELECT has_table_privilege(?1, 'INSERT') AND has_table_privilege(?1, 'DELETE')", &vals![&table]).unwrap().int(), Some(1));
	let SendOutcome::Ready(preview) = local.preview_send(None).unwrap() else {
		panic!("Expected a send preview")
	};
	a_base_made_before_grids_is_repaired(&server, &local, &preview, (&table, &test.role), &dir);
	assert!(matches!(
		local.send_offline(&preview, None, &dir.join("backup.db")).unwrap(),
		SendOutcome::Ready(_)
	));
	let sent = server.load(&server.form("Cases").unwrap(), &gid).unwrap();
	assert!(sent.contains(&values[0]), "{sent:?}");
	let rows = server.grid_rows(&server.form("Cases").unwrap(), "Visits", &gid).unwrap();
	assert_eq!(rows, [vec!["Clinic"]]);
	assert!(clinic.db.batch(&format!("UPDATE {table} SET RECSTATUS = 0")).is_err());
	server.check_clinic_password("Clinic ' password with \\ and INTEGER").unwrap();
	send_from_two_clinics(&server, &clinic_url, &dir);
	drop(local);
	std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn base_copy_rolls_back_if_a_grid_answer_would_be_left_out() {
	let dir = std::env::temp_dir().join(format!("epi-base-{}", new_guid()));
	let mut source = own_project(&dir.join("own.db"));
	grid_with_old_answers(&mut source);
	let dest = dir.join("base.db");
	let made = Project::create_with(&dest, "Base", |base| merge_for_base(base, &source));
	let Err(error) = made else { panic!("base creation should fail") };
	assert!(error.to_string().contains("Cases.Visits.OldDose"));
	assert!(!dest.exists());
	std::fs::remove_dir_all(dir).unwrap();
}

/// An older designer could remove a column that still had answers.
fn grid_with_old_answers(project: &mut Project) -> String {
	let form = project.form("Cases").unwrap();
	let page = form.pages[0].page_id;
	let mut grid = FieldDef::new("Visits", "Visits", FieldType::Grid);
	grid.grid.push(crate::project::GridColumn {
		name: "Place".into(),
		text: "Place".into(),
		kind: FieldType::Text,
		choices: Vec::new(),
	});
	project.add_field("Cases", page, &grid).unwrap();
	let form = project.form("Cases").unwrap();
	let id = project.records(&form).unwrap().remove(0).global_id;
	project.save_grid(&form, "Visits", &id, &[vec!["Clinic".into()]]).unwrap();
	let table = q(&crate::project::grid_table(&form, page, "Visits"));
	project.db
		.batch(&format!("ALTER TABLE {table} ADD COLUMN OldDose REAL;
		UPDATE {table} SET OldDose = 3"))
		.unwrap();
	table
}

/// The base's project file before it is shared: two forms and one record.
fn own_project(path: &Path) -> Project {
	let mut project = Project::create(path, "Own").unwrap();
	project.add_form("Villages").unwrap();
	project.add_form("Cases").unwrap();
	let page = project.form("Cases").unwrap().pages[0].page_id;
	let mut result = FieldDef::new("Result", "Result", FieldType::LegalValues);
	result.choices = vec!["Positive".into(), "Negative".into()];
	project.add_field("Cases", page, &result).unwrap();
	let form = project.form("Cases").unwrap();
	let answers = [("Result".into(), FieldValue::Text("Positive".into()))];
	project.save(&form, None, &answers).unwrap();
	project
}

/// One clinic file serves two clinics, and the base can tell them apart.
fn send_from_two_clinics(server: &Project, address: &str, dir: &Path) {
	let file = dir.join("clinic.db");
	let way = WayToBase { address, password: "a password", line: Some("a line") };
	server.save_clinic_file("Cases", &file, &way).unwrap();
	let mut ids = Vec::new();
	for name in ["North", "South"] {
		let own = dir.join(format!("{name}.db"));
		std::fs::copy(&file, &own).unwrap();
		let mut copy = Project::open(&own).unwrap();
		assert_eq!(copy.offline_password().unwrap().as_deref(), Some("a password"));
		assert_eq!(copy.offline_source().unwrap().unwrap().copy_name, "");
		assert_eq!(copy.offline_line().unwrap().as_deref(), Some("a line"));
		assert!(copy.name_copy("  ").is_err());
		copy.name_copy(name).unwrap();
		copy.name_copy("Later").unwrap();
		let source = copy.offline_source().unwrap().unwrap();
		assert_eq!(source.copy_name, name);
		assert!(!source.address.contains("password"));
		ids.push(source.copy_id);
		let form = copy.form("Cases").unwrap();
		let answers = [("Result".into(), FieldValue::Text("Negative".into()))];
		let gid = copy.save(&form, None, &answers).unwrap();
		let password = copy.offline_password().unwrap();
		let SendOutcome::Ready(preview) = copy.preview_send(password.as_deref()).unwrap()
		else {
			panic!("Expected a send preview")
		};
		let backup = dir.join(format!("{name}-backup.db"));
		copy.send_offline(&preview, password.as_deref(), &backup).unwrap();
		let form = server.form("Cases").unwrap();
		let who = server.first_saved_by(&form, &gid).unwrap().unwrap();
		assert!(who.starts_with(&format!("{name}: ")), "{who}");
	}
	assert_ne!(ids[0], ids[1]);
}

/// Without the right to write grid rows nothing is sent, and the reason is
/// said. Saving a clinic file gives the right.
fn a_base_made_before_grids_is_repaired(
	server: &Project,
	local: &Project,
	preview: &crate::project::offline::SendPreview,
	(table, role): (&str, &str),
	dir: &Path,
) {
	server.db.pg_batch(&format!("REVOKE INSERT, DELETE ON {table} FROM {}", q(role))).unwrap();
	let denied = local.send_offline(preview, None, &dir.join("denied.db")).unwrap_err();
	assert_eq!(denied.to_string(), DataError::CLINIC_GRID_ACCESS);
	assert!(!dir.join("denied.db").exists());
	assert_eq!(server.records(&server.form("Cases").unwrap()).unwrap().len(), 1);
	let way = WayToBase { address: "postgresql://clinic@127.0.0.1/base", ..Default::default() };
	server.save_clinic_file("Cases", &dir.join("new-clinic.db"), &way).unwrap();
}

fn a_clinic_may_not_run_the_base(clinic: &Project) {
	assert!(!clinic.can_manage_offline().unwrap());
	assert_eq!(clinic.sending_hours().unwrap().as_deref(), Some("Weekdays"));
	assert!(clinic.set_sending_hours("Any time").is_err());
	assert!(clinic.db.batch("UPDATE metaFields SET PromptText = 'Changed'").is_err());
	assert!(clinic.db.batch("CREATE TABLE ClinicCannotCreate (Name TEXT)").is_err());
	assert!(clinic.db.batch("DELETE FROM \"Cases\"").is_err());
}
