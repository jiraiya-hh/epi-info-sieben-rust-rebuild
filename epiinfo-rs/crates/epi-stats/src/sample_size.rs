//! Sample size calculations.
//!
//! Replaces `EpiDashboard/StatCalc/PopulationSurvey.xaml.cs`
//! (`CalculateSampleSizes`). Uses the exact normal quantile where CDC uses a
//! bisection on an approximation; see `tests/popsurvey.rs` for the effect.

use crate::dist::normal_quantile;

/// The confidence levels StatCalc lists for a population survey.
pub const SURVEY_CONFIDENCE_LEVELS: [f64; 7] = [0.80, 0.90, 0.95, 0.97, 0.99, 0.999, 0.9999];

/// Inputs for a population survey or descriptive study, as in StatCalc.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PopulationSurvey {
	/// Size of the population the sample is drawn from.
	pub population: f64,
	/// Expected frequency of the outcome, in percent (0–100).
	pub expected_percent: f64,
	/// Acceptable margin of error ("confidence limits"), in percentage points.
	pub margin_percent: f64,
	/// Design effect (1.0 for simple random sampling; ~2 for cluster surveys).
	pub design_effect: f64,
	/// Number of clusters (1 for no clustering).
	pub clusters: u32,
}

/// Sample size at one confidence level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurveySize {
	pub confidence: f64,
	/// People needed in each cluster.
	pub per_cluster: u64,
	/// People needed in total (`per_cluster × clusters`).
	pub total: u64,
}

impl PopulationSurvey {
	/// Why the inputs can't be used, if they can't.
	pub fn validate(&self) -> Result<(), &'static str> {
		if self.population.is_nan() || self.population < 1.0 {
			return Err("Population size must be at least 1.");
		}
		if !(self.expected_percent > 0.0 && self.expected_percent < 100.0) {
			return Err("Expected frequency must be between 0 and 100%.");
		}
		if !(self.margin_percent > 0.0 && self.margin_percent < 100.0) {
			return Err("Margin of error must be between 0 and 100%.");
		}
		if self.design_effect.is_nan() || self.design_effect <= 0.0 {
			return Err("Design effect must be greater than 0.");
		}
		if self.clusters == 0 {
			return Err("Number of clusters must be at least 1.");
		}
		Ok(())
	}

	/// Sample size for one two-sided confidence level.
	///
	/// n0 = z² · p(100 − p) / d², corrected for a finite population
	/// (n = n0 / (1 + n0 / N)), rounded, then multiplied by the design effect
	/// and divided across clusters (rounded up).
	pub fn size_at(&self, confidence: f64) -> SurveySize {
		let z = normal_quantile(0.5 + confidence / 2.0);
		let p = self.expected_percent;
		let d = self.margin_percent.abs();
		let n0 = z * z * p * (100.0 - p) / (d * d);
		let n = n0 / (1.0 + n0 / self.population);
		// Epi Info rounds with C#'s Math.Round, which sends halves to even.
		let simple = n.round_ties_even();
		let per_cluster =
			(self.design_effect * simple / self.clusters as f64).ceil() as u64;
		SurveySize { confidence, per_cluster, total: per_cluster * self.clusters as u64 }
	}

	/// Sample sizes at all of StatCalc's confidence levels.
	pub fn sizes(&self) -> Vec<SurveySize> {
		SURVEY_CONFIDENCE_LEVELS.iter().map(|&c| self.size_at(c)).collect()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn epi_info_default() {
		// StatCalc's defaults: N = 999999, p = 50%, d = 5%, DEFF 1, 1 cluster.
		let s = PopulationSurvey {
			population: 999_999.0,
			expected_percent: 50.0,
			margin_percent: 5.0,
			design_effect: 1.0,
			clusters: 1,
		};
		let got: Vec<u64> = s.sizes().iter().map(|x| x.per_cluster).collect();
		// Epi Info shows 1512 at 99.99% because its z is approximate (see tests/popsurvey.rs).
		assert_eq!(got, vec![164, 270, 384, 471, 663, 1082, 1511]);
	}

	/// Unmatched case-control uses the same code as cohort, with p1 = % of
	/// cases exposed and p2 = % of controls exposed. Expected values are CDC's.
	#[test]
	fn unmatched_case_control_examples() {
		let size = |p2: f64, or: f64| {
			TwoProportions {
				confidence: 0.95,
				power: 0.80,
				ratio: 1.0,
				p1: p1_from_odds_ratio(p2, or),
				p2,
			}
			.sizes()
		};
		// The example left in CDC's source (UnmatchedCaseControl(0.05, 80, 1, 0.4, 10, ...)).
		let s = size(0.40, 10.0);
		assert_eq!((s.kelsey.n1, s.fleiss.n1, s.fleiss_cc.n1), (17, 16, 20));
		// 30% of controls exposed, OR 2.
		let s = size(0.30, 2.0);
		assert_eq!((s.kelsey.n1, s.fleiss.n1, s.fleiss_cc.n1), (142, 141, 153));
		assert_eq!(s.fleiss_cc.total, 306);
	}
}

/// Sample size to compare two proportions: a cohort or cross-sectional
/// study (exposed vs unexposed) or an unmatched case-control study (cases vs
/// controls, comparing the proportion exposed).
///
/// Replaces `Calculate` in `EpiDashboard/StatCalc/Cohort.xaml.cs` and
/// `UnmatchedCaseControl.xaml.cs`, which share the same formulas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TwoProportions {
	/// Two-sided confidence level, e.g. 0.95.
	pub confidence: f64,
	/// Power, e.g. 0.80.
	pub power: f64,
	/// Size of group 2 relative to group 1 (unexposed : exposed, or
	/// controls : cases).
	pub ratio: f64,
	/// Proportion in group 1 (outcome among exposed, or exposure among cases).
	pub p1: f64,
	/// Proportion in group 2 (outcome among unexposed, or exposure among controls).
	pub p2: f64,
}

/// Sizes for one method. `n1` is group 1 (exposed / cases), `n2` group 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupSizes {
	pub n1: u64,
	pub n2: u64,
	pub total: u64,
}

/// StatCalc's three answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TwoProportionSizes {
	pub kelsey: GroupSizes,
	pub fleiss: GroupSizes,
	/// Fleiss with continuity correction (the most conservative).
	pub fleiss_cc: GroupSizes,
}

impl TwoProportions {
	pub fn validate(&self) -> Result<(), &'static str> {
		if !(self.confidence > 0.0 && self.confidence < 1.0) {
			return Err("Confidence level must be between 0 and 100%.");
		}
		if !(self.power > 0.0 && self.power < 1.0) {
			return Err("Power must be between 0 and 100%.");
		}
		if self.ratio.is_nan() || self.ratio <= 0.0 {
			return Err("Ratio must be greater than 0.");
		}
		if !(self.p1 > 0.0 && self.p1 < 1.0 && self.p2 > 0.0 && self.p2 < 1.0) {
			return Err("Percentages must be between 0 and 100%.");
		}
		if self.p1 == self.p2 {
			return Err("The two percentages are equal, so there is no difference to detect.");
		}
		Ok(())
	}

	pub fn sizes(&self) -> TwoProportionSizes {
		let za = normal_quantile(0.5 + self.confidence / 2.0);
		let zb = normal_quantile(self.power);
		let (r, p1, p2) = (self.ratio, self.p1, self.p2);
		let pbar = (p1 + r * p2) / (1.0 + r);
		let qbar = 1.0 - pbar;
		let diff = (p1 - p2).abs();

		// Kelsey et al. (1996)
		let kelsey = (za + zb).powi(2) * pbar * qbar * (r + 1.0) / (diff * diff * r);
		// Fleiss (1981)
		let fleiss = (za * ((r + 1.0) * pbar * qbar).sqrt()
			+ zb * (r * p1 * (1.0 - p1) + p2 * (1.0 - p2)).sqrt())
		.powi(2) / (r * diff * diff);
		// Fleiss with continuity correction
		let fleiss_cc = fleiss
			* (1.0 + (1.0 + 2.0 * (r + 1.0) / (fleiss * r * diff)).sqrt()).powi(2)
			/ 4.0;

		let groups = |n: f64| {
			let n1 = n.ceil() as u64;
			let n2 = (n * r).ceil() as u64;
			GroupSizes { n1, n2, total: n1 + n2 }
		};
		TwoProportionSizes {
			kelsey: groups(kelsey),
			fleiss: groups(fleiss),
			fleiss_cc: groups(fleiss_cc),
		}
	}
}

/// p1 from p2 and an odds ratio.
pub fn p1_from_odds_ratio(p2: f64, odds_ratio: f64) -> f64 {
	p2 * odds_ratio / (1.0 + p2 * (odds_ratio - 1.0))
}

/// p1 from p2 and a risk ratio.
pub fn p1_from_risk_ratio(p2: f64, risk_ratio: f64) -> f64 {
	p2 * risk_ratio
}

/// Odds ratio for p1 vs p2.
pub fn odds_ratio(p1: f64, p2: f64) -> f64 {
	(p1 * (1.0 - p2)) / (p2 * (1.0 - p1))
}
