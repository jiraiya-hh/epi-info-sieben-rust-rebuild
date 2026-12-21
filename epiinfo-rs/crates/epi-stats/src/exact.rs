//! Exact (conditional) statistics for one 2x2 table or several strata.
//!
//! Replaces `StatisticsRepository/EIExact.vb` (`Strat2x2`) and, for strata,
//! `ucestimaten` / `exactorln` / `exactorun` in `Strat2X2.vb`. CDC builds the
//! conditional distribution of the (summed) `a` cells as a polynomial in the
//! odds ratio and solves it with a root finder. Here the same distribution is
//! built in log space (the strata's non-central hypergeometric weights,
//! convolved) and solved by bisection on ln(OR), which always converges and
//! does not overflow.
//!
//! Table layout (as in Epi Info):
//! ```text
//!              Outcome+  Outcome-
//! Exposed+        a         b
//! Exposed-        c         d
//! ```

use crate::{cancel, dist::ln_choose};

/// Exact results. `f64::INFINITY` stands for an infinite estimate or limit
/// (CDC reports these as -1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExactResults {
	/// Conditional maximum likelihood estimate of the odds ratio.
	pub cmle: f64,
	pub fisher_lower: f64,
	pub fisher_upper: f64,
	pub midp_lower: f64,
	pub midp_upper: f64,
	/// One-tailed p-values, P(X <= a) and P(X >= a) under OR = 1.
	pub fisher_p_lower: f64,
	pub fisher_p_upper: f64,
	pub midp_p_lower: f64,
	pub midp_p_upper: f64,
	/// Two-tailed Fisher p: sum of probabilities no larger than the observed one.
	pub fisher_p_two_tailed: f64,
}

impl ExactResults {
	/// The one-tailed Fisher p Epi Info reports (the smaller tail).
	pub fn fisher_p_one_tailed(&self) -> f64 {
		self.fisher_p_lower.min(self.fisher_p_upper)
	}
	/// The one-tailed mid-p Epi Info reports (the smaller tail).
	pub fn midp_one_tailed(&self) -> f64 {
		self.midp_p_lower.min(self.midp_p_upper)
	}
}

/// Conditional distribution of the `a` cell (summed over strata) given all
/// margins.
struct Conditional {
	lo: i64,
	obs: i64,
	hi: i64,
	/// ln of the OR = 1 weights, index i <-> sum of a = lo + i.
	lw: Vec<f64>,
}

/// ln(e^x + e^y) without overflow.
fn log_add(x: f64, y: f64) -> f64 {
	if x == f64::NEG_INFINITY {
		return y;
	}
	if y == f64::NEG_INFINITY {
		return x;
	}
	let m = x.max(y);
	let delta = x.min(y) - m;
	// For these differences 1 + exp(delta) rounds to 1 in f64.
	if delta < -38.0 {
		m
	} else {
		m + (1.0 + delta.exp()).ln()
	}
}

fn convolve(left: &[f64], right: &[f64], stop_at: &impl Fn(usize) -> bool) -> Option<Vec<f64>> {
	let mut out = vec![f64::NEG_INFINITY; left.len() + right.len() - 1];
	for (i, x) in left.iter().enumerate() {
		for (j, y) in right.iter().enumerate() {
			if stop_at(j) {
				return None;
			}
			out[i + j] = log_add(out[i + j], x + y);
		}
	}
	Some(out)
}

impl Conditional {
	/// The distribution of Σa: each stratum's hypergeometric weights,
	/// convolved in log space.
	fn strata(
		tables: &[(i64, i64, i64, i64)],
		stop_at: impl Fn(usize) -> bool,
	) -> Option<Self> {
		let (mut lo, mut hi, mut obs) = (0, 0, 0);
		let mut lw = vec![0.0]; // the empty sum: Σa = 0 with weight 1
		for &(a, b, c, d) in tables {
			let n1 = (a + b) as f64; // exposed
			let n0 = (c + d) as f64; // unexposed
			let m1 = a + c; // cases
			let l = (m1 - (c + d)).max(0);
			let h = m1.min(a + b);
			let mut w = Vec::with_capacity((h - l + 1) as usize);
			for (i, x) in (l..=h).enumerate() {
				if stop_at(i) {
					return None;
				}
				w.push(ln_choose(n1, x as f64) + ln_choose(n0, (m1 - x) as f64));
			}
			lw = convolve(&lw, &w, &stop_at)?;
			lo += l;
			hi += h;
			obs += a;
		}
		Some(Self { lo, obs, hi, lw })
	}

	/// Normalised log-probabilities at ln(OR) = t.
	fn log_probs(&self, t: f64) -> Vec<f64> {
		let v: Vec<f64> =
			self.lw.iter()
				.enumerate()
				.map(|(i, w)| w + (self.lo + i as i64) as f64 * t)
				.collect();
		let m = v.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
		let s: f64 = v.iter().map(|x| (x - m).exp()).sum();
		let ln_total = m + s.ln();
		v.into_iter().map(|x| x - ln_total).collect()
	}

	fn idx(&self) -> usize {
		(self.obs - self.lo) as usize
	}

	/// (P(X < a), P(X = a), P(X > a)) at ln(OR) = t.
	fn tails(&self, t: f64) -> (f64, f64, f64) {
		let lp = self.log_probs(t);
		let k = self.idx();
		let below: f64 = lp[..k].iter().map(|x| x.exp()).sum();
		let at = lp[k].exp();
		let above: f64 = lp[k + 1..].iter().map(|x| x.exp()).sum();
		(below, at, above)
	}

	fn mean(&self, t: f64) -> f64 {
		self.log_probs(t)
			.iter()
			.enumerate()
			.map(|(i, lp)| (self.lo + i as i64) as f64 * lp.exp())
			.sum()
	}
}

/// Solve f(t) = target for an increasing function f of t = ln(OR); returns OR.
fn solve_increasing(f: impl Fn(f64) -> f64, target: f64) -> Option<f64> {
	let (mut lo, mut hi) = (-1.0, 1.0);
	let mut guard = 0;
	while !cancel::requested() && f(lo) > target && guard < 200 {
		lo *= 2.0;
		guard += 1;
	}
	guard = 0;
	while !cancel::requested() && f(hi) < target && guard < 200 {
		hi *= 2.0;
		guard += 1;
	}
	for _ in 0..200 {
		if cancel::requested() {
			return None;
		}
		let mid = 0.5 * (lo + hi);
		if f(mid) < target {
			lo = mid;
		} else {
			hi = mid;
		}
		if hi - lo < 1e-13 {
			break;
		}
	}
	Some((0.5 * (lo + hi)).exp())
}

/// Exact results for one 2x2 table, or `None` when the table carries no
/// information (an empty row or column, i.e. both a·d and b·c are 0) — the
/// case where Epi Info reports "All tables have zero marginals".
pub fn single_table(a: f64, b: f64, c: f64, d: f64, conf: f64) -> Option<ExactResults> {
	stratified(&[(a, b, c, d)], conf)
}

/// Exact results adjusted for strata (the conditional MLE of the common odds
/// ratio and its exact limits), or `None` if no stratum carries information.
/// Strata with an empty row or column contribute nothing and are harmless.
pub fn stratified(tables: &[(f64, f64, f64, f64)], conf: f64) -> Option<ExactResults> {
	let mut ints = Vec::with_capacity(tables.len());
	let mut informative = false;
	for &(a, b, c, d) in tables {
		if [a, b, c, d].iter().any(|x| *x < 0.0 || x.fract() != 0.0 || !x.is_finite()) {
			return None;
		}
		informative |= a * d != 0.0 || b * c != 0.0;
		ints.push((a as i64, b as i64, c as i64, d as i64));
	}
	if !informative {
		return None;
	}
	let dist = Conditional::strata(&ints, cancel::checkpoint)?;
	let a = dist.obs;
	let alpha2 = 0.5 * (1.0 - conf);

	// p-values under OR = 1
	let lp0 = dist.log_probs(0.0);
	let k = dist.idx();
	let p_obs = lp0[k].exp();
	let up: f64 = lp0[k..].iter().map(|x| x.exp()).sum();
	let fisher_p_upper = up;
	let fisher_p_lower = 1.0 - (up - p_obs);
	let midp_p_upper = up - 0.5 * p_obs;
	let midp_p_lower = 1.0 - midp_p_upper;
	let cut = lp0[k] + 1.000001f64.ln();
	let fisher_p_two_tailed: f64 = lp0.iter().filter(|x| **x <= cut).map(|x| x.exp()).sum();

	let at_min = dist.obs == dist.lo;
	let at_max = dist.obs == dist.hi;

	let cmle = if at_min {
		0.0
	} else if at_max {
		f64::INFINITY
	} else {
		solve_increasing(|t| dist.mean(t), a as f64)?
	};

	// Lower limits: P(X >= a) (Fisher) or P(X > a) + P(X = a)/2 (mid-p) = alpha/2.
	// Upper limits: P(X <= a) (Fisher) or P(X < a) + P(X = a)/2 (mid-p) = alpha/2.
	let fisher_lower = if at_min {
		0.0
	} else {
		solve_increasing(
			|t| {
				let (_, e, g) = dist.tails(t);
				e + g
			},
			alpha2,
		)?
	};
	let midp_lower = if at_min {
		0.0
	} else {
		solve_increasing(
			|t| {
				let (_, e, g) = dist.tails(t);
				g + 0.5 * e
			},
			alpha2,
		)?
	};
	let fisher_upper = if at_max {
		f64::INFINITY
	} else {
		solve_increasing(
			|t| {
				let (l, e, _) = dist.tails(t);
				-(l + e)
			},
			-alpha2,
		)?
	};
	let midp_upper = if at_max {
		f64::INFINITY
	} else {
		solve_increasing(
			|t| {
				let (l, e, _) = dist.tails(t);
				-(l + 0.5 * e)
			},
			-alpha2,
		)?
	};

	Some(ExactResults {
		cmle,
		fisher_lower,
		fisher_upper,
		midp_lower,
		midp_upper,
		fisher_p_lower,
		fisher_p_upper,
		midp_p_lower,
		midp_p_upper,
		fisher_p_two_tailed,
	})
}

#[cfg(test)]
mod cancellation_tests {
	use super::*;
	use std::cell::Cell;
	use std::sync::{
		atomic::{AtomicBool, Ordering::Relaxed},
		Arc,
	};

	#[test]
	fn convolution_checks_for_stop_within_a_block() {
		let flag = Arc::new(AtomicBool::new(false));
		let calls = Cell::new(0);
		// Both sets of weights and the first convolution take 6,003 checks.
		// Stop partway through the next convolution.
		let stop_after = 7_000;
		let result = cancel::with_stop(flag.clone(), || {
			Conditional::strata(&[(1000, 1000, 1000, 1000); 2], |i| {
				calls.set(calls.get() + 1);
				if calls.get() == stop_after {
					flag.store(true, Relaxed);
				}
				cancel::checkpoint(i)
			})
		});
		assert!(result.is_none());
		assert!((stop_after..stop_after + 1_024).contains(&calls.get()));
	}
}
