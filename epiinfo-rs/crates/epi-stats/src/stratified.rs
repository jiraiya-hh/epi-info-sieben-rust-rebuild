//! Stratified 2x2 tables (2 x 2 x N): crude and adjusted measures.
//!
//! Replaces the summary in `EpiDashboard/StatCalc/TwoByTwo.xaml.cs` and the
//! functions it calls in `StatisticsRepository/Strat2X2.vb`:
//! `ComputeOddsRatio` / `ZSElnOR` (Mantel–Haenszel odds ratio with
//! Robins–Greenland–Breslow limits), `ComputedRR` / `ZSElnRR` (Mantel–Haenszel
//! risk ratio, Greenland–Robins limits), `ComputeUnChisq` / `ComputeCorrChisq`
//! (Mantel–Haenszel summary chi-square) and `ucestimaten` / `exactorln` /
//! `exactorun` (exact conditional MLE and limits, see [`crate::exact`]).
//!
//! Each stratum is laid out as in [`crate::table2x2`]:
//! a = exposed cases, b = exposed non-cases, c = unexposed cases, d = unexposed non-cases.

use crate::dist::{chi2_sf, z_for_confidence};
use crate::exact::{self, ExactResults};
use crate::table2x2::{ChiSquare, Estimate, TwoByTwo, TwoByTwoResults};

#[derive(Debug, Clone, PartialEq)]
pub struct StratifiedResults {
	/// Each stratum analysed on its own.
	pub strata: Vec<TwoByTwoResults>,
	/// The strata added together, ignoring the stratification.
	pub crude: TwoByTwoResults,
	/// Mantel–Haenszel odds ratio, Robins–Greenland–Breslow limits.
	pub mh_odds_ratio: Estimate,
	/// Mantel–Haenszel risk ratio, Greenland–Robins limits.
	pub mh_risk_ratio: Estimate,
	/// Mantel–Haenszel summary chi-square, uncorrected and corrected.
	pub mh_chi: ChiSquare,
	pub mh_chi_corrected: ChiSquare,
	/// Exact conditional MLE of the common odds ratio with exact limits.
	pub exact: Option<ExactResults>,
	pub exact_skipped: bool,
	/// Tests that the strata share one odds ratio / risk ratio (Analysis
	/// TABLES shows these; df = number of strata − 1).
	pub homogeneity: Homogeneity,
}

/// A chi-square test with its degrees of freedom.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChiSquareDf {
	pub value: f64,
	pub df: f64,
	pub p: f64,
}

impl ChiSquareDf {
	fn new(value: f64, df: f64) -> Self {
		ChiSquareDf { value, df, p: chi2_sf(value, df) }
	}
}

/// Replaces `Single2x2.bdtOR`, `bdOR` and `bdRR` (Epi.Statistics).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Homogeneity {
	/// Breslow–Day test with Tarone's correction, around the MH odds ratio
	/// (Epi Info's "bdtOR").
	pub breslow_day: ChiSquareDf,
	/// The same without Tarone's correction (what epiR's `bOR.homog` reports).
	pub breslow_day_uncorrected: ChiSquareDf,
	/// Woolf's test on the log odds ratios (CDC calls it "bdOR"); undefined
	/// (NaN) when a stratum has a zero cell.
	pub woolf_odds_ratio: ChiSquareDf,
	/// The same on the log risk ratios ("bdRR").
	pub woolf_risk_ratio: ChiSquareDf,
}

/// Analyse strata at the given confidence level (Epi Info uses 0.95; as for
/// single tables, 95% uses z = 1.96 exactly).
pub fn analyze(strata: &[TwoByTwo], confidence: f64) -> StratifiedResults {
	analyze_with(strata, confidence, true, true)
}

/// The text report shows asymptotic statistics for the marginal tables.
pub fn analyze_for_report(
	strata: &[TwoByTwo],
	confidence: f64,
	force_exact: bool,
) -> StratifiedResults {
	let adjusted_exact = force_exact || within_exact_budget(strata);
	analyze_with(strata, confidence, false, adjusted_exact)
}

fn within_exact_budget(strata: &[TwoByTwo]) -> bool {
	// The convolution combines every pair of support points at each step.
	// 50,000 rows fit even with balanced margins and many informative strata.
	const MAX_PAIRS: u128 = 320_000_000;
	let (mut support, mut work) = (1u128, 0u128);
	for &TwoByTwo { a, b, c, d } in strata {
		let width = (a + b).min(c + d).min(a + c).min(b + d) as u128;
		work = work.saturating_add(support.saturating_mul(width.saturating_add(1)));
		if work > MAX_PAIRS {
			return false;
		}
		support += width;
	}
	true
}

/// Mantel-Haenszel summary over the strata. The exact statistics are slow, so
/// each kind is worked out only when asked for.
fn analyze_with(
	strata: &[TwoByTwo],
	confidence: f64,
	marginal_exact: bool,
	adjusted_exact: bool,
) -> StratifiedResults {
	let z = z_for_confidence(confidence);
	let (mut r_num, mut s_den) = (0.0, 0.0); // Σ ad/n, Σ bc/n
	let (mut p_r, mut ps_qr, mut q_s) = (0.0, 0.0, 0.0); // RGB variance parts
	let (mut rr_num, mut rr_den, mut rr_var) = (0.0, 0.0, 0.0);
	let (mut u, mut v) = (0.0, 0.0); // Σ (ad − bc)/n, Σ var
	for t in strata {
		let (a, b, c, d) = (t.a, t.b, t.c, t.d);
		let n = a + b + c + d;
		if n == 0.0 {
			continue;
		}
		let (n1, n0, m1, m0) = (a + b, c + d, a + c, b + d);
		let (r, s) = (a * d / n, b * c / n);
		let (p, q) = ((a + d) / n, (b + c) / n);
		r_num += r;
		s_den += s;
		p_r += p * r;
		ps_qr += p * s + q * r;
		q_s += q * s;
		rr_num += a * n0 / n;
		rr_den += c * n1 / n;
		rr_var += (m1 * n1 * n0 - a * c * n) / (n * n);
		u += (a * d - b * c) / n;
		if n > 1.0 {
			v += n1 * n0 * m1 * m0 / ((n - 1.0) * n * n);
		}
	}

	let limits = |est: f64, se: f64| -> Estimate {
		if !(est.is_finite() && est > 0.0 && se.is_finite()) {
			return Estimate {
				value: Some(est).filter(|e| !e.is_nan()),
				lower: None,
				upper: None,
			};
		}
		Estimate {
			value: Some(est),
			lower: Some(est * (-z * se).exp()),
			upper: Some(est * (z * se).exp()),
		}
	};
	let mh_or = r_num / s_den;
	let se_or = (p_r / (2.0 * r_num * r_num)
		+ ps_qr / (2.0 * r_num * s_den)
		+ q_s / (2.0 * s_den * s_den))
		.sqrt();
	let mh_rr = rr_num / rr_den;
	let se_rr = (rr_var / (rr_num * rr_den)).sqrt();

	let chi = u * u / v;
	// Continuity correction only when |u| >= 0.5, as R's mantelhaen.test.
	// CDC always uses (|u| − 0.5)², which for |u| < 0.5 makes the "corrected"
	// statistic larger than the uncorrected one.
	let chi_c = if u.abs() >= 0.5 { (u.abs() - 0.5).powi(2) / v } else { chi };

	let tables: Vec<(f64, f64, f64, f64)> =
		strata.iter().map(|t| (t.a, t.b, t.c, t.d)).collect();
	let sum = strata.iter().fold(TwoByTwo::new(0.0, 0.0, 0.0, 0.0), |acc, t| {
		TwoByTwo::new(acc.a + t.a, acc.b + t.b, acc.c + t.c, acc.d + t.d)
	});

	StratifiedResults {
		strata: strata
			.iter()
			.map(|t| t.analyze_with_exact(confidence, marginal_exact))
			.collect(),
		crude: sum.analyze_with_exact(confidence, marginal_exact),
		mh_odds_ratio: limits(mh_or, se_or),
		mh_risk_ratio: limits(mh_rr, se_rr),
		mh_chi: ChiSquare { value: chi, p: chi2_sf(chi, 1.0) },
		mh_chi_corrected: ChiSquare { value: chi_c, p: chi2_sf(chi_c, 1.0) },
		exact: adjusted_exact.then(|| exact::stratified(&tables, confidence)).flatten(),
		exact_skipped: !adjusted_exact,
		homogeneity: homogeneity(strata, mh_or),
	}
}

/// Breslow–Day (Tarone-corrected) and Woolf homogeneity tests.
pub fn homogeneity(strata: &[TwoByTwo], mh_or: f64) -> Homogeneity {
	let df = strata.len() as f64 - 1.0;
	// Breslow–Day: for each stratum the a cell expected if every stratum had
	// the MH odds ratio, from (1 − OR)A² + (N0 − t + OR(N1 + t))A − OR·N1·t = 0
	// with N1 = cases, N0 = non-cases, t = exposed.
	let (mut bd, mut sum_a, mut sum_e, mut sum_v) = (0.0, 0.0, 0.0, 0.0);
	for s in strata {
		let (n1, n0, t) = (s.a + s.c, s.b + s.d, s.a + s.b);
		let lo = (t - n0).max(0.0);
		let hi = t.min(n1);
		let (qa, qb, qc) = (1.0 - mh_or, n0 - t + mh_or * (n1 + t), -mh_or * n1 * t);
		let e = if qa.abs() < 1e-12 {
			-qc / qb
		} else {
			let disc = (qb * qb - 4.0 * qa * qc).max(0.0).sqrt();
			let r1 = (-qb + disc) / (2.0 * qa);
			let r2 = (-qb - disc) / (2.0 * qa);
			if r1 >= lo - 1e-9 && r1 <= hi + 1e-9 {
				r1
			} else {
				r2
			}
		};
		let v = 1.0 / (1.0 / e + 1.0 / (n1 - e) + 1.0 / (t - e) + 1.0 / (n0 - t + e));
		bd += (s.a - e).powi(2) / v;
		sum_a += s.a;
		sum_e += e;
		sum_v += v;
	}
	let bd_uncorrected = bd;
	bd -= (sum_a - sum_e).powi(2) / sum_v; // Tarone's correction

	// Woolf: inverse-variance weighted spread of the log ratios.
	let woolf = |ratio_and_weight: &dyn Fn(&TwoByTwo) -> (f64, f64)| -> f64 {
		let rw: Vec<(f64, f64)> = strata.iter().map(ratio_and_weight).collect();
		let pooled = rw.iter().map(|(r, w)| w * r.ln()).sum::<f64>()
			/ rw.iter().map(|(_, w)| w).sum::<f64>();
		rw.iter().map(|(r, w)| w * (r.ln() - pooled).powi(2)).sum()
	};
	let w_or = woolf(&|s| {
		((s.a * s.d) / (s.b * s.c), 1.0 / (1.0 / s.a + 1.0 / s.b + 1.0 / s.c + 1.0 / s.d))
	});
	let w_rr = woolf(&|s| {
		let rr = (s.a / (s.a + s.b)) / (s.c / (s.c + s.d));
		(rr, 1.0 / (s.b / (s.a * (s.a + s.b)) + s.d / (s.c * (s.c + s.d))))
	});
	let finite = |x: f64| if x.is_finite() { x } else { f64::NAN };
	Homogeneity {
		breslow_day: ChiSquareDf::new(bd, df),
		breslow_day_uncorrected: ChiSquareDf::new(bd_uncorrected, df),
		woolf_odds_ratio: ChiSquareDf::new(finite(w_or), df),
		woolf_risk_ratio: ChiSquareDf::new(finite(w_rr), df),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn adjusted_exact_budget_counts_convolution_pairs() {
		let balanced = |cell| vec![TwoByTwo::new(cell, cell, cell, cell); 12];
		assert!(within_exact_budget(&balanced(1_041.0)));
		assert!(!within_exact_budget(&balanced(8_333.0)));
		let large = analyze_for_report(&balanced(8_333.0), 0.95, false);
		assert!(large.exact_skipped);
		assert_eq!(large.mh_odds_ratio.value, Some(1.0));
		let small = balanced(2.0);
		assert_eq!(
			analyze_for_report(&small, 0.95, true).exact,
			analyze(&small, 0.95).exact
		);
	}
}
