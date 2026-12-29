//! CHECKS=ON for MEANS, TTEST and REGRESS: what each method assumes, tested
//! and plotted, and what to use when an assumption looks wrong.
//!
//! The statistics are `epi_stats::checks`. Nothing here decides for the
//! reader: the numbers are shown beside the plot, without a verdict.

use crate::means::{grouped, MeansError, PairedMeans};
use crate::model::{design_full, is_categorical, level_names, Design, ModelError, TermSpec};
use crate::regress::{outcome_values, qq_plot, reduced_fit, RegressResult};
use epi_data::Dataset;
use epi_stats::checks::{self, AdjustedMean, FTest, ModelChecks, Pair, SignedRank};
use epi_stats::linear::{linear, partial_f, PartialF};
use epi_stats::normality::{shapiro, Shapiro};

/// How many of the most influential records are named.
pub(crate) const INFLUENTIAL: usize = 3;

/// The assumptions of an ANOVA or a two-sample t-test.
pub struct GroupChecks {
	pub groups: Vec<String>,
	pub levene: Option<FTest>,
	/// Shapiro–Wilk of each value minus its group's mean.
	pub normality: Option<Shapiro>,
	pub welch: Option<FTest>,
	/// Games–Howell pairs, for three groups or more.
	pub pairs: Option<Vec<Pair>>,
	/// The spread of each group, and the residuals against a normal curve.
	pub plots: Vec<epi_graph::Chart>,
}

/// CHECKS=ON for `MEANS variable by`.
pub fn group_checks(data: &Dataset, variable: &str, by: &str) -> Result<GroupChecks, MeansError> {
	let g = grouped(data, variable, Some(by))?;
	let (groups, values): (Vec<String>, Vec<Vec<f64>>) = g.groups.into_iter().unzip();
	let residuals: Vec<f64> = values
		.iter()
		.flat_map(|v| {
			let mean = v.iter().sum::<f64>() / v.len() as f64;
			v.iter().map(move |x| x - mean)
		})
		.collect();
	let df = residuals.len().saturating_sub(values.len());
	let sigma = (residuals.iter().map(|r| r * r).sum::<f64>() / df.max(1) as f64).sqrt();
	let title = format!("Normal Q–Q plot of residuals: {} by {by}", g.variable);
	let mut plots = Vec::new();
	if let Ok(boxes) = crate::graph::box_plot(data, variable, Some(by)) {
		plots.push(boxes.chart);
	}
	plots.push(qq_plot(&title, "Standardized residual", &residuals, sigma));
	Ok(GroupChecks {
		levene: checks::levene(&values),
		normality: shapiro(&residuals),
		welch: checks::welch_anova(&values),
		pairs: (values.len() > 2).then(|| checks::games_howell(&values, 0.95)).flatten(),
		plots,
		groups,
	})
}

/// The assumption of a paired t-test: differences near a normal curve.
pub struct PairChecks {
	pub normality: Option<Shapiro>,
	pub signed_rank: Option<SignedRank>,
	pub plot: epi_graph::Chart,
}

/// CHECKS=ON for TTEST.
pub fn pair_checks(paired: &PairedMeans) -> PairChecks {
	let d = &paired.differences;
	let mean = paired.result.mean;
	let centred: Vec<f64> = d.iter().map(|x| x - mean).collect();
	let title =
		format!("Normal Q–Q plot of differences: {} minus {}", paired.first, paired.second);
	PairChecks {
		normality: shapiro(d),
		signed_rank: checks::signed_rank(d),
		plot: qq_plot(&title, "Standardized difference", &centred, paired.result.std_dev),
	}
}

/// One term of the model: its F-test given the others, and its share.
pub struct TermCheck {
	pub name: String,
	pub test: PartialF,
	/// SS / (SS + residual SS).
	pub partial_eta: f64,
	/// GVIF^(1/(2 df)): 1 when the other terms say nothing about this one.
	pub inflation: Option<f64>,
}

/// Whether one number acts alike in every group.
pub struct SlopeCheck {
	pub group: String,
	pub number: String,
	/// `None`: the model with this product could not be fitted.
	pub test: Option<PartialF>,
	pub residual_df: f64,
}

/// The groups' means with the other terms held at their averages.
pub struct Adjusted {
	pub variable: String,
	pub levels: Vec<String>,
	pub means: Vec<AdjustedMean>,
	pub pairs: Vec<Pair>,
}

/// The assumptions of a linear regression.
pub struct RegressChecks {
	pub normality: Option<Shapiro>,
	pub model: Option<ModelChecks>,
	pub unit_leverage: Vec<usize>,
	/// (record number in the data, Cook's distance), the largest first.
	pub influential: Vec<(usize, f64)>,
	pub terms: Vec<TermCheck>,
	pub slopes: Vec<SlopeCheck>,
	pub adjusted: Vec<Adjusted>,
	pub plots: Vec<epi_graph::Chart>,
}

/// CHECKS=ON for REGRESS, for a model with its constant and no weights.
pub fn regress_checks(
	data: &Dataset,
	outcome: &str,
	terms: &[TermSpec],
	result: &RegressResult,
	confidence: f64,
) -> Result<RegressChecks, ModelError> {
	let d = design_full(data, outcome, terms, &[], true)?;
	let y = outcome_values(&d)?;
	let model = checks::model_checks(&y, &d.x, &d.names, confidence);
	let mut influential: Vec<(usize, f64)> = model
		.iter()
		.flat_map(|m| d.rows.iter().zip(&m.cooks).map(|(row, cook)| (row + 1, *cook)))
		.filter(|(_, cook)| cook.is_finite())
		.collect();
	influential.sort_by(|a, b| b.1.total_cmp(&a.1));
	influential.truncate(INFLUENTIAL);
	let unit_leverage = model
		.iter()
		.flat_map(|m| d.rows.iter().zip(&m.leverage))
		.filter_map(|(row, &h)| (h == 1.).then_some(row + 1))
		.collect();
	let context = Model { data, terms, d: &d, y: &y, result };
	let plots = match &model {
		Some(m) => crate::residual_plots::six_plots(result, m, &d.rows),
		None => result
			.residual_plots()
			.into_iter()
			.filter(
				|p| !matches!(&p.kind, epi_graph::Kind::Scatter {points, ..} if points.is_empty()),
			)
			.collect(),
	};
	Ok(RegressChecks {
		plots,
		normality: shapiro(&result.residuals),
		model,
		unit_leverage,
		influential,
		terms: context.terms()?,
		slopes: context.slopes(outcome)?,
		adjusted: context.adjusted_means(confidence)?,
	})
}

/// A fitted model and the columns it was made from.
struct Model<'a> {
	data: &'a Dataset,
	terms: &'a [TermSpec],
	d: &'a Design<'a>,
	y: &'a [f64],
	result: &'a RegressResult,
}

impl Model<'_> {
	fn has_products(&self) -> bool {
		self.terms.iter().any(|t| t.vars.len() > 1)
	}

	/// The variable of a term that is one variable alone, as the data names it.
	fn single(&self, term: &TermSpec) -> Option<(&epi_data::Column, bool)> {
		let [var] = &term.vars[..] else { return None };
		let column = self.data.column(&var.name)?;
		let discrete = var.grouped(self.terms);
		Some((column, is_categorical(column, &self.d.rows, discrete)))
	}

	/// Each term tested given the others. In a model with products a main
	/// effect has no test of its own, so the table is left out there.
	fn terms(&self) -> Result<Vec<TermCheck>, ModelError> {
		if self.has_products() {
			return Ok(Vec::new());
		}
		let inflation = checks::gvif(&self.d.x, &self.d.term_of).unwrap_or_default();
		let mut out = Vec::new();
		for (index, term) in self.terms.iter().enumerate() {
			let Some((column, _)) = self.single(term) else { continue };
			let reduced = reduced_fit(index, self.d, self.y, None, true)?;
			let test = partial_f(&reduced, &self.result.fit);
			out.push(TermCheck {
				name: column.name.clone(),
				partial_eta: test.ss / (test.ss + self.result.fit.residual_ss),
				test,
				inflation: inflation
					.iter()
					.find(|g| g.term == index)
					.map(|g| g.gvif.powf(0.5 / g.df as f64)),
			});
		}
		Ok(out)
	}

	/// Add each product of a group and a number that the model does not hold
	/// yet, and test it: R's `anova(m, update(m, . ~ . + group:number))`.
	fn slopes(&self, outcome: &str) -> Result<Vec<SlopeCheck>, ModelError> {
		let mut out = Vec::new();
		for group in self.terms {
			let Some((g, true)) = self.single(group) else { continue };
			for number in self.terms {
				let Some((n, false)) = self.single(number) else { continue };
				if self.holds_product(&g.name, &n.name) {
					continue;
				}
				let vars = vec![group.vars[0].clone(), number.vars[0].clone()];
				let mut terms = self.terms.to_vec();
				terms.push(TermSpec { vars });
				let full = design_full(self.data, outcome, &terms, &[], true)?;
				let fit = linear(self.y, &full.x, &full.names, 0.95).ok();
				out.push(SlopeCheck {
					group: g.name.clone(),
					number: n.name.clone(),
					residual_df: fit
						.as_ref()
						.map_or(f64::NAN, |f| f.residual_df),
					test: fit.map(|f| partial_f(&self.result.fit, &f)),
				});
			}
		}
		Ok(out)
	}

	fn holds_product(&self, a: &str, b: &str) -> bool {
		let holds = |t: &TermSpec, name: &str| {
			t.vars.iter().any(|v| v.name.eq_ignore_ascii_case(name))
		};
		self.terms.iter().any(|t| holds(t, a) && holds(t, b))
	}

	/// Means of each grouping variable with numbers at their average and the
	/// values of other groups counted equally, as R's `emmeans(m, "group")`.
	/// With products in the model one mean per group would mislead: none.
	fn adjusted_means(&self, confidence: f64) -> Result<Vec<Adjusted>, ModelError> {
		if self.has_products() || self.terms.len() < 2 {
			return Ok(Vec::new());
		}
		let average = self.average_record();
		let mut out = Vec::new();
		for (index, term) in self.terms.iter().enumerate() {
			let Some((column, true)) = self.single(term) else { continue };
			let own: Vec<usize> = self.columns_of(index);
			let rows: Vec<Vec<f64>> = (0..=own.len())
				.map(|level| {
					let mut row = average.clone();
					for (k, &j) in own.iter().enumerate() {
						// level 0 is the reference: all its columns are 0
						row[j] = f64::from(k + 1 == level);
					}
					row
				})
				.collect();
			let found = checks::adjusted_means(self.y, &self.d.x, &rows, confidence);
			let Some((means, pairs)) = found else { continue };
			let reference = crate::model::reference(self.terms, &column.name)?;
			let levels = level_names(column, &self.d.rows, reference)?;
			out.push(Adjusted { variable: column.name.clone(), levels, means, pairs });
		}
		Ok(out)
	}

	/// The columns of the model that belong to one term.
	fn columns_of(&self, term: usize) -> Vec<usize> {
		(0..self.d.term_of.len()).filter(|&j| self.d.term_of[j] == term).collect()
	}

	/// One model row: numbers at their mean, each group's values equally often.
	fn average_record(&self) -> Vec<f64> {
		let n = self.d.x.len() as f64;
		let mut row: Vec<f64> = (0..self.d.names.len())
			.map(|j| self.d.x.iter().map(|r| r[j]).sum::<f64>() / n)
			.collect();
		for (index, term) in self.terms.iter().enumerate() {
			if let Some((_, true)) = self.single(term) {
				let own = self.columns_of(index);
				for &j in &own {
					row[j] = 1.0 / (own.len() + 1) as f64;
				}
			}
		}
		row
	}
}
