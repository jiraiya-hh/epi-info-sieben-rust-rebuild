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

impl Estimate {
	/// A ratio with limits worked out on the log scale from its standard
	/// error there.
	fn of_ratio(ratio: f64, z: f64, se: f64) -> Self {
		Self {
			value: Some(ratio),
			lower: Some((ratio.ln() - z * se).exp()),
			upper: Some((ratio.ln() + z * se).exp()),
		}
	}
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

	/// Every statistic of the table, exact ones included.
	pub fn analyze(&self, confidence: f64) -> TwoByTwoResults {
		self.analyze_with_exact(confidence, true)
	}

	/// As [`TwoByTwo::analyze`]; `exact: false` leaves out the exact
	/// statistics, which are slow for large counts.
	pub fn analyze_with_exact(&self, confidence: f64, exact: bool) -> TwoByTwoResults {
		let Self { a, b, c, d } = *self;
		let z = z_for_confidence(confidence);
		let [chi_uncorrected, chi_mantel_haenszel, chi_yates] = self.chi_squares();
		TwoByTwoResults {
			confidence,
			odds_ratio: self.odds_ratio(z),
			risk_ratio: self.risk_ratio(z),
			risk_difference: self.risk_difference(),
			chi_uncorrected,
			chi_mantel_haenszel,
			chi_yates,
			exact: exact.then(|| exact::single_table(a, b, c, d, confidence)).flatten(),
			lowest_expected: self.lowest_expected(),
			low_npq: self.low_npq(),
		}
	}

	/// The risk in the exposed and in the unexposed; NaN for an empty row.
	fn risks(&self) -> (f64, f64) {
		(self.a / (self.a + self.b), self.c / (self.c + self.d))
	}

	/// Cross-product odds ratio with Taylor-series (Woolf) limits.
	fn odds_ratio(&self, z: f64) -> Estimate {
		let Self { a, b, c, d } = *self;
		if b * c < 1e-8 {
			return Estimate::default();
		}
		let or = (a * d) / (b * c);
		if a * d < 1e-6 {
			return Estimate { value: Some(or), lower: None, upper: None };
		}
		Estimate::of_ratio(or, z, (1.0 / a + 1.0 / b + 1.0 / c + 1.0 / d).sqrt())
	}

	/// Risk ratio with Taylor-series limits. Undefined when the unexposed
	/// risk is 0 (CDC: `ru < 0.00001`) or NaN (empty unexposed row).
	fn risk_ratio(&self, z: f64) -> Estimate {
		let Self { a, b, c, d } = *self;
		let (re, ru) = self.risks();
		if ru.is_nan() || ru < 1e-5 {
			return Estimate::default();
		}
		let rr = re / ru;
		if re.is_nan() || re < 1e-5 {
			return Estimate { value: Some(rr), lower: None, upper: None };
		}
		Estimate::of_ratio(rr, z, (d / (c * (c + d)) + b / ((a + b) * a)).sqrt())
	}

	/// Risk difference in percent. Epi Info always uses 1.96 here, whatever
	/// the confidence level; kept for identical output.
	fn risk_difference(&self) -> Estimate {
		let (re, ru) = self.risks();
		let (n1, n0) = (self.a + self.b, self.c + self.d);
		let se = (re * (1.0 - re) / n1 + ru * (1.0 - ru) / n0).sqrt();
		Estimate {
			value: Some((re - ru) * 100.0),
			lower: Some((re - ru - 1.96 * se) * 100.0),
			upper: Some((re - ru + 1.96 * se) * 100.0),
		}
	}

	/// Uncorrected, Mantel-Haenszel and Yates chi-square (CDC's `TableBchi`).
	fn chi_squares(&self) -> [ChiSquare; 3] {
		let Self { a, b, c, d } = *self;
		let (n1, n0, m1, m0) = (a + b, c + d, a + c, b + d);
		let n = m1 + m0;
		let h3 = m1 * m0 * n1 * n0;
		let adbc = a * d - b * c;
		let phi = adbc / h3.sqrt();
		let pearson = n * phi * phi;
		let mh = (n - 1.0) / h3 * adbc * adbc;
		let yates = (n / h3) * (adbc.abs() - n * 0.5).max(0.0).powi(2);
		[pearson, mh, yates].map(|value| ChiSquare { value, p: chi2_sf(value, 1.0) })
	}

	/// Smallest of the four expected counts.
	fn lowest_expected(&self) -> f64 {
		let Self { a, b, c, d } = *self;
		let (n1, n0, m1, m0) = (a + b, c + d, a + c, b + d);
		let n = m1 + m0;
		[n1 * m1 / n, n1 * m0 / n, n0 * m1 / n, n0 * m0 / n]
			.into_iter()
			.fold(f64::INFINITY, f64::min)
	}

	/// Smaller n·p·q of the two rows. Written exactly as Epi Info does it:
	/// NaN when the exposed row is empty, the exposed row's value when the
	/// unexposed row is empty.
	fn low_npq(&self) -> f64 {
		let (re, ru) = self.risks();
		let npq1 = (self.a + self.b) * re * (1.0 - re);
		let npq0 = (self.c + self.d) * ru * (1.0 - ru);
		if npq0 < npq1 {
			npq0
		} else {
			npq1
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
