use super::*;
use crate::project::{FieldDef, FieldType, FieldValue, GridColumn};
use std::path::PathBuf;

pub(super) struct Fixture {
	admin: Db,
	database: String,
	address: String,
	pub(super) dir: PathBuf,
}

impl Fixture {
	pub(super) fn new() -> Option<Self> {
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

	pub(super) fn project(&self) -> Project {
		Project::create(Path::new(&self.address), "Offline test").unwrap()
	}
}

impl Drop for Fixture {
	fn drop(&mut self) {
		let _ = self.admin.batch(&format!("DROP DATABASE {} WITH (FORCE)", self.database));
		let _ = std::fs::remove_dir_all(&self.dir);
	}
}

/// A button on `parent` that opens `child`.
pub(super) fn link(server: &mut Project, parent: &str, child: &str) {
	let page = server.form(parent).unwrap().pages[0].page_id;
	let mut button = FieldDef::new(&format!("Open{child}"), child, FieldType::Related);
	button.related = Some(child.into());
	server.add_field(parent, page, &button).unwrap();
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
fn refuses_pictures_and_grids_also_in_a_linked_form() {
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
	server.add_form("Patients").unwrap();
	link(&mut server, "Patients", "Visits");
	for (form, blocker) in [("Photos", "image"), ("Visits", "grid"), ("Patients", "grid")] {
		let path = test.dir.join("blocked.db");
		let error = server.take_local_copy(form, &path, LocalCopy::FormOnly).err().unwrap();
		assert!(error.to_string().contains(blocker), "{error}");
		assert!(!path.exists());
	}
}

fn cases(test: &Fixture) -> (Project, Form) {
	let mut server = test.project();
	let form = server.add_form("Cases").unwrap();
	server.add_field(
		"Cases",
		form.pages[0].page_id,
		&FieldDef::new("Answer", "Answer", FieldType::Text),
	)
	.unwrap();
	let form = server.form("Cases").unwrap();
	(server, form)
}

pub(super) fn answer(text: &str) -> [(String, FieldValue); 1] {
	[("Answer".into(), FieldValue::Text(text.into()))]
}

pub(super) fn ready<T>(result: Result<SendOutcome<T>, DataError>) -> T {
	match result.unwrap() {
		SendOutcome::Ready(value) => value,
		_ => panic!("Expected a ready send"),
	}
}

#[test]
fn send_new_and_changed_records_rechecks_preview_and_backs_up() {
	let Some(test) = Fixture::new() else { return };
	let (mut server, form) = cases(&test);
	let old = server.save(&form, None, &answer("Original")).unwrap();
	let path = test.dir.join("clinic.db");
	let mut copy = server.take_local_copy("Cases", &path, LocalCopy::FormAndRecords).unwrap();
	let local = copy.form("Cases").unwrap();
	assert_eq!(copy.offline_status().unwrap().pending, 0);
	copy.save(&local, Some(&old), &answer("Changed")).unwrap();
	let new = copy.save(&local, None, &answer("New")).unwrap();
	let preview = ready(copy.preview_send(None));
	assert_eq!(preview.counts(), SendCounts { new: 1, changed: 1, ..Default::default() });
	copy.save(&local, Some(&new), &answer("Later")).unwrap();
	assert_eq!(
		copy.send_offline(&preview, None, &test.dir.join("stale.db")).unwrap(),
		SendOutcome::PreviewChanged
	);
	let preview = ready(copy.preview_send(None));
	let backup = test.dir.join("before-send.db");
	let inserted = ready(copy.send_offline(&preview, None, &backup));
	assert_eq!(inserted.changed + inserted.new, 2);
	assert_eq!(server.load(&form, &old).unwrap(), answer("Changed"));
	assert_eq!(server.load(&form, &new).unwrap(), answer("Later"));
	let saved_copy = Project::open(&backup).unwrap();
	assert_eq!(saved_copy.offline_status().unwrap().pending, 2);
	assert_eq!(copy.offline_status().unwrap().pending, 0);
	assert_eq!(ready(copy.preview_send(None)).counts(), SendCounts::default());
	assert_eq!(server.records(&form).unwrap().len(), 2);
}

#[test]
fn conflicts_include_equal_times_blank_times_and_server_deletions() {
	let Some(test) = Fixture::new() else { return };
	let (mut server, form) = cases(&test);
	let ids: Vec<_> =
		(0..3).map(|_| server.save(&form, None, &answer("Original")).unwrap()).collect();
	server.db
		.exec(
			"UPDATE \"Cases\" SET LastSaveTime = NULL WHERE GlobalRecordId = ?1",
			&vals![&ids[0]],
		)
		.unwrap();
	let mut copy = server
		.take_local_copy("Cases", &test.dir.join("clinic.db"), LocalCopy::FormAndRecords)
		.unwrap();
	let local = copy.form("Cases").unwrap();
	for id in &ids {
		copy.save(&local, Some(id), &answer("Clinic")).unwrap();
	}
	let first = ready(copy.preview_send(None));
	for id in &ids[..2] {
		server.db.exec("UPDATE \"Cases1\" SET \"Answer\" = 'Base' WHERE GlobalRecordId = ?1", &vals![id]).unwrap();
	}
	server.set_deleted(&form, &ids[2], true).unwrap();
	assert_eq!(
		copy.send_offline(&first, None, &test.dir.join("stale.db")).unwrap(),
		SendOutcome::PreviewChanged
	);
	server.db
		.exec("INSERT INTO SiebenSettings VALUES ('SendingHours', '09:00–17:00')", &[])
		.unwrap();
	for i in 0..2 {
		let preview = ready(copy.preview_send(None));
		assert_eq!(preview.counts().conflicts, 3);
		ready(copy.send_offline(
			&preview,
			None,
			&test.dir.join(format!("conflicts-{i}.db")),
		));
	}
	assert_eq!(
		copy.offline_source().unwrap().unwrap().sending_hours.as_deref(),
		Some("09:00–17:00")
	);
	assert_eq!(copy.offline_status().unwrap(), OfflineStatus { pending: 3, needs_check: 3 });
	assert_eq!(server.load(&form, &ids[0]).unwrap(), answer("Base"));
	assert!(server
		.records(&form)
		.unwrap()
		.iter()
		.any(|row| row.global_id == ids[2] && row.deleted));
	assert_eq!(
		server.db
			.value(
				"SELECT COUNT(*) FROM SiebenConflicts WHERE CopyName = 'clinic'",
				&[]
			)
			.unwrap()
			.int(),
		Some(3)
	);
	assert_eq!(server.db.value("SELECT DifferingFields FROM SiebenConflicts WHERE GlobalRecordId = ?1", &vals![&ids[2]]).unwrap().text().as_deref(),
		Some("[\"Answer\",\"RECSTATUS\"]"));
}

#[test]
fn interruption_rolls_back_records_and_lost_commit_reply_is_reconciled() {
	let Some(test) = Fixture::new() else { return };
	let (server, form) = cases(&test);
	let mut copy = server
		.take_local_copy("Cases", &test.dir.join("clinic.db"), LocalCopy::FormOnly)
		.unwrap();
	let local = copy.form("Cases").unwrap();
	let id = copy.save(&local, None, &answer("One")).unwrap();
	copy.save(&local, None, &answer("Two")).unwrap();
	server.db.batch("CREATE FUNCTION fail_second() RETURNS trigger LANGUAGE plpgsql AS $$
			BEGIN IF (SELECT COUNT(*) FROM \"Cases\") > 1 THEN RAISE EXCEPTION 'second row failed'; END IF;
			RETURN NEW; END $$;
			CREATE TRIGGER fail_send BEFORE UPDATE ON \"Cases1\" FOR EACH ROW EXECUTE FUNCTION fail_second();").unwrap();
	let preview = ready(copy.preview_send(None));
	assert!(copy.send_offline(&preview, None, &test.dir.join("rollback.db")).is_err());
	assert!(server.records(&form).unwrap().is_empty());
	assert_eq!(copy.offline_status().unwrap().pending, 2);
	server.db.batch("DROP TRIGGER fail_send ON \"Cases1\"").unwrap();
	let preview = ready(copy.preview_send(None));
	let lost = copy.send_with_commit(&preview, None, &test.dir.join("lost.db"), |tx| {
		tx.commit()?;
		Err(DataError::ServerNotReachable)
	});
	assert!(matches!(lost, Err(DataError::ServerNotReachable)));
	assert_eq!(server.records(&form).unwrap().len(), 2);
	copy.save(&local, Some(&id), &answer("Edited after send")).unwrap();
	let retry = ready(copy.preview_send(None));
	assert_eq!(
		retry.counts(),
		SendCounts { changed: 1, already_received: 1, ..Default::default() }
	);
	ready(copy.send_offline(&retry, None, &test.dir.join("retry.db")));
	assert_eq!(server.records(&form).unwrap().len(), 2);
	assert_eq!(server.load(&form, &id).unwrap(), answer("Edited after send"));
	assert_eq!(copy.offline_status().unwrap().pending, 0);
}

#[test]
fn changed_form_and_offline_server_leave_a_local_record_pending() {
	let Some(test) = Fixture::new() else { return };
	let (mut server, form) = cases(&test);
	let mut copy = server
		.take_local_copy("Cases", &test.dir.join("clinic.db"), LocalCopy::FormOnly)
		.unwrap();
	let local = copy.form("Cases").unwrap();
	copy.save(&local, None, &answer("Safe")).unwrap();
	let preview = ready(copy.preview_send(None));
	server.add_field(
		"Cases",
		form.pages[0].page_id,
		&FieldDef::new("Extra", "Extra", FieldType::Text),
	)
	.unwrap();
	assert_eq!(
		copy.send_offline(&preview, None, &test.dir.join("changed.db")).unwrap(),
		SendOutcome::FormChanged
	);
	assert!(matches!(copy.preview_send(None).unwrap(), SendOutcome::FormChanged));
	let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
	let port = listener.local_addr().unwrap().port();
	drop(listener);
	copy.db.exec(
		"UPDATE SiebenOfflineSource SET Address = ?1",
		&vals![format!("postgresql://127.0.0.1:{port}/offline")],
	)
	.unwrap();
	assert!(matches!(copy.preview_send(None).unwrap(), SendOutcome::NotReachable));
	assert_eq!(copy.offline_status().unwrap().pending, 1);
	assert!(server.records(&form).unwrap().is_empty());
}

#[test]
fn server_allocates_keys_and_locks_only_the_records_sent() {
	let Some(test) = Fixture::new() else { return };
	let (server, form) = cases(&test);
	server.db
		.exec("INSERT INTO \"Cases\" (UniqueKey, GlobalRecordId) VALUES (40, 'older')", &[])
		.unwrap();
	server.db.exec("INSERT INTO \"Cases1\" (GlobalRecordId) VALUES ('older')", &[]).unwrap();
	let mut server = Project::open(&server.path).unwrap();
	let edited = server.save(&form, None, &answer("To edit")).unwrap();
	let mut copy = server
		.take_local_copy("Cases", &test.dir.join("clinic.db"), LocalCopy::FormAndRecords)
		.unwrap();
	let local = copy.form("Cases").unwrap();
	copy.save(&local, Some(&edited), &answer("Edited")).unwrap();
	copy.save(&local, None, &answer("Clinic")).unwrap();
	let preview = ready(copy.preview_send(None));
	let mut other = Project::open(&server.path).unwrap();
	other.db.batch("SET lock_timeout = '500ms'").unwrap();
	ready(copy.send_with_commit(&preview, None, &test.dir.join("send.db"), |tx| {
		let query = "SELECT GlobalRecordId FROM \"Cases\" WHERE GlobalRecordId = ?1 FOR UPDATE NOWAIT";
		let locked = other.db.rows(query, &vals![&edited]);
		assert!(matches!(locked, Err(DataError::Postgres(error)) if error.code().is_some_and(|c| c.code() == "55P03")));
		assert_eq!(other.db.rows(query, &vals!["older"])?.len(), 1);
		other.save(&form, None, &answer("Live"))?;
		tx.commit()
	}));
	let keys: Vec<_> =
		server.records(&form).unwrap().iter().map(|record| record.unique_key).collect();
	assert_eq!(keys, [40, 41, 42, 43]);
}

#[test]
fn base_resolves_conflicts_and_clinics_acknowledge_both_choices() {
	let Some(test) = Fixture::new() else { return };
	let (mut server, form) = cases(&test);
	let ids: Vec<_> =
		(0..2).map(|_| server.save(&form, None, &answer("Original")).unwrap()).collect();
	let mut copy = server
		.take_local_copy("Cases", &test.dir.join("clinic.db"), LocalCopy::FormAndRecords)
		.unwrap();
	let local = copy.form("Cases").unwrap();
	for id in &ids {
		copy.save(&local, Some(id), &answer("Clinic")).unwrap();
		server.save(&form, Some(id), &answer("Base")).unwrap();
	}
	let preview = ready(copy.preview_send(None));
	ready(copy.send_offline(&preview, None, &test.dir.join("report.db")));
	assert_eq!(server.conflict_count().unwrap(), 2);
	let reports = server.conflicts().unwrap();
	let first = reports.iter().find(|report| report.id == ids[0]).unwrap();
	let second = reports.iter().find(|report| report.id == ids[1]).unwrap();
	assert_eq!(first.clinic, "clinic");
	assert_eq!(first.fields(), vec![("Answer", Some("Base".into()), Some("Clinic".into()))]);
	server.save(&form, Some(&ids[0]), &answer("Updated at base")).unwrap();
	assert!(server.resolve_conflict(first, false).is_err());
	let refreshed = server.conflicts().unwrap();
	let first = refreshed.iter().find(|report| report.id == ids[0]).unwrap();
	server.resolve_conflict(first, false).unwrap();
	server.resolve_conflict(second, true).unwrap();
	assert_eq!(server.conflict_count().unwrap(), 0);
	let preview = ready(copy.preview_send(None));
	assert_eq!(preview.counts().already_received, 2);
	ready(copy.send_offline(&preview, None, &test.dir.join("acknowledge.db")));
	assert_eq!(copy.offline_status().unwrap(), OfflineStatus::default());
	for (id, expected) in ids.iter().zip(["Updated at base", "Clinic"]) {
		assert_eq!(server.load(&form, id).unwrap(), answer(expected));
		assert_eq!(copy.load(&local, id).unwrap(), answer(expected));
	}
}

#[test]
fn updates_the_form_and_keeps_saved_records_and_pending_answers() {
	let Some(test) = Fixture::new() else { return };
	let (mut server, form) = cases(&test);
	let id = server.save(&form, None, &answer("Original")).unwrap();
	let mut copy = server
		.take_local_copy("Cases", &test.dir.join("clinic.db"), LocalCopy::FormAndRecords)
		.unwrap();
	let old = copy.form("Cases").unwrap();
	copy.save(&old, Some(&id), &answer("Pending")).unwrap();
	let page = server.add_page("Cases", "Follow-up").unwrap();
	server.add_field(
		"Cases",
		page.page_id,
		&FieldDef::new("Result", "Result", FieldType::Number),
	)
	.unwrap();
	assert!(matches!(copy.preview_send(None).unwrap(), SendOutcome::FormChanged));
	let backup = test.dir.join("before-update.db");
	assert!(ready(copy.update_offline_form(None, &backup)));
	let backup = Project::open(&backup).unwrap();
	assert!(backup.form("Cases").unwrap().field("Result").is_none());
	let updated = copy.form("Cases").unwrap();
	assert_eq!(
		copy.load(&updated, &id).unwrap(),
		[answer("Pending")[0].clone(), ("Result".into(), FieldValue::Missing)]
	);
	let preview = ready(copy.preview_send(None));
	assert_eq!(preview.counts().changed, 1);
	ready(copy.send_offline(&preview, None, &test.dir.join("updated-send.db")));
	assert_eq!(copy.offline_status().unwrap(), OfflineStatus::default());
	assert_eq!(copy.offline_source().unwrap().unwrap().form, "Cases");

	server.delete_field_and_data(&updated, form.fields[0].field_id).unwrap();
	let incompatible =
		copy.update_offline_form(None, &test.dir.join("before-refusal.db")).unwrap();
	assert_eq!(incompatible, SendOutcome::IncompatibleForm("Answer".into()));
	assert_eq!(copy.form("Cases").unwrap(), updated);
}

#[test]
fn base_sending_hours_are_copied_refreshed_and_cleared() {
	let Some(test) = Fixture::new() else { return };
	let (server, _) = cases(&test);
	server.db.batch("DROP TABLE SiebenSettings").unwrap();
	assert!(server.can_manage_offline().unwrap());
	assert_eq!(server.sending_hours().unwrap(), None);
	server.set_sending_hours(" Weekdays 09:00–17:00 ").unwrap();
	let copy = server
		.take_local_copy("Cases", &test.dir.join("clinic.db"), LocalCopy::FormOnly)
		.unwrap();
	assert_eq!(
		copy.offline_source().unwrap().unwrap().sending_hours.as_deref(),
		Some("Weekdays 09:00–17:00")
	);
	server.set_sending_hours("Monday mornings").unwrap();
	ready(copy.preview_send(None));
	assert_eq!(
		copy.offline_source().unwrap().unwrap().sending_hours.as_deref(),
		Some("Monday mornings")
	);
	server.set_sending_hours(" ").unwrap();
	ready(copy.preview_send(None));
	assert_eq!(copy.offline_source().unwrap().unwrap().sending_hours, None);
	assert!(copy.set_sending_hours("Any time").is_err());
}

/// Phone → the clinic's laptop, without internet → the base, later.
#[test]
fn a_phone_record_goes_on_to_the_base() {
	let Some(test) = Fixture::new() else { return };
	let (server, form) = cases(&test);
	let mut copy = server
		.take_local_copy("Cases", &test.dir.join("clinic.db"), LocalCopy::FormOnly)
		.unwrap();
	let local = copy.form("Cases").unwrap();
	copy.receive_record(&local, "from-a-phone", "phone", &answer("Yes")).unwrap();
	assert_eq!(copy.offline_status().unwrap().pending, 1);
	let preview = ready(copy.preview_send(None));
	ready(copy.send_offline(&preview, None, &test.dir.join("backup.db")));
	assert_eq!(server.load(&form, "from-a-phone").unwrap(), answer("Yes"));
	// the phone sends again, to the base this time: still one record
	let mut server = server;
	assert!(!server.receive_record(&form, "from-a-phone", "phone", &[]).unwrap().new);
	assert_eq!(server.records(&form).unwrap().len(), 1);
}

/// Clinics already hold copies of single forms: their fingerprint must stay.
#[test]
fn the_fingerprint_of_a_single_form_stays_as_it_was() {
	let Some(test) = Fixture::new() else { return };
	let mut server = test.project();
	server.add_form("Cases").unwrap();
	server.add_form("Unrelated").unwrap();
	let page = server.add_page("Cases", "Details").unwrap();
	for name in ["Result", "Ward"] {
		let mut choice = FieldDef::new(name, name, FieldType::LegalValues);
		choice.choices = vec!["Positive".into(), "Negative".into()];
		server.add_field("Cases", page.page_id, &choice).unwrap();
	}
	// the only thing in a design that is made at random
	server.db.exec("UPDATE metaFields SET UniqueId = Name", &[]).unwrap();
	let form = server.form("Cases").unwrap();
	server.set_show_if(&form, "Result", Some("1 = 1")).unwrap();
	server.set_show_if(&form, "Ward", Some("2 = 2")).unwrap();
	let copy = server
		.take_local_copy("Cases", &test.dir.join("clinic.db"), LocalCopy::FormOnly)
		.unwrap();
	let fingerprint = copy.offline_source().unwrap().unwrap().fingerprint;
	assert_eq!(fingerprint, "4f71a2eb32abdae6359ca81b2e95b22e3eac5307");
}
