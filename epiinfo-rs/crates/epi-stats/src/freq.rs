//! Confidence limits for the percentages in a frequency table (Analysis FREQ).
//!
//! Replaces `GetConfLimit` in `Epi.Analysis.Statistics/Frequency.cs`, which
//! calls `cFreq.ExactCI` / `cFreq.WILSON` in `StatisticsRepository/freq.vb`:
//! exact (Clopper–Pearson) limits when the total is below 300, Wilson score
//! limits (z = 1.96) from 300 on.
//!
//! Difference from Epi Info: when one value accounts for every record and the
//! total is 300 or more, CDC prints 100% with limits 1 to 1; Rust gives the
//! Wilson interval (lower < 1, upper 1). CDC's ExactCI also returns an upper
//! limit of 0 for x = n (FREQ overwrites it with 1); here it is 1 directly.

use crate::binomial::clopper_pearson;

/// Totals at or above this use Wilson limits, as Epi Info.
pub const WILSON_FROM: u64 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitMethod {
	Exact,
	Wilson,
}

/// 95% limits for `count` of `total`, by Epi Info's rule.
pub fn freq_limits(count: u64, total: u64) -> (f64, f64, LimitMethod) {
	if total < WILSON_FROM {
		let (lo, hi) = clopper_pearson(total, count, 0.95);
		(lo, hi, LimitMethod::Exact)
	} else {
		let (lo, hi) = wilson(count as f64, total as f64, 1.96);
		(lo, hi, LimitMethod::Wilson)
	}
}

/// Wilson score interval for a / n.
pub fn wilson(a: f64, n: f64, z: f64) -> (f64, f64) {
	let p = a / n;
	let z2 = z * z;
	let centre = p + z2 / (2.0 * n);
	let half = z * ((p * (1.0 - p) + z2 / (4.0 * n)) / n).sqrt();
	let scale = 1.0 / (1.0 + z2 / n);
	(((centre - half) * scale).max(0.0), ((centre + half) * scale).min(1.0))
}
