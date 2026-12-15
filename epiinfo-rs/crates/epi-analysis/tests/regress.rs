//! REGRESS on data: dummy coding, missing values, interactions and the
//! one-predictor correlations, checked against R lm().

use epi_analysis::{regress, TermSpec};
use std::path::PathBuf;

fn close(got: f64, want: f64, what: &str) {
	assert!((got - want).abs() < 1e-8 * want.abs().max(1.0), "{what}: got {got}, R {want}");
}

fn check(fit: &epi_stats::linear::LinearFit, want: &[(&str, f64, f64)]) {
	let got: Vec<&str> = fit.terms.iter().map(|t| t.name.as_str()).collect();
	assert_eq!(got, want.iter().map(|w| w.0).collect::<Vec<_>>());
	for (t, (name, b, se)) in fit.terms.iter().zip(want) {
		close(t.coef, *b, &format!("{name} coef"));
		close(t.se, *se, &format!("{name} se"));
	}
}

#[test]
fn fixture_model() {
	let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/logistic_data.csv");
	let d = epi_data::open(&path, None).unwrap();
	let terms: Vec<TermSpec> = ["GROUP", "SMOKER", "Y"].map(TermSpec::parse).into();
	let r = regress(&d, "DOSE", &terms, 0.95).unwrap();
	assert_eq!((r.fit.n, r.missing), (79, 1));
	check(
		&r.fit,
		&[
			("GROUP (rural/city)", 0.972235079135, 0.742426077101),
			("GROUP (town/city)", -0.114609193260, 0.703409893973),
			("SMOKER (Yes/No)", -1.719797608815, 0.592886819717),
			("Y (1/0)", 2.096751943064, 0.641721048258),
			("CONSTANT", 4.279272185188, 0.731133863949),
		],
	);
	close(r.fit.terms[0].lower, -0.507081171444, "LCL");
	close(r.fit.r_squared, 0.179749508811, "r2");
	assert!(r.fit.pearson.is_none());
	assert!(regress(&d, "GROUP", &terms[2..], 0.95)
		.unwrap_err()
		.to_string()
		.contains("number"));
}

#[test]
fn oswego_models() {
	let Some(dir) = std::env::var_os("EPI_SAMPLES").map(PathBuf::from) else { return };
	let d = epi_data::open(&dir.join("Sample/Sample.mdb"), Some("Oswego")).unwrap();
	let terms: Vec<TermSpec> = ["SEX", "ILL", "VANILLA*SEX"].map(TermSpec::parse).into();
	let r = regress(&d, "AGE", &terms, 0.95).unwrap();
	check(
		&r.fit,
		&[
			("SEX (Male/Female)", -1.05353715383, 9.18482036229),
			("ILL (Yes/No)", 5.85481217439, 5.70236367743),
			("VANILLA (Yes/No) * SEX (Male/Female)", 2.78578283521, 9.73176386070),
			("CONSTANT", 32.80353715383, 5.07635329322),
		],
	);
	close(r.fit.r_squared, 0.022710788530, "r2");
	// one predictor: correlations too
	let r = regress(&d, "AGE", &[TermSpec::parse("ILL")], 0.95).unwrap();
	check(
		&r.fit,
		&[
			("ILL (Yes/No)", 6.32983508246, 5.06732605579),
			("CONSTANT", 32.93103448276, 3.96850684660),
		],
	);
	close(r.fit.pearson.unwrap().r, 0.020927581725_f64.sqrt(), "pearson");
	close(r.fit.spearman.unwrap().r, 0.125264845677, "spearman");
	print!("{}", epi_analysis::report::regress(&r, 0.95));
}

/// REGRESS … NOINTERCEPT: the parser drops the constant and the fit matches
/// R's `lm(c(5, 7, 3) ~ c(1, 2, 3) - 1)` (coef 2, R-squared 56/83, SSE 27).
#[test]
fn no_intercept_matches_r() {
	use epi_analysis::program::{parse, Stmt};
	use epi_data::{Column, ColumnData, Dataset};
	let d = Dataset {
		columns: vec![
			Column::new("Y", ColumnData::Number(vec![Some(5.0), Some(7.0), Some(3.0)])),
			Column::new("X", ColumnData::Number(vec![Some(1.0), Some(2.0), Some(3.0)])),
		],
	};
	let terms = [TermSpec::parse("X")];
	let p = parse("REGRESS Y = X NOINTERCEPT\n").unwrap();
	assert!(matches!(&p[0].stmt, Stmt::Regress { intercept: false, .. }));
	let r = epi_analysis::regress_no_intercept(&d, "Y", &terms, None, 0.95).unwrap();
	let got: Vec<&str> = r.fit.terms.iter().map(|t| t.name.as_str()).collect();
	assert_eq!(got, vec!["X"], "no CONSTANT row");
	close(r.fit.terms[0].coef, 2.0, "coef");
	close(r.fit.r_squared, 56.0 / 83.0, "r2");
	close(r.fit.regression_ss, 56.0, "reg SS");
	close(r.fit.residual_ss, 27.0, "SSE");
	close(r.fit.total_ss, 83.0, "SST");
	assert_eq!((r.fit.regression_df, r.fit.residual_df, r.fit.total_df), (1.0, 2.0, 3.0));
	// the same model with the intercept keeps the CONSTANT row
	let with = epi_analysis::regress(&d, "Y", &terms, 0.95).unwrap();
	assert_eq!(with.fit.terms.last().unwrap().name, "CONSTANT");
}

/// REGRESS … NOINTERCEPT with a text predictor. R's `lm(y ~ factor(G) - 1)`
/// is a cell-means model: one coefficient per level (a=2, b=6, c=10; SSE 6,
/// R-squared 140/143). Our no-intercept coding now matches that.
#[test]
fn no_intercept_categorical_matches_r() {
	use epi_data::{Column, ColumnData, Dataset};
	let d = Dataset {
		columns: vec![
			Column::new(
				"Y",
				ColumnData::Number(vec![
					Some(1.0),
					Some(3.0),
					Some(5.0),
					Some(7.0),
					Some(9.0),
					Some(11.0),
				]),
			),
			Column::new(
				"G",
				ColumnData::Text(vec![
					Some("a".into()),
					Some("a".into()),
					Some("b".into()),
					Some("b".into()),
					Some("c".into()),
					Some("c".into()),
				]),
			),
		],
	};
	let r = epi_analysis::regress_no_intercept(&d, "Y", &[TermSpec::parse("G")], None, 0.95)
		.unwrap();
	let got: Vec<&str> = r.fit.terms.iter().map(|t| t.name.as_str()).collect();
	assert_eq!(got, vec!["G (a)", "G (b)", "G (c)"], "one column per level");
	close(r.fit.terms[0].coef, 2.0, "a coef");
	close(r.fit.terms[1].coef, 6.0, "b coef");
	close(r.fit.terms[2].coef, 10.0, "c coef");
	close(r.fit.r_squared, 140.0 / 143.0, "r2");
	close(r.fit.regression_ss, 280.0, "reg SS");
	close(r.fit.residual_ss, 6.0, "SSE");
	close(r.fit.total_ss, 286.0, "SST");
	assert_eq!((r.fit.regression_df, r.fit.residual_df, r.fit.total_df), (3.0, 3.0, 6.0));
	let text = epi_analysis::report::regress(&r, 0.95);
	assert!(text.contains("as R's"), "{text}");
}

fn partial_f_data(fields: &[&str]) -> epi_data::Dataset {
	use epi_data::{Column, ColumnData};
	let numbers = |name: &str, values: &str| {
		Column::new(
			name,
			ColumnData::Number(
				values.split(' ').map(|v| Some(v.parse().unwrap())).collect(),
			),
		)
	};
	let text = |name: &str, values: &str| {
		Column::new(
			name,
			ColumnData::Text(values.split(' ').map(|v| Some(v.to_string())).collect()),
		)
	};
	let mut columns = vec![numbers("Y", fields[1]), text("G", fields[3])];
	if !fields[2].is_empty() {
		columns.push(numbers("X", fields[2]));
	}
	if !fields[4].is_empty() {
		columns.push(text("H", fields[4]));
	}
	epi_data::Dataset { columns }
}

#[test]
fn partial_f_matches_r_nested_models() {
	let mut checked = 0;
	for line in include_str!("fixtures/partial_f_r.csv").lines().skip(1) {
		let f: Vec<&str> = line.trim().split('|').collect();
		let data = partial_f_data(&f);
		let terms: Vec<TermSpec> = match f[0] {
			"adjusted" => ["X", "G"].map(TermSpec::parse).into(),
			"two_factors" => ["G", "H"].map(TermSpec::parse).into(),
			_ => [TermSpec::parse("G")].into(),
		};
		let result = if f[0] == "no_intercept" {
			epi_analysis::regress_no_intercept(&data, "Y", &terms, None, 0.95).unwrap()
		} else {
			regress(&data, "Y", &terms, 0.95).unwrap()
		};
		let test = result.partial_f.iter().find(|(name, _)| name == f[5]).unwrap().1;
		for (name, got, column) in [
			("reduced df", test.reduced_df, 6),
			("reduced RSS", test.reduced_ss, 7),
			("df", test.df, 8),
			("SS", test.ss, 9),
			("F", test.f, 10),
			("p", test.p, 11),
		] {
			close(got, f[column].parse().unwrap(), &format!("{} {name}", f[0]));
		}
		checked += 1;
		if f[0] == "adjusted" {
			assert_eq!(
				result.partial_f.len(),
				1,
				"continuous X has no categorical F-test"
			);
			assert!(epi_analysis::report::regress(&result, 0.95)
				.contains("Partial F-tests"));
		}
	}
	assert_eq!(checked, 5);
}

#[test]
fn residual_diagnostics_match_r() {
	use epi_data::{Column, ColumnData, Dataset};
	let column = |name, values: [f64; 4]| {
		Column::new(name, ColumnData::Number(values.map(Some).into()))
	};
	let data = Dataset {
		columns: vec![column("X", [1., 2., 3., 4.]), column("Y", [2., 1., 5., 4.])],
	};
	let r = regress(&data, "Y", &[TermSpec::parse("X")], 0.95).unwrap();
	// oracle/regression_diagnostics.R: lm, fitted, resid, qqnorm and qqline.
	let rows: Vec<Vec<f64>> = include_str!("fixtures/regression_diagnostics_r.csv")
		.lines()
		.skip(1)
		.map(|line| line.split('|').map(|v| v.parse().unwrap()).collect())
		.collect();
	let [raw, qq] = r.residual_plots();
	for (chart, xcol, ycol, want_line) in
		[(&raw, 0, 1, (0.0, 0.0)), (&qq, 2, 3, (rows[0][4], rows[0][5]))]
	{
		let epi_graph::Kind::Scatter { points, line } = &chart.kind else { panic!() };
		let line = line.expect("reference line");
		assert!((line.0 - want_line.0).abs() < 1e-9);
		assert!((line.1 - want_line.1).abs() < 1e-9);
		assert_eq!(points.len(), rows.len());
		for (i, &(x, y)) in points.iter().enumerate() {
			assert!((x - rows[i][xcol]).abs() < 1e-9, "x[{i}]");
			assert!((y - rows[i][ycol]).abs() < 1e-9, "y[{i}]");
		}
	}
}

#[test]
fn logistic_rejects_residuals() {
	assert!(epi_analysis::program::parse("LOGISTIC Y = X RESIDUALS").is_err());
}
