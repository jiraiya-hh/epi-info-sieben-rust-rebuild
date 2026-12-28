//! Linear regression by least squares (Analysis REGRESS).
//!
//! Replaces `StatisticsRepository/EILinearRegression.vb`: for each term the
//! coefficient with confidence limits, its SE, the F-test (= t², 1 and
//! residual df) and p; r²; the analysis-of-variance table; and with a single
//! predictor, Pearson's and Spearman's correlation.
//!
//! Solved by Householder QR rather than CDC's normal equations, which lose
//! precision when terms are nearly collinear. The limits use the t quantile
//! with the residual df (as R's `confint`).

use crate::dist::{f_upper, t_quantile_upper, t_two_sided};

#[derive(Debug, Clone, PartialEq)]
pub struct LinearTerm {
	pub name: String,
	pub coef: f64,
	pub lower: f64,
	pub upper: f64,
	pub se: f64,
	/// (coef / se)²
	pub f: f64,
	pub p: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Correlation {
	pub method: crate::correlation::Method,
	pub r: f64,
	pub t: f64,
	pub p: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpearmanBootstrap {
	pub rho: f64,
	pub lower: f64,
	pub upper: f64,
	/// Resamples with a defined correlation (constant resamples are left out).
	pub resamples: u32,
	pub seed: u64,
}

/// Spearman's rho: Pearson's correlation of midranks, as R's
/// `cor(method = "spearman")`.
pub fn spearman_rho(x: &[f64], y: &[f64]) -> f64 {
	let weights = vec![1.0; x.len()];
	correlation(&ranks(x, &weights), &ranks(y, &weights), &weights).r
}

/// Percentile interval using R's default type-7 sample quantiles.
pub fn percentile_interval(values: &[f64], confidence: f64) -> Option<(f64, f64)> {
	let mut sorted: Vec<f64> = values.iter().copied().filter(|x| x.is_finite()).collect();
	if sorted.is_empty() {
		return None;
	}
	sorted.sort_by(f64::total_cmp);
	let tail = (1.0 - confidence) / 2.0;
	Some((quantile_type7(&sorted, tail), quantile_type7(&sorted, 1.0 - tail)))
}

/// Paired-resampling percentile interval for Spearman's rho. SplitMix64 makes
/// the same seed, data and resample count produce exactly the same interval.
pub fn spearman_bootstrap(
	x: &[f64],
	y: &[f64],
	resamples: u32,
	seed: u64,
	confidence: f64,
) -> Option<SpearmanBootstrap> {
	if x.len() != y.len() || x.len() < 2 || resamples == 0 {
		return None;
	}
	let mut rng = SplitMix64(seed);
	let mut values = Vec::with_capacity(resamples as usize);
	for _ in 0..resamples {
		if crate::cancel::requested() {
			return None;
		}
		let indices: Vec<usize> =
			(0..x.len()).map(|_| (rng.next() % x.len() as u64) as usize).collect();
		let bx: Vec<f64> = indices.iter().map(|&i| x[i]).collect();
		let by: Vec<f64> = indices.iter().map(|&i| y[i]).collect();
		values.push(spearman_rho(&bx, &by));
	}
	let (lower, upper) = percentile_interval(&values, confidence)?;
	Some(SpearmanBootstrap {
		rho: spearman_rho(x, y),
		lower,
		upper,
		resamples: values.iter().filter(|x| x.is_finite()).count() as u32,
		seed,
	})
}

/// Partial F-test from two nested least-squares fits, as R's `anova(reduced, full)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PartialF {
	pub reduced_df: f64,
	pub reduced_ss: f64,
	pub df: f64,
	pub ss: f64,
	pub f: f64,
	pub p: f64,
}

pub fn partial_f(reduced: &LinearFit, full: &LinearFit) -> PartialF {
	let df = reduced.residual_df - full.residual_df;
	let ss = reduced.residual_ss - full.residual_ss;
	let f = ss / df / full.residual_ms;
	PartialF {
		reduced_df: reduced.residual_df,
		reduced_ss: reduced.residual_ss,
		df,
		ss,
		f,
		p: f_upper(f, df, full.residual_df),
	}
}

#[derive(Debug, Clone, PartialEq)]
pub struct LinearFit {
	/// The predictors, then "CONSTANT".
	pub terms: Vec<LinearTerm>,
	pub r_squared: f64,
	pub regression_df: f64,
	pub regression_ss: f64,
	pub regression_ms: f64,
	pub f: f64,
	pub f_p: f64,
	pub residual_df: f64,
	pub residual_ss: f64,
	pub residual_ms: f64,
	pub total_df: f64,
	pub total_ss: f64,
	/// With one predictor: Pearson's r (signed) and Spearman's rho.
	pub pearson: Option<Correlation>,
	pub spearman: Option<Correlation>,
	pub n: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LinearError {
	Stopped,
	/// Fewer records than coefficients + 1.
	TooFewRecords,
	/// The terms are collinear (or a term is constant).
	Singular,
}

impl std::fmt::Display for LinearError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			LinearError::Stopped => write!(f, "Stopped"),
			LinearError::TooFewRecords => {
				write!(f, "too few complete records for this many terms")
			}
			LinearError::Singular => write!(
				f,
				"the terms are collinear (one is constant or a combination of others); remove one"
			),
		}
	}
}

impl std::error::Error for LinearError {}

/// Fit `y` on the predictors `x[i]` (one row per record, without the
/// intercept). `names` names the predictor columns.
pub fn linear(
	y: &[f64],
	x: &[Vec<f64>],
	names: &[String],
	confidence: f64,
) -> Result<LinearFit, LinearError> {
	linear_fit(y, x, None, names, confidence, true)
}

/// As [`linear`], with frequency weights: a record of weight 3 counts as
/// three, so the residual df is Σw − k (as the repeated records give;
/// R's `lm(weights = )` treats weights as precision and uses n − k).
pub fn linear_weighted(
	y: &[f64],
	x: &[Vec<f64>],
	weights: Option<&[f64]>,
	names: &[String],
	confidence: f64,
) -> Result<LinearFit, LinearError> {
	linear_fit(y, x, weights, names, confidence, true)
}

/// As [`linear_weighted`]; `intercept: false` fits without a constant
/// (REGRESS … NOINTERCEPT, R's `lm(y ~ x - 1)`). R-squared then uses the
/// uncentred total sum of squares, and the tests have one more degree of
/// freedom.
pub fn linear_fit(
	y: &[f64],
	x: &[Vec<f64>],
	weights: Option<&[f64]>,
	names: &[String],
	confidence: f64,
	intercept: bool,
) -> Result<LinearFit, LinearError> {
	let n = y.len();
	let k = names.len() + intercept as usize;
	let wt = |i: usize| weights.map_or(1.0, |w| w[i]);
	let total_w: f64 = (0..n).map(wt).sum();
	if n < k || total_w <= k as f64 {
		return Err(LinearError::TooFewRecords);
	}
	// weighted least squares: rows scaled by √w; design by columns, intercept last
	let sw: Vec<f64> = (0..n).map(|i| wt(i).sqrt()).collect();
	let mut a: Vec<Vec<f64>> = (0..k)
		.map(|j| {
			(0..n).map(|i| sw[i] * if intercept && j == k - 1 { 1.0 } else { x[i][j] })
				.collect()
		})
		.collect();
	let mut qty: Vec<f64> = (0..n).map(|i| sw[i] * y[i]).collect();
	let scale =
		a.iter().map(|c| c.iter().map(|v| v * v).sum::<f64>().sqrt())
			.fold(0.0_f64, f64::max)
			.max(1e-300);
	let r = householder(&mut a, &mut qty, scale)?;
	// coefficients: back substitution R b = (Qᵀy)[..k]
	let mut b = vec![0.0; k];
	for i in (0..k).rev() {
		let s: f64 = (i + 1..k).map(|c| r[i][c] * b[c]).sum();
		b[i] = (qty[i] - s) / r[i][i];
	}
	// R⁻¹ (upper triangular), then (XᵀX)⁻¹ = R⁻¹ R⁻ᵀ
	let mut ri = vec![vec![0.0; k]; k];
	for c in 0..k {
		for i in (0..=c).rev() {
			let s: f64 = (i + 1..=c).map(|m| r[i][m] * ri[m][c]).sum();
			ri[i][c] = (if i == c { 1.0 } else { 0.0 } - s) / r[i][i];
		}
	}
	let sse: f64 = qty[k..].iter().map(|v| v * v).sum();
	let total_ss: f64 = if intercept {
		let ybar = (0..n).map(|i| wt(i) * y[i]).sum::<f64>() / total_w;
		(0..n).map(|i| wt(i) * (y[i] - ybar).powi(2)).sum()
	} else {
		(0..n).map(|i| wt(i) * y[i] * y[i]).sum()
	};
	let df = total_w - k as f64;
	let mse = sse / df;
	let tcrit = t_quantile_upper((1.0 - confidence) / 2.0, df);
	let terms = (0..k)
		.map(|j| {
			let var: f64 = (j..k).map(|m| ri[j][m] * ri[j][m]).sum::<f64>() * mse;
			let se = var.sqrt();
			let f = (b[j] / se).powi(2);
			LinearTerm {
				name: if intercept && j == k - 1 {
					"CONSTANT".into()
				} else {
					names[j].clone()
				},
				coef: b[j],
				lower: b[j] - tcrit * se,
				upper: b[j] + tcrit * se,
				se,
				f,
				p: f_upper(f, 1.0, df),
			}
		})
		.collect();
	let reg_df = if intercept { (k - 1) as f64 } else { k as f64 };
	let reg_ss = total_ss - sse;
	let f = reg_ss / reg_df / mse;
	let (pearson, spearman) = if intercept && k == 2 {
		let xs: Vec<f64> = x.iter().map(|r| r[0]).collect();
		let w: Vec<f64> = (0..n).map(wt).collect();
		(
			Some(correlation(&xs, y, &w)),
			Some(crate::correlation::spearman(&xs, y, &w, weights.is_some())),
		)
	} else {
		(None, None)
	};
	Ok(LinearFit {
		terms,
		r_squared: reg_ss / total_ss,
		regression_df: reg_df,
		regression_ss: reg_ss,
		regression_ms: reg_ss / reg_df,
		f,
		f_p: f_upper(f, reg_df, df),
		residual_df: df,
		residual_ss: sse,
		residual_ms: mse,
		total_df: if intercept { total_w - 1.0 } else { total_w },
		total_ss,
		pearson,
		spearman,
		n,
	})
}

/// Householder QR of the columns `a` (reducing each below the diagonal
/// and applying the same reflections to `qty`); returns R. `Singular`
/// when a column is (nearly) a combination of earlier ones.
fn householder(
	a: &mut [Vec<f64>],
	qty: &mut [f64],
	scale: f64,
) -> Result<Vec<Vec<f64>>, LinearError> {
	let k = a.len();
	let mut r = vec![vec![0.0; k]; k];
	for j in 0..k {
		let norm = a[j][j..].iter().map(|v| v * v).sum::<f64>().sqrt();
		if norm <= 1e-10 * scale {
			return Err(LinearError::Singular);
		}
		let alpha = if a[j][j] > 0.0 { -norm } else { norm };
		let mut v: Vec<f64> = a[j][j..].to_vec();
		v[0] -= alpha;
		let vv: f64 = v.iter().map(|t| t * t).sum();
		let reflect = |col: &mut [f64]| -> Result<(), LinearError> {
			let d: f64 = v.iter().zip(col.iter()).map(|(p, q)| p * q).sum::<f64>()
				* 2.0 / vv;
			for (i, (c, vi)) in col.iter_mut().zip(&v).enumerate() {
				if crate::cancel::checkpoint(i) {
					return Err(LinearError::Stopped);
				}
				*c -= d * vi;
			}
			Ok(())
		};
		for c in j..k {
			reflect(&mut a[c][j..])?;
		}
		reflect(&mut qty[j..])?;
		for c in j..k {
			r[j][c] = a[c][j];
		}
		if r[j][j].abs() <= 1e-10 * scale {
			return Err(LinearError::Singular);
		}
	}
	Ok(r)
}

/// Pearson's r (frequency weights `w`) with t = r·√((N−2)/(1−r²)), df
/// N − 2, N = Σw.
pub(crate) fn correlation(x: &[f64], y: &[f64], w: &[f64]) -> Correlation {
	let n: f64 = w.iter().sum();
	let mx = x.iter().zip(w).map(|(a, w)| a * w).sum::<f64>() / n;
	let my = y.iter().zip(w).map(|(b, w)| b * w).sum::<f64>() / n;
	let (mut sxy, mut sxx, mut syy) = (0.0, 0.0, 0.0);
	for i in 0..x.len() {
		sxy += w[i] * (x[i] - mx) * (y[i] - my);
		sxx += w[i] * (x[i] - mx).powi(2);
		syy += w[i] * (y[i] - my).powi(2);
	}
	let r = (sxy / (sxx * syy).sqrt()).clamp(-1., 1.);
	let t = ((n - 2.0) * r * r / (1.0 - r * r)).sqrt();
	Correlation { method: crate::correlation::Method::T, r, t, p: t_two_sided(t, n - 2.0) }
}

fn quantile_type7(sorted: &[f64], probability: f64) -> f64 {
	let h = (sorted.len() - 1) as f64 * probability;
	let lower = h.floor() as usize;
	let upper = h.ceil() as usize;
	sorted[lower] + (h - lower as f64) * (sorted[upper] - sorted[lower])
}

struct SplitMix64(u64);

impl SplitMix64 {
	fn next(&mut self) -> u64 {
		self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
		let mut z = self.0;
		z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
		z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
		z ^ (z >> 31)
	}
}

/// Mid-ranks with frequency weights `w`: a tie group of total weight W
/// after C ranked records gets C + (W + 1)/2 (1..n with weights all 1).
pub(crate) fn ranks(v: &[f64], w: &[f64]) -> Vec<f64> {
	let mut idx: Vec<usize> = (0..v.len()).collect();
	idx.sort_by(|&a, &b| v[a].total_cmp(&v[b]));
	let mut out = vec![0.0; v.len()];
	let (mut i, mut below) = (0, 0.0);
	while i < idx.len() {
		let mut j = i;
		while j + 1 < idx.len() && v[idx[j + 1]] == v[idx[i]] {
			j += 1;
		}
		let tie: f64 = idx[i..=j].iter().map(|&m| w[m]).sum();
		for &m in &idx[i..=j] {
			out[m] = below + (tie + 1.0) / 2.0;
		}
		below += tie;
		i = j + 1;
	}
	out
}
