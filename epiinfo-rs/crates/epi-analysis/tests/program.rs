//! Whole programs run by the interpreter on a small dataset.

use epi_analysis::program::{parse, Session};
use epi_data::ColumnData;
use std::path::PathBuf;

fn setup(name: &str) -> PathBuf {
	let dir = std::env::temp_dir().join(format!("epi-prog-{}-{name}", std::process::id()));
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(
		dir.join("outbreak.csv"),
		"ID,Age,Sex,Ill,Supper,Onset\n\
		 1,8,F,Yes,4/18/1940 18:00,4/18/1940 22:00\n\
		 2,35,M,Yes,4/18/1940 19:00,4/19/1940 01:00\n\
		 3,52,F,No,4/18/1940 19:00,\n\
		 4,,M,No,,\n\
		 5,70,F,Yes,4/18/1940 20:00,4/18/1940 23:30\n",
	)
	.unwrap();
	dir
}

fn run(dir: &PathBuf, src: &str) -> Session {
	let mut s = Session::new(dir);
	s.run(&parse(src).unwrap()).unwrap_or_else(|e| panic!("{e}\n{}", s.output));
	s
}

fn numbers(s: &Session, var: &str) -> Vec<Option<f64>> {
	match &s.data.as_ref().unwrap().column(var).unwrap().data {
		ColumnData::Number(v) => v.clone(),
		other => panic!("{var} is {:?}", other.kind()),
	}
}

fn texts(s: &Session, var: &str) -> Vec<Option<String>> {
	let c = s.data.as_ref().unwrap().column(var).unwrap();
	(0..c.data.len()).map(|i| c.label(i)).collect()
}

#[test]
fn assign_if_recode_and_missing() {
	let dir = setup("a");
	let s = run(
		&dir,
		r#"
READ {outbreak.csv}
DEFINE Incubation NUMERIC
ASSIGN Incubation = HOURS(Supper, Onset)
IF Age < 18 THEN
    ASSIGN Group = "Child"
ELSE
    ASSIGN Group = "Adult"
END
RECODE Age TO AgeBand
    LOVALUE - 17 = "0-17"
    18 - 59 = "18-59"
	60 - HIVALUE = "60+"
END
ASSIGN AgeNext = Age + 1
ASSIGN NoAge = (Age = (.))
"#,
	);
	assert_eq!(numbers(&s, "Incubation"), [Some(4.0), Some(6.0), None, None, Some(3.5)]);
	// Age missing: "Age < 18" is false, so the ELSE branch (as Epi Info).
	assert_eq!(
		texts(&s, "Group"),
		[
			Some("Child".into()),
			Some("Adult".into()),
			Some("Adult".into()),
			Some("Adult".into()),
			Some("Adult".into())
		]
	);
	assert_eq!(
		texts(&s, "AgeBand"),
		[
			Some("0-17".into()),
			Some("18-59".into()),
			Some("18-59".into()),
			None,
			Some("60+".into())
		]
	);
	assert_eq!(numbers(&s, "AgeNext"), [Some(9.0), Some(36.0), Some(53.0), None, Some(71.0)]);
	assert_eq!(
		texts(&s, "NoAge"),
		[
			Some("No".into()),
			Some("No".into()),
			Some("No".into()),
			Some("Yes".into()),
			Some("No".into())
		]
	);
}

#[test]
fn select_narrows_and_assign_only_touches_selected() {
	let dir = setup("b");
	let s = run(
		&dir,
		r#"
READ {outbreak.csv}
SELECT Ill = (+)
SELECT Sex = "f"
ASSIGN Flag = 1
FREQ Sex
SELECT
"#,
	);
	assert_eq!(numbers(&s, "Flag"), [Some(1.0), None, None, None, Some(1.0)]);
	assert!(s.output.contains("SELECT: 3 of 5 records"));
	assert!(s.output.contains("SELECT: 2 of 5 records")); // text compare ignores case
	assert!(s.output.contains("SELECT cancelled: 5 records"));
	let f_row = s.output.lines().find(|l| l.trim_start().starts_with("F ")).unwrap();
	assert_eq!(f_row.split_whitespace().take(3).collect::<Vec<_>>(), ["F", "2", "100.00%"]);
}

#[test]
fn analysis_commands_and_unsupported() {
	let dir = setup("c");
	let s = run(
		&dir,
		r#"
READ {outbreak.csv}
TABLES Sex Ill
MEANS Age Ill
SORT Age DESCENDING
LIST ID Age
MISSINGCOMMAND
TYPEOUT "done"
"#,
	);
	let out = &s.output;
	assert!(out.contains("Odds ratio (cross product)"));
	assert!(out.contains("ANOVA"));
	let list = out.split("ID  Age").nth(1).unwrap();
	let ids: Vec<&str> = list
		.lines()
		.skip(1)
		.take(5)
		.map(|l| l.split_whitespace().next().unwrap())
		.collect();
	assert_eq!(ids, ["5", "3", "2", "1", "4"]); // missing sorts first ascending, so last descending
	assert!(out.contains("(MISSINGCOMMAND is not supported yet; skipped)")
		&& out.contains("done"));
}

#[test]
fn errors_give_the_line() {
	let dir = setup("d");
	let mut s = Session::new(&dir);
	let e = s
		.run(&parse("READ {outbreak.csv}\n\nASSIGN x = Age + Sex\n").unwrap())
		.unwrap_err();
	assert_eq!(e.line, 3);
	assert!(e.message.contains("is not a number"), "{}", e.message);
	let e = Session::new(&dir).run(&parse("FREQ Age\n").unwrap()).unwrap_err();
	assert_eq!(e.message, "no data: use READ first");
}

/// LOGISTIC in a program: terms with (VAR) and A*B, PVALUE, NOINTERCEPT.
#[test]
fn logistic_command() {
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let src = "READ {logistic_data.csv}\nLOGISTIC Y = GROUP (DOSE) SMOKER*GROUP PVALUE=90%\nLOGISTIC Y = DOSE NOINTERCEPT\n";
	let program = epi_analysis::program::parse(src).unwrap();
	let mut s = epi_analysis::program::Session::new(dir);
	s.run(&program).unwrap();
	for want in [
		"GROUP (town/city)",
		"DOSE (9/1)",
		"SMOKER (Yes/No) * GROUP (rural/city)",
		"90% C.I.",
	] {
		assert!(s.output.contains(want), "missing {want:?} in\n{}", s.output);
	}
	// NOINTERCEPT now runs: the second model has no CONSTANT row
	let second = s.output.rsplit("LOGISTIC").next().unwrap_or_default();
	assert!(!second.contains("NOINTERCEPT") || !second.contains("not run"), "{}", s.output);
}

#[test]
fn regress_command() {
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let src = "READ {logistic_data.csv}\nREGRESS DOSE = GROUP SMOKER Y PVALUE=99%\nREGRESS DOSE = Y NOINTERCEPT\n";
	let mut s = epi_analysis::program::Session::new(dir);
	s.run(&epi_analysis::program::parse(src).unwrap()).unwrap();
	for want in [
		"Linear Regression: DOSE",
		"99% LCL",
		"GROUP (rural/city)",
		"R-squared = 0.1797",
		"Partial F-tests for categorical predictors",
	] {
		assert!(s.output.contains(want), "missing {want:?} in\n{}", s.output);
	}
	// NOINTERCEPT now runs: only the first model has a CONSTANT row
	assert_eq!(s.output.matches("CONSTANT").count(), 1, "{}", s.output);
}

#[test]
fn logistic_matchvar_command() {
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let src = "READ {matched_data.csv}\nLOGISTIC CASE = DIET WEIGHT MATCHVAR=PAIR\n";
	let mut s = epi_analysis::program::Session::new(dir);
	s.run(&epi_analysis::program::parse(src).unwrap()).unwrap();
	assert!(s.output.contains("Conditional Logistic Regression"), "{}", s.output);
	assert!(s.output.contains("DIET (veg/meat)"), "{}", s.output);
}

#[test]
fn kmsurvival_command() {
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let src = "READ {km_data.csv}\nKMSURVIVAL SURVTIME = TREATMENT * CENSORED (0) TIMEUNIT=\"Weeks\"\nKMSURVIVAL SURVTIME = TREATMENT * RELAPSE (+)\n";
	let mut s = epi_analysis::program::Session::new(dir);
	s.run(&epi_analysis::program::parse(src).unwrap()).unwrap();
	assert_eq!(
		s.output.matches("Kaplan-Meier Survival: SURVTIME by TREATMENT").count(),
		2,
		"{}",
		s.output
	);
	assert!(s.output.contains("Log-Rank"), "{}", s.output);
}

/// KMSURVIVAL … OUTTABLE=: the life table as a session table; Gehan's
/// values match the printed report (6-MP 0.4706 at week 23: this copy of
/// Gehan has one record without a time).
#[test]
fn kmsurvival_outtable() {
	use epi_data::ColumnData::Number;
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let src = "READ {km_data.csv}\nKMSURVIVAL SURVTIME = TREATMENT * CENSORED (0) OUTTABLE=Life TIMEUNIT=\"Weeks\"\nREAD Life\n";
	let mut s = epi_analysis::program::Session::new(dir);
	s.run(&epi_analysis::program::parse(src).unwrap()).unwrap();
	let t = s.data.clone().unwrap();
	let names: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
	assert_eq!(
		names,
		[
			"TREATMENT",
			"SURVTIME",
			"AtRisk",
			"Failures",
			"Censored",
			"Survival",
			"StdErr",
			"Lower",
			"Upper"
		],
		"{}",
		s.output
	);
	let Number(surv) = &t.column("Survival").unwrap().data else { panic!() };
	let Number(time) = &t.column("SURVTIME").unwrap().data else { panic!() };
	let grp = |i: usize| t.column("TREATMENT").unwrap().data.display(i).unwrap_or_default();
	let at = |g: &str, w: f64| {
		(0..t.rows())
			.find(|&i| grp(i) == g && time[i] == Some(w))
			.and_then(|i| surv[i])
			.unwrap()
	};
	assert!((at("6-MP", 23.0) - 0.4706).abs() < 1e-4, "{}", s.output);
	assert_eq!(at("Placebo", 23.0), 0.0);
	assert!(s.output.contains("OUTTABLE:"), "{}", s.output);
}

#[test]
fn coxph_command() {
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let src = "READ {km_data.csv}\nCOXPH SURVTIME = TREATMENT * CENSORED (0) TIMEUNIT=\"Weeks\" PVALUE=90%\nCOXPH SURVTIME = TREATMENT TREATMENT :LN(SURVTIME): * CENSORED (0)\nCOXPH SURVTIME = TREATMENT :AGE: * CENSORED (0)\n";
	let mut s = epi_analysis::program::Session::new(dir);
	// the last line fails (a time function may use only the time variable)
	let _ = s.run(&epi_analysis::program::parse(src).unwrap());
	for want in [
		"Cox Proportional Hazards: SURVTIME * CENSORED",
		"TREATMENT (Placebo/6-MP)",
		"90% C.I.",
		"Extended Cox model",
		"TREATMENT (Placebo/6-MP) × LN(SURVTIME)",
	] {
		assert!(s.output.contains(want), "missing {want:?} in\n{}", s.output);
	}
}

#[test]
fn graph_command() {
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let src = "READ {km_data.csv}\nGRAPH SURVTIME GRAPHTYPE=\"Epi Curve\" INTERVAL=\"5\" TITLETEXT=\"Weeks\" STRATAVAR=TREATMENT\nGRAPH TREATMENT * RELAPSE GRAPHTYPE=\"Column\"\nGRAPH TREATMENT GRAPHTYPE=\"Pie\"\nGRAPH SURVTIME CENSORED GRAPHTYPE=\"Scatter\"\nGRAPH TREATMENT GRAPHTYPE=\"Pareto\"\nKMSURVIVAL SURVTIME = TREATMENT * CENSORED (0)\n";
	let mut s = epi_analysis::program::Session::new(dir);
	s.run(&epi_analysis::program::parse(src).unwrap()).unwrap();
	// two strata graphs, column, pie, scatter, the survival curve
	assert_eq!(s.graphs.len(), 6, "{}", s.output);
	assert_eq!(s.graphs[0].title, "Weeks (TREATMENT = 6-MP)");
	assert!(matches!(s.graphs[3].kind, epi_graph::Kind::Pie { .. }));
	assert!(matches!(s.graphs[4].kind, epi_graph::Kind::Scatter { .. }));
	assert!(s.output.contains("\"Pareto\" is not drawn yet"));
	assert!(s.output.contains("[graph 6: Survival: SURVTIME]"));
}

/// PSUVAR= makes FREQ / TABLES / MEANS complex-sample analyses (STRATAVAR
/// is then the design's strata); WEIGHTVAR alone gives frequency weights.
#[test]
fn complex_sample_options() {
	let p = epi_analysis::program::parse("FREQ VAC STRATAVAR=S WEIGHTVAR=W PSUVAR=P\nMEANS AGE SEX PSUVAR=P\nTABLES A B WEIGHTVAR=W\n").unwrap();
	use epi_analysis::program::parser::Stmt;
	assert!(
		matches!(&p[0].stmt, Stmt::CsFreq { design, .. } if design.psu == "P" && design.strata.as_deref() == Some("S") && design.weight.as_deref() == Some("W"))
	);
	assert!(matches!(&p[1].stmt, Stmt::CsMeans { by: Some(b), .. } if b == "SEX"));
	assert!(
		matches!(&p[2].stmt, Stmt::Tables(epi_analysis::program::TablesSpec { weight: Some(w), .. }) if w == "W")
	);
}

/// WRITE: selected records and chosen variables out to CSV and to a
/// database table, then read back.
#[test]
fn write_command() {
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let out = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("write-cmd");
	let _ = std::fs::remove_dir_all(&out);
	let src = format!(
		"READ {{km_data.csv}}\nSELECT TREATMENT = \"Placebo\"\nWRITE REPLACE \"Text\" {{{o}/placebo}} * EXCEPT RELAPSE\nWRITE \"Epi7\" {{{o}/trial.db}}:Placebo SURVTIME CENSORED\nWRITE \"Epi7\" {{{o}/trial.db}}:Placebo SURVTIME\n",
		o = out.display()
	);
	let mut s = epi_analysis::program::Session::new(dir);
	let e = s.run(&epi_analysis::program::parse(&src).unwrap()).unwrap_err().to_string();
	// the third WRITE (no REPLACE/APPEND) refuses to overwrite the table
	assert!(e.contains("already exists"), "{e}");
	assert!(s.output.contains("WRITE: 21 records, 3 variables to"), "{}", s.output);
	let csv = epi_data::open(&out.join("placebo.csv"), None).unwrap();
	assert_eq!((csv.rows(), csv.names()), (21, vec!["SURVTIME", "CENSORED", "TREATMENT"]));
	let db = epi_data::open(&out.join("trial.db"), Some("Placebo")).unwrap();
	assert_eq!((db.rows(), db.columns.len()), (21, 2));
}

/// One condition on one record (check code's show-if rules).
#[test]
fn conditions_on_a_record() {
	use epi_analysis::program::{holds, parse_expr};
	use epi_data::{Column, ColumnData, Dataset};
	let d = Dataset {
		columns: vec![
			Column::new("Ill", ColumnData::YesNo(vec![Some(true), Some(false), None])),
			Column::new("Age", ColumnData::Number(vec![Some(30.0), Some(8.0), None])),
			Column::new(
				"Sex",
				ColumnData::Text(vec![Some("2".into()), Some("1".into()), None]),
			),
		],
	};
	let c = parse_expr("Ill = (+) AND Sex = \"2\" AND Age >= 12").unwrap();
	assert_eq!(
		(0..3).map(|i| holds(&c, &d, i).unwrap()).collect::<Vec<_>>(),
		[true, false, false]
	);
	let c = parse_expr("Ill = (-) OR Age < 10").unwrap();
	assert_eq!(
		(0..3).map(|i| holds(&c, &d, i).unwrap()).collect::<Vec<_>>(),
		[false, true, false]
	);
	assert!(parse_expr("Age >= ").is_err());
	assert!(parse_expr("Age >= 1 2").is_err());
}

#[test]
fn means_shows_rounded_total_and_tied_modes() {
	let dir = setup("means-display");
	std::fs::write(dir.join("measure.csv"), "Measurement\n153.1\n159.1\n153.1\n159.1\n")
		.unwrap();
	let mut session = run(&dir, "READ {measure.csv}\nMEANS Measurement");
	assert_eq!(session.data_name.as_deref(), Some("measure.csv"));
	assert!(session
		.output
		.lines()
		.any(|line| line.split_whitespace().next() == Some("624.4000")));
	assert!(session.output.contains("153.1 (multiple)"));
	let error = session.run(&parse("MEANS Measure").unwrap()).unwrap_err();
	assert!(error.message.contains("Did you mean Measurement?"));
}

#[test]
fn frequency_uses_only_selected_undeleted_rows_after_sort() {
	let dir = setup("freq-mask");
	let mut session =
		run(&dir, "READ {outbreak.csv}\nDELETE ID = 2\nSORT Age DESCENDING\nSELECT ID < 5");
	session.output.clear();
	session.run(&parse("FREQ Sex").unwrap()).unwrap();
	let summary: Vec<_> = session
		.output
		.lines()
		.map(|line| line.split_whitespace().take(2).collect::<Vec<_>>())
		.collect();
	assert!(summary.contains(&vec!["F", "2"]));
	assert!(summary.contains(&vec!["M", "1"]));
}

#[test]
fn portable_week_and_ids() {
	use epi_analysis::program::{eval, parse_expr, Val};
	let s = run(&setup("portable-functions"), "READ {outbreak.csv}\nDEFINE Week DLLOBJECT \"EIEpiwk.Epiweek\"\nASSIGN WeekLabel = Week!EpiYearWeek(NUMTODATE(2021,1,1))\nASSIGN Uid = NEWGUID()");
	assert!(texts(&s, "WeekLabel").iter().all(|v| v.as_deref() == Some("2020:53")));
	let ids = texts(&s, "Uid");
	assert_ne!(ids[0], ids[1]);
	assert_eq!(
		eval(
			&parse_expr("EPIWEEK(NUMTODATE(2021,1,3),2)").unwrap(),
			s.data.as_ref().unwrap(),
			0
		)
		.unwrap(),
		Val::Num(53.)
	);
}

#[test]
fn field_groups_expand_once_and_expire_at_read() {
	let dir = setup("groups");
	let mut s = run(&dir, "READ {outbreak.csv}\nDEFINE Parts GROUPVAR Sex Ill\nDEFINE Both GROUPVAR Parts Sex\nLIST Both\nFREQ Both");
	s.frequency_output = Some(Vec::new());
	s.run(&parse("FREQ Both").unwrap()).unwrap();
	assert_eq!(s.frequency_output.as_ref().unwrap().len(), 2);
	assert!(s.run(&parse("DEFINE Bad GROUPVAR Absent").unwrap()).is_err());
	s.run(&parse("READ {outbreak.csv}").unwrap()).unwrap();
	assert!(s.run(&parse("LIST Both").unwrap()).is_err());
}

#[test]
fn freq_wildcard_except_preserves_field_order() {
	let dir = setup("freq-except");
	// Chapter 13 FREQ example 5 and CDC Rule_Freq's exception list.
	let actual = run(&dir, "READ {outbreak.csv}\nFREQ * EXCEPT age ID Supper Onset");
	let expected = run(&dir, "READ {outbreak.csv}\nFREQ Sex Ill");
	assert_eq!(actual.output, expected.output);
}

#[test]
fn list_except_and_gridtable() {
	let dir = setup("list-except");
	// LIST * EXCEPT names lists everything else; GRIDTABLE is a no-op option.
	let except = run(&dir, "READ {outbreak.csv}\nLIST * EXCEPT Age ID");
	let explicit = run(&dir, "READ {outbreak.csv}\nLIST Sex Ill Supper Onset");
	assert_eq!(except.output, explicit.output);
	let grid = run(&dir, "READ {outbreak.csv}\nLIST ID Age GRIDTABLE");
	let plain = run(&dir, "READ {outbreak.csv}\nLIST ID Age");
	assert_eq!(grid.output, plain.output);
}

/// TABLES A B OUTCOME: one table per exposure, the last variable the outcome.
#[test]
fn tables_with_several_exposures() {
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let p = epi_analysis::program::parse("READ {cases.csv}\nTABLES VILLAGE AGE ILL\n").unwrap();
	assert!(
		matches!(&p[1].stmt, epi_analysis::program::Stmt::Tables(epi_analysis::program::TablesSpec { exposure, outcome, more, .. }) if exposure == "VILLAGE" && outcome == "ILL" && more == &["AGE"])
	);
	let mut s = epi_analysis::program::Session::new(dir);
	s.run(&p).unwrap();
	let both = s.output.clone();
	let mut one = epi_analysis::program::Session::new(
		std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests"),
	);
	one.run(&epi_analysis::program::parse(
		"READ {cases.csv}\nTABLES VILLAGE ILL\nTABLES AGE ILL\n",
	)
	.unwrap())
		.unwrap();
	// the same output as two separate commands (after the READ line),
	// then the attack-rate table for both exposures
	let tail =
		|o: &str| o.split_once("variables").map(|(_, t)| t.to_string()).unwrap_or_default();
	let (both, one) = (tail(&both), tail(&one.output));
	let extra = both.strip_prefix(one.as_str()).expect("separate tables first");
	assert!(extra.contains("Attack rates"), "{extra}");
}

/// MEANS … STRATAVAR=: one report per stratum, the same as selecting each.
#[test]
fn means_by_stratum() {
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let mut s = Session::new(&dir);
	s.run(&parse("READ {cases.csv}\nMEANS AGE STRATAVAR=VILLAGE\n").unwrap()).unwrap();
	assert!(
		s.output.contains("VILLAGE = Loikaw") && s.output.contains("VILLAGE = Demoso"),
		"{}",
		s.output
	);
	let mut one = Session::new(&dir);
	one.run(&parse("READ {cases.csv}\nSELECT VILLAGE = \"Loikaw\"\nMEANS AGE\n").unwrap())
		.unwrap();
	let loikaw =
		s.output.split("VILLAGE = Loikaw")
			.nth(1)
			.unwrap()
			.split("VILLAGE =")
			.next()
			.unwrap();
	let mean_line = |o: &str| {
		o.lines()
			.find(|l| l.trim_start().starts_with(|c: char| c.is_ascii_digit()))
			.map(str::trim)
			.map(str::to_string)
	};
	assert_eq!(
		mean_line(loikaw),
		mean_line(one.output.rsplit("SELECT").next().unwrap()),
		"{}\n---\n{}",
		loikaw,
		one.output
	);
}

/// MEANS … OUTTABLE=: one row per stratum and group, with the report's
/// statistics; mean, maximum and SD agree with SUMMARIZE.
#[test]
fn means_outtable() {
	use epi_data::ColumnData::Number;
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let mut s = Session::new(&dir);
	s.run(&parse("READ {cases.csv}\nMEANS AGE ILL STRATAVAR=VILLAGE OUTTABLE=AgeStats\nSUMMARIZE M::AVG(AGE), X::MAX(AGE), SD::STDEV(AGE) TO Ref STRATAVAR=VILLAGE ILL\nREAD AgeStats\n").unwrap()).unwrap();
	let out = s.data.clone().unwrap();
	let names: Vec<&str> = out.columns.iter().map(|c| c.name.as_str()).collect();
	assert_eq!(&names[..5], ["Variable", "VILLAGE", "ILL", "Obs", "Total"], "{}", s.output);
	s.run(&parse("READ Ref\n").unwrap()).unwrap();
	let rf = s.data.clone().unwrap();
	let text = |d: &epi_data::Dataset, c: &str, i: usize| {
		d.column(c).unwrap().data.display(i).unwrap_or_default()
	};
	let num = |d: &epi_data::Dataset, c: &str, i: usize| match &d.column(c).unwrap().data {
		Number(v) => v[i].unwrap(),
		other => panic!("{c} is {other:?}"),
	};
	let mut checked = 0;
	for i in 0..out.rows() {
		let (v, g) = (text(&out, "VILLAGE", i), text(&out, "ILL", i));
		let Some(j) = (0..rf.rows())
			.find(|&j| text(&rf, "VILLAGE", j) == v && text(&rf, "ILL", j) == g)
		else {
			continue;
		};
		for (a, b) in [("Mean", "M"), ("Maximum", "X")] {
			assert!((num(&out, a, i) - num(&rf, b, j)).abs() < 1e-9, "{v}/{g} {a}");
		}
		if num(&out, "Obs", i) > 1.0 {
			assert!(
				(num(&out, "StdDev", i) - num(&rf, "SD", j)).abs() < 1e-9,
				"{v}/{g} SD"
			);
		}
		checked += 1;
	}
	assert!(checked >= 2, "matched {checked} rows\n{}", s.output);
}

/// GRAPH … WEIGHTVAR=: a summary table (Oswego counts) charts like the
/// 75 individual records it stands for.
#[test]
fn graph_with_weights() {
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let mut s = Session::new(&dir);
	s.run(&parse("READ {oswego_counts.csv}\nGRAPH ILL WEIGHTVAR=COUNT GRAPHTYPE=\"Column\"\n")
		.unwrap())
		.unwrap();
	assert_eq!(s.graphs.len(), 1, "{}", s.output);
	// ill: 43 + 3 = 46; not ill: 11 + 18 = 29 (Oswego)
	let data = format!("{:?}", s.graphs[0].kind);
	assert!(data.contains("46.0") && data.contains("29.0"), "{data}");
}

/// WRITE "Excel": an .xlsx that reads back with the same records, numbers
/// still numbers; APPEND adds below, matching columns by name.
#[test]
fn write_excel() {
	let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let out = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("write-xlsx");
	let _ = std::fs::remove_dir_all(&out);
	let src = format!(
		"READ {{km_data.csv}}\nSELECT TREATMENT = \"Placebo\"\nWRITE \"Excel\" {{{o}/placebo}}:Placebo SURVTIME TREATMENT\nWRITE APPEND \"Excel\" {{{o}/placebo.xlsx}} TREATMENT SURVTIME\nWRITE \"Excel\" {{{o}/placebo.xlsx}} SURVTIME\n",
		o = out.display()
	);
	let mut s = epi_analysis::program::Session::new(dir.clone());
	let e = s.run(&epi_analysis::program::parse(&src).unwrap()).unwrap_err().to_string();
	assert!(e.contains("already exists"), "{e}");
	let x = epi_data::open(&out.join("placebo.xlsx"), Some("Placebo")).unwrap();
	assert_eq!((x.rows(), x.names()), (42, vec!["SURVTIME", "TREATMENT"]));
	assert!(matches!(x.columns[0].data, epi_data::ColumnData::Number(_)));
	let csv = epi_data::open(&dir.join("km_data.csv"), None).unwrap();
	let first = (0..csv.rows())
		.find(|&i| {
			csv.column("TREATMENT").unwrap().data.display(i).as_deref()
				== Some("Placebo")
		})
		.unwrap();
	assert_eq!(
		x.columns[0].data.display(21),
		csv.column("SURVTIME").unwrap().data.display(first)
	);
}

#[test]
fn global_survives_read_and_standard_does_not() {
	let dir = setup("scope");
	std::fs::write(dir.join("other.csv"), "ID,Age\n1,10\n2,20\n").unwrap();
	let s = run(
		&dir,
		r#"
READ {outbreak.csv}
DEFINE X GLOBAL NUMERIC
DEFINE W STANDARD NUMERIC
ASSIGN X = Age
ASSIGN W = 7
READ {other.csv}
"#,
	);
	// X is one value for the whole run (the first record's Age), and it
	// survives the second READ; W, a standard variable, is gone after READ.
	assert_eq!(numbers(&s, "X"), [Some(8.0), Some(8.0)]);
	assert!(s.data.as_ref().unwrap().column("W").is_none());
}

/// RECODE written on one line gives the same result as on several lines.
#[test]
fn recode_on_one_line() {
	let dir = setup("recode1");
	let many = run(
		&dir,
		"READ {outbreak.csv}\nRECODE Age TO B\n LOVALUE - 17 = \"young\"\n 18 - HIVALUE = \"old\"\nEND\n",
	);
	let one = run(
		&dir,
		"READ {outbreak.csv}\nRECODE Age TO B LOVALUE - 17 = \"young\" 18 - HIVALUE = \"old\" END\nFREQ B\n",
	);
	assert_eq!(texts(&one, "B"), texts(&many, "B"));
	assert!(texts(&one, "B").iter().any(Option::is_some));
}

/// A box plot by STRATAVAR alone draws the groups side by side in one chart.
#[test]
fn box_plot_strata_in_one_chart() {
	let dir = setup("box1");
	let s = run(&dir, "READ {outbreak.csv}\nGRAPH Age GRAPHTYPE=\"Box Plot\" STRATAVAR=Ill\n");
	assert_eq!(s.graphs.len(), 1);
	let epi_graph::Kind::BoxPlot { groups } = &s.graphs[0].kind else {
		panic!("not a box plot")
	};
	assert!(groups.len() >= 2, "{} groups", groups.len());
}

/// TABLES with several exposures ends with one attack-rate table; an
/// exposure with more than two values is named as left out.
#[test]
fn attack_rate_table_after_several_exposures() {
	let dir = setup("attack");
	let s = run(&dir, "READ {outbreak.csv}\nTABLES Sex Age Ill\n");
	let out = &s.output;
	let at = out.find("Attack rates: Ill = Yes").expect("attack-rate table");
	let table = &out[at..];
	assert!(table.lines().any(|l| l.trim_start().starts_with("Sex ")), "{table}");
	assert!(table.contains("Left out (not two values): Age"), "{table}");
}

/// A very small p-value in the attack-rate table is written as everywhere
/// else (1.45e-11), never rounded to 0.0000.
#[test]
fn attack_rate_table_small_p_value() {
	let dir = setup("attack-small-p");
	let mut csv = String::from("Food,Water,Ill\n");
	for i in 0..40 {
		let ill = if i < 20 { "Yes" } else { "No" };
		let water = if i % 2 == 0 { "Yes" } else { "No" };
		csv += &format!("{ill},{water},{ill}\n");
	}
	std::fs::write(dir.join("meal.csv"), csv).unwrap();
	let s = run(&dir, "READ {meal.csv}\nTABLES Food Water Ill\n");
	let at = s.output.find("Attack rates: Ill = Yes").expect("attack-rate table");
	let table = &s.output[at..];
	// all 20 who ate ill, none of the 20 others: p = 2 / C(40, 20)
	let food = table.lines().find(|l| l.trim_start().starts_with("Food ")).unwrap();
	assert!(food.ends_with(" 1.45e-11"), "{table}");
	assert!(!table.contains("0.0000"), "{table}");
}

#[test]
fn normal_qq_by_group_and_stratum() {
	let dir = setup("normal-qq");
	let s = run(&dir, "READ {outbreak.csv}\nGRAPH Age * Sex GRAPHTYPE=\"Normal Q-Q\"\n");
	assert_eq!(s.graphs.len(), 2);
	for chart in &s.graphs {
		assert!(chart.title.contains("Normal Q–Q plot of Age: Sex ="));
		let epi_graph::Kind::Scatter { line, .. } = chart.kind else {
			panic!("not a Q–Q scatter")
		};
		assert!(line.is_some());
	}
	let s = run(&dir, "READ {outbreak.csv}\nGRAPH Age GRAPHTYPE=\"Q-Q\" STRATAVAR=Ill\n");
	assert_eq!(s.graphs.len(), 2);
	assert!(s.output.contains("1 with a missing value left out"), "{}", s.output);
}

#[test]
fn regress_residual_plots() {
	let dir = setup("residuals");
	let s = run(&dir, "READ {outbreak.csv}\nREGRESS Age = ID NOINTERCEPT RESIDUALS\n");
	assert_eq!(s.graphs.len(), 2);
	let s = run(&dir, "READ {outbreak.csv}\nREGRESS Age = ID RESIDUALS WEIGHTVAR=ID\n");
	assert!(s.graphs.is_empty());
	assert!(s
		.output
		.lines()
		.any(|line| line == "Residual plots are not drawn with WEIGHTVAR."));
}

#[test]
fn means_reports_tukey_hsd() {
	let dir = setup("tukey");
	std::fs::write(
		dir.join("tukey.csv"),
		"Y,G\n1,a\n2,a\n4,a\n3,a\n3,b\n5,b\n4,b\n6,b\n7,c\n8,c\n9,c\n10,c\n",
	)
	.unwrap();
	let s = run(&dir, "READ {tukey.csv}\nMEANS Y G\n");
	assert!(s.output.contains("Tukey HSD pairwise comparisons"), "{}", s.output);
	assert!(s.output.contains("b - a"), "{}", s.output);
	assert!(s.output.contains("0.1263"), "{}", s.output);
	assert!(s.output.contains("0.0003"), "{}", s.output);
	let result = epi_analysis::means(s.data.as_ref().unwrap(), "Y", Some("G")).unwrap();
	let table = epi_analysis::report::FrequencyOutput::means(0..0, &result);
	assert!(table.rows.iter().any(|row| row[0] == "b - a" && row[4].starts_with("0.1263")));
}
#[test]
fn combine_program_checks_columns_and_saves_problems() {
	let dir = setup("stack-program");
	std::fs::write(dir.join("a.csv"), "Age,Result\n19,positive\n").unwrap();
	std::fs::write(dir.join("b.csv"), "Age\n45\n").unwrap();
	let mut s = Session::new(&dir);
	let error = s.run(&parse("READ {a.csv} {b.csv}").unwrap()).unwrap_err();
	assert!(error.message.contains("b.csv has no column Result"), "{error}");
	s.run(&parse("READ {a.csv} {b.csv} FILL SOURCE=Clinic").unwrap()).unwrap();
	assert!(s.output.contains("READ 2 files: 2 records (a 1, b 1)"), "{}", s.output);
	assert!(s.data.as_ref().unwrap().column("Result").unwrap().data.is_missing(1));

	std::fs::write(dir.join("b.csv"), "Age,Result\n21,positive\nF,negative\n22,positive\n")
		.unwrap();
	let error = s.run(&parse("READ {a.csv} {b.csv} PROBLEMS=STOP").unwrap()).unwrap_err();
	assert!(error.message.contains("1 problem row"), "{error}");
	assert_eq!(s.data.as_ref().unwrap().rows(), 2);
	s.run(&parse("READ Problems\nWRITE \"Excel\" {problems.xlsx} *").unwrap()).unwrap();
	assert_eq!(numbers(&s, "Row"), vec![Some(3.0)]);
	assert!(dir.join("problems.xlsx").is_file());
	assert!(parse("READ {a.csv} PROBLEMS=MAYBE").is_err());
}

#[test]
fn combine_program_reads_the_named_sheet() {
	let dir = setup("stack-excel");
	std::fs::write(dir.join("cases.csv"), "Age,Result\n19,positive\n").unwrap();
	let s = run(&dir, "READ {cases.csv}\nWRITE \"Excel\" {clinic1.xlsx}:Cases *\nWRITE \"Excel\" {clinic2.xlsx}:Cases *\nREAD {clinic?.xlsx}:Cases SOURCE=Clinic");
	assert_eq!(s.data.as_ref().unwrap().rows(), 2);
	assert!(s.output.contains("READ 2 files: 2 records"), "{}", s.output);
}

#[test]
fn merge_append_reports_existing_keys() {
	let dir = setup("merge-skips");
	std::fs::write(dir.join("patients.csv"), "PatientID,Age\nA1,20\nA2,31\n").unwrap();
	std::fs::write(dir.join("another.csv"), "ID,Age\nA1,26\nA2,50\nB7,44\n").unwrap();
	let s = run(&dir, "READ {patients.csv}\nMERGE {another.csv} PatientID::ID APPEND");
	assert_eq!(s.data.as_ref().unwrap().rows(), 3);
	assert!(
		s.output.contains(
			"2 record(s) skipped: their PatientID is already in the data (A1, A2)"
		),
		"{}",
		s.output
	);
}

#[test]
fn relate_reports_repeated_lookup_keys_and_unmatched_keys() {
	let dir = setup("relate-repeats");
	std::fs::write(dir.join("patients.csv"), "VillageID,Age\nV01,20\nV01,31\nV09,54\n")
		.unwrap();
	std::fs::write(
		dir.join("villages.csv"),
		"VillageID,Name\nV01,North\nV01,South\nV02,East\nV02,West\n",
	)
	.unwrap();
	let s = run(&dir, "READ {patients.csv}\nRELATE {villages.csv} VillageID::VillageID");
	assert_eq!(s.data.as_ref().unwrap().rows(), 5);
	assert!(s.output.contains("1 without a match, 1 different: V09"), "{}", s.output);
	assert!(s.output.contains("1 in villages.csv with no record here: V02\n"), "{}", s.output);
	assert!(s.output.contains("VillageID V01 appears 2 times in villages.csv"), "{}", s.output);
	assert!(s.output.contains("VillageID V02 appears 2 times in villages.csv"), "{}", s.output);
	let mut s = Session::new(&dir);
	let error = s.run(&parse("READ {patients.csv}\nRELATE {villages.csv} VillageID::VillageID MATCHING UNIQUE").unwrap()).unwrap_err();
	assert!(error.message.contains("V01 appears 2 times"), "{error}");
	assert_eq!(s.data.as_ref().unwrap().rows(), 3);
}

#[test]
fn relate_lists_each_unmatched_name_once_the_most_frequent_first() {
	let dir = setup("relate-names");
	std::fs::write(
		dir.join("patients.csv"),
		"Village\nEast Hil\nNorth\nWest\nwest\n\nWest\nNORTH\n",
	)
	.unwrap();
	std::fs::write(dir.join("villages.csv"), "Village,Pop\nNorth,10\nEast Hill,20\n").unwrap();
	let s = run(&dir, "READ {patients.csv}\nRELATE {villages.csv} Village::Village UNIQUE");
	assert!(s.output.contains("2 record(s) matched"), "{}", s.output);
	assert!(s.output.contains("different: West (3), East Hil"), "{}", s.output);
	assert!(
		s.output.contains("1 in villages.csv with no record here: East Hill\n"),
		"{}",
		s.output
	);
}

#[test]
fn stop_interrupts_a_running_stratified_table() {
	use epi_analysis::program::Progress;
	use std::sync::{atomic::Ordering::Relaxed, Arc};
	use std::time::{Duration, Instant};

	let progress = Arc::new(Progress::default());
	let mut s = Session::new(".");
	let csv = format!(
		"A,B,Group\n{}",
		"1,1,X\n1,0,X\n0,1,X\n0,0,X\n1,1,Y\n1,0,Y\n0,1,Y\n0,0,Y\n".repeat(4_000)
	);
	s.data = Some(epi_data::csv_reader::read_csv(csv.as_bytes()).unwrap());
	s.set_progress(progress.clone());
	let commands = parse("TABLES A B STRATAVAR=Group EXACT=ON\nFREQ A\n").unwrap();
	let worker = std::thread::spawn(move || {
		let error = s.run(&commands).unwrap_err();
		assert!(error.is_stopped());
		assert!(!s.output.contains("SUMMARY: crude and adjusted"));
	});
	let deadline = Instant::now() + Duration::from_secs(5);
	while progress.current().is_none() && !worker.is_finished() && Instant::now() < deadline {
		std::thread::yield_now();
	}
	assert_eq!(progress.current(), Some(("TABLES", 1, 1)));
	std::thread::sleep(Duration::from_millis(20));
	progress.stop.store(true, Relaxed);
	worker.join().unwrap();
	assert_eq!(progress.completed.load(Relaxed), 0);
}

#[test]
fn a_combined_result_is_not_combined_again() {
	let dir = setup("stack-own-result");
	std::fs::write(dir.join("clinic_a.csv"), "Age\n19\n").unwrap();
	std::fs::write(dir.join("clinic_b.csv"), "Age\n45\n").unwrap();
	let program = "READ {clinic_*.csv}\nWRITE REPLACE \"Text\" {clinic_all.csv} *";
	let s = run(&dir, program);
	assert!(s.output.contains("count its records twice"), "{}", s.output);
	let error = Session::new(&dir).run(&parse(program).unwrap()).unwrap_err();
	assert!(
		error.message.contains("clinic_all.csv is in the folder being combined"),
		"{error}"
	);
}

#[test]
fn unknown_variable_names_the_current_columns_and_the_closest_match() {
	let mut session = Session::default();
	let data = "Count,Colum,Fried Rice Total,Age,Place,Day,Group,Score,Week,Month\n1,2,3,4,5,6,7,8,9,10\n";
	session.data = Some(epi_data::csv_reader::read_csv(data.as_bytes()).unwrap());
	for name in ["Column", "CoLuMNx"] {
		let cmd = parse(&format!("FREQ {name}")).unwrap();
		let error = session.run(&cmd).unwrap_err();
		assert_eq!(error.message, format!("there is no variable called \"{name}\". Did you mean Colum? The variables now are: Count, Colum, [Fried Rice Total], Age, Place, Day, Group, Score, and 2 more."));
	}
	let error = session.run(&parse("FREQ Fried Rice Total").unwrap()).unwrap_err();
	assert!(error.message.contains("Did you mean [Fried Rice Total]?"), "{error}");
	let error = session.run(&parse("KEEP Count Age\nFREQ Unknown").unwrap()).unwrap_err();
	assert_eq!(
		error.message,
		"there is no variable called \"Unknown\". The variables now are: Count, Age."
	);
}

#[test]
fn command_blocks_run_only_when_called() {
	let mut session = Session::default();
	let program = parse(
		"CMD Demo\nIF 1 THEN\nTYPEOUT \"called\"\nEND\nEND-CMD\nSUB Other\nCALL Demo\nEND-SUB",
	)
	.unwrap();
	session.run(&program).unwrap();
	assert!(session.output.is_empty());
	session.run(&parse("CALL other\nCALL DEMO").unwrap()).unwrap();
	assert_eq!(session.output.matches("called").count(), 2);
}

#[test]
fn call_errors_use_the_line_that_failed() {
	let mut session = Session::default();
	for (program, line, message) in [
		("CALL Missing", 1, "Unknown command Missing."),
		("CMD A\nCALL A\nEND\nCALL A", 2, "Command A calls itself."),
		("CMD A\nCALL B\nEND\nCMD B\nCALL a\nEND\nCALL A", 5, "Command a calls itself."),
		("CMD A\nLIST *\nEND\nCALL A", 2, "no data: use READ first"),
	] {
		let error = session.run(&parse(program).unwrap()).unwrap_err();
		assert_eq!(error.line, line);
		assert_eq!(error.message, message);
	}
}

#[test]
fn stop_reaches_a_called_command() {
	use epi_analysis::program::Progress;
	use std::sync::atomic::Ordering::Relaxed;
	use std::sync::Arc;

	thread_local! {
		static PROGRESS: Arc<Progress> = Arc::default();
	}
	let mut session = Session::default();
	session.set_progress(PROGRESS.with(Arc::clone));
	session.command_context = Some(|name| {
		if name == "TYPEOUT" {
			PROGRESS.with(|progress| progress.stop.store(true, Relaxed));
		}
		""
	});
	let program =
		parse("CMD Demo\nTYPEOUT \"first\"\nTYPEOUT \"second\"\nEND\nCALL Demo").unwrap();
	assert!(session.run(&program).unwrap_err().is_stopped());
	assert!(session.output.contains("first"));
	assert!(!session.output.contains("second"));
}
