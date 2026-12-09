//! Poisson probabilities: is the observed number of events unusual for the
//! number expected? (StatCalc "Poisson (rare event vs. standard)".)
//!
//! Replaces `poipdf` in `StatisticsRepository/Strat2X2.vb`. CDC sums
//! λʲe^(−λ)/j! term by term and gets the upper tails as 1 − (lower tail),
//! which loses digits for small upper tails and overflows past j = 170. Here
//! each tail comes from the incomplete gamma function:
//! P(X ≤ x) = Q(x + 1, λ) and P(X ≥ x) = P(x, λ).

use crate::dist::{gamma_p, gamma_q};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoissonTails {
	pub less: f64,
	pub less_equal: f64,
	pub equal: f64,
	pub greater_equal: f64,
	pub greater: f64,
}

/// Probabilities for `observed` events when `expected` (λ > 0) are expected.
pub fn poisson_tails(observed: u64, expected: f64) -> PoissonTails {
	let x = observed as f64;
	let lambda = expected;
	let equal = (x * lambda.ln() - lambda - libm::lgamma(x + 1.0)).exp();
	let less_equal = gamma_q(x + 1.0, lambda);
	let greater = gamma_p(x + 1.0, lambda);
	let (less, greater_equal) =
		if observed == 0 { (0.0, 1.0) } else { (gamma_q(x, lambda), gamma_p(x, lambda)) };
	PoissonTails { less, less_equal, equal, greater_equal, greater }
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn epi_info_example() {
		// StatCalc's default: 6 observed, 1.16 expected.
		let t = poisson_tails(6, 1.16);
		assert!((t.greater_equal - 0.0012657910432641091).abs() < 1e-16);
		assert!((t.equal - 0.0010608008032722373).abs() < 1e-16);
	}
}
