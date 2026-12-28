//! Pearson and Spearman tests for complete pairs, as in R's cor.test.

use crate::checks::pearson_interval;
use crate::dist::normal_sf;
use crate::linear::{correlation, ranks, Correlation};

/// The largest sample for which every order of the ranks is counted.
const EXACT_MOST: usize = 9;
/// The largest sample for which cor.test uses the series.
const SERIES_MOST: usize = 1290;

/// Where a p-value comes from. cor.test chooses by the size of the sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
	/// Every order of the ranks counted: up to 9 records without ties.
	Exact,
	/// A series close to the exact answer: up to 1290 records without ties.
	Series,
	/// Student's t: Pearson, and Spearman with ties or more records.
	T,
}

/// Why a pair has no numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
	TooFew,
	Constant,
}

/// Two variables, on the records that have both.
#[derive(Debug)]
pub struct Pair {
	pub n: usize,
	pub estimates: Result<Estimates, Reason>,
}

#[derive(Debug)]
pub struct Estimates {
	pub pearson: Correlation,
	/// Fisher's 95% limits of Pearson's r, from 4 records.
	pub interval: Option<(f64, f64)>,
	pub spearman: Correlation,
}

/// Both correlations of `x` and `y`, which hold one value per record.
pub fn pair(x: &[f64], y: &[f64]) -> Pair {
	assert_eq!(x.len(), y.len(), "one value of each per record");
	let n = x.len();
	let constant = |v: &[f64]| v.iter().all(|a| *a == v[0]);
	let estimates = if n < 3 {
		Err(Reason::TooFew)
	} else if constant(x) || constant(y) {
		Err(Reason::Constant)
	} else {
		let w = vec![1.; n];
		let pearson = correlation(x, y, &w);
		Ok(Estimates {
			pearson,
			interval: pearson_interval(pearson.r, n as f64, 0.95),
			spearman: spearman(x, y, &w, false),
		})
	};
	Pair { n, estimates }
}

/// Spearman's rho with the p-value of cor.test. With frequency weights p stays
/// the one from t: a weight above 1 is a tie.
pub(crate) fn spearman(x: &[f64], y: &[f64], w: &[f64], weighted: bool) -> Correlation {
	let a = ranks(x, w);
	let b = ranks(y, w);
	let mut result = correlation(&a, &b, w);
	let n = x.len();
	if weighted || !(3..=SERIES_MOST).contains(&n) || tied(&a) || tied(&b) {
		return result;
	}
	// S, the sum of the squared rank differences, and its mean without association
	let mean = (n * n * n - n) as f64 / 6.;
	let q = (mean * (1. - result.r)).round();
	// S is even. Reflect the lower tail to count the same upper tail.
	let cutoff = if q > mean { q } else { 2. * mean - q };
	let tail = if n <= EXACT_MOST {
		result.method = Method::Exact;
		exact(n, cutoff as usize)
	} else {
		result.method = Method::Series;
		series(n as f64, cutoff, mean)
	};
	result.p = (2. * tail).clamp(0., 1.);
	result
}

/// Do two records share a rank? Without ties each whole rank occurs once.
fn tied(ranks: &[f64]) -> bool {
	let mut seen = vec![false; ranks.len()];
	ranks.iter().any(|&r| std::mem::replace(&mut seen[r as usize - 1], true))
}

/// The share of all orders with S of at least `cutoff`. `counts[mask]` counts,
/// by S, the ways to give the ranks in `mask` to the first records.
fn exact(n: usize, cutoff: usize) -> f64 {
	let max = (n * n * n - n) / 3;
	let full = (1usize << n) - 1;
	let mut counts = vec![vec![0u32; max + 1]; full + 1];
	counts[0][0] = 1;
	for mask in 0..full {
		let k = mask.count_ones() as usize;
		for rank in 0..n {
			let next = mask | (1 << rank);
			if next == mask {
				continue;
			}
			let cost = k.abs_diff(rank).pow(2);
			for s in 0..=max - cost {
				counts[next][s + cost] += counts[mask][s];
			}
		}
	}
	counts[full][cutoff..].iter().sum::<u32>() as f64 / (1..=n).product::<usize>() as f64
}

/// The same share from the Edgeworth series of Best and Roberts (1975,
/// algorithm AS 89). S moves in steps of 2, so the cutoff goes back by 1.
fn series(n: f64, cutoff: f64, mean: f64) -> f64 {
	let x = ((cutoff - 1.) / mean - 1.) * (n - 1.).sqrt();
	let b = 1. / n;
	let y = x * x;
	let a0 = 0.2274 + b * (0.2531 + 0.1745 * b);
	let a1 = -0.0758 + b * (0.1033 + 0.3932 * b);
	let a2 = 0.0879 + 0.0151 * b;
	let a3 = 0.0072 - 0.0831 * b + y * b * (0.0131 - 0.00046 * y);
	let correction = x * b * (a0 + y * (a1 - y * b * (a2 - y * a3)));
	normal_sf(x) + correction * (-0.5 * y).exp()
}
