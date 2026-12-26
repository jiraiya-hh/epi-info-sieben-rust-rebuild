//! Linked forms at a clinic: households and their members.

use super::tests::{answer, link, ready, Fixture};
use super::*;
use crate::project::{FieldDef, FieldType};

/// Households open Members; Other is not linked with them.
fn households(test: &Fixture) -> Project {
	let mut server = test.project();
	for name in ["Members", "Households", "Other"] {
		let page = server.add_form(name).unwrap().pages[0].page_id;
		server.add_field(name, page, &FieldDef::new("Answer", "Answer", FieldType::Text))
			.unwrap();
	}
	link(&mut server, "Households", "Members");
	server
}

fn add(project: &mut Project, form: &str, parent: Option<&str>, text: &str) -> String {
	let form = project.form(form).unwrap();
	let id = project.save(&form, None, &answer(text)).unwrap();
	if let Some(parent) = parent {
		project.set_parent(&form, &id, parent).unwrap();
	}
	id
}

fn change(project: &mut Project, form: &str, id: &str, text: &str) {
	project.save(&project.form(form).unwrap(), Some(id), &answer(text)).unwrap();
}

fn delete(project: &mut Project, form: &str, id: &str, deleted: bool) {
	project.set_deleted(&project.form(form).unwrap(), id, deleted).unwrap();
}

fn text(project: &Project, form: &str, id: &str) -> String {
	let form = project.form(form).unwrap();
	let values = project.load(&form, id).unwrap();
	values.iter()
		.find(|(name, _)| name == "Answer")
		.map(|(_, value)| format!("{value:?}"))
		.unwrap()
}

fn copy(test: &Fixture, server: &Project, form: &str, what: LocalCopy) -> Project {
	server.take_local_copy(form, &test.dir.join(format!("{form}-{what:?}.db")), what).unwrap()
}

fn send(test: &Fixture, copy: &Project) -> SendCounts {
	let preview = ready(copy.preview_send(None));
	let backup = test.dir.join(format!("{}.db", new_guid()));
	ready(copy.send_offline(&preview, None, &backup))
}

#[test]
fn a_copy_holds_the_whole_family() {
	let Some(test) = Fixture::new() else { return };
	let mut server = households(&test);
	let house = add(&mut server, "Households", None, "House");
	add(&mut server, "Members", Some(&house), "Member");
	// asked for by the form above or the one below: the same copy
	for form in ["Households", "Members"] {
		let empty = copy(&test, &server, form, LocalCopy::FormOnly);
		let mut names = empty.form_names().unwrap();
		names.sort();
		assert_eq!(names, ["Households", "Members"]);
		assert_eq!(empty.children("Members", &house).unwrap(), 0);
		let full = copy(&test, &server, form, LocalCopy::FormAndRecords);
		assert_eq!(full.children("Members", &house).unwrap(), 1);
		assert_eq!(full.offline_status().unwrap(), OfflineStatus::default());
		let button = full.form("Households").unwrap();
		assert_eq!(
			button.field("OpenMembers").unwrap().def.related.as_deref(),
			Some("Members")
		);
	}
}

#[test]
fn new_households_and_members_arrive_linked_and_once() {
	let Some(test) = Fixture::new() else { return };
	let server = households(&test);
	let mut clinic = copy(&test, &server, "Members", LocalCopy::FormOnly);
	let house = add(&mut clinic, "Households", None, "House");
	let member = add(&mut clinic, "Members", Some(&house), "Member");
	assert_eq!(clinic.offline_status().unwrap().pending, 2);
	assert_eq!(send(&test, &clinic).new, 2);
	assert_eq!(server.children("Members", &house).unwrap(), 1);
	assert_eq!(clinic.offline_status().unwrap(), OfflineStatus::default());
	assert_eq!(send(&test, &clinic), SendCounts::default());
	// a later member of a household the base already has, and a changed one
	add(&mut clinic, "Members", Some(&house), "Second");
	change(&mut clinic, "Members", &member, "Changed");
	let counts = send(&test, &clinic);
	assert_eq!((counts.new, counts.changed, counts.conflicts), (1, 1, 0));
	assert_eq!(server.children("Members", &house).unwrap(), 2);
	assert!(text(&server, "Members", &member).contains("Changed"));
}

#[test]
fn a_lost_reply_does_not_double_a_family() {
	let Some(test) = Fixture::new() else { return };
	let server = households(&test);
	let mut clinic = copy(&test, &server, "Households", LocalCopy::FormOnly);
	let house = add(&mut clinic, "Households", None, "House");
	add(&mut clinic, "Members", Some(&house), "Member");
	let preview = ready(clinic.preview_send(None));
	let lost = clinic.send_with_commit(&preview, None, &test.dir.join("lost.db"), |tx| {
		tx.commit()?;
		Err(DataError::ServerNotReachable)
	});
	assert!(lost.is_err());
	assert_eq!(clinic.offline_status().unwrap().pending, 2);
	assert_eq!(send(&test, &clinic).already_received, 2);
	assert_eq!(server.children("Members", &house).unwrap(), 1);
	assert_eq!(clinic.offline_status().unwrap(), OfflineStatus::default());
}

#[test]
fn a_member_of_a_deleted_household_waits_for_the_base() {
	let Some(test) = Fixture::new() else { return };
	let mut server = households(&test);
	let house = add(&mut server, "Households", None, "House");
	let mut clinic = copy(&test, &server, "Households", LocalCopy::FormAndRecords);
	delete(&mut server, "Households", &house, true);
	let member = add(&mut clinic, "Members", Some(&house), "Member");
	let counts = send(&test, &clinic);
	assert_eq!((counts.new, counts.conflicts), (0, 1));
	assert_eq!(clinic.offline_status().unwrap(), OfflineStatus { pending: 1, needs_check: 1 });
	let reports = server.conflicts().unwrap();
	assert_eq!((reports[0].form.as_str(), reports[0].parent_missing), ("Members", true));
	assert_eq!(server.children("Members", &house).unwrap(), 0);
	// the household is back: the member goes through by itself
	delete(&mut server, "Households", &house, false);
	assert!(!server.conflicts().unwrap()[0].parent_missing);
	assert_eq!(send(&test, &clinic).new, 1);
	assert_eq!(server.children("Members", &house).unwrap(), 1);
	assert_eq!(server.conflict_count().unwrap(), 0);
	assert!(text(&server, "Members", &member).contains("Member"));
	assert_eq!(clinic.offline_status().unwrap(), OfflineStatus::default());
}

#[test]
fn the_base_decides_about_a_member_without_household() {
	let Some(test) = Fixture::new() else { return };
	let mut server = households(&test);
	let house = add(&mut server, "Households", None, "House");
	let mut clinic = copy(&test, &server, "Households", LocalCopy::FormAndRecords);
	delete(&mut server, "Households", &house, true);
	let kept = add(&mut clinic, "Members", Some(&house), "Kept");
	let refused = add(&mut clinic, "Members", Some(&house), "Refused");
	assert_eq!(send(&test, &clinic).conflicts, 2);
	for report in server.conflicts().unwrap() {
		server.resolve_conflict(&report, report.id == kept).unwrap();
	}
	assert_eq!(send(&test, &clinic).already_received, 2);
	assert_eq!(server.children("Members", &house).unwrap(), 1);
	assert!(text(&server, "Members", &kept).contains("Kept"));
	let members = clinic.records(&clinic.form("Members").unwrap()).unwrap();
	assert!(members.iter().any(|record| record.global_id == refused && record.deleted));
	assert_eq!(clinic.offline_status().unwrap(), OfflineStatus::default());
}

#[test]
fn an_update_adds_a_linked_form_and_keeps_the_records() {
	let Some(test) = Fixture::new() else { return };
	let mut server = households(&test);
	let clinic_file = test.dir.join("clinic.db");
	let mut clinic =
		server.take_local_copy("Households", &clinic_file, LocalCopy::FormOnly).unwrap();
	let house = add(&mut clinic, "Households", None, "House");
	let member = add(&mut clinic, "Members", Some(&house), "Member");
	link(&mut server, "Members", "Other");
	assert!(matches!(clinic.preview_send(None).unwrap(), SendOutcome::FormChanged));
	assert!(ready(clinic.update_offline_form(None, &test.dir.join("before.db"))));
	assert_eq!(clinic.form_names().unwrap().len(), 3);
	assert_eq!(clinic.children("Members", &house).unwrap(), 1);
	add(&mut clinic, "Other", Some(&member), "Visit");
	assert_eq!(send(&test, &clinic).new, 3);
	assert_eq!(server.children("Members", &house).unwrap(), 1);
	assert_eq!(server.children("Other", &member).unwrap(), 1);
}

#[test]
fn an_update_never_drops_a_form_that_holds_records() {
	let Some(test) = Fixture::new() else { return };
	let mut server = households(&test);
	let clinic_file = test.dir.join("clinic.db");
	let mut clinic =
		server.take_local_copy("Households", &clinic_file, LocalCopy::FormOnly).unwrap();
	let members = server.form("Members").unwrap();
	let house = add(&mut clinic, "Households", None, "House");
	let member = add(&mut clinic, "Members", Some(&house), "Member");
	let form = server.form("Households").unwrap();
	let button = form.field("OpenMembers").unwrap().field_id;
	server.delete_field(&form, button).unwrap();
	server.delete_form(&members).unwrap();
	let refused = clinic.update_offline_form(None, &test.dir.join("one.db")).unwrap();
	assert_eq!(refused, SendOutcome::IncompatibleForm("Members".into()));
	assert!(text(&clinic, "Members", &member).contains("Member"));

	let empty = copy(&test, &server, "Other", LocalCopy::FormOnly);
	link(&mut server, "Other", "Households");
	assert!(ready(empty.update_offline_form(None, &test.dir.join("two.db"))));
	let form = server.form("Other").unwrap();
	let button = form.field("OpenHouseholds").unwrap().field_id;
	server.delete_field(&form, button).unwrap();
	assert!(ready(empty.update_offline_form(None, &test.dir.join("three.db"))));
	assert_eq!(empty.form_names().unwrap(), ["Other"]);
}
