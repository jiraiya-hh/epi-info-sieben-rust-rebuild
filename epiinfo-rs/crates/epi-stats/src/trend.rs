//! Chi square for trend (Mantel's extension test) for case-control data
//! across ordered exposure levels.
//!
//! Replaces `GetChiSquareForTrend` in
//! `EpiDashboard/StatCalc/ChiSquareControl.xaml.cs`. Equal to the
//! Cochran–Armitage statistic × (n − 1)/n (R: `prop.trend.test`).

use crate::dist::chi2_sf;

/// One exposure level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrendLevel {
	/// Exposure score (e.g. 0, 1, 2 or the dose).
	pub score: f64,
	pub cases: f64,
	pub controls: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrendResult {
	/// Odds ratio of each level against the first level (the first is 1).
	pub odds_ratios: Vec<f64>,
	pub chi_square: f64,
	/// Two-tailed p-value (1 degree of freedom).
	pub p: f64,
}

/// Why the levels can't be analysed, if they can't.
pub fn validate(levels: &[TrendLevel]) -> Result<(), &'static str> {
	if levels.len() < 2 {
		return Err("Enter at least two exposure levels.");
	}
	if levels.iter().any(|l| l.cases < 0.0 || l.controls < 0.0) {
		return Err("Counts cannot be negative.");
	}
	let cases: f64 = levels.iter().map(|l| l.cases).sum();
	let controls: f64 = levels.iter().map(|l| l.controls).sum();
	if cases == 0.0 || controls == 0.0 {
		return Err("There must be at least one case and one control.");
	}
	let first = levels[0].score;
	if levels.iter().all(|l| l.score == first) {
		return Err("The scores are all the same, so there is no trend to test.");
	}
	Ok(())
}

pub fn chi_square_for_trend(levels: &[TrendLevel]) -> TrendResult {
	let (a0, b0) = (levels[0].cases, levels[0].controls);
	let (mut t1, mut t2, mut t3, mut n1, mut n2) = (0.0, 0.0, 0.0, 0.0, 0.0);
	let mut odds_ratios = Vec::with_capacity(levels.len());
	for l in levels {
		let (x, a, b) = (l.score, l.cases, l.controls);
		let m = a + b;
		t1 += a * x;
		t2 += m * x;
		t3 += m * x * x;
		n1 += a;
		n2 += b;
		odds_ratios.push((a * b0) / (b * a0));
	}
	let n = n1 + n2;
	let v = n1 * n2 * (n * t3 - t2 * t2) / (n * n * (n - 1.0));
	let u = t1 - (n1 / n) * t2;
	let chi_square = u * u / v;
	TrendResult { odds_ratios, chi_square, p: chi2_sf(chi_square, 1.0) }
}
