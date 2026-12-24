//! MEANS: descriptive statistics for a numeric variable, and tests comparing
//! groups.
//!
//! Replaces `Epi.Analysis.Statistics/Means.cs` and `cWorkingTable.GetStatistics`:
//! - percentiles as Epi Info computes them: position n·p; inside a run of
//!   equal values take that value, exactly on a boundary average it with the
//!   next value (= R's `quantile(type = 2)`, SAS definition 5);
//! - mode: the most frequent value (the smallest on a tie);
//! - one-way ANOVA, Bartlett's test for equal variances, Kruskal–Wallis with
//!   the tie correction (for two groups Epi Info calls it the
//!   Mann–Whitney/Wilcoxon test), and for two groups the pooled and Welch t-tests.
//!
//! Difference from Epi Info: its t-distribution takes whole-number degrees
//! of freedom only, so for the Welch test it interpolates the p-value between
//! the integers either side of the Satterthwaite df; here the t-distribution
//! is exact at the fractional df (as R's `t.test`).

use crate::dist::{chi2_sf, f_upper, t_quantile_upper, t_two_sided};
use crate::normality::{shapiro, Shapiro};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Descriptives {
	pub obs: f64,
	pub total: f64,
	pub mean: f64,
	pub variance: f64,
	pub std_dev: f64,
	pub std_err: f64,
	pub min: f64,
	pub p25: f64,
	pub median: f64,
	pub p75: f64,
	pub max: f64,
	pub mode: f64,
	pub mode_tied: bool,
	/// t-test of mean = 0 (Epi Info's "T Statistic", n − 1 df).
	pub t_zero: f64,
	pub t_zero_p: f64,
	/// Shapiro–Wilk normality W and p for 3–5000 non-constant values.
	pub shapiro: Option<Shapiro>,
}

/// Descriptive statistics of `values` (missing values already removed).
/// `None` for an empty list.
pub fn describe(values: &[f64]) -> Option<Descriptives> {
	let n = values.len();
	if n == 0 {
		return None;
	}
	let mut v = values.to_vec();
	v.sort_by(|a, b| a.total_cmp(b));
	let nf = n as f64;
	let total: f64 = v.iter().sum();
	let mean = total / nf;
	let variance = v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (nf - 1.0);
	let std_dev = variance.sqrt();
	let std_err = std_dev / nf.sqrt();
	let t_zero = mean / std_err;
	let (mode, mode_tied) = mode(&v);
	Some(Descriptives {
		obs: nf,
		total,
		mean,
		variance,
		std_dev,
		std_err,
		min: v[0],
		p25: percentile(&v, 0.25),
		median: percentile(&v, 0.5),
		p75: percentile(&v, 0.75),
		max: v[n - 1],
		mode,
		mode_tied,
		t_zero,
		t_zero_p: t_two_sided(t_zero, nf - 1.0),
		shapiro: shapiro(&v),
	})
}

/// Epi Info's percentile of sorted values (R type 2).
pub fn percentile(sorted: &[f64], p: f64) -> f64 {
	let n = sorted.len();
	let pos = n as f64 * p;
	let k = pos.floor() as usize;
	if (pos - pos.floor()).abs() < 1e-12 && k >= 1 && k < n {
		(sorted[k - 1] + sorted[k]) / 2.0
	} else {
		sorted[(pos.ceil() as usize).clamp(1, n) - 1]
	}
}

fn mode(sorted: &[f64]) -> (f64, bool) {
	let mut tied = false;
	let (mut best, mut best_n) = (sorted[0], 0);
	let mut i = 0;
	while i < sorted.len() {
		let j = sorted[i..].iter().take_while(|x| **x == sorted[i]).count();
		if j > best_n {
			best = sorted[i];
			best_n = j;
			tied = false;
		} else if j == best_n {
			tied = true;
		}
		i += j;
	}
	(best, tied)
}

/// A test statistic with degrees of freedom and p-value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Test {
	pub statistic: f64,
	pub df: f64,
	pub p: f64,
}

/// Paired mean difference `first - second`, its t interval and Cohen's dz.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paired {
	pub n: usize,
	pub mean: f64,
	pub std_dev: f64,
	pub lower: f64,
	pub upper: f64,
	pub t: f64,
	pub df: f64,
	pub p: f64,
	pub cohens_d: f64,
}

/// With differences d, CI = mean(d) ± t((1+confidence)/2, n−1) · sd(d)/√n;
/// Cohen's dz = mean(d)/sd(d). This is R's `t.test(paired = TRUE)` interval.
pub fn paired(first: &[f64], second: &[f64], confidence: f64) -> Option<Paired> {
	if first.len() != second.len() || first.len() < 2 {
		return None;
	}
	let d: Vec<f64> = first.iter().zip(second).map(|(a, b)| a - b).collect();
	let n = d.len();
	let nf = n as f64;
	let mean = d.iter().sum::<f64>() / nf;
	let variance = d.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / (nf - 1.0);
	let std_dev = variance.sqrt();
	let se = std_dev / nf.sqrt();
	let t = mean / se;
	let critical = t_quantile_upper((1.0 - confidence) / 2.0, nf - 1.0);
	Some(Paired {
		n,
		mean,
		std_dev,
		lower: mean - critical * se,
		upper: mean + critical * se,
		t,
		df: nf - 1.0,
		p: t_two_sided(t, nf - 1.0),
		cohens_d: mean / std_dev,
	})
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anova {
	pub ss_between: f64,
	pub df_between: f64,
	pub ms_between: f64,
	pub ss_within: f64,
	pub df_within: f64,
	pub ms_within: f64,
	pub f: f64,
	pub p: f64,
	/// SS_between / (SS_between + SS_within).
	pub eta_squared: f64,
}

/// A two-group t-test with the 95% interval for the difference in means.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TTest {
	pub diff: f64,
	pub lower: f64,
	pub upper: f64,
	pub t: f64,
	pub df: f64,
	pub p: f64,
}

/// One pairwise Tukey HSD comparison: `second` minus `first`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TukeyHsd {
	pub first: usize,
	pub second: usize,
	pub diff: f64,
	pub lower: f64,
	pub upper: f64,
	pub p: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GroupTests {
	pub anova: Anova,
	/// Bartlett's test for equal variances: NaN when a group has fewer than
	/// two values; infinite (p = 0) when some but not all groups have no
	/// spread, as R's `bartlett.test` (CDC's code silently resets its sums
	/// there).
	pub bartlett: Test,
	pub kruskal_wallis: Test,
	/// Only for exactly two groups: (pooled, Welch).
	pub t_tests: Option<(TTest, TTest)>,
	/// Simultaneous 95% intervals and adjusted p-values, as R's `TukeyHSD(aov())`.
	pub tukey_hsd: Option<Vec<TukeyHsd>>,
}

/// Tukey's pairwise differences; `None` when the spread within groups is zero
/// or cannot be estimated.
fn tukey_hsd(d: &[Descriptives], anova: Anova) -> Option<Vec<TukeyHsd>> {
	if anova.df_within < 2.0 || anova.ms_within <= 0.0 || !anova.ms_within.is_finite() {
		return None;
	}
	let groups = d.len() as f64;
	let critical = crate::studentized::quantile(0.95, groups, anova.df_within);
	let mut comparisons = Vec::new();
	for first in 0..d.len() {
		for second in first + 1..d.len() {
			let (a, b) = (d[first], d[second]);
			let diff = b.mean - a.mean;
			let se = (anova.ms_within * 0.5 * (1.0 / a.obs + 1.0 / b.obs)).sqrt();
			comparisons.push(TukeyHsd {
				first,
				second,
				diff,
				lower: diff - critical * se,
				upper: diff + critical * se,
				p: crate::studentized::sf(diff.abs() / se, groups, anova.df_within),
			});
		}
	}
	Some(comparisons)
}

/// Compare the means of two or more groups. `None` with fewer than two
/// non-empty groups.
pub fn compare(groups: &[Vec<f64>]) -> Option<GroupTests> {
	compare_groups(groups, true)
}

/// Compare groups without computing Tukey pairwise comparisons.
pub fn compare_without_post_hoc(groups: &[Vec<f64>]) -> Option<GroupTests> {
	compare_groups(groups, false)
}

/// The tests of [`compare`] over the groups that have values; `post_hoc` adds
/// the Tukey pairs, which take longest.
fn compare_groups(groups: &[Vec<f64>], post_hoc: bool) -> Option<GroupTests> {
	let groups: Vec<&Vec<f64>> = groups.iter().filter(|g| !g.is_empty()).collect();
	if groups.len() < 2 {
		return None;
	}
	let d: Vec<Descriptives> = groups.iter().map(|g| describe(g).expect("non-empty")).collect();
	let anova = one_way_anova(&d);
	Some(GroupTests {
		anova,
		bartlett: bartlett(&d, &anova),
		kruskal_wallis: kruskal_wallis(&groups, &d),
		t_tests: (d.len() == 2).then(|| (pooled_t(&d[0], &d[1]), welch_t(&d[0], &d[1]))),
		tukey_hsd: post_hoc.then(|| tukey_hsd(&d, anova)).flatten(),
	})
}

/// One-way analysis of variance from each group's count, mean and variance.
fn one_way_anova(d: &[Descriptives]) -> Anova {
	let n_total: f64 = d.iter().map(|x| x.obs).sum();
	let grand = d.iter().map(|x| x.total).sum::<f64>() / n_total;
	let ss_between: f64 = d.iter().map(|x| x.obs * (x.mean - grand).powi(2)).sum();
	let ss_within: f64 =
		d.iter().map(|x| if x.obs > 1.0 { (x.obs - 1.0) * x.variance } else { 0.0 }).sum();
	let (df_between, df_within) = (d.len() as f64 - 1.0, n_total - d.len() as f64);
	let (ms_between, ms_within) = (ss_between / df_between, ss_within / df_within);
	let f = ms_between / ms_within;
	Anova {
		ss_between,
		df_between,
		ms_between,
		ss_within,
		df_within,
		ms_within,
		f,
		p: f_upper(f, df_between, df_within),
		eta_squared: ss_between / (ss_between + ss_within),
	}
}

/// Bartlett's test for equal variances ([`GroupTests::bartlett`] says when it
/// is NaN or infinite).
fn bartlett(d: &[Descriptives], anova: &Anova) -> Test {
	let (df_b, df_w) = (anova.df_between, anova.df_within);
	let statistic = if d.iter().any(|x| x.obs < 2.0) {
		f64::NAN
	} else {
		let sum_inv: f64 = d.iter().map(|x| 1.0 / (x.obs - 1.0)).sum();
		let sum_log: f64 = d.iter().map(|x| (x.obs - 1.0) * x.variance.ln()).sum();
		let c = 1.0 + (sum_inv - 1.0 / df_w) / (3.0 * df_b);
		(df_w * anova.ms_within.ln() - sum_log) / c
	};
	Test { statistic, df: df_b, p: chi2_sf(statistic, df_b) }
}

/// Kruskal–Wallis test. Equal values share the middle of their ranks, and the
/// statistic is corrected for those ties.
fn kruskal_wallis(groups: &[&Vec<f64>], d: &[Descriptives]) -> Test {
	let mut all: Vec<(f64, usize)> = groups
		.iter()
		.enumerate()
		.flat_map(|(gi, g)| g.iter().map(move |&x| (x, gi)))
		.collect();
	all.sort_by(|a, b| a.0.total_cmp(&b.0));
	let mut rank_sum = vec![0.0; groups.len()];
	let mut ties = 0.0;
	let mut i = 0;
	while i < all.len() {
		let j = all[i..].iter().take_while(|x| x.0 == all[i].0).count();
		let mid = (i + 1 + i + j) as f64 / 2.0;
		for x in &all[i..i + j] {
			rank_sum[x.1] += mid;
		}
		let t = j as f64;
		ties += t * t * t - t;
		i += j;
	}
	let n: f64 = d.iter().map(|x| x.obs).sum();
	let h0: f64 = rank_sum.iter().zip(d).map(|(r, x)| r * r / x.obs).sum::<f64>() * 12.0
		/ (n * (n + 1.0))
		- 3.0 * (n + 1.0);
	let h = h0 / (1.0 - ties / (n.powi(3) - n));
	let df = groups.len() as f64 - 1.0;
	Test { statistic: h, df, p: chi2_sf(h, df) }
}

/// Student's t-test of two groups, taking their variances as equal.
fn pooled_t(a: &Descriptives, b: &Descriptives) -> TTest {
	let df = a.obs + b.obs - 2.0;
	let sp = (((a.obs - 1.0) * a.variance + (b.obs - 1.0) * b.variance) / df).sqrt();
	let se = sp * (1.0 / a.obs + 1.0 / b.obs).sqrt();
	t_test(a.mean - b.mean, se, df)
}

/// Welch's t-test of two groups: unequal variances, with the
/// Satterthwaite degrees of freedom.
fn welch_t(a: &Descriptives, b: &Descriptives) -> TTest {
	let (va, vb) = (a.variance / a.obs, b.variance / b.obs);
	let df = (va + vb).powi(2) / (va * va / (a.obs - 1.0) + vb * vb / (b.obs - 1.0));
	t_test(a.mean - b.mean, (va + vb).sqrt(), df)
}

/// A difference of means with its 95% limits and two-sided p-value.
fn t_test(diff: f64, se: f64, df: f64) -> TTest {
	let tq = t_quantile_upper(0.025, df);
	let t = diff / se;
	TTest { diff, lower: diff - tq * se, upper: diff + tq * se, t, df, p: t_two_sided(t, df) }
}
