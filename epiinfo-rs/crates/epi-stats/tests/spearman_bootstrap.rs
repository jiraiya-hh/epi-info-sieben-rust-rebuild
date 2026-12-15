//! Spearman rho and percentile intervals against R on printed fixed resamples.

use epi_stats::linear::{percentile_interval, spearman_bootstrap, spearman_rho};

fn close(got: f64, want: f64, what: &str) {
	assert!((got - want).abs() <= 2e-10 * want.abs().max(1.0), "{what}: rust={got}, R={want}");
}

fn values(text: &str) -> Vec<Vec<f64>> {
	text.split(';').map(|v| v.split(' ').map(|x| x.parse().unwrap()).collect()).collect()
}

#[test]
fn fixed_resamples_and_percentile_limits_match_r() {
	let rows: Vec<&str> =
		include_str!("fixtures/spearman_bootstrap_r.csv").lines().skip(1).collect();
	let mut checked = 0;
	for name in ["tied", "negative", "small"] {
		let data: Vec<&str> = rows
			.iter()
			.find(|line| line.starts_with(&format!("data|{name}|")))
			.unwrap()
			.split('|')
			.collect();
		let v = values(data[3]);
		close(spearman_rho(&v[0], &v[1]), data[4].parse().unwrap(), name);
		let mut rho = Vec::new();
		for line in
			rows.iter().filter(|line| line.starts_with(&format!("resample|{name}|")))
		{
			let f: Vec<&str> = line.split('|').collect();
			let indices: Vec<usize> =
				f[3].split(' ').map(|x| x.parse::<usize>().unwrap() - 1).collect();
			let x: Vec<f64> = indices.iter().map(|&i| v[0][i]).collect();
			let y: Vec<f64> = indices.iter().map(|&i| v[1][i]).collect();
			let got = spearman_rho(&x, &y);
			close(got, f[4].parse().unwrap(), &format!("{name} resample {}", f[2]));
			rho.push(got);
		}
		assert_eq!(rho.len(), 50);
		let interval: Vec<&str> = rows
			.iter()
			.find(|line| line.starts_with(&format!("ci|{name}|")))
			.unwrap()
			.split('|')
			.collect();
		let (lower, upper) = percentile_interval(&rho, 0.95).unwrap();
		close(lower, interval[5].parse().unwrap(), name);
		close(upper, interval[6].trim().parse().unwrap(), name);
		checked += 1;
	}
	assert_eq!(checked, 3);
}

#[test]
fn seeded_bootstrap_repeats_exactly() {
	let x = [1.0, 2.0, 2.0, 4.0, 5.0, 8.0, 8.0, 10.0];
	let y = [2.0, 1.0, 4.0, 3.0, 7.0, 6.0, 9.0, 8.0];
	let first = spearman_bootstrap(&x, &y, 100, 42, 0.95).unwrap();
	let again = spearman_bootstrap(&x, &y, 100, 42, 0.95).unwrap();
	assert_eq!(first, again);
	assert_eq!((first.resamples, first.seed), (100, 42));
	assert!(first.lower <= first.upper);
}
