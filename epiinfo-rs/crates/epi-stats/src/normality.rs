//! Normal Q–Q plots and the Shapiro–Wilk test.
//!
//! Q–Q points and the quartile reference line match R's `qqnorm` and
//! `qqline`. Shapiro–Wilk uses Royston's AS R94 algorithm, as R's
//! `shapiro.test`, for 3–5000 finite, non-constant values.

use crate::dist::{normal_quantile, normal_sf};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shapiro {
	pub w: f64,
	pub p: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct NormalQq {
	pub points: Vec<(f64, f64)>,
	/// Intercept and slope of the line through the first and third quartiles.
	pub line: (f64, f64),
}

/// R's type-7 quantile of already sorted values.
pub(crate) fn quantile7(sorted: &[f64], p: f64) -> f64 {
	let h = (sorted.len() - 1) as f64 * p;
	let lo = h.floor() as usize;
	let g = h - lo as f64;
	sorted[lo] + g * (sorted[(lo + 1).min(sorted.len() - 1)] - sorted[lo])
}

/// Sample values against theoretical normal quantiles, sorted by quantile.
pub fn normal_qq(values: &[f64]) -> Option<NormalQq> {
	if values.is_empty() || values.iter().any(|v| !v.is_finite()) {
		return None;
	}
	let mut y = values.to_vec();
	y.sort_by(f64::total_cmp);
	let n = y.len() as f64;
	let a = if y.len() <= 10 { 0.375 } else { 0.5 };
	let points =
		y.iter().enumerate()
			.map(|(i, &v)| {
				let p = (i as f64 + 1.0 - a) / (n + 1.0 - 2.0 * a);
				(normal_quantile(p), v)
			})
			.collect();
	let (q1, q3) = (quantile7(&y, 0.25), quantile7(&y, 0.75));
	let (z1, z3) = (normal_quantile(0.25), normal_quantile(0.75));
	let slope = (q3 - q1) / (z3 - z1);
	Some(NormalQq { points, line: (q1 - slope * z1, slope) })
}

/// Shapiro–Wilk W and its p-value; `None` outside R's supported input range.
pub fn shapiro(values: &[f64]) -> Option<Shapiro> {
	if !(3..=5000).contains(&values.len()) || values.iter().any(|v| !v.is_finite()) {
		return None;
	}
	let mut x = values.to_vec();
	x.sort_by(f64::total_cmp);
	if x[x.len() - 1] - x[0] < 1e-19 {
		return None;
	}
	let a = coefficients(x.len());
	Some(w_and_p(&x, &a))
}

/// Normalized expected order-statistic coefficients, with a 1-based index.
/// The n=3 constant is deliberately truncated, as in R's swilk.c.
#[allow(clippy::approx_constant)]
fn coefficients(n: usize) -> Vec<f64> {
	const C1: [f64; 6] = [0.0, 0.221157, -0.147981, -2.07119, 4.434685, -2.706056];
	const C2: [f64; 6] = [0.0, 0.042981, -0.293762, -1.752461, 5.682633, -3.582633];
	if n == 3 {
		return vec![0.0, 0.70710678];
	}
	let half = n / 2;
	let mut a = vec![0.0; half + 1];
	for (i, v) in a.iter_mut().enumerate().skip(1) {
		*v = normal_quantile((i as f64 - 0.375) / (n as f64 + 0.25));
	}
	let sum = 2.0 * a.iter().map(|v| v * v).sum::<f64>();
	let root = sum.sqrt();
	let rsn = 1.0 / (n as f64).sqrt();
	let a1 = poly(&C1, rsn) - a[1] / root;
	let (first, fac) = if n > 5 {
		let a2 = poly(&C2, rsn) - a[2] / root;
		let fac = ((sum - 2.0 * a[1].powi(2) - 2.0 * a[2].powi(2))
			/ (1.0 - 2.0 * a1.powi(2) - 2.0 * a2.powi(2)))
		.sqrt();
		a[2] = a2;
		(3, fac)
	} else {
		(2, ((sum - 2.0 * a[1].powi(2)) / (1.0 - 2.0 * a1.powi(2))).sqrt())
	};
	a[1] = a1;
	for v in &mut a[first..] {
		*v /= -fac;
	}
	a
}

fn poly(c: &[f64], x: f64) -> f64 {
	let mut p = x * c[c.len() - 1];
	for j in (1..c.len() - 1).rev() {
		p = (p + c[j]) * x;
	}
	c[0] + p
}

fn w_and_p(x: &[f64], a: &[f64]) -> Shapiro {
	let n = x.len();
	let range = x[n - 1] - x[0];
	let mut sx = x[0] / range;
	let mut sa = -a[1];
	let (mut i, mut j) = (1, n - 1);
	while i < n {
		sx += x[i] / range;
		i += 1;
		if i != j {
			sa += if i > j { a[i.min(j)] } else { -a[i.min(j)] };
		}
		j -= 1;
	}
	sa /= n as f64;
	sx /= n as f64;
	let (mut ssa, mut ssx, mut sax) = (0.0, 0.0, 0.0);
	for (i, &v) in x.iter().enumerate() {
		let j = n - 1 - i;
		let sign = if i > j { 1.0 } else { -1.0 };
		let aa = if i == j { -sa } else { sign * a[1 + i.min(j)] - sa };
		let xx = v / range - sx;
		ssa += aa * aa;
		ssx += xx * xx;
		sax += aa * xx;
	}
	let root = (ssa * ssx).sqrt();
	let w1 = (root - sax) * (root + sax) / (ssa * ssx);
	Shapiro { w: 1.0 - w1, p: significance(1.0 - w1, w1, n) }
}

/// R's n=3 exact branch uses the published truncated trigonometric constants.
#[allow(clippy::approx_constant)]
fn significance(w: f64, w1: f64, n: usize) -> f64 {
	const G: [f64; 2] = [-2.273, 0.459];
	const C3: [f64; 4] = [0.544, -0.39978, 0.025054, -6.714e-4];
	const C4: [f64; 4] = [1.3822, -0.77857, 0.062767, -0.0020322];
	const C5: [f64; 4] = [-1.5861, -0.31082, -0.083751, 0.0038915];
	const C6: [f64; 3] = [-0.4803, -0.082676, 0.0030302];
	if n == 3 {
		let p = 1.90985931710274 * (w.sqrt().asin() - 1.04719755119660);
		return p.max(0.0);
	}
	if w1 <= 0.0 {
		return 1.0;
	}
	let mut y = w1.ln();
	let (m, s) = if n <= 11 {
		let gamma = poly(&G, n as f64);
		if y >= gamma {
			return 1e-99;
		}
		y = -(gamma - y).ln();
		(poly(&C3, n as f64), poly(&C4, n as f64).exp())
	} else {
		let log_n = (n as f64).ln();
		(poly(&C5, log_n), poly(&C6, log_n).exp())
	};
	normal_sf((y - m) / s)
}
