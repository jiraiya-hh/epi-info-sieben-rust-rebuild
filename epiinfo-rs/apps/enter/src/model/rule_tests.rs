	use super::*;
	use epi_data::project::FieldDef;
	use std::path::PathBuf;

	/// The demo form with rules: Onset and Fever only for the ill; an
	/// Interview date starting as today; Onset not after Interview;
	/// AgeMonths worked out from Age.
	fn with_rules(name: &str) -> Entry {
		let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
			.join("../../target/tmp-enter-tests");
		std::fs::create_dir_all(&dir).unwrap();
		let p = dir.join(name);
		let _ = std::fs::remove_file(&p);
		create_demo(&p).unwrap();
		let mut pr = Project::open(&p).unwrap();
		let f = pr.form("Outbreak").unwrap();
		let page2 = f.pages[1].page_id;
		pr.add_field(
			"Outbreak",
			page2,
			&FieldDef::new("Interview", "Interview date", FieldType::Date),
		)
		.unwrap();
		pr.add_field(
			"Outbreak",
			f.pages[0].page_id,
			&FieldDef::new("AgeMonths", "Age in months", FieldType::Number),
		)
		.unwrap();
		let f = pr.form("Outbreak").unwrap();
		pr.set_rule(&f, "Onset", RuleKind::ShowIf, Some(("Ill = (+)", ""))).unwrap();
		pr.set_rule(&f, "Fever", RuleKind::ShowIf, Some(("Ill = (+)", ""))).unwrap();
		pr.set_rule(&f, "Interview", RuleKind::Default, Some(("SYSTEMDATE", ""))).unwrap();
		pr.set_rule(
			&f,
			"Onset",
			RuleKind::Check,
			Some(("Onset <= Interview", "Onset cannot be after the interview")),
		)
		.unwrap();
		pr.set_rule(&f, "AgeMonths", RuleKind::Calculate, Some(("Age * 12", ""))).unwrap();
		Entry::open(pr, "Outbreak").unwrap()
	}

	fn idx(e: &Entry, n: &str) -> usize {
		e.form.fields.iter().position(|f| f.def.name == n).unwrap()
	}

	#[test]
	fn skip_default_check_calculate() {
		let mut e = with_rules("rules.db");
		assert!(e.rule_problems.is_empty(), "{:?}", e.rule_problems);
		// a new record: the interview date starts as today, and that alone is no change
		let today = epi_data::DateTime::local_now().date().to_string();
		assert_eq!(e.buf[idx(&e, "Interview")], today);
		assert!(!e.changed());
		// not ill: Onset and Fever hidden
		let (ill, onset, fever) = (idx(&e, "Ill"), idx(&e, "Onset"), idx(&e, "Fever"));
		let k = idx(&e, "CaseID");
		e.buf[k] = "A1".into();
		e.buf[ill] = "No".into();
		e.buf[onset] = "2026-11-01".into(); // typed before answering Ill
		assert!(!e.shown()[onset] && !e.shown()[fever]);
		// calculated
		let k = idx(&e, "Age");
		e.buf[k] = "30".into();
		e.calculate();
		assert_eq!(e.buf[idx(&e, "AgeMonths")], "360");
		assert!(e.save().unwrap());
		let g = e.records.last().unwrap().global_id.clone();
		let stored = e.project.load(&e.form, &g).unwrap();
		// the hidden Onset was cleared; AgeMonths stored
		assert!(stored.contains(&("Onset".to_string(), FieldValue::Missing)));
		assert!(stored.contains(&("AgeMonths".to_string(), FieldValue::Number(360.0))));
		// ill: Onset shows, and must not be after the interview
		e.buf[ill] = "Yes".into();
		assert!(e.shown()[onset]);
		e.buf[onset] = "2026-12-30".into();
		let k = idx(&e, "Interview");
		e.buf[k] = "2026-12-01".into();
		assert!(!e.save().unwrap());
		assert_eq!(
			e.errors,
			vec![(onset, "Onset cannot be after the interview".to_string())]
		);
		e.buf[onset] = "2026-11-28".into();
		assert!(e.save().unwrap());
		// an empty Onset cannot be checked yet: no complaint
		e.buf[onset].clear();
		assert!(e.save().unwrap(), "{:?}", e.errors);
	}

	#[test]
	fn builder_writes_conditions() {
		let e = with_rules("builder.db");
		use crate::design::condition_text as c;
		assert_eq!(c(&e.form, "Ill", "=", "Yes").as_deref(), Some("Ill = (+)"));
		assert_eq!(c(&e.form, "Sex", "=", "2- Female").as_deref(), Some("Sex = \"2\""));
		assert_eq!(c(&e.form, "Age", ">=", "12").as_deref(), Some("Age >= 12"));
		assert_eq!(c(&e.form, "Outcome", "<>", "Died").as_deref(), Some("Outcome <> 2"));
		assert_eq!(
			c(&e.form, "Village", "=", "Loikaw").as_deref(),
			Some("Village = \"Loikaw\"")
		);
		assert!(c(&e.form, "Age", ">=", "twelve").is_none());
		// each parses
		for t in ["Ill = (+)", "Sex = \"2\" AND Age >= 12", "Outcome <> 2"] {
			epi_analysis::program::parse_expr(t).unwrap();
		}
	}
