//! Optional checks for complete, unweighted samples. Indices are zero based.
use crate::{dist, studentized};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FTest {
	pub f: f64,
	pub df1: f64,
	pub df2: f64,
	pub p: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChiTest {
	pub chi2: f64,
	pub df: f64,
	pub p: f64,
}

/// Second minus first, as in TukeyHSD.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pair {
	pub first: usize,
	pub second: usize,
	pub diff: f64,
	pub lower: f64,
	pub upper: f64,
	pub p: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SignedRank {
	pub v: f64,
	pub p: f64,
	pub exact: bool,
	pub used: usize,
	pub zeros: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RobustTerm {
	pub name: String,
	pub coef: f64,
	pub se: f64,
	pub lower: f64,
	pub upper: f64,
	pub t: f64,
	pub p: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelChecks {
	pub breusch_pagan: Option<ChiTest>,
	pub cooks: Vec<f64>,
	pub leverage: Vec<f64>,
	/// rstandard in input order. Unit leverage is marked by NaN.
	pub standardized: Vec<f64>,
	pub robust: Option<Vec<RobustTerm>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gvif {
	pub term: usize,
	pub gvif: f64,
	pub df: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AdjustedMean {
	pub mean: f64,
	pub se: f64,
	pub lower: f64,
	pub upper: f64,
}

fn finite(x: &[f64]) -> bool {
	x.iter().all(|v| v.is_finite())
}

fn valid(confidence: f64) -> bool {
	confidence > 0. && confidence < 1.
}

fn average(x: &[f64]) -> f64 {
	x[0] + x.iter().map(|v| v - x[0]).sum::<f64>() / x.len() as f64
}

struct Sample {
	n: f64,
	mean: f64,
	ss: f64,
}

fn sample(x: &[f64]) -> Option<Sample> {
	if x.is_empty() || !finite(x) {
		return None;
	}
	let n = x.len() as f64;
	let mean = average(x);
	let ss = x.iter().map(|v| (v - mean).powi(2)).sum();
	finite(&[mean, ss]).then_some(Sample { n, mean, ss })
}

fn f_test(f: f64, df1: f64, df2: f64) -> Option<FTest> {
	if !finite(&[f, df1, df2]) || df1 <= 0. || df2 <= 0. {
		return None;
	}
	let p = dist::f_upper(f, df1, df2);
	p.is_finite().then_some(FTest { f, df1, df2, p })
}

/// car::leveneTest(center=median) applies ANOVA to absolute deviations.
pub fn levene(groups: &[Vec<f64>]) -> Option<FTest> {
	if groups.len() < 2 {
		return None;
	}
	let mut samples = Vec::new();
	for g in groups {
		if g.is_empty() || !finite(g) {
			return None;
		}
		let mut v = g.clone();
		v.sort_unstable_by(f64::total_cmp);
		let mid = v[(v.len() - 1) / 2].midpoint(v[v.len() / 2]);
		for x in &mut v {
			*x = (*x - mid).abs();
		}
		samples.push(sample(&v)?);
	}
	let n = samples.iter().map(|s| s.n).sum::<f64>();
	let mean = samples.iter().map(|s| s.mean * s.n).sum::<f64>() / n;
	let between = samples.iter().map(|s| s.n * (s.mean - mean).powi(2)).sum::<f64>();
	let within = samples.iter().map(|s| s.ss).sum::<f64>();
	let k = groups.len() as f64;
	f_test((between / (k - 1.)) / (within / (n - k)), k - 1., n - k)
}

fn summaries(groups: &[Vec<f64>]) -> Option<Vec<Sample>> {
	if groups.len() < 2 {
		return None;
	}
	groups.iter().map(|g| sample(g).filter(|s| s.n > 1.)).collect()
}

impl Sample {
	fn mean_var(&self) -> f64 {
		self.ss / (self.n - 1.) / self.n
	}
}

/// oneway.test(var.equal=FALSE), with inverse variance weights.
pub fn welch_anova(groups: &[Vec<f64>]) -> Option<FTest> {
	let samples = summaries(groups)?;
	let k = samples.len() as f64;
	let sum = samples.iter().map(|s| 1. / s.mean_var()).sum::<f64>();
	if !sum.is_finite() {
		return None;
	}
	let origin = samples[0].mean;
	let mean = samples.iter().map(|s| (s.mean - origin) / s.mean_var()).sum::<f64>() / sum;
	let mut ss = 0.;
	let mut correction = 0.;
	for s in samples {
		let weight = 1. / s.mean_var();
		ss += weight * ((s.mean - origin) - mean).powi(2);
		correction += (1. - weight / sum).powi(2) / (s.n - 1.);
	}
	correction /= k * k - 1.;
	let f = ss / (k - 1.) / (1. + 2. * (k - 2.) * correction);
	f_test(f, k - 1., 1. / (3. * correction))
}

fn pairs(k: usize) -> impl Iterator<Item = (usize, usize)> {
	(0..k).flat_map(move |i| (i + 1..k).map(move |j| (i, j)))
}

fn tukey(
	indices: (usize, usize),
	diff: f64,
	se: f64,
	k: usize,
	df: f64,
	critical: f64,
) -> Option<Pair> {
	let (first, second) = indices;
	let scale = se / std::f64::consts::SQRT_2;
	if scale <= 0. || !df.is_finite() {
		return None;
	}
	let p = studentized::sf(diff.abs() / scale, k as f64, df);
	let lower = diff - critical * scale;
	let upper = diff + critical * scale;
	finite(&[diff, lower, upper, p]).then_some(Pair { first, second, diff, lower, upper, p })
}

/// ptukey and qtukey use the full family size but a separate Welch df for each pair.
pub fn games_howell(groups: &[Vec<f64>], confidence: f64) -> Option<Vec<Pair>> {
	if !valid(confidence) {
		return None;
	}
	let s = summaries(groups)?;
	let mut out = Vec::new();
	for (i, j) in pairs(s.len()) {
		let a = s[i].mean_var();
		let b = s[j].mean_var();
		let denom = a.powi(2) / (s[i].n - 1.) + b.powi(2) / (s[j].n - 1.);
		let df = (a + b).powi(2) / denom;
		if !df.is_finite() || df < 2. {
			return None;
		}
		let q = studentized::quantile(confidence, s.len() as f64, df);
		let diff = s[j].mean - s[i].mean;
		out.push(tukey((i, j), diff, (a + b).sqrt(), s.len(), df, q)?);
	}
	Some(out)
}

/// effectsize::cohens_d with pooled SD, in the same direction as t.test.
pub fn cohens_d(first: &[f64], second: &[f64]) -> Option<f64> {
	let a = sample(first)?;
	let b = sample(second)?;
	if a.n < 2. || b.n < 2. || !(a.ss + b.ss).is_finite() {
		return None;
	}
	let d = (a.mean - b.mean) / ((a.ss + b.ss) / (a.n + b.n - 2.)).sqrt();
	d.is_finite().then_some(d)
}

/// cor.test(method="pearson") uses the Fisher z interval.
pub fn pearson_interval(r: f64, n: f64, confidence: f64) -> Option<(f64, f64)> {
	if !valid(confidence) || !n.is_finite() || n < 4. || !(-1.0..=1.0).contains(&r) {
		return None;
	}
	if r.abs() == 1. {
		return Some((r, r));
	}
	let half = -dist::normal_quantile((1. - confidence) / 2.) / (n - 3.).sqrt();
	if !half.is_finite() {
		return None;
	}
	Some(((r.atanh() - half).tanh(), (r.atanh() + half).tanh()))
}

// Count subsets of ranks with each possible sum. At most 49 ranks fit exactly in u64.
fn signed_exact(n: usize, v: usize) -> f64 {
	let total = n * (n + 1) / 2;
	let tail = v.min(total - v);
	let mut counts = vec![0u64; tail + 1];
	counts[0] = 1;
	for rank in 1..=n {
		for i in (rank..=tail).rev() {
			counts[i] += counts[i - rank];
		}
	}
	(2. * counts.iter().sum::<u64>() as f64 / (1u64 << n) as f64).min(1.)
}

/// wilcox.test with zeros removed before ranking. Group magnitudes within eight
/// relative roundoff units of the first in each tie (0.1+0.2 and 0.3, for example).
/// Only true zeros are dropped, so the rule also works for very small units.
pub fn signed_rank(differences: &[f64]) -> Option<SignedRank> {
	if !finite(differences) {
		return None;
	}
	let mut x: Vec<_> = differences.iter().copied().filter(|v| *v != 0.).collect();
	let used = x.len();
	if used == 0 {
		return None;
	}
	let zeros = differences.len() - used;
	x.sort_unstable_by(|a, b| a.abs().total_cmp(&b.abs()));
	let (mut i, mut v, mut ties) = (0, 0., 0.);
	while i < used {
		let a = x[i].abs();
		let mut j = i + 1;
		while j < used && x[j].abs() - a <= 8. * f64::EPSILON * a {
			j += 1;
		}
		let count = (j - i) as f64;
		ties += count.powi(3) - count;
		let positive = x[i..j].iter().filter(|&&z| z > 0.).count();
		v += positive as f64 * (i + j + 1) as f64 / 2.;
		i = j;
	}
	let exact = used < 50 && ties == 0. && zeros == 0;
	let p = if exact {
		signed_exact(used, v as usize)
	} else {
		let n = used as f64;
		let sd = ((n * (n + 1.) * (2. * n + 1.) - ties / 2.) / 24.).sqrt();
		let delta = v - n * (n + 1.) / 4.;
		let correction = if delta == 0. { 0. } else { delta.signum() * 0.5 };
		2. * dist::normal_sf(((delta - correction) / sd).abs())
	};
	p.is_finite().then_some(SignedRank { v, p, exact, used, zeros })
}

pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
	a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn norm(v: &[f64]) -> f64 {
	dot(v, v).sqrt()
}

fn subtract(a: &[f64], b: &[f64]) -> Vec<f64> {
	a.iter().zip(b).map(|(x, y)| x - y).collect()
}

// Modified Gram-Schmidt with a second pass to remove roundoff along earlier
// directions. Store Q and R by column. Reject numerically aliased columns.
pub(crate) fn orthogonalize(v: &mut [f64], q: &[Vec<f64>]) -> Option<Vec<f64>> {
	let initial = norm(v);
	let mut r = vec![0.; q.len()];
	for _ in 0..2 {
		for (j, u) in q.iter().enumerate() {
			let amount = dot(u, v);
			r[j] += amount;
			for (x, y) in v.iter_mut().zip(u) {
				*x -= amount * y;
			}
		}
	}
	let size = norm(v);
	if !size.is_finite() || size <= initial * 1e-10 {
		return None;
	}
	for x in v {
		*x /= size;
	}
	r.push(size);
	Some(r)
}

struct Design {
	origin: Vec<f64>,
	q: Vec<Vec<f64>>,
	r: Vec<Vec<f64>>,
}

impl Design {
	// Shift before the first projection to avoid subtracting fitted values
	// of nearly the same magnitude as a large offset. Column zero is constant.
	fn new(x: &[Vec<f64>]) -> Option<Self> {
		let origin = x.first()?.clone();
		let p = origin.len();
		if p == 0 || x.len() <= p + 1 || x.iter().any(|v| v.len() != p || !finite(v)) {
			return None;
		}
		let mut q = Vec::new();
		let mut r = Vec::new();
		for j in 0..=p {
			let mut v = if j == 0 {
				vec![1.; x.len()]
			} else {
				x.iter().map(|row| row[j - 1] - origin[j - 1]).collect()
			};
			r.push(orthogonalize(&mut v, &q)?);
			q.push(v);
		}
		Some(Self { origin, q, r })
	}

	// Solve R' w = contrast. The fitted contrast is w' Q' y, and the
	// covariance between any two contrasts is sigma squared times w1' w2.
	fn weights(&self, constant: f64, row: &[f64]) -> Option<Vec<f64>> {
		if row.len() != self.origin.len() {
			return None;
		}
		let mut w = vec![constant / self.r[0][0]];
		for (j, value) in row.iter().enumerate() {
			let col = &self.r[j + 1];
			let b = value - constant * self.origin[j];
			w.push((b - dot(&w, col)) / col[j + 1]);
		}
		finite(&w).then_some(w)
	}

	fn coefficient(&self, j: usize) -> Option<Vec<f64>> {
		let mut row = vec![0.; self.origin.len()];
		if j == row.len() {
			return self.weights(1., &row);
		}
		row[j] = 1.;
		self.weights(0., &row)
	}

	fn project(&self, v: &[f64]) -> Vec<f64> {
		self.q.iter().map(|u| dot(u, v)).collect()
	}

	fn at(&self, i: usize, weights: &[f64]) -> f64 {
		self.q.iter().zip(weights).map(|(u, w)| u[i] * w).sum()
	}
}

struct Fit {
	design: Design,
	response: Vec<f64>,
	residuals: Vec<f64>,
	df: f64,
	mse: f64,
	critical: f64,
}

impl Fit {
	fn new(y: &[f64], x: &[Vec<f64>], confidence: f64) -> Option<Self> {
		if !valid(confidence) || y.len() != x.len() || !finite(y) {
			return None;
		}
		let design = Design::new(x)?;
		let df = (y.len() - design.q.len()) as f64;
		let critical = dist::t_quantile_upper((1. - confidence) / 2., df);
		let centered: Vec<_> = y.iter().map(|v| v - y[0]).collect();
		let mut response = design.project(&centered);
		let residuals: Vec<_> = centered
			.iter()
			.enumerate()
			.map(|(i, v)| v - design.at(i, &response))
			.collect();
		let rss = dot(&residuals, &residuals);
		if rss <= 1e-28 * dot(&centered, &centered) || !finite(&[rss, critical]) {
			return None;
		}
		response[0] += y[0] * design.r[0][0];
		let mse = rss / df;
		if !finite(&response) || mse <= 0. {
			return None;
		}
		Some(Self { design, response, residuals, df, mse, critical })
	}

	// lmtest::bptest(studentize=TRUE) is n times the auxiliary R squared.
	// Reuse the nonconstant columns of Q instead of fitting the same design again.
	fn breusch_pagan(&self) -> Option<ChiTest> {
		let mut squares: Vec<_> = self.residuals.iter().map(|e| e * e).collect();
		let mean = average(&squares);
		for v in &mut squares {
			*v -= mean;
		}
		let total = dot(&squares, &squares);
		let n = squares.len() as f64;
		if total <= 1e-28 * n * mean * mean {
			return None;
		}
		let projection = self.design.project(&squares);
		let slopes = &projection[1..];
		let chi2 = n * dot(slopes, slopes) / total;
		let df = slopes.len() as f64;
		let p = dist::chi2_sf(chi2, df);
		finite(&[chi2, p]).then_some(ChiTest { chi2, df, p })
	}

	// sandwich::vcovHC(type="HC3"). Each coefficient's variance is a sum
	// of squared row contributions, using deleted residuals e_i/(1-h_i).
	fn robust(&self, names: &[String], deleted: &[f64]) -> Option<Vec<RobustTerm>> {
		let mut terms = Vec::new();
		for j in 0..self.design.q.len() {
			let w = self.design.coefficient(j)?;
			let coef = dot(&w, &self.response);
			let variance = deleted
				.iter()
				.enumerate()
				.map(|(i, e)| (self.design.at(i, &w) * e).powi(2))
				.sum::<f64>();
			let se = variance.sqrt();
			let lower = coef - self.critical * se;
			let upper = coef + self.critical * se;
			let t = coef / se;
			let p = dist::t_two_sided(t, self.df);
			if !finite(&[coef, se, lower, upper, t, p]) {
				return None;
			}
			let name = names.get(j).cloned().unwrap_or_else(|| "CONSTANT".into());
			terms.push(RobustTerm { name, coef, se, lower, upper, t, p });
		}
		Some(terms)
	}

	fn adjusted(&self, w: &[f64]) -> Option<AdjustedMean> {
		let mean = dot(w, &self.response);
		let se = self.mse.sqrt() * norm(w);
		let lower = mean - self.critical * se;
		let upper = mean + self.critical * se;
		finite(&[mean, se, lower, upper]).then_some(AdjustedMean { mean, se, lower, upper })
	}
}

/// Unit leverage prevents HC3 but leaves the other records' Cook distances defined.
pub fn model_checks(
	y: &[f64],
	x: &[Vec<f64>],
	names: &[String],
	confidence: f64,
) -> Option<ModelChecks> {
	let fit = Fit::new(y, x, confidence)?;
	let q = &fit.design.q;
	if names.len() + 1 != q.len() {
		return None;
	}
	let breusch_pagan = fit.breusch_pagan();
	let mut cooks = Vec::new();
	let mut deleted = Vec::new();
	let mut leverage = Vec::new();
	let mut standardized = Vec::new();
	for (i, e) in fit.residuals.iter().enumerate() {
		let h = q.iter().map(|col| col[i].powi(2)).sum::<f64>();
		if h > 1. - 10. * f64::EPSILON {
			leverage.push(1.);
			cooks.push(f64::NAN);
			standardized.push(f64::NAN);
			continue;
		}
		leverage.push(h);
		// rstandard uses the full model variance, unlike rstudent.
		let z = e / fit.mse.sqrt() / (1. - h).sqrt();
		standardized.push(z);
		let cook = z * z * h / (1. - h) / q.len() as f64;
		if !cook.is_finite() {
			return None;
		}
		cooks.push(cook);
		deleted.push(e / (1. - h));
	}
	let robust = (deleted.len() == y.len()).then(|| fit.robust(names, &deleted)).flatten();
	Some(ModelChecks { breusch_pagan, cooks, leverage, standardized, robust })
}

// Correlations are dot products of normalized coefficient weights. Compute
// log det of their Gram matrix via QR to avoid forming a nearly singular product.
fn log_det(rows: impl Iterator<Item = Vec<f64>>) -> Option<f64> {
	let mut q = Vec::new();
	let mut result = 0.;
	for mut row in rows {
		let r = orthogonalize(&mut row, &q)?;
		result += 2. * r.last()?.ln();
		q.push(row);
	}
	Some(result)
}

/// car::vif for a model with an intercept. Preserve term IDs, including gaps.
pub fn gvif(x: &[Vec<f64>], term_of: &[usize]) -> Option<Vec<Gvif>> {
	let design = Design::new(x)?;
	if term_of.len() != design.origin.len() {
		return None;
	}
	let rows = (0..term_of.len()).map(|j| design.coefficient(j)).collect::<Option<_>>()?;
	inflation(rows, term_of)
}

/// Rows of the inverse triangular factor give coefficient covariances by dot product.
pub(crate) fn inflation(mut rows: Vec<Vec<f64>>, term_of: &[usize]) -> Option<Vec<Gvif>> {
	let mut terms = term_of.to_vec();
	terms.sort_unstable();
	terms.dedup();
	if terms.len() < 2 || rows.len() != term_of.len() {
		return None;
	}
	for w in &mut rows {
		let size = norm(w);
		for v in w {
			*v /= size;
		}
	}
	let all = log_det(rows.iter().cloned())?;
	let mut result = Vec::new();
	for term in terms {
		let subset = |same: bool| {
			rows.iter()
				.zip(term_of)
				.filter(move |(_, id)| (**id == term) == same)
				.map(|(v, _)| v.clone())
		};
		let df = subset(true).count();
		let gvif = (log_det(subset(true))? + log_det(subset(false))? - all).exp();
		if !gvif.is_finite() {
			return None;
		}
		result.push(Gvif { term, gvif, df });
	}
	Some(result)
}

/// emmeans at caller-supplied reference rows. For pairs(adjust="tukey"),
/// use the variance of the contrast, including covariance between means.
pub fn adjusted_means(
	y: &[f64],
	x: &[Vec<f64>],
	rows: &[Vec<f64>],
	confidence: f64,
) -> Option<(Vec<AdjustedMean>, Vec<Pair>)> {
	let fit = Fit::new(y, x, confidence)?;
	let k = rows.len();
	if k < 2 || fit.df < 2. {
		return None;
	}
	let mut means = Vec::new();
	for row in rows {
		let w = fit.design.weights(1., row)?;
		means.push(fit.adjusted(&w)?);
	}
	let q = studentized::quantile(confidence, k as f64, fit.df);
	let mut comparisons = Vec::new();
	for (i, j) in pairs(k) {
		let w = fit.design.weights(0., &subtract(&rows[j], &rows[i]))?;
		let diff = dot(&w, &fit.response);
		let se = norm(&w) * fit.mse.sqrt();
		comparisons.push(tukey((i, j), diff, se, k, fit.df, q)?);
	}
	Some((means, comparisons))
}
