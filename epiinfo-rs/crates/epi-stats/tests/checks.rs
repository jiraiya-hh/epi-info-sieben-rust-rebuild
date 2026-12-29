//! Numerical references from oracle/checks.R. Each input and its R results
//! share an ID, so regenerating the fixture needs no matching Rust data edits.
use epi_stats::checks::*;
use epi_stats::lowess::lowess;

fn records(kind: &str) -> impl Iterator<Item = (&'static str, Vec<f64>)> + '_ {
	include_str!("fixtures/checks_r.csv").lines().filter_map(move |line| {
		let mut fields = line.split(',');
		if fields.next()? != kind {
			return None;
		}
		let id = fields.next()?;
		Some((id, fields.map(|v| v.parse().unwrap()).collect()))
	})
}

fn rows(kind: &str, id: &str) -> Vec<Vec<f64>> {
	records(kind).filter(|(case, _)| *case == id).map(|(_, v)| v).collect()
}

#[track_caller]
fn compare(actual: &[f64], expected: &[f64], tolerance: f64) {
	assert_eq!(actual.len(), expected.len());
	for (a, b) in actual.iter().zip(expected) {
		assert!((a - b).abs() <= tolerance * b.abs(), "got {a}, R gives {b}");
	}
}

fn check_pairs(pairs: &[Pair], expected: &[Vec<f64>], skip: usize) {
	assert_eq!(pairs.len(), expected.len());
	for (p, row) in pairs.iter().zip(expected) {
		let v = &row[skip..];
		assert_eq!((p.first, p.second), (v[0] as usize, v[1] as usize));
		compare(&[p.diff, p.lower, p.upper, p.p], &v[2..], 2e-7);
	}
}

#[test]
fn group_tests_match_r() {
	assert_eq!(records("levene").count(), 4);
	for (id, v) in records("levene") {
		let g = rows("group", id);
		let a = levene(&g).unwrap();
		compare(&[a.f, a.df1, a.df2, a.p], &v, 1e-8);
		let expected = rows("games", id);
		let pairs = games_howell(&g, expected[0][0]).unwrap();
		check_pairs(&pairs, &expected, 1);
		if id == "constant" {
			assert!(welch_anova(&g).is_none());
		}
	}
	for (id, v) in records("welch") {
		let a = welch_anova(&rows("group", id)).unwrap();
		compare(&[a.f, a.df1, a.df2, a.p], &v, 1e-8);
	}
	for (id, v) in records("d") {
		let g = rows("group", id);
		compare(&[cohens_d(&g[0], &g[1]).unwrap()], &v, 1e-8);
	}
}

#[test]
fn signed_rank_and_fisher_intervals_match_r() {
	assert_eq!(records("signed").count(), 6);
	for (_, v) in records("signed") {
		let a = signed_rank(&v[5..]).unwrap();
		compare(&[a.v, a.p], &v[..2], 1e-8);
		assert_eq!(a.exact, v[2] == 1.);
		assert_eq!((a.used, a.zeros), (v[3] as usize, v[4] as usize));
	}
	for (_, v) in records("pearson") {
		let (lo, hi) = pearson_interval(v[0], v[1], v[2]).unwrap();
		compare(&[lo, hi], &v[3..], 1e-8);
	}
}

fn data(id: &str) -> (Vec<f64>, Vec<Vec<f64>>, Vec<String>) {
	let (y, x) = rows("record", id).into_iter().map(|r| (r[0], r[1..].to_vec())).unzip();
	let names = ["g2", "g3", "a", "b"].map(String::from).to_vec();
	(y, x, names)
}

#[test]
fn regression_diagnostics_match_r() {
	assert_eq!(records("bp").count(), 2);
	for (id, v) in records("bp") {
		let (y, x, names) = data(id);
		let m = model_checks(&y, &x, &names, v[0]).unwrap();
		let bp = m.breusch_pagan.unwrap();
		compare(&[bp.chi2, bp.df, bp.p], &v[1..], 1e-8);
		compare(&m.cooks, &rows("cooks", id)[0], 1e-8);
		compare(&m.leverage, &rows("leverage", id)[0], 1e-8);
		compare(&m.standardized, &rows("standardized", id)[0], 1e-8);
		let terms = m.robust.unwrap();
		assert_eq!(terms.len(), 5);
		for (j, r) in rows("hc3", id).iter().enumerate() {
			let t = &terms[j];
			assert_eq!(t.name, ["g2", "g3", "a", "b", "CONSTANT"][j]);
			compare(&[t.coef, t.se, t.lower, t.upper, t.t, t.p], r, 1e-8);
		}
		let inflation = gvif(&x, &[0, 0, 1, 2]).unwrap();
		assert_eq!(inflation.len(), 3);
		for (g, r) in inflation.iter().zip(rows("gvif", id)) {
			compare(&[g.term as f64, g.gvif, g.df as f64], &r, 1e-8);
		}
	}
}

#[test]
fn means_and_simultaneous_contrasts_match_emmeans() {
	for (id, v) in records("bp") {
		let (y, x, _) = data(id);
		let (means, pairs) = adjusted_means(&y, &x, &rows("row", id), v[0]).unwrap();
		assert_eq!(means.len(), 3);
		for (m, r) in means.iter().zip(rows("mean", id)) {
			compare(&[m.mean, m.se, m.lower, m.upper], &r, 1e-8);
		}
		check_pairs(&pairs, &rows("pair", id), 0);
	}
}

#[test]
fn large_offset_preserves_leverage_and_slopes() {
	let (y, mut x, names) = data("ordinary");
	let a = model_checks(&y, &x, &names, 0.95).unwrap();
	for row in &mut x {
		row[2] += 1e12;
	}
	let b = model_checks(&y, &x, &names, 0.95).unwrap();
	compare(&a.leverage, &b.leverage, 1e-8);
	compare(&a.cooks, &b.cooks, 1e-8);
	for (u, v) in a.robust.unwrap().iter().zip(b.robust.unwrap()).take(4) {
		compare(&[u.coef, u.se], &[v.coef, v.se], 1e-8);
	}
}

#[test]
fn lowess_matches_r() {
	assert_eq!(records("fit").count(), 9);
	for (id, v) in records("fit") {
		let x = &rows("x", id)[0];
		let y = &rows("y", id)[0];
		let sorted = &rows("sorted", id)[0];
		let range = y.iter().copied().fold(f64::NEG_INFINITY, f64::max)
			- y.iter().copied().fold(f64::INFINITY, f64::min);
		let points = lowess(x, y);
		assert_eq!(points.len(), v.len());
		for (i, (a, b)) in points.into_iter().enumerate() {
			assert_eq!(a, sorted[i]);
			assert!((b - v[i]).abs() <= 1e-8 * range, "{id} row {i}: {b} vs {}", v[i]);
		}
	}
	assert_eq!(lowess(&[3., 1., 2.], &[7.; 3]), vec![(1., 7.), (2., 7.), (3., 7.)]);
	assert!(lowess(&[1.], &[2.]).is_empty());
	assert!(lowess(&[1., 2.], &[1., f64::NAN]).is_empty());
	assert!(lowess(&[1., 2.], &[1.]).is_empty());
}

#[test]
fn invalid_samples() {
	let constant = [vec![1.; 5], vec![2.; 4]];
	assert!(levene(&constant).is_none());
	assert!(levene(&[vec![], vec![2.]]).is_none());
	assert!(welch_anova(&[vec![1.], vec![2., 3.]]).is_none());
	assert!(games_howell(&constant, 0.95).is_none());
	assert!(cohens_d(&constant[0], &constant[1]).is_none());
	assert!(signed_rank(&[0., 0.]).is_none());
	assert!(signed_rank(&[1., f64::INFINITY]).is_none());
	assert!(pearson_interval(0.4, 3., 0.95).is_none());
	assert!(pearson_interval(1.1, 5., 0.95).is_none());
	assert_eq!(pearson_interval(-1., 8., 0.95), Some((-1., -1.)));
}

#[test]
fn invalid_models_and_unit_leverage() {
	let y = [3., 1., 4., 2., 7.];
	let x: Vec<_> = y.iter().map(|&v| vec![v, v * 2.]).collect();
	let names = ["a".into(), "b".into()];
	assert!(model_checks(&y, &x, &names, 0.95).is_none());
	assert!(gvif(&x, &[0, 1]).is_none());
	assert!(adjusted_means(&y, &x, &x[..2], 0.95).is_none());
	assert!(model_checks(&[], &[], &[], 0.95).is_none());
	let x = [vec![0.], vec![0.], vec![0.], vec![0.], vec![1.]];
	assert!(gvif(&x, &[0]).is_none());
	assert!(model_checks(&[1.; 5], &x, &names[..1], 0.95).is_none());
	assert!(adjusted_means(&y, &x, &[vec![], vec![1.]], 0.95).is_none());
	let m = model_checks(&y, &x, &names[..1], 0.95).unwrap();
	assert!(m.robust.is_none() && m.cooks[4].is_nan());
	assert!(m.standardized[4].is_nan());
	assert!((m.leverage[4] - 1.).abs() < 1e-10);
	assert!(m.standardized[..4].iter().all(|z| z.is_finite()));
}
