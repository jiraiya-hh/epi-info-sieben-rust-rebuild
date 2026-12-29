use super::*;

#[test]
fn select_picker_replaces_only_the_selected_variable() {
	let mut text = "အသက် > 18 AND Old = 1".to_string();
	let at = text.find("Old").unwrap();
	let start = text[..at].chars().count();
	insert_field(&mut text, Some((start + 3, start)), "Visit date");
	assert_eq!(text, "အသက် > 18 AND [Visit date] = 1");
}

#[test]
fn names_with_spaces_are_bracketed() {
	assert_eq!(q("AGE"), "AGE");
	assert_eq!(q("Age in years"), "[Age in years]");
	assert_eq!(q("2nd"), "[2nd]");
}

#[test]
fn commands_are_written_as_epi_info_reads_them() {
	let d = Dialog::Tables(TablesD {
		exposures: vec!["VANILLA".into()],
		outcome: "ILL".into(),
		strata: "SEX".into(),
		..Default::default()
	});
	assert_eq!(d.command().unwrap(), "TABLES VANILLA ILL STRATAVAR=SEX");
	let d = Dialog::Freq(FreqD {
		vars: vec!["ILL".into(), "Onset time".into()],
		..Default::default()
	});
	assert_eq!(d.command().unwrap(), "FREQ ILL [Onset time]");
	let d = Dialog::Logistic(ModelD {
		outcome: "ILL".into(),
		terms: vec![("VANILLA".into(), false), ("AGEGROUP".into(), true)],
		references: Default::default(),
		extra: "VANILLA*SEX".into(),
		match_var: String::new(),
		confidence: 90,
		weight: String::new(),
		residuals: false,
		checks: false,
	});
	assert_eq!(
		d.command().unwrap(),
		"LOGISTIC ILL = VANILLA (AGEGROUP) VANILLA*SEX PVALUE=90%"
	);
	let Dialog::Logistic(mut model) = d else { panic!() };
	model.checks = true;
	let command = Dialog::Logistic(model).command().unwrap();
	assert!(command.ends_with(" CHECKS=ON PVALUE=90%"));
	let d = Dialog::Km(SurvD {
		time: "SURVTIME".into(),
		group: "TREATMENT".into(),
		status: "CENSORED".into(),
		failure: "0".into(),
		..Default::default()
	});
	assert_eq!(d.command().unwrap(), "KMSURVIVAL SURVTIME = TREATMENT * CENSORED (0)");
	let d = Dialog::Cox(SurvD {
		time: "T".into(),
		status: "DIED".into(),
		failure: "Yes".into(),
		terms: vec![("CLINIC".into(), true)],
		strata: "SITE".into(),
		..Default::default()
	});
	let plain = "COXPH T = (CLINIC) * DIED (+) STRATAVAR=SITE";
	assert_eq!(d.command().unwrap(), plain);
	let Dialog::Cox(mut model) = d else { panic!() };
	model.checks = true;
	assert_eq!(Dialog::Cox(model).command().unwrap(), format!("{plain} CHECKS=ON"));
	let d = Dialog::Cox(SurvD {
		time: "T".into(),
		status: "DIED".into(),
		failure: "1".into(),
		terms: vec![("AGE".into(), false)],
		extended: vec![
			("AGE".into(), false, "LN(T)".into()),
			("CLINIC".into(), true, "T >= 365".into()),
		],
		..Default::default()
	});
	assert_eq!(
		d.command().unwrap(),
		"COXPH T = AGE AGE :LN(T): (CLINIC) :T >= 365: * DIED (1)"
	);
	epi_analysis::program::parse(&d.command().unwrap()).unwrap();
	assert_other_command_syntax();
}

fn assert_other_command_syntax() {
	let d = Dialog::Graph(GraphD {
		var: "DATEONSET".into(),
		second: "SEX".into(),
		interval_n: 2,
		interval_unit: "Hours",
		title: "Onset".into(),
		..Default::default()
	});
	assert_eq!(d.command().unwrap(), "GRAPH DATEONSET * SEX GRAPHTYPE=\"Epi Curve\" INTERVAL=\"2 Hours\" TITLETEXT=\"Onset\"");
	// weekly bars: epi weeks unless the person chooses otherwise
	let mut w = GraphD { var: "Seen".into(), interval_unit: "Weeks", ..Default::default() };
	let c = Dialog::Graph(w.clone()).command().unwrap();
	assert!(c.ends_with("INTERVAL=\"1 Weeks\" STARTFROM=\"Monday\""), "{c}");
	epi_analysis::program::parse(&c).unwrap();
	w.week_start = "";
	assert!(!Dialog::Graph(w).command().unwrap().contains("STARTFROM"));
	// axis labels: written when given, never for a pie
	let mut g = GraphD {
		kind: "Column",
		var: "AGE".into(),
		x_title: "Age group".into(),
		y_title: "Cases".into(),
		..Default::default()
	};
	let c = Dialog::Graph(g.clone()).command().unwrap();
	assert!(c.ends_with(" XTITLE=\"Age group\" YTITLE=\"Cases\""), "{c}");
	epi_analysis::program::parse(&c).unwrap();
	g.kind = "Pie";
	assert!(!Dialog::Graph(g).command().unwrap().contains("XTITLE"));
	let t = Dialog::for_command("TTEST").unwrap();
	assert!(t.command().is_err(), "the kind of t-test is asked first");
	let d = Dialog::Graph(GraphD {
		kind: "Scatter",
		var: "AGE".into(),
		second: "DOSE".into(),
		..Default::default()
	});
	assert_eq!(d.command().unwrap(), "GRAPH AGE DOSE GRAPHTYPE=\"Scatter\"");
	let d = Dialog::Read(ReadD {
		path: "/data/Sample.mdb".into(),
		part: "Oswego".into(),
		..Default::default()
	});
	assert_eq!(d.command().unwrap(), "READ {/data/Sample.mdb}:Oswego");
	let mut read = ReadD { path: "/data/march.csv".into(), ..Default::default() };
	let mut top = epi_data::heading::Top { rows: Vec::new(), first: 1, likely: 5 };
	read.heading.set(Some(top.clone()));
	assert_eq!(
		Dialog::Read(read.clone()).command().unwrap(),
		"READ {/data/march.csv} HEADER=5"
	);
	top.likely = 1;
	read.heading.set(Some(top));
	assert_eq!(Dialog::Read(read).command().unwrap(), "READ {/data/march.csv}");
	assert_eq!(Dialog::List(SimpleD::default()).command().unwrap(), "LIST *");
	assert_eq!(
		Dialog::List(SimpleD {
			all_except: true,
			vars: vec!["AGE".into(), "SEX".into()],
			..Default::default()
		})
		.command()
		.unwrap(),
		"LIST * EXCEPT AGE SEX"
	);
	let d = Dialog::Means(MeansD {
		var: "NUMCIGAR".into(),
		by: "SEX".into(),
		strata: "STRATA".into(),
		survey: SurveyD { psu: "PSUID".into(), weight: "SAMPW".into() },
		..Default::default()
	});
	assert_eq!(
		d.command().unwrap(),
		"MEANS NUMCIGAR SEX STRATAVAR=STRATA WEIGHTVAR=SAMPW PSUVAR=PSUID"
	);
}

#[test]
fn missing_fields_are_named() {
	assert_eq!(
		Dialog::Tables(TablesD::default()).command().unwrap_err(),
		"choose the exposure"
	);
	assert!(Dialog::Freq(FreqD::default()).command().is_err());
}

/// Several foods against one outcome; a survey design takes one exposure.
#[test]
fn tables_takes_several_exposures() {
	let mut d = TablesD {
		exposures: vec!["BAKEDHAM".into(), "Ice cream".into()],
		outcome: "ILL".into(),
		..Default::default()
	};
	let command = Dialog::Tables(d.clone()).command().unwrap();
	assert_eq!(command, "TABLES BAKEDHAM [Ice cream] ILL");
	epi_analysis::program::parse(&command).unwrap();
	d.survey.psu = "CLUSTER".into();
	assert!(Dialog::Tables(d).command().unwrap_err().contains("one exposure"));
}

/// Statistics dialogs with strata and survey designs.
fn design_dialogs() -> Vec<Dialog> {
	vec![
		Dialog::Tables(TablesD {
			exposures: vec!["A".into()],
			outcome: "B".into(),
			strata: "C".into(),
			..Default::default()
		}),
		Dialog::Freq(FreqD {
			all_except: false,
			vars: vec!["VAC".into()],
			strata: "S".into(),
			survey: SurveyD { psu: "CLUSTER".into(), weight: "POPW".into() },
		}),
		Dialog::Means(MeansD {
			var: "NUMCIGAR".into(),
			by: "SEX".into(),
			strata: "STRATA".into(),
			survey: SurveyD { psu: "PSUID".into(), weight: "SAMPW".into() },
			..Default::default()
		}),
		Dialog::Means(MeansD {
			var: "AGE".into(),
			by: "ILL".into(),
			checks: true,
			..Default::default()
		}),
		Dialog::Logistic(ModelD {
			outcome: "ILL".into(),
			terms: vec![("VANILLA".into(), false)],
			weight: "COUNT".into(),
			confidence: 90,
			..Default::default()
		}),
		Dialog::Km(SurvD {
			time: "T".into(),
			group: "G".into(),
			status: "S".into(),
			failure: "1".into(),
			weight: "N".into(),
			..Default::default()
		}),
		Dialog::Cox(SurvD {
			time: "T".into(),
			status: "S".into(),
			failure: "1".into(),
			terms: vec![("X".into(), false)],
			weight: "N".into(),
			..Default::default()
		}),
	]
}

/// Weighted and matched models, graphs and data commands.
fn other_dialogs() -> Vec<Dialog> {
	vec![
		Dialog::Freq(FreqD {
			vars: vec!["ILL".into()],
			survey: SurveyD { psu: String::new(), weight: "COUNT".into() },
			..Default::default()
		}),
		Dialog::Regress(ModelD {
			outcome: "Y".into(),
			terms: vec![("X".into(), true)],
			residuals: true,
			confidence: 95,
			..Default::default()
		}),
		Dialog::Logistic(ModelD {
			outcome: "Y".into(),
			terms: vec![("X".into(), false)],
			match_var: "SET".into(),
			confidence: 95,
			..Default::default()
		}),
		Dialog::Km(SurvD {
			time: "T".into(),
			group: "G".into(),
			status: "S".into(),
			failure: "dead".into(),
			..Default::default()
		}),
		Dialog::Cox(SurvD {
			time: "T".into(),
			status: "S".into(),
			failure: "1".into(),
			terms: vec![("X".into(), false)],
			..Default::default()
		}),
		Dialog::Graph(GraphD {
			kind: "Pie",
			var: "SEX".into(),
			second: "ILL".into(),
			..Default::default()
		}),
		Dialog::Sort(SimpleD {
			text: "AGE".into(),
			descending: true,
			..Default::default()
		}),
		Dialog::Select(SimpleD { text: "AGE > 10".into(), ..Default::default() }),
		Dialog::Write(WriteD {
			path: "~/out.csv".into(),
			mode: "REPLACE",
			..Default::default()
		}),
		Dialog::Write(WriteD {
			path: "/data/p.db".into(),
			mode: "APPEND",
			kind: WriteAs::Database,
			table: "Cases".into(),
			vars: vec!["AGE".into(), "Onset date".into()],
			browse: false,
		}),
		Dialog::Header { level: 2, text: "Say \"hi\"".into() },
		Dialog::Typeout("Cleaned\n\nby Ann".into()),
		Dialog::RunPgm { path: "~/clean.pgm7".into(), browse: false },
		Dialog::Ask(AskD {
			question: "Age?".into(),
			var: "MAXAGE".into(),
			kind: "NUMERIC",
		}),
		Dialog::Ask(AskD { question: "Done".into(), ..Default::default() }),
		Dialog::Set(SetD::default()),
	]
}

#[test]
fn write_dialog_saves_excel_files() {
	let mut d = WriteD { path: "/data/out.csv".into(), mode: "REPLACE", ..Default::default() };
	d.save_as(WriteAs::Excel);
	assert_eq!(write_command(&d).unwrap(), "WRITE REPLACE \"Excel\" {/data/out.xlsx} *");
	epi_analysis::program::parse(&write_command(&d).unwrap()).unwrap();
	d.path = "/data/click.csv".into();
	d.follow_ending();
	assert_eq!(d.kind, WriteAs::Csv);
	d.path = "/data/click.xlsx".into();
	d.follow_ending();
	assert_eq!(d.kind, WriteAs::Excel);
}

/// Every command a dialog writes must parse.
#[test]
fn written_commands_parse() {
	let all = design_dialogs().into_iter().chain(other_dialogs());
	for d in all {
		let c = d.command().unwrap();
		epi_analysis::program::parse(&c).unwrap_or_else(|e| panic!("{c}: {e}"));
	}
}

/// Choosing a file fills in the row of its headings; OK waits for the answer.
#[test]
fn the_read_dialog_finds_the_heading_row() {
	let dir = tempfile::tempdir().unwrap();
	let file = dir.path().join("march.csv");
	std::fs::write(&file, "Clinic A,,\n1=yes,,\nID,Age,Ill\n1,34,1\n").unwrap();
	let path = file.display().to_string();
	let mut d = Dialog::Read(ReadD { path: path.clone(), ..Default::default() });
	let ctx = egui::Context::default();
	let start = std::time::Instant::now();
	loop {
		let mut out = ctx.run_ui(Default::default(), |ui| d.ui(ui, &Vars::default()));
		out.textures_delta.clear();
		match d.command() {
			Ok(command) => {
				assert_eq!(command, format!("READ {{{path}}} HEADER=3"));
				break;
			}
			Err(e) => assert!(e.contains("looking for the headings"), "{e}"),
		}
		assert!(start.elapsed().as_secs() < 20, "no answer");
		std::thread::sleep(std::time::Duration::from_millis(5));
	}
}

#[test]
fn one_t_test_window_writes_both_kinds() {
	use super::ttest::{groups_note, Kind, TTestD};
	let mut d = TTestD {
		var: "WEIGHT".into(),
		by: "SEX".into(),
		first: "BEFORE".into(),
		..Default::default()
	};
	assert!(d.command().is_err(), "neither kind is chosen for the user");
	d.kind = Some(Kind::Groups);
	assert_eq!(d.command().unwrap(), "MEANS WEIGHT SEX");
	// the same command as the Means window writes
	let means = MeansD { var: "WEIGHT".into(), by: "SEX".into(), ..Default::default() };
	assert_eq!(Dialog::Means(means).command(), d.command());
	d.kind = Some(Kind::Paired);
	assert!(d.command().is_err(), "both measurements are needed");
	d.second = "AFTER".into();
	d.checks = true;
	assert_eq!(d.command().unwrap(), "TTEST BEFORE AFTER CHECKS=ON");
	epi_analysis::program::parse(&d.command().unwrap()).unwrap();

	assert_eq!(groups_note("SEX", 2), None);
	assert_eq!(groups_note("SEX", 0), None, "values not known");
	assert!(groups_note("SEX", 1).unwrap().contains("nothing to compare"));
	assert!(groups_note("Village", 4).unwrap().starts_with("Village has 4 groups"));
	assert!(groups_note("ID", MOST_VALUES).unwrap().starts_with("ID has 30+ groups"));
}

#[test]
fn correlation_needs_two_numbers() {
	let mut d = super::correlate::CorrelateD::default();
	assert!(d.command().is_err());
	d.vars.push("First value".into());
	assert!(d.command().is_err());
	d.vars.push("Last".into());
	assert_eq!(d.command().unwrap(), "CORRELATE [First value] Last");
}

#[test]
fn reference_choices_make_model_commands() {
	let model = ModelD {
		outcome: "y".into(),
		terms: vec![("Region".into(), false), ("Code".into(), true)],
		references: [("Region".into(), "East \"A\"".into()), ("Code".into(), "2".into())]
			.into(),
		confidence: 95,
		..Default::default()
	};
	let cox = SurvD {
		time: "Days".into(),
		status: "Event".into(),
		failure: "1".into(),
		terms: model.terms.clone(),
		references: model.references.clone(),
		..Default::default()
	};
	for dialog in [Dialog::Regress(model.clone()), Dialog::Logistic(model), Dialog::Cox(cox)] {
		let cmd = dialog.command().unwrap();
		assert!(cmd.contains("(Region, REF=\"East \"\"A\"\"\") (Code, REF=2)"), "{cmd}");
		epi_analysis::program::parse(&cmd).unwrap();
	}
}
