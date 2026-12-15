//! Tukey HSD and studentized-range probabilities against R's TukeyHSD(aov()),
//! ptukey and qtukey, including balanced and unequal group sizes.

use epi_stats::means::compare;
use epi_stats::studentized::{quantile, sf};

fn close(got: f64, want: f64, what: &str) {
	assert!((got - want).abs() <= 2e-8 * want.abs().max(1.0), "{what}: rust={got}, R={want}");
}

#[test]
fn tukey_hsd_matches_r() {
	let mut checked = 0;
	for line in include_str!("fixtures/tukey_hsd_r.csv").lines().skip(1) {
		let f: Vec<&str> = line.trim().split('|').collect();
		if f[0] != "hsd" {
			continue;
		}
		let groups: Vec<Vec<f64>> = f[2]
			.split(';')
			.map(|g| g.split(' ').map(|v| v.parse().unwrap()).collect())
			.collect();
		let result = compare(&groups).unwrap();
		let comparisons = result.tukey_hsd.unwrap();
		let names = ['a', 'b', 'c', 'd'];
		let first = names.iter().position(|n| n.to_string() == f[3]).unwrap();
		let second = names.iter().position(|n| n.to_string() == f[4]).unwrap();
		let got = comparisons
			.iter()
			.find(|c| c.first == second && c.second == first)
			.unwrap();
		for (name, value, want) in [
			("difference", got.diff, f[5].parse().unwrap()),
			("lower", got.lower, f[6].parse().unwrap()),
			("upper", got.upper, f[7].parse().unwrap()),
			("adjusted p", got.p, f[8].parse().unwrap()),
		] {
			close(value, want, &format!("{} {first}-{second} {name}", f[1]));
		}
		checked += 1;
	}
	assert_eq!(checked, 13);
}

#[test]
fn studentized_range_matches_r() {
	let mut checked = 0;
	for line in include_str!("fixtures/tukey_hsd_r.csv").lines().skip(1) {
		let f: Vec<&str> = line.trim().split('|').collect();
		if f[0] != "range" {
			continue;
		}
		let (k, df) = f[1].split_once("_df").unwrap();
		let k: f64 = k[1..].parse().unwrap();
		let df: f64 = df.parse().unwrap();
		close(quantile(0.95, k, df), f[6].parse().unwrap(), f[1]);
		close(sf(3.25, k, df), f[8].parse().unwrap(), f[1]);
		checked += 1;
	}
	assert_eq!(checked, 18);
}

#[test]
fn undefined_error_gives_no_comparisons() {
	let groups = vec![vec![1.0, 1.0], vec![2.0, 2.0], vec![3.0, 3.0]];
	assert!(compare(&groups).unwrap().tukey_hsd.is_none());
}
