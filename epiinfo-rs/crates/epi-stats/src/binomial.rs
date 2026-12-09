//! Binomial probabilities: is the observed proportion unusual for the
//! expected percentage? (StatCalc "Binomial (proportion vs. standard)".)
//!
//! Replaces `binpdf` in `StatisticsRepository/Strat2X2.vb`. Each tail comes
//! from the regularized incomplete beta function, so small tails keep their
//! precision and large n does not overflow:
//! P(X ≥ k) = I_p(k, n − k + 1), P(X ≤ k) = I_{1−p}(n − k, k + 1).
//! The 95% interval is Clopper–Pearson (exact), as in Epi Info.

use crate::dist::{beta_inc, ln_choose};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BinomialResult {
    pub less: f64,
    pub less_equal: f64,
    pub equal: f64,
    pub greater_equal: f64,
    pub greater: f64,
    /// Two-tailed p: 2 × the smaller of P(≤ x) and P(≥ x), at most 1 (as Epi Info).
    pub p_two_tailed: f64,
    /// Clopper–Pearson 95% limits for the true proportion.
    pub ci_lower: f64,
    pub ci_upper: f64,
}

impl BinomialResult {
    /// The interval as numbers of cases out of n, rounded as Epi Info shows it.
    pub fn ci_counts(&self, n: u64) -> (u64, u64) {
        let r = |p: f64| (p * n as f64).round_ties_even() as u64;
        (r(self.ci_lower), r(self.ci_upper))
    }
}

/// P(X ≥ k) for X ~ Bin(n, p).
fn upper(n: u64, k: u64, p: f64) -> f64 {
    if k == 0 {
        1.0
    } else if k > n {
        0.0
    } else {
        beta_inc(k as f64, (n - k + 1) as f64, p)
    }
}

/// P(X ≤ k) for X ~ Bin(n, p).
fn lower(n: u64, k: u64, p: f64) -> f64 {
    if k >= n {
        1.0
    } else {
        beta_inc((n - k) as f64, (k + 1) as f64, 1.0 - p)
    }
}

/// Exact (Clopper–Pearson) limits for the proportion x / n:
/// P(X ≥ x | pL) = α/2 and P(X ≤ x | pU) = α/2.
pub fn clopper_pearson(n: u64, x: u64, confidence: f64) -> (f64, f64) {
    let a2 = (1.0 - confidence) / 2.0;
    let lo = if x == 0 { 0.0 } else { solve(|q| upper(n, x, q), a2) };
    let hi = if x == n { 1.0 } else { solve(|q| upper(n, x + 1, q), 1.0 - a2) };
    (lo, hi)
}

/// Solve f(p) = target for f increasing in p on (0, 1).
fn solve(f: impl Fn(f64) -> f64, target: f64) -> f64 {
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for _ in 0..200 {
        let mid = 0.5 * (lo + hi);
        if f(mid) < target {
            lo = mid;
        } else {
            hi = mid;
        }
        if hi - lo < 1e-15 {
            break;
        }
    }
    0.5 * (lo + hi)
}

/// `x` cases out of `n` observations, expected proportion `p` (0–1).
pub fn binomial(n: u64, x: u64, p: f64) -> BinomialResult {
    let (nf, xf) = (n as f64, x as f64);
    let equal = (ln_choose(nf, xf) + xf * p.ln() + (nf - xf) * (1.0 - p).ln()).exp();
    let greater_equal = upper(n, x, p);
    let greater = upper(n, x + 1, p);
    let less_equal = lower(n, x, p);
    let less = if x == 0 { 0.0 } else { lower(n, x - 1, p) };
    let p_two_tailed = (2.0 * less_equal.min(greater_equal)).min(1.0);

    let (ci_lower, ci_upper) = clopper_pearson(n, x, 0.95);

    BinomialResult {
        less,
        less_equal,
        equal,
        greater_equal,
        greater,
        p_two_tailed,
        ci_lower,
        ci_upper,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn epi_info_example() {
        // StatCalc's default: 8 of 16 when 23.5% is expected.
        let r = binomial(16, 8, 0.235);
        assert!((r.greater_equal - 0.01885768779720896).abs() < 1e-15);
        assert!((r.p_two_tailed - 0.037715375594417934).abs() < 1e-14);
        assert!((r.ci_lower - 0.24651011149057533).abs() < 1e-12);
        assert_eq!(r.ci_counts(16), (4, 12));
    }
}
