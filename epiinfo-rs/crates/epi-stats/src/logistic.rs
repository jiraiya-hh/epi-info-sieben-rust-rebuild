//! Unconditional logistic regression (Analysis LOGISTIC).
//!
//! Replaces `StatisticsRepository/EILogisticRegression.vb` and its output in
//! `EILogisticOutput.vb`: for each term the odds ratio with Wald limits, the
//! coefficient, its SE, Z and p; overall convergence, iterations, final
//! −2·log-likelihood, and score and likelihood-ratio tests against the
//! intercept-only model (df = number of terms).
//!
//! Fitted by Newton–Raphson. Difference from Epi Info: the interval uses the
//! exact normal quantile (1.959964 for 95%); CDC's `ZFROMP` is an
//! approximation.

use crate::dist::{chi2_sf, normal_quantile, normal_sf};

#[derive(Debug, Clone, PartialEq)]
pub struct Term {
	pub name: String,
	pub coef: f64,
	pub se: f64,
	pub z: f64,
	pub p: f64,
	pub odds_ratio: f64,
	pub lower: f64,
	pub upper: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LogisticFit {
	/// The predictors, then the intercept ("CONSTANT"), as Epi Info lists them.
	pub terms: Vec<Term>,
	pub converged: bool,
	pub iterations: usize,
	pub log_likelihood: f64,
	pub log_likelihood_null: f64,
	/// −2·(ℓ₀ − ℓ), df = number of predictors
	pub likelihood_ratio: (f64, f64, f64),
	/// Score (Rao) test of all predictors at the null model: (statistic, df, p)
	pub score: (f64, f64, f64),
	pub n: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FitError {
	Stopped,
	NoData,
	/// The outcome has only one value.
	OutcomeConstant,
	/// Predictors are collinear (the information matrix is singular).
	Singular,
}

impl std::fmt::Display for FitError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			FitError::Stopped => write!(f, "Stopped"),
			FitError::NoData => write!(f, "no complete records to fit"),
			FitError::OutcomeConstant => {
				write!(f, "the outcome has only one value, so there is nothing to model")
			}
			FitError::Singular => {
				write!(f, "the terms are collinear (one is a combination of others); remove one")
			}
		}
	}
}

impl std::error::Error for FitError {}

/// Fit `y` (0/1) on the predictors `x[i]` (one row per record, without the
/// intercept). `names` names the predictor columns.
pub fn logistic(
	y: &[f64],
	x: &[Vec<f64>],
	names: &[String],
	confidence: f64,
) -> Result<LogisticFit, FitError> {
	logistic_weighted(y, x, None, names, confidence)
}

/// As [`logistic`], with frequency weights (a record of weight 3 counts as
/// three; any positive weight, as R's `glm(weights = )`).
pub fn logistic_weighted(
	y: &[f64],
	x: &[Vec<f64>],
	weights: Option<&[f64]>,
	names: &[String],
	confidence: f64,
) -> Result<LogisticFit, FitError> {
	logistic_fit(y, x, weights, names, confidence, true)
}

/// As [`logistic_weighted`]; `intercept: false` fits without a constant
/// (LOGISTIC … NOINTERCEPT, R's `glm(y ~ x - 1)`). The null model is then
/// every probability 0.5, and the tests have one more degree of freedom.
pub fn logistic_fit(
	y: &[f64],
	x: &[Vec<f64>],
	weights: Option<&[f64]>,
	names: &[String],
	confidence: f64,
	intercept: bool,
) -> Result<LogisticFit, FitError> {
	let n = y.len();
	if n == 0 {
		return Err(FitError::NoData);
	}
	let wt = |i: usize| weights.map_or(1.0, |w| w[i]);
	let k = names.len() + intercept as usize; // + intercept (last)
	let row = |i: usize| -> Vec<f64> {
		x[i].iter().copied().chain(intercept.then_some(1.0)).collect()
	};
	let ybar = (0..n).map(|i| wt(i) * y[i]).sum::<f64>() / (0..n).map(wt).sum::<f64>();
	if ybar <= 0.0 || ybar >= 1.0 {
		return Err(FitError::OutcomeConstant);
	}

	let loglik = |b: &[f64]| -> f64 {
		(0..n).take_while(|&i| !crate::cancel::checkpoint(i))
			.map(|i| {
				let eta: f64 = row(i).iter().zip(b).map(|(a, c)| a * c).sum();
				wt(i) * (y[i] * eta - log1p_exp(eta))
			})
			.sum()
	};
	// gradient and information at b
	let grad_info = |b: &[f64]| -> (Vec<f64>, Vec<Vec<f64>>) {
		let mut g = vec![0.0; k];
		let mut h = vec![vec![0.0; k]; k];
		for i in 0..n {
			if crate::cancel::checkpoint(i) {
				break;
			}
			let r = row(i);
			let eta: f64 = r.iter().zip(b).map(|(a, c)| a * c).sum();
			let p = 1.0 / (1.0 + (-eta).exp());
			let w = wt(i) * p * (1.0 - p);
			for a in 0..k {
				g[a] += wt(i) * r[a] * (y[i] - p);
				for c in 0..=a {
					h[a][c] += w * r[a] * r[c];
				}
			}
		}
		fill_upper(&mut h);
		(g, h)
	};

	// null model: intercept only
	let mut b0 = vec![0.0; k];
	if intercept {
		b0[k - 1] = (ybar / (1.0 - ybar)).ln();
	}
	let ll0 = loglik(&b0);

	// True collinearity shows at the start; a matrix that only becomes
	// singular while fitting means the estimates are running off
	// (separation), reported as non-convergence.
	let (g0, h0) = grad_info(&b0);
	check_stop()?;
	if invert(&h0).is_none() {
		return Err(FitError::Singular);
	}
	let (b, ll, converged, iterations) = newton(b0.clone(), ll0, &loglik, &grad_info);
	check_stop()?;
	let mut converged = converged;
	let (_, h) = grad_info(&b);
	let cov = invert(&h).unwrap_or_else(|| {
		converged = false;
		vec![vec![f64::NAN; k]; k]
	});
	let mut terms = wald_terms(&b, &cov, confidence, |j| {
		if intercept && j == k - 1 {
			"CONSTANT".into()
		} else {
			names[j].clone()
		}
	});
	// Epi Info prints no odds ratio for the constant.
	if let Some(c) = terms.last_mut().filter(|_| intercept) {
		c.odds_ratio = f64::NAN;
		c.lower = f64::NAN;
		c.upper = f64::NAN;
	}

	let df = (k - intercept as usize) as f64;
	let lr = -2.0 * (ll0 - ll);
	let score =
		solve(&h0, &g0).map_or(f64::NAN, |s| s.iter().zip(&g0).map(|(a, c)| a * c).sum());
	Ok(LogisticFit {
		terms,
		converged,
		iterations,
		log_likelihood: ll,
		log_likelihood_null: ll0,
		likelihood_ratio: (lr, df, chi2_sf(lr, df)),
		score: (score, df, chi2_sf(score, df)),
		n,
	})
}

/// log(1 + e^eta), computed stably.
fn check_stop() -> Result<(), FitError> {
	if crate::cancel::requested() {
		return Err(FitError::Stopped);
	}
	Ok(())
}

fn log1p_exp(eta: f64) -> f64 {
	if eta > 0.0 {
		eta + (-eta).exp().ln_1p()
	} else {
		eta.exp().ln_1p()
	}
}

/// Copies the lower triangle of a square matrix to the upper one.
fn fill_upper(h: &mut [Vec<f64>]) {
	let k = h.len();
	for a in 0..k {
		for c in a + 1..k {
			h[a][c] = h[c][a];
		}
	}
}

/// Wald terms: coefficient, standard error, z, p, and the odds ratio with
/// its `confidence` limits; `name(j)` names coefficient j.
fn wald_terms(
	b: &[f64],
	cov: &[Vec<f64>],
	confidence: f64,
	name: impl Fn(usize) -> String,
) -> Vec<Term> {
	let z_crit = normal_quantile(0.5 + confidence / 2.0);
	(0..b.len())
		.map(|j| {
			let se = cov[j][j].abs().sqrt();
			let z = b[j] / se;
			Term {
				name: name(j),
				coef: b[j],
				se,
				z,
				p: 2.0 * normal_sf(z.abs()),
				odds_ratio: b[j].exp(),
				lower: (b[j] - z_crit * se).exp(),
				upper: (b[j] + z_crit * se).exp(),
			}
		})
		.collect()
}

/// Gradient and information matrix at a coefficient vector.
pub(crate) type GradInfo = (Vec<f64>, Vec<Vec<f64>>);

/// Newton–Raphson from `b` with step halving; converged when no
/// coefficient moves more than 1e-9. Returns (b, ℓ, converged, iterations).
pub(crate) fn newton(
	mut b: Vec<f64>,
	mut ll: f64,
	loglik: &dyn Fn(&[f64]) -> f64,
	grad_info: &dyn Fn(&[f64]) -> GradInfo,
) -> (Vec<f64>, f64, bool, usize) {
	let (mut converged, mut iterations) = (false, 0);
	for it in 1..=50 {
		if crate::cancel::requested() {
			break;
		}
		iterations = it;
		let (g, h) = grad_info(&b);
		let Some(step) = solve(&h, &g) else { break };
		// step halving keeps the likelihood from falling
		let mut t = 1.0;
		let mut nb: Vec<f64>;
		let mut nll;
		loop {
			nb = b.iter().zip(&step).map(|(a, s)| a + t * s).collect();
			nll = loglik(&nb);
			if nll >= ll - 1e-12 || t < 1e-6 || crate::cancel::requested() {
				break;
			}
			t /= 2.0;
		}
		let moved = step.iter().map(|s| (t * s).abs()).fold(0.0_f64, f64::max);
		b = nb;
		ll = nll;
		if moved < 1e-9 {
			converged = true;
			break;
		}
	}
	// separation: estimates run off while the likelihood creeps up
	if b.iter().any(|v| v.abs() > 25.0) {
		converged = false;
	}
	(b, ll, converged, iterations)
}

/// A log-likelihood with its gradient and information matrix.
type LikDerivs = (f64, Vec<f64>, Vec<Vec<f64>>);

/// Add one record (weight `r`, covariates `xi`) to the derivatives of the
/// size-`j` subset sum: `dk[j]` (first) and `ek[j]` (second, lower half),
/// built from those of size `j - 1`.
fn add_subset_derivs(
	r: f64,
	xi: &[f64],
	j: usize,
	bk: &[f64],
	dk: &mut [Vec<f64>],
	ek: &mut [Vec<Vec<f64>>],
) {
	let k = xi.len();
	let rb = r * bk[j - 1];
	for a in 0..k {
		for c in 0..=a {
			let v = r
				* (ek[j - 1][a][c]
					+ xi[a] * dk[j - 1][c] + xi[c] * dk[j - 1][a]
					+ xi[a] * xi[c] * bk[j - 1]);
			ek[j][a][c] += v;
		}
	}
	for a in 0..k {
		dk[j][a] += r * dk[j - 1][a] + xi[a] * rb;
	}
}

/// Conditional log-likelihood of `b` over the informative `sets`, with its
/// gradient and information when `want_derivs`.
fn clogit_eval(
	sets: &[(Vec<usize>, usize)],
	x: &[Vec<f64>],
	y: &[f64],
	b: &[f64],
	want_derivs: bool,
) -> LikDerivs {
	let k = b.len();
	let mut ll = 0.0;
	let mut g = vec![0.0; k];
	let mut h = vec![vec![0.0; k]; k];
	for (recs, m) in sets {
		let m = *m;
		let eta: Vec<f64> = recs
			.iter()
			.map(|&i| x[i].iter().zip(b).map(|(a, c)| a * c).sum())
			.collect();
		// shift for stability: every subset has m members
		let shift = eta.iter().copied().fold(f64::MIN, f64::max);
		let r: Vec<f64> = eta.iter().map(|e| (e - shift).exp()).collect();
		// bk[j] = sum over subsets of size j of the product of r;
		// dk[j][a], ek[j][a][c] its first and second derivatives
		let mut bk = vec![0.0; m + 1];
		bk[0] = 1.0;
		let mut dk = vec![vec![0.0; k]; m + 1];
		let mut ek = vec![vec![vec![0.0; k]; k]; if want_derivs { m + 1 } else { 0 }];
		for (idx, &i) in recs.iter().enumerate() {
			let xi = &x[i];
			let top = m.min(idx + 1);
			for j in (1..=top).rev() {
				if crate::cancel::checkpoint(top - j) {
					return (ll, g, h);
				}
				let rb = r[idx] * bk[j - 1];
				if want_derivs {
					add_subset_derivs(
						r[idx],
						&xi[..k],
						j,
						&bk,
						&mut dk,
						&mut ek,
					);
				}
				bk[j] += rb;
			}
		}
		let case_eta: f64 = recs
			.iter()
			.zip(&eta)
			.filter(|(i, _)| y[**i] > 0.5)
			.map(|(_, e)| e - shift)
			.sum();
		ll += case_eta - bk[m].ln();
		if want_derivs {
			for a in 0..k {
				let sx: f64 = recs
					.iter()
					.filter(|&&i| y[i] > 0.5)
					.map(|&i| x[i][a])
					.sum();
				g[a] += sx - dk[m][a] / bk[m];
				for c in 0..=a {
					h[a][c] += ek[m][a][c] / bk[m]
						- dk[m][a] * dk[m][c] / (bk[m] * bk[m]);
				}
			}
		}
	}
	fill_upper(&mut h);
	(ll, g, h)
}

/// Conditional logistic regression for matched sets (LOGISTIC with
/// MATCHVAR): `set[i]` names record i's matched set. Uses the exact
/// conditional likelihood for any number of cases per set (R's
/// `clogit(method = "exact")`), computed by the recursion of Gail, Lubin &
/// Rubinstein (1981). Sets with only cases or only controls carry no
/// information and are dropped. There is no intercept; `n` counts the
/// records in informative sets.
///
/// Epi Info's `Conditional` (EILogisticRegression.vb) divides by the sum
/// over single records, which is right only for one case per set.
pub fn conditional_logistic(
	y: &[f64],
	x: &[Vec<f64>],
	set: &[usize],
	names: &[String],
	confidence: f64,
) -> Result<LogisticFit, FitError> {
	let k = names.len();
	// informative sets: (records, cases)
	let mut order: Vec<usize> = (0..y.len()).collect();
	order.sort_by_key(|&i| set[i]);
	let mut sets: Vec<(Vec<usize>, usize)> = Vec::new();
	for i in order {
		match sets.last_mut() {
			Some((recs, _)) if set[recs[0]] == set[i] => recs.push(i),
			_ => sets.push((vec![i], 0)),
		}
	}
	for (recs, m) in sets.iter_mut() {
		*m = recs.iter().filter(|&&i| y[i] > 0.5).count();
	}
	sets.retain(|(recs, m)| *m > 0 && *m < recs.len());
	if sets.is_empty() || k == 0 {
		return Err(FitError::NoData);
	}
	let n: usize = sets.iter().map(|(r, _)| r.len()).sum();

	// ℓ, gradient and information summed over sets
	let eval = |b: &[f64], want_derivs: bool| clogit_eval(&sets, x, y, b, want_derivs);
	let loglik = |b: &[f64]| eval(b, false).0;
	let grad_info = |b: &[f64]| {
		let (_, g, h) = eval(b, true);
		(g, h)
	};
	let b0 = vec![0.0; k];
	let (ll0, g0, h0) = eval(&b0, true);
	check_stop()?;
	if invert(&h0).is_none() {
		return Err(FitError::Singular);
	}
	let (b, ll, mut converged, iterations) = newton(b0, ll0, &loglik, &grad_info);
	check_stop()?;
	let (_, h) = grad_info(&b);
	let cov = invert(&h).unwrap_or_else(|| {
		converged = false;
		vec![vec![f64::NAN; k]; k]
	});
	let terms = wald_terms(&b, &cov, confidence, |j| names[j].clone());
	let df = k as f64;
	let lr = -2.0 * (ll0 - ll);
	let score =
		solve(&h0, &g0).map_or(f64::NAN, |s| s.iter().zip(&g0).map(|(a, c)| a * c).sum());
	Ok(LogisticFit {
		terms,
		converged,
		iterations,
		log_likelihood: ll,
		log_likelihood_null: ll0,
		likelihood_ratio: (lr, df, chi2_sf(lr, df)),
		score: (score, df, chi2_sf(score, df)),
		n,
	})
}

/// Solve A·x = b (A symmetric positive definite) by Gaussian elimination
/// with partial pivoting; `None` if singular.
pub fn solve(a: &[Vec<f64>], b: &[f64]) -> Option<Vec<f64>> {
	let k = b.len();
	let mut m: Vec<Vec<f64>> =
		a.iter().zip(b).map(|(r, v)| r.iter().copied().chain([*v]).collect()).collect();
	let scale = a.iter().flatten().fold(0.0_f64, |s, v| s.max(v.abs())).max(1e-300);
	for c in 0..k {
		let p = (c..k).max_by(|&i, &j| m[i][c].abs().total_cmp(&m[j][c].abs()))?;
		if m[p][c].abs() < 1e-12 * scale {
			return None;
		}
		m.swap(c, p);
		for r in 0..k {
			if r != c {
				let f = m[r][c] / m[c][c];
				for j in c..=k {
					m[r][j] -= f * m[c][j];
				}
			}
		}
	}
	Some((0..k).map(|i| m[i][k] / m[i][i]).collect())
}

/// Inverse of a square matrix; `None` if singular.
pub fn invert(a: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
	let k = a.len();
	let cols: Option<Vec<Vec<f64>>> = (0..k)
		.map(|j| {
			let e: Vec<f64> = (0..k).map(|i| if i == j { 1.0 } else { 0.0 }).collect();
			solve(a, &e)
		})
		.collect();
	let cols = cols?;
	Some((0..k).map(|i| (0..k).map(|j| cols[j][i]).collect()).collect())
}
