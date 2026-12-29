//! Checks for unweighted Cox models with Breslow ties. The proportional
//! hazards test is the score test in survival 3, with pooled KM time.
use super::{chi2_sf, cox, kaplan_meier, symmetrize, CoxFit, RiskSums};
use crate::checks::{dot, inflation, orthogonalize, ChiTest, Gvif};
use crate::logistic::{invert, solve};

pub struct Model<'a> {
	pub time: &'a [f64],
	pub event: &'a [bool],
	pub x: &'a [Vec<f64>],
	pub strata: Option<&'a [usize]>,
	pub term_of: &'a [usize],
	pub fit: &'a CoxFit,
}

pub struct Checks {
	pub events: usize,
	pub per_coefficient: f64,
	/// Per term, then GLOBAL.
	pub proportional: Vec<Option<ChiTest>>,
	pub curvature: Vec<(usize, Option<ChiTest>)>,
	pub vif: Option<Vec<Gvif>>,
	/// Input row, coefficient and signed change in standard errors.
	pub influence: Vec<(usize, usize, f64)>,
	pub plots: Vec<(usize, Plot)>,
}

pub struct Plot {
	pub points: Vec<(f64, f64)>,
	pub smooth: Vec<(f64, f64)>,
}

pub const MAX_PLOTS: usize = 6;
type Matrix = Vec<Vec<f64>>;

fn matrix(n: usize) -> Matrix {
	vec![vec![0.; n]; n]
}

fn test(chi2: f64, df: usize) -> Option<ChiTest> {
	let df = df as f64;
	let p = chi2_sf(chi2, df);
	p.is_finite().then_some(ChiTest { chi2, df, p })
}

struct Event {
	time: f64,
	residual: Vec<f64>,
}

struct Stratum {
	events: Vec<Event>,
	used: Vec<bool>,
}

struct Scores {
	// Joint information for the original coefficients and their products with time.
	info: Matrix,
	u: Vec<f64>,
	rows: Matrix,
	strata: Vec<Stratum>,
}

impl Model<'_> {
	pub fn checks(&self, numbers: &[usize]) -> Option<Checks> {
		let k = self.term_of.len();
		let n = self.time.len();
		if !self.fit.converged
			|| k == 0 || n == 0 || self.fit.terms.len() != k
			|| self.event.len() != n
			|| self.x.len() != n || self.strata.is_some_and(|s| s.len() != n)
			|| self.x.iter().any(|r| r.len() != k)
			|| self.time.iter().any(|t| !t.is_finite())
			|| numbers.iter().any(|&j| j >= k)
		{
			return None;
		}
		let beta: Vec<_> = self.fit.terms.iter().map(|t| t.coef).collect();
		let events = self.event.iter().filter(|&&v| v).count();
		let scores = self.scores(&beta, events)?;
		let info: Matrix = scores.info[..k].iter().map(|r| r[..k].to_vec()).collect();
		let cov = invert(&info)?;
		let mut terms = Vec::new();
		for (j, &term) in self.term_of.iter().enumerate() {
			if term == terms.len() {
				terms.push(Vec::new());
			}
			terms.get_mut(term)?.push(j);
		}
		let all: Vec<_> = (0..k).collect();
		let proportional =
			terms.iter().chain([&all]).map(|cols| scores.test(cols)).collect();
		let curvature = numbers.iter().map(|&j| (j, self.square(j))).collect();
		Some(Checks {
			events,
			per_coefficient: events as f64 / k as f64,
			proportional,
			curvature,
			vif: vif(&cov, self.term_of),
			influence: scores.influence(&cov),
			plots: scores.plots(&terms, &beta),
		})
	}

	fn square(&self, j: usize) -> Option<ChiTest> {
		let mut x = self.x.to_vec();
		for row in &mut x {
			row.push(row[j].powi(2));
		}
		let names = vec![String::new(); self.term_of.len() + 1];
		let full = cox(self.time, self.event, &x, &names, self.strata, 0.95).ok()?;
		if !full.converged {
			return None;
		}
		test((2. * (full.log_likelihood - self.fit.log_likelihood)).max(0.), 1)
	}

	fn scores(&self, beta: &[f64], events: usize) -> Option<Scores> {
		let k = beta.len();
		let n = self.time.len();
		let km = kaplan_meier(self.time, self.event, 0.95);
		let times: Vec<_> = self
			.time
			.iter()
			.map(|t| {
				let j = km.rows.partition_point(|r| r.time < *t);
				if j == 0 {
					0.
				} else {
					1. - km.rows[j - 1].survival
				}
			})
			.collect();
		let mean = times
			.iter()
			.zip(self.event)
			.filter(|(_, e)| **e)
			.map(|(t, _)| t)
			.sum::<f64>() / events as f64;
		let mut scores = Scores {
			info: matrix(2 * k),
			u: vec![0.; k],
			rows: vec![vec![0.; k]; n],
			strata: Vec::new(),
		};
		let group = |i: usize| self.strata.map_or(0, |s| s[i]);
		let mut order: Vec<_> = (0..n).collect();
		order.sort_by(|&a, &b| {
			group(a).cmp(&group(b)).then(self.time[a].total_cmp(&self.time[b]))
		});
		let mut risk: Vec<_> = self.x.iter().map(|row| dot(row, beta)).collect();
		for rows in order.chunk_by(|&a, &b| group(a) == group(b)) {
			if crate::cancel::requested() {
				return None;
			}
			let max = rows.iter().map(|&i| risk[i]).fold(f64::NEG_INFINITY, f64::max);
			for &i in rows {
				risk[i] = (risk[i] - max).exp();
			}
			let steps = self.steps(rows, &risk, &times, mean, &mut scores);
			self.residuals(rows, &steps, &risk, &mut scores);
		}
		symmetrize(&mut scores.info);
		Some(scores)
	}

	// Work backwards so everyone tied at an event joins its risk set first.
	fn steps<'a>(
		&self,
		rows: &'a [usize],
		risk: &[f64],
		times: &[f64],
		mean: f64,
		scores: &mut Scores,
	) -> Vec<Step<'a>> {
		let mut sums = RiskSums::new(self.term_of.len());
		let mut steps = Vec::new();
		for tied in rows.chunk_by(|&a, &b| self.time[a] == self.time[b]).rev() {
			for &i in tied {
				sums.add(risk[i], &self.x[i], true);
			}
			let deaths = tied.iter().filter(|&&i| self.event[i]).count() as f64;
			let time = times[tied[0]];
			if deaths > 0. {
				scores.add_information(&sums, deaths, time - mean);
			}
			steps.push(Step {
				tied,
				time,
				centered: time - mean,
				hazard: deaths / sums.s0,
				average: sums.s1.iter().map(|s| s / sums.s0).collect(),
			});
		}
		steps
	}

	// Going forwards, integrate (x - risk-set mean) against each record's
	// martingale. Censored records contribute up to their censoring time.
	fn residuals(&self, rows: &[usize], steps: &[Step<'_>], risk: &[f64], scores: &mut Scores) {
		let k = self.term_of.len();
		let mut events = Vec::new();
		let mut hazard = 0.;
		let mut integral = vec![0.; k];
		for step in steps.iter().rev() {
			hazard += step.hazard;
			for (a, x) in integral.iter_mut().zip(&step.average) {
				*a += step.hazard * x;
			}
			for &i in step.tied {
				for (j, &x) in self.x[i].iter().enumerate() {
					scores.rows[i][j] = risk[i] * (integral[j] - hazard * x);
				}
				if self.event[i] {
					let residual = step.residual(&self.x[i]);
					scores.add_event(i, step.centered, &residual);
					events.push(Event { time: step.time, residual });
				}
			}
		}
		let used = (0..k)
			.map(|j| rows.iter().any(|&i| self.x[i][j] != self.x[rows[0]][j]))
			.collect();
		scores.strata.push(Stratum { events, used });
	}
}

struct Step<'a> {
	tied: &'a [usize],
	time: f64,
	centered: f64,
	hazard: f64,
	average: Vec<f64>,
}

impl Step<'_> {
	fn residual(&self, x: &[f64]) -> Vec<f64> {
		x.iter().zip(&self.average).map(|(x, mean)| x - mean).collect()
	}
}

impl Scores {
	fn add_event(&mut self, row: usize, centered: f64, residual: &[f64]) {
		for (j, r) in residual.iter().enumerate() {
			self.rows[row][j] += r;
			self.u[j] += centered * r;
		}
	}

	fn add_information(&mut self, sums: &RiskSums, deaths: f64, g: f64) {
		let k = self.u.len();
		let mut part = matrix(k);
		sums.information(deaths, &mut part);
		for (i, row) in part.iter().enumerate() {
			for (j, &v) in row[..=i].iter().enumerate() {
				self.info[i][j] += v;
				self.info[i + k][j + k] += g * g * v;
				self.info[i + k][j] += g * v;
				if i != j {
					self.info[j + k][i] += g * v;
				}
			}
		}
	}

	// Keep every original coefficient in the null model, even for one term.
	fn test(&self, cols: &[usize]) -> Option<ChiTest> {
		let k = self.u.len();
		let index: Vec<_> = (0..k).chain(cols.iter().map(|j| k + j)).collect();
		let imat: Matrix = index
			.iter()
			.map(|&i| index.iter().map(|&j| self.info[i][j]).collect())
			.collect();
		let mut u = vec![0.; k];
		u.extend(cols.iter().map(|&j| self.u[j]));
		test(dot(&solve(&imat, &u)?, &u), cols.len())
	}

	fn influence(&self, cov: &[Vec<f64>]) -> Vec<(usize, usize, f64)> {
		let mut top = Vec::new();
		for (i, score) in self.rows.iter().enumerate() {
			for (j, row) in cov.iter().enumerate() {
				let change = dot(row, score) / row[j].sqrt();
				if change.is_finite() {
					top.push((i, j, change));
					top.sort_by(|a, b| b.2.abs().total_cmp(&a.2.abs()));
					top.truncate(3);
				}
			}
		}
		top
	}

	// A multi-column term contributes its fitted linear predictor. The scale
	// uses only strata in which both terms can vary.
	fn scale(&self, terms: &[Vec<usize>], beta: &[f64]) -> Matrix {
		let mut scale = matrix(terms.len());
		for (i, left) in terms.iter().enumerate() {
			for (j, right) in terms.iter().enumerate() {
				let n: usize = self
					.strata
					.iter()
					.filter(|s| s.uses(left) && s.uses(right))
					.map(|s| s.events.len())
					.sum();
				let sum: f64 = left
					.iter()
					.map(|&a| {
						self.scaled_row(a, right, beta)
							* weight(left, beta, a)
					})
					.sum();
				scale[i][j] = sum / n.max(1) as f64;
			}
		}
		scale
	}

	fn scaled_row(&self, a: usize, term: &[usize], beta: &[f64]) -> f64 {
		term.iter().map(|&b| self.info[a][b] * weight(term, beta, b)).sum()
	}

	fn plots(&self, terms: &[Vec<usize>], beta: &[f64]) -> Vec<(usize, Plot)> {
		let scale = self.scale(terms, beta);
		let mut points = vec![Vec::new(); terms.len().min(MAX_PLOTS)];
		let mut times = Vec::new();
		for s in &self.strata {
			times.extend(s.events.iter().map(|e| e.time));
			s.points(terms, beta, &scale, &mut points);
		}
		times.sort_by(f64::total_cmp);
		points.into_iter()
			.enumerate()
			.filter_map(|(i, points)| {
				let smooth = spline(&times, &points)?;
				Some((i, Plot { points, smooth }))
			})
			.collect()
	}
}

fn weight(term: &[usize], beta: &[f64], j: usize) -> f64 {
	if term.len() == 1 {
		1.
	} else {
		beta[j]
	}
}

// The value a steady effect stays at: the coefficient itself, or 1 for the
// fitted linear predictor of a term with several columns.
fn center(term: &[usize], beta: &[f64]) -> f64 {
	if term.len() == 1 {
		beta[term[0]]
	} else {
		1.
	}
}

impl Stratum {
	fn uses(&self, cols: &[usize]) -> bool {
		cols.iter().any(|&j| self.used[j])
	}

	fn points(
		&self,
		terms: &[Vec<usize>],
		beta: &[f64],
		scale: &[Vec<f64>],
		points: &mut [Vec<(f64, f64)>],
	) {
		let used: Vec<_> = (0..terms.len()).filter(|&j| self.uses(&terms[j])).collect();
		let sub: Matrix =
			used.iter().map(|&i| used.iter().map(|&j| scale[i][j]).collect()).collect();
		let Some(inv) = invert(&sub) else { return };
		for event in &self.events {
			let residual: Vec<f64> = used
				.iter()
				.map(|&i| {
					terms[i].iter()
						.map(|&j| {
							weight(&terms[i], beta, j)
								* event.residual[j]
						})
						.sum()
				})
				.collect();
			for (&i, row) in used.iter().zip(&inv) {
				if let Some(plot) = points.get_mut(i) {
					let y = center(&terms[i], beta) + dot(row, &residual);
					plot.push((event.time, y));
				}
			}
		}
	}
}

// Factor the coefficient covariance so the same determinant ratios as in
// REGRESS and LOGISTIC apply, without inventing a constant or strata terms.
fn vif(cov: &[Vec<f64>], terms: &[usize]) -> Option<Vec<Gvif>> {
	let mut l = matrix(cov.len());
	for (i, row) in cov.iter().enumerate() {
		for j in 0..=i {
			let v = row[j] - dot(&l[i][..j], &l[j][..j]);
			l[i][j] = if i == j { v.sqrt() } else { v / l[j][j] };
		}
	}
	inflation(l, terms)
}

// plot.cox.zph fits a four-dimensional natural cubic spline. Its two knots
// are the tertiles of the event times AND the 40 prediction points.
fn spline(times: &[f64], points: &[(f64, f64)]) -> Option<Vec<(f64, f64)>> {
	let lo = *times.first()?;
	let width = times.last()? - lo;
	if width <= 0. || points.len() < 4 {
		return None;
	}
	let grid: Vec<_> = (0..40).map(|i| i as f64 / 39.).collect();
	let mut knots: Vec<_> = times.iter().map(|t| (t - lo) / width).collect();
	knots.extend(&grid);
	knots.sort_by(f64::total_cmp);
	let mut a = crate::normality::quantile7(&knots, 1. / 3.);
	let mut b = crate::normality::quantile7(&knots, 2. / 3.);
	if a == 0. {
		a = b / 8.;
	}
	if b == 1. {
		b -= (1. - a) / 8.;
	}
	let basis = |x: f64| {
		let cubic = |t: f64| x.powi(3) - (x - t).max(0.).powi(3) / (1. - t);
		[1., x, cubic(a), cubic(b)]
	};
	let design: Vec<_> = points.iter().map(|&(x, _)| basis((x - lo) / width)).collect();
	let y: Vec<_> = points.iter().map(|p| p.1).collect();
	let mut q = Vec::new();
	let mut r = Vec::new();
	for j in 0..4 {
		let mut v: Vec<_> = design.iter().map(|row| row[j]).collect();
		r.push(orthogonalize(&mut v, &q)?);
		q.push(v);
	}
	let mut beta: Vec<_> = q.iter().map(|v| dot(v, &y)).collect();
	for j in (0..4).rev() {
		beta[j] /= r[j][j];
		let value = beta[j];
		for (b, x) in beta[..j].iter_mut().zip(&r[j]) {
			*b -= value * x;
		}
	}
	Some(grid.iter().map(|&x| (lo + width * x, dot(&basis(x), &beta))).collect())
}
