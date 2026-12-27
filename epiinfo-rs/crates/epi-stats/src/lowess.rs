//! Cleveland's locally weighted regression (JASA 1979, The American
//! Statistician 1981). The span, iteration count and interpolation distance
//! here are the defaults of stats::lowess used for regression plots.

struct Point {
	x: f64,
	y: f64,
	weight: f64,
	fit: f64,
}

// The tricube kernel tapers to zero at the most distant neighbour.
// Cleveland's endpoint tolerances avoid rounding noise around zero and one.
fn tricube(distance: f64, radius: f64) -> f64 {
	if distance <= 0.001 * radius {
		return 1.;
	}
	if distance > 0.999 * radius {
		return 0.;
	}
	(1. - (distance / radius).powi(3)).powi(3)
}

// Center on the prediction point so a large shift in x does not spoil the fit.
fn local(points: &[Point], x: f64, radius: f64, range: f64) -> Option<f64> {
	let weight = |p: &Point| p.weight * tricube((p.x - x).abs(), radius);
	let mut total = 0.;
	let mut center = 0.;
	for p in points {
		let w = weight(p);
		total += w;
		center += w * (p.x - x);
	}
	if total == 0. {
		return None;
	}
	center /= total;
	let mut variance = 0.;
	let mut covariance = 0.;
	let mut mean = 0.;
	for p in points {
		let w = weight(p) / total;
		let dx = (p.x - x) - center;
		variance += w * dx * dx;
		covariance += w * dx * p.y;
		mean += w * p.y;
	}
	// Nearly coincident abscissae provide too little spread to estimate a slope.
	if variance.sqrt() > 0.001 * range {
		mean -= center * covariance / variance;
	}
	Some(mean)
}

// The nearest-neighbour window can only move right as the target increases.
// At zero radius include the entire tie, even if it extends beyond the window.
fn smooth(points: &mut [Point], span: usize, range: f64) {
	let mut left = 0;
	let mut previous = 0;
	let mut i = 0;
	while i < points.len() {
		let x = points[i].x;
		while left + span < points.len() && points[left + span].x - x < x - points[left].x {
			left += 1;
		}
		let mut end = left + span;
		let radius = (x - points[left].x).max(points[end - 1].x - x);
		while end < points.len() && points[end].x == x {
			end += 1;
		}
		let fit = local(&points[left..end], x, radius, range).unwrap_or(points[i].y);
		points[i].fit = fit;
		let start = points[previous].x;
		let base = points[previous].fit;
		for j in previous + 1..i {
			let t = (points[j].x - start) / (x - start);
			points[j].fit = (1. - t) * base + t * fit;
		}
		while i + 1 < points.len() && points[i + 1].x == x {
			i += 1;
			points[i].fit = fit;
		}
		previous = i;
		i += 1;
		// Fit the last point inside delta, skipping intervening local fits.
		while i + 1 < points.len() && points[i + 1].x <= x + 0.01 * range {
			i += 1;
		}
	}
}

fn reweight(points: &mut [Point]) -> bool {
	let mut errors: Vec<_> = points.iter().map(|p| (p.y - p.fit).abs()).collect();
	let n = errors.len();
	let scale = errors.iter().sum::<f64>() / n as f64;
	errors.sort_unstable_by(f64::total_cmp);
	let cutoff = 3. * (errors[(n - 1) / 2] + errors[n / 2]);
	if cutoff == 0. || cutoff < 1e-7 * scale {
		return false;
	}
	for p in points {
		let error = (p.y - p.fit).abs();
		p.weight = if error <= 0.001 * cutoff {
			1.
		} else if error > 0.999 * cutoff {
			0.
		} else {
			(1. - (error / cutoff).powi(2)).powi(2)
		};
	}
	true
}

/// stats::lowess(f=2/3, iter=3, delta=0.01*diff(range(x))), in sorted x order.
pub fn lowess(x: &[f64], y: &[f64]) -> Vec<(f64, f64)> {
	if x.len() < 2 || x.len() != y.len() || x.iter().chain(y).any(|v| !v.is_finite()) {
		return Vec::new();
	}
	let mut points: Vec<_> =
		x.iter().zip(y).map(|(&x, &y)| Point { x, y, weight: 1., fit: 0. }).collect();
	points.sort_by(|a, b| a.x.total_cmp(&b.x));
	// A constant response is already smooth. Avoid reweighting roundoff errors.
	if y.iter().all(|v| *v == y[0]) {
		return points.into_iter().map(|p| (p.x, p.y)).collect();
	}
	let range = points[x.len() - 1].x - points[0].x;
	let span = (2 * x.len() / 3).max(2);
	smooth(&mut points, span, range);
	for _ in 0..3 {
		if !reweight(&mut points) {
			break;
		}
		smooth(&mut points, span, range);
	}
	if points.iter().any(|p| !p.fit.is_finite()) {
		return Vec::new();
	}
	points.into_iter().map(|p| (p.x, p.fit)).collect()
}
