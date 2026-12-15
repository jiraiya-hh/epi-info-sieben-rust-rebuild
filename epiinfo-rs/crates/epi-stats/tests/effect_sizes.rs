//! Effect sizes against explicit formulas evaluated by R.

use epi_stats::means::{compare, paired};
use epi_stats::mxn::pearson;

fn close(got: f64, want: f64, what: &str) {
	assert!((got - want).abs() <= 2e-10 * want.abs().max(1.0), "{what}: rust={got}, R={want}");
}

fn values(text: &str) -> Vec<Vec<f64>> {
	text.split(';')
		.map(|group| group.split(' ').map(|x| x.parse().unwrap()).collect())
		.collect()
}

#[test]
fn paired_interval_and_cohens_d_match_r() {
	let mut checked = 0;
	for line in include_str!("fixtures/effect_sizes_r.csv").lines().skip(1) {
		let f: Vec<&str> = line.trim().split('|').collect();
		if f[0] != "paired" {
			continue;
		}
		let v = values(f[2]);
		let got = paired(&v[0], &v[1], 0.95).unwrap();
		assert_eq!(got.n, f[3].parse::<usize>().unwrap());
		for (name, value, want) in [
			("mean", got.mean, f[4]),
			("standard deviation", got.std_dev, f[5]),
			("lower", got.lower, f[6]),
			("upper", got.upper, f[7]),
			("t", got.t, f[8]),
			("df", got.df, f[9]),
			("p", got.p, f[10]),
			("Cohen's dz", got.cohens_d, f[11]),
		] {
			close(value, want.parse().unwrap(), &format!("{} {name}", f[1]));
		}
		checked += 1;
	}
	assert_eq!(checked, 3);
	assert!(paired(&[1.0], &[2.0], 0.95).is_none());
	assert!(paired(&[1.0, 2.0], &[2.0], 0.95).is_none());
}

#[test]
fn anova_eta_squared_matches_r() {
	let mut checked = 0;
	for line in include_str!("fixtures/effect_sizes_r.csv").lines().skip(1) {
		let f: Vec<&str> = line.trim().split('|').collect();
		if f[0] != "anova" {
			continue;
		}
		let got = compare(&values(f[2])).unwrap().anova.eta_squared;
		close(got, f[11].parse().unwrap(), f[1]);
		checked += 1;
	}
	assert_eq!(checked, 4);
}

#[test]
fn cramers_v_matches_r() {
	let mut checked = 0;
	for line in include_str!("fixtures/effect_sizes_r.csv").lines().skip(1) {
		let f: Vec<&str> = line.trim().split('|').collect();
		if f[0] != "cramer" {
			continue;
		}
		let got = pearson(&values(f[2])).cramers_v;
		close(got, f[11].parse().unwrap(), f[1]);
		checked += 1;
	}
	assert_eq!(checked, 3);
}
