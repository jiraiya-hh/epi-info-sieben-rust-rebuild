//! Chi square for trend against CDC (`oracle/StatCalcOracle -- trend`) and
//! against R (`oracle/r_trend.R`, prop.trend.test × (n−1)/n) on 305 tables.

use epi_stats::trend::{chi_square_for_trend, TrendLevel};

fn levels(rows: &str) -> Vec<TrendLevel> {
	rows.split(';')
		.map(|r| {
			let v: Vec<f64> = r.trim().split(' ').map(|x| x.parse().unwrap()).collect();
			TrendLevel { score: v[0], cases: v[1], controls: v[2] }
		})
		.collect()
}

fn close(a: f64, b: f64, rel: f64, abs: f64) -> bool {
	(a - b).abs() <= abs.max(rel * b.abs())
}

#[test]
fn matches_cdc_trend() {
	let mut bad = Vec::new();
	let mut n = 0;
	for line in include_str!("fixtures/trend_oracle.csv").lines().skip(1) {
		let f: Vec<&str> = line.split('|').collect();
		let r = chi_square_for_trend(&levels(f[0]));
		let (chi, p): (f64, f64) = (f[1].parse().unwrap(), f[2].parse().unwrap());
		let ors: Vec<f64> = f[3].split(' ').map(|x| x.parse().unwrap()).collect();
		n += 1;
		if !close(r.chi_square, chi, 1e-12, 1e-12) {
			bad.push(format!("{}: chi rust={} cdc={chi}", f[0], r.chi_square));
		}
		// CDC's calcP is the same series as the 2x2 table's: it returns 0
		// below ~1e-7. Rust gives the true value (checked against R below).
		let p_ok = if p == 0.0 { r.p < 1e-7 } else { close(r.p, p, 1e-7, 1e-9) };
		if !p_ok {
			bad.push(format!("{}: p rust={} cdc={p}", f[0], r.p));
		}
		for (g, w) in r.odds_ratios.iter().zip(&ors) {
			if !close(*g, *w, 1e-12, 0.0) {
				bad.push(format!("{}: OR rust={g} cdc={w}", f[0]));
			}
		}
	}
	assert_eq!(n, 305);
	assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}

#[test]
fn matches_r_trend() {
	let mut bad = Vec::new();
	for line in include_str!("fixtures/trend_r.csv").lines().skip(1) {
		let f: Vec<&str> = line.split('|').collect();
		let r = chi_square_for_trend(&levels(f[0]));
		let (chi, p): (f64, f64) = (f[1].parse().unwrap(), f[2].parse().unwrap());
		if !close(r.chi_square, chi, 1e-12, 1e-12) || !close(r.p, p, 1e-9, 1e-300) {
			bad.push(format!(
				"{}: rust=({}, {}) r=({chi}, {p})",
				f[0], r.chi_square, r.p
			));
		}
	}
	assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
