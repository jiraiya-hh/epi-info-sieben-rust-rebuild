use super::*;
use crate::project::{
	new_guid, offline::LocalCopy, offline::SendOutcome, FieldDef, FieldType, FieldValue,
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
	let mut setup = BaseSetup {
		host: "127.0.0.1",
		port: &port,
		database: &test.database,
		form: "Cases",
		admin: config.get_user().unwrap_or("postgres"),
		admin_password: "",
		clinic: &test.role,
		clinic_password: "Clinic ' password with \\ and INTEGER",
	};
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
	assert_eq!(server.form_names().unwrap(), ["Cases"]);
	server.set_sending_hours("Weekdays").unwrap();
	let clinic_url =
		super::address("127.0.0.1", port.parse().unwrap(), &test.role, &test.database);
	let clinic = Project::open(Path::new(&clinic_url)).unwrap();
	assert!(!clinic.can_manage_offline().unwrap());
	assert_eq!(clinic.sending_hours().unwrap().as_deref(), Some("Weekdays"));
	assert!(clinic.set_sending_hours("Any time").is_err());
	assert!(clinic.db.batch("UPDATE metaFields SET PromptText = 'Changed'").is_err());
	assert!(clinic.db.batch("CREATE TABLE ClinicCannotCreate (Name TEXT)").is_err());
	assert!(clinic.db.batch("DELETE FROM \"Cases\"").is_err());

	let dir = std::env::temp_dir().join(format!("epi-base-{id}"));
	std::fs::create_dir(&dir).unwrap();
	let mut local = clinic
		.take_local_copy("Cases", &dir.join("local.db"), LocalCopy::FormOnly)
		.unwrap();
	let values = [("Answer".into(), FieldValue::Text("Pending".into()))];
	let form = local.form("Cases").unwrap();
	let gid = local.save(&form, None, &values).unwrap();
	let SendOutcome::Ready(preview) = local.preview_send(None).unwrap() else {
		panic!("Expected a send preview")
	};
	assert!(matches!(
		local.send_offline(&preview, None, &dir.join("backup.db")).unwrap(),
		SendOutcome::Ready(_)
	));
	assert_eq!(server.load(&server.form("Cases").unwrap(), &gid).unwrap(), values);
	drop(local);
	std::fs::remove_dir_all(dir).unwrap();
}
