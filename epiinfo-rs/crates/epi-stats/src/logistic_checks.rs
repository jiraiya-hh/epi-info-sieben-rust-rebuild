//! Diagnostics for an ordinary binomial logit, following R's glm.fit.
use crate::checks::{dot, inflation, orthogonalize, ChiTest, Gvif};
use crate::normality::quantile7;

pub struct Checks {
	pub events: usize,
	pub coefficients: usize,
	pub per_coefficient: f64,
	pub separated: bool,
	pub separator: Option<usize>,
	pub extreme: bool,
	pub converged: bool,
	pub fitted: Vec<f64>,
	pub leverage: Vec<f64>,
	pub cooks: Vec<f64>,
	pub inflation: Option<Vec<Gvif>>,
	/// Column and test of adding its square to the original model.
	pub curvature: Vec<(usize, Option<ChiTest>)>,
	pub calibration: Option<ChiTest>,
	pub auc: f64,
	/// Mean probability and mean response residual in each occupied group.
	pub bins: Vec<(f64, f64)>,
}

struct Fit {
	prob: Vec<f64>,
	deviance: f64,
	converged: bool,
	q: Vec<Vec<f64>>,
	r: Vec<Vec<f64>>,
}

fn deviance(y: &[f64], prob: &[f64]) -> f64 {
	y.iter().zip(prob).map(|(&v, &p)| -2. * if v == 1. { p.ln() } else { (-p).ln_1p() }).sum()
}

// R bounds the inverse logit and its derivative outside [-30, 30].
fn link(eta: f64) -> (f64, f64) {
	if eta.abs() > 30. {
		return (if eta > 0. { 1. - f64::EPSILON } else { f64::EPSILON }, f64::EPSILON);
	}
	let e = eta.exp();
	(e / (1. + e), e / (1. + e).powi(2))
}

// Keep the last working QR, before updating the probabilities. This is the
// matrix used by hatvalues and vcov, even when the iterations stop early.
fn fit(y: &[f64], columns: &[Vec<f64>]) -> Option<Fit> {
	let mut eta: Vec<_> = y.iter().map(|v| (2. * v - 1.) * 3_f64.ln()).collect();
	let mut old = -2. * y.len() as f64 * 0.75_f64.ln();
	for iteration in 1..=25 {
		if crate::cancel::requested() {
			return None;
		}
		let mut w = Vec::with_capacity(y.len());
		let mut z = Vec::with_capacity(y.len());
		for (&v, &e) in y.iter().zip(&eta) {
			let (p, slope) = link(e);
			let root = slope / (p * (1. - p)).sqrt();
			w.push(root);
			z.push(root * (e + (v - p) / slope));
		}
		let mut q = Vec::new();
		let mut r = Vec::new();
		for col in columns {
			let mut v: Vec<_> = col.iter().zip(&w).map(|(x, a)| x * a).collect();
			r.push(orthogonalize(&mut v, &q)?);
			q.push(v);
		}
		let mut b: Vec<_> = q.iter().map(|u| dot(u, &z)).collect();
		for j in (0..b.len()).rev() {
			b[j] /= r[j][j];
			let coefficient = b[j];
			for (a, &x) in b[..j].iter_mut().zip(&r[j]) {
				*a -= x * coefficient;
			}
		}
		for (i, e) in eta.iter_mut().enumerate() {
			*e = columns.iter().zip(&b).map(|(x, b)| x[i] * b).sum();
		}
		let prob: Vec<_> = eta.iter().map(|e| link(*e).0).collect();
		let deviance = deviance(y, &prob);
		let converged = (deviance - old).abs() / (0.1 + deviance.abs()) < 1e-8;
		if converged || iteration == 25 {
			return Some(Fit { prob, deviance, converged, q, r });
		}
		old = deviance;
	}
	None
}

impl Fit {
	fn influence(&self, y: &[f64]) -> (Vec<f64>, Vec<f64>) {
		let rank = self.q.len() as f64;
		y.iter().zip(&self.prob)
			.enumerate()
			.map(|(i, (&v, &p))| {
				let h = self.q.iter().map(|u| u[i].powi(2)).sum::<f64>();
				if h > 1. - 10. * f64::EPSILON {
					return (1., f64::NAN);
				}
				let pearson = (v - p) / (p * (1. - p)).sqrt();
				(h, (pearson / (1. - h)).powi(2) * h / rank)
			})
			.unzip()
	}

	fn vif(&self, terms: &[usize], start: usize) -> Option<Vec<Gvif>> {
		let mut rows = Vec::new();
		for j in start..self.r.len() {
			let mut row = vec![0.; j];
			for (i, col) in self.r.iter().enumerate().skip(j) {
				let value = (f64::from(i == j) - dot(&row, col)) / col[i];
				row.push(value);
			}
			rows.push(row);
		}
		inflation(rows, terms)
	}
}

fn test(chi2: f64, df: f64) -> ChiTest {
	ChiTest { chi2, df, p: crate::dist::chi2_sf(chi2.max(0.), df) }
}

fn curve(y: &[f64], cols: &mut Vec<Vec<f64>>, j: usize, dev: f64) -> Option<ChiTest> {
	cols.push(cols[j].iter().map(|x| x * x).collect());
	let full = fit(y, cols);
	cols.pop();
	let chi2 = dev - full?.deviance;
	// car::residCurvTest.glm subtracts the lower tail from one.
	let mut t = test(chi2, 1.);
	t.p = 1. - (1. - t.p);
	Some(t)
}

/// The same quantile groups serve the Hosmer–Lemeshow test and residual plot.
fn calibration(y: &[f64], p: &[f64]) -> (Option<ChiTest>, Vec<(f64, f64)>) {
	let mut sorted = p.to_vec();
	sorted.sort_by(f64::total_cmp);
	let mut breaks: Vec<_> = (0..=10).map(|i| quantile7(&sorted, i as f64 * 0.1)).collect();
	breaks.dedup();
	let g = breaks.len() - 1;
	let mut groups = vec![(0., 0., 0.); g.max(1)];
	for (&v, &prob) in y.iter().zip(p) {
		let j = breaks[1..].partition_point(|&cut| cut < prob);
		let (n, obs, expected) = &mut groups[j];
		*n += 1.;
		*obs += v;
		*expected += prob;
	}
	let mut bins = Vec::new();
	let mut chi2 = 0.;
	for (n, obs, expected) in groups {
		if n == 0. {
			continue;
		}
		bins.push((expected / n, (obs - expected) / n));
		chi2 += (obs - expected).powi(2) * (1. / expected + 1. / (n - expected));
	}
	let hl = (g > 2 && chi2.is_finite()).then(|| test(chi2, g as f64 - 2.));
	(hl, bins)
}

/// pROC chooses the direction by comparing the two medians. Ties get half credit.
fn auc(y: &[f64], p: &[f64], events: usize) -> f64 {
	let ranks = crate::linear::ranks(p, &vec![1.; p.len()]);
	let mut values = [Vec::new(), Vec::new()];
	let mut sum = 0.;
	for (i, &v) in y.iter().enumerate() {
		values[v as usize].push(p[i]);
		sum += v * ranks[i];
	}
	let med = values.map(|mut group| {
		group.sort_by(f64::total_cmp);
		quantile7(&group, 0.5)
	});
	let n = events as f64;
	let area = (sum - n * (n + 1.) / 2.) / (n * (y.len() - events) as f64);
	if med[0] <= med[1] {
		area
	} else {
		1. - area
	}
}

fn splits(y: &[f64], x: &[f64]) -> bool {
	let mut min = [f64::INFINITY; 2];
	let mut max = [f64::NEG_INFINITY; 2];
	for (&v, &a) in y.iter().zip(x) {
		let i = v as usize;
		min[i] = min[i].min(a);
		max[i] = max[i].max(a);
	}
	max[0] < min[1] || max[1] < min[0]
}

/// Complete binary responses and the model columns without the intercept.
/// 'numbers' indexes continuous main effects, excluding indicators and products.
pub fn checks(
	y: &[f64],
	x: &[Vec<f64>],
	term_of: &[usize],
	numbers: &[usize],
	intercept: bool,
) -> Option<Checks> {
	let k = term_of.len();
	let events = y.iter().filter(|&&v| v == 1.).count();
	if k == 0
		|| x.len() != y.len()
		|| x.iter().any(|r| r.len() != k)
		|| events == 0 || events == y.len()
		|| y.iter().any(|&v| v != 0. && v != 1.)
		|| numbers.iter().any(|&j| j >= k)
	{
		return None;
	}
	let start = usize::from(intercept);
	let mut cols: Vec<Vec<f64>> = intercept.then(|| vec![1.; y.len()]).into_iter().collect();
	cols.extend((0..k).map(|j| x.iter().map(|row| row[j]).collect::<Vec<_>>()));
	let m = fit(y, &cols)?;
	let separator = cols[start..].iter().position(|x| splits(y, x));
	let separated = separator.is_some() || splits(y, &m.prob);
	let eps = 10. * f64::EPSILON;
	let extreme = m.prob.iter().any(|&p| p < eps || p > 1. - eps);
	let (leverage, cooks) = m.influence(y);
	let (calibration, bins) = calibration(y, &m.prob);
	let curvature =
		numbers.iter().map(|&j| (j, curve(y, &mut cols, j + start, m.deviance))).collect();
	Some(Checks {
		events,
		coefficients: k,
		per_coefficient: events.min(y.len() - events) as f64 / k as f64,
		separated,
		separator,
		extreme,
		converged: m.converged,
		auc: auc(y, &m.prob, events),
		inflation: m.vif(term_of, start),
		fitted: m.prob,
		leverage,
		cooks,
		curvature,
		calibration,
		bins,
	})
}
