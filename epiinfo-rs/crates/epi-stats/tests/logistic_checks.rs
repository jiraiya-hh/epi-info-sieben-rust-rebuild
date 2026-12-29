//! oracle/logistic_checks.R supplies both the records and R's answers.
use epi_stats::logistic_checks::checks;

fn compare(id: &str, key: &str, got: &[f64], want: &[f64]) {
	assert_eq!(got.len(), want.len(), "{id} {key}");
	for (i, (&a, &b)) in got.iter().zip(want).enumerate() {
		assert!((a - b).abs() < 1e-9 * b.abs().max(1.), "{id} {key}[{i}]: {a} vs {b}");
	}
}

fn example(id: &str) {
	let fixture = include_str!("fixtures/logistic_checks.txt");
	let rows = fixture.split_once(&format!("{id}\n")).unwrap().1;
	let read = |key: &str| -> Vec<f64> {
		let row = rows.lines().find(|line| line.starts_with(&format!("{key}|"))).unwrap();
		row.split('|').skip(1).map(|s| s.parse().unwrap()).collect()
	};
	let check = |key: &str, got: &[f64]| compare(id, key, got, &read(key));
	let y = read("y");
	let x: Vec<_> = read("x")
		.into_iter()
		.zip(read("z"))
		.map(|(v, z)| vec![v, f64::from(z == 2.), f64::from(z == 3.)])
		.collect();
	let c = checks(&y, &x, &[0, 1, 1], &[0], true).unwrap();
	check("counts", &[c.events as f64, c.coefficients as f64, c.per_coefficient]);
	check("flags", &[c.separated.into(), c.extreme.into(), c.converged.into()]);
	check("fitted", &c.fitted);
	check("leverage", &c.leverage);
	check("cook", &c.cooks);
	let curve = c.curvature[0].1.unwrap();
	check("curvature", &[curve.chi2, curve.p]);
	let vif: Vec<_> = c
		.inflation
		.unwrap()
		.iter()
		.flat_map(|g| [g.gvif, g.df as f64, g.gvif.powf(0.5 / g.df as f64)])
		.collect();
	check("vif", &vif);
	if let Some(t) = c.calibration {
		check("hl", &[t.chi2, t.df, t.p]);
	} else {
		assert!(rows.lines().any(|line| line == "hl|NA"));
	}
	check("bins", &c.bins.iter().flat_map(|&(a, b)| [a, b]).collect::<Vec<_>>());
	check("auc", &[c.auc]);
}

#[test]
fn ordinary() {
	example("normal");
}

#[test]
fn curved() {
	example("curve");
}

#[test]
fn separated() {
	example("split");
}
