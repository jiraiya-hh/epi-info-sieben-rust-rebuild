//! Studentized range distribution, following R's `ptukey` and `qtukey`.
//! The CDF uses Gaussian–Legendre quadrature; quantiles use R's secant search.

use crate::dist::normal_cdf;
use std::f64::consts::PI;

const RANGE_NODES: [f64; 6] = [
	0.9815606342467193,
	0.9041172563704749,
	0.7699026741943047,
	0.5873179542866174,
	0.3678314989981802,
	0.1252334085114689,
];
const RANGE_WEIGHTS: [f64; 6] = [
	0.04717533638651183,
	0.1069393259953184,
	0.1600783285433462,
	0.2031674267230659,
	0.2334925365383548,
	0.2491470458134028,
];
const CHI_NODES: [f64; 8] = [
	0.9894009349916499,
	0.9445750230732326,
	0.8656312023878317,
	0.755404408355003,
	0.6178762444026438,
	0.4580167776572274,
	0.2816035507792589,
	0.09501250983763744,
];
const CHI_WEIGHTS: [f64; 8] = [
	0.027152459411754095,
	0.06225352393864789,
	0.09515851168249278,
	0.1246289712555339,
	0.1495959888165767,
	0.1691565193950025,
	0.1826034150449236,
	0.1894506104550685,
];

fn range_interval(a: f64, b: f64, w: f64, groups: f64) -> f64 {
	let mut sum = 0.0;
	for jj in 0..12 {
		let j = if jj < 6 { jj } else { 11 - jj };
		let node = if jj < 6 { -RANGE_NODES[j] } else { RANGE_NODES[j] };
		let x = a + b * node;
		let square = x * x;
		if square > 60.0 {
			break;
		}
		let between = normal_cdf(x) - normal_cdf(x - w);
		if between >= (-30.0 / (groups - 1.0)).exp() {
			sum += RANGE_WEIGHTS[j]
				* (-0.5 * square).exp() * between.powf(groups - 1.0);
		}
	}
	sum * 2.0 * b * groups / (2.0 * PI).sqrt()
}

fn range_integral(qsqz: f64, w: f64, groups: f64) -> f64 {
	let intervals = if w > 3.0 { 2.0 } else { 3.0 };
	let width = (8.0 - qsqz) / intervals;
	let mut lower = qsqz;
	let mut sum = 0.0;
	for _ in 0..intervals as usize {
		let upper = lower + width;
		let midpoint = 0.5 * (upper + lower);
		let half_width = 0.5 * (upper - lower);
		sum += range_interval(midpoint, half_width, w, groups);
		lower = upper;
	}
	sum
}

fn range_probability(w: f64, groups: f64) -> f64 {
	let qsqz = w * 0.5;
	if qsqz >= 8.0 {
		return 1.0;
	}
	let first = 2.0 * normal_cdf(qsqz) - 1.0;
	let mut probability =
		if first >= (-50.0 / groups).exp() { first.powf(groups) } else { 0.0 };
	probability += range_integral(qsqz, w, groups);
	if probability <= (-30.0_f64).exp() {
		return 0.0;
	}
	probability.min(1.0)
}

fn chi_interval(q: f64, groups: f64, df: f64, constant: f64, ulen: f64, i: usize) -> f64 {
	let centre = (2 * i - 1) as f64 * ulen;
	let shape = df * 0.5 - 1.0;
	let mut sum = 0.0;
	for jj in 0..16 {
		let j = if jj < 8 { jj } else { 15 - jj };
		let node = if jj < 8 { -CHI_NODES[j] } else { CHI_NODES[j] };
		let x = centre + node * ulen;
		let log_weight = constant + shape * x.ln() - x * df * 0.25;
		if log_weight >= -30.0 {
			let range = q * (x * 0.5).sqrt();
			sum += CHI_WEIGHTS[j] * log_weight.exp() * range_probability(range, groups);
		}
	}
	sum
}

/// Lower tail of the studentized range for `groups` means and error `df`.
pub fn cdf(q: f64, groups: f64, df: f64) -> f64 {
	if q.is_nan() || groups.is_nan() || df.is_nan() || df < 2.0 || groups < 2.0 {
		return f64::NAN;
	}
	if q <= 0.0 {
		return 0.0;
	}
	if q == f64::INFINITY {
		return 1.0;
	}
	if df > 25000.0 {
		return range_probability(q, groups);
	}
	let shape = df * 0.5;
	let ulen: f64 = if df <= 100.0 {
		1.0
	} else if df <= 800.0 {
		0.5
	} else if df <= 5000.0 {
		0.25
	} else {
		0.125
	};
	let constant =
		shape * df.ln() - df * std::f64::consts::LN_2 - libm::lgamma(shape) + ulen.ln();
	let mut answer = 0.0;
	for i in 1..=50 {
		let sum = chi_interval(q, groups, df, constant, ulen, i);
		if i as f64 * ulen >= 1.0 && sum <= 1e-14 {
			break;
		}
		answer += sum;
	}
	answer.min(1.0)
}

/// Upper tail of the studentized range, as R's `ptukey(lower.tail = FALSE)`.
pub fn sf(q: f64, groups: f64, df: f64) -> f64 {
	1.0 - cdf(q, groups, df)
}

#[allow(clippy::approx_constant)] // R's published initial approximation uses 1.4142.
fn initial_quantile(p: f64, groups: f64, df: f64) -> f64 {
	let ps = 0.5 - 0.5 * p;
	let yi = (1.0 / (ps * ps)).ln().sqrt();
	let mut t = yi
		+ ((((yi * -0.00004536442210148 - 0.204231210125) * yi - 0.342242088547) * yi
			- 1.0) * yi + 0.322232421088)
			/ ((((yi * 0.0038560700634 + 0.10353775285) * yi + 0.531103462366) * yi
				+ 0.588581570495) * yi + 0.099348462606);
	if df < 120.0 {
		t += (t * t * t + t) / df / 4.0;
	}
	let mut q = 0.8832 - 0.2368 * t;
	if df < 120.0 {
		q += -1.214 / df + 1.208 * t / df;
	}
	t * (q * (groups - 1.0).ln() + 1.4142)
}

/// Studentized-range quantile, using the same secant search as R's `qtukey`.
pub fn quantile(p: f64, groups: f64, df: f64) -> f64 {
	if !(0.0..=1.0).contains(&p) || df < 2.0 || groups < 2.0 {
		return f64::NAN;
	}
	if p == 0.0 {
		return 0.0;
	}
	if p == 1.0 {
		return f64::INFINITY;
	}
	let mut x0 = initial_quantile(p, groups, df);
	let mut value0 = cdf(x0, groups, df) - p;
	let mut x1 = if value0 > 0.0 { (x0 - 1.0).max(0.0) } else { x0 + 1.0 };
	let mut value1 = cdf(x1, groups, df) - p;
	for _ in 1..50 {
		let next = x1 - value1 * (x1 - x0) / (value1 - value0);
		value0 = value1;
		x0 = x1;
		x1 = next.max(0.0);
		value1 = cdf(x1, groups, df) - p;
		if (x1 - x0).abs() < 0.0001 {
			return x1;
		}
	}
	x1
}
