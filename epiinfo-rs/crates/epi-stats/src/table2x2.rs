//! Single 2x2 table analysis: odds ratio, risk ratio, risk difference,
//! chi-square tests and exact statistics.
//!
//! Replaces `StatisticsRepository/Table.vb` (`cTable.SigTable` and
//! `TableBchi`), used by StatCalc "Tables (2 x 2 x n)" and by the Analysis
//! `TABLES` command.
//!
//! ```text
//!              Outcome+  Outcome-
//! Exposed+        a         b
//! Exposed-        c         d
//! ```

use crate::dist::{chi2_sf, z_for_confidence};
use crate::exact::{self, ExactResults};

/// A point estimate with its confidence interval. Any part may be undefined.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Estimate {
	pub value: Option<f64>,
	pub lower: Option<f64>,
	pub upper: Option<f64>,
}

/// A chi-square statistic and its two-tailed p-value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChiSquare {
	pub value: f64,
	pub p: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TwoByTwo {
	pub a: f64,
	pub b: f64,
	pub c: f64,
	pub d: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TwoByTwoResults {
	pub confidence: f64,
	/// Cross-product odds ratio with Taylor-series limits.
	pub odds_ratio: Estimate,
	/// Risk ratio with Taylor-series limits.
	pub risk_ratio: Estimate,
	/// Risk difference in percent with Taylor-series limits.
	pub risk_difference: Estimate,
	pub chi_uncorrected: ChiSquare,
	pub chi_mantel_haenszel: ChiSquare,
	pub chi_yates: ChiSquare,
	/// Exact statistics; `None` for a table with an empty row or column.
	pub exact: Option<ExactResults>,
	/// Smallest expected cell count (Epi Info warns when it is below 5).
	pub lowest_expected: f64,
	/// Smaller of n·p·q for the two exposure rows.
	pub low_npq: f64,
}

impl TwoByTwo {
	pub fn new(a: f64, b: f64, c: f64, d: f64) -> Self {
		Self { a, b, c, d }
	}

	pub fn analyze(&self, confidence: f64) -> TwoByTwoResults {
		self.analyze_with_exact(confidence, true)
	}

	pub fn analyze_with_exact(&self, confidence: f64, exact: bool) -> TwoByTwoResults {
		let Self { a, b, c, d } = *self;
		let z = z_for_confidence(confidence);
		let n1 = a + b;
		let n0 = c + d;
		let m1 = a + c;
		let m0 = b + d;
		let n = m1 + m0;
		let re = a / n1;
		let ru = c / n0;

		// Odds ratio (cross product), Taylor-series (Woolf) limits.
		let odds_ratio = if b * c < 1e-8 {
			Estimate::default()
		} else {
			let or = (a * d) / (b * c);
			if a * d < 1e-6 {
				Estimate { value: Some(or), lower: None, upper: None }
			} else {
				let se = (1.0 / a + 1.0 / b + 1.0 / c + 1.0 / d).sqrt();
				Estimate {
					value: Some(or),
					lower: Some((or.ln() - z * se).exp()),
					upper: Some((or.ln() + z * se).exp()),
				}
			}
		};

		// Risk ratio, Taylor-series limits. Undefined when the unexposed
		// risk is 0 (CDC: `ru < 0.00001`) or NaN (empty unexposed row).
		let risk_ratio = if ru.is_nan() || ru < 1e-5 {
			Estimate::default()
		} else {
			let rr = re / ru;
			if re.is_nan() || re < 1e-5 {
				Estimate { value: Some(rr), lower: None, upper: None }
			} else {
				let se = (d / (c * n0) + b / (n1 * a)).sqrt();
				Estimate {
					value: Some(rr),
					lower: Some((rr.ln() - z * se).exp()),
					upper: Some((rr.ln() + z * se).exp()),
				}
			}
		};

		// Risk difference (%). Epi Info always uses 1.96 here, whatever the
		// confidence level; kept for identical output.
		let rd_se = (re * (1.0 - re) / n1 + ru * (1.0 - ru) / n0).sqrt();
		let risk_difference = Estimate {
			value: Some((re - ru) * 100.0),
			lower: Some((re - ru - 1.96 * rd_se) * 100.0),
			upper: Some((re - ru + 1.96 * rd_se) * 100.0),
		};

		// Chi-square tests (TableBchi).
		let h3 = m1 * m0 * n1 * n0;
		let adbc = a * d - b * c;
		let phi = adbc / h3.sqrt();
		let pearson = n * phi * phi;
		let yates = (n / h3) * (adbc.abs() - n * 0.5).max(0.0).powi(2);
		let mh = (n - 1.0) / h3 * adbc * adbc;
		let chi = |v: f64| ChiSquare { value: v, p: chi2_sf(v, 1.0) };

		let expected = [n1 * m1 / n, n1 * m0 / n, n0 * m1 / n, n0 * m0 / n];
		let lowest_expected = expected.iter().cloned().fold(f64::INFINITY, f64::min);
		// Written exactly as Epi Info does it: NaN when the exposed row is
		// empty, the exposed row's value when the unexposed row is empty.
		let (npq1, npq0) = (n1 * re * (1.0 - re), n0 * ru * (1.0 - ru));
		let low_npq = if npq0 < npq1 { npq0 } else { npq1 };

		TwoByTwoResults {
			confidence,
			odds_ratio,
			risk_ratio,
			risk_difference,
			chi_uncorrected: chi(pearson),
			chi_mantel_haenszel: chi(mh),
			chi_yates: chi(yates),
			exact: exact.then(|| exact::single_table(a, b, c, d, confidence)).flatten(),
			lowest_expected,
			low_npq,
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn statcalc_example() {
		let r = TwoByTwo::new(46.0, 29.0, 17.0, 33.0).analyze(0.95);
		let or = r.odds_ratio.value.unwrap();
		assert!((or - 3.079107505070994).abs() < 1e-12);
		let e = r.exact.unwrap();
		assert!((e.cmle - 3.0502321910513417).abs() < 1e-7);
		assert!((e.fisher_p_two_tailed - 0.0034913937770612675).abs() < 1e-12);
	}
}
