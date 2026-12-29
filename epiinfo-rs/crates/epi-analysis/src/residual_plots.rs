//! The six pictures of R's `plot(model, which = 1:6)`, with R's numbers.

use crate::regress::RegressResult;
use epi_graph::{Chart, Kind, ResidualMarks};
use epi_stats::checks::ModelChecks;
use epi_stats::lowess::lowess;

/// R names the three points that stand out most.
const NAMED: usize = 3;
/// Cook's distances that R marks with dashed lines.
const COOKS_LIMITS: [f64; 2] = [0.5, 1.0];

/// The first three pictures are about the shape of the model, the last three
/// about single records. `rows` holds the place in the data of each record
/// used, from 0.
pub(crate) fn six_plots(r: &RegressResult, m: &ModelChecks, rows: &[usize]) -> Vec<Chart> {
	// R leaves out a record that decides its own fitted value (leverage 1)
	let used: Vec<usize> = (0..rows.len()).filter(|&i| m.standardized[i].is_finite()).collect();
	let pick = |v: &[f64]| -> Vec<f64> { used.iter().map(|&i| v[i]).collect() };
	let names: Vec<String> = used.iter().map(|&i| (rows[i] + 1).to_string()).collect();
	let all: Vec<String> = rows.iter().map(|i| (i + 1).to_string()).collect();
	let fitted = pick(&r.fitted);
	let standardized = pick(&m.standardized);
	let root: Vec<f64> = standardized.iter().map(|s| s.abs().sqrt()).collect();
	let level = Some((0.0, 0.0));
	let mut plots = vec![
		plot(
			("1. Residuals vs fitted", "Fitted"),
			"Residual",
			(&r.fitted, &r.residuals),
			level,
			(&all, &r.residuals),
		),
		quantile_plot(&standardized, &names),
		plot(
			("3. Scale–Location (spread of the residuals)", "Fitted"),
			"√|Standardized residual|",
			(&fitted, &root),
			None,
			(&names, &root),
		),
	];
	if !used.is_empty() {
		let records: Vec<f64> = used.iter().map(|&i| (rows[i] + 1) as f64).collect();
		let single = Single {
			records,
			names,
			standardized,
			leverage: pick(&m.leverage),
			cooks: pick(&m.cooks),
			coefficients: r.fit.terms.len() as f64,
		};
		plots.extend(single.plots());
	}
	plots.retain(|p| !matches!(&p.kind, Kind::Residuals {points, ..} if points.is_empty()));
	plots
}

/// How much each record weighs in the result.
struct Single {
	records: Vec<f64>,
	names: Vec<String>,
	standardized: Vec<f64>,
	leverage: Vec<f64>,
	cooks: Vec<f64>,
	/// Coefficients in the model, with the constant.
	coefficients: f64,
}

impl Single {
	fn plots(&self) -> [Chart; 3] {
		let level = Some((0.0, 0.0));
		let named = (&self.names[..], &self.cooks[..]);
		let distance = cook_plot("4. Cook's distance", &self.records, &self.cooks);
		let mut residuals = plot(
			(
				"5. Residuals vs leverage (dashed: Cook's distance 0.5 and 1)",
				"Leverage",
			),
			"Standardized residual",
			(&self.leverage, &self.standardized),
			level,
			named,
		);
		if let Kind::Residuals { marks, .. } = &mut residuals.kind {
			marks.limits = cooks_limits(&self.leverage, self.coefficients);
		}
		// on this scale, records with the same residual lie on one straight line
		let ratio: Vec<f64> = self.leverage.iter().map(|h| h / (1.0 - h)).collect();
		let mut both = plot(
			(
				"6. Cook's distance vs leverage (dashed: standardized residual 1, 2, 3)",
				"Leverage / (1 − leverage)",
			),
			"Cook's distance",
			(&ratio, &self.cooks),
			level,
			named,
		);
		if let Kind::Residuals { marks, .. } = &mut both.kind {
			let far = 2.0 * ratio.iter().copied().fold(0.0, f64::max);
			let line =
				|r: f64| vec![(0.0, 0.0), (far, r * r * far / self.coefficients)];
			marks.limits = [1.0, 2.0, 3.0].map(line).into();
		}
		[distance, residuals, both]
	}
}

pub(crate) fn cook_plot(title: &str, records: &[f64], cooks: &[f64]) -> Chart {
	let points: Vec<_> = records.iter().copied().zip(cooks.iter().copied()).collect();
	let named =
		largest(cooks).into_iter().map(|i| (records[i].to_string(), points[i])).collect();
	let marks = ResidualMarks { named, stems: true, ..Default::default() };
	Chart {
		title: title.into(),
		x_title: "Record number".into(),
		y_title: "Cook's distance".into(),
		kind: Kind::Residuals { line: Some((0., 0.)), points, marks },
	}
}

/// Points with their trend, and the names of those with the largest `size`.
fn plot(
	(title, x_title): (&str, &str),
	y_title: &str,
	(x, y): (&[f64], &[f64]),
	line: Option<(f64, f64)>,
	(names, size): (&[String], &[f64]),
) -> Chart {
	let points: Vec<(f64, f64)> = x.iter().copied().zip(y.iter().copied()).collect();
	let named = largest(size).into_iter().map(|i| (names[i].clone(), points[i])).collect();
	let marks = ResidualMarks { smooth: lowess(x, y), named, ..Default::default() };
	Chart {
		title: title.into(),
		x_title: x_title.into(),
		y_title: y_title.into(),
		kind: Kind::Residuals { line, points, marks },
	}
}

/// The standardized residuals, in order, against the normal quantiles.
fn quantile_plot(standardized: &[f64], names: &[String]) -> Chart {
	let mut order: Vec<usize> = (0..standardized.len()).collect();
	order.sort_by(|&a, &b| standardized[a].total_cmp(&standardized[b]));
	let sorted: Vec<f64> = order.iter().map(|&i| standardized[i]).collect();
	let qq = epi_stats::normality::normal_qq(&sorted);
	let (points, line) = qq.map_or((Vec::new(), None), |q| (q.points, Some(q.line)));
	let named = largest(&sorted)
		.into_iter()
		.filter(|&i| i < points.len())
		.map(|i| (names[order[i]].clone(), points[i]))
		.collect();
	Chart {
		title: "2. Normal Q–Q plot of residuals".into(),
		x_title: "Normal quantile".into(),
		y_title: "Standardized residual".into(),
		kind: Kind::Residuals {
			line,
			points,
			marks: ResidualMarks { named, ..Default::default() },
		},
	}
}

/// Where the largest values stand, whatever their sign.
fn largest(values: &[f64]) -> Vec<usize> {
	let mut order: Vec<usize> = (0..values.len()).collect();
	order.sort_by(|&a, &b| values[b].abs().total_cmp(&values[a].abs()));
	order.truncate(NAMED);
	order
}

/// Lines of equal Cook's distance D: r = ±√(D · k · (1 − h) / h) for a
/// model of k coefficients.
fn cooks_limits(leverage: &[f64], k: f64) -> Vec<Vec<(f64, f64)>> {
	let top = leverage.iter().copied().fold(0.0, f64::max).min(0.999);
	// past the last point, as far as the axis can go
	let places: Vec<f64> =
		(1..=200).map(|i| (1.5 * top * i as f64 / 200.0).min(0.999)).collect();
	let curve = |d: f64, sign: f64| {
		places.iter().map(|&h| (h, sign * (d * k * (1.0 - h) / h).sqrt())).collect()
	};
	COOKS_LIMITS.iter().flat_map(|&d| [curve(d, 1.0), curve(d, -1.0)]).collect()
}
