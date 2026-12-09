//! Compares population-survey sample sizes with CDC's code on 508 inputs.
//! `fixtures/popsurvey_oracle.csv` comes from `oracle/StatCalcOracle -- popsurvey`.
//!
//! CDC finds z by bisection on an Abramowitz & Stegun approximation
//! (`ANorm`/`Norm`); Rust uses the exact normal quantile. Results are
//! identical at 80, 90, 95 and 99.9%. At 97, 99 and 99.99% CDC's z is slightly
//! off and 83 of 1524 sizes differ by at most 0.1% (e.g. defaults at 99.99%:
//! exact 1511.38 -> 1511, CDC 1512).

use epi_stats::sample_size::PopulationSurvey;

#[test]
fn matches_cdc_population_survey() {
	let text = include_str!("fixtures/popsurvey_oracle.csv");
	let mut diffs = Vec::new();
	let mut cells = 0;
	for line in text.lines().skip(1) {
		let f: Vec<f64> = line.split(',').map(|x| x.parse().unwrap()).collect();
		let s = PopulationSurvey {
			population: f[0],
			expected_percent: f[1],
			margin_percent: f[2],
			design_effect: f[3],
			clusters: f[4] as u32,
		};
		for (i, size) in s.sizes().iter().enumerate() {
			cells += 1;
			let want = f[5 + i] as u64;
			let exact_level = [0.80, 0.90, 0.95, 0.999].contains(&size.confidence);
			let diff = size.per_cluster.abs_diff(want) as f64;
			let ok = if exact_level {
				diff == 0.0
			} else {
				diff <= 2.0 + 0.001 * want as f64
			};
			if !ok {
				diffs.push(format!(
					"{line}: {:.2}% rust={} cdc={want}",
					size.confidence * 100.0,
					size.per_cluster
				));
			}
		}
	}
	assert_eq!(cells, 508 * 7);
	if !diffs.is_empty() {
		panic!("{} of {cells} differ:\n{}", diffs.len(), diffs.join("\n"));
	}
}
