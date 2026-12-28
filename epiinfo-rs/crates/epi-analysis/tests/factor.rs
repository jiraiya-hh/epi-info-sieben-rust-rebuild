//! Ordered text groups and model comparisons. See oracle/r_factor.R.

use epi_analysis::program::{parse, Session};
use epi_analysis::{coxph, crosstab, freq, graph, logistic, means, regress, table1, TermSpec};
use epi_data::{Dataset, DateOrder, ValueLabels};
use std::path::Path;

fn session(option: &str) -> Session {
	let mut s = Session::default();
	let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/factor_data.csv");
	s.data = Some(epi_data::open(&path, None).unwrap());
	let cmd = format!("RECODE code TO Region {option}
 1 = \"West\"
 2 = \"East\"
 3 = \"South\"
 ELSE = \"North\"
 END");
	s.run(&parse(&cmd).unwrap()).unwrap();
	s
}

fn labels(data: &Dataset) -> Vec<String> {
	freq(data, "Region", &Default::default())
		.unwrap()
		.rows
		.into_iter()
		.map(|r| r.label)
		.collect()
}

#[test]
fn order_in_tables_and_graphs() {
	let data = session("ORDER=ON").data.unwrap();
	let want = ["West", "East", "South", "North"];
	assert_eq!(labels(&data), want);
	assert_eq!(graph::columns(&data, "Region", None, false).unwrap().labels, want);
	let m = means(&data, "y", Some("Region")).unwrap();
	assert_eq!(m.groups.iter().map(|v| v.0.as_str()).collect::<Vec<_>>(), want);
	let table = table1::summarize(
		&data,
		&[("Region".into(), false)],
		Some("Region"),
		false,
		false,
		DateOrder::YearMonthDay,
	)
	.unwrap();
	assert_eq!(table.columns[..4], want);
	assert_eq!(table.rows[2..].iter().map(|r| r.label.as_str()).collect::<Vec<_>>(), want);
	let plain = session("").data.unwrap();
	let off = session("ORDER=OFF").data.unwrap();
	assert_eq!(plain, off);
	assert_eq!(labels(&plain), ["East", "North", "South", "West"]);
	let rows: Vec<_> = (0..data.rows())
		.filter(|&i| {
			matches!(
				data.column("code").unwrap().data.display(i).as_deref(),
				Some("1" | "2")
			)
		})
		.collect();
	let table = |d: &Dataset| crosstab(d, "Region", "event", Some(&rows)).unwrap();
	assert_eq!(table(&data), table(&plain));
}

#[test]
fn later_assignments_follow_the_named_groups() {
	let mut s = session("ORDER=ON");
	s.run(&parse(
		"IF code = 1 THEN\n ASSIGN Region = \"Alpine\"\nEND\nSORT Region\nLIST Region",
	)
	.unwrap())
		.unwrap();
	let d = s.data.as_ref().unwrap();
	assert_eq!(labels(d), ["East", "South", "North", "Alpine"]);
	let first = s.order.as_ref().unwrap()[0];
	assert_eq!(d.column("Region").unwrap().label(first).unwrap(), "East");
	assert!(parse("RECODE x TO y ORDER=MAYBE\n1 = 2\nEND").is_err());
	assert!(parse("RECODE x TO y WRONG=ON\n1 = 2\nEND").is_err());
	assert!(parse("TABLE1 (Region, REF=\"West\")").is_err());
}

#[test]
fn comparisons_follow_the_variable() {
	let mut s = session("ORDER=ON");
	let cmd = "REGRESS y = (code, REF=2) x code*x";
	s.run(&parse(cmd).unwrap()).unwrap();
	assert!(s.output.contains("code (1/2) * x"), "{}", s.output);
	let cmd = "REGRESS y = (code, REF=1) (code, REF=2)*x";
	let err = s.run(&parse(cmd).unwrap()).unwrap_err();
	assert!(err.message.contains("only one"));
	let cmd = "SELECT code <> 2\nREGRESS y = (Region, REF=\"East\")";
	let err = s.run(&parse(cmd).unwrap()).unwrap_err();
	for name in ["West", "East", "South", "North"] {
		assert!(err.message.contains(name));
	}
	let mut data = s.data.unwrap();
	data.columns[0].labels = Some(ValueLabels(vec![("2".into(), "Middle".into())]));
	let terms = ["(code, REF=\"Middle\")", "(flag, REF=Yes)"].map(TermSpec::parse);
	let r = regress(&data, "y", &terms, 0.95).unwrap();
	assert_eq!(r.fit.terms[0].name, "code (1/Middle)");
	assert_eq!(r.fit.terms[3].name, "flag (No/Yes)");
}

fn compare(
	expected: &mut std::str::Lines<'_>,
	model: &str,
	reference: &str,
	name: &str,
	values: [f64; 3],
) {
	let fields = expected.next().unwrap().split(',').collect::<Vec<_>>();
	assert_eq!((fields[0], fields[1]), (model, reference));
	let term = match fields[2] {
		"(Intercept)" => "CONSTANT".into(),
		"flagTRUE" => "flag (Yes/No)".into(),
		"x" => "x".into(),
		group => format!("Region ({}/{reference})", &group[1..]),
	};
	assert_eq!(name, term);
	for (got, want) in values.iter().zip(&fields[3..]) {
		let want = want.parse::<f64>().unwrap();
		assert!((got - want).abs() <= 1e-8 * want.abs(), "{model} {term}: {got} vs {want}");
	}
}

#[test]
fn matches_r_factor_and_relevel() {
	let data = session("ORDER=ON").data.unwrap();
	let mut expected = include_str!("fixtures/factor_r.csv").lines();
	assert_eq!(expected.next(), Some("model,reference,term,coef,se,p"));
	for (group, reference) in [("Region", "West"), ("(Region, REF=\"South\")", "South")] {
		let terms = [group, "x", "flag"].map(TermSpec::parse);
		let r = regress(&data, "y", &terms, 0.95).unwrap();
		for t in &r.fit.terms {
			compare(&mut expected, "lm", reference, &t.name, [t.coef, t.se, t.p]);
		}
		let checks =
			epi_analysis::checks::regress_checks(&data, "y", &terms, &r, 0.95).unwrap();
		assert_eq!(checks.adjusted[0].levels[0], reference);
		let binary = logistic(&data, "event", &terms, 0.95).unwrap();
		let hazard = coxph(&data, "days", &terms, "event", "1", &[], 0.95).unwrap();
		for (model, fit) in [("glm", binary.fit), ("cox", hazard.fit)] {
			for t in fit.terms {
				compare(
					&mut expected,
					model,
					reference,
					&t.name,
					[t.coef, t.se, t.p],
				);
			}
		}
	}
	assert!(expected.next().is_none());
}

#[test]
fn a_reference_also_orders_full_coding_and_matched_models() {
	let data = session("ORDER=ON").data.unwrap();
	let terms = [TermSpec::parse("(Region, REF=\"South\")")];
	let full = epi_analysis::regress_no_intercept(&data, "y", &terms, None, 0.95).unwrap();
	assert_eq!(full.fit.terms[0].name, "Region (South)");
	assert_eq!(full.fit.terms[1].name, "Region (West)");
	let matched = epi_analysis::logistic_matched(&data, "event", &terms, "flag", 0.95).unwrap();
	assert_eq!(matched.fit.terms[0].name, "Region (West/South)");
}

#[test]
fn repeated_names_keep_their_first_place_and_numbers_ignore_order() {
	let mut s = session("");
	let cmd = r#"RECODE code TO Area ORDER=ON
 1 = "West"
 2 = "East"
 3 = "West"
 ELSE = "Central"
 END
 RECODE code TO Score ORDER=ON
 1 = 9
 ELSE = 3
 END
 ASSIGN Copy = Area"#;
	s.run(&parse(cmd).unwrap()).unwrap();
	let d = s.data.unwrap();
	for name in ["Area", "Copy"] {
		let c = d.column(name).unwrap();
		assert_eq!(
			epi_analysis::model::comparison_groups(
				c,
				&(0..d.rows()).collect::<Vec<_>>(),
				30
			),
			["West", "East", "Central"]
		);
	}
	assert!(d.column("Score").unwrap().text_order.is_none());
}
