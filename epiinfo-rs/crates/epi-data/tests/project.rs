//! Data entry storage: a project made here is an Epi Info 7 project — its
//! records read back through `epi_data::open` (Analysis READ), with value
//! labels; records save, change, delete (marked) and restore.

use epi_data::project::{validate, FieldDef, FieldType, FieldValue, Project};
use epi_data::{ColumnData, Date};
use std::path::PathBuf;

/// A fresh place for a test project: a file, or — with EPI_PG set to a
/// server address such as postgresql:/// — a fresh PostgreSQL database, so
/// every test here also runs on PostgreSQL.
fn tmp(name: &str) -> PathBuf {
	if let Ok(server) = std::env::var("EPI_PG") {
		let db = format!("epitest_{}", name.replace(['.', '-'], "_"));
		let admin = epi_data::db::Db::postgres(&format!("{server}postgres")).unwrap();
		admin.batch(&format!("DROP DATABASE IF EXISTS {db} WITH (FORCE)")).unwrap();
		admin.batch(&format!("CREATE DATABASE {db}")).unwrap();
		return PathBuf::from(format!("{server}{db}"));
	}
	let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("project-tests");
	std::fs::create_dir_all(&dir).unwrap();
	let p = dir.join(name);
	let _ = std::fs::remove_file(&p);
	p
}

fn field(name: &str, kind: FieldType) -> FieldDef {
	FieldDef::new(name, name, kind)
}

/// An outbreak form on two pages with one field of each kind.
fn outbreak(path: &std::path::Path) -> (Project, epi_data::project::Form) {
	let mut p = Project::create(path, "Outbreak").unwrap();
	let f = p.add_form("Cases").unwrap();
	let page1 = f.pages[0].page_id;
	p.add_field("Cases", page1, &field("Title", FieldType::Label)).unwrap();
	p.add_field("Cases", page1, &field("Name", FieldType::Text)).unwrap();
	let mut age = field("Age", FieldType::Number);
	(age.lower, age.upper, age.required) = (Some("0".into()), Some("120".into()), true);
	p.add_field("Cases", page1, &age).unwrap();
	let mut sex = field("Sex", FieldType::CommentLegal);
	sex.choices = vec!["1- Male".into(), "2- Female".into()];
	p.add_field("Cases", page1, &sex).unwrap();
	let page2 = p.add_page("Cases", "Exposure").unwrap().page_id;
	p.add_field("Cases", page2, &field("Ill", FieldType::YesNo)).unwrap();
	p.add_field("Cases", page2, &field("Onset", FieldType::Date)).unwrap();
	let mut food = field("Food", FieldType::Option);
	food.choices = vec!["Rice".into(), "Fish".into(), "Salad".into()];
	p.add_field("Cases", page2, &food).unwrap();
	let mut site = field("Site", FieldType::LegalValues);
	site.choices = vec!["Market".into(), "School".into()];
	p.add_field("Cases", page2, &site).unwrap();
	let f = p.form("Cases").unwrap();
	(p, f)
}

fn v(name: &str, val: FieldValue) -> (String, FieldValue) {
	(name.to_string(), val)
}

#[test]
fn enter_records_and_read_them_in_analysis() {
	let path = tmp("outbreak.db");
	let (mut p, f) = outbreak(&path);
	assert_eq!(f.pages.len(), 2);
	assert_eq!(
		f.fields.iter().map(|x| x.def.name.as_str()).collect::<Vec<_>>(),
		["Title", "Name", "Age", "Sex", "Ill", "Onset", "Food", "Site"]
	);
	let a = p
		.save(
			&f,
			None,
			&[
				v("Name", FieldValue::Text("Ma Hla".into())),
				v("Age", FieldValue::Number(34.0)),
				v("Sex", FieldValue::Text("2- Female".into())),
				v("Ill", FieldValue::Bool(true)),
				v("Onset", FieldValue::Date(Date::from_ymd(2026, 11, 28).unwrap())),
				v("Food", FieldValue::Choice(1)),
				v("Site", FieldValue::Text("Market".into())),
			],
		)
		.unwrap();
	let b = p
		.save(
			&f,
			None,
			&[
				v("Name", FieldValue::Text("Ko Aung".into())),
				v("Age", FieldValue::Number(7.0)),
				v("Ill", FieldValue::Bool(false)),
			],
		)
		.unwrap();
	// change a field of the first record; others stay
	p.save(&f, Some(&a), &[v("Age", FieldValue::Number(35.0))]).unwrap();
	let back = p.load(&f, &a).unwrap();
	assert!(back.contains(&v("Age", FieldValue::Number(35.0))));
	assert!(back.contains(&v("Sex", FieldValue::Text("2".into())))); // the code is stored
	assert!(back.contains(&v("Food", FieldValue::Choice(1))));

	// Analysis reads the project: labels for Sex and Food, yes/no, dates
	let d = epi_data::open(&path, Some("Cases")).unwrap();
	assert_eq!(d.rows(), 2);
	let col = |n: &str| d.column(n).unwrap();
	assert_eq!(col("Sex").label(0).as_deref(), Some("Female"));
	assert_eq!(col("Food").label(0).as_deref(), Some("Fish"));
	assert!(
		matches!(&col("Ill").data, ColumnData::YesNo(x) if x == &vec![Some(true), Some(false)])
	);
	assert!(
		matches!(&col("Onset").data, ColumnData::Date(x) if x[0] == Date::from_ymd(2026, 11, 28))
	);
	assert!(d.column("Title").is_none()); // labels hold no data

	// delete: gone from Analysis, kept in the file, restorable
	p.set_deleted(&f, &b, true).unwrap();
	assert_eq!(epi_data::open(&path, Some("Cases")).unwrap().rows(), 1);
	assert_eq!(p.records(&f).unwrap().iter().filter(|r| r.deleted).count(), 1);
	p.set_deleted(&f, &b, false).unwrap();
	assert_eq!(epi_data::open(&path, Some("Cases")).unwrap().rows(), 2);

	// reopen the file
	let p2 = Project::open(&path).unwrap();
	assert_eq!(p2.form_names().unwrap(), ["Cases"]);
	assert_eq!(p2.records(&p2.form("Cases").unwrap()).unwrap().len(), 2);
}

#[test]
fn rules_are_checked() {
	let path = tmp("rules.db");
	let (mut p, f) = outbreak(&path);
	let age = &f.field("Age").unwrap().def;
	assert!(validate(age, &FieldValue::Missing).unwrap_err().contains("required"));
	assert!(validate(age, &FieldValue::Number(130.0))
		.unwrap_err()
		.contains("between 0 and 120"));
	assert!(validate(age, &FieldValue::Number(40.0)).is_ok());
	let site = &f.field("Site").unwrap().def;
	assert!(validate(site, &FieldValue::Text("Mosque".into())).is_err());
	let food = &f.field("Food").unwrap().def;
	assert!(validate(food, &FieldValue::Choice(3)).is_err());
	// a save with a bad value changes nothing
	assert!(p.save(&f, None, &[v("Age", FieldValue::Number(-1.0))]).is_err());
	assert!(p.records(&f).unwrap().is_empty());
	// names
	assert!(p
		.add_field("Cases", f.pages[0].page_id, &field("Age", FieldType::Text))
		.unwrap_err()
		.to_string()
		.contains("already"));
	assert!(p
		.add_field("Cases", f.pages[0].page_id, &field("first name", FieldType::Text))
		.unwrap_err()
		.to_string()
		.contains("not a valid name"));
	assert!(p
		.add_field("Cases", f.pages[0].page_id, &field("UniqueKey", FieldType::Text))
		.is_err());
	assert!(p.add_form("Cases").is_err());
	assert!(Project::create(&path, "Again").is_err());
}

#[test]
fn page_added_after_records_exist() {
	let path = tmp("later.db");
	let (mut p, f) = outbreak(&path);
	let g = p
		.save(
			&f,
			None,
			&[
				v("Name", FieldValue::Text("A".into())),
				v("Age", FieldValue::Number(1.0)),
			],
		)
		.unwrap();
	let page3 = p.add_page("Cases", "Follow-up").unwrap().page_id;
	p.add_field("Cases", page3, &field("Recovered", FieldType::YesNo)).unwrap();
	let f = p.form("Cases").unwrap();
	p.save(&f, Some(&g), &[v("Recovered", FieldValue::Bool(true))]).unwrap();
	let d = epi_data::open(&path, Some("Cases")).unwrap();
	assert!(
		matches!(&d.column("Recovered").unwrap().data, ColumnData::YesNo(x) if x == &vec![Some(true)])
	);
}

/// Designing: change, rename, retype, move and delete fields; pages. Name
/// and type are locked once records exist; a field with data stays.
#[test]
fn design_changes() {
	let path = tmp("design.db");
	let (mut p, f) = outbreak(&path);
	let id = |f: &epi_data::project::Form, n: &str| f.field(n).unwrap().field_id;
	// before any record: rename and retype freely
	let mut age = f.field("Age").unwrap().def.clone();
	age.name = "AgeYears".into();
	age.prompt = "Age in years".into();
	p.update_field(&f, id(&f, "Age"), &age).unwrap();
	let f = p.form("Cases").unwrap();
	let mut site = f.field("Site").unwrap().def.clone();
	site.kind = FieldType::Text;
	site.choices.clear();
	p.update_field(&f, id(&f, "Site"), &site).unwrap();
	let f = p.form("Cases").unwrap();
	assert_eq!(f.field("AgeYears").unwrap().def.prompt, "Age in years");
	assert_eq!(f.field("Site").unwrap().def.kind, FieldType::Text);
	// move Name below AgeYears on page 1
	p.move_field(&f, id(&f, "Name"), false).unwrap();
	let f = p.form("Cases").unwrap();
	let page1: Vec<&str> =
		f.fields.iter()
			.filter(|x| x.page_id == f.pages[0].page_id)
			.map(|x| x.def.name.as_str())
			.collect();
	assert_eq!(page1, ["Title", "AgeYears", "Name", "Sex"]);
	// a record; now name and type are locked, but prompt and rules can change
	let g = p
		.save(
			&f,
			None,
			&[
				v("AgeYears", FieldValue::Number(40.0)),
				v("Site", FieldValue::Text("Market".into())),
			],
		)
		.unwrap();
	let mut a2 = f.field("AgeYears").unwrap().def.clone();
	a2.upper = Some("110".into());
	p.update_field(&f, id(&f, "AgeYears"), &a2).unwrap();
	a2.name = "Years".into();
	assert!(p
		.update_field(&f, id(&f, "AgeYears"), &a2)
		.unwrap_err()
		.to_string()
		.contains("already has records"));
	let mut s2 = f.field("Sex").unwrap().def.clone();
	s2.choices.push("3- Other".into());
	p.update_field(&f, id(&f, "Sex"), &s2).unwrap();
	let f = p.form("Cases").unwrap();
	assert_eq!(f.field("Sex").unwrap().def.choices.len(), 3);
	assert_eq!(f.field("AgeYears").unwrap().def.upper.as_deref(), Some("110"));
	// delete: a field with data stays; an empty one goes
	assert!(p
		.delete_field(&f, id(&f, "AgeYears"))
		.unwrap_err()
		.to_string()
		.contains("has data"));
	p.delete_field(&f, id(&f, "Name")).unwrap();
	let f = p.form("Cases").unwrap();
	assert!(f.field("Name").is_none());
	assert_eq!(
		p.load(&f, &g).unwrap().iter().find(|(n, _)| n == "AgeYears").unwrap().1,
		FieldValue::Number(40.0)
	);
	// pages
	let extra = p.add_page("Cases", "Spare").unwrap().page_id;
	p.rename_page(extra, "Lab results").unwrap();
	let f = p.form("Cases").unwrap();
	assert_eq!(f.pages[2].name, "Lab results");
	assert!(p
		.delete_page(&f, f.pages[0].page_id)
		.unwrap_err()
		.to_string()
		.contains("fields first"));
	p.delete_page(&f, extra).unwrap();
	assert_eq!(p.form("Cases").unwrap().pages.len(), 2);
	// Analysis still reads it
	assert_eq!(epi_data::open(&path, Some("Cases")).unwrap().rows(), 1);
}

/// Permanent removal: records (one, or all marked deleted), a field with its
/// data, a whole form.
#[test]
fn permanent_removal() {
	let path = tmp("purge.db");
	let (mut p, f) = outbreak(&path);
	let a = p
		.save(
			&f,
			None,
			&[
				v("Age", FieldValue::Number(30.0)),
				v("Name", FieldValue::Text("dummy".into())),
			],
		)
		.unwrap();
	let b = p.save(&f, None, &[v("Age", FieldValue::Number(40.0))]).unwrap();
	let c = p.save(&f, None, &[v("Age", FieldValue::Number(50.0))]).unwrap();
	p.purge_record(&f, &a).unwrap();
	assert_eq!(p.records(&f).unwrap().len(), 2);
	p.set_deleted(&f, &b, true).unwrap();
	assert_eq!(p.purge_deleted(&f).unwrap(), 1);
	let left: Vec<String> = p.records(&f).unwrap().into_iter().map(|r| r.global_id).collect();
	assert_eq!(left, std::slice::from_ref(&c));
	// a field with data: refused normally, removed with its data on request
	let age = f.field("Age").unwrap().field_id;
	assert_eq!(p.values_in(&f, age).unwrap(), 1);
	assert!(p.delete_field(&f, age).is_err());
	p.delete_field_and_data(&f, age).unwrap();
	let f = p.form("Cases").unwrap();
	assert!(f.field("Age").is_none());
	assert_eq!(epi_data::open(&path, Some("Cases")).unwrap().rows(), 1);
	// the whole form
	p.delete_form(&f).unwrap();
	assert!(p.form_names().unwrap().is_empty());
	let g = p.add_form("Cases").unwrap(); // the name is free again
	assert_eq!(g.fields.len(), 0);
}

/// "Show only if" rules: stored, written as Epi Info check code, kept in
/// step when fields are renamed or deleted.
#[test]
fn show_if_rules() {
	use epi_data::project::{mentions, rename_in};
	assert!(mentions("Ill = (+) AND Age >= 12", "age"));
	assert!(!mentions("Village = \"Agee\"", "Age"));
	assert_eq!(
		rename_in("Age >= 12 AND Note = \"Age\"", "Age", "Years"),
		"Years >= 12 AND Note = \"Age\""
	);
	let path = tmp("showif.db");
	let (mut p, f) = outbreak(&path);
	p.set_show_if(&f, "Onset", Some("Ill = (+)")).unwrap();
	p.set_show_if(&f, "Food", Some("Ill = (+) AND Age >= 5")).unwrap();
	assert_eq!(
		p.show_if_rules(&f).unwrap(),
		[
			("Onset".to_string(), "Ill = (+)".to_string()),
			("Food".to_string(), "Ill = (+) AND Age >= 5".to_string())
		]
	);
	// rename Age (no records yet): the rule follows
	let mut age = f.field("Age").unwrap().def.clone();
	age.name = "Years".into();
	p.update_field(&f, f.field("Age").unwrap().field_id, &age).unwrap();
	let f = p.form("Cases").unwrap();
	assert_eq!(p.show_if_rules(&f).unwrap()[1].1, "Ill = (+) AND Years >= 5");
	// deleting a field drops its rule; removing a rule
	p.delete_field(&f, f.field("Food").unwrap().field_id).unwrap();
	let f = p.form("Cases").unwrap();
	p.set_show_if(&f, "Onset", None).unwrap();
	assert!(p.show_if_rules(&f).unwrap().is_empty());
}

#[test]
fn related_forms() {
	let path = tmp("household.db");
	let mut p = Project::create(&path, "Survey").unwrap();
	let h = p.add_form("Household").unwrap();
	let m = p.add_form("Members").unwrap();
	p.add_field("Household", h.pages[0].page_id, &field("Village", FieldType::Text)).unwrap();
	p.add_field("Members", m.pages[0].page_id, &field("Name", FieldType::Text)).unwrap();
	// the button needs a target, and not its own form
	assert!(p
		.add_field("Household", h.pages[0].page_id, &field("People", FieldType::Related))
		.is_err());
	let mut own = field("People", FieldType::Related);
	own.related = Some("Household".into());
	assert!(p.add_field("Household", h.pages[0].page_id, &own).is_err());
	let mut btn = field("People", FieldType::Related);
	btn.related = Some("Members".into());
	p.add_field("Household", h.pages[0].page_id, &btn).unwrap();
	let h = p.form("Household").unwrap();
	let people = h.fields.iter().find(|f| f.def.name == "People").unwrap();
	assert_eq!(people.def.related.as_deref(), Some("Members"));

	let m = p.form("Members").unwrap();
	let a = p.save(&h, None, &[v("Village", FieldValue::Text("Loikaw".into()))]).unwrap();
	let b = p.save(&h, None, &[v("Village", FieldValue::Text("Demoso".into()))]).unwrap();
	for (name, parent) in [("Mya", &a), ("Hla", &a), ("Aung", &b)] {
		let id = p.save(&m, None, &[v("Name", FieldValue::Text(name.into()))]).unwrap();
		p.set_parent(&m, &id, parent).unwrap();
	}
	assert_eq!(p.children("Members", &a).unwrap(), 2);
	assert_eq!(p.children("Members", &b).unwrap(), 1);

	// Analysis: the parent shows GlobalRecordId, the child FKEY, so RELATE joins them
	let hd = epi_data::open(&path, Some("Household")).unwrap();
	let md = epi_data::open(&path, Some("Members")).unwrap();
	assert!(hd.column("People").is_none());
	assert!(hd.column("FKEY").is_none() && md.column("GlobalRecordId").is_none());
	let text = |c: &epi_data::Column| match &c.data {
		ColumnData::Text(x) => x.clone(),
		_ => panic!("text"),
	};
	let gid = text(hd.column("GlobalRecordId").unwrap());
	let fk = text(md.column("FKEY").unwrap());
	assert_eq!(gid, vec![Some(a.clone()), Some(b.clone())]);
	assert_eq!(fk, vec![Some(a.clone()), Some(a), Some(b)]);
}

/// Visits can be reached from a household and from its members: deleting the
/// household takes the visits of both, and those of other households stay.
#[test]
fn delete_follows_a_form_linked_from_two_others() {
	let path = tmp("two_links.db");
	let mut p = Project::create(&path, "Survey").unwrap();
	for name in ["Household", "Members", "Visits"] {
		let f = p.add_form(name).unwrap();
		p.add_field(name, f.pages[0].page_id, &field("Note", FieldType::Text)).unwrap();
	}
	for (from, to) in [("Household", "Members"), ("Household", "Visits"), ("Members", "Visits")]
	{
		let page = p.form(from).unwrap().pages[0].page_id;
		let mut link = field(&format!("To{to}"), FieldType::Related);
		link.related = Some(to.into());
		p.add_field(from, page, &link).unwrap();
	}
	let mut add = |form: &str, parent: Option<&str>| {
		let f = p.form(form).unwrap();
		let id = p.save(&f, None, &[v("Note", FieldValue::Text("x".into()))]).unwrap();
		if let Some(parent) = parent {
			p.set_parent(&f, &id, parent).unwrap();
		}
		id
	};
	let home = add("Household", None);
	let member = add("Members", Some(&home));
	add("Visits", Some(&home));
	add("Visits", Some(&member));
	let other = add("Household", None);
	add("Visits", Some(&other));

	let household = p.form("Household").unwrap();
	let plan = p.cascade_plan(&household, &[1]).unwrap();
	assert_eq!((plan.records, plan.related), (1, 3));
	assert!(!p.cascade_backup_rows(&plan).unwrap().is_empty());
	p.cascade_execute(&plan).unwrap();
	assert_eq!(p.children("Visits", &home).unwrap(), 0);
	assert_eq!(p.children("Visits", &member).unwrap(), 0);
	assert_eq!(p.children("Visits", &other).unwrap(), 1);
}

/// Several people entering at once (PostgreSQL only): every record is kept
/// and gets its own number.
#[test]
fn several_people_at_once() {
	if std::env::var("EPI_PG").is_err() {
		return;
	}
	let path = tmp("together.db");
	let mut p = Project::create(&path, "Shared").unwrap();
	let f = p.add_form("Cases").unwrap();
	p.add_field("Cases", f.pages[0].page_id, &field("Name", FieldType::Text)).unwrap();
	drop(p);
	let threads: Vec<_> = (0..4)
		.map(|k| {
			let path = path.clone();
			std::thread::spawn(move || {
				let mut p = Project::open(&path).unwrap();
				let f = p.form("Cases").unwrap();
				for i in 0..25 {
					p.save(
						&f,
						None,
						&[v(
							"Name",
							FieldValue::Text(format!(
								"person {k} record {i}"
							)),
						)],
					)
					.unwrap();
				}
			})
		})
		.collect();
	for t in threads {
		t.join().unwrap();
	}
	let p = Project::open(&path).unwrap();
	let r = p.records(&p.form("Cases").unwrap()).unwrap();
	assert_eq!(r.len(), 100);
	let mut keys: Vec<i64> = r.iter().map(|x| x.unique_key).collect();
	keys.dedup();
	assert_eq!(keys, (1..=100).collect::<Vec<_>>());
	assert_eq!(epi_data::open(&path, Some("Cases")).unwrap().rows(), 100);
}

/// A form made in Epi Info 7 keeps its own check code when rules are added
/// in our designer: ours go below the mark, theirs stay as written. A
/// project made here (no mark) stays ours alone.
#[test]
fn epi_info_check_code_is_kept() {
	use epi_data::project::{RuleKind, RULES_MARK};
	let path = tmp("checkcode.db");
	let (mut p, f) = outbreak(&path);
	// ours alone: under the mark, so it is never taken for Epi Info's
	p.set_rule(&f, "Age", RuleKind::Check, Some(("Age < 130", "too old"))).unwrap();
	let ours = p.check_code(&f).unwrap();
	assert!(ours.contains("IF NOT (Age < 130)") && ours.starts_with(RULES_MARK), "{ours}");
	assert_eq!(p.foreign_check_code(&f).unwrap(), "");
	p.set_rule(&f, "Age", RuleKind::Check, None).unwrap();
	assert_eq!(p.check_code(&f).unwrap().trim(), "");

	// as if made in Epi Info 7
	let theirs = "Field Age\n\tAfter\n\t\tIF Age > 100 THEN\n\t\t\tDIALOG \"Check the age\"\n\t\tEND\n\tEnd-After\nEnd-Field";
	let db = epi_data::db::Db::open(&path.display().to_string()).unwrap();
	db.exec(
		"UPDATE metaViews SET CheckCode = ?1 WHERE ViewId = ?2",
		&[epi_data::db::Val::Text(theirs.into()), epi_data::db::Val::Int(f.view_id)],
	)
	.unwrap();
	drop(db);
	p.set_rule(&f, "Age", RuleKind::Check, Some(("Age < 130", "too old"))).unwrap();
	let both = p.check_code(&f).unwrap();
	assert!(both.starts_with(theirs), "{both}");
	assert!(both.contains(RULES_MARK) && both.contains("IF NOT (Age < 130)"), "{both}");
	assert_eq!(p.foreign_check_code(&f).unwrap(), theirs);
	// our rule removed: theirs alone, as it was
	p.set_rule(&f, "Age", RuleKind::Check, None).unwrap();
	assert_eq!(p.check_code(&f).unwrap(), theirs);
	// the guided editor uses the same writer: its edits keep our marked Rules
	p.set_rule(&f, "Age", RuleKind::Check, Some(("Age < 130", "too old"))).unwrap();
	let edited = theirs.replace("Age > 100", "Age > 90");
	p.write_foreign_check_code(&f, &edited).unwrap();
	let both = p.check_code(&f).unwrap();
	assert!(both.starts_with(&edited) && both.contains(RULES_MARK), "{both}");
	assert!(both.contains("IF NOT (Age < 130)"), "{both}");
	assert_eq!(p.foreign_check_code(&f).unwrap(), edited);
}

#[test]
fn failed_grid_write_rolls_back_record_and_link() {
	let path = tmp("atomic-save.db");
	let (mut project, form) = outbreak(&path);
	let values = vec![("Name".into(), FieldValue::Text("draft".into()))];
	let missing_grid = vec![("missing grid".into(), vec![])];
	assert!(project
		.save_with_details(&form, None, &values, &missing_grid, Some("parent"))
		.is_err());
	drop(project);
	let mut project = Project::open(&path).unwrap();
	assert!(project.records(&form).unwrap().is_empty());
	let (gid, _) =
		project.save_with_details(&form, None, &values, &[], Some("parent")).unwrap();
	let records = project.records(&form).unwrap();
	assert_eq!(records.len(), 1);
	assert_eq!(records[0].global_id, gid);
	assert_eq!(records[0].fkey.as_deref(), Some("parent"));
}

/// Older projects saved our rules without the mark. Moving a field reorders
/// the blocks; they are still ours, so they are not run as Epi Info code,
/// and the next rule edit leaves one copy, not two.
#[test]
fn unmarked_rules_are_still_ours_after_a_move() {
	use epi_data::project::{RuleKind, RULES_MARK};
	let path = tmp("unmarked.db");
	let (mut p, f) = outbreak(&path);
	p.set_rule(&f, "Age", RuleKind::Check, Some(("Age < 130", "too old"))).unwrap();
	p.set_rule(&f, "Name", RuleKind::Check, Some(("Name <> \"x\"", "not x"))).unwrap();
	// as an older version stored it: no mark, blocks in another order
	let ours = p.check_code(&f).unwrap().replace(&format!("{RULES_MARK}\n"), "");
	let mut blocks: Vec<&str> = ours.split_inclusive("End-Field\n").collect();
	blocks.reverse();
	let old = blocks.concat();
	assert_ne!(old, ours, "the test needs a different order");
	let db = epi_data::db::Db::open(&path.display().to_string()).unwrap();
	db.exec(
		"UPDATE metaViews SET CheckCode = ?1 WHERE ViewId = ?2",
		&[epi_data::db::Val::Text(old), epi_data::db::Val::Int(f.view_id)],
	)
	.unwrap();
	drop(db);
	assert_eq!(p.foreign_check_code(&f).unwrap(), "", "still ours");
	p.set_rule(&f, "Age", RuleKind::Check, Some(("Age < 120", "too old"))).unwrap();
	let now = p.check_code(&f).unwrap();
	assert_eq!(now.matches("IF NOT").count(), 2, "{now}"); // Age and Name, once each
	assert!(now.starts_with(RULES_MARK) && now.contains("Age < 120"), "{now}");
}

/// DELETE TABLES drops a form's data table and keeps its design; opening the
/// form puts the tables back empty (as Epi Info 7's Enter does) and new
/// records save. Works on PostgreSQL too (EPI_PG).
#[test]
fn missing_data_tables_come_back_empty() {
	let path = tmp("missing-tables.db");
	let (mut p, f) = outbreak(&path);
	p.save(
		&f,
		None,
		&[v("Name", FieldValue::Text("Ann".into())), v("Age", FieldValue::Number(30.0))],
	)
	.unwrap();
	let page_tables: Vec<String> =
		f.pages.iter().map(|pg| format!("{}{}", f.name, pg.page_id)).collect();
	drop(p);
	let raw = if path.to_string_lossy().starts_with("postgresql:") {
		epi_data::db::Db::postgres(&path.to_string_lossy()).unwrap()
	} else {
		epi_data::db::Db::sqlite(&path).unwrap()
	};
	raw.batch("DROP TABLE \"Cases\"").unwrap();
	raw.batch(&format!("DROP TABLE \"{}\"", page_tables[0])).unwrap();
	drop(raw);

	let mut p = Project::open(&path).unwrap();
	let f = p.form("Cases").unwrap();
	assert!(p.records(&f).unwrap().is_empty());
	let id = p
		.save(
			&f,
			None,
			&[
				v("Name", FieldValue::Text("Ben".into())),
				v("Age", FieldValue::Number(41.0)),
			],
		)
		.unwrap();
	let back = p.load(&f, &id).unwrap();
	assert!(
		back.iter().any(|(n, val)| n == "Name" && *val == FieldValue::Text("Ben".into())),
		"{back:?}"
	);
	// Analysis READ of the form works too
	let d = epi_data::open(&path, Some("Cases")).unwrap();
	assert_eq!(d.rows(), 1);
}

/// Format menu storage: a page background (colour and picture), the
/// default label alignment, a field's fonts and a group's members; read
/// back as stored. Runs on PostgreSQL too (EPI_PG).
#[test]
fn page_background_fonts_alignment_and_group_round_trip() {
	use epi_data::project::{Background, FontSpec};
	let path = tmp("format.db");
	let (mut p, mut form) = outbreak(&path);
	let page = form.pages[0].page_id;
	let picture = vec![0x89, b'P', b'N', b'G', 1, 2, 3, 4];
	let b = Background {
		color: Some(0xFF11_2233),
		image: Some(picture),
		layout: "Stretch".into(),
	};
	p.set_background(page, Some(&b)).unwrap();
	// a second background replaces the first (its picture is not left behind)
	let b2 = Background { color: None, ..b.clone() };
	p.set_background(page, Some(&b2)).unwrap();
	p.set_label_align(&mut form, true).unwrap();
	let mut age = form.field("Age").unwrap().clone();
	age.def.prompt_font = Some(FontSpec::new("Segoe UI", "Bold", 11.25));
	p.update_field(&form, age.field_id, &age.def).unwrap();
	let mut group = p
		.add_field("Cases", page, &FieldDef::new("Box", "About you", FieldType::Group))
		.unwrap();
	p.set_group_members(&mut group, &["Name".to_string(), "Age".to_string()]).unwrap();
	let back = Project::open(&path).unwrap().form("Cases").unwrap();
	assert_eq!(back.pages[0].background.as_ref(), Some(&b2));
	assert!(back.label_beside);
	assert_eq!(back.field("Age").unwrap().def.prompt_font.as_ref().unwrap().size, 11.25);
	assert_eq!(back.field("Box").unwrap().def.choices, vec!["Name", "Age"]);
	p.set_background(page, None).unwrap();
	assert_eq!(Project::open(&path).unwrap().form("Cases").unwrap().pages[0].background, None);
}

/// A project imported from Access has plain id columns (and 0.2.1 could
/// leave a form without an id): opening it makes new forms work again.
#[test]
fn forms_can_be_added_to_an_imported_project() {
	use epi_data::project::Project;
	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("imported.db");
	drop(Project::create_with(&path, "P", |p| p.add_form("First").map(|_| ())).unwrap());
	let c = rusqlite::Connection::open(&path).unwrap();
	for table in ["metaViews", "metaPages", "metaFields"] {
		c.execute_batch(&format!(
			"CREATE TABLE plain AS SELECT * FROM {table}; DROP TABLE {table}; ALTER TABLE plain RENAME TO {table};"
		))
		.unwrap();
	}
	c.execute_batch("INSERT INTO metaViews (Name) VALUES ('Broken'); CREATE TABLE Broken (UniqueKey INTEGER PRIMARY KEY, GlobalRecordId TEXT);")
		.unwrap();
	drop(c);
	let mut p = Project::open(&path).unwrap();
	assert_eq!(p.form("Broken").unwrap().pages.len(), 1);
	let made = p.add_form("TestF").unwrap();
	assert_eq!(made.pages.len(), 1);
	assert_eq!(p.add_page("First", "Page 2").unwrap().position, 1);
	drop(p);
	let p = Project::open(&path).unwrap();
	assert_eq!(p.form_names().unwrap(), ["First", "Broken", "TestF"]);
	assert_eq!(p.form("First").unwrap().pages.len(), 2);
}
