use super::*;
use crate::project::{FieldDef, FieldType, FieldValue, GridColumn};
use std::path::PathBuf;

struct Fixture {
	admin: Db,
	database: String,
	address: String,
	dir: PathBuf,
}

impl Fixture {
	fn new() -> Option<Self> {
		let endpoint = std::env::var("EPI_PG").ok()?;
		let admin = Db::postgres(&format!("{endpoint}postgres")).unwrap();
		let id = new_guid();
		let database = format!("epitest_offline_{}", id.replace('-', ""));
		admin.batch(&format!("CREATE DATABASE {database}")).unwrap();
		let dir = std::env::temp_dir().join(format!("epi-offline-{id}"));
		std::fs::create_dir(&dir).unwrap();
		let address = format!("{endpoint}{database}");
		Some(Self { admin, database, address, dir })
	}

	fn project(&self) -> Project {
		Project::create(Path::new(&self.address), "Offline test").unwrap()
	}
}

impl Drop for Fixture {
	fn drop(&mut self) {
		let _ = self.admin.batch(&format!("DROP DATABASE {} WITH (FORCE)", self.database));
		let _ = std::fs::remove_dir_all(&self.dir);
	}
}

#[test]
fn copies_design_and_only_active_records_from_one_form() {
	let Some(test) = Fixture::new() else { return };
	let mut server = test.project();
	server.add_form("Cases").unwrap();
	let page = server.add_page("Cases", "Details").unwrap();
	let mut choice = FieldDef::new("Result", "Result", FieldType::LegalValues);
	choice.choices = vec!["Positive".into(), "Negative".into()];
	server.add_field("Cases", page.page_id, &choice).unwrap();
	server.add_form("Other").unwrap();
	let form = server.form("Cases").unwrap();
	server.set_show_if(&form, "Result", Some("1 = 1")).unwrap();
	let values = [("Result".into(), FieldValue::Text("Positive".into()))];
	let id = server.save(&form, None, &values).unwrap();
	let deleted = server.save(&form, None, &values).unwrap();
	server.set_deleted(&form, &deleted, true).unwrap();
	server.db
		.exec("INSERT INTO SiebenSettings VALUES ('SendingHours', 'Weekdays')", &[])
		.unwrap();
	// The existing connection stays open. Only the address written to SQLite changes.
	server.path = PathBuf::from(format!("{}?password=synthetic", test.address));
	for choice in [LocalCopy::FormOnly, LocalCopy::FormAndRecords] {
		let path = test.dir.join(format!("{choice:?}.db"));
		let mut copy = server.take_local_copy("Cases", &path, choice).unwrap();
		assert_eq!(copy.form_names().unwrap(), ["Cases"]);
		let local_form = copy.form("Cases").unwrap();
		assert_eq!(local_form, form);
		assert_eq!(
			copy.check_code(&local_form).unwrap(),
			server.check_code(&form).unwrap()
		);
		let source = copy.offline_source().unwrap().unwrap();
		assert_eq!(source.address, format!("{}?sslmode=disable", test.address));
		assert_eq!(source.sending_hours.as_deref(), Some("Weekdays"));
		assert!(!source.fingerprint.is_empty() && !source.copied_at.is_empty());
		let records = copy.records(&local_form).unwrap();
		if choice == LocalCopy::FormOnly {
			assert!(records.is_empty());
		} else {
			assert_eq!(records.len(), 1);
			assert_eq!(records[0].global_id, id);
			assert_eq!(copy.load(&local_form, &id).unwrap(), values);
			assert!(copy.set_deleted(&local_form, &id, true).is_err());
			assert_eq!(
				copy.db.value("SELECT COUNT(*) FROM SiebenSendLog", &[])
					.unwrap()
					.int(),
				Some(1)
			);
		}
	}
}

#[test]
fn refuses_images_grids_and_both_sides_of_a_related_form() {
	let Some(test) = Fixture::new() else { return };
	let mut server = test.project();
	let photos = server.add_form("Photos").unwrap();
	server.add_field(
		"Photos",
		photos.pages[0].page_id,
		&FieldDef::new("Photo", "Photo", FieldType::Image),
	)
	.unwrap();
	let grid = server.add_form("Visits").unwrap();
	let mut medicines = FieldDef::new("Medicines", "Medicines", FieldType::Grid);
	medicines.grid.push(GridColumn {
		name: "Dose".into(),
		text: "Dose".into(),
		kind: FieldType::Number,
		choices: Vec::new(),
	});
	server.add_field("Visits", grid.pages[0].page_id, &medicines).unwrap();
	let parent = server.add_form("Parent").unwrap();
	let child = server.add_form("Child").unwrap();
	let mut related = FieldDef::new("Children", "Children", FieldType::Related);
	related.related = Some(child.name);
	server.add_field("Parent", parent.pages[0].page_id, &related).unwrap();
	for (form, blocker) in
		[("Photos", "image"), ("Visits", "grid"), ("Parent", "FKEY"), ("Child", "FKEY")]
	{
		let path = test.dir.join("blocked.db");
		let error = server.take_local_copy(form, &path, LocalCopy::FormOnly).err().unwrap();
		assert!(error.to_string().contains(blocker), "{error}");
		assert!(!path.exists());
	}
}
