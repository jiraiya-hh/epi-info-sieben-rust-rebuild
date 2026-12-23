//! MATCH, checked against R (oracle_match.R: survival::clogit with
//! method = "exact", mantelhaen.test, mcnemar.test).

use epi_analysis::matched::match_analysis;
use std::path::PathBuf;

fn data(f: &str) -> epi_data::Dataset {
	epi_data::open(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join(f), None)
		.unwrap()
}

fn close(a: f64, b: f64, tol: f64) {
	assert!((a - b).abs() <= tol * b.abs().max(1.0), "{a} vs {b}");
}

#[test]
fn one_to_one_pairs() {
	let r = match_analysis(&data("match_pairs.csv"), "EXPOSED", "CASE", &["SETID".into()])
		.unwrap();
	assert_eq!((r.sets, r.cases, r.controls, r.ratio.as_str()), (40, 40, 40, "1:1"));
	let (t, a) = r.pairs.unwrap();
	assert_eq!(t, [10, 15, 5, 10]);
	let a = a.unwrap();
	close(a.odds_ratio, 3.0, 1e-12);
	close(a.mcnemar, 5.0, 1e-12); // mcnemar.test(correct = FALSE)
			       // pairs: MH and conditional MLE are both X / Y
	close(r.mh.unwrap().0, 3.0, 1e-12);
	let c = r.conditional.unwrap();
	close(c.odds_ratio, 2.999999999999, 1e-8);
	close(c.lower, 1.090341815368, 1e-6);
	close(c.upper, 8.254292253252, 1e-6);
	close(c.p, 0.033382416921, 1e-6);
}

#[test]
fn sets_of_varying_size() {
	let r = match_analysis(
		&data("match_sets.csv"),
		"EXPOSED",
		"CASE",
		&["SITE".into(), "SETNO".into()],
	)
	.unwrap();
	assert_eq!(r.uninformative, 1); // set 30: cases only
	assert_eq!(r.missing, 1);
	assert_eq!(r.sets, 59);
	assert!(r.ratio.starts_with("varies"), "{}", r.ratio);
	assert!(r.pairs.is_none());
	let (or, ci) = r.mh.unwrap();
	let (l, u) = ci.unwrap();
	close(or, 2.05348837209, 1e-10);
	close(l, 1.09669312421, 1e-8);
	close(u, 3.84502683680, 1e-8);
	let c = r.conditional.unwrap();
	close(c.odds_ratio, 2.1245208012804, 1e-7);
	close(c.lower, 1.1225577923629, 1e-6);
	close(c.upper, 4.0208073613495, 1e-6);
	close(c.p, 0.0206042967403, 1e-6);
}

#[test]
fn in_a_program() {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
	let mut s = epi_analysis::program::Session::new(dir);
	s.run(&epi_analysis::program::parse(
		"READ {match_pairs.csv}\nMATCH EXPOSED CASE MATCHVAR = SETID\n",
	)
	.unwrap())
		.unwrap();
	let out = &s.output;
	assert!(
		out.contains("40 matched sets")
			&& out.contains("McNemar")
			&& out.contains("Conditional MLE"),
		"{out}"
	);
	let e = epi_analysis::program::parse("MATCH EXPOSED CASE\n").unwrap_err();
	assert!(e.to_string().contains("MATCHVAR"));
	let mut s = epi_analysis::program::Session::new(
		PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests"),
	);
	let e = s
		.run(&epi_analysis::program::parse(
			"READ {cases.csv}\nMATCH AGE ILL MATCHVAR = VILLAGE\n",
		)
		.unwrap())
		.unwrap_err();
	assert!(e.to_string().contains("yes/no or 1/0"), "{e}");
}

/// Every pair that differs points the same way: no number is made up.
#[test]
fn pairs_pointing_one_way_have_no_odds_ratio() {
	for exposed in ["Yes", "No"] {
		let mut csv = "S,CASE,EXP\n".to_string();
		let other = if exposed == "Yes" { "No" } else { "Yes" };
		for set in 0..9 {
			csv += &format!("{set},Yes,{exposed}\n{set},No,{other}\n");
		}
		let d = epi_data::csv_reader::read_csv(csv.as_bytes()).unwrap();
		let r = epi_analysis::matched::match_analysis(&d, "EXP", "CASE", &["S".into()])
			.unwrap();
		assert!(r.conditional.unwrap_err().contains("cannot be calculated"));
	}
}
