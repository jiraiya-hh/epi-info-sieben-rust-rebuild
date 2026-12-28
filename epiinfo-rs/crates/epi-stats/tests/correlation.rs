use epi_stats::correlation::{pair, Method};

#[test]
fn matches_cor_test() {
	for (i, line) in include_str!("fixtures/correlation.csv").lines().enumerate() {
		let (values, expected) = line.split_once('|').unwrap();
		let y: Vec<f64> = values.split_whitespace().map(|v| v.parse().unwrap()).collect();
		let x: Vec<_> = (1..=y.len()).map(|v| v as f64).collect();
		let r = pair(&x, &y).estimates.unwrap();
		let method = match y.len() {
			_ if i % 5 == 2 => Method::T,
			3..=9 => Method::Exact,
			10..=1290 => Method::Series,
			_ => Method::T,
		};
		assert_eq!(r.spearman.method, method);
		assert_eq!(r.interval.is_some(), x.len() >= 4);
		let (lo, hi) = r.interval.unwrap_or((f64::NAN, f64::NAN));
		let actual = [r.pearson.r, r.pearson.p, lo, hi, r.spearman.r, r.spearman.p];
		for (a, e) in actual.into_iter().zip(expected.split(',')) {
			let e = e.parse::<f64>().unwrap();
			assert!(
				(a - e).abs() < 1e-10 || a.is_nan() && e.is_nan(),
				"row {i}: {a} vs {e}"
			);
		}
	}
}
