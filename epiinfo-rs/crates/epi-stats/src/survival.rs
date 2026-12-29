//! Kaplan–Meier survival and tests comparing groups (Analysis KMSURVIVAL).
//!
//! Replaces `StatisticsRepository/EIKaplanMeierSurvival.vb` and `logrank2`
//! in `EICoxGraph.vb`: the product-limit survival table for each group, and
//! the log-rank and Wilcoxon (Gehan–Breslow, weights = number at risk) tests.
//!
//! Additions to Epi Info: Greenwood standard errors with limits on the log
//! scale (R's `survfit` default) and the median survival time.

use crate::dist::{chi2_sf, normal_quantile};

pub mod cox_checks;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KmRow {
	pub time: f64,
	pub at_risk: f64,
	pub failures: f64,
	pub censored: f64,
	pub survival: f64,
	/// Greenwood standard error of the survival probability.
	pub se: f64,
	pub lower: f64,
	pub upper: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KmCurve {
	/// One row per distinct time (failures or censorings).
	pub rows: Vec<KmRow>,
	pub n: f64,
	pub failures: f64,
	/// The first time survival falls to 0.5 or below (midway to the next
	/// failure time when it equals 0.5 exactly, as R does); `None` if it never does.
	pub median: Option<f64>,
}

/// Product-limit estimate for one group. `event[i]` is true for a failure,
/// false for a censored record.
pub fn kaplan_meier(time: &[f64], event: &[bool], confidence: f64) -> KmCurve {
	let mut idx: Vec<usize> = (0..time.len()).collect();
	idx.sort_by(|&a, &b| time[a].total_cmp(&time[b]));
	let z = normal_quantile(0.5 + confidence / 2.0);
	let (mut s, mut green) = (1.0_f64, 0.0_f64);
	let mut at_risk = time.len() as f64;
	let mut rows = Vec::new();
	let mut i = 0;
	while i < idx.len() {
		let t = time[idx[i]];
		let (mut d, mut c) = (0.0, 0.0);
		while i < idx.len() && time[idx[i]] == t {
			if event[idx[i]] {
				d += 1.0
			} else {
				c += 1.0
			}
			i += 1;
		}
		if d > 0.0 {
			s *= (at_risk - d) / at_risk;
			green += if at_risk > d {
				d / (at_risk * (at_risk - d))
			} else {
				f64::INFINITY
			};
		}
		let (se, lower, upper) = if s > 0.0 && green.is_finite() {
			let h = green.sqrt();
			(s * h, s * (-z * h).exp(), (s * (z * h).exp()).min(1.0))
		} else {
			(f64::NAN, f64::NAN, f64::NAN) // survival 0: Greenwood is infinite
		};
		rows.push(KmRow {
			time: t,
			at_risk,
			failures: d,
			censored: c,
			survival: s,
			se,
			lower,
			upper,
		});
		at_risk -= d + c;
	}
	let failures = rows.iter().map(|r| r.failures).sum();
	let events: Vec<&KmRow> = rows.iter().filter(|r| r.failures > 0.0).collect();
	let median = events.iter().position(|r| r.survival <= 0.5 + 1e-12).map(|k| {
		if (events[k].survival - 0.5).abs() < 1e-12 {
			// flat at exactly 0.5: midway to the next failure time
			events.get(k + 1)
				.map_or(events[k].time, |nx| (events[k].time + nx.time) / 2.0)
		} else {
			events[k].time
		}
	});
	KmCurve { rows, n: time.len() as f64, failures, median }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroupTest {
	pub statistic: f64,
	pub df: f64,
	pub p: f64,
}

/// Add one event time to the observed − expected sums `u` and variances
/// `v` of the log-rank (weight 1) and Wilcoxon (weight `n`) tests. `d` and
/// `risk` are the deaths and the number at risk in each kept group; `n` and
/// `dt` are the totals over all groups.
fn add_event_time(
	u: &mut [Vec<f64>; 2],
	v: &mut [Vec<Vec<f64>>; 2],
	(d, risk): (&[f64], &[f64]),
	n: f64,
	dt: f64,
) {
	let g = d.len();
	let var_f = if n > 1.0 { dt * (n - dt) / (n * n * (n - 1.0)) } else { 0.0 };
	for (w, weight) in [(0, 1.0), (1, n)] {
		for a in 0..g {
			u[w][a] += weight * (d[a] - risk[a] * dt / n);
			for b in 0..g {
				let delta = if a == b { n } else { 0.0 };
				v[w][a][b] += weight * weight * risk[a] * (delta - risk[b]) * var_f;
			}
		}
	}
}

/// Log-rank and Wilcoxon (Gehan–Breslow) tests of equal survival across
/// groups `group[i]` in `0..groups`; `None` with fewer than two groups.
pub fn compare(
	time: &[f64],
	event: &[bool],
	group: &[usize],
	groups: usize,
) -> Option<(GroupTest, GroupTest)> {
	// groups with no records take no part (as in R's survdiff)
	let mut present: Vec<usize> = group.to_vec();
	present.sort_unstable();
	present.dedup();
	if present.len() < groups {
		let remap: Vec<usize> =
			group.iter().map(|k| present.binary_search(k).expect("present")).collect();
		return compare(time, event, &remap, present.len());
	}
	if groups < 2 {
		return None;
	}
	let g = groups - 1; // the last group is dropped (its O − E is implied)
	let mut idx: Vec<usize> = (0..time.len()).collect();
	idx.sort_by(|&a, &b| time[a].total_cmp(&time[b]));
	let mut risk = vec![0.0; groups];
	for &k in group {
		risk[k] += 1.0;
	}
	let mut u = [vec![0.0; g], vec![0.0; g]]; // O − E: log-rank, Wilcoxon
	let mut v = [vec![vec![0.0; g]; g], vec![vec![0.0; g]; g]];
	let mut i = 0;
	while i < idx.len() {
		let t = time[idx[i]];
		let mut d = vec![0.0; groups];
		let mut left = vec![0.0; groups];
		while i < idx.len() && time[idx[i]] == t {
			let k = group[idx[i]];
			if event[idx[i]] {
				d[k] += 1.0;
			}
			left[k] += 1.0;
			i += 1;
		}
		let n: f64 = risk.iter().sum();
		let dt: f64 = d.iter().sum();
		if dt > 0.0 {
			add_event_time(&mut u, &mut v, (&d[..g], &risk[..g]), n, dt);
		}
		for k in 0..groups {
			risk[k] -= left[k];
		}
	}
	let stat = |w: usize| {
		let x = crate::logistic::solve(&v[w], &u[w])
			.map_or(f64::NAN, |s| s.iter().zip(&u[w]).map(|(a, b)| a * b).sum());
		GroupTest { statistic: x, df: g as f64, p: chi2_sf(x, g as f64) }
	};
	Some((stat(0), stat(1)))
}

/// A Cox model's results. Same layout as logistic regression: for each
/// term, `odds_ratio`/`lower`/`upper` hold the **hazard ratio** and its
/// Wald limits; there is no constant.
pub type CoxFit = crate::logistic::LogisticFit;

/// Cox proportional-hazards regression (Analysis COXPH), Breslow's method
/// for tied times as in Epi Info's `BreslowLikelihood`
/// (`EICoxLikelihood.vb`), equal to R `coxph(ties = "breslow")`.
/// `strata[i]`, if given, fits a stratified model (separate baseline hazard
/// per stratum). `n` counts records; the score and likelihood-ratio tests
/// compare with all coefficients 0.
pub fn cox(
	time: &[f64],
	event: &[bool],
	x: &[Vec<f64>],
	names: &[String],
	strata: Option<&[usize]>,
	confidence: f64,
) -> Result<CoxFit, crate::logistic::FitError> {
	cox_weighted(time, event, x, None, names, strata, confidence)
}

/// As [`cox`], with frequency (case) weights, as R's `coxph(weights = )`.
pub fn cox_weighted(
	time: &[f64],
	event: &[bool],
	x: &[Vec<f64>],
	weights: Option<&[f64]>,
	names: &[String],
	strata: Option<&[usize]>,
	confidence: f64,
) -> Result<CoxFit, crate::logistic::FitError> {
	cox_extended(time, event, x, names, CoxOptions { weights, strata, confidence }, None)
}

pub struct CoxOptions<'a> {
	pub weights: Option<&'a [f64]>,
	pub strata: Option<&'a [usize]>,
	pub confidence: f64,
}

/// The extended Cox model (time-dependent covariates, as Analysis COXPH's
/// `term :time function:`). `g(t)` gives one multiplier per column of `x`
/// at event time `t`: column `a` enters the risk set at `t` as
/// `x[i][a] * g(t)[a]` (1 for ordinary columns). Same as R
/// `coxph(..., tt = function(x, t, ...) x * g(t), ties = "breslow")`.
pub fn cox_extended(
	time: &[f64],
	event: &[bool],
	x: &[Vec<f64>],
	names: &[String],
	options: CoxOptions<'_>,
	g: Option<&dyn Fn(f64) -> Vec<f64>>,
) -> Result<CoxFit, crate::logistic::FitError> {
	use crate::logistic::{invert, newton, solve, FitError, LogisticFit};
	let CoxOptions { weights, strata, confidence } = options;
	let n = time.len();
	let k = names.len();
	if n == 0 || k == 0 {
		return Err(FitError::NoData);
	}
	if !event.iter().any(|&e| e) {
		return Err(FitError::OutcomeConstant);
	}
	let st = |i: usize| strata.map_or(0, |s| s[i]);
	// by stratum, then time descending: risk sets accumulate as we go
	let mut order: Vec<usize> = (0..n).collect();
	order.sort_by(|&a, &b| st(a).cmp(&st(b)).then(time[b].total_cmp(&time[a])));
	let data = CoxData { time, event, x, weights, strata, order, k };

	// time-dependent: g at each distinct event time, computed once
	let gtab: Option<Vec<(f64, Vec<f64>)>> = g.map(|g| {
		let mut ts: Vec<f64> = (0..n).filter(|&i| event[i]).map(|i| time[i]).collect();
		ts.sort_by(f64::total_cmp);
		ts.dedup();
		ts.into_iter().map(|t| (t, g(t))).collect()
	});
	let eval = |b: &[f64], derivs: bool| match &gtab {
		Some(gt) => data.eval_tv(b, derivs, gt),
		None => data.eval_ph(b, derivs),
	};
	let loglik = |b: &[f64]| eval(b, false).0;
	let grad_info = |b: &[f64]| {
		let (_, g, h) = eval(b, true);
		(g, h)
	};
	let b0 = vec![0.0; k];
	let (ll0, g0, h0) = eval(&b0, true);
	if invert(&h0).is_none() {
		return Err(FitError::Singular);
	}
	let (b, ll, mut converged, iterations) = newton(b0, ll0, &loglik, &grad_info);
	let (_, h) = grad_info(&b);
	let cov = invert(&h).unwrap_or_else(|| {
		converged = false;
		vec![vec![f64::NAN; k]; k]
	});
	let terms = cox_terms(&b, &cov, names, confidence);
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

/// One row per term: coefficient, SE, z, p and the hazard ratio with its limits.
fn cox_terms(
	b: &[f64],
	cov: &[Vec<f64>],
	names: &[String],
	confidence: f64,
) -> Vec<crate::logistic::Term> {
	let z_crit = normal_quantile(0.5 + confidence / 2.0);
	(0..b.len())
		.map(|j| {
			let se = cov[j][j].abs().sqrt();
			let z = b[j] / se;
			crate::logistic::Term {
				name: names[j].clone(),
				coef: b[j],
				se,
				z,
				p: 2.0 * crate::dist::normal_sf(z.abs()),
				odds_ratio: b[j].exp(),
				lower: (b[j] - z_crit * se).exp(),
				upper: (b[j] + z_crit * se).exp(),
			}
		})
		.collect()
}

/// Log-likelihood, gradient and information matrix.
type Derivs = (f64, Vec<f64>, Vec<Vec<f64>>);

/// What a Cox fit works on.
struct CoxData<'a> {
	time: &'a [f64],
	event: &'a [bool],
	x: &'a [Vec<f64>],
	weights: Option<&'a [f64]>,
	strata: Option<&'a [usize]>,
	/// By stratum, then time descending.
	order: Vec<usize>,
	/// Number of terms.
	k: usize,
}

/// Running sums over a risk set: Σr, Σr·z and Σr·z·zᵀ (lower triangle).
struct RiskSums {
	s0: f64,
	s1: Vec<f64>,
	s2: Vec<Vec<f64>>,
}

impl RiskSums {
	fn new(k: usize) -> Self {
		RiskSums { s0: 0.0, s1: vec![0.0; k], s2: vec![vec![0.0; k]; k] }
	}

	/// One more person, with relative risk `r` and covariates `z`.
	fn add(&mut self, r: f64, z: &[f64], derivs: bool) {
		self.s0 += r;
		if !derivs {
			return;
		}
		for a in 0..self.s1.len() {
			self.s1[a] += r * z[a];
			for c in 0..=a {
				self.s2[a][c] += r * z[a] * z[c];
			}
		}
	}

	/// Add the share of `d` deaths to the information matrix `h`.
	fn information(&self, d: f64, h: &mut [Vec<f64>]) {
		let (s0, s1, s2) = (self.s0, &self.s1, &self.s2);
		for a in 0..s1.len() {
			for c in 0..=a {
				h[a][c] += d * (s2[a][c] / s0 - s1[a] * s1[c] / (s0 * s0));
			}
		}
	}
}

/// Copy the lower triangle of `h` to the upper.
fn symmetrize(h: &mut [Vec<f64>]) {
	let k = h.len();
	for a in 0..k {
		for c in a + 1..k {
			h[a][c] = h[c][a];
		}
	}
}

impl CoxData<'_> {
	fn wt(&self, i: usize) -> f64 {
		self.weights.map_or(1.0, |w| w[i])
	}

	fn st(&self, i: usize) -> usize {
		self.strata.map_or(0, |s| s[i])
	}

	fn zero(&self) -> Derivs {
		(0.0, vec![0.0; self.k], vec![vec![0.0; self.k]; self.k])
	}

	/// Time-dependent terms: covariates times g(t) at each event time.
	fn eval_tv(&self, b: &[f64], derivs: bool, gt: &[(f64, Vec<f64>)]) -> Derivs {
		let n = self.time.len();
		let mut acc = self.zero();
		for (t, gm) in gt {
			let mut ss: Vec<usize> = (0..n)
				.filter(|&i| self.event[i] && self.time[i] == *t)
				.map(|i| self.st(i))
				.collect();
			ss.sort_unstable();
			ss.dedup();
			for s in ss {
				self.tv_risk_set(b, derivs, (*t, gm), s, &mut acc);
			}
		}
		symmetrize(&mut acc.2);
		acc
	}

	/// The risk set of stratum `s` at event time `t`, covariates times `gm`.
	fn tv_risk_set(
		&self,
		b: &[f64],
		derivs: bool,
		(t, gm): (f64, &[f64]),
		s: usize,
		acc: &mut Derivs,
	) {
		let (ll, g, h) = acc;
		let n = self.time.len();
		let risk: Vec<usize> =
			(0..n).filter(|&i| self.st(i) == s && self.time[i] >= t).collect();
		let z: Vec<Vec<f64>> = risk
			.iter()
			.map(|&i| self.x[i].iter().zip(gm).map(|(a, c)| a * c).collect())
			.collect();
		let eta: Vec<f64> =
			z.iter().map(|zi| zi.iter().zip(b).map(|(a, c)| a * c).sum()).collect();
		let m = eta.iter().copied().fold(f64::MIN, f64::max);
		let mut sums = RiskSums::new(self.k);
		let mut d = 0.0;
		for (r_i, &i) in risk.iter().enumerate() {
			let r = self.wt(i) * (eta[r_i] - m).exp();
			sums.add(r, &z[r_i], derivs);
			if !(self.event[i] && self.time[i] == t) {
				continue;
			}
			d += self.wt(i);
			*ll += self.wt(i) * (eta[r_i] - m);
			if derivs {
				for a in 0..self.k {
					g[a] += self.wt(i) * z[r_i][a];
				}
			}
		}
		*ll -= d * sums.s0.ln();
		if derivs {
			for a in 0..self.k {
				g[a] -= d * sums.s1[a] / sums.s0;
			}
			sums.information(d, h);
		}
	}

	/// Proportional hazards: one pass down `order`, stratum by stratum.
	fn eval_ph(&self, b: &[f64], derivs: bool) -> Derivs {
		let n = self.time.len();
		let eta: Vec<f64> =
			(0..n).map(|i| self.x[i].iter().zip(b).map(|(a, c)| a * c).sum()).collect();
		let m = eta.iter().copied().fold(f64::MIN, f64::max);
		let mut acc = self.zero();
		let mut j = 0;
		while j < n {
			j = self.ph_stratum(&eta, m, derivs, j, &mut acc);
		}
		symmetrize(&mut acc.2);
		acc
	}

	/// The stratum starting at `order[j]`; returns where the next one starts.
	fn ph_stratum(
		&self,
		eta: &[f64],
		m: f64,
		derivs: bool,
		mut j: usize,
		acc: &mut Derivs,
	) -> usize {
		let (ll, g, h) = acc;
		let (n, order) = (self.time.len(), &self.order);
		let s = self.st(order[j]);
		let mut sums = RiskSums::new(self.k);
		while j < n && self.st(order[j]) == s {
			let t = self.time[order[j]];
			// everyone tied at t joins the risk set first
			let start = j;
			while j < n && self.st(order[j]) == s && self.time[order[j]] == t {
				let i = order[j];
				let r = self.wt(i) * (eta[i] - m).exp();
				sums.add(r, &self.x[i], derivs);
				j += 1;
			}
			let deaths: Vec<usize> = order[start..j]
				.iter()
				.copied()
				.filter(|&i| self.event[i])
				.collect();
			if deaths.is_empty() {
				continue;
			}
			let d: f64 = deaths.iter().map(|&i| self.wt(i)).sum();
			*ll += deaths.iter().map(|&i| self.wt(i) * (eta[i] - m)).sum::<f64>()
				- d * sums.s0.ln();
			if derivs {
				for a in 0..self.k {
					g[a] += deaths
						.iter()
						.map(|&i| self.wt(i) * self.x[i][a])
						.sum::<f64>() - d * sums.s1[a] / sums.s0;
				}
				sums.information(d, h);
			}
		}
		j
	}
}
